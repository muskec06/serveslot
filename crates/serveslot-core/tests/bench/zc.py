#!/usr/bin/env python3
"""Zero-copy baseline (faz-9/01, 04, 06b), Python SDK side.

`zc.py pub|sub <size> <n> [copy|inplace|touch-copy|touch-inplace]` on topic
"z" (inplace: Topic.loan / Topic.borrow). copy / inplace move the record
only: the producer changes the first 8 bytes of a prepared buffer, the
consumer reads the first 8 bytes (summing every word in Python would
measure the interpreter, not the transport). touch-*: the producer writes
the whole record (copy of a prepared template), the consumer runs CRC-32
over all of it (zlib, C speed) — a workload that touches every byte.
`zc.py sockpub|socksub <path> <size> <n>`: the touch workload over a Unix
stream socket (u32 length + record), no runtime.
Prints `zc <role> <mode> size=<n> n=<n> secs=<wall> cpu_ms=<cpu> sum=<x>`.
serveslot_plugin.py (sdk/python) must sit next to this file for pub/sub."""

import resource
import socket
import struct
import sys
import time
import zlib


def cpu_ms():
    u = resource.getrusage(resource.RUSAGE_SELF)
    return int((u.ru_utime + u.ru_stime) * 1000)


def report(role, mode, size, n, secs, s):
    print(f"zc {role} {mode} size={size} n={n} secs={secs:.6f} cpu_ms={cpu_ms()} sum={s}", flush=True)


def template(size):
    return bytes(i & 0xFF for i in range(256)) * (size // 256) + bytes(size % 256)


def read_exact(conn, view):
    got = 0
    while got < len(view):
        k = conn.recv_into(view[got:])
        if k == 0:
            raise EOFError
        got += k


def socket_role(role, path, size, n):
    tmpl = template(size)
    buf = bytearray(size)
    if role == "socksub":
        srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        srv.bind(path)
        srv.listen(1)
        print("ready zc socksub", flush=True)
        conn, _ = srv.accept()
        hdr, view, s, t0 = bytearray(4), memoryview(buf), 0, None
        for _ in range(n):
            read_exact(conn, memoryview(hdr))
            (k,) = struct.unpack("<I", hdr)
            read_exact(conn, view[:k])
            if t0 is None:
                t0 = time.monotonic()
            s = zlib.crc32(view[:k], s)
        report(role, "socket", size, n, time.monotonic() - t0, s)
        return
    conn = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    end = time.monotonic() + 10
    while True:
        try:
            conn.connect(path)
            break
        except OSError:
            if time.monotonic() > end:
                raise
            time.sleep(0.02)
    hdr = struct.pack("<I", size)
    t0 = time.monotonic()
    for _ in range(n):
        buf[:] = tmpl
        conn.sendall(hdr)
        conn.sendall(buf)
    report(role, "socket", size, n, time.monotonic() - t0, 0)
    conn.close()


def main():
    role = sys.argv[1]
    if role in ("sockpub", "socksub"):
        socket_role(role, sys.argv[2], int(sys.argv[3]), int(sys.argv[4]))
        return
    import serveslot_plugin

    size, n = int(sys.argv[2]), int(sys.argv[3])
    mode = sys.argv[4] if len(sys.argv) > 4 else "copy"
    c = serveslot_plugin.Client()
    if role == "pub":
        t = c.publish("z")
        time.sleep(1.5)  # readers join first
        buf, tmpl = bytearray(size), template(size)
        t0 = time.monotonic()
        for i in range(n):
            if mode == "inplace":
                with t.loan(size) as mv:
                    struct.pack_into("<Q", mv, 0, i)
            elif mode == "touch-inplace":
                with t.loan(size) as mv:
                    mv[:] = tmpl
            elif mode == "touch-copy":
                buf[:] = tmpl
                t.send(buf)
            else:
                struct.pack_into("<Q", buf, 0, i)
                t.send(buf)
        report("pub", mode, size, n, time.monotonic() - t0, 0)
    else:
        t = c.subscribe("z")
        print("ready zc sub", flush=True)
        s, t0 = 0, None
        for _ in range(n):
            if mode == "inplace":
                with t.borrow() as mv:
                    (v,) = struct.unpack_from("<Q", mv)
            elif mode == "touch-inplace":
                with t.borrow() as mv:
                    v = zlib.crc32(mv)
            elif mode == "touch-copy":
                v = zlib.crc32(t.recv())
            else:
                (v,) = struct.unpack_from("<Q", t.recv())
            if t0 is None:
                t0 = time.monotonic()
            s += v
        report("sub", mode, size, n, time.monotonic() - t0, s)
        t.close()
    while True:
        time.sleep(3600)


if __name__ == "__main__":
    main()
