#!/usr/bin/env python3
"""Phase 2 gate (faz-2/08): is the product ready on macOS (Apple Silicon)?

Runs on macOS (CI: the `gate` job of .github/workflows/macos.yml, manual
dispatch) as a normal user; the launchd check is run through sudo.
Criteria (step faz-2/08: the platform-independent
criteria of the phase-0/1 gates, on macOS):
  1. plugins in C, Python and Rust talk under serveslotd, and the embedded
     C ABI works (cargo tests sdks, polyglot, embedded);
  2. crash isolation: only the crashing plugin restarts; the embedded host
     stays up (smoke, embedded); under launchd a killed plugin restarts
     alone and a killed serveslotd comes back without leftovers;
  3. the Seatbelt sandbox and the memory limit are enforced (sandbox, limits);
  4. launchd service: unified log, signed packages (crashing version rolled
     back, untrusted signer refused), runtime self-update and rollback
     (scripts/launchd_check.py, every check);
  5. records above 64 KiB through manifests and zero-copy lossless reads
     through the product API: nothing lost, and at full speed more MB/s
     than a Unix socket (large tests, scripts/large_records.py);
  6. media pipeline: less CPU per frame and lower p50 latency at 30 fps
     than Unix socket and gRPC, for the ring and for plugins under
     serveslotd (serveslot-bench pipeline, scripts/media_serveslotd.py);
  7. records >= 64 KiB: the best SDK path (ring, ring-copy, lossless topic)
     moves more MB/s with less CPU per GB than Unix stream, pipe and gRPC;
  8. native compute is faster than wasmtime's for the same filter at every
     size (5 alternating rounds, median; D-027);
  9. the commands in the docs run on a clean clone (scripts/doc_check.py).
Sockets and gRPC get 4 MiB send/receive buffers throughout (D-031: macOS's
8 KiB default would make them look slower than they can be).
The gate passes only when every criterion passes.

usage: python3 scripts/gate_faz2.py [--out results/<date>-arm64-gate-faz2.json] [--quick]
"""

import argparse
import datetime
import json
import os
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
import gate_faz0 as g0  # noqa: E402  (ipc_criteria, points)
import media_serveslotd as ms  # noqa: E402  (machine)

TODAY = datetime.date.today().isoformat()
os.environ["BENCH_DATE"] = TODAY  # bench_wasm.sh: same date even past midnight
BENCH = ROOT / "target/release/serveslot-bench"
SOCKBUF = "4194304"


def sh(cmd, **kw):
    print("+", " ".join(str(c) for c in cmd), flush=True)
    return subprocess.run([str(c) for c in cmd], cwd=ROOT, **kw)


def cargo_tests(*pairs, filt=None):
    out = {}
    for pkg, test in pairs:
        cmd = ["cargo", "test", "-q", "--release", "-p", pkg, "--test", test]
        if filt:
            cmd += ["--", filt]
        r = sh(cmd, capture_output=True, text=True)
        out[f"{pkg}/{test}" + (f" {filt}" if filt else "")] = r.returncode == 0
        if r.returncode:
            print(r.stdout[-3000:], r.stderr[-3000:], flush=True)
    return out


def status(ok):
    return "pass" if ok else "fail"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=str(ROOT / f"results/{TODAY}-arm64-gate-faz2.json"))
    ap.add_argument("--quick", action="store_true", help="fewer repetitions (check the script)")
    a = ap.parse_args()
    if sys.platform != "darwin":
        sys.exit("the phase-2 gate runs on macOS (Linux: scripts/gate_faz1.py)")
    reps = "1" if a.quick else "3"
    tmp = Path(tempfile.mkdtemp(prefix="serveslot-gate2-"))
    env = dict(os.environ, SERVESLOT_BENCH_SOCKBUF=SOCKBUF)
    sh(["cargo", "build", "--release", "-q", "-p", "serveslot-bench", "-p", "serveslotd", "-p",
        "serveslot-stage"], check=True)
    crit = {}

    t = cargo_tests(("serveslot-core", "sdks"), ("serveslot-stage", "polyglot"), ("serveslot", "embedded"))
    crit["1 C, Python and Rust plugins, C ABI"] = {"status": status(all(t.values())), "tests": t}

    sh(["cargo", "build", "-q", "-p", "serveslotd", "-p", "serveslot-stage"], check=True)
    lc = tmp / "launchd.json"
    sh(["sudo", "--preserve-env=GITHUB_SERVER_URL,GITHUB_REPOSITORY,GITHUB_RUN_ID,RUNNER_NAME", sys.executable,
        "scripts/launchd_check.py", "--bin", "target/debug/serveslotd", "--stage", "target/debug/serveslot-stage",
        "--out", lc])
    lchecks = json.loads(lc.read_text()).get("checks", {}) if lc.exists() else {}
    iso = [k for k in lchecks if k.startswith(("kill -9", "no plugin of the killed", "leftover"))]
    t = cargo_tests(("serveslotd", "smoke"), ("serveslot", "embedded"))
    crit["2 crash isolation"] = {"status": status(all(t.values()) and len(iso) >= 4 and all(lchecks[k] for k in iso)),
                                 "tests": t, "launchd": {k: lchecks[k] for k in iso}}

    t = cargo_tests(("serveslot-core", "sandbox"), ("serveslot-core", "limits"))
    crit["3 Seatbelt sandbox and memory limit"] = {"status": status(all(t.values())), "tests": t}

    need = ("package: crashing v2 rolled back to v1", "package: untrusted signer refused",
            "runtime: v2 exec'd in place (same pid, no restart)", "runtime: crashing v3 rolled back to v2",
            "unified log: plugin lines under their name")
    crit["4 launchd service, packages, runtime self-update"] = {
        "status": status(bool(lchecks) and all(lchecks.values()) and all(n in lchecks for n in need)),
        "checks": lchecks}

    t = cargo_tests(("serveslot-stage", "large"), filt="four_mib_records_flow_under_serveslotd")
    t.update(cargo_tests(("serveslot-stage", "large"), filt="lossless_topic_at_full_speed_loses_nothing"))
    big = tmp / "large-records.json"
    sh([sys.executable, "scripts/large_records.py", "--out", big], stdout=subprocess.DEVNULL, env=env)
    rows = json.loads(big.read_text())["rows"] if big.exists() else []
    row = {(x["mode"], x["size"], x["rate"]): x for x in rows}
    checks = dict(t)
    for size in (1 << 20, 4 << 20):
        so = row.get(("unix-socket", size, 0))
        ll = [row.get((m, size, 0)) for m in ("serveslotd-lossless", "serveslotd-lossless-copy")]
        checks[f"{size >> 20} MiB full speed: lossless 0 lost, 0 bad, faster read mode > socket MB/s"] = bool(
            so and all(ll) and all(x["lost"] == 0 and x["bad"] == 0 for x in ll)
            and max(x["mb_per_s"] for x in ll) > so["mb_per_s"])
        paced = row.get(("serveslotd-lossless", size, 400))
        checks[f"{size >> 20} MiB 400/s: lossless 0 lost"] = bool(paced and paced["lost"] == 0)
    crit["5 large records, zero-copy lossless reads"] = {
        "status": status(all(checks.values())), "checks": checks,
        "full_speed": {f"{m} {s >> 20} MiB": x["mb_per_s"] for (m, s, rt), x in row.items() if rt == 0}}

    pipe = tmp / "pipeline.json"
    sh([BENCH, "pipeline", "--reps", reps, "--paths", "unix-stream,ring,grpc-unary,grpc-stream", "--out", pipe],
       stdout=subprocess.DEVNULL, env=env)
    med = {(p["path"], p["fps_target"]): p.get("median") or {} for p in json.loads(pipe.read_text())["points"]}
    media = tmp / "media-serveslotd.json"
    sh([sys.executable, "scripts/media_serveslotd.py", "--reps", reps, "--out", media],
       stdout=subprocess.DEVNULL, env=env)
    mm = {(x["path"], x["fps_target"]): x for x in json.loads(media.read_text())["rows"]} if media.exists() else {}
    ok, rows = True, []
    pairs = [("ring", r, med) for r in ("unix-stream", "grpc-unary", "grpc-stream")]
    pairs.append(("serveslotd-lossless", "unix-stream", {k: v["median"] for k, v in mm.items()}))
    for ours, rival, m in pairs:
        try:
            good = (m[(ours, "max")]["cpu_ms_per_frame"] < m[(rival, "max")]["cpu_ms_per_frame"]
                    and m[(ours, "30")]["p50_us"] < m[(rival, "30")]["p50_us"])
            if ours == "serveslotd-lossless":
                good &= mm[(ours, "max")]["clean"] and mm[(ours, "30")]["clean"]
            rows.append({"ours": ours, "rival": rival, "cpu_ms_per_frame": [m[(ours, "max")]["cpu_ms_per_frame"],
                         m[(rival, "max")]["cpu_ms_per_frame"]], "p50_us_30fps": [m[(ours, "30")]["p50_us"],
                         m[(rival, "30")]["p50_us"]], "pass": good})
        except (KeyError, TypeError):
            good = False
            rows.append({"ours": ours, "rival": rival, "pass": False, "error": "no result"})
        ok &= good
    crit["6 media pipeline: ring and serveslotd vs socket and gRPC"] = {
        "status": status(ok), "rows": rows, "note": "pairs are [ours, rival]; serveslotd row compares with the "
        "Unix socket of the same run (media_serveslotd.py)"}

    ipc = tmp / "ipc.json"
    sh([BENCH, "--max-only", "--reps", "3" if a.quick else "5", "--sizes", "64k,1m,4m", "--paths",
        "unix-stream,pipe,ring-copy,ring,ring-lossless,grpc-unary,grpc-stream", "--out", ipc],
       stdout=subprocess.DEVNULL, env=env)
    pts = g0.points(ipc)
    ok, rows = g0.ipc_criteria(pts, [64 << 10, 1 << 20, 4 << 20], ["unix-stream", "pipe", "grpc-unary", "grpc-stream"],
                               ours=("ring", "ring-copy", "ring-lossless"))
    crit["7 SDK ring vs Unix stream, pipe, gRPC (>=64 KiB)"] = {"status": status(ok), "rows": rows}

    res = ROOT / "results"
    published = {f: f.read_bytes() for f in res.glob(f"{TODAY}-*-wasm-kiyas*.json")}
    per = {}
    for i in range(1 if a.quick else 5):
        sh(["bash", "scripts/bench_wasm.sh", "--reps", "1"], stdout=subprocess.DEVNULL, check=True)
        for f in sorted(res.glob(f"{TODAY}-*-wasm-kiyas*.json")):
            for r in json.loads(f.read_text())["rows"]:
                per.setdefault((r["variant"], r["size"]), []).append(r["ns_per_record"])
            f.rename(tmp / f"round{i + 1}-{f.name}")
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
    crit["9 docs run on a clean clone"] = {"status": status(r.returncode == 0),
                                           "summary": (r.stdout.strip().splitlines() or [""])[-1],
                                           "tail": r.stdout[-2000:] if r.returncode else ""}

    verdict = "passed" if all(c["status"] == "pass" for c in crit.values()) else "failed"
    run = os.environ.get("GITHUB_RUN_ID")
    out = {"gate": "faz-2", "date": TODAY, "quick": a.quick, "verdict": verdict, "machine": ms.machine(),
           "run": f"{os.environ.get('GITHUB_SERVER_URL')}/{os.environ.get('GITHUB_REPOSITORY')}/actions/runs/{run}"
           if run else None, "socket_buffers": SOCKBUF, "criteria": crit}
    Path(a.out).write_text(json.dumps(out, indent=1) + "\n")
    for k, c in crit.items():
        print(f"  {c['status'].upper():<8} {k}")
    print(f"gate faz-2: {verdict.upper()} -> {a.out}")
    sys.exit(0 if verdict == "passed" else 1)


if __name__ == "__main__":
    main()
