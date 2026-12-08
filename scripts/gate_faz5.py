#!/usr/bin/env python3
"""Phase 5 gate (faz-5/06): is serveslotd ready to run unattended on a Linux
server? Judges the evidence that CI runs produced on one commit, both
architectures (x86_64, aarch64), and runs the status tests itself.

Criteria (docs/steps/faz-5/06-faz5-kapisi.md):
  1. upgrade: old -> new -> old packages (deb and rpm) under a running
     service pass (scripts/upgrade_check.py, linux.yml `upgrade`);
  2. soak: at least two hours of load, kills and package churn with every
     soak criterion met (scripts/soak.py, linux.yml `soak`, soak_minutes);
  3. status: `serveslotd status` and the metrics file report the running
     plugins and topics correctly (crates/serveslotd/tests/status.rs, run
     here);
  4. fuzz: every fuzz target ran at least 30 minutes without a finding
     (scripts/fuzz.sh, fuzz.yml);
  5. hostile: the hostile plugin suite passes every check
     (scripts/hostile_check.py, linux.yml `hostile`);
  6. phase 4 gate still passes on this commit's packages (scripts/
     gate_faz4.py, release.yml `gate`).
The gate passes only when every criterion passes.

Evidence files in --evidence (CI artifact names):
  upgrade-{x86,arm64}.json, soak-{x86,arm64}.json, guvenlik-{x86,arm64}.json,
  fuzz.json, gate-faz4-{x86,arm64}.json

usage: python3 scripts/gate_faz5.py --evidence <dir> [--skip-tests] [--out results/<date>-gate-faz5.json]
"""

import argparse
import datetime
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ARCHES = ("x86", "arm64")
FUZZ_TARGETS = {"manifest", "package", "signature", "message"}
SOAK_MIN_S = 7200
FUZZ_MIN_S = 1800


def load(ev, name):
    p = ev / name
    if not p.exists():
        return None, f"{name} missing"
    try:
        return json.loads(p.read_text()), ""
    except ValueError as e:
        return None, f"{name}: {e}"


def all_true(checks):
    """checks is {name: bool} or [{name, ok}]; returns the failing names."""
    if isinstance(checks, dict):
        return [k for k, v in checks.items() if v is not True]
    return [c.get("name", "?") for c in checks if c.get("ok") is not True]


def per_arch(ev, stem, judge):
    """Runs judge(data) -> problems for each architecture's file."""
    problems, notes = [], []
    for arch in ARCHES:
        d, err = load(ev, f"{stem}-{arch}.json")
        if d is None:
            problems.append(err)
            continue
        p, n = judge(d)
        problems += [f"{arch}: {x}" for x in p]
        notes.append(f"{arch}: {n}")
    return problems, "; ".join(notes)


def judge_upgrade(d):
    bad = all_true(d.get("checks", {}))
    if not d.get("passed"):
        bad.append("passed is false")
    return bad, f"{len(d.get('checks', {}))} checks"


def judge_soak(d):
    bad = all_true(d.get("checks", {}))
    if not d.get("passed"):
        bad.append("passed is false")
    if d.get("duration_s", 0) < SOAK_MIN_S:
        bad.append(f"duration {d.get('duration_s')} s < {SOAK_MIN_S} s")
    s = d.get("summary", {})
    return bad, f"{d.get('duration_s')} s, {len(d.get('checks', {}))} checks, summary {json.dumps(s)[:160]}"


def judge_hostile(d):
    checks = d.get("checks", [])
    bad = all_true(checks)
    if not d.get("passed"):
        bad.append("passed is false")
    if len(checks) < 50:
        bad.append(f"only {len(checks)} checks")
    return bad, f"{len(checks) - len(bad)}/{len(checks)} checks"


def judge_gate4(d):
    crit = d.get("criteria", d.get("checks", {}))
    bad = all_true(crit)
    if not d.get("passed"):
        bad.append("passed is false")
    return bad, f"tag {d.get('tag')}, {len(crit)} criteria, signed={d.get('signed')}"


def judge_fuzz(ev):
    d, err = load(ev, "fuzz.json")
    if d is None:
        return [err], ""
    bad, seen = [], {}
    for t in d.get("targets", []):
        seen[t["target"]] = t
        if t.get("status") != "ok":
            bad.append(f"{t['target']}: {t.get('status')}")
        if t.get("seconds", 0) < FUZZ_MIN_S:
            bad.append(f"{t['target']}: {t.get('seconds')} s < {FUZZ_MIN_S} s")
    for missing in sorted(FUZZ_TARGETS - seen.keys()):
        bad.append(f"{missing}: not run")
    runs = ", ".join(f"{k} {v.get('runs', 0) / 1e6:.1f} M" for k, v in sorted(seen.items()))
    return bad, f"{d.get('run', '')}; runs {runs}"


def status_tests():
    r = subprocess.run(
        ["cargo", "test", "--locked", "-p", "serveslotd", "--test", "status"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    out = r.stdout + r.stderr
    line = next((x for x in out.splitlines() if x.startswith("test result:")), "no result line")
    return ([] if r.returncode == 0 else [out[-800:]]), line


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--evidence", type=Path, required=True)
    ap.add_argument("--skip-tests", action="store_true", help="do not run the status tests here")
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

    record("1 upgrade and downgrade under a running service", *per_arch(ev, "upgrade", judge_upgrade))
    record("2 two-hour soak", *per_arch(ev, "soak", judge_soak))
    if a.skip_tests:
        record("3 status and metrics", ["skipped (--skip-tests)"], "")
    else:
        record("3 status and metrics", *status_tests())
    record("4 fuzz targets without findings", *judge_fuzz(ev))
    record("5 hostile plugin suite", *per_arch(ev, "guvenlik", judge_hostile))
    record("6 phase 4 gate still passes", *per_arch(ev, "gate-faz4", judge_gate4))

    passed = all(r["ok"] for r in results)
    print(f"gate faz-5: {'PASSED' if passed else 'FAILED'}")
    if a.out:
        a.out.write_text(
            json.dumps(
                {
                    "gate": "faz-5",
                    "date": datetime.date.today().isoformat(),
                    "passed": passed,
                    "criteria": results,
                },
                indent=1,
            )
            + "\n"
        )
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
