#!/usr/bin/env python3
"""Licenses and known vulnerabilities of everything that ships (faz-4/02).

Walks `cargo metadata` from the shipped crates (normal and build
dependencies on every target; dev-dependencies and serveslot-bench are not
shipped), checks each crate's license expression against the allowed list
and writes THIRD_PARTY_NOTICES.md and a JSON summary.

Known vulnerabilities: every shipped crate and version is looked up in the
OSV database (api.osv.dev, which carries the RustSec advisories); --offline
skips it.

An expression passes when it can be satisfied with allowed licenses:
`A OR B` needs one side, `A AND B` / `A WITH X` need both / A.

usage: python3 scripts/license_audit.py [--offline] [--out results/<date>-lisans-denetimi.json] [--notices THIRD_PARTY_NOTICES.md]
"""

import argparse
import datetime
import json
import re
import subprocess
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SHIPPED = ["serveslot-proto", "serveslot-sdk", "serveslot-core", "serveslotd", "serveslot", "serveslot-stage"]
ALLOWED = {"MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "Unicode-3.0",
           "Unicode-DFS-2016", "0BSD", "CC0-1.0", "BSL-1.0", "Unlicense", "MIT-0"}
EXCEPTIONS = {"LLVM-exception"}  # `Apache-2.0 WITH LLVM-exception`
OURS = "AGPL-3.0-only"


def satisfied(expr):
    """True if the SPDX expression can be met with ALLOWED licenses."""
    toks = re.findall(r"\(|\)|[A-Za-z0-9.+\-]+", expr.replace("/", " OR "))
    pos = 0

    def atom():
        nonlocal pos
        t = toks[pos]
        pos += 1
        if t == "(":
            v = disj()
            pos += 1  # ")"
        else:
            v = t.rstrip("+") in ALLOWED
        if pos < len(toks) and toks[pos] == "WITH":
            v = v and toks[pos + 1] in EXCEPTIONS
            pos += 2
        return v

    def conj():
        nonlocal pos
        v = atom()
        while pos < len(toks) and toks[pos] == "AND":
            pos += 1
            v = atom() and v
        return v

    def disj():
        nonlocal pos
        v = conj()
        while pos < len(toks) and toks[pos] == "OR":
            pos += 1
            v = conj() or v
        return v

    return disj()


def osv(rows):
    """Advisory ids per crate from OSV's batch query (crates.io ecosystem)."""
    body = json.dumps({"queries": [{"package": {"name": r["name"], "ecosystem": "crates.io"},
                                    "version": r["version"]} for r in rows]}).encode()
    req = urllib.request.Request("https://api.osv.dev/v1/querybatch", data=body,
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=60) as resp:
        res = json.load(resp)["results"]
    return [[v["id"] for v in (r.get("vulns") or [])] for r in res]


def main():
    today = datetime.date.today().isoformat()
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=str(ROOT / f"results/{today}-lisans-denetimi.json"))
    ap.add_argument("--notices", default=str(ROOT / "THIRD_PARTY_NOTICES.md"))
    ap.add_argument("--offline", action="store_true", help="skip the OSV vulnerability lookup")
    a = ap.parse_args()
    meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked"],
                                     cwd=ROOT, check=True, capture_output=True, text=True).stdout)
    pkgs = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    start = [p["id"] for p in meta["packages"] if p["name"] in SHIPPED and p["source"] is None]
    seen, todo = set(), list(start)
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        for d in nodes[i]["deps"]:
            if any(k["kind"] in (None, "build") for k in d["dep_kinds"]):
                todo.append(d["pkg"])
    rows, bad = [], []
    for i in sorted(seen, key=lambda i: (pkgs[i]["name"], pkgs[i]["version"])):
        p = pkgs[i]
        if p["source"] is None:
            continue  # our own crates
        lic = p.get("license") or ""
        ok = bool(lic) and satisfied(lic)
        row = {"name": p["name"], "version": p["version"], "license": lic or None,
               "license_file": bool(p.get("license_file")), "repository": p.get("repository"), "ok": ok}
        rows.append(row)
        if not ok:
            bad.append(row)
    vulns = None
    if not a.offline:
        vulns = []
        for r, ids in zip(rows, osv(rows)):
            r["advisories"] = ids
            if ids:
                vulns.append({"name": r["name"], "version": r["version"], "advisories": ids})
    out = {"audit": "licenses and advisories", "date": today, "shipped_crates": SHIPPED, "our_license": OURS,
           "allowed": sorted(ALLOWED), "crates": len(rows), "not_allowed": bad,
           "advisory_source": None if a.offline else "https://api.osv.dev (RustSec and GHSA)",
           "advisories": vulns, "rows": rows}
    Path(a.out).write_text(json.dumps(out, indent=1) + "\n")
    lines = ["# Third-party notices", "",
             "Serveslot's shipped programs and libraries include the following crates, under the",
             "licenses shown (generated by `scripts/license_audit.py`; full license texts are in",
             "each crate's source on crates.io).", "",
             "| Crate | Version | License |", "| --- | --- | --- |"]
    lines += [f"| {r['name']} | {r['version']} | {r['license']} |" for r in rows]
    Path(a.notices).write_text("\n".join(lines) + "\n")
    print(f"{len(rows)} third-party crates; not allowed: {len(bad)}; "
          f"with advisories: {'not checked' if vulns is None else len(vulns)}")
    for r in bad:
        print(f"  license {r['name']} {r['version']}: {r['license']}")
    for v in vulns or []:
        print(f"  advisory {v['name']} {v['version']}: {', '.join(v['advisories'])}")
    sys.exit(1 if bad or vulns else 0)


if __name__ == "__main__":
    main()
