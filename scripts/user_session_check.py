#!/usr/bin/env python3
"""serveslotd in a user's own session, without root (faz-6/01).

Boots systemd in a privileged container (ubuntu:24.04 + systemd), makes an
ordinary user, lingers its user manager (`loginctl enable-linger`) and
starts packaging/serveslotd-user.service with `systemctl --user` as that
user. Nothing below runs serveslotd as root. Checks:
  - the unit starts (Type=notify) with the default folders
    (~/.local/share/serveslot/slots, ~/.local/state/serveslot);
  - plugins run as the user, inside the user's service cgroup (own groups
    when the user manager delegates memory and cpu);
  - plugins in their own user namespace with a private /dev (faz-6/02);
  - plugin output in the journal under the plugin's name;
  - a crashing plugin is restarted while its neighbour keeps its pid;
  - records go through the bus (src -> sink);
  - `serveslotd status` as the user finds the running daemon;
  - `serveslotd install` as the user installs a signed package into the
    running daemon with the user's own trusted keys
    (~/.config/serveslot/trusted); an untrusted signer is refused;
  - `systemctl --user stop` leaves no plugin process.

usage: sudo python3 scripts/user_session_check.py [--bin target/release] [--out results/<date>-<arch>-kullanici-oturumu.json]
Needs root (for docker only) and docker.
"""

import argparse
import datetime
import json
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import docker_compare as dc  # noqa: E402  (build(), ensure_docker())

ROOT = Path(__file__).resolve().parent.parent
IMAGE = "serveslot-systemd:24.04"
NAME = "serveslot-user-check"
USER = "alice"
HOME = f"/home/{USER}"
SLOTS = f"{HOME}/.local/share/serveslot/slots"
DOCKERFILE = """FROM ubuntu:24.04
RUN apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq systemd systemd-sysv >/dev/null \\
 && apt-get clean && rm -rf /var/lib/apt/lists/*
STOPSIGNAL SIGRTMIN+3
CMD ["/lib/systemd/systemd"]
"""
PLUGINS = {
    "ticker": ('["ticker", "200"]', ""),
    "crasher": ('["crash", "300"]', ""),
    "src": ('["src", "4096", "1000"]', '[[publish]]\ntopic = "chain/data"\nrecord_size = 4096\n'),
    "sink": (f'["sink", "4096", "500", "{HOME}/out/result.json"]',
             f'[needs]\nwrite = ["{HOME}/out"]\n\n'
             '[[subscribe]]\ntopic = "chain/data"\nrecord_size = 4096\n'),
}


def run(*cmd, check=True, timeout=300):
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
    if check and r.returncode != 0:
        raise RuntimeError(f"{' '.join(cmd)}: {(r.stdout + r.stderr).strip()[-600:]}")
    return r.stdout.strip()


def ex(cmd, check=True):
    """A shell command in the container, as root (setup and inspection only)."""
    return run("docker", "exec", NAME, "sh", "-c", cmd, check=check)


def as_user(cmd, check=True):
    """A shell command in the container as the ordinary user, in its session
    environment (the user manager's private socket, no D-Bus needed)."""
    uid = ex(f"id -u {USER}")
    env = f"XDG_RUNTIME_DIR=/run/user/{uid} HOME={HOME}"
    return run("docker", "exec", "-u", USER, "-w", HOME, NAME, "sh", "-c", f"export {env}; {cmd}",
               check=check)


def user_show(prop):
    return as_user(f"systemctl --user show -p {prop} --value serveslotd", check=False)


def plugins():
    """[pid, user, program, mode, ...] of every serveslot-stage process."""
    out = ex("ps -eo pid=,user=,args= | grep '[s]erveslot-stage'", check=False)
    return [line.split() for line in out.splitlines()]


def packages(bins, tmp):
    """Two key pairs; plugin "pkg" signed by the trusted one and by the other."""
    sd = str(bins / "serveslotd")
    out = {}
    for key in ("mine", "stranger"):
        run(sd, "keygen", str(tmp / key))
        d = tmp / f"pkg-{key}"
        d.mkdir(exist_ok=True)
        (d / "slot.toml").write_text('name = "pkg"\nversion = "1"\nexec = "serveslot-stage"\n'
                                     'args = ["ticker", "300"]\n')
        run(sd, "pack", str(d), "-o", str(tmp / f"pkg-{key}.slot"), "--bin",
            str(bins / "serveslot-stage"), "--sign", str(tmp / f"{key}.key"))
        out[key] = tmp / f"pkg-{key}.slot"
    return out


def boot(bins, binaries, info):
    """Starts the systemd container, copies `binaries` from `bins` to
    /usr/local/bin and the user unit, makes the lingering user; returns its uid."""
    ok, note = dc.ensure_docker()
    if not ok:
        sys.exit(f"docker: {note}")
    ctx = Path("/tmp/serveslot-sd-image")
    ctx.mkdir(exist_ok=True)
    (ctx / "Dockerfile").write_text(DOCKERFILE)
    if subprocess.run(["docker", "image", "inspect", IMAGE], capture_output=True).returncode != 0:
        run("docker", "build", "-q", "-t", IMAGE, str(ctx), timeout=1800)
    run("docker", "rm", "-f", NAME, check=False)
    run("docker", "run", "-d", "--name", NAME, "--privileged", "--cgroupns=host",
        "-v", "/sys/fs/cgroup:/sys/fs/cgroup:rw", "--tmpfs", "/run", "--tmpfs", "/run/lock", IMAGE)
    for _ in range(100):
        if ex("systemctl is-system-running", check=False) in ("running", "degraded"):
            break
        time.sleep(0.1)
    info["systemd"] = ex("systemctl --version | head -1")
    for b in binaries:
        run("docker", "cp", str(bins / b), f"{NAME}:/usr/local/bin/{b}")
    run("docker", "cp", str(ROOT / "packaging/serveslotd-user.service"),
        f"{NAME}:/etc/systemd/user/serveslotd.service")
    ex(f"useradd -m -s /bin/sh {USER}")
    ex(f"loginctl enable-linger {USER}")
    uid = ex(f"id -u {USER}")
    for _ in range(100):
        if ex(f"systemctl is-active user@{uid}.service", check=False) == "active":
            break
        time.sleep(0.1)
    info["user_manager"] = ex(f"systemctl is-active user@{uid}.service", check=False)
    info["user_delegated_controllers"] = ex(
        f"cat /sys/fs/cgroup/user.slice/user-{uid}.slice/user@{uid}.service/cgroup.controllers",
        check=False)
    info["apparmor_restrict_unprivileged_userns"] = ex(
        "cat /proc/sys/kernel/apparmor_restrict_unprivileged_userns 2>/dev/null || echo absent",
        check=False)
    return uid


def shutdown():
    """Last journal lines of the user, then removes the container."""
    tail = ex(f"journalctl _UID=$(id -u {USER}) --no-pager -o cat -n 30", check=False).splitlines()
    run("docker", "rm", "-f", NAME, check=False)
    return tail


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out")
    ap.add_argument("--bin", type=Path,
                    help="folder with serveslotd and serveslot-stage built for the container's "
                         "glibc (default: a static x86_64 build)")
    a = ap.parse_args()
    bins = a.bin.resolve() if a.bin else dc.build()
    checks, info = {}, {}
    try:
        uid = boot(bins, ("serveslotd", "serveslot-stage"), info)
        # Plugins and folders, made by the user itself.
        for name, (args, extra) in PLUGINS.items():
            text = (f'name = "{name}"\nversion = "1"\nexec = "/usr/local/bin/serveslot-stage"\n'
                    f"args = {args}\n\n{extra}")
            as_user(f"mkdir -p {SLOTS}/{name} && cat > {SLOTS}/{name}/slot.toml <<'EOF'\n{text}EOF")
        as_user(f"mkdir -p {HOME}/out")

        t0 = time.time()
        r = as_user("systemctl --user daemon-reload && systemctl --user enable --now serveslotd 2>&1; echo rc=$?",
                    check=False)
        info["start_to_ready_ms"] = round((time.time() - t0) * 1000, 1)
        info["start_output"] = r
        checks["user unit starts (Type=notify)"] = "rc=0" in r and user_show("ActiveState") == "active"
        time.sleep(3)
        main_pid = user_show("MainPID")
        info["serveslotd_user"] = ex(f"ps -o user= -p {main_pid}", check=False)
        checks["serveslotd runs as the user, not root"] = info["serveslotd_user"] == USER
        info["status_text"] = user_show("StatusText")
        checks["status text"] = "plugins running" in info["status_text"]
        procs = plugins()
        info["plugin_users"] = sorted({p[1] for p in procs})
        checks["plugins run as the user"] = bool(procs) and info["plugin_users"] == [USER]
        cg = {}
        for p in procs:
            cg[f"{p[3]} {p[0]}"] = ex(f"cat /proc/{p[0]}/cgroup", check=False)
        info["plugin_cgroups"] = cg
        checks["plugins inside the user's service cgroup"] = bool(cg) and all(
            f"user@{uid}.service" in c and "serveslotd.service" in c for c in cg.values())
        own = bool(cg) and all(c.rstrip().endswith(tuple(f"/slot-{n}" for n in PLUGINS))
                               for c in cg.values())
        info["own_plugin_groups"] = own
        delegated = info["user_delegated_controllers"].split()
        if {"memory", "cpu"} <= set(delegated):
            # The user manager delegates: each plugin in its own group,
            # with pids.max when pids is delegated too.
            checks["each plugin in its own cgroup (delegated memory, cpu)"] = own
            if "pids" in delegated and own:
                first = next(iter(cg.values())).rstrip().split("0::", 1)[-1]
                info["pids_max"] = ex(f"cat /sys/fs/cgroup{first}/pids.max", check=False)
                checks["process limit in the plugin's cgroup (pids.max)"] = info["pids_max"] == "512"
        # Without root, plugins get a user namespace and with it a private
        # /dev (faz-6/02).
        if procs:
            pid = procs[0][0]
            info["plugin_dev"] = sorted(ex(f"ls /proc/{pid}/root/dev", check=False).split())
            checks["plugins see a private /dev"] = set(info["plugin_dev"]) <= {
                "null", "zero", "full", "random", "urandom", "shm", "fd", "stdin", "stdout", "stderr"}
            ns = {ex(f"readlink /proc/{p}/ns/user", check=False) for p in (pid, main_pid)}
            checks["plugins in their own user namespace"] = len(ns) == 2
        log = ex(f"journalctl _UID={uid} --no-pager -o cat -t serveslotd", check=False)
        info["serveslotd_log_head"] = log.splitlines()[:6]
        tick = ex(f"journalctl _UID={uid} -t ticker --no-pager -o cat", check=False)
        checks["journal: plugin lines under its name"] = "tick 1" in tick
        ticker_pid = next((p[0] for p in plugins() if p[3:5] == ["ticker", "200"]), None)
        time.sleep(2)
        crash = ex(f"journalctl _UID={uid} -t crasher --no-pager -o cat", check=False)
        ticker_after = next((p[0] for p in plugins() if p[3:5] == ["ticker", "200"]), None)
        info["crasher_journal_lines"] = len(crash.splitlines())
        checks["crashing plugin restarted, neighbour keeps its pid"] = (
            info["crasher_journal_lines"] >= 3 and ticker_pid is not None and ticker_pid == ticker_after)
        res = as_user(f"cat {HOME}/out/result.json", check=False)
        info["sink_result"] = json.loads(res) if res.startswith("{") else res
        checks["data through the bus (src -> sink)"] = isinstance(info["sink_result"], dict)
        st = as_user("serveslotd status --json", check=False)
        try:
            names = {p["name"] for p in json.loads(st)["plugins"]}
        except (ValueError, KeyError, TypeError):
            names = set()
        info["status_plugins"] = sorted(names)
        checks["serveslotd status as the user"] = set(PLUGINS) <= names

        ptmp = Path(tempfile.mkdtemp(prefix="serveslot-user-pkg-"))
        pkgs = packages(bins, ptmp)
        as_user(f"mkdir -p {HOME}/.config/serveslot/trusted")
        for f in (ptmp / "mine.pub", pkgs["mine"], pkgs["stranger"]):
            run("docker", "cp", str(f), f"{NAME}:/tmp/{f.name}")
        ex("chmod 644 /tmp/*.slot /tmp/mine.pub")
        as_user(f"cp /tmp/mine.pub {HOME}/.config/serveslot/trusted/")
        bad = as_user("serveslotd install /tmp/pkg-stranger.slot 2>&1; echo rc=$?", check=False)
        info["install_untrusted"] = bad
        checks["untrusted signer refused"] = "rc=1" in bad
        good = as_user("serveslotd install /tmp/pkg-mine.slot 2>&1; echo rc=$?", check=False)
        info["install_trusted"] = good
        running = False
        for _ in range(50):
            if "tick 1" in ex(f"journalctl _UID={uid} -t pkg --no-pager -o cat", check=False):
                running = True
                break
            time.sleep(0.2)
        checks["signed package installed into the running daemon (user's keys, default folder)"] = (
            "rc=0" in good and SLOTS in good and running)

        t1 = time.time()
        as_user("systemctl --user stop serveslotd")
        info["stop_ms"] = round((time.time() - t1) * 1000, 1)
        time.sleep(0.5)
        checks["stop leaves no plugin process"] = not plugins()
        checks["stopped cleanly"] = user_show("Result") == "success"
    finally:
        info["unit_log_tail"] = shutdown()

    passed = all(checks.values())
    for k, v in checks.items():
        print(f"{'ok  ' if v else 'FAIL'} {k}")
    print("user session:", "PASSED" if passed else "FAILED")
    if a.out:
        m = dc.machine()
        Path(a.out).write_text(json.dumps({
            "check": "user session", "date": datetime.date.today().isoformat(), "passed": passed,
            "machine": m, "checks": checks, "info": info}, indent=1) + "\n")
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
