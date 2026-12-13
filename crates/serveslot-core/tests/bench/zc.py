#!/usr/bin/env python3
"""Zero-copy baseline (faz-9/01, 04), Python SDK side: `zc.py pub|sub <size>
<n> [copy|inplace]` on topic "z" (inplace: Topic.loan / Topic.borrow).
Python moves the record only: the producer changes the first
8 bytes of a prepared buffer, the consumer reads the first 8 bytes (summing
every word in Python would measure the interpreter, not the transport).
Prints `zc <role> <mode> size=<n> n=<n> secs=<wall> cpu_ms=<cpu> sum=<x>`.
serveslot_plugin.py (sdk/python) must sit next to this file."""

import resource
import struct
import sys
import time

import serveslot_plugin


def cpu_ms():
    u = resource.getrusage(resource.RUSAGE_SELF)
    return int((u.ru_utime + u.ru_stime) * 1000)


def main():
    role, size, n = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    mode = sys.argv[4] if len(sys.argv) > 4 else "copy"
    c = serveslot_plugin.Client()
    if role == "pub":
        t = c.publish("z")
        time.sleep(1.5)  # readers join first
        buf = bytearray(size)
        t0 = time.monotonic()
        for i in range(n):
            if mode == "inplace":
                with t.loan(size) as mv:
                    struct.pack_into("<Q", mv, 0, i)
                continue
            struct.pack_into("<Q", buf, 0, i)
            t.send(buf)
        print(f"zc pub {mode} size={size} n={n} secs={time.monotonic() - t0:.6f} cpu_ms={cpu_ms()} sum=0", flush=True)
    else:
        t = c.subscribe("z")
        print("ready zc sub", flush=True)
        s, t0 = 0, None
        for _ in range(n):
            if mode == "inplace":
                with t.borrow() as mv:
                    (v,) = struct.unpack_from("<Q", mv)
            else:
                (v,) = struct.unpack_from("<Q", t.recv())
            if t0 is None:
                t0 = time.monotonic()
            s += v
        print(f"zc sub {mode} size={size} n={n} secs={time.monotonic() - t0:.6f} cpu_ms={cpu_ms()} sum={s}", flush=True)
        t.close()
    while True:
        time.sleep(3600)


if __name__ == "__main__":
    main()
