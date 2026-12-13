#!/usr/bin/env python3
"""Downloads the CI evidence of one commit into a folder, for the phase
gates (scripts/gate_faz*.py --evidence <dir>), faz-8/07.

For every workflow that ran on the commit it takes the latest completed run,
records its conclusion in ci-runs.json and extracts the .json and .txt files
of its artifacts (package artifacts `linux-*` are skipped). Then it puts the
files under the names the gates read: the phase 4 gate's gate-<tag>.json
becomes gate-faz4-<tag>.json, the fuzz-<target>.json files are merged into
fuzz.json.

  python3 scripts/collect_evidence.py --sha <commit> --dir <folder>

Needs the `gh` CLI with read access to the repository's Actions.
"""

import argparse
import io
import json
import subprocess
import zipfile
from pathlib import Path

REPO = "muskec06/serveslot"


def gh(path, raw=False):
    r = subprocess.run(["gh", "api", path], capture_output=True, check=True)
    return r.stdout if raw else json.loads(r.stdout)


def latest_runs(sha):
    runs = []
    for page in range(1, 6):
        got = gh(f"repos/{REPO}/actions/runs?head_sha={sha}&per_page=100&page={page}")["workflow_runs"]
        runs += got
        if len(got) < 100:
            break
    best = {}
    for r in runs:
        # A cancelled run is not evidence (e.g. the push run of a commit
        # whose full run was dispatched by hand).
        if r["status"] != "completed" or r["conclusion"] == "cancelled":
            continue
        name = r["name"]
        if name not in best or r["created_at"] > best[name]["created_at"]:
            best[name] = r
    return best


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--sha", required=True)
    ap.add_argument("--dir", type=Path, required=True)
    a = ap.parse_args()
    a.dir.mkdir(parents=True, exist_ok=True)
    runs = latest_runs(a.sha)
    summary = {}
    for name, r in sorted(runs.items()):
        summary[name] = {"id": r["id"], "event": r["event"], "conclusion": r["conclusion"], "url": r["html_url"]}
        arts = gh(f"repos/{REPO}/actions/runs/{r['id']}/artifacts?per_page=100")["artifacts"]
        for art in arts:
            if art["name"].startswith("linux-") or art.get("expired"):
                continue
            blob = gh(f"repos/{REPO}/actions/artifacts/{art['id']}/zip", raw=True)
            with zipfile.ZipFile(io.BytesIO(blob)) as z:
                for m in z.namelist():
                    p = Path(m)
                    if p.suffix not in (".json", ".txt", ".jsonl") or m.endswith("/"):
                        continue
                    out = p.name
                    if art["name"].startswith("gate-faz4-") and p.name.startswith("gate-"):
                        out = "gate-faz4-" + p.name[len("gate-"):]
                    (a.dir / out).write_bytes(z.read(m))
        print(f"{name}: run {r['id']} {r['event']} {r['conclusion']}, {len(arts)} artifacts")
    fuzz = sorted(a.dir.glob("fuzz-*.json"))
    if fuzz:
        targets = []
        for f in fuzz:
            targets += json.loads(f.read_text()).get("targets", [])
        run = summary.get("fuzz", {}).get("url", "")
        (a.dir / "fuzz.json").write_text(json.dumps({"run": run, "targets": targets}, indent=1) + "\n")
    (a.dir / "ci-runs.json").write_text(json.dumps({"sha": a.sha, "runs": summary}, indent=1) + "\n")


if __name__ == "__main__":
    main()
