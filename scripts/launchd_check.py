#!/usr/bin/env python3
"""serveslotd under launchd (faz-2/06a), the macOS counterpart of
systemd_check.py. Run as root on macOS (GitHub Actions macos-15):

    sudo python3 scripts/launchd_check.py --bin target/debug/serveslotd --out results/x.json

Installs a LaunchDaemon from packaging/com.serveslot.serveslotd.plist with
paths under a temp folder, then checks: start, plugins running, plugin
lines in the unified log, a crashing plugin restarted, kill -9 of one
plugin restarts only it, kill -9 of serveslotd is restarted by launchd and
leaves no plugin of the old runtime behind, bootout stops everything.
"""

import argparse
import json
import os
import plistlib
import platform
import shutil
import subprocess
import sys
import time

LABEL = "com.serveslot.check"
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def run(*cmd, check=True):
    r = subprocess.run(cmd, capture_output=True, text=True)
    if check and r.returncode != 0:
        raise RuntimeError(f"{' '.join(cmd)}: {r.stderr.strip()}")
    return r.stdout.strip()


def alive(pid):
    if not pid:
        return False
    st = run("ps", "-o", "stat=", "-p", str(pid), check=False)
    return st != "" and not st.startswith("Z")


def daemon_pid():
    out = run("launchctl", "print", f"system/{LABEL}", check=False)
    for line in out.splitlines():
        line = line.strip()
        if line.startswith("pid = "):
            return int(line.split("=")[1])
    return None


def beat(out, name):
    """(pid, seconds) from a heartbeat file, or (None, 0)."""
    try:
        pid, ts = open(os.path.join(out, name)).read().split()
        return int(pid), int(ts)
    except (OSError, ValueError):
        return None, 0


def wait(what, secs, f):
    end = time.time() + secs
    while time.time() < end:
        v = f()
        if v:
            return v
        time.sleep(0.2)
    print(f"timed out: {what}", file=sys.stderr)
    return None


def slot(slots, name, script, out):
    d = os.path.join(slots, name)
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, "slot.toml"), "w") as f:
        f.write(
            f'name = "{name}"\nversion = "1"\nexec = "/bin/sh"\n'
            f"args = [\"-c\", {json.dumps(script)}]\n\n[needs]\nwrite = [\"{out}\"]\n"
        )


def heartbeat(out, name):
    return (f"echo {name} started; n=0; while :; do n=$((n+1)); echo tick $n; "
            f"echo $$ $(date +%s) > {out}/{name}.tmp && mv {out}/{name}.tmp {out}/{name}; sleep 0.2; done")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    if os.geteuid() != 0:
        sys.exit("run as root")
    base = "/private/tmp/serveslot-launchd"
    shutil.rmtree(base, ignore_errors=True)
    slots, state, out = (os.path.join(base, d) for d in ("slots", "state", "out"))
    for d in (slots, state, out):
        os.makedirs(d)
    os.chmod(out, 0o777)
    exe = os.path.join(base, "serveslotd")
    shutil.copy(a.bin, exe)
    os.chmod(exe, 0o755)
    log = os.path.join(base, "serveslotd.log")
    slot(slots, "ticker", heartbeat(out, "ticker"), out)
    slot(slots, "beat", heartbeat(out, "beat"), out)
    slot(slots, "crasher", "echo crasher up; sleep 0.3; exit 1", out)

    with open(os.path.join(ROOT, "packaging/com.serveslot.serveslotd.plist"), "rb") as f:
        pl = plistlib.load(f)
    pl["Label"] = LABEL
    pl["ProgramArguments"] = [exe, "run", slots, "--state-dir", state]
    pl["StandardOutPath"] = pl["StandardErrorPath"] = log
    plist = f"/Library/LaunchDaemons/{LABEL}.plist"
    with open(plist, "wb") as f:
        plistlib.dump(pl, f)
    run("launchctl", "bootout", f"system/{LABEL}", check=False)

    checks, info = {}, {}
    t0 = time.strftime("%Y-%m-%d %H:%M:%S")
    try:
        run("launchctl", "bootstrap", "system", plist)
        pid1 = wait("serveslotd pid", 10, daemon_pid)
        checks["start: launchd runs serveslotd"] = pid1 is not None
        tick = wait("ticker heartbeat", 15, lambda: beat(out, "ticker")[0])
        bpid = wait("beat heartbeat", 15, lambda: beat(out, "beat")[0])
        checks["plugins running (heartbeats)"] = bool(tick and bpid)

        time.sleep(2)
        ulog = run("log", "show", "--start", t0, "--style", "compact",
                   "--predicate", 'process == "serveslotd"', check=False)
        info["unified_log_ticker_lines"] = ulog.count("ticker: tick")
        checks["unified log: plugin lines under their name"] = info["unified_log_ticker_lines"] >= 3
        own = open(log).read()
        checks["runtime log: crasher restarts reported"] = "crasher" in own and "restarts" in own

        # kill -9 one plugin: only it restarts.
        run("kill", "-9", str(bpid))
        nb = wait("beat restart", 15, lambda: (lambda p: p if p and p != bpid else None)(beat(out, "beat")[0]))
        checks["kill -9 plugin: only it restarts"] = (
            nb is not None and beat(out, "ticker")[0] == tick and alive(tick) and daemon_pid() == pid1)

        # kill -9 serveslotd: launchd restarts it; old plugins are stopped.
        old = [tick, nb]
        run("kill", "-9", str(pid1))
        pid2 = wait("serveslotd restarted", 20, lambda: (lambda p: p if p and p != pid1 else None)(daemon_pid()))
        checks["kill -9 serveslotd: launchd restarts it"] = pid2 is not None
        newt = wait("new ticker", 20, lambda: (lambda p: p if p and p not in old else None)(beat(out, "ticker")[0]))
        time.sleep(1)
        info["old_plugins_alive"] = [p for p in old if alive(p)]
        checks["no plugin of the killed runtime left running"] = newt is not None and not info["old_plugins_alive"]
        own = open(log).read()
        checks["leftover plugins reported"] = "left by a previous runtime" in own

        # bootout: SIGTERM, serveslotd stops its plugins.
        cur = [beat(out, "ticker")[0], beat(out, "beat")[0]]
        run("launchctl", "bootout", f"system/{LABEL}")
        time.sleep(3)
        checks["bootout stops serveslotd and its plugins"] = (
            daemon_pid() is None and not alive(pid2) and not any(alive(p) for p in cur))
    finally:
        run("launchctl", "bootout", f"system/{LABEL}", check=False)
        try:
            os.remove(plist)
        except OSError:
            pass
        info["serveslotd_log_tail"] = open(log).read()[-3000:] if os.path.exists(log) else ""

    passed = all(checks.values())
    result = {
        "step": "faz-2/06a",
        "date": time.strftime("%Y-%m-%d"),
        "machine": {"system": f"macOS {platform.mac_ver()[0]}", "arch": platform.machine(),
                    "runner": os.environ.get("RUNNER_NAME", "local")},
        "run": f"{os.environ.get('GITHUB_SERVER_URL', '')}/{os.environ.get('GITHUB_REPOSITORY', '')}"
               f"/actions/runs/{os.environ.get('GITHUB_RUN_ID', '')}",
        "checks": checks,
        "passed": f"{sum(checks.values())}/{len(checks)}",
        "info": info,
    }
    with open(a.out, "w") as f:
        json.dump(result, f, indent=1)
    for k, v in checks.items():
        print(f"{'ok  ' if v else 'FAIL'} {k}")
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
