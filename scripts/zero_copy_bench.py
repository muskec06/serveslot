#!/usr/bin/env python3
"""Zero-copy baseline (faz-9/01): the cost of moving large records (64 KB,
1 MB, 4 MB) through each SDK against a Unix socket, on this machine.

Runs crates/serveslot-core/tests/zero_copy.rs (release build, ignored test)
and adds the machine and the ratios the faz-9 targets refer to. Linux only.
Paths (same work on every Rust/C path: the producer fills every byte, the
consumer sums every u64 word; Python moves the record only):
  rust-copy     Publisher::send / Subscriber::recv (copies in and out)
  rust-inplace  Publisher::send_with / Subscriber::recv_with (no copy)
  rust-loan     Publisher::loan / Subscriber::borrow_timeout (no copy, faz-9/02)
  c-copy        ssp_send / ssp_recv
  python-copy   send / recv (bytes)
  socket-rust   u32 length + record over a Unix stream socket (Rust)
All runtime paths use a lossless topic (capacity 8): nothing is lost, the
slower side sets the pace.

  python3 scripts/zero_copy_bench.py [--bytes 2147483648] [--out results/<date>-<arch>-kopyasiz-taban.json]
"""

import argparse
import datetime
import json
import os
import platform
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def cpu_model():
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                return line.split(":", 1)[1].strip()
    except OSError:
        pass
    return platform.processor() or None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bytes", type=int, default=2 << 30, help="bytes moved per case")
    ap.add_argument("--sizes", default="65536,1048576,4194304")
    ap.add_argument("--out", type=Path)
    a = ap.parse_args()
    with tempfile.NamedTemporaryFile(suffix=".jsonl", delete=False) as f:
        lines_file = f.name
    env = dict(os.environ, SERVESLOT_ZC_OUT=lines_file, SERVESLOT_ZC_BYTES=str(a.bytes), SERVESLOT_ZC_SIZES=a.sizes)
    r = subprocess.run(["cargo", "test", "--release", "--locked", "-p", "serveslot-core", "--test", "zero_copy",
                        "--", "--ignored", "--nocapture"], cwd=ROOT, env=env, capture_output=True, text=True)
    if r.returncode != 0:
        sys.stderr.write(r.stdout[-3000:] + r.stderr[-3000:])
        sys.exit(1)
    cases = [json.loads(x) for x in Path(lines_file).read_text().splitlines() if x.strip()]
    os.unlink(lines_file)
    ratios = {}
    for size in sorted({c["size"] for c in cases}):
        by = {c["path"]: c for c in cases if c["size"] == size}
        def cpu(p):
            return (by.get(p) or {}).get("cpu_us_per_record", {}).get("total")
        def tput(p):
            return (by.get(p) or {}).get("mb_per_s")
        ratios[str(size)] = {
            "inplace_vs_copy_throughput": round(tput("rust-inplace") / tput("rust-copy"), 3) if tput("rust-copy") else None,
            "inplace_vs_copy_cpu": round(cpu("rust-inplace") / cpu("rust-copy"), 3) if cpu("rust-copy") else None,
            "loan_vs_copy_throughput": round(tput("rust-loan") / tput("rust-copy"), 3) if tput("rust-copy") and tput("rust-loan") else None,
            "loan_vs_inplace_throughput": round(tput("rust-loan") / tput("rust-inplace"), 3) if tput("rust-inplace") and tput("rust-loan") else None,
            "loan_vs_copy_cpu": round(cpu("rust-loan") / cpu("rust-copy"), 3) if cpu("rust-copy") and cpu("rust-loan") else None,
            "loan_vs_socket_throughput": round(tput("rust-loan") / tput("socket-rust"), 3) if tput("socket-rust") and tput("rust-loan") else None,
            "copy_vs_socket_throughput": round(tput("rust-copy") / tput("socket-rust"), 3) if tput("socket-rust") else None,
            "inplace_vs_socket_throughput": round(tput("rust-inplace") / tput("socket-rust"), 3) if tput("socket-rust") else None,
            "c_copy_vs_socket_throughput": round(tput("c-copy") / tput("socket-rust"), 3) if tput("socket-rust") else None,
            "python_copy_vs_socket_throughput": round(tput("python-copy") / tput("socket-rust"), 3) if tput("socket-rust") else None,
        }
    out = {
        "check": "zero-copy-baseline",
        "step": "faz-9/02",
        "date": datetime.date.today().isoformat(),
        "machine": {"arch": platform.machine(), "cpu": cpu_model(), "cpus": os.cpu_count(),
                    "kernel": platform.release(), "python": platform.python_version()},
        "bytes_per_case": a.bytes,
        "note": "CPU is user+system of each whole process (10 ms clock ticks, includes start and a 1.5 s idle wait); "
                "Python paths move the record only, Rust/C paths fill and read every byte",
        "ratios": ratios,
        "cases": cases,
    }
    text = json.dumps(out, indent=1) + "\n"
    if a.out:
        a.out.write_text(text)
    for size, rt in ratios.items():
        print(size, json.dumps(rt))
    for c in cases:
        print(f"{c['path']:13} {c['size']:>8} {c['mb_per_s']:>9.1f} MB/s  cpu {c['cpu_us_per_record']['total']} us/record")


if __name__ == "__main__":
    main()
