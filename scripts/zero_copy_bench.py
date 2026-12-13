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
  rust-loan-call  rust-loan with fill / sum behind a non-inlined call (faz-9/07)
  c-copy        ssp_send / ssp_recv
  c-inplace     ssp_send_begin+commit / ssp_recv_begin+end (no copy, faz-9/03)
  python-copy   send / recv (bytes)
  python-inplace  Topic.loan / Topic.borrow (memoryview, faz-9/04)
  socket-rust   u32 length + record over a Unix stream socket (Rust)
  python-touch-copy     send / recv; producer writes every byte, consumer
                        CRC-32s every byte (zlib) (faz-9/06b)
  python-touch-inplace  the same work through Topic.loan / Topic.borrow
  socket-python         the same work over a Unix stream socket (Python)
All runtime paths use a lossless topic (capacity 8): nothing is lost, the
slower side sets the pace.

  python3 scripts/zero_copy_bench.py [--bytes 2147483648] [--sizes 65536,1048576] [--paths rust-copy,rust-loan] [--repeat 3] [--out results/<date>-<arch>-kopyasiz-taban.json]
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


def run_once(a):
    """One run of the cargo test; returns its cases."""
    with tempfile.NamedTemporaryFile(suffix=".jsonl", delete=False) as f:
        lines_file = f.name
    env = dict(os.environ, SERVESLOT_ZC_OUT=lines_file, SERVESLOT_ZC_BYTES=str(a.bytes), SERVESLOT_ZC_SIZES=a.sizes)
    if a.paths:
        env["SERVESLOT_ZC_PATHS"] = a.paths
    r = subprocess.run(["cargo", "test", "--release", "--locked", "-p", "serveslot-core", "--test", "zero_copy",
                        "--", "--ignored", "--nocapture"], cwd=ROOT, env=env, capture_output=True, text=True)
    if r.returncode != 0:
        sys.stderr.write(r.stdout[-3000:] + r.stderr[-3000:])
        sys.exit(1)
    cases = [json.loads(x) for x in Path(lines_file).read_text().splitlines() if x.strip()]
    os.unlink(lines_file)
    return cases


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bytes", type=int, default=2 << 30, help="bytes moved per case")
    ap.add_argument("--sizes", default="65536,1048576,4194304")
    ap.add_argument("--paths", help="comma-separated subset of paths (default: all)")
    ap.add_argument("--repeat", type=int, default=1,
                    help="run every case this many times; each case reports its median run")
    ap.add_argument("--out", type=Path)
    a = ap.parse_args()
    runs = {}
    for _ in range(a.repeat):
        for c in run_once(a):
            runs.setdefault((c["size"], c["path"]), []).append(c)
    cases = []
    for key in sorted(runs, key=lambda k: (k[0], list(runs).index(k))):
        all_runs = sorted(runs[key], key=lambda c: c["mb_per_s"])
        c = dict(all_runs[(len(all_runs) - 1) // 2])  # median (lower middle)
        c["runs_mb_per_s"] = [r["mb_per_s"] for r in runs[key]]
        cases.append(c)
    ratios = {}
    for size in sorted({c["size"] for c in cases}):
        by = {c["path"]: c for c in cases if c["size"] == size}
        def cpu(p):
            return (by.get(p) or {}).get("cpu_us_per_record", {}).get("total")
        def tput(p):
            return (by.get(p) or {}).get("mb_per_s")
        def ratio(x, y):
            return round(x / y, 3) if x and y else None
        ratios[str(size)] = {
            "inplace_vs_copy_throughput": ratio(tput("rust-inplace"), tput("rust-copy")),
            "inplace_vs_copy_cpu": ratio(cpu("rust-inplace"), cpu("rust-copy")),
            "loan_vs_copy_throughput": ratio(tput("rust-loan"), tput("rust-copy")),
            "loan_vs_inplace_throughput": ratio(tput("rust-loan"), tput("rust-inplace")),
            "loan_call_vs_inplace_throughput": ratio(tput("rust-loan-call"), tput("rust-inplace")),
            "loan_vs_copy_cpu": ratio(cpu("rust-loan"), cpu("rust-copy")),
            "loan_vs_socket_throughput": ratio(tput("rust-loan"), tput("socket-rust")),
            "copy_vs_socket_throughput": ratio(tput("rust-copy"), tput("socket-rust")),
            "inplace_vs_socket_throughput": ratio(tput("rust-inplace"), tput("socket-rust")),
            "c_inplace_vs_copy_throughput": ratio(tput("c-inplace"), tput("c-copy")),
            "c_inplace_vs_copy_cpu": ratio(cpu("c-inplace"), cpu("c-copy")),
            "c_inplace_vs_socket_throughput": ratio(tput("c-inplace"), tput("socket-rust")),
            "c_copy_vs_socket_throughput": ratio(tput("c-copy"), tput("socket-rust")),
            "python_inplace_vs_copy_throughput": ratio(tput("python-inplace"), tput("python-copy")),
            "python_inplace_vs_copy_cpu": ratio(cpu("python-inplace"), cpu("python-copy")),
            "python_inplace_vs_socket_throughput": ratio(tput("python-inplace"), tput("socket-rust")),
            "python_copy_vs_socket_throughput": ratio(tput("python-copy"), tput("socket-rust")),
            "python_touch_inplace_vs_socket_throughput": ratio(tput("python-touch-inplace"), tput("socket-python")),
            "python_touch_inplace_vs_socket_cpu": ratio(cpu("python-touch-inplace"), cpu("socket-python")),
            "python_touch_inplace_vs_copy_throughput": ratio(tput("python-touch-inplace"), tput("python-touch-copy")),
            "python_touch_copy_vs_socket_throughput": ratio(tput("python-touch-copy"), tput("socket-python")),
        }
    out = {
        "check": "zero-copy-baseline",
        "step": "faz-9/06b",
        "date": datetime.date.today().isoformat(),
        "machine": {"arch": platform.machine(), "cpu": cpu_model(), "cpus": os.cpu_count(),
                    "kernel": platform.release(), "python": platform.python_version()},
        "bytes_per_case": a.bytes,
        "repeat": a.repeat,
        "note": "CPU is user+system of each whole process (10 ms clock ticks, includes start and a 1.5 s idle wait); "
                "python-copy/-inplace move the record only; Rust/C paths fill and read every byte; "
                "python-touch-* and socket-python write every byte and CRC-32 every byte",
        "ratios": ratios,
        "cases": cases,
    }
    text = json.dumps(out, indent=1) + "\n"
    if a.out:
        a.out.write_text(text)
    for size, rt in ratios.items():
        print(size, json.dumps(rt))
    for c in cases:
        print(f"{c['path']:20} {c['size']:>8} {c['mb_per_s']:>9.1f} MB/s  cpu {c['cpu_us_per_record']['total']} us/record")


if __name__ == "__main__":
    main()
