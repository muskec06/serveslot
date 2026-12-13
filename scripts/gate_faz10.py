#!/usr/bin/env python3
"""Phase 10 gate (faz-10/04): v0.1.0 release readiness. Judges the CI
evidence of one commit (scripts/collect_evidence.py), the draft release made
from it, and checks run here; runs the phase 9 gate on the same evidence.

Criteria (docs/steps/faz-10/04-faz10-kapisi.md):
  1. documents consistent: scripts/docs_check.py finds no broken reference;
     CHANGELOG has a section for the Cargo.toml version;
  2. install smoke: docs/INSTALL.md and the README Quick start run as written
     in 10 containers (5 distributions x 2 architectures, kurulum-*.json)
     and in systemd containers on both architectures, service blocks
     included (kurulum-dumani-{x86,arm64}.json);
  3. signing rehearsal: on both architectures every package verifies and a
     tampered package, an edited SHA256SUMS, an out-of-scope key and an
     untrusted key are refused (yayin-provasi-<arch>.json, linux.yml); the
     release workflow's own rehearsal (results/*-yayin-provasi.json) passed;
  4. rc draft: the release workflow passed on the commit and a draft release
     for --tag points at it with deb, rpm, tar.gz and SHA256SUMS for x86_64
     and aarch64 (not published);
  5. phase 9 gate still passes (scripts/gate_faz9.py on the same evidence,
     with its accepted exception D-112).

usage: python3 scripts/gate_faz10.py --evidence <dir> --tag v0.1.0-rc.N [--skip-tests] [--out results/<date>-gate-faz10.json]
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
REPO = "muskec06/serveslot"
IMAGES = ("debian-12", "debian-13", "ubuntu-24.04", "fedora-42", "almalinux-10")
ARCHES = ("x86_64", "aarch64")
NEGATIVE = ("tampered package", "edited SHA256SUMS", "out-of-scope key", "untrusted key")


def version():
    m = re.search(r'^version = "(.*)"', (ROOT / "Cargo.toml").read_text(), re.M)
    return m.group(1)


def judge_docs():
    r = subprocess.run([sys.executable, str(ROOT / "scripts/docs_check.py")], cwd=ROOT,
                       capture_output=True, text=True)
    out = (r.stdout + r.stderr).strip().splitlines()
    problems = [] if r.returncode == 0 else out[-10:]
    v = version()
    if not re.search(rf"^## \[{re.escape(v)}\]", (ROOT / "CHANGELOG.md").read_text(), re.M):
        problems.append(f"CHANGELOG.md has no [{v}] section")
    return problems, f"{out[-1] if out else 'no output'}; CHANGELOG [{v}]"


def judge_install(ev):
    problems, seen = [], []
    for f in sorted(Path(ev).glob("kurulum-*.json")):
        if f.name.startswith("kurulum-dumani-"):
            continue
        d = json.loads(f.read_text())
        tag = f.stem[len("kurulum-"):]
        seen.append(tag)
        res = [b["result"] for b in d.get("blocks", [])]
        if not d.get("passed") or "fail" in res or res.count("ok") == 0:
            problems.append(f"{tag}: passed={d.get('passed')} {res}")
    want = {f"{i}-{a}" for i in IMAGES for a in ARCHES}
    problems += [f"{t}: no result" for t in sorted(want - set(seen))]
    sd = []
    for tag in ("x86", "arm64"):
        d, err = load(ev, f"kurulum-dumani-{tag}.json")
        if d is None:
            problems.append(err)
            continue
        kinds = sorted(d.get("runs", {}))
        if not d.get("passed") or d.get("systemd_blocks_ok", 0) < 2 or kinds != ["deb", "rpm"]:
            problems.append(f"kurulum-dumani-{tag}: passed={d.get('passed')} systemd blocks "
                            f"{d.get('systemd_blocks_ok')} kinds {kinds}")
        sd.append(f"{tag} {d.get('systemd_blocks_ok')} systemd blocks")
    return problems, f"{len(want & set(seen))}/{len(want)} containers; systemd: " + ", ".join(sd)


def judge_rehearsal(ev):
    problems, notes = [], []
    for arch in ARCHES:
        d, err = load(ev, f"yayin-provasi-{arch}.json")
        if d is None:
            problems.append(err)
            continue
        checks = {c["check"]: c["passed"] for c in d.get("checks", [])}
        pk, n = d.get("packages_verified", 0), len(d.get("packages", []))
        if not d.get("passed") or n < 3 or pk != n:
            problems.append(f"{arch}: passed={d.get('passed')} packages {pk}/{n}")
        for neg in NEGATIVE:
            got = [v for k, v in checks.items() if k.startswith(neg)]
            if not got or not all(got):
                problems.append(f"{arch}: '{neg}' not refused")
        notes.append(f"{arch} {pk}/{n} packages, {sum(checks.values())}/{len(checks)} checks")
    rr = sorted((ROOT / "results").glob("*-yayin-provasi.json"))
    if not rr or not json.loads(rr[-1].read_text()).get("passed"):
        problems.append("release.yml rehearsal: no passing results/*-yayin-provasi.json")
    else:
        notes.append(f"release.yml rehearsal {rr[-1].name}")
    return problems, "; ".join(notes)


def gh(path):
    r = subprocess.run(["gh", "api", path], capture_output=True, text=True)
    if r.returncode:
        raise RuntimeError(r.stderr.strip()[-300:])
    return json.loads(r.stdout)


def judge_draft(ev, tag):
    problems = []
    d, err = load(ev, "ci-runs.json")
    if d is None:
        return [err], ""
    sha = d.get("sha", "")
    rel = d.get("runs", {}).get("release")
    if rel is None or rel.get("conclusion") != "success":
        problems.append(f"release workflow: {rel and rel.get('conclusion')} {rel and rel.get('url')}")
    try:
        drafts = [r for r in gh(f"repos/{REPO}/releases?per_page=100") if r["tag_name"] == tag]
    except RuntimeError as e:
        return problems + [f"releases: {e}"], ""
    if len(drafts) != 1:
        return problems + [f"{len(drafts)} releases named {tag}"], ""
    r = drafts[0]
    if not r["draft"]:
        problems.append(f"{tag} is published, not a draft")
    if r.get("target_commitish") != sha:
        problems.append(f"{tag} targets {r.get('target_commitish')}, evidence is {sha}")
    names = {a["name"] for a in r["assets"]}
    v = version()
    want = {f"serveslot_{v}_amd64.deb", f"serveslot_{v}_arm64.deb", f"serveslot-{v}-1.x86_64.rpm",
            f"serveslot-{v}-1.aarch64.rpm"}
    want |= {f"serveslot-{v}-linux-{a}.tar.gz" for a in ARCHES} | {f"SHA256SUMS-linux-{a}" for a in ARCHES}
    problems += [f"asset {n} missing" for n in sorted(want - names)]
    signed = sorted(n for n in names if n.endswith(".sig"))
    return problems, (f"{tag} draft={r['draft']} @ {sha[:7]}, {len(names)} assets "
                      f"({len(want & names)}/{len(want)} required), "
                      + ("signed" if signed else "unsigned (no release key yet)"))


def gate9(ev, skip_tests):
    cmd = [sys.executable, str(ROOT / "scripts/gate_faz9.py"), "--evidence", str(ev)]
    if skip_tests:
        cmd.append("--skip-tests")
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    lines = r.stdout.strip().splitlines()
    fails = [x for x in lines if x.startswith("FAIL") or x.startswith("      -")]
    return ([] if r.returncode == 0 else fails or [r.stderr[-500:]]), (lines[-1] if lines else "no output")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--evidence", type=Path, required=True)
    ap.add_argument("--tag", required=True, help="the rc draft's tag, e.g. v0.1.0-rc.8")
    ap.add_argument("--skip-tests", action="store_true", help="no local cargo tests in the older gates")
    ap.add_argument("--out", type=Path)
    a = ap.parse_args()
    results = []

    def record(name, problems, note):
        ok = not problems
        results.append({"criterion": name, "ok": ok, "note": note, "problems": problems})
        print(f"{'PASS' if ok else 'FAIL'}  {name}: {note}")
        for p in problems:
            print(f"      - {p}")

    record("1 documents consistent", *judge_docs())
    record("2 install smoke from the documents", *judge_install(a.evidence))
    record("3 signing rehearsal", *judge_rehearsal(a.evidence))
    record("4 rc draft from the commit", *judge_draft(a.evidence, a.tag))
    record("5 phase 9 gate still passes", *gate9(a.evidence, a.skip_tests))

    passed = all(r["ok"] for r in results)
    print(f"gate faz-10: {'PASSED' if passed else 'FAILED'}")
    if a.out:
        a.out.write_text(json.dumps({"gate": "faz-10", "date": datetime.date.today().isoformat(), "tag": a.tag,
                                     "passed": passed, "criteria": results}, indent=1) + "\n")
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
