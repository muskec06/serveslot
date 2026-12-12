#!/usr/bin/env python3
"""serveslotd under launchd (faz-2/06a), the macOS counterpart of
systemd_check.py. Run as root on macOS (GitHub Actions macos-15):

    sudo python3 scripts/launchd_check.py --bin target/debug/serveslotd --out results/x.json

Installs a LaunchDaemon from packaging/com.serveslot.serveslotd.plist with
paths under a temp folder, then checks: start, plugins running, plugin
lines in the unified log, a crashing plugin restarted, kill -9 of one
plugin restarts only it, kill -9 of serveslotd is restarted by launchd and
leaves no plugin of the old runtime behind, signed packages installed and a
crashing version rolled back, bootout stops everything (faz-2/06a/06b).
Then the runtime started from its own slot
(packaging/com.serveslot.serveslotd-runtime.plist) updates itself in
place (same pid) and a crashing runtime version is rolled back.
"""

import argparse
import datetime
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


def daemon_runs():
    out = run("launchctl", "print", f"system/{LABEL}", check=False)
    for line in out.splitlines():
        line = line.strip()
        if line.startswith("runs = "):
            return int(line.split("=")[1])
    return None


def exe_path(pid):
    """Real path of the executable a process runs (lsof txt)."""
    out = run("lsof", "-a", "-p", str(pid), "-d", "txt", "-Fn", check=False)
    for line in out.splitlines():
        if line.startswith("n") and line.endswith("/serveslotd"):
            return line[1:]
    return ""


def wait_file(path, needle, secs):
    end = time.time() + secs
    text = ""
    while time.time() < end:
        try:
            text = open(path).read()
        except OSError:
            text = ""
        if needle(text):
            break
        time.sleep(0.2)
    return text


def gap_ms(since, prefix):
    """Plugin gap across a runtime update, from the unified log: last line
    of the old plugin process to its restart ("tick 0")."""
    raw = run("log", "show", "--start", since, "--style", "json", "--predicate",
              f'process == "serveslotd" AND eventMessage BEGINSWITH "{prefix}: "', check=False)
    try:
        rows = json.loads(raw or "[]")
    except ValueError:
        return None
    pts = []
    for r in rows:
        ts = datetime.datetime.strptime(r["timestamp"], "%Y-%m-%d %H:%M:%S.%f%z")
        pts.append((ts, r.get("eventMessage", "")))
    pts.sort()
    for (t0, _), (t1, m1) in zip(pts, pts[1:]):
        if m1 == f"{prefix}: tick 0":
            return round((t1 - t0).total_seconds() * 1000, 1)
    return None


def packages(sd, stage, tmp):
    """Key pair and two signed versions of plugin "pkg" (2 crashes at start)."""
    run(sd, "keygen", os.path.join(tmp, "release"), "--allow", "serveslotd", "--allow", "*")
    out = []
    for version, args in (("1", '["ticker", "300"]'), ("2", '["crash", "100"]')):
        d = os.path.join(tmp, f"pkg-{version}")
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, "slot.toml"), "w") as f:
            f.write(f'name = "pkg"\nversion = "{version}"\nexec = "serveslot-stage"\nargs = {args}\n')
        pkg = os.path.join(tmp, f"pkg-{version}.slot")
        run(sd, "pack", d, "-o", pkg, "--bin", stage, "--sign", os.path.join(tmp, "release.key"))
        out.append(pkg)
    return out


def runtime_packages(sd, tmp):
    """Runtime versions 1 and 2 (this serveslotd) and 3, which dies on its
    first start (a wrapper adding a bad --state-dir once)."""
    os.makedirs(os.path.join(tmp, "bad"), exist_ok=True)
    bad = os.path.join(tmp, "bad", "serveslotd")
    marker = os.path.join(tmp, "rt3-ran")
    with open(bad, "w") as f:
        f.write("#!/bin/sh\n"
                'if [ "$1" = --version ]; then echo serveslotd 3-bad; exit 0; fi\n'
                f'if [ ! -e {marker} ]; then touch {marker}; exec {sd} "$@" --state-dir /dev/null/x; fi\n'
                f'exec {sd} "$@"\n')
    os.chmod(bad, 0o755)
    out = []
    for version, binary in (("1", sd), ("2", sd), ("3", bad)):
        d = os.path.join(tmp, f"rt-{version}")
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, "slot.toml"), "w") as f:
            f.write(f'name = "serveslotd"\nversion = "{version}"\nexec = "serveslotd"\n\n'
                    "[health]\nstable_seconds = 3\n")
        pkg = os.path.join(tmp, f"rt-{version}.slot")
        run(sd, "pack", d, "-o", pkg, "--bin", binary, "--sign", os.path.join(tmp, "release.key"))
        out.append(pkg)
    return out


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
    ap.add_argument("--stage", required=True, help="serveslot-stage binary (package plugin)")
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
    stage = os.path.join(base, "serveslot-stage")
    shutil.copy(a.stage, stage)
    os.chmod(stage, 0o755)
    trusted, pkgtmp = os.path.join(base, "trusted"), os.path.join(base, "pkg")
    os.makedirs(trusted)
    os.makedirs(pkgtmp)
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
    rt = os.path.join(base, "runtime")
    with open(os.path.join(ROOT, "packaging/com.serveslot.serveslotd-runtime.plist"), "rb") as f:
        rpl = plistlib.load(f)
    rpl["Label"] = LABEL
    rpl["ProgramArguments"] = [os.path.join(rt, "serveslotd/current/serveslotd"), "run", slots,
                               "--state-dir", state, "--runtime-root", rt]
    rpl["StandardOutPath"] = rpl["StandardErrorPath"] = log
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
        # A plugin of the killed runtime either exits on its own (control
        # socket EOF) or is still there when the new runtime starts, which
        # then stops and reports it. Which one wins is a race; record it.
        info["leftover_reported_by_runtime"] = "left by a previous runtime" in own
        checks["leftover plugins stopped (by the new runtime or on EOF)"] = (
            info["leftover_reported_by_runtime"] or not info["old_plugins_alive"])

        # Signed packages (06b): v1 runs, crashing v2 rolled back, untrusted refused.
        pkgs = packages(exe, stage, pkgtmp)
        shutil.copy(os.path.join(pkgtmp, "release.pub"), trusted)
        info["install_1"] = run(exe, "install", pkgs[0], "--root", slots, "--trust", trusted, check=False)
        pkglog = os.path.join(state, "pkg", "plugin.log")
        checks["package: signed v1 installed and running"] = (
            "installed" in info["install_1"] and "tick 1" in wait_file(pkglog, lambda t: "tick 1" in t, 15))
        info["install_2"] = run(exe, "install", pkgs[1], "--root", slots, "--trust", trusted, check=False)
        upd = wait_file(os.path.join(slots, "pkg", "update.json"), lambda t: "rolled_back" in t, 30)
        info["update_json"] = upd
        cur_v = os.readlink(os.path.join(slots, "pkg", "current"))
        checks["package: crashing v2 rolled back to v1"] = "rolled_back" in upd and cur_v == "1"
        # Trust only another signer's key: the package's signature must not verify.
        other = os.path.join(base, "other-keys")
        os.makedirs(other, exist_ok=True)
        run(exe, "keygen", os.path.join(other, "other"))
        os.remove(os.path.join(other, "other.key"))
        r = subprocess.run([exe, "install", pkgs[0], "--root", slots, "--trust", other],
                           capture_output=True, text=True)
        info["untrusted"] = (r.returncode, r.stderr.strip()[-200:])
        checks["package: untrusted signer refused"] = r.returncode != 0

        # bootout: SIGTERM, serveslotd stops its plugins.
        cur = [beat(out, "ticker")[0], beat(out, "beat")[0]]
        run("launchctl", "bootout", f"system/{LABEL}")
        time.sleep(3)
        left = run("pgrep", "-f", stage, check=False)
        checks["bootout stops serveslotd and its plugins"] = (
            daemon_pid() is None and not alive(pid2) and not any(alive(p) for p in cur) and left == "")

        # The runtime updates itself (06b): started from its own slot.
        slot(slots, "fast", "", out)
        with open(os.path.join(slots, "fast", "slot.toml"), "w") as f:
            f.write(f'name = "fast"\nversion = "1"\nexec = "{stage}"\nargs = ["ticker", "10"]\n')
        rpk = runtime_packages(exe, pkgtmp)
        info["rt_install_1"] = run(exe, "install", rpk[0], "--root", rt, "--trust", trusted, check=False)
        with open(plist, "wb") as f:
            plistlib.dump(rpl, f)
        run("launchctl", "bootstrap", "system", plist)
        rpid = wait("runtime pid", 10, daemon_pid)
        runs = daemon_runs()
        wait("fast plugin", 15, lambda: "tick 1" in wait_file(os.path.join(state, "fast", "plugin.log"),
                                                               lambda t: "tick 1" in t, 1))
        info["rt_exe_1"] = exe_path(rpid) if rpid else ""
        checks["runtime: starts from its installed slot"] = "/runtime/serveslotd/1/" in info["rt_exe_1"]
        time.sleep(1)
        since = time.strftime("%Y-%m-%d %H:%M:%S")
        info["rt_install_2"] = run(exe, "install", rpk[1], "--root", rt, "--trust", trusted, check=False)
        upd = wait_file(os.path.join(rt, "serveslotd", "update.json"),
                        lambda t: '"event": "ok"' in t and '"2"' in t, 30)
        info["rt_update_json_2"] = upd
        info["rt_exe_2"] = exe_path(rpid)
        checks["runtime: v2 exec'd in place (same pid, no restart)"] = (
            '"event": "ok"' in upd and daemon_pid() == rpid and daemon_runs() == runs
            and "/runtime/serveslotd/2/" in info["rt_exe_2"])
        time.sleep(2)
        info["rt_plugin_gap_ms"] = gap_ms(since, "fast")
        info["rt_install_3"] = run(exe, "install", rpk[2], "--root", rt, "--trust", trusted, check=False)
        upd = wait_file(os.path.join(rt, "serveslotd", "update.json"), lambda t: "rolled_back" in t, 40)
        time.sleep(2)
        info["rt_update_json_3"] = upd
        info["rt_runs"] = [runs, daemon_runs()]
        cur_v = os.readlink(os.path.join(rt, "serveslotd", "current"))
        p3 = daemon_pid()
        info["rt_exe_3"] = exe_path(p3) if p3 else ""
        checks["runtime: crashing v3 rolled back to v2"] = (
            "rolled_back" in upd and cur_v == "2" and "/runtime/serveslotd/2/" in info["rt_exe_3"])
        b1 = beat(out, "ticker")
        time.sleep(1.5)
        checks["runtime: plugins running after rollback"] = beat(out, "ticker") != b1
        run("launchctl", "bootout", f"system/{LABEL}", check=False)
    finally:
        run("launchctl", "bootout", f"system/{LABEL}", check=False)
        try:
            os.remove(plist)
        except OSError:
            pass
        info["serveslotd_log_tail"] = open(log).read()[-3000:] if os.path.exists(log) else ""

    passed = all(checks.values())
    result = {
        "step": "faz-2/06b",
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
