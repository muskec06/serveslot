#!/usr/bin/env python3
"""Measures what observability costs serveslotd (faz-5/03).

Runs the same set of plugins twice for --seconds each:
  A. plain `serveslotd run` (status socket open, nobody asks);
  B. with `--metrics-file` and `serveslotd status --json` once a second.
Reports serveslotd's own CPU time (utime+stime from /proc) per second of
wall time in each run, the status query latency and the metrics file size.

Plugins: 5 tickers and 2 lossless src->sink pairs (64 B records, 100/s),
so there are topics with backlog to report.

Usage: python3 scripts/observe_overhead.py [--seconds 60] [--bin target/release]
       [--out results/<date>-<arch>-gozlem-yuku.json]
"""
import argparse
import json
import os
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WARM = 5


def write_slots(d, stage):
    slots, out = d / "slots", d / "out"
    out.mkdir(parents=True)
    os.chmod(out, 0o777)

    def slot(name, args, extra=""):
        (slots / name).mkdir(parents=True)
        shutil.copy(stage, slots / name / "serveslot-stage")
        (slots / name / "slot.toml").write_text(
            f'name = "{name}"\nversion = "1"\nexec = "serveslot-stage"\nargs = {json.dumps(args)}\n\n{extra}')

    for i in range(5):
        slot(f"ticker{i}", ["ticker", "1000"])
    for i in range(2):
        t = f'topic = "pair{i}"\nrecord_size = 64\n'
        slot(f"src{i}", ["src", "64", "10000", "--topic", f"pair{i}"], f"[[publish]]\n{t}lossless = true\n")
        slot(f"sink{i}", ["sink", "64", "1000", str(out / f"r{i}.json"), "--topic", f"pair{i}", "--repeat"],
             f'[needs]\nwrite = ["{out}"]\n\n[[subscribe]]\n{t}')
    return slots


def cpu_s(pid):
    f = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(f[11]) + int(f[12])) / os.sysconf("SC_CLK_TCK")


def one(sd, slots, state, seconds, observed, metrics):
    args = [sd, "run", str(slots), "--state-dir", str(state)]
    if observed:
        args += ["--metrics-file", str(metrics)]
    log = open(state.parent / f"serveslotd-{'B' if observed else 'A'}.log", "w")
    p = subprocess.Popen(args, stdout=log, stderr=log)
    lat = []
    try:
        time.sleep(WARM)
        c0, t0 = cpu_s(p.pid), time.monotonic()
        end = t0 + seconds
        while time.monotonic() < end:
            if observed:
                q0 = time.monotonic()
                r = subprocess.run([sd, "status", "--json", "--state-dir", str(state)],
                                   capture_output=True, text=True)
                lat.append((time.monotonic() - q0) * 1000)
                if r.returncode != 0:
                    sys.exit(f"status failed: {r.stderr}")
                last = r.stdout
            time.sleep(1)
        c1, t1 = cpu_s(p.pid), time.monotonic()
    finally:
        p.terminate()
        p.wait(20)
    res = {"cpu_s": round(c1 - c0, 3), "wall_s": round(t1 - t0, 1),
           "cpu_percent": round(100 * (c1 - c0) / (t1 - t0), 3)}
    if observed:
        snap = json.loads(last)
        res.update({
            "queries": len(lat),
            "query_ms_median": round(statistics.median(lat), 2),
            "query_ms_max": round(max(lat), 2),
            "metrics_bytes": metrics.stat().st_size,
            "plugins_running": sum(p["state"] == "running" for p in snap["plugins"]),
            "published": {t["name"]: t["published"] for t in snap["topics"]},
        })
    return res


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--seconds", type=int, default=60)
    ap.add_argument("--bin")
    ap.add_argument("--out")
    a = ap.parse_args()
    if a.bin:
        b = Path(a.bin)
    else:
        subprocess.run(["cargo", "build", "-q", "--release", "--locked", "-p", "serveslotd", "-p",
                        "serveslot-stage"], cwd=ROOT, check=True)
        b = ROOT / "target/release"
    sd, stage = str(b / "serveslotd"), b / "serveslot-stage"
    d = Path(tempfile.mkdtemp(prefix="serveslot-observe-"))
    os.chmod(d, 0o755)
    slots = write_slots(d, stage)
    a_res = one(sd, slots, d / "stateA", a.seconds, False, None)
    b_res = one(sd, slots, d / "stateB", a.seconds, True, d / "serveslot.prom")
    cpu = subprocess.run(["sh", "-c", "grep -m1 'model name' /proc/cpuinfo | cut -d: -f2"],
                         capture_output=True, text=True).stdout.strip() or None
    out = {"check": "observe-overhead", "date": time.strftime("%Y-%m-%d"),
           "machine": {"arch": platform.machine(), "kernel": platform.release(), "cpu": cpu,
                       "cpus": os.cpu_count()},
           "plugins": {"tickers": 5, "lossless_pairs": 2, "records_per_s_per_pair": 100},
           "seconds": a.seconds, "plain": a_res, "observed": b_res,
           "extra_cpu_percent": round(b_res["cpu_percent"] - a_res["cpu_percent"], 3)}
    text = json.dumps(out, indent=1)
    print(text)
    if a.out:
        Path(a.out).write_text(text + "\n")
    shutil.rmtree(d, ignore_errors=True)
    ok = b_res["plugins_running"] == 9 and all(v > 0 for v in b_res["published"].values())
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
