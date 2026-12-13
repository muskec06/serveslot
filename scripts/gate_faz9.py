#!/usr/bin/env python3
"""Phase 9 gate (faz-9/07): the zero-copy SDK API. Judges the CI evidence of
one commit (scripts/collect_evidence.py) plus checks run here, and runs the
phase 8 gate on the same evidence.

Criteria (docs/steps/faz-9/07-faz9-kapisi.md):
  1. borrow API tested: the Rust, C and Python SDK and the embedded host
     (Rust and C ABI) have their borrow tests (run here unless --skip-tests)
     and the linux, macos and windows workflows passed on the commit
     (ci-runs.json);
  2. in-place targets of steps 02-04 on two architectures, 1 MB and 4 MB
     (linux.yml `zero-copy`: kopyasiz-{x86,arm64}.json; on an Intel runner
     the Rust and C paths are judged on the x86-64-v3 build, D-104):
     rust-loan >= 1.5x rust-copy and >= 0.95x rust-inplace (D-110: the
     better of rust-loan / rust-loan-call); c-inplace >= 1.5x c-copy at
     <= 0.6x its CPU; python-inplace >= 1.3x python-copy at <= 0.7x CPU;
  3. hostile suite on the borrow path: every attack meets its expectation
     for every victim, the borrowing C and Python subscribers included, on
     Linux x86_64 and aarch64 (saldiri-{x86,arm64}.json);
  4. chain and comparison in results/: the lossless desktop chain loses
     nothing and meets the phase 7 criterion (*-kopyasiz-zincir.json), and
     the large-record comparison (*-buyuk-kiyas.json) has the Rust and C
     borrow paths >= 3x a Unix socket at >= 1 MB on two architectures
     (Python: reasoned open item, D-109); the commit's own comparison
     (kiyas-{x86,arm64}.json) is reported;
  5. phase 8 gate still passes (scripts/gate_faz8.py on the same evidence).

usage: python3 scripts/gate_faz9.py --evidence <dir> [--skip-tests] [--out results/<date>-gate-faz9.json]
"""

import argparse
import datetime
import json
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from gate_faz5 import load  # noqa: E402
import gate_faz7  # noqa: E402
import gate_faz8  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
SIZES = ("1048576", "4194304")
# (package, cargo test args, test name that must exist in the file)
BORROW_TESTS = [
    ("serveslot-sdk", ["-p", "serveslot-sdk", "--lib", "ring::"], "crates/serveslot-sdk/src/ring.rs",
     ["a_loaned_record_reads_back_through_the_copying_reader", "split_loan_and_borrow_round_trip",
      "a_plugin_dying_mid_borrow_does_not_hold_the_cursor"]),
    ("sdks (C, Python)", ["-p", "serveslot-core", "--test", "sdks", "borrow_apis"],
     "crates/serveslot-core/tests/sdks.rs", ["borrow_apis_write_and_read_in_place"]),
    ("embedded host", ["-p", "serveslot", "--test", "embedded", "by_loan"], "crates/serveslot/tests/embedded.rs",
     ["application_and_plugin_move_big_records_by_loan", "c_abi_moves_big_records_by_loan"]),
]
VICTIMS = ("c-sub", "c-lend", "py-sub", "py-lend", "rs-sub")
# Misses the user accepted (D-112): (runner tag, check name) -> worst value
# accepted. Reported, not failed; a worse value still fails.
ACCEPTED = {("x86", "4 MB c-inplace/copy CPU"): 0.62}


def judge_tests(ev, skip_tests):
    problems, notes = [], []
    for name, args, path, tests in BORROW_TESTS:
        src = (ROOT / path).read_text()
        problems += [f"{name}: test {t} missing" for t in tests if f"fn {t}(" not in src]
        if skip_tests:
            continue
        r = subprocess.run(["cargo", "test", "--locked", "--release", *args], cwd=ROOT,
                           capture_output=True, text=True)
        out = r.stdout + r.stderr
        res = [x for x in out.splitlines() if x.startswith("test result:")]
        passed = sum(int(x.split(" passed")[0].split()[-1]) for x in res if " passed" in x)
        if r.returncode != 0 or passed == 0:
            problems.append(f"{name}: {out[-600:]}")
        notes.append(f"{name} {passed} passed")
    d, err = load(ev, "ci-runs.json")
    if d is None:
        return problems + [err], "; ".join(notes)
    for wf in ("linux", "macos", "windows"):
        r = d.get("runs", {}).get(wf)
        if r is None or r.get("conclusion") != "success":
            problems.append(f"{wf}: {r and r.get('conclusion')} {r and r.get('url')}")
    notes.append(f"CI {d.get('sha', '')[:7]} linux/macos/windows")
    return problems, "; ".join(notes)


def cases(d):
    out = {}
    for c in d.get("cases", []):
        out[(c["path"], str(c["size"]))] = c
    return out


def ratio(by, a, b, size, key="mb_per_s"):
    x, y = by.get((a, size)), by.get((b, size))
    if not x or not y:
        return None
    if key == "cpu":
        x, y = x["cpu_us_per_record"]["total"], y["cpu_us_per_record"]["total"]
    else:
        x, y = x[key], y[key]
    return x / y if x and y else None


def judge_inplace(ev):
    problems, notes = [], []
    for tag in ("x86", "arm64"):
        d, err = load(ev, f"kopyasiz-{tag}.json")
        if d is None:
            problems.append(err)
            continue
        cpu = d["machine"].get("cpu", "")
        base = cases(d)
        native = base
        if "Intel" in cpu or "Xeon" in cpu:
            v3, err = load(ev, f"kopyasiz-{tag}-v3.json")
            if v3 is None:
                problems.append(f"{tag}: Intel runner, {err}")
                continue
            native = cases(v3)
        checks = []
        for size in SIZES:
            mb = f"{int(size) >> 20} MB"
            loan = max((r for r in (ratio(native, p, "rust-inplace", size) for p in ("rust-loan", "rust-loan-call"))
                        if r is not None), default=None)
            checks += [
                (f"{mb} rust-loan/copy", ratio(native, "rust-loan", "rust-copy", size), 1.5, ">="),
                (f"{mb} rust-loan/inplace", loan, 0.95, ">="),
                (f"{mb} c-inplace/copy", ratio(native, "c-inplace", "c-copy", size), 1.5, ">="),
                (f"{mb} c-inplace/copy CPU", ratio(native, "c-inplace", "c-copy", size, "cpu"), 0.6, "<="),
                (f"{mb} python-inplace/copy", ratio(base, "python-inplace", "python-copy", size), 1.3, ">="),
                (f"{mb} python-inplace/copy CPU", ratio(base, "python-inplace", "python-copy", size, "cpu"), 0.7,
                 "<="),
            ]
        for name, v, limit, op in checks:
            if v is None:
                problems.append(f"{tag} {name}: missing")
            elif (v < limit) if op == ">=" else (v > limit):
                ok_to = ACCEPTED.get((tag, name))
                if ok_to is not None and op == "<=" and v <= ok_to:
                    notes.append(f"{tag} {name} {v:.3f} > {limit}, accepted up to {ok_to} (D-112)")
                else:
                    problems.append(f"{tag} {name}: {v:.3f} (want {op} {limit})")
        notes.append(f"{tag} ({cpu[:24]}): " + ", ".join(
            f"{n} {v:.2f}" for n, v, _, _ in checks if v is not None and n.startswith("1 MB")))
    return problems, "; ".join(notes)


def judge_attacks(ev):
    problems, notes = [], []
    gate_faz8.VICTIMS = VICTIMS
    for name in ("saldiri-x86.json", "saldiri-arm64.json"):
        p = ev / name
        if not p.exists():
            problems.append(f"{name} missing")
            continue
        text = p.read_text()
        for v in VICTIMS:
            if f'"{v}"' not in text:
                problems.append(f"{name}: victim {v} absent")
        bad, n = gate_faz8.judge_attack_file(text)
        problems += [f"{name}: {x}" for x in bad]
        notes.append(f"{name}: {n} attacks x {len(VICTIMS)} victims")
    return problems, "; ".join(notes)


def judge_results(ev):
    problems, notes = [], []
    chains = sorted((ROOT / "results").glob("*-kopyasiz-zincir.json"))
    if not chains:
        problems.append("no *-kopyasiz-zincir.json in results/")
    for f in chains:
        d = json.loads(f.read_text())
        bad, note = gate_faz7.judge_lossless(d)
        if "yerel" in f.name:
            # The container run is a smoke test, not a criterion.
            notes.append(f"{f.name}: {'ok' if not bad else 'smoke only'}")
            continue
        problems += [f"{f.name}: {b}" for b in bad]
        notes.append(f"{f.name}: {note}")
    archs = set()
    for f in sorted((ROOT / "results").glob("*-buyuk-kiyas.json")):
        d = json.loads(f.read_text())
        ok = True
        for size, row in d["summary"].items():
            if int(size) < 1 << 20:
                continue
            met = row.get("sdk", {}).get("target_3x_met", {})
            for k in ("rust_borrow_vs_socket", "c_borrow_vs_socket"):
                if not met.get(k):
                    ok = False
                    problems.append(f"{f.name} {size}: {k} {row.get('sdk', {}).get(k)} < 3")
        if ok:
            archs.add(d["machine"]["arch"])
        notes.append(f"{f.name}: Rust/C >= 3x socket {'yes' if ok else 'no'}")
    if len(archs) < 2:
        problems.append(f"large-record comparison meets 3x on {sorted(archs)} only")
    for tag in ("x86", "arm64"):
        d, err = load(ev, f"kiyas-{tag}.json")
        if d is None:
            notes.append(f"kiyas-{tag}.json: {err}")
            continue
        row = d["summary"].get("1048576", {}).get("sdk", {})
        notes.append(f"commit's kiyas-{tag} 1 MB ({d['machine'].get('cpu', '')[:20]}): "
                     + ", ".join(f"{k} {v}" for k, v in row.items() if k != "target_3x_met"))
    return problems, "; ".join(notes)


def gate8(ev, skip_tests):
    cmd = [sys.executable, str(ROOT / "scripts/gate_faz8.py"), "--evidence", str(ev)]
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

    record("1 borrow API tested on three platforms", *judge_tests(ev, a.skip_tests))
    record("2 in-place targets on two architectures", *judge_inplace(ev))
    record("3 hostile suite on the borrow path", *judge_attacks(ev))
    record("4 chain and comparison in results/", *judge_results(ev))
    record("5 phase 8 gate still passes", *gate8(ev, a.skip_tests))

    passed = all(r["ok"] for r in results)
    print(f"gate faz-9: {'PASSED' if passed else 'FAILED'}")
    if a.out:
        a.out.write_text(json.dumps({"gate": "faz-9", "date": datetime.date.today().isoformat(), "passed": passed,
                                     "criteria": results}, indent=1) + "\n")
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
