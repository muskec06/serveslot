#!/usr/bin/env python3
"""Builds every workspace crate on its own (cargo build --message-format=json)
and records which crates build and every compile error (crate, file, line,
message). Errors are also printed as GitHub annotations. Exit 1 if any crate
fails. Used by .github/workflows/macos.yml (faz-2/01).

usage: python3 scripts/ci_build.py [--out build.json]
"""

import argparse
import json
import platform
import subprocess
import sys

CRATES = ["serveslot-proto", "serveslot-sdk", "serveslot-core", "serveslotd", "serveslot",
          "serveslot-bench", "serveslot-stage"]


def build(crate):
    p = subprocess.run(["cargo", "build", "-p", crate, "--all-targets", "--message-format=json"],
                       capture_output=True, text=True)
    errors = []
    for line in p.stdout.splitlines():
        try:
            m = json.loads(line)
        except ValueError:
            continue
        msg = m.get("message") or {}
        if m.get("reason") != "compiler-message" or msg.get("level") != "error":
            continue
        span = next((s for s in msg.get("spans", []) if s.get("is_primary")), None) or {}
        errors.append({"package": m.get("package_id", "").split("#")[0].split("/")[-1],
                       "file": span.get("file_name"), "line": span.get("line_start"),
                       "code": (msg.get("code") or {}).get("code"), "message": msg.get("message")})
    return p.returncode == 0, errors, p.stderr[-2000:]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out")
    a = ap.parse_args()
    res = {"machine": {"system": platform.system(), "release": platform.release(),
                       "arch": platform.machine()}, "crates": {}}
    seen = set()
    for c in CRATES:
        ok, errors, tail = build(c)
        res["crates"][c] = {"ok": ok, "errors": errors, "stderr_tail": "" if ok else tail}
        print(f"{'ok  ' if ok else 'FAIL'} {c}: {len(errors)} errors", flush=True)
        for e in errors:
            key = (e["file"], e["line"], e["message"])
            if key in seen:
                continue
            seen.add(key)
            print(f"::error file={e['file']},line={e['line']}::{c}: {e['message']}")
    res["all_ok"] = all(v["ok"] for v in res["crates"].values())
    if a.out:
        with open(a.out, "w") as f:
            json.dump(res, f, indent=1)
            f.write("\n")
    sys.exit(0 if res["all_ok"] else 1)


if __name__ == "__main__":
    main()
