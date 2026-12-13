#!/usr/bin/env python3
"""Large-record competitor comparison (faz-9/06b): 64 KB, 1 MB, 4 MB records
on one machine, same load, one JSON.

Parts (each the existing harness, rerun at these sizes):
  ipc     serveslot-bench: unix-stream, ring-lossless (Serveslot lossless
          ring, written and read in place: the path the borrow API wraps),
          shm-inplace, grpc-unary, grpc-stream (go-plugin's transport).
  wasm    serveslot-bench wasm: the same per-record work native vs in an
          Extism/wasmtime guest (needs the wasm32-unknown-unknown target).
  sdk     scripts/zero_copy_bench.py: every SDK's copy and borrow path
          against a Unix socket (Python: a workload that touches every byte).
  docker  scripts/docker_compare.py --size 1048576 (needs root + Docker;
          only with --docker).
Summary: the faz-9 target "every SDK's zero-copy path >= 3x a Unix socket
at >= 1 MB" per size, plus ring vs socket / gRPC from the ipc part.

  python3 scripts/kiyas_bench.py [--reps 3] [--parts ipc,wasm,sdk] [--docker] [--sdk-from kopyasiz.json] --out results/<date>-<arch>-buyuk-kiyas.json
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
SIZES = "64k,1m,4m"
BENCH = ROOT / "target/release/serveslot-bench"
GUEST = ROOT / "crates/serveslot-bench/guest"


def run(cmd, **kw):
    print("+", " ".join(map(str, cmd)), file=sys.stderr, flush=True)
    subprocess.run(cmd, check=True, cwd=ROOT, **kw)


def cpu_model():
    try:
        for line in open("/proc/cpuinfo"):
            if line.lower().startswith(("model name", "cpu model")):
                return line.split(":", 1)[1].strip()
    except OSError:
        pass
    return platform.processor() or "unknown"


def ipc(tmp, reps):
    out = tmp / "ipc.json"
    run([BENCH, "--max-only", "--reps", str(reps), "--sizes", SIZES,
         "--paths", "unix-stream,ring-lossless,shm-inplace,grpc-unary,grpc-stream", "--out", out])
    return json.loads(out.read_text())


def wasm(tmp, reps):
    subprocess.run(["rustup", "target", "add", "wasm32-unknown-unknown"], capture_output=True)
    env = dict(os.environ, RUSTFLAGS="-C target-feature=+simd128")
    subprocess.run(["cargo", "build", "--release", "-q", "--target", "wasm32-unknown-unknown"],
                   check=True, cwd=GUEST, env=env)
    out = tmp / "wasm.json"
    run([BENCH, "wasm", "--guests", GUEST / "target/wasm32-unknown-unknown/release",
         "--reps", str(reps), "--sizes", SIZES, "--out", out])
    return json.loads(out.read_text())


def sdk(tmp, reps):
    out = tmp / "sdk.json"
    run([sys.executable, ROOT / "scripts/zero_copy_bench.py", "--repeat", str(reps), "--out", out])
    return json.loads(out.read_text())


def docker(tmp, reps):
    out = tmp / "docker.json"
    # docker_compare.py needs root; keep this user's toolchain on PATH.
    sudo = [] if os.geteuid() == 0 else ["sudo", "-n", "env", f"PATH={os.environ['PATH']}",
                                         f"HOME={os.environ['HOME']}"]
    run(sudo + [sys.executable, ROOT / "scripts/docker_compare.py", "--size", "1048576",
         "--reps", str(reps), "--out", out])
    return json.loads(out.read_text())


def summary(parts):
    s = {}
    pts = (parts.get("ipc") or {}).get("points", [])
    for size in sorted({p["size"] for p in pts}):
        by = {p["path"]: p["median"]["mb_s"] for p in pts
              if p["size"] == size and p.get("status") == "ok" and p.get("median")}
        ring = by.get("ring-lossless")
        row = {"mb_s": by}
        for other in ("unix-stream", "grpc-unary", "grpc-stream"):
            if ring and by.get(other):
                row[f"ring_lossless_vs_{other}"] = round(ring / by[other], 2)
        s.setdefault(str(size), {})["ipc"] = row
    ratios = (parts.get("sdk") or {}).get("ratios", {})
    for size, r in ratios.items():
        sdk_row = {
            "rust_borrow_vs_socket": r.get("loan_vs_socket_throughput"),
            "c_borrow_vs_socket": r.get("c_inplace_vs_socket_throughput"),
            "python_borrow_vs_socket_touch": r.get("python_touch_inplace_vs_socket_throughput"),
        }
        if int(size) >= 1 << 20:
            sdk_row["target_3x_met"] = {k: (v is not None and v >= 3.0) for k, v in sdk_row.items()}
        s.setdefault(str(size), {})["sdk"] = sdk_row
    return s


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--reps", type=int, default=3)
    ap.add_argument("--parts", default="ipc,wasm,sdk")
    ap.add_argument("--docker", action="store_true")
    ap.add_argument("--sdk-from", type=Path, help="reuse a zero_copy_bench.py JSON as the sdk part")
    ap.add_argument("--out", type=Path)
    a = ap.parse_args()
    run(["cargo", "build", "--release", "-q", "-p", "serveslot-bench"])
    wanted = a.parts.split(",") + (["docker"] if a.docker else [])
    parts, errors = {}, {}
    if a.sdk_from:
        parts["sdk"] = json.loads(a.sdk_from.read_text())
        wanted = [w for w in wanted if w != "sdk"]
    with tempfile.TemporaryDirectory() as t:
        for name in wanted:
            try:
                parts[name] = globals()[name](Path(t), a.reps)
            except (subprocess.CalledProcessError, OSError, ValueError) as e:
                errors[name] = str(e)
                print(f"{name}: {e}", file=sys.stderr)
    out = {
        "check": "large-record-comparison",
        "step": "faz-9/06b",
        "date": datetime.date.today().isoformat(),
        "machine": {"arch": platform.machine(), "cpu": cpu_model(), "cpus": os.cpu_count(),
                    "kernel": platform.release(), "python": platform.python_version()},
        "reps": a.reps,
        "note": "ring-lossless is the Serveslot lossless ring written and read in place (send_with/recv_with; "
                "Loan/Borrowed wrap the same slot access); sdk ratios use each SDK's borrow path vs a Unix socket "
                "doing the same work",
        "summary": summary(parts),
        "errors": errors,
        "parts": parts,
    }
    text = json.dumps(out, indent=1) + "\n"
    if a.out:
        a.out.write_text(text)
    print(json.dumps(out["summary"], indent=1))
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
