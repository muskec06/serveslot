#!/usr/bin/env python3
"""Large records through serveslotd vs a Unix socket (faz-1/02, 03).

The same static serveslot-stage binaries move 1 MiB and 4 MiB records at a
fixed rate from a source to a sink: as plugins under `serveslotd run`
(manifest topic with capacity 8: the shared-memory ring, Edgeslot E-1),
lossy and lossless (Edgeslot E-2: the source waits for the sink, which reads
records in place), and as two plain processes over a Unix stream socket. Measured over 5 s after a
1 s warm-up: CPU of both processes (from /proc), records lost (the ring is
lossy without credit; a socket blocks instead), latency p50/p99 (sink).

usage: python3 scripts/large_records.py [--out results/<date>-x86-buyuk-kayit.json]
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

sys.path.insert(0, str(Path(__file__).resolve().parent))
import docker_compare as dc  # noqa: E402  (build())

TICK = os.sysconf("SC_CLK_TCK")
SIZES = [1 << 20, 4 << 20]
RATES = [100, 400, 0]  # records/s; 0 = as fast as the slower side allows
SECS = 5


def cpu_ticks(pid):
    f = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return int(f[11]) + int(f[12])


def pids(pattern):
    r = subprocess.run(["pgrep", "-f", pattern], capture_output=True, text=True)
    return [int(p) for p in r.stdout.split()]


def measure(d, size, rate, n, stage):
    """Waits for both stage processes, samples their CPU, waits for the result."""
    src_pat, sink_pat = f"{stage} src {size}", f"{stage} sink {size}"
    end = time.time() + 20
    while time.time() < end and not (pids(src_pat) and pids(sink_pat)):
        time.sleep(0.05)
    ps = pids(src_pat) + pids(sink_pat)
    time.sleep(1)
    c0, t0 = sum(cpu_ticks(p) for p in ps), time.time()
    time.sleep(SECS)
    c1, t1 = sum(cpu_ticks(p) for p in ps), time.time()
    res = d / "out/r.json"
    end = time.time() + 60
    while not res.exists() and time.time() < end:
        time.sleep(0.1)
    r = json.loads(res.read_text()) if res.exists() else {}
    span = (r.get("last_unix_ms", 0) - r.get("first_unix_ms", 0)) / 1e3
    thr = (n - 1) / span if span > 0 else 0
    per_s = rate or thr
    return {"cpu_percent": round((c1 - c0) / TICK / (t1 - t0) * 100, 1),
            "cpu_ms_per_record": round((c1 - c0) / TICK / ((t1 - t0) * per_s) * 1e3, 3) if per_s else None,
            "records_per_s": round(thr, 1), "mb_per_s": round(thr * size / 1e6, 1),
            "lost": r.get("lost"), "bad": r.get("bad"), "p50_us": r.get("p50_us"), "p99_us": r.get("p99_us")}


def run_serveslot(bins, size, rate, n, lossless=False, copy=False):
    with tempfile.TemporaryDirectory() as t:
        d = Path(t)
        os.chmod(d, 0o755)
        stage = d / "serveslot-stage"
        shutil.copy(bins / "serveslot-stage", stage)
        (d / "out").mkdir()
        os.chmod(d / "out", 0o777)
        for name, args, topic in (
            ("src", ["src", str(size), str(1_000_000 // rate if rate else 0), "--topic", "big"],
             f'[[publish]]\ntopic = "big"\nrecord_size = {size}\ncapacity = 8\n'
             + ("lossless = true\n" if lossless else "")),
            ("sink", ["sink", str(size), str(n), str(d / "out/r.json"), "--topic", "big"] + (["--copy"] if copy else []),
             f'[needs]\nwrite = ["{d / "out"}"]\n\n[[subscribe]]\ntopic = "big"\nrecord_size = {size}\n')):
            (d / "slots" / name).mkdir(parents=True)
            (d / "slots" / name / "slot.toml").write_text(
                f'name = "{name}"\nversion = "1"\nexec = "{stage}"\nargs = {json.dumps(args)}\n\n{topic}')
        env = {k: v for k, v in os.environ.items() if k not in ("NOTIFY_SOCKET", "JOURNAL_STREAM")}
        daemon = subprocess.Popen([str(bins / "serveslotd"), "run", str(d / "slots"), "--state-dir",
                                   str(d / "state")], stderr=subprocess.DEVNULL, env=env)
        try:
            return measure(d, size, rate, n, stage)
        finally:
            daemon.terminate()
            daemon.wait(timeout=30)


def run_socket(bins, size, rate, n):
    with tempfile.TemporaryDirectory() as t:
        d = Path(t)
        stage = d / "serveslot-stage"
        shutil.copy(bins / "serveslot-stage", stage)
        (d / "out").mkdir()
        sock = str(d / "s.sock")
        sink = subprocess.Popen([str(stage), "sink", str(size), str(n), str(d / "out/r.json"), "--socket", sock])
        src = subprocess.Popen([str(stage), "src", str(size), str(1_000_000 // rate if rate else 0), "--socket", sock])
        try:
            return measure(d, size, rate, n, stage)
        finally:
            for p in (src, sink):
                p.kill()
                p.wait()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out")
    a = ap.parse_args()
    bins = dc.build()
    rows = []
    for size in SIZES:
        for rate in RATES:
            n = rate * (SECS + 3) if rate else (20000 if size <= 1 << 20 else 6000)
            for mode, fn in (("serveslotd-ring", run_serveslot),
                             ("serveslotd-lossless", lambda *x: run_serveslot(*x, lossless=True)),
                             ("serveslotd-lossless-copy", lambda *x: run_serveslot(*x, lossless=True, copy=True)),
                             ("unix-socket", run_socket)):
                if rate == 0 and mode == "serveslotd-ring":
                    continue  # a lossy ring at full speed measures loss, not transfer
                r = fn(bins, size, rate, n)
                r.update(mode=mode, size=size, rate=rate)
                rows.append(r)
                print(f"{mode:<25} {size >> 20} MiB {rate or 'max':>4}/s  {r['mb_per_s']:>7} MB/s  cpu {r['cpu_percent']:>6}%  "
                      f"{r['cpu_ms_per_record']} ms/rec  lost {r['lost']}  bad {r['bad']}  "
                      f"p50 {r['p50_us']} us  p99 {r['p99_us']} us", flush=True)
    out = {"bench": "large-records", "machine": {"arch": platform.machine(), "kernel": platform.release(),
                                                 "cpus": os.cpu_count()},
           "workload": f"serveslot-stage src -> sink, fixed rate, {SECS} s CPU window after 1 s; the source fills every byte, the sink reads every byte (latency taken after the read pass)",
           "settings": "serveslotd-ring: plugins under serveslotd (default sandbox; as root the plugins run as nobody), topic capacity 8, lossy ring, the source writes in place (send_with), the sink copies each record out; serveslotd-lossless: the same with lossless = true, the sink reads in place (recv_with, zero copy); serveslotd-lossless-copy: lossless, the sink copies each record out first (--copy); unix-socket: the same binaries as plain processes over a Unix stream socket",
           "rows": rows}
    if a.out:
        Path(a.out).write_text(json.dumps(out, indent=1) + "\n")
        print(f"wrote {a.out}")


if __name__ == "__main__":
    main()
