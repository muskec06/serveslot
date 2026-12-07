#!/usr/bin/env python3
"""Runs the shell blocks of the docs that are marked as checkable, in a
clean copy of the repository (faz-1/09).

A block is checked when the line before its ```sh fence is
    <!-- doc-check -->               the block must exit 0
    <!-- doc-check expect=REGEX -->  ... and its output must match REGEX
    <!-- doc-check os=unix ... -->   only on Linux/macOS (os=windows: only on
                                     Windows, run by Git Bash; faz-3/08)
The committed tree (HEAD) is cloned to a temp folder and built with
`cargo build --release` (reusing this checkout's target/ as cache unless
--fresh). Each block runs with `bash -e` in its own scratch folder holding
links to the clone's crates/, examples/, scripts/, sdk/ and the build's target/,
with target/release first on PATH. Background jobs are killed afterwards.
usage: python3 scripts/doc_check.py [--fresh] [files...]
"""

import os
import re
import signal
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DOCS = ["README.md", "docs/PLUGINS.md", "docs/EMBEDDING.md", "docs/SERVER.md", "docs/BENCHMARKS.md"]
MARK = re.compile(r"^<!-- doc-check(?: os=(unix|windows))?(?: expect=(.*?))? -->$")
WIN = sys.platform == "win32"
TIMEOUT = 180


def blocks(path):
    lines = path.read_text().splitlines()
    for i, line in enumerate(lines):
        m = MARK.match(line.strip())
        if not m or i + 1 >= len(lines) or lines[i + 1].strip() != "```sh":
            continue
        if m.group(1) and m.group(1) != ("windows" if WIN else "unix"):
            continue
        body = []
        for l in lines[i + 2:]:
            if l.strip() == "```":
                break
            body.append(l)
        yield i + 1, m.group(2), "\n".join(body) + "\n"


def link(dst, src):
    """dst -> src; Windows: a junction for folders (no symlink right needed)."""
    if WIN and src.is_dir():
        subprocess.run(["cmd", "/c", "mklink", "/J", str(dst), str(src)], check=True, stdout=subprocess.DEVNULL)
    elif WIN:
        import shutil
        shutil.copy(src, dst)
    else:
        dst.symlink_to(src)


def bash():
    git = Path(r"C:\Program Files\Git\bin\bash.exe")
    return str(git) if WIN and git.exists() else "bash"


def kill(p):
    try:
        if WIN:
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(p.pid)], capture_output=True)
        else:
            os.killpg(p.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass


def main():
    args = sys.argv[1:]
    fresh = "--fresh" in args
    files = [a for a in args if a != "--fresh"] or DOCS
    with tempfile.TemporaryDirectory(prefix="serveslot-doccheck-") as tmp:
        tmp = Path(tmp)
        os.chmod(tmp, 0o755)
        clone = tmp / "repo"
        subprocess.run(["git", "clone", "-q", str(ROOT), str(clone)], check=True)
        target = tmp / "target" if fresh else ROOT / "target"
        env = dict(os.environ, CARGO_TARGET_DIR=str(target))
        print("building the clone (release)...", flush=True)
        subprocess.run(["cargo", "build", "--release", "-q", "--workspace"], cwd=clone, env=env, check=True)
        env["PATH"] = f"{target / 'release'}{os.pathsep}{env['PATH']}"
        for k in ("NOTIFY_SOCKET", "JOURNAL_STREAM"):
            env.pop(k, None)
        failed = 0
        n = 0
        for f in files:
            for line, expect, body in blocks(clone / f):
                n += 1
                work = tmp / f"block{n}"
                work.mkdir()
                os.chmod(work, 0o755)
                for name in ("crates", "examples", "scripts", "sdk", "Cargo.toml", "Cargo.lock"):
                    link(work / name, clone / name)
                link(work / "target", target)
                p = subprocess.Popen([bash(), "-e", "-c", body + "\nkill $(jobs -p) 2>/dev/null || true\n"],
                                     cwd=work, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                     text=True, start_new_session=not WIN)
                try:
                    out, _ = p.communicate(timeout=TIMEOUT)
                except subprocess.TimeoutExpired:
                    kill(p)
                    out, _ = p.communicate()
                    out += f"\n(timed out after {TIMEOUT} s)"
                kill(p)
                ok = p.returncode == 0 and (expect is None or re.search(expect, out))
                print(f"  {'ok  ' if ok else 'FAIL'}  {f}:{line}")
                if not ok:
                    failed += 1
                    print("    " + "\n    ".join(out.strip().splitlines()[-15:]))
        print(f"doc-check: {n - failed}/{n} blocks ok")
        sys.exit(1 if failed or n == 0 else 0)


if __name__ == "__main__":
    main()
