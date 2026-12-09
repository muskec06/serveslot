#!/usr/bin/env python3
"""Phase 6 gate (faz-6/06): does Serveslot work on a Linux desktop? Judges
the evidence CI produced on one commit, both architectures (x86_64,
aarch64), and runs the phase 5 gate on the same evidence.

Criteria (docs/steps/faz-6/06-faz6-kapisi.md):
  1. user session: serveslotd as a systemd user service without root
     (scripts/user_session_check.py, linux.yml `user-session`);
  2. hostile plugins without root: every check of the user-mode suite
     (scripts/hostile_check.py --user, linux.yml `user-session`);
  3. embedded soak: at least 30 minutes, every criterion met, and the
     package churn leak check (thousands of install/remove cycles, RSS
     levels off; D-073) (scripts/embedded_soak.py [--churn], linux.yml
     `embedded-soak`);
  4. desktop demo: the Tk window stays up while each plugin of the
     C -> Python -> Rust chain crashes, headless (scripts/
     desktop_demo_check.py, linux.yml `desktop-demo`);
  5. idle cost within the D-071/D-072 budgets: serveslotd as user and as
     root, and an embedded host (scripts/idle_cost.py, linux.yml
     `idle-cost`);
  6. phase 5 gate still passes (scripts/gate_faz5.py on the same evidence).

Evidence files in --evidence (CI artifact names):
  kullanici-oturumu-{x86,arm64}.json, guvenlik-kullanici-{x86,arm64}.json,
  gomulu-soak-{x86,arm64}.json, gomulu-churn-{x86,arm64}.json, masaustu-{x86,arm64}.json,
  bosta-{kullanici,sistem,gomulu}-{x86,arm64}.json, and the phase 5 set
  (upgrade-, soak-, guvenlik-, gate-faz4-{x86,arm64}.json, fuzz.json).

usage: python3 scripts/gate_faz6.py --evidence <dir> [--skip-tests] [--out results/<date>-gate-faz6.json]
"""

import argparse
import datetime
import json
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from gate_faz5 import all_true, judge_hostile, load, per_arch  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
ARCHES = ("x86", "arm64")
EMBEDDED_SOAK_MIN_S = 1800


def passed_checks(d):
    bad = all_true(d.get("checks", {}))
    if not d.get("passed"):
        bad.append("passed is false")
    return bad


def judge_session(d):
    return passed_checks(d), f"{len(d.get('checks', {}))} checks"


def judge_embedded_soak(d):
    bad = passed_checks(d)
    if d.get("duration_s", 0) < EMBEDDED_SOAK_MIN_S:
        bad.append(f"duration {d.get('duration_s')} s < {EMBEDDED_SOAK_MIN_S} s")
    r, s = d.get("report") or {}, d.get("summary", {})
    return bad, (f"{d.get('duration_s')} s, {r.get('kills')} kills, {r.get('package_cycles')} package cycles, "
                 f"RSS {s.get('rss_kb_first_third_median')} -> {s.get('rss_kb_last_third_median')} KB")


def judge_churn(d):
    bad = passed_checks(d)
    if d.get("check") != "embedded-churn":
        bad.append(f"check is {d.get('check')!r}, not 'embedded-churn'")
    s = d.get("summary", {})
    return bad, (f"churn {s.get('package_cycles')} cycles, RSS {s.get('rss_kb_second_quarter_median')} -> "
                 f"{s.get('rss_kb_last_quarter_median')} KB (allowed +{s.get('rss_kb_allowed_growth')})")


def judge_desktop(d):
    a = d.get("app") or {}
    return passed_checks(d), (f"{len(d.get('checks', {}))} checks; {len(a.get('crashes', []))} crashes, "
                              f"lost {a.get('lost')} of {a.get('sent')} frames, back after {d.get('restart_s')} s")


def idle_judge(mode):
    def judge(d):
        i = d.get("idle", {})
        return passed_checks(d), (f"{mode}: {i.get('serveslotd_wakeups_per_s')} wake-ups/s, "
                                  f"CPU {i.get('serveslotd_cpu_percent')} %, RSS {i.get('serveslotd_rss_kb')} KB")
    return judge


def idle(ev):
    problems, notes = [], []
    for mode in ("kullanici", "sistem", "gomulu"):
        p, n = per_arch(ev, f"bosta-{mode}", idle_judge(mode))
        problems += p
        notes.append(n)
    return problems, " | ".join(notes)


def gate5(ev, skip_tests):
    cmd = [sys.executable, str(ROOT / "scripts/gate_faz5.py"), "--evidence", str(ev)]
    if skip_tests:
        cmd.append("--skip-tests")
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    lines = r.stdout.strip().splitlines()
    fails = [x for x in lines if x.startswith("FAIL") or x.startswith("      -")]
    return ([] if r.returncode == 0 else fails or [r.stderr[-500:]]), (lines[-1] if lines else "no output")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--evidence", type=Path, required=True)
    ap.add_argument("--skip-tests", action="store_true", help="passed on to the phase 5 gate")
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

    record("1 serveslotd in a user session", *per_arch(ev, "kullanici-oturumu", judge_session))
    record("2 hostile plugins without root", *per_arch(ev, "guvenlik-kullanici", judge_hostile))
    soak_bad, soak_note = per_arch(ev, "gomulu-soak", judge_embedded_soak)
    churn_bad, churn_note = per_arch(ev, "gomulu-churn", judge_churn)
    record("3 embedded soak", soak_bad + churn_bad, f"{soak_note} | {churn_note}")
    record("4 desktop demo survives plugin crashes", *per_arch(ev, "masaustu", judge_desktop))
    record("5 idle cost within budget", *idle(ev))
    record("6 phase 5 gate still passes", *gate5(ev, a.skip_tests))

    passed = all(r["ok"] for r in results)
    print(f"gate faz-6: {'PASSED' if passed else 'FAILED'}")
    if a.out:
        a.out.write_text(json.dumps({"gate": "faz-6", "date": datetime.date.today().isoformat(), "passed": passed,
                                     "criteria": results}, indent=1) + "\n")
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
