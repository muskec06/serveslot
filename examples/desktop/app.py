#!/usr/bin/env python3
"""Serveslot desktop demo (faz-6/04a): a Tk window that streams grey frames
through a chain of plugins in separate processes, written in three
languages, and shows the result next to the source:

    app --app/frames--> invert (C) --fx/inverted--> posterize (Python)
        --fx/poster--> gain (Rust) --fx/out--> app

The application embeds the plugin host through the C ABI of libserveslot
(ctypes; crates/serveslot/include/serveslot.h). The "Crash" buttons send
SIGABRT to a plugin (what an abort or
a failed assertion does): the window stays up, a notification shows what
happened, and the plugin is back after its restart backoff.

  python3 examples/desktop/app.py --lib target/release/libserveslot.so \\
      --invert <built invert> --gain target/release/serveslot-demo-relay

--auto SECONDS runs without a person (Xvfb in CI): crashes each plugin in
turn from --crash-at on, then writes what it saw as JSON to --out.

Tk comes with Python (python3-tk on Debian/Ubuntu); nothing here is a
dependency of Serveslot itself.
"""

import argparse
import ctypes
import json
import os
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import time
import tkinter as tk
from pathlib import Path

HERE = Path(__file__).resolve().parent
W, H, HEADER = 320, 240, 16
RECORD = HEADER + W * H
TOPICS = ("app/frames", "fx/inverted", "fx/poster", "fx/out")
PLUGINS = ("invert", "posterize", "gain")
LANG = {"invert": "C", "posterize": "Python", "gain": "Rust"}


# --- C ABI (serveslot.h) -------------------------------------------------

class Event(ctypes.Structure):
    _fields_ = [("kind", ctypes.c_int), ("restarts", ctypes.c_int), ("pid", ctypes.c_int),
                ("exit_code", ctypes.c_int), ("signal", ctypes.c_int), ("oom", ctypes.c_int),
                ("name", ctypes.c_char * 128), ("reason", ctypes.c_char * 256)]


class Status(ctypes.Structure):
    _fields_ = [("state", ctypes.c_int), ("pid", ctypes.c_int), ("restarts", ctypes.c_int),
                ("name", ctypes.c_char * 128), ("reason", ctypes.c_char * 256)]


STARTED, EXITED, FAILED, DONE = 1, 2, 3, 4
STATE = {1: "running", 2: "restarting", 3: "failed", 4: "done", 5: "stopped"}


class Serveslot:
    def __init__(self, lib, slots, state):
        L = self.L = ctypes.CDLL(str(lib))
        p, c, u32, sz = ctypes.c_void_p, ctypes.c_char_p, ctypes.c_uint32, ctypes.c_size_t
        for name, res, args in [
            ("serveslot_abi_version", u32, []), ("serveslot_last_error", c, []),
            ("serveslot_start", p, [c, c]), ("serveslot_stop", None, [p]),
            ("serveslot_publisher_open", p, [p, c]), ("serveslot_publish", ctypes.c_int, [p, c, sz]),
            ("serveslot_subscriber_open", p, [p, c]),
            ("serveslot_recv", ctypes.c_ssize_t, [p, ctypes.c_void_p, sz, u32]),
            ("serveslot_lost", ctypes.c_uint64, [p]),
            ("serveslot_next_event", ctypes.c_int, [p, ctypes.POINTER(Event), u32]),
            ("serveslot_status_get", ctypes.c_ssize_t, [p, ctypes.POINTER(Status), sz]),
        ]:
            f = getattr(L, name)
            f.restype, f.argtypes = res, args
        if L.serveslot_abi_version() != 1:
            raise RuntimeError("libserveslot: unexpected ABI version")
        self.h = L.serveslot_start(str(slots).encode(), str(state).encode())
        if not self.h:
            raise RuntimeError(self.error())

    def error(self):
        return self.L.serveslot_last_error().decode(errors="replace")

    def check(self, ptr):
        if not ptr:
            raise RuntimeError(self.error())
        return ptr

    def events(self):
        ev = Event()
        while self.L.serveslot_next_event(self.h, ctypes.byref(ev), 0) == 1:
            yield ev

    def status(self):
        arr = (Status * 16)()
        n = self.L.serveslot_status_get(self.h, arr, 16)
        return {arr[i].name.decode(): (arr[i].state, arr[i].pid, arr[i].restarts) for i in range(min(n, 16))}

    def stop(self):
        if self.h:
            self.L.serveslot_stop(self.h)
            self.h = None


# --- Plugins ---------------------------------------------------------------

def write_slots(slots, invert, gain):
    def slot(name, exec_, args, sub, pub):
        d = slots / name
        d.mkdir(parents=True, exist_ok=True)
        (d / "slot.toml").write_text(
            f'name = "{name}"\nversion = "1"\nexec = {json.dumps(str(exec_))}\nargs = {json.dumps(args)}\n\n'
            f'[[subscribe]]\ntopic = "{sub}"\nrecord_size = {RECORD}\n\n'
            f'[[publish]]\ntopic = "{pub}"\nrecord_size = {RECORD}\n')
        return d

    slot("invert", invert, ["app/frames", "fx/inverted"], "app/frames", "fx/inverted")
    # The sandbox lets a plugin read its own slot folder: script and SDK go there.
    d = slot("posterize", "posterize.py", ["fx/inverted", "fx/poster"], "fx/inverted", "fx/poster")
    shutil.copy(HERE / "posterize.py", d / "posterize.py")
    shutil.copy(HERE.parent.parent / "sdk/python/serveslot_plugin.py", d / "serveslot_plugin.py")
    slot("gain", gain, ["fx/poster", "fx/out", "0"], "fx/poster", "fx/out")


def pattern():
    """A 320x480 image of rings; frame n shows rows n..n+240 of it."""
    rows = []
    for y in range(H * 2):
        row = bytearray(W)
        for x in range(W):
            dx, dy = x - W // 2, (y % H) - H // 2
            row[x] = (((dx * dx + dy * dy) >> 6) * 9 + x // 2) & 0xFF
        rows.append(bytes(row))
    return b"".join(rows)


def pgm(pixels):
    return b"P5 %d %d 255\n" % (W, H) + pixels


# --- Window ----------------------------------------------------------------

class App:
    def __init__(self, root, host, args):
        self.root, self.host, self.args = root, host, args
        self.publ = host.check(host.L.serveslot_publisher_open(host.h, b"app/frames"))
        self.sub = host.check(host.L.serveslot_subscriber_open(host.h, b"fx/out"))
        self.buf = ctypes.create_string_buffer(RECORD)
        self.base = pattern()
        self.sent = self.received = 0
        self.seen = set()
        self.crashes, self.notices, self.restarts = [], [], []
        self.start = time.monotonic()
        self.received_after_crash = 0
        self.ticks = 0
        self.last_frame_t = None

        root.title("Serveslot desktop demo")
        top = tk.Frame(root)
        top.pack(padx=8, pady=8)
        self.src_img = tk.PhotoImage(width=W, height=H)
        self.out_img = tk.PhotoImage(width=W, height=H)
        tk.Label(top, text="Application (source)").grid(row=0, column=0)
        tk.Label(top, text="After invert (C) -> posterize (Python) -> gain (Rust)").grid(row=0, column=1)
        tk.Label(top, image=self.src_img).grid(row=1, column=0, padx=4)
        tk.Label(top, image=self.out_img).grid(row=1, column=1, padx=4)
        self.banner = tk.Label(root, text="", fg="white", bg="#2b2b2b", anchor="w", padx=8)
        self.banner.pack(fill="x", padx=8)
        row = tk.Frame(root)
        row.pack(fill="x", padx=8, pady=6)
        self.state_lbl = {}
        for name in PLUGINS:
            f = tk.Frame(row, bd=1, relief="groove", padx=6, pady=4)
            f.pack(side="left", padx=4)
            tk.Label(f, text=f"{name} ({LANG[name]})").pack()
            self.state_lbl[name] = tk.Label(f, text="...")
            self.state_lbl[name].pack()
            tk.Button(f, text="Crash", command=lambda n=name: self.crash(n)).pack()
        self.stats = tk.Label(root, text="", anchor="w")
        self.stats.pack(fill="x", padx=8, pady=(0, 8))
        root.protocol("WM_DELETE_WINDOW", self.quit)
        self.tick()

    def crash(self, name):
        st = self.host.status().get(name)
        if not st or st[0] != 1:
            return False
        os.kill(st[1], signal.SIGABRT)
        self.received_after_crash = 0
        self.crashes.append({"plugin": name, "t": round(time.monotonic() - self.start, 2), "pid": st[1]})
        return True

    def notify(self, text, error=True):
        self.banner.config(text=text, bg="#a33" if error else "#2b6b2b")
        self.notices.append({"t": round(time.monotonic() - self.start, 2), "text": text})
        if error and shutil.which("notify-send") and not self.args.auto:
            subprocess.Popen(["notify-send", "Serveslot", text], stderr=subprocess.DEVNULL)

    def tick(self):
        self.ticks += 1
        t = time.monotonic() - self.start
        # Publish the next frame.
        off = (self.sent % H) * W
        frame = self.base[off:off + W * H]
        rec = struct.pack("<QQ", self.sent, time.monotonic_ns()) + frame
        if self.host.L.serveslot_publish(self.publ, rec, len(rec)) == 0:
            self.sent += 1
            self.src_img.config(data=pgm(frame), format="PPM")
        # Show the newest processed frame.
        newest = None
        while (n := self.host.L.serveslot_recv(self.sub, self.buf, RECORD, 0)) > 0:
            seq, _ = struct.unpack_from("<QQ", self.buf.raw)
            self.seen.add(seq)
            self.received += 1
            newest = self.buf.raw[HEADER:n]
            if self.crashes:
                self.received_after_crash += 1
        if newest is not None:
            self.out_img.config(data=pgm(newest), format="PPM")
            self.last_frame_t = t
        for ev in self.host.events():
            name = ev.name.decode()
            if ev.kind == EXITED:
                how = f"signal {ev.signal}" if ev.signal else f"code {ev.exit_code}"
                self.notify(f"Plugin {name} ({LANG.get(name, '?')}) crashed ({how}); restarting it. The window is unaffected.")
            elif ev.kind == STARTED and ev.restarts > 0:
                self.restarts.append({"plugin": name, "t": round(t, 2), "restarts": ev.restarts})
                self.notify(f"Plugin {name} is back (restart {ev.restarts}).", error=False)
            elif ev.kind == FAILED:
                self.notify(f"Plugin {name} gave up: {ev.reason.decode(errors='replace')}")
        if self.ticks % 10 == 0:
            for name, (state, pid, restarts) in self.host.status().items():
                if name in self.state_lbl:
                    self.state_lbl[name].config(text=f"{STATE.get(state, state)} pid {pid}, restarts {restarts}")
            lost = self.host.L.serveslot_lost(self.sub)
            self.stats.config(text=f"sent {self.sent}  shown {self.received}  overwritten {lost}  "
                                   f"{self.received / max(t, 0.001):.1f} frames/s")
        if self.args.auto:
            self.drive(t)
        self.root.after(max(1, int(1000 / self.args.fps)), self.tick)

    def drive(self, t):
        """Headless run: crash each plugin in turn, then report."""
        i = len(self.crashes)
        if i < len(PLUGINS) and t >= self.args.crash_at + i * self.args.crash_gap:
            if not self.crash(PLUGINS[i]):
                self.crashes.append({"plugin": PLUGINS[i], "t": round(t, 2), "pid": None})
        if t >= self.args.auto:
            self.report(t)
            self.quit()

    def report(self, t):
        lost_seqs = [s for s in range(self.sent - int(self.args.fps)) if s not in self.seen]
        out = {
            "seconds": round(t, 2), "fps_target": self.args.fps, "frame": [W, H], "record_bytes": RECORD,
            "sent": self.sent, "received": self.received, "frames_per_s": round(self.received / t, 1),
            "lost": len(lost_seqs), "overwritten": self.host.L.serveslot_lost(self.sub),
            "crashes": self.crashes, "restarts": self.restarts, "notices": self.notices,
            "received_after_last_crash": self.received_after_crash,
            "last_frame_s_ago": None if self.last_frame_t is None else round(t - self.last_frame_t, 2),
            "window_alive": bool(self.root.winfo_exists()), "ticks": self.ticks,
            "status": {k: {"state": STATE.get(v[0], v[0]), "restarts": v[2]} for k, v in self.host.status().items()},
            "tk": tk.TkVersion, "display": os.environ.get("DISPLAY"),
        }
        Path(self.args.out).write_text(json.dumps(out, indent=1) + "\n")

    def quit(self):
        self.host.stop()
        self.root.destroy()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--lib", required=True, help="libserveslot.so")
    ap.add_argument("--invert", required=True, help="built invert.c")
    ap.add_argument("--gain", required=True, help="serveslot-demo-relay")
    ap.add_argument("--fps", type=float, default=30)
    ap.add_argument("--auto", type=float, help="run this many seconds without a person, then exit")
    ap.add_argument("--crash-at", type=float, default=5)
    ap.add_argument("--crash-gap", type=float, default=5)
    ap.add_argument("--out", default="desktop-demo.json")
    a = ap.parse_args()
    work = Path(tempfile.mkdtemp(prefix="serveslot-desktop-"))
    try:
        write_slots(work / "slots", Path(a.invert).resolve(), Path(a.gain).resolve())
        host = Serveslot(Path(a.lib).resolve(), work / "slots", work / "state")
        root = tk.Tk()
        App(root, host, a)
        root.mainloop()
        host.stop()
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
