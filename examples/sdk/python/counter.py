#!/usr/bin/env python3
"""Example Python plugin, mirror of examples/c/counter.c.

`counter.py pub <topic> <interval-us>` publishes u64 0, 1, 2, ... forever;
`counter.py sub <topic> <n>` reads n records and prints a summary line.
`lend-pub` and `lend` do the same without copies: the record is written
and read in place in the ring (`Topic.loan` / `Topic.borrow`).
serveslot_plugin.py (sdk/python) must sit next to this file.
"""

import struct
import sys
import time

import serveslot_plugin


def main():
    mode, topic, arg = sys.argv[1], sys.argv[2], int(sys.argv[3])
    c = serveslot_plugin.Client()
    if mode in ("pub", "lend-pub"):
        t = c.publish(topic)
        print(f"ready py pub {c.name}", flush=True)
        i = 0
        while True:
            if mode == "lend-pub":
                with t.loan(8) as mv:
                    struct.pack_into("<Q", mv, 0, i)  # written in place
            else:
                t.send(struct.pack("<Q", i))
            i += 1
            time.sleep(arg / 1e6)
    t = c.subscribe(topic)
    print(f"ready py sub {c.name}", flush=True)
    first = prev = None
    gaps = 0
    done = 0
    while done < arg:
        if mode == "lend":
            with t.borrow() as mv:
                # Copy what we use: the bytes stay in shared memory.
                (v,) = struct.unpack("<Q", bytes(mv[:8]).ljust(8, b"\0"))
                if not t.intact():
                    continue  # overwritten while read: counted in lost
        else:
            (v,) = struct.unpack("<Q", t.recv()[:8])
        done += 1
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
