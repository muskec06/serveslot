#!/usr/bin/env python3
"""serveslotd with 100 plugins, then a long run (faz-0/04b).

Plugins (serveslot-stage, static): 45 src -> sink pairs on their own topics
(4 KiB records, 100/s each), 9 tickers (a log line every second) and one
crasher that exits with code 3 every 11 s (longer than the 10 s "stable"
window, so it is restarted forever). serveslotd runs as root (plugins as
nobody, default sandbox) with NOTIFY_SOCKET pointed at this script, so the
start is timed up to READY=1 as systemd would see it.

Measured: start -> READY; memory of serveslotd alone and of the whole tree;
per-plugin overhead; threads and fds of serveslotd; crasher restarts while
the other plugins keep restarts == 0; over the long run, samples every
--every seconds and the slope (per hour) of serveslotd RSS, tree RSS, fds.

usage: sudo python3 scripts/load_test.py [--plugins 100] [--duration 3600]
       [--every 30] [--out results/<date>-x86-sunucu-yuk.json]
"""

import argparse
import json
import os
import platform
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import docker_compare as dc  # noqa: E402  (build, tree, memory)


def proc_stats(pid):
    st = {}
    try:
        for line in Path(f"/proc/{pid}/status").read_text().splitlines():
            k, _, v = line.partition(":")
            if k in ("VmRSS", "Threads"):
                st[k] = int(v.split()[0])
        st["fds"] = len(os.listdir(f"/proc/{pid}/fd"))
    except OSError:
        pass
    return st


def slope_per_hour(xs, ys):
    n = len(xs)
    if n < 2:
        return 0.0
    mx, my = sum(xs) / n, sum(ys) / n
    den = sum((x - mx) ** 2 for x in xs)
    return 0.0 if den == 0 else sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / den * 3600


def write_slots(d, stage, plugins):
    slots = d / "slots"
    out = d / "out"
    out.mkdir(parents=True)
    os.chmod(out, 0o777)
    names = []

    def slot(name, args, extra=""):
        (slots / name).mkdir(parents=True)
        (slots / name / "slot.toml").write_text(
            f'name = "{name}"\nversion = "1"\nexec = "{stage}"\nargs = {json.dumps(args)}\n\n{extra}')
        names.append(name)

    pairs = max(1, round((plugins - 1) * 0.4545))  # 100 plugins -> 45 pairs, 9 tickers
    tickers = plugins - 1 - 2 * pairs
    for i in range(pairs):
        t = f'topic = "pair{i}"\nrecord_size = 4096\n'
        slot(f"src{i}", ["src", "4096", "10000", "--topic", f"pair{i}"], f"[[publish]]\n{t}")
        slot(f"sink{i}", ["sink", "4096", "1000", str(out / f"r{i}.json"), "--topic", f"pair{i}"],
             f'[needs]\nwrite = ["{out}"]\n\n[[subscribe]]\n{t}')
    for i in range(tickers):
        slot(f"ticker{i}", ["ticker", "1000"])
    slot("crasher", ["crash", "11000"])
    return slots, names, {"pairs": pairs, "tickers": tickers, "crashers": 1}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--plugins", type=int, default=100)
    ap.add_argument("--duration", type=int, default=3600)
    ap.add_argument("--every", type=int, default=30)
    ap.add_argument("--out")
    a = ap.parse_args()
    if os.geteuid() != 0:
        sys.exit("needs root")
    bins = dc.build()
    with tempfile.TemporaryDirectory() as tmp:
        d = Path(tmp)
        os.chmod(d, 0o755)
        (d / "bin").mkdir()
        for b in ("serveslotd", "serveslot-stage"):
            shutil.copy(bins / b, d / "bin" / b)
        slots, names, mix = write_slots(d, d / "bin/serveslot-stage", a.plugins)
        nsock = d / "notify.sock"
        rx = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
        rx.bind(str(nsock))
        env = dict(os.environ, NOTIFY_SOCKET=str(nsock))
        env.pop("JOURNAL_STREAM", None)
        log = open(d / "serveslotd.log", "w+")
        t0 = time.time()
        daemon = subprocess.Popen(
            [str(d / "bin/serveslotd"), "run", str(slots), "--state-dir", str(d / "state")],
            stderr=log, env=env)
        rx.settimeout(120)
        ready_ms = None
        while ready_ms is None:
            msg = rx.recv(4096).decode()
            if "READY=1" in msg:
                ready_ms = round((time.time() - t0) * 1000, 1)
        # Wait until every plugin is running (STATUS=N/N plugins running).
        all_running_ms = None
        end = time.time() + 60
        rx.settimeout(1)
        while time.time() < end and all_running_ms is None:
            try:
                msg = rx.recv(4096).decode()
            except socket.timeout:
                continue
            if f"STATUS={a.plugins}/{a.plugins} plugins running" in msg:
                all_running_ms = round((time.time() - t0) * 1000, 1)
        # Keep draining notifications in the background.
        stop = threading.Event()

        def drain():
            while not stop.is_set():
                try:
                    rx.recv(4096)
                except OSError:
                    pass
        threading.Thread(target=drain, daemon=True).start()
        time.sleep(5)
        tree = dc.tree([daemon.pid])
        mem = dc.memory(tree)
        own = proc_stats(daemon.pid)
        start = {
            "start_to_ready_ms": ready_ms,
            "start_to_all_running_ms": all_running_ms,
            "processes": len(tree),
            "tree_rss_kb": mem["rss_kb"],
            "tree_pss_kb": mem["pss_kb"],
            "serveslotd_rss_kb": own.get("VmRSS"),
            "serveslotd_threads": own.get("Threads"),
            "serveslotd_fds": own.get("fds"),
            "plugin_rss_kb_avg": round((mem["rss_kb"] - own.get("VmRSS", 0)) / max(1, len(tree) - 1), 1),
        }
        print("start:", json.dumps(start))
        samples = []
        t_start = time.time()
        while time.time() - t_start < a.duration:
            if daemon.poll() is not None:
                break
            tr = dc.tree([daemon.pid])
            m = dc.memory(tr)
            s = proc_stats(daemon.pid)
            samples.append({"t_s": round(time.time() - t_start, 1), "serveslotd_rss_kb": s.get("VmRSS"),
                            "serveslotd_fds": s.get("fds"), "serveslotd_threads": s.get("Threads"),
                            "tree_rss_kb": m["rss_kb"], "tree_pss_kb": m["pss_kb"], "processes": len(tr)})
            time.sleep(min(a.every, max(0, a.duration - (time.time() - t_start))))
        alive = daemon.poll() is None
        daemon.terminate()
        daemon.wait(timeout=60)
        stop.set()
        log.seek(0)
        lines = log.read().splitlines()
        # "name State (restarts N)": highest restart count seen per plugin.
        restarts = {}
        for line in lines:
            if "(restarts " in line and line.startswith("serveslotd: "):
                name = line.split()[1]
                n = int(line.rsplit("(restarts ", 1)[1].rstrip(")"))
                restarts[name] = max(restarts.get(name, 0), n)
        others = {k: v for k, v in restarts.items() if k != "crasher" and v > 0}
        xs = [s["t_s"] for s in samples]
        long_run = {
            "duration_s": round(time.time() - t_start, 1),
            "daemon_alive_at_end": alive,
            "samples": len(samples),
            "slope_per_hour": {k: round(slope_per_hour(xs, [s[k] for s in samples]), 1)
                               for k in ("serveslotd_rss_kb", "serveslotd_fds", "tree_rss_kb", "serveslotd_threads")},
            "first": samples[0] if samples else None,
            "last": samples[-1] if samples else None,
            "crasher_restarts": restarts.get("crasher", 0),
            "other_plugins_with_restarts": others,
        }
        print("long run:", json.dumps({k: v for k, v in long_run.items() if k not in ("first", "last")}))
        sinks = [json.loads(p.read_text()) for p in sorted((d / "out").glob("r*.json"))]
        out = {
            "bench": "server-load",
            "machine": {"arch": platform.machine(), "kernel": platform.release(), "cpus": os.cpu_count(),
                        "cgroup": "v2" if Path("/sys/fs/cgroup/cgroup.controllers").exists() else "v1"},
            "plugins": a.plugins, "mix": mix,
            "workload": "pairs: 4 KiB records 100/s per pair over the bus; tickers: 1 line/s; crasher: exits 3 every 11 s",
            "settings": "serveslotd as root, plugins as nobody, default sandbox; NOTIFY_SOCKET = this script; no journald",
            "start": start, "long_run": long_run,
            "sinks_with_result": len(sinks),
            "sink_lost_total": sum(s.get("lost", 0) for s in sinks),
            "samples": samples,
        }
        if a.out:
            Path(a.out).write_text(json.dumps(out, indent=1) + "\n")
            print(f"wrote {a.out}")


if __name__ == "__main__":
    main()
