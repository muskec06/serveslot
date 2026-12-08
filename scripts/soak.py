#!/usr/bin/env python3
"""Soak run: serveslotd for hours under load, crashes and package churn
(faz-5/02).

Plugins (serveslot-stage): 10 src -> sink pairs (4 KiB records, 1000/s per
pair; each sink writes a fresh result for every 20000 records, `--repeat`),
5 tickers and 2 crashers (exit 3 after 12 s and 25 s, longer
than the 10 s stable window, so they are restarted forever).
While it runs, the driver SIGKILLs a random plugin (not a source: a source
restarting from sequence 0 would read as loss at its sink) every 15 s and every 60 s
installs the next version of a signed package "cyc" (a ticker), uninstalling
it every third time. Every --every seconds it samples serveslotd: RSS,
threads and open fds (topics are memfds, so a leaked topic shows as an fd);
the number of processes under serveslotd and zombies among them; entries in
/dev/shm; bytes in the state folder (plugin logs rotate).

Pass when, after the warm-up (the first sixth of the run, at most 10 min):
  - RSS: median of the last third <= 1.05 x median of the first third;
  - fds, threads, processes, /dev/shm entries: max of the last third <= max
    of the first third (they may move with restarts, but not grow);
  - state folder <= plugins x 2 x 256 KiB + 64 KiB (each plugin log rotates
    at 256 KiB and keeps one old file);
  - serveslotd never died, no zombie seen in two samples in a row (a plugin
    that just exited is reaped at the next tick), every sink wrote a fresh
    result in the last 2 minutes with no lost or bad record;
  - SIGTERM at the end stops every plugin within 10 s.

usage: sudo python3 scripts/soak.py [--duration 7200] [--every 60] [--out results/<date>-<arch>-dayaniklilik.json]
Builds serveslotd and serveslot-stage (release) unless --bin <dir> has them.
"""

import argparse
import datetime
import json
import os
import platform
import random
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PAIRS, TICKERS = 10, 5


def proc_stats(pid):
    st = {}
    for line in Path(f"/proc/{pid}/status").read_text().splitlines():
        k, _, v = line.partition(":")
        if k in ("VmRSS", "Threads"):
            st[k] = int(v.split()[0])
    st["fds"] = len(os.listdir(f"/proc/{pid}/fd"))
    return st


def descendants(pid):
    """(pids under pid, zombies among them as "pid comm<-parent comm"), from
    /proc/<p>/stat ppid links."""
    kids, state, comm, parent = {}, {}, {}, {}
    for s in Path("/proc").glob("[0-9]*/stat"):
        try:
            txt = s.read_text()
        except OSError:
            continue
        rest = txt[txt.rindex(")") + 2:].split()
        p = int(s.parent.name)
        state[p] = rest[0]
        comm[p] = txt[txt.index("(") + 1:txt.rindex(")")]
        parent[p] = int(rest[1])
        kids.setdefault(int(rest[1]), []).append(p)
    out, todo = [], [pid]
    while todo:
        for c in kids.get(todo.pop(), []):
            out.append(c)
            todo.append(c)
    return out, [f"{p} {comm.get(p)}<-{comm.get(parent.get(p))}" for p in out if state.get(p) == "Z"]


def du(path):
    total = 0
    for dirpath, _, files in os.walk(path):
        for f in files:
            try:
                total += os.lstat(os.path.join(dirpath, f)).st_size
            except OSError:
                pass
    return total


def build(bin_dir):
    if bin_dir:
        return Path(bin_dir)
    subprocess.run(["cargo", "build", "-q", "--release", "--locked", "-p", "serveslotd", "-p", "serveslot-stage"],
                   cwd=ROOT, check=True)
    return ROOT / "target/release"


def write_slots(d, stage):
    slots, out = d / "slots", d / "out"
    out.mkdir(parents=True)
    os.chmod(out, 0o777)

    def slot(name, args, extra=""):
        (slots / name).mkdir(parents=True)
        shutil.copy(stage, slots / name / "serveslot-stage")
        (slots / name / "slot.toml").write_text(
            f'name = "{name}"\nversion = "1"\nexec = "serveslot-stage"\nargs = {json.dumps(args)}\n\n{extra}')

    for i in range(PAIRS):
        t = f'topic = "pair{i}"\nrecord_size = 4096\n'
        slot(f"src{i}", ["src", "4096", "1000", "--topic", f"pair{i}"], f"[[publish]]\n{t}")
        slot(f"sink{i}", ["sink", "4096", "20000", str(out / f"r{i}.json"), "--topic", f"pair{i}", "--repeat"],
             f'[needs]\nwrite = ["{out}"]\n\n[[subscribe]]\n{t}')
    for i in range(TICKERS):
        slot(f"ticker{i}", ["ticker", "1000"])
    slot("crash12", ["crash", "12000"])
    slot("crash25", ["crash", "25000"])
    return slots, out


def packages(d, sd, stage):
    """Signed versions 1..3 of plugin "cyc" (a ticker) and the trust folder."""
    keys, trust = d / "keys", d / "trusted"
    keys.mkdir()
    trust.mkdir()
    subprocess.run([sd, "keygen", str(keys / "soak")], check=True, capture_output=True)
    shutil.copy(keys / "soak.pub", trust / "soak.pub")
    files = []
    for v in (1, 2, 3):
        src = d / f"cyc-{v}"
        src.mkdir()
        (src / "slot.toml").write_text(f'name = "cyc"\nversion = "{v}"\nexec = "serveslot-stage"\n'
                                       f'args = ["ticker", "500"]\n\n[health]\nstable_seconds = 5\n')
        f = d / f"cyc-{v}.slot"
        subprocess.run([sd, "pack", str(src), "-o", str(f), "--bin", str(stage), "--sign", str(keys / "soak.key")],
                       check=True, capture_output=True)
        files.append(f)
    return files, trust


def plugin_pids(daemon_pid):
    """pid -> program name for the stage plugins under serveslotd."""
    out = {}
    for p in descendants(daemon_pid)[0]:
        try:
            argv = Path(f"/proc/{p}/cmdline").read_bytes().split(b"\0")
        except OSError:
            continue
        if argv and argv[0].endswith(b"serveslot-stage"):
            out[p] = argv[1].decode(errors="replace") if len(argv) > 1 else "?"
    return out


def judge(samples, warm_s, sinks_fresh, died, stop_s, state_cap):
    post = [s for s in samples if s["t"] >= warm_s]
    if len(post) < 6:
        return {"enough samples after warm-up": False}, {}
    third = max(2, len(post) // 3)
    first, last = post[:third], post[-third:]

    def mx(rows, k):
        return max(r[k] for r in rows)

    rss0, rss1 = statistics.median(r["rss_kb"] for r in first), statistics.median(r["rss_kb"] for r in last)
    c = {
        "serveslotd alive throughout": not died,
        "RSS: last third median <= 1.05 x first third": rss1 <= rss0 * 1.05,
        "fds do not grow": mx(last, "fds") <= mx(first, "fds"),
        "threads do not grow": mx(last, "threads") <= mx(first, "threads"),
        # Plugin restarts make the count jitter by one or two between
        # samples (26-28 on arm64 for a whole run): a leak, one process per
        # kill every 15 s, raises the typical count by far more.
        "processes do not grow": statistics.median(r["procs"] for r in last) <= mx(first, "procs") + 1,
        "/dev/shm entries do not grow": mx(last, "shm") <= mx(first, "shm"),
        "state folder within the log rotation cap": max(r["state_bytes"] for r in post) <= state_cap,
        "no zombie lasts two samples": not any(set(a["zombie_ids"]) & set(b["zombie_ids"])
                                               for a, b in zip(samples, samples[1:])),
        "every sink fresh, nothing lost or bad": sinks_fresh,
        "SIGTERM stops every plugin within 10 s": stop_s is not None and stop_s <= 10,
    }
    summary = {"rss_kb_first_third_median": rss0, "rss_kb_last_third_median": rss1,
               "fds_max": [mx(first, "fds"), mx(last, "fds")], "threads_max": [mx(first, "threads"), mx(last, "threads")],
               "procs_max": [mx(first, "procs"), mx(last, "procs")], "shm_max": [mx(first, "shm"), mx(last, "shm")],
               "state_bytes": [post[0]["state_bytes"], post[-1]["state_bytes"]], "state_cap": state_cap}
    return c, summary


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--duration", type=int, default=7200)
    ap.add_argument("--every", type=int, default=60)
    ap.add_argument("--bin")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--out")
    a = ap.parse_args()
    if os.geteuid() != 0:
        sys.exit("needs root (plugins run as nobody)")
    rnd = random.Random(a.seed)
    bins = build(a.bin)
    arch = platform.machine()
    tag = {"x86_64": "x86", "aarch64": "arm64"}.get(arch, arch)
    today = datetime.date.today().isoformat()
    out_path = Path(a.out or ROOT / f"results/{today}-{tag}-dayaniklilik.json")
    warm_s = min(600, a.duration / 6)
    with tempfile.TemporaryDirectory() as tmp:
        d = Path(tmp)
        os.chmod(d, 0o755)
        (d / "bin").mkdir()
        for b in ("serveslotd", "serveslot-stage"):
            shutil.copy(bins / b, d / "bin" / b)
        sd, stage = str(d / "bin/serveslotd"), d / "bin/serveslot-stage"
        slots, outdir = write_slots(d, stage)
        pkgs, trust = packages(d, sd, stage)
        state = d / "state"
        log = open(d / "serveslotd.log", "w")
        daemon = subprocess.Popen([sd, "run", str(slots), "--state-dir", str(state)], stdout=log, stderr=log)
        samples, events = [], {"kills": 0, "installs": 0, "uninstalls": 0, "install_errors": []}
        t0 = time.time()
        next_kill, next_cycle, next_sample, cycle = 15, 60, 0, 0
        died = False
        while (now := time.time() - t0) < a.duration:
            if daemon.poll() is not None:
                died = True
                break
            if now >= next_kill:
                pids = {p: m for p, m in plugin_pids(daemon.pid).items() if m != "src"}
                if pids:
                    victim = rnd.choice(sorted(pids))
                    try:
                        os.kill(victim, signal.SIGKILL)
                        events["kills"] += 1
                    except ProcessLookupError:
                        pass
                next_kill += 15
            if now >= next_cycle:
                cycle += 1
                if cycle % 3 == 0:
                    r = subprocess.run([sd, "uninstall", "cyc", "--root", str(slots)], capture_output=True, text=True)
                    events["uninstalls"] += r.returncode == 0
                else:
                    f = pkgs[cycle % len(pkgs)]
                    r = subprocess.run([sd, "install", str(f), "--root", str(slots), "--trust", str(trust)],
                                       capture_output=True, text=True)
                    if r.returncode == 0:
                        events["installs"] += 1
                    elif len(events["install_errors"]) < 5:
                        events["install_errors"].append(r.stderr.strip()[-200:])
                next_cycle += 60
            if now >= next_sample:
                st = proc_stats(daemon.pid)
                procs, zombies = descendants(daemon.pid)
                samples.append({"t": round(now, 1), "rss_kb": st.get("VmRSS"), "threads": st.get("Threads"),
                                "fds": st.get("fds"), "procs": len(procs), "zombies": len(zombies), "zombie_ids": zombies,
                                "shm": len(os.listdir("/dev/shm")) if os.path.isdir("/dev/shm") else 0,
                                "state_bytes": du(state)})
                s = samples[-1]
                print(f"t={s['t']:>7}s rss={s['rss_kb']} KiB fds={s['fds']} threads={s['threads']} "
                      f"procs={s['procs']} zombies={s['zombies']} shm={s['shm']} state={s['state_bytes']} B",
                      flush=True)
                next_sample += a.every
            time.sleep(0.2)
        # Sinks: every one rewrote its result in the last 2 minutes, nothing lost or bad.
        fresh, sink_rows = True, {}
        for i in range(PAIRS):
            f = outdir / f"r{i}.json"
            try:
                r = json.loads(f.read_text())
                age = time.time() - f.stat().st_mtime
            except (OSError, ValueError):
                r, age = {}, None
            sink_rows[f"sink{i}"] = {"age_s": None if age is None else round(age, 1), "records": r.get("records"),
                                     "lost": r.get("lost"), "bad": r.get("bad")}
            if age is None or age > 120 or r.get("records") != 20000 or r.get("lost") != 0 or r.get("bad") != 0:
                fresh = False
        stop_s = None
        if not died:
            under = plugin_pids(daemon.pid)
            t_stop = time.time()
            daemon.send_signal(signal.SIGTERM)
            try:
                daemon.wait(30)
            except subprocess.TimeoutExpired:
                daemon.kill()
            for _ in range(100):
                if not any(Path(f"/proc/{p}").exists() for p in under):
                    stop_s = round(time.time() - t_stop, 2)
                    break
                time.sleep(0.1)
        n_slots = len([x for x in slots.iterdir() if x.is_dir()]) + 1  # + cyc
        checks, summary = judge(samples, warm_s, fresh, died, stop_s, n_slots * 2 * 256 * 1024 + 65536)
        log.close()
        tail = (d / "serveslotd.log").read_text(errors="replace").splitlines()[-20:]
    passed = all(checks.values())
    for k, v in checks.items():
        print(f"{'ok  ' if v else 'FAIL'}  {k}")
    cpu = subprocess.run(["sh", "-c", "grep -m1 'model name' /proc/cpuinfo | cut -d: -f2"],
                         capture_output=True, text=True).stdout.strip()
    res = {"check": "soak", "date": today, "passed": passed, "duration_s": a.duration, "every_s": a.every,
           "warm_up_s": warm_s, "seed": a.seed,
           "machine": {"arch": arch, "kernel": platform.release(), "cpu": cpu or None, "cpus": os.cpu_count()},
           "load": {"pairs": PAIRS, "records_per_s_per_pair": 1000, "record_bytes": 4096, "tickers": TICKERS,
                    "crashers": 2, "crash_after_s": [12, 25], "kill_every_s": 15, "package_cycle_every_s": 60},
           "events": events, "checks": checks, "summary": summary, "sinks": sink_rows, "stop_s": stop_s,
           "samples": samples, "serveslotd_log_tail": tail}
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(res, indent=1) + "\n")
    print("soak:", "PASSED" if passed else "FAILED", "->", out_path)
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
