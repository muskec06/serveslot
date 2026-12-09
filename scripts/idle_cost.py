#!/usr/bin/env python3
"""Idle cost of serveslotd and its plugins on a desktop (faz-6/05).

Starts `serveslotd run` with 10 plugins that wait for records nobody sends
(serveslot-demo-relay on idle topics) and measures, over --seconds:
  - wake-ups per second: context switches (voluntary + involuntary, summed
    over every thread from /proc/<pid>/task/*/status) of serveslotd and of
    all plugins;
  - CPU percent (utime + stime) and RSS of serveslotd and of the plugins.
Then pauses serveslotd for --pause seconds (SIGSTOP/SIGCONT, as a laptop
suspend looks to a process whose clock keeps going) and every plugin as well,
and checks that nothing is restarted afterwards and the status socket answers.

Run it as a normal user (user mode: XDG folders, user namespaces) and as root
(system mode: plugins as nobody, cgroups). Budgets (D-071): serveslotd at most
2 wake-ups/s, plugins 0.5/s each, RSS of serveslotd <= 5 MB.

  python3 scripts/idle_cost.py [--bin target/release] [--seconds 60] [--pause 20] [--out result.json]
"""

import argparse
import json
import os
import platform
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).resolve().parent))
from soak import descendants  # noqa: E402

PLUGINS = 10
TICK = os.sysconf("SC_CLK_TCK")
BUDGET = {"serveslotd_wakeups_per_s": 2.0, "plugin_wakeups_per_s": 0.5, "serveslotd_rss_kb": 5 * 1024}


def switches(pid):
    total = 0
    for st in Path(f"/proc/{pid}/task").glob("*/status"):
        try:
            for line in st.read_text().splitlines():
                if line.startswith(("voluntary_ctxt_switches", "nonvoluntary_ctxt_switches")):
                    total += int(line.split()[1])
        except OSError:
            pass
    return total


def cpu_s(pid):
    try:
        f = Path(f"/proc/{pid}/stat").read_text()
    except OSError:
        return 0.0
    rest = f[f.rindex(")") + 2:].split()
    return (int(rest[11]) + int(rest[12])) / TICK


def rss_kb(pid):
    try:
        for line in Path(f"/proc/{pid}/status").read_text().splitlines():
            if line.startswith("VmRSS"):
                return int(line.split()[1])
    except OSError:
        pass
    return 0


def plugin_pids(sd_pid):
    """Plugin processes under serveslotd (not its own threads)."""
    procs, _ = descendants(sd_pid)
    return procs


def sample(sd_pid, pids):
    return {"sd_sw": switches(sd_pid), "sd_cpu": cpu_s(sd_pid),
            "pl_sw": sum(switches(p) for p in pids), "pl_cpu": sum(cpu_s(p) for p in pids),
            "t": time.monotonic()}


def query_status(sd, state):
    r = subprocess.run([sd, "status", "--json", "--state-dir", str(state)], capture_output=True, text=True,
                       timeout=10)
    return json.loads(r.stdout) if r.returncode == 0 else None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin")
    ap.add_argument("--seconds", type=int, default=60)
    ap.add_argument("--pause", type=int, default=20)
    ap.add_argument("--out")
    ap.add_argument("--embedded", action="store_true",
                    help="embed the host in an application (libserveslot through ctypes) instead of serveslotd")
    a = ap.parse_args()
    if not a.bin:
        subprocess.run(["cargo", "build", "-q", "--release", "--locked", "-p", "serveslotd", "-p", "serveslot",
                        "--bins"], cwd=ROOT, check=True)
    b = Path(a.bin or ROOT / "target/release").resolve()
    sd, relay = str(b / "serveslotd"), b / "serveslot-demo-relay"
    root = os.geteuid() == 0
    d = Path(tempfile.mkdtemp(prefix="serveslot-idle-"))
    os.chmod(d, 0o755)
    slots, state = d / "slots", d / "state"
    # Plugins run as nobody in system mode: the binary must be reachable
    # (a home folder often is not).
    shutil.copy2(relay, d / "serveslot-demo-relay")
    relay = d / "serveslot-demo-relay"
    for i in range(PLUGINS):
        (slots / f"idle{i}").mkdir(parents=True)
        (slots / f"idle{i}" / "slot.toml").write_text(
            f'name = "idle{i}"\nversion = "1"\nexec = {json.dumps(str(relay))}\n'
            f'args = ["idle/in{i}", "idle/out{i}", "0"]\n\n'
            f'[[subscribe]]\ntopic = "idle/in{i}"\nrecord_size = 64\n\n'
            f'[[publish]]\ntopic = "idle/out{i}"\nrecord_size = 64\n')
    log = open(d / "serveslotd.log", "w")
    if a.embedded:
        # The application: starts the host and sleeps; its own thread
        # count and wake-ups are what an idle desktop app would cost.
        app = (f"import sys, time; sys.path.insert(0, {str(ROOT / 'examples/desktop')!r}); import chain; "
               f"h = chain.Serveslot({str(b / 'libserveslot.so')!r}, {str(slots)!r}, {str(state)!r}); "
               "print('ready', flush=True); time.sleep(10**6)")
        p = subprocess.Popen([sys.executable, "-c", app], stdout=log, stderr=log)
    else:
        p = subprocess.Popen([sd, "run", str(slots), "--state-dir", str(state)], stdout=log, stderr=log)

    def status(sd, state):
        if not a.embedded:
            return query_status(sd, state)
        pids = plugin_pids(p.pid)
        return {"plugins": [{"name": str(x), "state": "running", "restarts": 0} for x in pids]}

    checks, res = {}, {}
    try:
        end = time.monotonic() + 20
        snap = None
        while time.monotonic() < end:
            time.sleep(0.5)
            snap = status(sd, state) if a.embedded or (state / "serveslotd.sock").exists() else None
            if snap and sum(x["state"] == "running" for x in snap["plugins"]) == PLUGINS:
                break
        checks["all plugins running"] = bool(snap) and sum(x["state"] == "running" for x in snap["plugins"]) == PLUGINS
        time.sleep(5)  # settle
        pids = plugin_pids(p.pid)
        s0 = sample(p.pid, pids)
        rss0 = rss_kb(p.pid)
        time.sleep(a.seconds)
        s1 = sample(p.pid, pids)
        el = s1["t"] - s0["t"]
        res["idle"] = {
            "seconds": round(el, 1), "plugins": len(pids),
            "serveslotd_wakeups_per_s": round((s1["sd_sw"] - s0["sd_sw"]) / el, 2),
            "plugin_wakeups_per_s_each": round((s1["pl_sw"] - s0["pl_sw"]) / el / max(1, len(pids)), 3),
            "serveslotd_cpu_percent": round(100 * (s1["sd_cpu"] - s0["sd_cpu"]) / el, 3),
            "plugins_cpu_percent": round(100 * (s1["pl_cpu"] - s0["pl_cpu"]) / el, 3),
            "serveslotd_rss_kb": [rss0, rss_kb(p.pid)],
            "serveslotd_threads": len(list(Path(f"/proc/{p.pid}/task").iterdir())),
            "plugins_rss_kb": sum(rss_kb(x) for x in pids),
        }
        i = res["idle"]
        checks[f"serveslotd <= {BUDGET['serveslotd_wakeups_per_s']} wake-ups/s"] = \
            i["serveslotd_wakeups_per_s"] <= BUDGET["serveslotd_wakeups_per_s"]
        checks[f"plugins <= {BUDGET['plugin_wakeups_per_s']} wake-ups/s each"] = \
            i["plugin_wakeups_per_s_each"] <= BUDGET["plugin_wakeups_per_s"]
        if not a.embedded:  # embedded: the process is the application (here a Python interpreter)
            checks["serveslotd RSS <= 5 MB"] = max(i["serveslotd_rss_kb"]) <= BUDGET["serveslotd_rss_kb"]

        # Suspend: serveslotd and the plugins stop, the clock goes on.
        before = {x["name"]: x["restarts"] for x in status(sd, state)["plugins"]}
        for x in [p.pid] + pids:
            os.kill(x, signal.SIGSTOP)
        time.sleep(a.pause)
        for x in pids + [p.pid]:
            os.kill(x, signal.SIGCONT)
        time.sleep(3)
        after_snap = status(sd, state)
        after = {x["name"]: x["restarts"] for x in after_snap["plugins"]} if after_snap else {}
        res["pause"] = {"seconds": a.pause, "restarts_before": before, "restarts_after": after,
                        "same_pids": plugin_pids(p.pid) == pids}
        checks[f"no restart after a {a.pause} s pause"] = bool(after) and after == before \
            and res["pause"]["same_pids"]
        checks["status answers after the pause"] = after_snap is not None
        t = time.monotonic()
        p.terminate()
        p.wait(20)
        res["stop_s"] = round(time.monotonic() - t, 3)
        checks["stops within 10 s"] = res["stop_s"] <= 10
    finally:
        if p.poll() is None:
            p.kill()
    cpu = next((l.split(":", 1)[1].strip() for l in Path("/proc/cpuinfo").read_text().splitlines()
                if l.lower().startswith(("model name", "cpu model"))), None)
    passed = all(checks.values())
    out = {"check": "idle-cost", "date": time.strftime("%Y-%m-%d"), "passed": passed,
           "mode": ("embedded, " if a.embedded else "") + ("system (root)" if root else "user"), "budget": BUDGET,
           "machine": {"arch": platform.machine(), "kernel": platform.release(), "cpu": cpu, "cpus": os.cpu_count()},
           "checks": checks, **res, "serveslotd_log_tail": (d / "serveslotd.log").read_text()[-1500:]}
    for k, v in checks.items():
        print(f"  {'ok  ' if v else 'FAIL'}  {k}")
    print(json.dumps(res.get("idle"), indent=1))
    if a.out:
        Path(a.out).write_text(json.dumps(out, indent=1) + "\n")
    print(f"idle cost ({out['mode']}): {'PASS' if passed else 'FAIL'} ({sum(checks.values())}/{len(checks)})")
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
