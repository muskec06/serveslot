#!/usr/bin/env python3
"""Compact progress summary for reports and handoffs (stdlib only).

Reads docs/STATUS.md, docs/DECISIONS.md, docs/reports/ and git history and
prints a short, token-friendly summary. Pass --tests to also count tests
(runs `cargo test -- --list`).
"""

from __future__ import annotations

import argparse
import re
import subprocess
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
STATUS = ROOT / "docs" / "STATUS.md"
DECISIONS = ROOT / "docs" / "DECISIONS.md"
REPORTS = ROOT / "docs" / "reports"

ROW = re.compile(r"^\|\s*\[(?P<step>[^\]]+)\]\([^)]*\)\s*\|\s*(?P<state>[^|]+?)\s*\|\s*(?P<commit>[^|]*?)\s*\|")


def run(cmd: list[str]) -> str:
    try:
        return subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, check=False).stdout.strip()
    except OSError:
        return ""


def steps() -> list[tuple[str, str, str]]:
    if not STATUS.exists():
        return []
    out = []
    for line in STATUS.read_text(encoding="utf-8").splitlines():
        m = ROW.match(line)
        if m:
            state = m["state"].split("(")[0].strip()
            out.append((m["step"], state, m["commit"].strip()))
    return out


def field(label: str) -> str:
    if not STATUS.exists():
        return "?"
    m = re.search(rf"\*\*{re.escape(label)}:\*\*\s*(.+)", STATUS.read_text(encoding="utf-8"))
    return m.group(1).strip() if m else "?"


def decisions() -> list[str]:
    if not DECISIONS.exists():
        return []
    return [
        line.split("|")[1].strip()
        for line in DECISIONS.read_text(encoding="utf-8").splitlines()
        if re.match(r"^\|\s*D-\d+", line)
    ]


def last_report() -> Path | None:
    if not REPORTS.exists():
        return None
    files = sorted(p for p in REPORTS.glob("20*.md"))
    return files[-1] if files else None


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--tests", action="store_true", help="count tests via cargo")
    args = ap.parse_args()

    rows = steps()
    counts = Counter(state for _, state, _ in rows)
    rep = last_report()
    since = rep.name[:10] if rep else None

    print("== Serveslot ilerleme ==")
    print(f"Sıradaki adım: {field('Sıradaki adım')}")
    print(f"Rapor sayacı: {field('Rapor sayacı')}")
    print("Adımlar: " + ", ".join(f"{k}={v}" for k, v in sorted(counts.items())) + f" (toplam {len(rows)})")
    for step, state, commit in rows:
        if state in ("tamam", "yarım", "atlandı"):
            print(f"  - {step}: {state} {commit}")
    dec = decisions()
    print(f"Kararlar: {len(dec)} (son: {dec[-1] if dec else '-'})")
    print(f"Son rapor: {rep.relative_to(ROOT) if rep else 'yok'}")

    log_args = ["git", "log", "--oneline", "--no-merges"]
    if since:
        log_args.append(f"--since={since}")
    commits = [c for c in run(log_args).splitlines() if c]
    print(f"Commit (son rapordan beri): {len(commits)}")
    for c in commits[:8]:
        print(f"  {c[:90]}")
    stat = run(["git", "diff", "--shortstat", f"HEAD~{len(commits)}", "HEAD"]) if 0 < len(commits) < 500 else ""
    if stat:
        print(f"Değişiklik: {stat}")

    evals = sorted((ROOT / "results").glob("20*.json")) if (ROOT / "results").exists() else []
    print(f"Son ölçüm: {evals[-1].relative_to(ROOT) if evals else 'yok'}")

    if args.tests:
        out = run(["cargo", "test", "--workspace", "--", "--list"])
        last = out.splitlines()[-1] if out else "cargo test çalıştırılamadı"
        print(f"Testler: {last}")


if __name__ == "__main__":
    main()
