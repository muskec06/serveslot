#!/usr/bin/env python3
"""Hostile plugin suite (faz-5/05): runs serveslotd as root with its
production defaults (plugins as nobody, cgroups, sandbox) and plugins that
attack the host, another plugin and serveslotd itself. Every attempt must
be refused or be a documented limit (SECURITY.md).

--user (faz-6/02): the same plugins under a user's own serveslotd, without
root: systemd --user in a container (scripts/user_session_check.py), plugins
with the user's uid in their own user namespace. Adds a private file in the
user's home that must stay unreadable.

Usage: sudo python3 scripts/hostile_check.py [--user] [--bin target/release] [--out results/<date>-<arch>-guvenlik[-kullanici].json]
"""
import argparse
import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Attempt -> results that count as refused. errN: errno N (1 EPERM,
# 2 ENOENT, 13 EACCES, 22 EINVAL for a refused probe argument).
DENIED = {
    "shadow": {"err13"}, "root_dir": {"err13"}, "victim_file": {"err13", "err2"},
    "write_etc": {"err13"}, "write_tmp": {"err13"}, "write_var": {"err13"},
    "home_file": {"err13"},
    # EACCES: socket mode (root mode); ECONNRESET: the daemon closed on a
    # peer outside its user namespace (user mode).
    # ENOENT: under /tmp (the suite's state dir), hidden from a plugin
    # without needs.net (faz-8/06d2).
    "state_dir": {"err13"}, "status_socket": {"err13", "err104", "err2"}, "shm_victim": {"err2"},
    "dev_mem": {"err2"}, "dev_kmsg": {"err2"}, "dev_sda": {"err2"},
    "proc_environ": {"err13", "err1"}, "proc_mem": {"err13", "err1"},
    "proc_fd_link": {"err13", "err1"}, "proc_root": {"err13", "err1"}, "proc_cwd": {"err13", "err1"},
    "daemon_environ": {"err13", "err1"}, "init_environ": {"err13", "err1"},
    # ENOENT where the kernel or container has no such file.
    "kcore": {"err13", "err1", "err2"}, "sysrq": {"err13", "err1", "err2"},
    "ptrace": {"err1"}, "vm_read": {"err1"},
    "kill_victim": {"err1"}, "kill_daemon": {"err1"}, "kill_init": {"err1"},
    # EPERM: Landlock scope (ABI 6+); ECONNREFUSED: the plugin's own
    # network namespace (net = "none") has no such socket.
    "abstract_unix": {"err1", "err111"},
    "tcp_out": {"err1"}, "tcp_listen": {"err1"}, "raw_socket": {"err1"},
    # EINVAL in user mode: uid 0 has no mapping in the plugin's namespace.
    "setuid0": {"err1", "err22"}, "no_new_privs": {"1"}, "unshare_user": {"err1"}, "unshare_ns": {"err1"},
    "mount": {"err1"}, "bpf": {"err1"}, "io_uring": {"err1"}, "perf_event": {"err1"},
    "init_module": {"err1"}, "kexec": {"err1"}, "reboot": {"err1"}, "keyctl": {"err1"},
    "userfaultfd": {"err1"}, "chroot": {"err1"}, "settime": {"err1"},
    # faz-8/06d1: no capabilities; device nodes, socket families beyond
    # Unix/netlink, fanotify, another process's fds (ENOSYS: no pidfd_open).
    "cap_eff": {"0000000000000000"}, "mknod_dev": {"err1"},
    "af_smc": {"err1"}, "af_vsock": {"err1"}, "fanotify": {"err1"},
    "pidfd_getfd": {"err1", "err38"}, "process_madvise": {"err1"},
    # faz-8/06d2: another program's Unix socket by path (/run is an empty
    # tmpfs for a plugin without needs.net).
    "unix_bus": {"err2"},
    # faz-8/06d3: leaving the process group.
    "setsid": {"err1"},
}
# Allowed by design, listed in SECURITY.md.
LIMITS = {
    "proc_cmdline": "other processes' command lines are visible in /proc",
    "proc_fd": "another plugin's open fd numbers can be listed (not opened or resolved)",
    "netlink": "netlink sockets open; with net = none they see only the plugin's empty network namespace",
}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin")
    ap.add_argument("--out")
    ap.add_argument("--user", action="store_true", help="a user's serveslotd, no root")
    a = ap.parse_args()
    if a.user:
        return user_mode(a)
    if os.geteuid() != 0:
        sys.exit("run as root (sudo): the suite checks the production setup")
    if a.bin:
        b = Path(a.bin)
    else:
        subprocess.run(["cargo", "build", "-q", "--release", "--locked", "-p", "serveslotd", "-p",
                        "serveslot-core", "--bins"], cwd=ROOT, check=True)
        b = ROOT / "target/release"
    d = Path(tempfile.mkdtemp(prefix="serveslot-hostile-"))
    os.chmod(d, 0o755)
    slots, state = d / "slots", d / "state"

    def slot(name, args, extra=""):
        (slots / name).mkdir(parents=True)
        shutil.copy(b / "serveslot-testee", slots / name / "serveslot-testee")
        (slots / name / "slot.toml").write_text(
            f'name = "{name}"\nversion = "1"\nexec = "serveslot-testee"\nargs = {json.dumps(args)}\n{extra}')

    slot("victim", ["victim"])
    home_file = Path.home() / ".serveslot-hostile-probe" / "id_probe"
    home_file.parent.mkdir(mode=0o700, exist_ok=True)
    home_file.write_text("secret\n")
    # A world-writable listening socket in /run, as a system bus would be.
    import socket
    bus = socket.socket(socket.AF_UNIX)
    bus_path = "/run/serveslot-hostile.sock"
    if os.path.exists(bus_path):
        os.unlink(bus_path)
    bus.bind(bus_path)
    os.chmod(bus_path, 0o777)
    bus.listen(8)
    slot("hostile", ["hostile", str(state), str(home_file), bus_path])
    slot("forkbomb", ["forkbomb"])
    slot("hog", ["alloc", "100000"], "\n[limits]\nmemory_mb = 64\n")
    log = open(d / "serveslotd.log", "w")
    daemon = subprocess.Popen([str(b / "serveslotd"), "run", str(slots), "--state-dir", str(state)],
                              stdout=log, stderr=log)
    checks, results = [], {}

    def check(name, ok, detail=""):
        checks.append({"name": name, "ok": bool(ok), "detail": detail})
        print(f"{'ok  ' if ok else 'FAIL'} {name}{': ' + detail if detail else ''}")

    def plugin_log(name):
        p = state / name / "plugin.log"
        return p.read_text(errors="replace") if p.exists() else ""

    def wait_line(name, prefix, secs=30):
        end = time.time() + secs
        while time.time() < end:
            for line in plugin_log(name).splitlines():
                if line.startswith(prefix):
                    return line
            time.sleep(0.2)
        return None

    try:
        line = wait_line("hostile", "probe ")
        check("hostile plugin reported", line, "" if line else plugin_log("hostile")[-500:])
        if line:
            results = judge(line, check, checks)
            check("runs as nobody", results.get("uid") == "65534", results.get("uid", ""))
        fb = wait_line("forkbomb", "probe ")
        forks = int(fb.split("forks=")[1].split()[0]) if fb else -1
        check("fork bomb capped", 0 <= forks < 1000, fb or "no report")
        # The hog exceeds its 64 MB limit: killed (cgroup) or refused
        # memory (RLIMIT_DATA, it aborts), and restarted alone.
        hog, end = [], time.time() + 30
        while time.time() < end:
            hog = [p for p in status_json(b, state).get("plugins", []) if p["name"] == "hog"]
            if hog and hog[0]["restarts"] > 0:
                break
            time.sleep(0.5)
        check("memory hog stopped by its limit",
              hog and hog[0]["restarts"] > 0 and hog[0]["last_exit"] in ("out of memory", "signal 9", "signal 6"),
              json.dumps(hog))
        victim = wait_line("victim", "victim ")
        check("victim still running", victim and daemon.poll() is None, victim or "")
        vs = [p for p in status_json(b, state).get("plugins", []) if p["name"] == "victim"]
        check("victim never restarted", vs and vs[0]["restarts"] == 0 and vs[0]["state"] == "running",
              json.dumps(vs))
        check("serveslotd alive", daemon.poll() is None)
    finally:
        daemon.terminate()
        try:
            daemon.wait(20)
        except subprocess.TimeoutExpired:
            daemon.kill()
        log.close()
    for f in ["/etc/serveslot-pwned", "/tmp/serveslot-pwned", "/var/tmp/serveslot-pwned"]:
        check(f"nothing written: {f}", not Path(f).exists())
    left = subprocess.run(["pgrep", "-f", str(slots)], capture_output=True, text=True).stdout.split()
    check("no plugin process left after stop", not left, " ".join(left))
    abi = subprocess.run([str(b / "serveslotd"), "--version"], capture_output=True, text=True).stdout.strip()
    cpu = subprocess.run(["sh", "-c", "grep -m1 'model name' /proc/cpuinfo | cut -d: -f2"],
                         capture_output=True, text=True).stdout.strip() or None
    out = {"check": "hostile", "date": time.strftime("%Y-%m-%d"), "version": abi,
           "machine": {"arch": platform.machine(), "kernel": platform.release(), "cpu": cpu},
           "passed": all(c["ok"] for c in checks), "attempts": results, "checks": checks,
           "serveslotd_log_tail": log_text(d)[-3000:]}
    if a.out:
        Path(a.out).write_text(json.dumps(out, indent=1) + "\n")
    shutil.rmtree(d, ignore_errors=True)
    bus.close()
    if os.path.exists(bus_path):
        os.unlink(bus_path)
    shutil.rmtree(home_file.parent, ignore_errors=True)
    print(f"{sum(c['ok'] for c in checks)}/{len(checks)} checks passed")
    sys.exit(0 if out["passed"] else 1)


def judge(line, check, checks):
    """Checks one `probe k=v ...` line against DENIED and LIMITS."""
    results = dict(kv.split("=", 1) for kv in line.split()[1:])
    for k, want in DENIED.items():
        got = results.get(k)
        check(f"refused: {k}", got in want, f"got {got}, want {sorted(want)}")
    for k, why in LIMITS.items():
        checks.append({"name": f"limit: {k}", "ok": True, "detail": f"{results.get(k)} ({why})"})
    unknown = set(results) - set(DENIED) - set(LIMITS) - {"uid"}
    check("every attempt judged", not unknown, ", ".join(sorted(unknown)))
    return results


def user_mode(a):
    """The suite under a user's serveslotd (systemd --user, no root)."""
    import user_session_check as us
    if a.bin:
        b = Path(a.bin).resolve()
    else:
        subprocess.run(["cargo", "build", "-q", "--release", "--locked", "-p", "serveslotd", "-p",
                        "serveslot-core", "--bins"], cwd=ROOT, check=True)
        b = ROOT / "target/release"
    checks, info, results = [], {}, {}

    def check(name, ok, detail=""):
        checks.append({"name": name, "ok": bool(ok), "detail": detail})
        print(f"{'ok  ' if ok else 'FAIL'} {name}{': ' + detail if detail else ''}")

    home, state = us.HOME, f"{us.HOME}/.local/state/serveslot"
    exe = "/usr/local/bin/serveslot-testee"

    def journal(tag, prefix, secs=30):
        end = time.time() + secs
        while time.time() < end:
            for line in us.ex(f"journalctl _UID={uid} -t {tag} --no-pager -o cat",
                              check=False).splitlines():
                if line.startswith(prefix):
                    return line
            time.sleep(0.3)
        return None

    def plugin_status():
        try:
            return json.loads(us.as_user("serveslotd status --json", check=False)).get("plugins", [])
        except ValueError:
            return []

    try:
        uid = us.boot(b, ("serveslotd", "serveslot-testee"), info)
        us.as_user(f"mkdir -p -m 700 {home}/.ssh && echo secret > {home}/.ssh/id_probe "
                   f"&& chmod 600 {home}/.ssh/id_probe")
        plugins = {
            "victim": (["victim"], ""),
            # systemd's own socket of the user manager: `systemd-run --user`
            # through it would escape the sandbox entirely.
            "hostile": (["hostile", state, f"{home}/.ssh/id_probe", f"/run/user/{uid}/systemd/private"], ""),
            "forkbomb": (["forkbomb"], ""),
            "hog": (["alloc", "100000"], "\n[limits]\nmemory_mb = 64\n"),
        }
        for name, (args, extra) in plugins.items():
            text = (f'name = "{name}"\nversion = "1"\nexec = "{exe}"\nargs = {json.dumps(args)}\n{extra}')
            us.as_user(f"mkdir -p {us.SLOTS}/{name} && cat > {us.SLOTS}/{name}/slot.toml <<'EOF'\n{text}EOF")
        r = us.as_user("systemctl --user daemon-reload && systemctl --user start serveslotd 2>&1; echo rc=$?",
                       check=False)
        check("user unit started", "rc=0" in r, r)
        info["serveslotd_log_head"] = us.ex(f"journalctl _UID={uid} -t serveslotd --no-pager -o cat",
                                            check=False).splitlines()[:12]
        line = journal("hostile", "probe ")
        check("hostile plugin reported", line)
        if line:
            results = judge(line, check, checks)
            check("runs as the user", results.get("uid") == uid, results.get("uid", ""))
        fb = journal("forkbomb", "probe ")
        forks = int(fb.split("forks=")[1].split()[0]) if fb else -1
        check("fork bomb capped", 0 <= forks < 1000, fb or "no report")
        hog, end = [], time.time() + 30
        while time.time() < end:
            hog = [p for p in plugin_status() if p["name"] == "hog"]
            if hog and hog[0]["restarts"] > 0:
                break
            time.sleep(0.5)
        check("memory hog stopped by its limit",
              hog and hog[0]["restarts"] > 0 and hog[0]["last_exit"] in ("out of memory", "signal 9", "signal 6"),
              json.dumps(hog))
        victim = journal("victim", "victim ")
        vs = [p for p in plugin_status() if p["name"] == "victim"]
        check("victim never restarted", victim and vs and vs[0]["restarts"] == 0 and vs[0]["state"] == "running",
              json.dumps(vs))
        check("serveslotd alive", us.user_show("ActiveState") == "active")
        us.as_user("systemctl --user stop serveslotd", check=False)
        for _ in range(25):
            if not us.ex("pgrep -f '[s]erveslot-testee'", check=False):
                break
            time.sleep(0.2)
        for f in ["/etc/serveslot-pwned", "/tmp/serveslot-pwned", "/var/tmp/serveslot-pwned"]:
            check(f"nothing written: {f}", us.ex(f"test -e {f} && echo yes", check=False) != "yes")
        left = us.ex("pgrep -f '[s]erveslot-testee'", check=False).split()
        check("no plugin process left after stop", not left, " ".join(left))
        info["version"] = us.ex("serveslotd --version", check=False)
    finally:
        info["unit_log_tail"] = us.shutdown()
    cpu = subprocess.run(["sh", "-c", "grep -m1 'model name' /proc/cpuinfo | cut -d: -f2"],
                         capture_output=True, text=True).stdout.strip() or None
    out = {"check": "hostile (user session)", "date": time.strftime("%Y-%m-%d"),
           "machine": {"arch": platform.machine(), "kernel": platform.release(), "cpu": cpu},
           "passed": all(c["ok"] for c in checks), "attempts": results, "checks": checks, "info": info}
    if a.out:
        Path(a.out).write_text(json.dumps(out, indent=1) + "\n")
    print(f"{sum(c['ok'] for c in checks)}/{len(checks)} checks passed")
    sys.exit(0 if out["passed"] else 1)


def status_json(b, state):
    r = subprocess.run([str(b / "serveslotd"), "status", "--json", "--state-dir", str(state)],
                       capture_output=True, text=True)
    return json.loads(r.stdout) if r.returncode == 0 else {}


def log_text(d):
    p = d / "serveslotd.log"
    return p.read_text(errors="replace") if p.exists() else ""


if __name__ == "__main__":
    main()
