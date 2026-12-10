#!/usr/bin/env python3
"""RUSTSEC advisory scan (faz-8/02): runs `cargo audit --json` on Cargo.lock
and fails on any vulnerability or yanked crate that is not in the ignore
list (scripts/rustsec_ignore.txt: `RUSTSEC-YYYY-NNNN | reason`, one per
line). Other warnings (unmaintained, unsound) are reported. Every finding
says whether a product crate (everything but serveslot-bench, the
competitor comparison) depends on it.

  python3 scripts/rustsec_audit.py [--out rustsec.json]

Needs cargo-audit (`cargo install cargo-audit --locked`; CI only, not a
dependency of any crate).
"""

import argparse
import json
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PRODUCT = ["serveslot-proto", "serveslot-sdk", "serveslot-core", "serveslot", "serveslotd", "serveslot-stage"]


def ignored():
    out = {}
    p = ROOT / "scripts/rustsec_ignore.txt"
    for line in p.read_text().splitlines() if p.exists() else []:
        if line.strip() and not line.startswith("#"):
            rid, _, why = line.partition("|")
            if not why.strip():
                sys.exit(f"{p}: {rid.strip()} has no reason")
            out[rid.strip()] = why.strip()
    return out


def product_deps():
    """Crate names the product crates use (normal and build dependencies)."""
    names = set()
    for p in PRODUCT:
        r = subprocess.run(["cargo", "tree", "--locked", "-p", p, "-e", "normal,build", "--prefix", "none",
                            "--format", "{p}"], cwd=ROOT, capture_output=True, text=True)
        names |= {line.split()[0] for line in r.stdout.splitlines() if line.strip()}
    return names


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out")
    a = ap.parse_args()
    ign = ignored()
    cmd = ["cargo", "audit", "--json"] + [x for rid in ign for x in ("--ignore", rid)]
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    try:
        d = json.loads(r.stdout)
    except ValueError:
        sys.exit(f"cargo audit gave no report (exit {r.returncode}): {r.stderr[-800:]}")
    used = product_deps()
    findings = []
    for v in d["vulnerabilities"]["list"]:
        a_, p = v["advisory"], v["package"]
        findings.append({"kind": "vulnerability", "id": a_["id"], "crate": p["name"], "version": p["version"],
                         "title": a_["title"], "patched": v["versions"]["patched"], "product": p["name"] in used,
                         "fails": True})
    for kind, items in d.get("warnings", {}).items():
        for w in items:
            a_, p = w.get("advisory") or {}, w["package"]
            findings.append({"kind": kind, "id": a_.get("id"), "crate": p["name"], "version": p["version"],
                             "title": a_.get("title"), "product": p["name"] in used,
                             "fails": kind == "yanked" and a_.get("id") not in ign})
    passed = not any(f["fails"] for f in findings)
    out = {"check": "rustsec", "date": time.strftime("%Y-%m-%d"), "passed": passed,
           "database": d.get("database", {}), "dependencies": d["lockfile"]["dependency-count"],
           "ignored": ign, "findings": findings}
    for f in findings:
        print(f"  {'FAIL' if f['fails'] else 'note'}  {f['kind']} {f['id']} {f['crate']} {f['version']}"
              f"{' (product)' if f['product'] else ' (bench only)'}: {f['title']}")
    if a.out:
        Path(a.out).write_text(json.dumps(out, indent=1) + "\n")
    print(f"rustsec: {'PASS' if passed else 'FAIL'} ({out['dependencies']} crates, "
          f"{d['database'].get('advisory-count')} advisories, {len(findings)} findings)")
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
