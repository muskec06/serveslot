#!/usr/bin/env python3
"""Phase 1 gate (faz-1/10a interim, 10b final): is the Linux server and
desktop product ready?

Criteria (docs/steps/faz-1/10*.md):
  1. every phase-0 criterion still holds (scripts/gate_faz0.py, which also
     runs systemd_check.py: signed install + rollback under systemd);
  2. plugins in C and Python talk to Rust plugins under serveslotd, and the
     embedded C ABI works from a C program (cargo tests);
  3. a crashing package version is rolled back under systemd (from 1);
  4. cgroup v2: per-plugin limits and OOM isolation (scripts/cgroup_v2_check.py);
  5. media pipeline: the ring uses less CPU per frame and has lower latency
     at 30 fps than the Unix socket and gRPC (serveslot-bench pipeline), and
     so do the same stages as plugins under serveslotd (lossless manifest
     topics) against the socket in the same run (scripts/media_serveslotd.py);
  6. the commands in the docs run on a clean clone (scripts/doc_check.py);
  7. records above 64 KiB through serveslotd manifests (E-1);
  8. zero-copy reads through the product API, lossless mode (E-2):
     nothing lost, and at full speed more MB/s than a Unix socket
     (scripts/large_records.py);
  9. under systemd: plugin lines reach journald through the core's line
     hook, and the runtime updates itself from a signed slot (same pid) and
     rolls back a version that dies (from 1, systemd_check.py).
The gate passes only when every criterion passes.

usage: sudo python3 scripts/gate_faz1.py [--out results/<date>-x86-gate-faz1.json] [--quick]
"""

import argparse
import datetime
import json
import os
import platform
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TODAY = datetime.date.today().isoformat()
TMP = Path("/tmp/serveslot-gate1")


def sh(cmd, **kw):
    print("+", " ".join(str(c) for c in cmd), flush=True)
    return subprocess.run(cmd, cwd=ROOT, **kw)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=str(ROOT / f"results/{TODAY}-x86-gate-faz1.json"))
    ap.add_argument("--quick", action="store_true")
    a = ap.parse_args()
    if os.geteuid() != 0:
        sys.exit("needs root (server mode, systemd, docker, VM)")
    TMP.mkdir(exist_ok=True)
    crit = {}

    g0 = TMP / "gate0.json"
    sh([sys.executable, "scripts/gate_faz0.py", "--out", g0] + (["--quick"] if a.quick else []),
       stdout=subprocess.DEVNULL)
    g0j = json.loads(g0.read_text()) if g0.exists() else {"passed": False, "criteria": {}}
    crit["1 phase-0 criteria still hold"] = {
        "status": "pass" if g0j["passed"] else "fail",
        "criteria": {k: v["pass"] for k, v in g0j["criteria"].items()}}

    tests = {}
    for pkg, test in (("serveslot-stage", "polyglot"), ("serveslot", "embedded")):
        r = sh(["cargo", "test", "-q", "--release", "-p", pkg, "--test", test],
               capture_output=True, text=True)
        tests[f"{pkg}/{test}"] = r.returncode == 0
    crit["2 C and Python plugins, C ABI"] = {
        "status": "pass" if all(tests.values()) else "fail", "tests": tests}

    sd = g0j["criteria"].get("5 systemd service", {}).get("checks") or {}
    keys = [k for k in sd if k.startswith("package:")]
    crit["3 package rollback under systemd"] = {
        "status": "pass" if keys and all(sd[k] for k in keys) else "fail",
        "checks": {k: sd[k] for k in keys}}

    cg = TMP / "cgroup-v2.json"
    r = sh([sys.executable, "scripts/cgroup_v2_check.py", "--out", cg], stdout=subprocess.DEVNULL)
    cgj = json.loads(cg.read_text()) if cg.exists() else {"all_ok": False}
    crit["4 cgroup v2 limits and OOM isolation"] = {
        "status": "pass" if r.returncode == 0 and cgj["all_ok"] else "fail",
        "checks": cgj.get("checks"), "info": cgj.get("info")}

    pipe = TMP / "pipeline.json"
    sh([ROOT / "target/release/serveslot-bench", "pipeline", "--reps", "1" if a.quick else "3",
        "--paths", "unix-stream,ring,grpc-unary,grpc-stream", "--out", pipe],
       stdout=subprocess.DEVNULL)
    pts = {(p["path"], p["fps_target"]): p for p in json.loads(pipe.read_text())["points"]}
    med = {k: v.get("median") for k, v in pts.items()}
    ok, rows = True, []
    for rival in ("unix-stream", "grpc-unary", "grpc-stream"):
        ring_cpu = med[("ring", "max")]["cpu_ms_per_frame"]
        riv_cpu = med[(rival, "max")]["cpu_ms_per_frame"]
        ring_lat = med[("ring", "30")]["p50_us"]
        riv_lat = med[(rival, "30")]["p50_us"]
        good = ring_cpu < riv_cpu and ring_lat < riv_lat
        ok &= good
        rows.append({"rival": rival, "ring_cpu_ms_per_frame": ring_cpu, "rival_cpu_ms_per_frame": riv_cpu,
                     "ring_p50_us_30fps": ring_lat, "rival_p50_us_30fps": riv_lat, "pass": good})
    media = TMP / "media-serveslotd.json"
    sh([sys.executable, "scripts/media_serveslotd.py", "--reps", "1" if a.quick else "3", "--out", media],
       stdout=subprocess.DEVNULL)
    mrows = json.loads(media.read_text())["rows"] if media.exists() else []
    mm = {(x["path"], x["fps_target"]): x for x in mrows}
    sd_max, so_max = mm.get(("serveslotd-lossless", "max")), mm.get(("unix-stream", "max"))
    sd_30, so_30 = mm.get(("serveslotd-lossless", "30")), mm.get(("unix-stream", "30"))
    if sd_max and so_max and sd_30 and so_30:
        good = (sd_max["clean"] and sd_30["clean"]
                and sd_max["median"]["cpu_ms_per_frame"] < so_max["median"]["cpu_ms_per_frame"]
                and sd_30["median"]["p50_us"] < so_30["median"]["p50_us"])
        rows.append({"rival": "unix-stream (same run as serveslotd)", "serveslotd_cpu_ms_per_frame":
                     sd_max["median"]["cpu_ms_per_frame"], "rival_cpu_ms_per_frame": so_max["median"]["cpu_ms_per_frame"],
                     "serveslotd_p50_us_30fps": sd_30["median"]["p50_us"], "rival_p50_us_30fps": so_30["median"]["p50_us"],
                     "serveslotd_clean": sd_max["clean"] and sd_30["clean"], "pass": good})
    else:
        good = False
        rows.append({"rival": "unix-stream (same run as serveslotd)", "pass": False, "error": "no result"})
    ok &= good
    crit["5 media pipeline: ring vs socket and gRPC"] = {
        "status": "pass" if ok else "fail", "rows": rows,
        "note": "rows 1-3: ring used directly (memfds); last row: plugins under serveslotd, lossless manifest topics"}

    r = sh([sys.executable, "scripts/doc_check.py"], capture_output=True, text=True)
    crit["6 docs run on a clean clone"] = {
        "status": "pass" if r.returncode == 0 else "fail",
        "summary": (r.stdout.strip().splitlines() or [""])[-1]}

    r = sh(["cargo", "test", "-q", "--release", "-p", "serveslot-stage", "--test", "large", "--",
            "four_mib_records_flow_under_serveslotd"], capture_output=True, text=True)
    crit["7 records > 64 KiB through manifests"] = {
        "status": "pass" if r.returncode == 0 else "fail",
        "test": "serveslot-stage/large four_mib_records_flow_under_serveslotd (4 MiB, capacity 4)"}

    r = sh(["cargo", "test", "-q", "--release", "-p", "serveslot-stage", "--test", "large", "--",
            "lossless_topic_at_full_speed_loses_nothing"], capture_output=True, text=True)
    big = TMP / "large-records.json"
    sh([sys.executable, "scripts/large_records.py", "--out", big], stdout=subprocess.DEVNULL)
    rows = json.loads(big.read_text())["rows"] if big.exists() else []
    row = {(x["mode"], x["size"], x["rate"]): x for x in rows}
    checks = {"lossless test (1 MiB, full speed, 0 lost)": r.returncode == 0}
    for size in (1 << 20, 4 << 20):
        so = row.get(("unix-socket", size, 0))
        ll = [row.get((m, size, 0)) for m in ("serveslotd-lossless", "serveslotd-lossless-copy")]
        checks[f"{size >> 20} MiB full speed: lossless 0 lost, 0 bad, faster read mode > socket MB/s"] = bool(
            so and all(ll) and all(x["lost"] == 0 and x["bad"] == 0 for x in ll)
            and max(x["mb_per_s"] for x in ll) > so["mb_per_s"])
        paced = row.get(("serveslotd-lossless", size, 400))
        checks[f"{size >> 20} MiB 400/s: lossless 0 lost"] = bool(paced and paced["lost"] == 0)
    crit["8 zero-copy read through the product API, lossless mode"] = {
        "status": "pass" if all(checks.values()) else "fail", "checks": checks,
        "full_speed": {f"{m} {s >> 20} MiB": x["mb_per_s"] for (m, s, rt), x in row.items() if rt == 0}}

    keys = [k for k in sd if k.startswith(("journal", "runtime"))]
    need = ("runtime: v2 exec'd in place (same pid, no restart)", "runtime: crashing v3 rolled back to v2",
            "journal: ticker lines under its name")
    crit["9 journald hook and runtime self-update under systemd"] = {
        "status": "pass" if all(n in sd for n in need) and all(sd[k] for k in keys) else "fail",
        "checks": {k: sd[k] for k in keys}}

    status = [c["status"] for c in crit.values()]
    verdict = "passed" if all(s == "pass" for s in status) else (
        "failed" if "fail" in status else "pending")
    out = {"gate": "faz-1", "date": TODAY, "quick": a.quick, "verdict": verdict,
           "machine": {"arch": platform.machine(), "kernel": platform.release(), "cpus": os.cpu_count()},
           "criteria": crit}
    Path(a.out).write_text(json.dumps(out, indent=1) + "\n")
    for k, c in crit.items():
        print(f"  {c['status'].upper():<8} {k}")
    print(f"gate faz-1: {verdict.upper()} -> {a.out}")
    sys.exit(0 if verdict == "passed" else 1)


if __name__ == "__main__":
    main()
