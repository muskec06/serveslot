#!/usr/bin/env python3
"""serveslotd as a Windows service (faz-3/06a), the Windows counterpart of
launchd_check.py. Run as an administrator on Windows (GitHub Actions
windows-2025):

    python scripts/windows_service_check.py --bin target/debug/serveslotd.exe \
        --stage target/debug/serveslot-stage.exe --out results/x.json

Creates a service (`serveslotd service run ...`) with restart failure
actions, then checks: the SCM runs it, plugins running, plugin lines in the
Application event log under their name, a crashing plugin restarted,
taskkill /F of one plugin restarts only it, taskkill /F of serveslotd is
restarted by the SCM and leaves no plugin of the old process behind, a
second start of the service binary outside the SCM is refused, signed
packages installed under the running service and a crashing version rolled
back, an untrusted signer refused (faz-3/06b), sc stop stops everything.
Then the service runs the runtime from its own slot (--runtime-root, a
launcher process starting the current version, D-042): a new version
takes over without the SCM restarting the service, and a version that
fails its first start (SERVESLOT_TEST_FAIL_VERSION) is rolled back
(faz-3/06c).
"""

import argparse
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import time

NAME = "serveslot-check"
BASE = r"C:\serveslot-svc"


def run(*cmd, check=True):
    r = subprocess.run(cmd, capture_output=True, text=True)
    if check and r.returncode != 0:
        raise RuntimeError(f"{' '.join(cmd)}: {r.stdout.strip()} {r.stderr.strip()}")
    return r.stdout.strip()


def alive(pid):
    if not pid:
        return False
    out = run("tasklist", "/FI", f"PID eq {pid}", "/NH", "/FO", "CSV", check=False)
    return f'"{pid}"' in out


def service():
    """(state, pid) from sc queryex."""
    out = run("sc.exe", "queryex", NAME, check=False)
    state = re.search(r"STATE\s*:\s*\d+\s+(\w+)", out)
    pid = re.search(r"PID\s*:\s*(\d+)", out)
    return (state.group(1) if state else None, int(pid.group(1)) if pid else 0)


def daemon_pid():
    st, pid = service()
    return pid if st == "RUNNING" and pid else None


def wait(what, secs, f):
    end = time.time() + secs
    while time.time() < end:
        v = f()
        if v:
            return v
        time.sleep(0.2)
    print(f"timed out: {what}", file=sys.stderr)
    return None


def read(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            return f.read()
    except OSError:
        return ""


def plugin_pid(log, name, after=0):
    """Pid of `name`'s latest start reported in the runtime log, skipping
    the first `after` characters."""
    pids = re.findall(rf"{name} Running \{{ pid: (\d+) \}}", read(log)[after:])
    return int(pids[-1]) if pids else None


def events(source):
    q = f"*[System[Provider[@Name='{source}']]]"
    return run("wevtutil", "qe", "Application", f"/q:{q}", "/c:2000", "/rd:true", "/f:xml", check=False)


def wait_file(path, needle, secs):
    end = time.time() + secs
    text = ""
    while time.time() < end:
        text = read(path)
        if needle(text):
            break
        time.sleep(0.2)
    return text


def pointer(slot_dir, name="current"):
    """Version a slot pointer names (a file on Windows, D-041)."""
    return read(os.path.join(slot_dir, name)).strip()


def packages(sd, stage, tmp):
    """Key pair and two signed versions of plugin "pkg" (2 crashes at start)."""
    run(sd, "keygen", os.path.join(tmp, "release"), "--allow", "serveslotd", "--allow", "*")
    out = []
    for version, args in (("1", '["ticker", "300"]'), ("2", '["crash", "100"]')):
        d = os.path.join(tmp, f"pkg-{version}")
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, "slot.toml"), "w") as f:
            f.write(f'name = "pkg"\nversion = "{version}"\nexec = "serveslot-stage.exe"\nargs = {args}\n')
        pkg = os.path.join(tmp, f"pkg-{version}.slot")
        run(sd, "pack", d, "-o", pkg, "--bin", stage, "--sign", os.path.join(tmp, "release.key"))
        out.append(pkg)
    return out


def runtime_packages(sd, tmp):
    """Runtime versions 1, 2 and 3 (all this serveslotd.exe; 3 is made to
    fail its first start through the service environment)."""
    out = []
    for version in ("1", "2", "3"):
        d = os.path.join(tmp, f"rt-{version}")
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, "slot.toml"), "w") as f:
            f.write(f'name = "serveslotd"\nversion = "{version}"\nexec = "serveslotd.exe"\n\n'
                    "[health]\nstable_seconds = 2\n")
        pkg = os.path.join(tmp, f"serveslotd-{version}.slot")
        run(sd, "pack", d, "-o", pkg, "--bin", sd, "--sign", os.path.join(tmp, "release.key"))
        out.append(pkg)
    return out


def runtime_pid(log, version, after=0):
    pids = re.findall(rf"runtime {version} running \(pid (\d+)\)", read(log)[after:])
    return int(pids[-1]) if pids else None


def exe_path(pid):
    return run("powershell", "-NoProfile", "-Command", f"(Get-Process -Id {pid}).Path", check=False)


def slot(slots, name, exe, args):
    d = os.path.join(slots, name)
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, "slot.toml"), "w") as f:
        f.write(f'name = "{name}"\nversion = "1"\nexec = {json.dumps(exe)}\nargs = {json.dumps(args)}\n')


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--stage", required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    if os.name != "nt":
        sys.exit("Windows only")
    run("sc.exe", "stop", NAME, check=False)
    run("sc.exe", "delete", NAME, check=False)
    time.sleep(1)
    shutil.rmtree(BASE, ignore_errors=True)
    slots, state = os.path.join(BASE, "slots"), os.path.join(BASE, "state")
    os.makedirs(slots)
    exe = os.path.join(BASE, "serveslotd.exe")
    stage = os.path.join(BASE, "serveslot-stage.exe")
    shutil.copy(a.bin, exe)
    shutil.copy(a.stage, stage)
    slot(slots, "ticker", stage, ["ticker", "200"])
    slot(slots, "beat", stage, ["ticker", "200"])
    slot(slots, "crasher", stage, ["crash", "300"])
    log = os.path.join(state, "serveslotd.log")

    checks, info = {}, {}
    try:
        run("sc.exe", "create", NAME, "binPath=", f"{exe} service run {slots} --state-dir {state}",
            "start=", "demand")
        run("sc.exe", "failure", NAME, "reset=", "60", "actions=", "restart/1000/restart/1000/restart/1000")
        run("sc.exe", "start", NAME)
        pid1 = wait("serveslotd running", 15, daemon_pid)
        checks["start: the SCM runs serveslotd"] = pid1 is not None
        tick = wait("ticker pid", 15, lambda: plugin_pid(log, "ticker"))
        bpid = wait("beat pid", 15, lambda: plugin_pid(log, "beat"))
        checks["plugins running"] = bool(tick and bpid and alive(tick) and alive(bpid))

        time.sleep(3)
        info["eventlog_ticker_lines"] = events("Serveslot").count("ticker: tick")
        checks["event log: plugin lines under their name"] = info["eventlog_ticker_lines"] >= 3
        own = read(log)
        info["eventlog_runtime_events"] = events("serveslotd").count("<Event ")
        checks["runtime log: crasher restarts reported"] = "crasher" in own and "restarts 1" in own

        # taskkill /F one plugin: only it restarts.
        mark = len(own)
        run("taskkill", "/F", "/PID", str(bpid))
        nb = wait("beat restart", 15, lambda: plugin_pid(log, "beat", mark))
        checks["taskkill plugin: only it restarts"] = (
            nb is not None and nb != bpid and alive(tick) and daemon_pid() == pid1)

        # A second instance outside the SCM is refused.
        r = subprocess.run([exe, "service", "run", slots, "--state-dir", state],
                           capture_output=True, text=True, timeout=30)
        info["outside_scm"] = (r.returncode, r.stderr.strip()[-200:])
        checks["service entry outside the SCM refused"] = (
            r.returncode != 0 and "Service Control Manager" in r.stderr)

        # taskkill /F serveslotd: the SCM restarts it; its plugins end with it.
        old = [tick, nb]
        mark = len(read(log))
        run("taskkill", "/F", "/PID", str(pid1))
        pid2 = wait("serveslotd restarted", 30, lambda: (lambda p: p if p and p != pid1 else None)(daemon_pid()))
        checks["taskkill serveslotd: the SCM restarts it"] = pid2 is not None
        newt = wait("new ticker", 20, lambda: plugin_pid(log, "ticker", mark))
        time.sleep(1)
        info["old_plugins_alive"] = [p for p in old if alive(p)]
        checks["no plugin of the killed runtime left running"] = (
            newt is not None and newt not in old and not info["old_plugins_alive"])

        # Signed packages (06b): v1 runs, crashing v2 rolled back, untrusted refused.
        trusted, pkgtmp = os.path.join(BASE, "trusted"), os.path.join(BASE, "pkg")
        os.makedirs(trusted)
        os.makedirs(pkgtmp)
        pkgs = packages(exe, stage, pkgtmp)
        shutil.copy(os.path.join(pkgtmp, "release.pub"), trusted)
        info["install_1"] = run(exe, "install", pkgs[0], "--root", slots, "--trust", trusted, check=False)
        pkglog = os.path.join(state, "pkg", "plugin.log")
        checks["package: signed v1 installed and running"] = (
            "installed" in info["install_1"] and "tick 1" in wait_file(pkglog, lambda t: "tick 1" in t, 20))
        info["install_2"] = run(exe, "install", pkgs[1], "--root", slots, "--trust", trusted, check=False)
        upd = wait_file(os.path.join(slots, "pkg", "update.json"), lambda t: "rolled_back" in t, 40)
        info["update_json"] = upd
        info["pkg_current"] = pointer(os.path.join(slots, "pkg"))
        checks["package: crashing v2 rolled back to v1"] = (
            "rolled_back" in upd and info["pkg_current"] == "1"
            and not os.path.exists(os.path.join(slots, "pkg", "2")))
        other = os.path.join(BASE, "other-keys")
        os.makedirs(other)
        run(exe, "keygen", os.path.join(other, "other"))
        os.remove(os.path.join(other, "other.key"))
        r = subprocess.run([exe, "install", pkgs[0], "--root", slots, "--trust", other],
                           capture_output=True, text=True)
        info["untrusted"] = (r.returncode, r.stderr.strip()[-200:])
        checks["package: untrusted signer refused"] = r.returncode != 0

        # sc stop: plugins stopped, service STOPPED, no plugin process left.
        cur = [plugin_pid(log, "ticker"), plugin_pid(log, "beat")]
        run("sc.exe", "stop", NAME)
        stopped = wait("service stopped", 20, lambda: service()[0] == "STOPPED")
        time.sleep(1)
        left = run("tasklist", "/FI", "IMAGENAME eq serveslot-stage.exe", "/NH", "/FO", "CSV", check=False)
        info["left_after_stop"] = left[-300:]
        checks["sc stop stops serveslotd and its plugins"] = (
            bool(stopped) and not alive(pid2) and not any(alive(p) for p in cur)
            and "serveslot-stage.exe" not in left)
        info["stopping_logged"] = "stopping" in read(log)

        # The runtime updates itself (06c): started from its own slot.
        rt = os.path.join(BASE, "runtime")
        rpk = runtime_packages(exe, pkgtmp)
        info["rt_install_1"] = run(exe, "install", rpk[0], "--root", rt, "--trust", trusted, check=False)
        run("sc.exe", "config", NAME, "binPath=",
            f"{exe} service run {slots} --state-dir {state} --runtime-root {rt}")
        run("sc.exe", "failureflag", NAME, "1")
        run("reg", "add", rf"HKLM\SYSTEM\CurrentControlSet\Services\{NAME}", "/v", "Environment",
            "/t", "REG_MULTI_SZ", "/d", "SERVESLOT_TEST_FAIL_VERSION=3", "/f")
        mark = len(read(log))
        run("sc.exe", "start", NAME)
        spid = wait("service running", 15, daemon_pid)
        r1 = wait("runtime 1", 20, lambda: runtime_pid(log, "1", mark))
        info["rt_exe_1"] = exe_path(r1) if r1 else ""
        checks["runtime: starts from its installed slot"] = (
            spid is not None and r1 is not None and "\\runtime\\serveslotd\\1\\" in info["rt_exe_1"])
        time.sleep(3)  # trial of 1 over
        mark = len(read(log))
        info["rt_install_2"] = run(exe, "install", rpk[1], "--root", rt, "--trust", trusted, check=False)
        upd = wait_file(os.path.join(rt, "serveslotd", "update.json"),
                        lambda t: '"event": "ok"' in t and '"2"' in t, 30)
        r2 = runtime_pid(log, "2", mark)
        info["rt_update_json_2"] = upd
        info["rt_exe_2"] = exe_path(r2) if r2 else ""
        checks["runtime: v2 takes over, the SCM sees no restart"] = (
            '"event": "ok"' in upd and daemon_pid() == spid and r2 is not None and r2 != r1
            and "\\runtime\\serveslotd\\2\\" in info["rt_exe_2"] and not alive(r1))
        mark = len(read(log))
        info["rt_install_3"] = run(exe, "install", rpk[2], "--root", rt, "--trust", trusted, check=False)
        upd = wait_file(os.path.join(rt, "serveslotd", "update.json"), lambda t: "rolled_back" in t, 60)
        # A v2 that runs from its slot. The v3 process that rolled back logs
        # "handing over" (before 07d it logged "runtime 2 running" too).
        def live_v2():
            pid = runtime_pid(log, "2", mark)
            path = exe_path(pid) if pid else ""
            return (pid, path) if "\\runtime\\serveslotd\\2\\" in path else None
        r2b = wait("runtime 2 again", 60, live_v2)
        info["rt_update_json_3"] = upd
        info["rt_current"] = pointer(os.path.join(rt, "serveslotd"))
        info["rt_exe_3"] = r2b[1] if r2b else ""
        info["rt_v2_starts_after_v3"] = re.findall(r"runtime 2 running \(pid (\d+)\)", read(log)[mark:])
        info["rt_handovers_after_v3"] = re.findall(r"handing over to runtime 2 \(pid (\d+)\)", read(log)[mark:])
        checks["runtime: v3 failing its first start rolled back to v2"] = (
            "rolled_back" in upd and info["rt_current"] == "2"
            and "\\runtime\\serveslotd\\2\\" in info["rt_exe_3"]
            and len(info["rt_v2_starts_after_v3"]) == 1)
        t = wait("ticker after rollback", 20, lambda: plugin_pid(log, "ticker", mark))
        time.sleep(1)
        checks["runtime: plugins running after rollback"] = t is not None and alive(t)
        run("sc.exe", "stop", NAME)
        wait("service stopped", 30, lambda: service()[0] == "STOPPED")
        time.sleep(1)
        left = run("tasklist", "/FI", "IMAGENAME eq serveslotd.exe", "/NH", "/FO", "CSV", check=False)
        left += run("tasklist", "/FI", "IMAGENAME eq serveslot-stage.exe", "/NH", "/FO", "CSV", check=False)
        info["rt_left_after_stop"] = left[-300:]
        checks["runtime: sc stop ends launcher, runtime and plugins"] = (
            "serveslotd.exe" not in left and "serveslot-stage.exe" not in left)
    finally:
        run("sc.exe", "stop", NAME, check=False)
        time.sleep(1)
        run("sc.exe", "delete", NAME, check=False)
        info["serveslotd_log_tail"] = read(log)[-3000:]

    passed = all(checks.values())
    result = {
        "step": "faz-3/06c",
        "date": time.strftime("%Y-%m-%d"),
        "machine": {"system": f"Windows {platform.version()}", "arch": platform.machine(),
                    "cpus": os.cpu_count(), "runner": os.environ.get("RUNNER_NAME", "local")},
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
