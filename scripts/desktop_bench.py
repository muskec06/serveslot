#!/usr/bin/env python3
"""Desktop chain: shared memory (Serveslot) against Unix sockets (faz-6/04b;
zero copy on the shared-memory side since faz-9/06a).

The same three filters (invert.c, posterize.py, serveslot-demo-relay) and
the same driver (this Python process) move the same frames at the same rate,
once through a Serveslot host embedded with the C ABI (rings in shared
memory) and once through a chain of Unix stream sockets (each filter's
--stdio mode: u32 length + record). Per run: frames delivered, frames lost,
latency (driver send -> driver receive, same clock) p50/p99, achieved
frames/s and CPU of every process involved (driver included).

Three transports: shared memory with lossy rings (a slow stage loses old
frames), shared memory with lossless rings (faz-7/01c: a slow stage holds
back the one before it, up to the driver's publish), and the socket chain
(a slow stage slows the sender). Lost frames are reported for each. Every filter does one
read, its work and one write per frame in both modes. On shared memory the
filters and the driver read and write records in place (borrow / loan): the
driver writes each frame into the ring slot and reads only the header of
what comes back; on sockets it builds each frame and reads all of it, as
the bytes have to cross the kernel.

  python3 scripts/desktop_bench.py [--bin target/release] [--seconds 15] [--out result.json]
"""

import argparse
import datetime
import json
import os
import platform
import socket
import statistics
import struct
import subprocess
import sys
import tempfile
import threading
import time
import ctypes
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "examples/desktop"))
from chain import HEADER, Serveslot, write_slots  # noqa: E402

CONFIGS = [  # width, height, frames/s
    (320, 240, 30),
    (1280, 720, 30),
    (1920, 1080, 30),
    (1920, 1080, 60),
    (1920, 1080, 1000),  # as fast as the chain goes: capacity
]
TICK = os.sysconf("SC_CLK_TCK")


def cpu_s(pids):
    total = 0
    for p in pids:
        try:
            f = Path(f"/proc/{p}/stat").read_text()
            rest = f[f.rindex(")") + 2:].split()
            total += int(rest[11]) + int(rest[12])
        except (OSError, ValueError):
            pass
    return total / TICK


def pattern(w, h):
    row = bytes((x * 7) & 0xFF for x in range(w))
    return row * (h * 2)


class Run:
    """Paced sender + receiver threads around a transport."""

    def __init__(self, w, h, fps, seconds):
        self.w, self.h, self.fps, self.seconds = w, h, fps, seconds
        self.record = HEADER + w * h
        self.base = pattern(w, h)
        self.lat, self.seen, self.sent = [], set(), 0
        self.stop = threading.Event()  # the sender's
        self.done = threading.Event()  # the receiver's, after the drain

    def frame(self, seq):
        off = (seq % self.h) * self.w
        return struct.pack("<QQ", seq, time.monotonic_ns()) + self.base[off:off + self.w * self.h]

    def receive(self, rec_header):
        seq, t = struct.unpack_from("<QQ", rec_header)
        self.lat.append((time.monotonic_ns() - t) / 1e6)
        self.seen.add(seq)

    def sender(self, send):
        start = time.monotonic()
        k = 0
        while not self.stop.is_set():
            target = start + k / self.fps
            d = target - time.monotonic()
            if d > 0:
                time.sleep(d)
            send(k)
            k += 1
            self.sent = k

    def measure(self, send, recv_loop, pids, warm):
        # Warm-up: until frames come back.
        rx = threading.Thread(target=recv_loop, daemon=True)
        rx.start()
        tx = threading.Thread(target=self.sender, args=(send,), daemon=True)
        tx.start()
        end = time.monotonic() + 15
        while not self.seen and time.monotonic() < end:
            time.sleep(0.05)
        time.sleep(warm)
        sent0, seen0, lat0 = self.sent, len(self.seen), len(self.lat)
        c0, t0 = cpu_s(pids()), time.monotonic()
        time.sleep(self.seconds)
        c1, t1 = cpu_s(pids()), time.monotonic()
        sent1, seen1, lat = self.sent, len(self.seen), self.lat[lat0:]
        self.stop.set()
        tx.join(timeout=5)
        # Lost = frames sent in the window that never came back; frames still
        # in flight when the window closed get a moment to arrive (else a
        # chain that keeps up would show the one in flight as lost).
        window = range(sent0, sent1)
        drain_end = time.monotonic() + 3
        while time.monotonic() < drain_end and any(i not in self.seen for i in window[-64:]):
            time.sleep(0.05)
        lost = sum(1 for i in window if i not in self.seen)
        self.done.set()
        el = t1 - t0
        lat.sort()

        def pct(p):
            return round(lat[min(len(lat) - 1, int(p * len(lat)))], 3) if lat else None

        return {"seconds": round(el, 2), "sent": sent1 - sent0, "delivered": seen1 - seen0,
                "lost": lost,
                "sent_per_s": round((sent1 - sent0) / el, 1), "delivered_per_s": round((seen1 - seen0) / el, 1),
                "latency_ms_p50": pct(0.5), "latency_ms_p99": pct(0.99),
                "latency_ms_mean": round(statistics.fmean(lat), 3) if lat else None,
                "cpu_percent_of_one_core": round(100 * (c1 - c0) / el, 1),
                "cpu_ms_per_delivered_frame": round(1000 * (c1 - c0) / max(1, seen1 - seen0), 3)}


def shm_run(bins, invert, w, h, fps, seconds, warm, work, lossless=False):
    r = Run(w, h, fps, seconds)
    tag = f"{w}x{h}-{fps}-{'lossless' if lossless else 'lossy'}"
    slots = work / f"slots-{tag}"
    write_slots(slots, invert, bins / "serveslot-demo-relay", record=r.record, lossless=lossless)
    host = Serveslot(bins / "libserveslot.so", slots, work / f"state-{tag}",
                     lossless=("app/frames",) if lossless else ())
    L = host.L
    publ = host.check(L.serveslot_publisher_open(host.h, b"app/frames"))
    sub = host.check(L.serveslot_subscriber_open(host.h, b"fx/out"))
    # Lossless: a publish waits for room like a blocking socket write; in
    # slices, so the sender notices the end of the run.
    L.serveslot_publisher_set_timeout(publ, 100)
    # Zero copy (faz-9/06a): the frame is written straight into the ring
    # slot (header, then the pixels from the pattern: one copy, where the
    # socket path builds the frame and the kernel copies it), and only the
    # header of a returned frame is read, where it lies.
    base = ctypes.create_string_buffer(r.base, len(r.base))
    base_addr, pixels = ctypes.addressof(base), r.w * r.h
    slot, ptr, n = ctypes.c_void_p(), ctypes.c_void_p(), ctypes.c_size_t()

    def send(seq):
        while True:
            got = L.serveslot_publish_begin(publ, r.record, ctypes.byref(slot))
            if got == 0:
                break
            if got < 0 or r.stop.is_set():
                return
        ctypes.memmove(slot.value, struct.pack("<QQ", seq, time.monotonic_ns()), HEADER)
        ctypes.memmove(slot.value + HEADER, base_addr + (seq % r.h) * r.w, pixels)
        L.serveslot_publish_commit(publ)

    def recv_loop():
        while not r.done.is_set():
            if L.serveslot_recv_begin(sub, ctypes.byref(ptr), ctypes.byref(n), 100) == 1:
                head = ctypes.string_at(ptr.value, HEADER)
                if L.serveslot_recv_end(sub) == 1:
                    r.receive(head)

    def pids():
        return [os.getpid()] + [v[1] for v in host.status().values() if v[1]]

    try:
        res = r.measure(send, recv_loop, pids, warm)
        res["overwritten_at_app"] = L.serveslot_lost(sub)
        return res
    finally:
        r.stop.set()
        r.done.set()
        time.sleep(0.2)
        host.stop()


def socket_run(bins, invert, w, h, fps, seconds, warm):
    r = Run(w, h, fps, seconds)
    links = [socket.socketpair(socket.AF_UNIX, socket.SOCK_STREAM) for _ in range(4)]
    cmds = [[str(invert), "--stdio"],
            [sys.executable, str(ROOT / "examples/desktop/posterize.py"), "--stdio"],
            [str(bins / "serveslot-demo-relay"), "--stdio"]]
    procs = []
    for i, cmd in enumerate(cmds):
        procs.append(subprocess.Popen(cmd, stdin=links[i][1].fileno(), stdout=links[i + 1][0].fileno()))
    for i in range(4):
        if i < 3:
            links[i][1].close()
        if i > 0:
            links[i][0].close()
    tx_sock, rx_sock = links[0][0], links[3][1]

    def send(seq):
        rec = r.frame(seq)
        tx_sock.sendall(struct.pack("<I", len(rec)) + rec)

    def read_exact(view):
        while view:
            n = rx_sock.recv_into(view)
            if not n:
                return False
            view = view[n:]
        return True

    buf = bytearray(r.record)
    head = bytearray(4)

    def recv_loop():
        rx_sock.settimeout(0.5)
        while not r.done.is_set():
            try:
                if not read_exact(memoryview(head)):
                    return
                n = struct.unpack("<I", head)[0]
                if not read_exact(memoryview(buf)[:n]):
                    return
            except (TimeoutError, OSError):
                continue
            r.receive(bytes(buf[:HEADER]))

    try:
        return r.measure(send, recv_loop, lambda: [os.getpid()] + [p.pid for p in procs], warm)
    finally:
        r.stop.set()
        r.done.set()
        tx_sock.close()
        for p in procs:
            p.kill()
            p.wait()
        rx_sock.close()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin")
    ap.add_argument("--seconds", type=float, default=15)
    ap.add_argument("--warm", type=float, default=2)
    ap.add_argument("--out")
    a = ap.parse_args()
    if not a.bin:
        subprocess.run(["cargo", "build", "-q", "--release", "--locked", "-p", "serveslot"], cwd=ROOT, check=True)
    bins = Path(a.bin or ROOT / "target/release").resolve()
    rows = []
    with tempfile.TemporaryDirectory(prefix="serveslot-dbench-") as work:
        work = Path(work)
        invert = work / "invert"
        subprocess.run(["cc", "-O2", "-I", str(ROOT / "sdk/c"), "-o", str(invert),
                        str(ROOT / "examples/desktop/invert.c")], check=True)
        for w, h, fps in CONFIGS:
            row = {"frame": [w, h], "record_bytes": HEADER + w * h, "fps_target": fps}
            row["shared_memory"] = shm_run(bins, invert, w, h, fps, a.seconds, a.warm, work)
            row["shared_memory_lossless"] = shm_run(bins, invert, w, h, fps, a.seconds, a.warm, work, True)
            row["unix_socket"] = socket_run(bins, invert, w, h, fps, a.seconds, a.warm)
            parts = []
            for k, label in (("shared_memory", "shm"), ("shared_memory_lossless", "shm-lossless"),
                             ("unix_socket", "socket")):
                x = row[k]
                parts.append(f"{label} {x['delivered_per_s']}/s p50 {x['latency_ms_p50']} p99 {x['latency_ms_p99']} ms "
                             f"cpu {x['cpu_ms_per_delivered_frame']} ms/frame lost {x['lost']}")
            print(f"{w}x{h}@{fps}: " + " | ".join(parts), flush=True)
            rows.append(row)
    cpu = next((l.split(":", 1)[1].strip() for l in Path("/proc/cpuinfo").read_text().splitlines()
                if l.lower().startswith(("model name", "cpu model"))), None)
    res = {"check": "desktop-bench", "date": datetime.date.today().isoformat(),
           "machine": {"arch": platform.machine(), "kernel": platform.release(), "cpu": cpu, "cpus": os.cpu_count()},
           "python": platform.python_version(), "seconds_per_run": a.seconds, "warm_up_s": a.warm,
           "chain": "invert (C) -> posterize (Python) -> gain (Rust); driver in Python",
           "settings": {"shared_memory": "Serveslot embedded host (C ABI), lossy rings of default capacity, "
                                         "plugins under the embedded defaults; every stage reads and writes "
                                         "in place (serveslot_publish_begin / serveslot_recv_begin, "
                                         "ssp_*_begin, Topic.borrow/loan, Subscriber::borrow_timeout/loan)",
                        "shared_memory_lossless": "same, every topic lossless (serveslot_start_lossless for "
                                                  "app/frames, lossless = true in each filter's publish); the "
                                                  "driver's publish waits for room in 100 ms slices",
                        "unix_socket": "socketpair(AF_UNIX, SOCK_STREAM) per link, default buffers, "
                                       "u32 length framing, blocking"},
           "runs": rows}
    if a.out:
        Path(a.out).write_text(json.dumps(res, indent=1) + "\n")


if __name__ == "__main__":
    main()
