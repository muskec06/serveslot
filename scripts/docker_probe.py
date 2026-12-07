#!/usr/bin/env python3
"""Can this machine run a Linux container (faz-3/07d)? Records what
`docker` says, for the Docker row of the Windows comparison: on a runner
whose engine serves only Windows containers the row is "not measurable".

    python scripts/docker_probe.py --out win-docker.json
"""
import argparse
import json
import subprocess


def run(cmd, timeout=600):
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
        return {"cmd": " ".join(cmd), "rc": p.returncode,
                "out": (p.stdout + p.stderr).strip()[-2000:]}
    except FileNotFoundError:
        return {"cmd": " ".join(cmd), "rc": None, "out": "not installed"}
    except subprocess.TimeoutExpired:
        return {"cmd": " ".join(cmd), "rc": None, "out": f"timed out after {timeout} s"}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    steps = [
        run(["docker", "version", "--format", "{{.Server.Os}}/{{.Server.Arch}} {{.Server.Version}}"]),
        run(["docker", "info", "--format", "{{.OSType}} {{.Isolation}}"]),
        run(["docker", "run", "--rm", "--platform", "linux/amd64", "alpine:3.20", "true"]),
    ]
    linux = steps[2]["rc"] == 0
    info = {
        "bench": "docker-probe",
        "server": steps[0]["out"],
        "linux_containers": linux,
        "verdict": "linux containers run" if linux else "not measurable: no Linux containers on this machine",
        "steps": steps,
    }
    with open(a.out, "w") as f:
        json.dump(info, f, indent=2)
    print(info["verdict"])
    for s in steps:
        print(f"$ {s['cmd']}  (rc {s['rc']})\n{s['out']}")


if __name__ == "__main__":
    main()
