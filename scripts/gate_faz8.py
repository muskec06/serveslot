#!/usr/bin/env python3
"""Phase 8 gate (faz-8/07): security audit and hardening. Judges the
evidence CI produced on one commit (scripts/collect_evidence.py) plus checks
run here, and runs the phase 7 gate on the same evidence.

Criteria (docs/steps/faz-8/07-faz8-kapisi.md):
  1. RUSTSEC: no vulnerable or yanked crate outside the reasoned ignore list
     (scripts/rustsec_audit.py, audit.yml: rustsec.json);
  2. shared memory attacks: every attack of the hostile publisher/subscriber
     suite (crates/serveslot-core/tests/sdks.rs hostile_plugin_on_shared_memory)
     meets its expectation on Linux x86_64 and aarch64 (linux.yml `hostile`:
     saldiri-{x86,arm64}.json), macOS arm64 and Windows x86
     (saldiri-arm64-macos.json, saldiri-x86-windows.json);
  3. unsafe: no `unsafe` without a reason (scripts/unsafe_audit.py, here) and
     ASan and TSan clean (sanitize.yml: sanitize-{address,thread}.json);
  4. macOS and Windows hostile suite: the macos and windows workflows
     (sandbox, limits and SDK attack tests) passed on the commit
     (ci-runs.json);
  5. packages and review: the package attack tests pass (here) and every
     finding of results/2026-12-11-guvenlik-incelemesi.json is fixed or
     documented as a known limit;
  6. phase 7 gate still passes (scripts/gate_faz7.py on the same evidence).

usage: python3 scripts/gate_faz8.py --evidence <dir> [--skip-tests] [--out results/<date>-gate-faz8.json]
"""

import argparse
import datetime
import json
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from gate_faz5 import load  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
REVIEW = ROOT / "results/2026-12-11-guvenlik-incelemesi.json"
# (attack, lossless) -> 2: every victim reads every record, no restart;
# 1: victims finish without a restart; 0: known limit (garbage written by
# the publisher itself), the attacker must only have run. Same table as the
# test (sdks.rs).
ATTACKS = {
    ("zero-waiters", False): 2,
    ("spam-words", False): 2,
    ("garbage-ring", False): 0,
    ("freeze", True): 2,
    ("cursors-low", True): 2,
    ("cursors-free", True): 2,
    ("cursors-high", True): 2,
    ("zero-waiters", True): 2,
    ("spam-words", True): 2,
    ("joins-frozen", True): 2,
}
VICTIMS = ("c-sub", "py-sub", "rs-sub")
ATTACK_FILES = ("saldiri-x86.json", "saldiri-arm64.json", "saldiri-arm64-macos.json", "saldiri-x86-windows.json")


def judge_rustsec(ev):
    d, err = load(ev, "rustsec.json")
    if d is None:
        return [err], ""
    bad = [] if d.get("passed") else ["passed is false"]
    return bad, f"{d.get('dependencies')} crates, ignored {len(d.get('ignored', []))}"


def clean(summary):
    return bool(re.search(r"gaps[= ]0 lost[= ]0", summary or ""))


def judge_attack_file(text):
    bad, seen = [], set()
    for line in text.splitlines():
        if not line.strip():
            continue
        a = json.loads(line)
        key = (a["attack"], a["lossless"])
        seen.add(key)
        tag = f"{a['attack']}{' lossless' if a['lossless'] else ''}"
        expect = ATTACKS.get(key)
        if expect is None:
            continue
        if not a.get("hostile_ran"):
            bad.append(f"{tag}: attacker did not run")
        vs = [a.get(v, {}) for v in VICTIMS]
        if expect >= 1:
            if not all(v.get("finished") for v in vs):
                bad.append(f"{tag}: a victim stalled")
            if any(v.get("restarts") != 0 for v in vs):
                bad.append(f"{tag}: a victim restarted")
        if expect == 2 and not all(clean(v.get("summary")) for v in vs):
            bad.append(f"{tag}: records lost")
    for k in sorted(set(ATTACKS) - seen):
        bad.append(f"{k[0]}{' lossless' if k[1] else ''}: not run")
    return bad, len(seen)


def judge_attacks(ev):
    problems, notes = [], []
    for name in ATTACK_FILES:
        p = ev / name
        if not p.exists():
            problems.append(f"{name} missing")
            continue
        bad, n = judge_attack_file(p.read_text())
        problems += [f"{name}: {x}" for x in bad]
        notes.append(f"{name}: {n} attacks")
    return problems, "; ".join(notes)


def judge_unsafe(ev):
    problems, notes = [], []
    r = subprocess.run([sys.executable, str(ROOT / "scripts/unsafe_audit.py")], cwd=ROOT,
                       capture_output=True, text=True)
    line = (r.stdout.strip().splitlines() or ["no output"])[-1]
    if r.returncode != 0:
        problems.append(f"unsafe_audit: {line}")
    notes.append(line)
    for s in ("address", "thread"):
        d, err = load(ev, f"sanitize-{s}.json")
        if d is None:
            problems.append(err)
            continue
        pk = d.get("packages", [])
        if not pk:
            problems.append(f"{s}: no packages")
        problems += [f"{s}: {p['package']} {p['result']}" for p in pk if p.get("result") != "ok"]
        notes.append(f"{s} {len(pk)} packages ({d.get('rustc', '')[:28]})")
    return problems, "; ".join(notes)


def judge_platform_runs(ev):
    d, err = load(ev, "ci-runs.json")
    if d is None:
        return [err], ""
    runs = d.get("runs", {})
    problems, notes = [], []
    for wf in ("macos", "windows", "linux", "audit"):
        r = runs.get(wf)
        if r is None:
            problems.append(f"{wf}: no completed run")
            continue
        if r.get("conclusion") != "success":
            problems.append(f"{wf}: {r.get('conclusion')} ({r.get('url')})")
        notes.append(f"{wf} {r.get('conclusion')}")
    return problems, f"{d.get('sha', '')[:7]}: " + ", ".join(notes)


def judge_packages_and_review(skip_tests):
    problems, notes = [], []
    if not skip_tests:
        r = subprocess.run(["cargo", "test", "--locked", "-p", "serveslot-core", "--test", "package_attacks"],
                           cwd=ROOT, capture_output=True, text=True)
        out = r.stdout + r.stderr
        res = next((x for x in out.splitlines() if x.startswith("test result:")), "no result line")
        if r.returncode != 0:
            problems.append(out[-800:])
        notes.append(f"package_attacks {res}")
    d = json.loads(REVIEW.read_text())
    open_ = [f["id"] for f in d["findings"]
             if not (re.match(r"(fixed|documented)\b", f["status"]) or "documented" in f["status"])]
    problems += [f"finding {i} still open" for i in open_]
    notes.append(f"review {len(d['findings']) - len(open_)}/{len(d['findings'])} fixed or documented")
    return problems, "; ".join(notes)


def gate7(ev, skip_tests):
    cmd = [sys.executable, str(ROOT / "scripts/gate_faz7.py"), "--evidence", str(ev)]
    if skip_tests:
        cmd.append("--skip-tests")
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    lines = r.stdout.strip().splitlines()
    fails = [x for x in lines if x.startswith("FAIL") or x.startswith("      -")]
    return ([] if r.returncode == 0 else fails or [r.stderr[-500:]]), (lines[-1] if lines else "no output")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--evidence", type=Path, required=True)
    ap.add_argument("--skip-tests", action="store_true", help="no local cargo tests (here and in the older gates)")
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

    record("1 RUSTSEC clean", *judge_rustsec(ev))
    record("2 shared memory attacks on four platforms", *judge_attacks(ev))
    record("3 unsafe audited, ASan and TSan clean", *judge_unsafe(ev))
    record("4 macOS and Windows hostile suites", *judge_platform_runs(ev))
    record("5 package attacks and review findings", *judge_packages_and_review(a.skip_tests))
    record("6 phase 7 gate still passes", *gate7(ev, a.skip_tests))

    passed = all(r["ok"] for r in results)
    print(f"gate faz-8: {'PASSED' if passed else 'FAILED'}")
    if a.out:
        a.out.write_text(json.dumps({"gate": "faz-8", "date": datetime.date.today().isoformat(), "passed": passed,
                                     "criteria": results}, indent=1) + "\n")
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
