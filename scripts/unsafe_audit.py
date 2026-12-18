#!/usr/bin/env python3
"""Lists every `unsafe` in the Rust sources and fails on any without a reason
(faz-8/04, project rule: `unsafe` only at the fd/mmap/FFI boundary, with a
comment saying why it is sound).

Accepted reasons:
- `unsafe { .. }` blocks and `unsafe impl`: a `// SAFETY:` comment on the same
  line or in the comment lines (and attributes) right above the statement.
- `unsafe fn` (and trait methods): a `/// # Safety` section in its docs, or a
  `// SAFETY:` comment as above.
- `unsafe extern` blocks: a `// SAFETY:` comment as above (what the
  declarations promise).
Lines inside a statement count as "above" until the previous `;`, `{` or `}`
line, so a block in the middle of a multi-line expression may carry its
comment where the expression starts.

Usage: python3 scripts/unsafe_audit.py [--list] [--json out.json]
"""
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
UNSAFE = re.compile(r"\bunsafe\b(?!_)")
STRING = re.compile(r'"(?:\\.|[^"\\])*"')
# How far up a reason may be (a long statement plus its comment block).
LOOKBACK = 25


def code_part(line):
    """The line without string literals and `//` comments."""
    line = STRING.sub('""', line)
    i = line.find("//")
    return line if i < 0 else line[:i]


def kind(code):
    after = code[UNSAFE.search(code).end():].lstrip()
    if re.match(r'(extern\s*("[^"]*"|"")?\s*)?fn\b', after):
        return "fn"
    for k in ("impl", "extern", "trait"):
        if after.startswith(k):
            return k
    return "block"


def reason(lines, i, k):
    """Whether line i (0-based) has a reason, by the rules above."""
    if "SAFETY" in lines[i]:
        return True
    in_doc = False
    for j in range(i - 1, max(-1, i - LOOKBACK), -1):
        s = lines[j].strip()
        if "SAFETY:" in s or (k == "fn" and s.startswith("///") and "# Safety" in s):
            return True
        if s.startswith("//") or s.startswith("#[") or s.startswith("#!["):
            in_doc = True
            continue
        if in_doc:
            # The comment block above the statement ended without a reason.
            return False
        c = code_part(s)
        if c.endswith((";", "{", "}")) or not s:
            return False
    return False


def scan():
    files = subprocess.run(["git", "ls-files", "*.rs"], cwd=ROOT, capture_output=True,
                           text=True, check=True).stdout.split()
    found = []
    for f in files:
        lines = (ROOT / f).read_text(encoding="utf-8").splitlines()
        for i, line in enumerate(lines):
            c = code_part(line)
            if not UNSAFE.search(c):
                continue
            k = kind(c)
            found.append({"file": f, "line": i + 1, "kind": k, "ok": reason(lines, i, k),
                          "text": line.strip()[:120]})
    return found


def main():
    found = scan()
    bad = [u for u in found if not u["ok"]]
    if "--list" in sys.argv:
        for u in found:
            print(f'{"ok " if u["ok"] else "BAD"} {u["file"]}:{u["line"]} {u["kind"]}: {u["text"]}')
    by_kind = {}
    for u in found:
        by_kind[u["kind"]] = by_kind.get(u["kind"], 0) + 1
    if "--json" in sys.argv:
        out = sys.argv[sys.argv.index("--json") + 1]
        per_file = {}
        for u in found:
            per_file[u["file"]] = per_file.get(u["file"], 0) + 1
        Path(out).write_text(json.dumps({"check": "unsafe-audit", "total": len(found),
                                         "without_reason": len(bad), "by_kind": by_kind,
                                         "per_file": per_file,
                                         "missing": [f'{u["file"]}:{u["line"]}' for u in bad]},
                                        indent=1) + "\n")
    for u in bad:
        print(f'unsafe without a SAFETY reason: {u["file"]}:{u["line"]}: {u["text"]}')
    kinds = ", ".join(f"{k} {n}" for k, n in sorted(by_kind.items()))
    print(f"unsafe audit: {len(found)} uses ({kinds}), {len(bad)} without a reason")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
