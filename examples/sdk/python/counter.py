#!/usr/bin/env python3
"""Example Python plugin, mirror of examples/c/counter.c.

`counter.py pub <topic> <interval-us>` publishes u64 0, 1, 2, ... forever;
`counter.py sub <topic> <n>` reads n records and prints a summary line.
serveslot_plugin.py (sdk/python) must sit next to this file.
"""

import struct
import sys
import time

import serveslot_plugin


def main():
    mode, topic, arg = sys.argv[1], sys.argv[2], int(sys.argv[3])
    c = serveslot_plugin.Client()
    if mode == "pub":
        t = c.publish(topic)
        print(f"ready py pub {c.name}", flush=True)
        i = 0
        while True:
            t.send(struct.pack("<Q", i))
            i += 1
            time.sleep(arg / 1e6)
    t = c.subscribe(topic)
    print(f"ready py sub {c.name}", flush=True)
    first = prev = None
    gaps = 0
    for _ in range(arg):
        (v,) = struct.unpack("<Q", t.recv()[:8])
        if first is None:
            first = v
        elif v != prev + 1:
            gaps += 1
        prev = v
    print(f"summary py n={arg} first={first} last={prev} gaps={gaps} lost={t.lost}", flush=True)
    t.close()  # a lossless reader stops holding back the publisher
    while True:
        time.sleep(3600)


if __name__ == "__main__":
    main()
