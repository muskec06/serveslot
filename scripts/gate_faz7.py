#!/usr/bin/env python3
"""Phase 7 gate (faz-7/04): lossless desktop chain and event-driven embedded
hosts on macOS and Windows. Judges the evidence CI produced on one commit
and runs the phase 6 gate on the same evidence.

Criteria (docs/steps/faz-7/04-faz7-kapisi.md, targets of faz-7/01c and 02/03):
  1. lossless chain (scripts/desktop_bench.py, linux.yml `desktop-demo`),
     both architectures: under overload (the highest requested rate) the
     lossless chain loses no frame and delivers >= 0.95x the Unix socket
     chain; at 30-60 frames/s it loses nothing and its median latency is at
     most 1.10x the lossy shared memory chain's (+0.5 ms);
  2. embedded host idle on macOS (arm64) and Windows (x86) within budget
     (scripts/idle_cost.py --embedded; D-071, D-079, D-081);
  3. phase 6 gate still passes (scripts/gate_faz6.py on the same evidence).

Evidence files in --evidence: masaustu-kiyas-{x86,arm64}.json,
bosta-gomulu-arm64-macos.json, bosta-gomulu-x86-windows.json and the
phase 6 set (see scripts/gate_faz6.py).

usage: python3 scripts/gate_faz7.py --evidence <dir> [--skip-tests] [--out results/<date>-gate-faz7.json]
"""

import argparse
import datetime
import json
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from gate_faz5 import load, per_arch  # noqa: E402
from gate_faz6 import passed_checks  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
THROUGHPUT_VS_SOCKET = 0.95
LATENCY_VS_LOSSY = 1.10
LATENCY_SLACK_MS = 0.5


def judge_lossless(d):
    bad, notes = [], []
    runs = d.get("runs", [])
    if not runs:
        return ["no runs"], ""
    top = max(r["fps_target"] for r in runs)
    for r in runs:
        ll, sock, lossy = r.get("shared_memory_lossless"), r.get("unix_socket"), r.get("shared_memory")
        if not (ll and sock and lossy):
            bad.append(f"{r.get('frame')} @ {r.get('fps_target')}: a transport is missing")
            continue
        tag = f"{r['frame'][0]}x{r['frame'][1]} @ {r['fps_target']}/s"
        if ll["lost"] != 0:
            bad.append(f"{tag}: lossless lost {ll['lost']} frames")
        if r["fps_target"] == top:
            ratio = ll["delivered_per_s"] / sock["delivered_per_s"]
            notes.append(f"overload {ll['delivered_per_s']}/s vs socket {sock['delivered_per_s']}/s "
                         f"({ratio:.2f}x), CPU {d['machine'].get('cpu')}")
            if ratio < THROUGHPUT_VS_SOCKET:
                bad.append(f"{tag}: lossless {ratio:.2f}x socket < {THROUGHPUT_VS_SOCKET}")
        elif r["fps_target"] <= 60:
            cap = lossy["latency_ms_p50"] * LATENCY_VS_LOSSY + LATENCY_SLACK_MS
            if ll["latency_ms_p50"] > cap:
                bad.append(f"{tag}: lossless p50 {ll['latency_ms_p50']} ms > {cap:.2f} ms")
    return bad, "; ".join(notes)


def idle_platforms(ev):
    problems, notes = [], []
    for name in ("bosta-gomulu-arm64-macos.json", "bosta-gomulu-x86-windows.json"):
        d, err = load(ev, name)
        if d is None:
            problems.append(err)
            continue
        problems += [f"{name}: {x}" for x in passed_checks(d)]
        i = d.get("idle", {})
        notes.append(f"{name}: {i.get('serveslotd_wakeups_per_s')} wake-ups/s, CPU "
                     f"{i.get('serveslotd_cpu_percent')} %, {i.get('serveslotd_mcycles_per_s', '-')} Mcycles/s")
    return problems, " | ".join(notes)


def gate6(ev, skip_tests):
    cmd = [sys.executable, str(ROOT / "scripts/gate_faz6.py"), "--evidence", str(ev)]
    if skip_tests:
        cmd.append("--skip-tests")
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    lines = r.stdout.strip().splitlines()
    fails = [x for x in lines if x.startswith("FAIL") or x.startswith("      -")]
    return ([] if r.returncode == 0 else fails or [r.stderr[-500:]]), (lines[-1] if lines else "no output")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--evidence", type=Path, required=True)
    ap.add_argument("--skip-tests", action="store_true", help="passed on to the phase 6 gate")
    ap.add_argument("--out", type=Path)
    a = ap.parse_args()
    ev = a.evidence
    results = []

    def record(name, problems, note):
        ok = not problems
        results.append({"criterion": name, "ok": ok, "note": note, "problems": problems})
        print(f"{'PASS' if ok else 'FAIL'}  {name}: {note}")
        for p in problems:
            print(f"      - {p}")

    record("1 lossless desktop chain", *per_arch(ev, "masaustu-kiyas", judge_lossless))
    record("2 embedded host idle on macOS and Windows", *idle_platforms(ev))
    record("3 phase 6 gate still passes", *gate6(ev, a.skip_tests))

    passed = all(r["ok"] for r in results)
    print(f"gate faz-7: {'PASSED' if passed else 'FAILED'}")
    if a.out:
        a.out.write_text(json.dumps({"gate": "faz-7", "date": datetime.date.today().isoformat(), "passed": passed,
                                     "criteria": results}, indent=1) + "\n")
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
