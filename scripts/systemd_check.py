#!/usr/bin/env python3
"""serveslotd as a systemd service, checked end to end (faz-0/04a).

Boots systemd in a privileged container (ubuntu:24.04 + systemd), installs
the static serveslotd and serveslot-stage, packaging/serveslotd.service and four
plugins (ticker, crasher, src, sink), then checks:
readiness (Type=notify), status text, watchdog pings, plugin lines in the
journal under each plugin's name, crash restarts, data through the bus,
clean stop (no plugin process left); then a signed package installed with
`serveslotd install` while the service runs, and a crashing second version
rolled back to the first (faz-1/06a); then the runtime started from its own
signed slot (packaging/serveslotd-runtime.conf): a new version exec'd in
place (same pid, plugin gap from the journal) and a version that dies on
start rolled back by the next systemd start (faz-1/06b).

usage: sudo python3 scripts/systemd_check.py [--out results/<date>-x86-systemd-check.json]
Needs root and docker (starts dockerd when installed but not running).
"""

import argparse
import json
import platform
import subprocess
import sys
import tempfile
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
    "beat": ('["ticker", "10"]', ""),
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


def packages(bins, tmp):
    """Key pair and two signed versions of plugin "pkg" (2 crashes at start)."""
    sd = str(bins / "serveslotd")
    run(sd, "keygen", str(tmp / "release"), "--allow", "serveslotd", "--allow", "*")
    out = []
    for version, args in (("1", '["ticker", "300"]'), ("2", '["crash", "100"]')):
        d = tmp / f"pkg-{version}"
        d.mkdir(exist_ok=True)
        (d / "slot.toml").write_text(f'name = "pkg"\nversion = "{version}"\nexec = "serveslot-stage"\n'
                                     f"args = {args}\n")
        run(sd, "pack", str(d), "-o", str(tmp / f"pkg-{version}.slot"), "--bin",
            str(bins / "serveslot-stage"), "--sign", str(tmp / "release.key"))
        out.append(tmp / f"pkg-{version}.slot")
    return out


def runtime_packages(bins, tmp):
    """Three signed runtime versions: 1 and 2 are this serveslotd; 3 dies
    on its first start (a wrapper that adds a bad --state-dir once) and must
    be rolled back to 2 when systemd starts it again."""
    sd = str(bins / "serveslotd")
    (tmp / "bad").mkdir(exist_ok=True)
    bad = tmp / "bad" / "serveslotd"
    bad.write_text("#!/bin/sh\n"
                   'if [ "$1" = --version ]; then echo serveslotd 3-bad; exit 0; fi\n'
                   'if [ ! -e /tmp/rt3-ran ]; then touch /tmp/rt3-ran; '
                   'exec /usr/local/bin/serveslotd "$@" --state-dir /dev/null/x; fi\n'
                   'exec /usr/local/bin/serveslotd "$@"\n')
    bad.chmod(0o755)
    out = []
    for version, binary in (("1", sd), ("2", sd), ("3", str(bad))):
        d = tmp / f"rt-{version}"
        d.mkdir(exist_ok=True)
        (d / "slot.toml").write_text(f'name = "serveslotd"\nversion = "{version}"\nexec = "serveslotd"\n\n'
                                     "[health]\nstable_seconds = 3\n")
        run(sd, "pack", str(d), "-o", str(tmp / f"rt-{version}.slot"), "--bin", binary,
            "--sign", str(tmp / "release.key"))
        out.append(tmp / f"rt-{version}.slot")
    return out


def beat_gap_ms(since_us):
    """Plugin gap across a runtime update: last 'beat' journal line of the
    old plugin process to the first line of the next one (ms)."""
    rows = []
    for line in ex("journalctl", "-t", "beat", "-o", "json", "--no-pager", check=False).splitlines():
        try:
            j = json.loads(line)
        except ValueError:
            continue
        ts = int(j["__REALTIME_TIMESTAMP"])
        if ts >= since_us:
            rows.append((ts, j.get("MESSAGE", "")))
    # The ticker restarts at "tick 0" in the new plugin process.
    for (t0, _), (t1, m1) in zip(rows, rows[1:]):
        if m1 == "tick 0":
            return round((t1 - t0) / 1000, 1)
    return None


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
    # Reuse a built image: the registry may rate-limit metadata lookups.
    if subprocess.run(["docker", "image", "inspect", IMAGE], capture_output=True).returncode != 0:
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
        ptmp = Path(tempfile.mkdtemp(prefix="serveslot-pkg-"))
        pkgs = packages(bins, ptmp)
        ex("mkdir", "-p", "/etc/serveslot/trusted")
        run("docker", "cp", str(ptmp / "release.pub"), f"{NAME}:/etc/serveslot/trusted/release.pub")
        for p in pkgs:
            run("docker", "cp", str(p), f"{NAME}:/tmp/{p.name}")
        r1 = ex("serveslotd", "install", "/tmp/pkg-1.slot", check=False)
        info["install_1"] = r1
        time.sleep(2)
        pkg1 = ex("journalctl", "-t", "pkg", "--no-pager", "-o", "cat", check=False)
        checks["package: signed v1 installed and running"] = "installed" in r1 and "tick 1" in pkg1
        info["install_2"] = ex("serveslotd", "install", "/tmp/pkg-2.slot", check=False)
        upd = ""
        for _ in range(100):
            upd = ex("cat", "/var/lib/serveslot/slots/pkg/update.json", check=False)
            if "rolled_back" in upd:
                break
            time.sleep(0.2)
        info["update_json"] = upd
        cur = ex("readlink", "/var/lib/serveslot/slots/pkg/current", check=False)
        checks["package: crashing v2 rolled back to v1"] = "rolled_back" in upd and cur == "1"
        t1 = time.time()
        ex("systemctl", "stop", "serveslotd")
        info["stop_ms"] = round((time.time() - t1) * 1000, 1)
        left = ex("sh", "-c", "pgrep -c serveslot-stage || true")
        unsigned = ex("sh", "-c", "serveslotd install /tmp/pkg-1.slot --trust /tmp 2>&1; echo rc=$?", check=False)
        checks["package: untrusted signer refused"] = "rc=1" in unsigned
        checks["stop leaves no plugin process"] = left.strip() in ("", "0")
        checks["stopped cleanly"] = show("Result") == "success"

        # The runtime updates itself (faz-1/06b): started from its own slot.
        rt = "/var/lib/serveslot/runtime"
        for p in runtime_packages(bins, ptmp):
            run("docker", "cp", str(p), f"{NAME}:/tmp/{p.name}")
        info["rt_install_1"] = ex("serveslotd", "install", "/tmp/rt-1.slot", "--root", rt, check=False)
        ex("mkdir", "-p", "/etc/systemd/system/serveslotd.service.d")
        run("docker", "cp", str(ROOT / "packaging/serveslotd-runtime.conf"),
            f"{NAME}:/etc/systemd/system/serveslotd.service.d/runtime.conf")
        ex("systemctl", "daemon-reload")
        ex("systemctl", "start", "serveslotd", check=False)
        pid = show("MainPID")
        exe = lambda: ex("readlink", f"/proc/{show('MainPID')}/exe", check=False)  # noqa: E731
        checks["runtime: starts from its installed slot"] = (show("ActiveState") == "active"
                                                             and "/runtime/serveslotd/1/" in exe())
        time.sleep(2)
        since = int(ex("date", "+%s%6N"))
        info["rt_install_2"] = ex("serveslotd", "install", "/tmp/rt-2.slot", "--root", rt, check=False)
        upd = ""
        for _ in range(100):
            upd = ex("cat", f"{rt}/serveslotd/update.json", check=False)
            if '"event": "ok"' in upd and '"2"' in upd:
                break
            time.sleep(0.2)
        info["rt_update_json_2"] = upd
        info["rt_plugin_gap_ms"] = beat_gap_ms(since)
        checks["runtime: v2 exec'd in place (same pid, no restart)"] = (
            '"event": "ok"' in upd and show("MainPID") == pid and show("NRestarts") == "0"
            and "/runtime/serveslotd/2/" in exe() and show("ActiveState") == "active")
        info["rt_install_3"] = ex("serveslotd", "install", "/tmp/rt-3.slot", "--root", rt, check=False)
        for _ in range(150):
            upd = ex("cat", f"{rt}/serveslotd/update.json", check=False)
            if "rolled_back" in upd:
                break
            time.sleep(0.2)
        time.sleep(1)
        info["rt_update_json_3"] = upd
        info["rt_restarts"] = show("NRestarts")
        cur = ex("readlink", f"{rt}/serveslotd/current", check=False)
        checks["runtime: crashing v3 rolled back to v2"] = (
            "rolled_back" in upd and cur == "2" and show("ActiveState") == "active"
            and "/runtime/serveslotd/2/" in exe())
        beat = ex("journalctl", "-t", "beat", "-n", "1", "-o", "cat", "--no-pager", check=False)
        time.sleep(0.5)
        checks["runtime: plugins running after rollback"] = beat != ex(
            "journalctl", "-t", "beat", "-n", "1", "-o", "cat", "--no-pager", check=False)
        ex("systemctl", "stop", "serveslotd")
    finally:
        run("docker", "rm", "-f", NAME, check=False)
    width = max(len(k) for k in checks)
    for k, v in checks.items():
        print(f"  {'ok  ' if v else 'FAIL'}  {k:<{width}}")
    for k in ("systemd", "cgroup", "start_to_ready_ms", "status_text", "stop_ms", "rt_plugin_gap_ms", "rt_restarts"):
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
