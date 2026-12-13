#!/usr/bin/env python3
"""Documentation consistency (faz-10/01): every result file, script, example
and source path the user-facing documents name exists, and every relative
link resolves.

Checked: README.md, CHANGELOG.md, SECURITY.md and docs/*.md except the
working notes (STATUS.md, DECISIONS.md and the folders steps, history,
reports, plans). Paths with
placeholders (`<date>`, `...`) are skipped; `{a,b}` is expanded and a
`*` pattern must match at least one file.

  python3 scripts/docs_check.py [--quiet]
Exits 1 and lists every broken reference.
"""

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOP = ("results", "scripts", "examples", "crates", "sdk", "packaging", "docs", "fuzz", ".github")
PATH_RE = re.compile(r"(?<![\w./-])((?:%s)/[\w.{},/@+*-]*[\w}*])" % "|".join(re.escape(t) for t in TOP))
LINK_RE = re.compile(r"\]\(([^)\s]+)\)")


def documents():
    docs = [ROOT / n for n in ("README.md", "CHANGELOG.md", "SECURITY.md") if (ROOT / n).exists()]
    internal = {"STATUS.md", "DECISIONS.md"}  # working notes, not user docs
    return docs + sorted(p for p in (ROOT / "docs").glob("*.md") if p.name not in internal)


def expand(p):
    m = re.search(r"\{([^{}]*)\}", p)
    if not m:
        return [p]
    out = []
    for alt in m.group(1).split(","):
        out += expand(p[:m.start()] + alt + p[m.end():])
    return out


def exists(rel, base):
    if "*" in rel:  # a pattern: at least one file matches
        return any(ROOT.glob(rel)) or any(base.glob(rel))
    for cand in (ROOT / rel, base / rel):
        if cand.exists():
            return True
    return False


def check(doc):
    bad = []
    text = doc.read_text()
    # Fenced code may show commands with paths the reader creates.
    for n, line in enumerate(text.splitlines(), 1):
        for m in PATH_RE.finditer(line):
            ref = m.group(1).rstrip(".,:;")
            if any(x in ref for x in ("<", "...", "$")):
                continue
            if line[m.end():m.end() + 1] == "<":  # e.g. results/<date>-x.json
                continue
            for p in expand(ref):
                if p.endswith("/"):
                    p = p[:-1]
                if not exists(p, doc.parent):
                    bad.append(f"{doc.relative_to(ROOT)}:{n}: {p} does not exist")
        for m in LINK_RE.finditer(line):
            target = m.group(1).split("#", 1)[0]
            if not target or re.match(r"[a-z]+:", target):
                continue
            if not (doc.parent / target).exists():
                bad.append(f"{doc.relative_to(ROOT)}:{n}: link {target} does not resolve")
    return bad


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--quiet", action="store_true")
    a = ap.parse_args()
    docs = documents()
    bad = [b for d in docs for b in check(d)]
    for b in bad:
        print(b)
    if not a.quiet or bad:
        print(f"docs check: {len(docs)} documents, {len(bad)} broken references")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
