#!/usr/bin/env python3
"""Install guide and Quick start as written, with systemd (faz-10/02).

Boots systemd in a privileged container (ubuntu:24.04 for the .deb,
fedora:42 for the .rpm; the images of scripts/upgrade_check.py), copies the
packages with their SHA256SUMS in, and runs scripts/install_doc_check.sh
there, so the blocks that start the service (`install-check ... systemd`:
docs/INSTALL.md section 3, README Quick start) run as well as the others.
The plain-container runs (linux.yml `package-check`) skip those blocks.

  sudo python3 scripts/quickstart_smoke.py --pkg <folder with packages + SHA256SUMS> [--kind deb|rpm|both] [--out results/<date>-<arch>-kurulum-dumani.json]
Needs root and docker.
"""

import argparse
import datetime
import json
import platform
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import docker_compare as dc  # noqa: E402
from upgrade_check import IMAGES  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
NAME = "serveslot-quickstart"
WORK = "/opt/quickstart"  # not /tmp: systemd may mount a tmpfs over it


def run(*cmd, check=True, timeout=1800):
    r = subprocess.run([str(c) for c in cmd], capture_output=True, text=True, timeout=timeout)
    if check and r.returncode != 0:
        raise RuntimeError(f"{' '.join(map(str, cmd))}: {r.stdout[-1500:]}{r.stderr[-1500:]}")
    return r


def ex(cmd, check=True):
    return run("docker", "exec", NAME, "sh", "-c", cmd, check=check)


def one_kind(kind, pkg):
    image, dockerfile = IMAGES[kind]
    with tempfile.TemporaryDirectory() as ctx:
        (Path(ctx) / "Dockerfile").write_text(dockerfile)
        if run("docker", "image", "inspect", image, check=False).returncode != 0:
            run("docker", "build", "-q", "-t", image, ctx)
    run("docker", "rm", "-f", NAME, check=False)
    run("docker", "run", "-d", "--name", NAME, "--privileged", "--cgroupns=host",
        "-v", "/sys/fs/cgroup:/sys/fs/cgroup:rw", "--tmpfs", "/run", "--tmpfs", "/run/lock", image)
    try:
        for _ in range(150):
            if ex("systemctl is-system-running", check=False).stdout.strip() in ("running", "degraded"):
                break
            time.sleep(0.1)
        ex(f"mkdir -p {WORK}/repo/scripts {WORK}/repo/docs {WORK}/pkg")
        for rel in ("scripts/install_doc_check.sh", "docs/INSTALL.md", "README.md"):
            run("docker", "cp", ROOT / rel, f"{NAME}:{WORK}/repo/{rel}")
        for f in sorted(Path(pkg).iterdir()):
            if f.is_file():
                run("docker", "cp", f, f"{NAME}:{WORK}/pkg/{f.name}")
        r = ex(f"sh {WORK}/repo/scripts/install_doc_check.sh {kind} {WORK}/pkg {WORK}/out.json", check=False)
        print(r.stdout, end="")
        got = ex(f"cat {WORK}/out.json", check=False).stdout
        res = json.loads(got) if got.strip() else {"passed": False, "error": r.stdout[-1500:] + r.stderr[-500:]}
        res["image"] = image
        return res
    finally:
        run("docker", "rm", "-f", NAME, check=False)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--pkg", required=True)
    ap.add_argument("--kind", default="both", choices=["deb", "rpm", "both"])
    ap.add_argument("--out")
    a = ap.parse_args()
    ok, note = dc.ensure_docker()
    if not ok:
        sys.exit(f"docker: {note}")
    arch = platform.machine()
    tag = {"x86_64": "x86", "aarch64": "arm64"}.get(arch, arch)
    out = Path(a.out or ROOT / f"results/{datetime.date.today().isoformat()}-{tag}-kurulum-dumani.json")
    runs = {}
    for kind in (["deb", "rpm"] if a.kind == "both" else [a.kind]):
        try:
            runs[kind] = one_kind(kind, a.pkg)
        except Exception as e:  # a crashed run fails its kind
            runs[kind] = {"passed": False, "error": str(e)[-1500:]}
    systemd_blocks = sum(1 for r in runs.values() for b in r.get("blocks", [])
                         if "systemd" in b["block"] and b["result"] == "ok")
    passed = all(r.get("passed") for r in runs.values()) and systemd_blocks >= len(runs)
    res = {"check": "quickstart-smoke", "step": "faz-10/02", "date": datetime.date.today().isoformat(),
           "arch": arch, "passed": passed, "systemd_blocks_ok": systemd_blocks, "runs": runs}
    out.write_text(json.dumps(res, indent=1) + "\n")
    print(f"quickstart smoke: {'PASS' if passed else 'FAIL'} ({systemd_blocks} systemd blocks ok) -> {out}")
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
