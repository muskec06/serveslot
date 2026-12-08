#!/usr/bin/env python3
"""Desktop demo plugin (Python): reduces a grey frame to four levels.
Records are a 16-byte header (seq u64, time u64) followed by the pixels;
the header is kept. serveslot_plugin.py (sdk/python) sits next to this file.

`posterize.py <in-topic> <out-topic>`
"""

import sys

import serveslot_plugin

LEVELS = bytes(min(255, (v // 64) * 85) for v in range(256))


def main():
    src, dst = sys.argv[1], sys.argv[2]
    c = serveslot_plugin.Client()
    sub, pub = c.subscribe(src), c.publish(dst)
    print(f"posterize ready: {src} -> {dst}", flush=True)
    while True:
        rec = sub.recv()
        if rec is None or len(rec) <= 16:
            continue
        pub.send(rec[:16] + rec[16:].translate(LEVELS))


if __name__ == "__main__":
    main()
