#!/usr/bin/env python3
"""Phase 0 gate (faz-0/06): re-runs the comparisons and checks the gate.

Criteria (the phase 0 gate plan, step 06):
  1. records >= 64 KiB: the core ring (best of ring / ring-copy, the
     paths the SDK offers today) moves more MB/s with less CPU per GB than
     unix-stream, unix-seqpacket and pipe (where those can carry the size);
  2. same against gRPC (unary and client streaming);
  3. native compute (target-cpu=native) is faster than wasmtime's for the
     same filter at every size (the x86-64 baseline build is reported too);
     wasmtime and native run alternately in 5 rounds (1 in --quick) and the
     median per size over the rounds is compared (D-027: one round at
     4 MiB, memory-bound, swung 0.98x-2.10x on the VM);
  4. server mode: 100 plugins start, run, the crashing one is restarted
     and no other plugin restarts;
  5. systemd: serveslotd runs as a Type=notify service (scripts/systemd_check.py);
  6. embedded mode: the application stays up while its plugin crashes,
     the plugin comes back, outputs are correct.
The >= 1 h long run (04b) is not repeated; its result file is cited.

usage: sudo python3 scripts/gate_faz0.py [--out results/<date>-x86-gate-faz0.json] [--quick]
"""

import argparse
import datetime
import json
import os
import platform
import statistics
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RES = ROOT / "results"
TODAY = datetime.date.today().isoformat()
os.environ["BENCH_DATE"] = TODAY  # bench_wasm.sh: same date even past midnight
BENCH = ROOT / "target/release/serveslot-bench"


def run(cmd, **kw):
    print("+", " ".join(str(c) for c in cmd), flush=True)
    return subprocess.run(cmd, cwd=ROOT, check=True, **kw)


def points(path):
    d = json.loads(Path(path).read_text())
    return {(p["path"], p["size"]): p for p in d["points"]}


def ipc_criteria(pts, sizes, rivals, ours=("ring", "ring-copy")):
    """Per size: the best of `ours` beats every rival in MB/s and CPU/GB."""
    rows, ok = [], True
    for size in sizes:
        rings = [pts.get((r, size)) for r in ours]
        rings = [r for r in rings if r and r["status"] == "ok"]
        best = max(rings, key=lambda r: r["median"]["mb_s"])
        for rival in rivals:
            p = pts.get((rival, size))
            if not p or p["status"] != "ok":
                rows.append({"size": size, "rival": rival, "status": p["status"] if p else "missing"})
                continue
            faster = best["median"]["mb_s"] > p["median"]["mb_s"]
            cheaper = best["median"]["cpu_s_per_gb"] < p["median"]["cpu_s_per_gb"]
            ok &= faster and cheaper
            rows.append({
                "size": size, "rival": rival, "ring_path": best["path"],
                "ring_mb_s": best["median"]["mb_s"], "rival_mb_s": p["median"]["mb_s"],
                "speedup": round(best["median"]["mb_s"] / p["median"]["mb_s"], 2),
                "ring_cpu_s_per_gb": best["median"]["cpu_s_per_gb"],
                "rival_cpu_s_per_gb": p["median"]["cpu_s_per_gb"],
                "pass": faster and cheaper,
            })
    return ok, rows


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=str(RES / f"{TODAY}-x86-gate-faz0.json"))
    ap.add_argument("--quick", action="store_true", help="fewer repetitions (check the script)")
    a = ap.parse_args()
    if os.geteuid() != 0:
        sys.exit("needs root (server mode, systemd, docker)")
    reps = ["--reps", "1" if a.quick else "3"]
    tmp = Path("/tmp/serveslot-gate")
    tmp.mkdir(exist_ok=True)
    run(["cargo", "build", "--release", "-q", "-p", "serveslot-bench", "-p", "serveslot", "--bins"])
    crit = {}

    sizes = [64 << 10, 1 << 20, 4 << 20]
    ipc = tmp / "ipc.json"
    run([BENCH, "--max-only", *reps, "--sizes", "64k,1m,4m", "--paths",
         "unix-stream,unix-seqpacket,pipe,ring-copy,ring,grpc-unary,grpc-stream",
         "--out", ipc], stdout=subprocess.DEVNULL)
    pts = points(ipc)
    ok, rows = ipc_criteria(pts, sizes, ["unix-stream", "unix-seqpacket", "pipe"])
    crit["1 zero-copy ring vs std IPC (>=64 KiB)"] = {"pass": ok, "rows": rows}
    ok, rows = ipc_criteria(pts, sizes, ["grpc-unary", "grpc-stream"])
    crit["2 zero-copy ring vs gRPC (>=64 KiB)"] = {"pass": ok, "rows": rows}

    # bench_wasm.sh writes dated files into results/: keep any published ones
    # and put them back afterwards (the gate's own copies go to /tmp).
    published = {f: f.read_bytes() for f in RES.glob(f"{TODAY}-*-wasm-kiyas*.json")}
    rounds = 1 if a.quick else 5
    per = {}  # (kind, size) -> [ns per round]
    files = []
    for i in range(rounds):
        run(["bash", "scripts/bench_wasm.sh", "--reps", "1"], stdout=subprocess.DEVNULL)
        base = sorted(RES.glob(f"{TODAY}-*-wasm-kiyas.json"))[-1]
        nat = sorted(RES.glob(f"{TODAY}-*-wasm-kiyas-cpu-native.json"))[-1]
        for r in json.loads(base.read_text())["rows"]:
            per.setdefault((r["variant"], r["size"]), []).append(r["ns_per_record"])
        for r in json.loads(nat.read_text())["rows"]:
            per.setdefault((r["variant"], r["size"]), []).append(r["ns_per_record"])
        for f in (base, nat):  # gate copies, not new published results
            dst = tmp / f"round{i + 1}-{f.name}"
            f.rename(dst)
            files.append(str(dst))
    for f, data in published.items():
        f.write_bytes(data)
    med = {k: statistics.median(v) for k, v in per.items()}
    wrows, ok = [], True
    for size in sorted({s for (v, s) in per if v == "wasmtime-compute"}):
        wasm = med[("wasmtime-compute", size)]
        n_cpu = med[("native-inproc-inplace-cpu-native", size)]
        n_base = med[("native-inproc-inplace", size)]
        ok &= n_cpu < wasm
        wrows.append({"size": size, "rounds": rounds, "wasmtime_compute_ns": wasm, "native_cpu_native_ns": n_cpu,
                      "native_baseline_ns": n_base, "speedup_cpu_native": round(wasm / n_cpu, 2),
                      "speedup_baseline": round(wasm / n_base, 2),
                      "speedup_per_round": [round(w / c, 2) for w, c in zip(
                          per[("wasmtime-compute", size)], per[("native-inproc-inplace-cpu-native", size)])],
                      "pass": n_cpu < wasm})
    crit["3 native compute vs WASM (same filter)"] = {"pass": ok, "rows": wrows,
                                                      "files": files}

    load = tmp / "load.json"
    run([sys.executable, "scripts/load_test.py", "--plugins", "100", "--duration", "30" if a.quick else "120",
         "--every", "10", "--out", load], stdout=subprocess.DEVNULL)
    ld = json.loads(load.read_text())
    lr = ld["long_run"]
    ok = (ld["start"]["processes"] == 101 and lr["daemon_alive_at_end"] and lr["crasher_restarts"] >= 1
          and not lr["other_plugins_with_restarts"])
    crit["4 server mode: 100 plugins"] = {
        "pass": ok, "start": ld["start"], "crasher_restarts": lr["crasher_restarts"],
        "other_plugins_with_restarts": lr["other_plugins_with_restarts"],
        "long_run_file": next((str(p.relative_to(ROOT)) for p in sorted(RES.glob("*-sunucu-yuk.json"))), None)}

    sd = tmp / "systemd.json"
    r = subprocess.run([sys.executable, "scripts/systemd_check.py", "--out", sd], cwd=ROOT,
                       stdout=subprocess.DEVNULL)
    sdj = json.loads(sd.read_text()) if sd.exists() else {"all_ok": False}
    crit["5 systemd service"] = {"pass": r.returncode == 0 and sdj["all_ok"], "checks": sdj.get("checks"),
                                 "info": sdj.get("info")}

    emb = tmp / "embedded.json"
    run([ROOT / "target/release/serveslot-demo-frames", "--frames", "5000", "--fps", "1000",
         "--crash-after", "1000", "--out", emb], stdout=subprocess.DEVNULL)
    e = json.loads(emb.read_text())
    ok = e["app_alive"] and e["restarts"] >= 2 and e["bad_output"] == 0 and e["received"] > 0.9 * e["frames"]
    crit["6 embedded mode: app survives plugin crashes"] = {"pass": ok, "result": e}

    passed = all(c["pass"] for c in crit.values())
    out = {"gate": "faz-0", "date": TODAY, "quick": a.quick, "passed": passed,
           "machine": {"arch": platform.machine(), "kernel": platform.release(), "cpus": os.cpu_count()},
           "criteria": crit}
    Path(a.out).write_text(json.dumps(out, indent=1) + "\n")
    for k, c in crit.items():
        print(f"  {'PASS' if c['pass'] else 'FAIL'}  {k}")
    print(f"gate faz-0: {'PASSED' if passed else 'NOT PASSED'} -> {a.out}")
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
