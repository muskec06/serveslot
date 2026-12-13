#!/usr/bin/env python3
"""Desktop demo plugin (Python): reduces a grey frame to four levels.
Records are a 16-byte header (seq u64, time u64) followed by the pixels;
the header is kept. serveslot_plugin.py (sdk/python) sits next to this file.

`posterize.py <in-topic> <out-topic>`; `posterize.py --stdio` reads and
writes the same records framed as u32 length (little-endian) + bytes on
stdin/stdout, for the socket comparison (scripts/desktop_bench.py).
"""

import struct
import sys

LEVELS = bytes(min(255, (v // 64) * 85) for v in range(256))


def read_into(f, view):
    while view:
        n = f.readinto(view)
        if not n:
            return False
        view = view[n:]
    return True


def stdio():
    # Same work per record as the shared-memory path: one read, one
    # translate of the whole record, one write (header and pixels).
    src, dst = open(0, "rb", buffering=0, closefd=False), open(1, "wb", buffering=0, closefd=False)
    head = bytearray(4)
    while read_into(src, memoryview(head)):
        (n,) = struct.unpack("<I", head)
        rec = bytearray(n)
        if not read_into(src, memoryview(rec)):
            return
        # The whole record is translated; the original header goes out.
        out = rec.translate(LEVELS)
        for part in (head + rec[:16], memoryview(out)[16:]):
            while part:
                part = part[dst.write(part):]


def main():
    if sys.argv[1:] == ["--stdio"]:
        return stdio()
    import serveslot_plugin

    src, dst = sys.argv[1], sys.argv[2]
    c = serveslot_plugin.Client()
    sub, pub = c.subscribe(src), c.publish(dst)
    print(f"posterize ready: {src} -> {dst}", flush=True)
    while True:
        # Borrow the input record and write the output into the lent slot
        # (faz-9/06a). bytes.translate needs a bytes object, so the record is
        # still read once into one: the same three passes as recv + send.
        with sub.borrow() as rec:
            if rec is None or len(rec) <= 16:
                continue
            data = rec.tobytes()
            if not sub.intact():
                continue  # overwritten while read (lossy topic)
        with pub.loan(len(data)) as out:
            out[:16] = data[:16]
            out[16:] = memoryview(data.translate(LEVELS))[16:]


if __name__ == "__main__":
    main()
