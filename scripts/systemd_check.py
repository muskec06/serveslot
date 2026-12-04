#!/usr/bin/env python3
"""serveslotd as a systemd service, checked end to end (faz-0/04a).

Boots systemd in a privileged container (ubuntu:24.04 + systemd), installs
the static serveslotd and serveslot-stage, packaging/serveslotd.service and four
plugins (ticker, crasher, src, sink), then checks:
readiness (Type=notify), status text, watchdog pings, plugin lines in the
journal under each plugin's name, crash restarts, data through the bus,
clean stop (no plugin process left).

usage: sudo python3 scripts/systemd_check.py [--out results/<date>-x86-systemd-check.json]
Needs root and docker (starts dockerd when installed but not running).
"""

import argparse
import json
import platform
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import docker_compare as dc  # noqa: E402  (build(), ensure_docker())

ROOT = Path(__file__).resolve().parent.parent
IMAGE = "serveslot-systemd:24.04"
NAME = "serveslot-sd-check"
DOCKERFILE = """FROM ubuntu:24.04
RUN apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq systemd systemd-sysv >/dev/null \\
 && apt-get clean && rm -rf /var/lib/apt/lists/*
STOPSIGNAL SIGRTMIN+3
CMD ["/lib/systemd/systemd"]
"""
SLOTS = {
    "ticker": ('["ticker", "200"]', ""),
    "crasher": ('["crash", "300"]', ""),
    "src": ('["src", "4096", "1000"]', '[[publish]]\ntopic = "chain/data"\nrecord_size = 4096\n'),
    "sink": ('["sink", "4096", "500", "/var/lib/serveslot/out/result.json"]',
             '[needs]\nwrite = ["/var/lib/serveslot/out"]\n\n'
             '[[subscribe]]\ntopic = "chain/data"\nrecord_size = 4096\n'),
}


def run(*cmd, check=True):
    r = subprocess.run(cmd, capture_output=True, text=True)
    if check and r.returncode != 0:
        raise RuntimeError(f"{' '.join(cmd)}: {r.stderr.strip()}")
    return r.stdout.strip()


def ex(*cmd, check=True):
    return run("docker", "exec", NAME, *cmd, check=check)


def show(prop):
    return ex("systemctl", "show", "-p", prop, "--value", "serveslotd")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out")
    a = ap.parse_args()
    bins = dc.build()
    ok, note = dc.ensure_docker()
    if not ok:
        sys.exit(f"docker: {note}")
    ctx = Path("/tmp/serveslot-sd-image")
    ctx.mkdir(exist_ok=True)
    (ctx / "Dockerfile").write_text(DOCKERFILE)
    run("docker", "build", "-q", "-t", IMAGE, str(ctx))
    run("docker", "rm", "-f", NAME, check=False)
    run("docker", "run", "-d", "--name", NAME, "--privileged", "--cgroupns=host",
        "-v", "/sys/fs/cgroup:/sys/fs/cgroup:rw", "--tmpfs", "/run", "--tmpfs", "/run/lock", IMAGE)
    checks = {}
    info = {}
    try:
        for _ in range(100):
            if ex("systemctl", "is-system-running", check=False) in ("running", "degraded"):
                break
            time.sleep(0.1)
        info["systemd"] = ex("systemctl", "--version").splitlines()[0]
        info["cgroup"] = ex("stat", "-fc", "%T", "/sys/fs/cgroup")
        for b in ("serveslotd", "serveslot-stage"):
            run("docker", "cp", str(bins / b), f"{NAME}:/usr/local/bin/{b}")
        run("docker", "cp", str(ROOT / "packaging/serveslotd.service"),
            f"{NAME}:/etc/systemd/system/serveslotd.service")
        ex("mkdir", "-p", "/var/lib/serveslot/out")
        ex("chmod", "777", "/var/lib/serveslot/out")
        for name, (args, extra) in SLOTS.items():
            ex("mkdir", "-p", f"/var/lib/serveslot/slots/{name}")
            text = (f'name = "{name}"\nversion = "1"\nexec = "/usr/local/bin/serveslot-stage"\n'
                    f"args = {args}\n\n{extra}")
            ex("sh", "-c", f"cat > /var/lib/serveslot/slots/{name}/slot.toml <<'EOF'\n{text}EOF")
        ex("systemctl", "daemon-reload")
        t0 = time.time()
        r = subprocess.run(["docker", "exec", NAME, "systemctl", "start", "serveslotd"],
                           capture_output=True, text=True)
        info["start_to_ready_ms"] = round((time.time() - t0) * 1000, 1)
        checks["start (Type=notify READY=1)"] = r.returncode == 0 and show("ActiveState") == "active"
        time.sleep(3)
        info["status_text"] = show("StatusText")
        checks["status text"] = "plugins running" in info["status_text"]
        checks["watchdog pings"] = show("WatchdogTimestampMonotonic") not in ("", "0")
        tick = ex("journalctl", "-t", "ticker", "--no-pager", "-o", "cat", check=False)
        checks["journal: ticker lines under its name"] = "tick 1" in tick
        crash = ex("journalctl", "-t", "crasher", "--no-pager", "-o", "cat", check=False)
        info["crasher_journal_lines"] = len(crash.splitlines())
        checks["journal + restart: crasher restarted"] = info["crasher_journal_lines"] >= 3
        own = ex("journalctl", "-u", "serveslotd", "--no-pager", "-o", "cat", check=False)
        checks["runtime log: restarts reported"] = "crasher" in own and "restarts" in own
        res = ex("cat", "/var/lib/serveslot/out/result.json", check=False)
        info["sink_result"] = json.loads(res) if res.startswith("{") else res
        checks["data through the bus (src -> sink)"] = isinstance(info["sink_result"], dict)
        info["cgroup_of_service"] = ex("sh", "-c", "cat /proc/$(systemctl show -p MainPID --value serveslotd)/cgroup | head -3")
        t1 = time.time()
        ex("systemctl", "stop", "serveslotd")
        info["stop_ms"] = round((time.time() - t1) * 1000, 1)
        left = ex("sh", "-c", "pgrep -c serveslot-stage || true")
        checks["stop leaves no plugin process"] = left.strip() in ("", "0")
        checks["stopped cleanly"] = show("Result") == "success"
    finally:
        run("docker", "rm", "-f", NAME, check=False)
    width = max(len(k) for k in checks)
    for k, v in checks.items():
        print(f"  {'ok  ' if v else 'FAIL'}  {k:<{width}}")
    for k in ("systemd", "cgroup", "start_to_ready_ms", "status_text", "stop_ms"):
        print(f"  info  {k}: {info.get(k)}")
    out = {"check": "systemd", "machine": {"arch": platform.machine(), "kernel": platform.release()},
           "unit": "packaging/serveslotd.service", "checks": checks, "info": info,
           "all_ok": all(checks.values())}
    if a.out:
        Path(a.out).write_text(json.dumps(out, indent=1) + "\n")
        print(f"wrote {a.out}")
    sys.exit(0 if out["all_ok"] else 1)


if __name__ == "__main__":
    main()
