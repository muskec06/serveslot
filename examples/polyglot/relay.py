#!/usr/bin/env python3
"""Python relay plugin (faz-1/05), mirror of relay.c.

`relay.py <in-topic> <out-topic> <tag-index> <tag>` forwards every record,
writing byte <tag> at <tag-index> and checking the body (every byte after
offset 24 == seq as u8). edgeslot.py (pinned Edgeslot rev, see
scripts/sdk_path.sh) must sit next to this file.
"""

import sys

import edgeslot


def main():
    src, dst, at, tag = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4], 0)
    if not 16 <= at < 24:
        sys.exit("relay.py: tag index must be 16..23")
    c = edgeslot.Client()
    sub, pub = c.subscribe(src), c.publish(dst)
    print(f"ready py relay {c.name}: {src} -> {dst}", flush=True)
    n = bad = 0
    while True:
        rec = sub.recv()
        if rec is None:
            continue
        rec = bytearray(rec)
        if rec[24:] != bytes([rec[0]]) * (len(rec) - 24):
            bad += 1
        rec[at] = tag
        pub.send(bytes(rec))
        n += 1
        if n % 1000 == 0:
            print(f"relayed {n} bad {bad} lost {sub.lost}", flush=True)


if __name__ == "__main__":
    main()
