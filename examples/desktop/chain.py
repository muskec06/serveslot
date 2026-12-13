"""The desktop demo's plugin chain, shared by app.py (the window) and
scripts/desktop_bench.py (the shared-memory vs socket comparison):

    app --app/frames--> invert (C) --fx/inverted--> posterize (Python)
        --fx/poster--> gain (Rust) --fx/out--> app

With lossless=True every topic of the chain is lossless: a slow stage
holds back the one before it, up to the application's own publisher
(back-pressure, as a socket chain has) instead of overwriting frames.

Records are a 16-byte header (seq u64, monotonic time ns u64) followed by
grey pixels. The host is driven through the C ABI of libserveslot
(ctypes; crates/serveslot/include/serveslot.h).
"""

import ctypes
import json
import shutil
from pathlib import Path

HERE = Path(__file__).resolve().parent
W, H, HEADER = 320, 240, 16
RECORD = HEADER + W * H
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
    def __init__(self, lib, slots, state, lossless=()):
        L = self.L = ctypes.CDLL(str(lib))
        p, c, u32, sz = ctypes.c_void_p, ctypes.c_char_p, ctypes.c_uint32, ctypes.c_size_t
        for name, res, args in [
            ("serveslot_abi_version", u32, []), ("serveslot_last_error", c, []),
            ("serveslot_start", p, [c, c]), ("serveslot_stop", None, [p]),
            ("serveslot_start_lossless", p, [c, c, ctypes.POINTER(c)]),
            ("serveslot_publisher_set_timeout", ctypes.c_int, [p, u32]),
            ("serveslot_publisher_open", p, [p, c]), ("serveslot_publish", ctypes.c_int, [p, c, sz]),
            ("serveslot_subscriber_open", p, [p, c]),
            ("serveslot_recv", ctypes.c_ssize_t, [p, ctypes.c_void_p, sz, u32]),
            ("serveslot_lost", ctypes.c_uint64, [p]),
            # Zero copy (faz-9/05).
            ("serveslot_publish_begin", ctypes.c_int, [p, sz, ctypes.POINTER(ctypes.c_void_p)]),
            ("serveslot_publish_commit", ctypes.c_int, [p]),
            ("serveslot_publish_abort", None, [p]),
            ("serveslot_recv_begin", ctypes.c_int,
             [p, ctypes.POINTER(ctypes.c_void_p), ctypes.POINTER(sz), u32]),
            ("serveslot_recv_end", ctypes.c_int, [p]),
            ("serveslot_next_event", ctypes.c_int, [p, ctypes.POINTER(Event), u32]),
            ("serveslot_status_get", ctypes.c_ssize_t, [p, ctypes.POINTER(Status), sz]),
        ]:
            f = getattr(L, name)
            f.restype, f.argtypes = res, args
        if L.serveslot_abi_version() != 1:
            raise RuntimeError("libserveslot: unexpected ABI version")
        if lossless:
            topics = (c * (len(lossless) + 1))(*[t.encode() for t in lossless], None)
            self.h = L.serveslot_start_lossless(str(slots).encode(), str(state).encode(), topics)
        else:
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

def write_slots(slots, invert, gain, record=RECORD, lossless=False):
    flow = "lossless = true\n" if lossless else ""

    def slot(name, exec_, args, sub, pub):
        d = slots / name
        d.mkdir(parents=True, exist_ok=True)
        (d / "slot.toml").write_text(
            f'name = "{name}"\nversion = "1"\nexec = {json.dumps(str(exec_))}\nargs = {json.dumps(args)}\n\n'
            f'[[subscribe]]\ntopic = "{sub}"\nrecord_size = {record}\n\n'
            f'[[publish]]\ntopic = "{pub}"\nrecord_size = {record}\n{flow}')
        return d

    slot("invert", invert, ["app/frames", "fx/inverted"], "app/frames", "fx/inverted")
    # The sandbox lets a plugin read its own slot folder: script and SDK go there.
    d = slot("posterize", "posterize.py", ["fx/inverted", "fx/poster"], "fx/inverted", "fx/poster")
    shutil.copy(HERE / "posterize.py", d / "posterize.py")
    shutil.copy(HERE.parent.parent / "sdk/python/serveslot_plugin.py", d / "serveslot_plugin.py")
    slot("gain", gain, ["fx/poster", "fx/out", "0"], "fx/poster", "fx/out")
