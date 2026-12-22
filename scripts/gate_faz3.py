#!/usr/bin/env python3
"""Phase 3 gate (faz-3/08): is the product ready on Windows (x86_64)?

Runs on Windows as an administrator (CI: the `gate` job of
.github/workflows/windows.yml, manual dispatch). Criteria
(step faz-3/08: the criteria of the phase-2 gate, on
Windows):
  1. plugins in C, Python and Rust talk under serveslotd, and the embedded
     C ABI works (cargo tests sdks, polyglot, embedded);
  2. crash isolation: only the crashing plugin restarts; the embedded host
     stays up (smoke, embedded); under the SCM a killed plugin restarts
     alone and a killed serveslotd comes back without leftovers;
  3. the AppContainer sandbox (including cleanup on removal) and the job
     object limits are enforced (sandbox, limits, package uninstall);
  4. Windows service: event log, signed packages (crashing version rolled
     back, untrusted signer refused), runtime self-update and rollback
     (scripts/windows_service_check.py, every check);
  5. records above 64 KiB through manifests and lossless reads at full
     speed lose nothing (large tests), and at 1 and 4 MiB the lossless
     topic moves more MB/s than an AF_UNIX socket (bench, 4 MiB buffers);
  6. media pipeline: at full speed less CPU per frame and at 30 fps lower
     p50 latency than AF_UNIX, named pipe and gRPC, for the best SDK path
     and for plugins under serveslotd (serveslot-bench pipeline,
     scripts/media_serveslotd.py);
  7. records >= 64 KiB: the best SDK path (ring, ring-copy, lossless topic)
     moves more MB/s with less CPU per GB than AF_UNIX, TCP loopback, named
     pipe and gRPC;
  8. native compute is faster than wasmtime's for the same filter at every
     size (5 alternating rounds, median; D-027);
  9. the Windows blocks of the docs run on a clean clone (scripts/doc_check.py).
Sockets, pipes and gRPC get 4 MiB buffers throughout (D-031).
Windows CPU times come in 15.6 ms ticks; the CPU columns average many
records or frames. The gate passes only when every criterion passes.

usage: python scripts/gate_faz3.py [--out results/<date>-x86-gate-faz3.json] [--quick]
"""

import argparse
import datetime
import json
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
import doc_check  # noqa: E402  (bash: Git Bash, not System32's WSL stub)
import gate_faz0 as g0  # noqa: E402  (ipc_criteria, points)
import gate_faz2 as g2  # noqa: E402  (sh, cargo_tests, status)
import media_serveslotd as ms  # noqa: E402  (machine)

TODAY = datetime.date.today().isoformat()
os.environ["BENCH_DATE"] = TODAY  # bench_wasm.sh: same date even past midnight
BENCH = ROOT / "target/release/serveslot-bench.exe"
SOCKBUF = "4194304"
RIVALS = ["afunix-stream", "tcp-loopback", "named-pipe", "grpc-unary", "grpc-stream"]
OURS = ("ring", "ring-copy", "ring-lossless")
sh, cargo_tests, status = g2.sh, g2.cargo_tests, g2.status


def media_rows(med, mm):
    """Best SDK path (lowest CPU per frame at full speed) against each
    rival; serveslotd plugins against AF_UNIX of the same run."""
    ok, rows = True, []
    ours = [p for p in OURS if (p, "max") in med and med[(p, "max")]]
    best = min(ours, key=lambda p: med[(p, "max")]["cpu_ms_per_frame"]) if ours else None
    pairs = [(best, r, med) for r in ("afunix-stream", "named-pipe", "grpc-unary", "grpc-stream")]
    pairs.append(("serveslotd-lossless", "afunix-stream", {k: v["median"] for k, v in mm.items()}))
    for o, rival, m in pairs:
        try:
            good = (m[(o, "max")]["cpu_ms_per_frame"] < m[(rival, "max")]["cpu_ms_per_frame"]
                    and m[(o, "30")]["p50_us"] < m[(rival, "30")]["p50_us"])
            if o == "serveslotd-lossless":
                good &= mm[(o, "max")]["clean"] and mm[(o, "30")]["clean"]
            rows.append({"ours": o, "rival": rival, "cpu_ms_per_frame": [m[(o, "max")]["cpu_ms_per_frame"],
                         m[(rival, "max")]["cpu_ms_per_frame"]], "p50_us_30fps": [m[(o, "30")]["p50_us"],
                         m[(rival, "30")]["p50_us"]], "pass": good})
        except (KeyError, TypeError):
            good = False
            rows.append({"ours": o, "rival": rival, "pass": False, "error": "no result"})
        ok &= good
    return ok, rows


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=str(ROOT / f"results/{TODAY}-x86-gate-faz3.json"))
    ap.add_argument("--quick", action="store_true", help="fewer repetitions (check the script)")
    a = ap.parse_args()
    if sys.platform != "win32":
        sys.exit("the phase-3 gate runs on Windows (Linux: gate_faz1.py, macOS: gate_faz2.py)")
    reps = "1" if a.quick else "3"
    tmp = Path(tempfile.mkdtemp(prefix="serveslot-gate3-"))
    env = dict(os.environ, SERVESLOT_BENCH_SOCKBUF=SOCKBUF)
    sh(["cargo", "build", "--release", "-q", "-p", "serveslot-bench"], check=True)
    crit = {}

    t = cargo_tests(("serveslot-core", "sdks"), ("serveslot-stage", "polyglot"), ("serveslot", "embedded"))
    crit["1 C, Python and Rust plugins, C ABI"] = {"status": status(all(t.values())), "tests": t}

    sh(["cargo", "build", "-q", "-p", "serveslotd", "-p", "serveslot-stage"], check=True)
    sc = tmp / "service.json"
    sh([sys.executable, "scripts/windows_service_check.py", "--bin", "target/debug/serveslotd.exe",
        "--stage", "target/debug/serveslot-stage.exe", "--out", sc])
    schecks = json.loads(sc.read_text()).get("checks", {}) if sc.exists() else {}
    iso = ["taskkill plugin: only it restarts", "taskkill serveslotd: the SCM restarts it",
           "no plugin of the killed runtime left running", "runtime log: crasher restarts reported"]
    t = cargo_tests(("serveslotd", "smoke"), ("serveslot", "embedded"))
    crit["2 crash isolation"] = {"status": status(all(t.values()) and all(schecks.get(k) for k in iso)),
                                 "tests": t, "service": {k: schecks.get(k) for k in iso}}

    t = cargo_tests(("serveslot-core", "sandbox"), ("serveslot-core", "limits"), ("serveslotd", "package"))
    crit["3 AppContainer sandbox, cleanup, job limits"] = {"status": status(all(t.values())), "tests": t}

    need = ("event log: plugin lines under their name", "package: crashing v2 rolled back to v1",
            "package: untrusted signer refused", "runtime: v2 takes over, the SCM sees no restart",
            "runtime: v3 failing its first start rolled back to v2", "sc stop stops serveslotd and its plugins")
    crit["4 Windows service, packages, runtime self-update"] = {
        "status": status(bool(schecks) and all(schecks.values()) and all(n in schecks for n in need)),
        "checks": schecks}

    ipc = tmp / "ipc.json"
    sh([BENCH, "--max-only", "--reps", "3" if a.quick else "5", "--sizes", "64k,1m,4m", "--paths",
        ",".join(RIVALS + list(OURS)), "--out", ipc], stdout=subprocess.DEVNULL, env=env)
    pts = g0.points(ipc) if ipc.exists() else {}

    t = cargo_tests(("serveslot-stage", "large"), filt="four_mib_records_flow_under_serveslotd")
    t.update(cargo_tests(("serveslot-stage", "large"), filt="lossless_topic_at_full_speed_loses_nothing"))
    checks = dict(t)
    for size in (1 << 20, 4 << 20):
        ll, so = pts.get(("ring-lossless", size)), pts.get(("afunix-stream", size))
        checks[f"{size >> 20} MiB: lossless topic MB/s > AF_UNIX"] = bool(
            ll and so and ll["status"] == so["status"] == "ok" and ll["median"]["mb_s"] > so["median"]["mb_s"])
    crit["5 large records, lossless reads"] = {
        "status": status(all(checks.values())), "checks": checks,
        "mb_s": {f"{p} {s >> 20} MiB": v["median"]["mb_s"] for (p, s), v in pts.items()
                 if p in ("ring-lossless", "afunix-stream") and s >= 1 << 20 and v["status"] == "ok"}}

    pipe = tmp / "pipeline.json"
    sh([BENCH, "pipeline", "--reps", reps, "--fps", "0,30", "--paths",
        "afunix-stream,named-pipe,ring-copy,ring,ring-lossless,grpc-unary,grpc-stream", "--out", pipe],
       stdout=subprocess.DEVNULL, env=env)
    med = {(p["path"], p["fps_target"]): p.get("median") or {}
           for p in json.loads(pipe.read_text())["points"]} if pipe.exists() else {}
    media = tmp / "media-serveslotd.json"
    sh([sys.executable, "scripts/media_serveslotd.py", "--reps", reps, "--out", media],
       stdout=subprocess.DEVNULL, env=env)
    mm = {(x["path"], x["fps_target"]): x for x in json.loads(media.read_text())["rows"]} if media.exists() else {}
    ok, rows = media_rows(med, mm)
    crit["6 media pipeline: SDK path and serveslotd vs AF_UNIX, pipe, gRPC"] = {
        "status": status(ok), "rows": rows, "note": "pairs are [ours, rival]; the SDK path is the one with the "
        "least CPU per frame at full speed; the serveslotd row compares with AF_UNIX of the same run"}

    ok, rows = (g0.ipc_criteria(pts, [64 << 10, 1 << 20, 4 << 20], RIVALS, ours=OURS) if pts
                else (False, []))
    crit["7 SDK ring vs AF_UNIX, TCP, named pipe, gRPC (>=64 KiB)"] = {"status": status(ok), "rows": rows}

    res = ROOT / "results"
    published = {f: f.read_bytes() for f in res.glob(f"{TODAY}-*-wasm-kiyas*.json")}
    per = {}
    for i in range(1 if a.quick else 5):
        sh([doc_check.bash(), "scripts/bench_wasm.sh", "--reps", "1"], stdout=subprocess.DEVNULL, check=True)
        for f in sorted(res.glob(f"{TODAY}-*-wasm-kiyas*.json")):
            for r in json.loads(f.read_text())["rows"]:
                per.setdefault((r["variant"], r["size"]), []).append(r["ns_per_record"])
            shutil.move(f, tmp / f"round{i + 1}-{f.name}")  # temp may be on another drive
    for f, data in published.items():
        f.write_bytes(data)
    ok, rows = True, []
    for size in sorted({s for (v, s) in per if v == "wasmtime-compute"}):
        w = statistics.median(per[("wasmtime-compute", size)])
        n = statistics.median(per[("native-inproc-inplace-cpu-native", size)])
        ok &= n < w
        rows.append({"size": size, "wasmtime_compute_ns": w, "native_ns": n, "speedup": round(w / n, 2), "pass": n < w})
    crit["8 native compute vs wasmtime"] = {"status": status(ok and bool(rows)), "rows": rows}

    r = sh([sys.executable, "scripts/doc_check.py"], capture_output=True, text=True)
    crit["9 Windows doc blocks run on a clean clone"] = {
        "status": status(r.returncode == 0), "summary": (r.stdout.strip().splitlines() or [""])[-1],
        "tail": r.stdout[-2000:] + r.stderr[-1000:] if r.returncode else ""}

    verdict = "passed" if all(c["status"] == "pass" for c in crit.values()) else "failed"
    run = os.environ.get("GITHUB_RUN_ID")
    out = {"gate": "faz-3", "date": TODAY, "quick": a.quick, "verdict": verdict, "machine": ms.machine(),
           "run": f"{os.environ.get('GITHUB_SERVER_URL')}/{os.environ.get('GITHUB_REPOSITORY')}/actions/runs/{run}"
           if run else None, "socket_buffers": SOCKBUF, "criteria": crit}
    Path(a.out).write_text(json.dumps(out, indent=1) + "\n")
    for k, c in crit.items():
        print(f"  {c['status'].upper():<8} {k}")
    print(f"gate faz-3: {verdict.upper()} -> {a.out}")
    sys.exit(0 if verdict == "passed" else 1)


if __name__ == "__main__":
    main()
