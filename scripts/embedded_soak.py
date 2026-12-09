#!/usr/bin/env python3
"""Embedded soak (faz-6/03b): runs serveslot-demo-soak (an application that
embeds a Host, publishes to relay plugins, kills one every 15 s and
installs/removes a signed package every 60 s) and samples it from outside:
RSS, fds, threads, plugin processes, zombies, /dev/shm entries. Judges the
same way as soak.py (last third against first third after warm-up), plus
what the application saw: both streams flowing at the end, every package
cycle working, no plugin left after the application stops.

At one package cycle a minute RSS is still warming up after hours (ring
pages touched for the first time, allocator), so the soak only bounds the
growth (+1 MB); leaks are judged by --churn (D-073): no kills, a package
cycle every 20 ms (thousands of cycles, days of soak), RSS must level off:
from the second quarter's median to the last quarter's it may grow at most
0.05 KB per package cycle (72 KB a day at one cycle a minute).

  python3 scripts/embedded_soak.py [--bin target/release] [--duration 1800]
                                   [--every 29] [--churn] [--out result.json]
"""

import argparse
import datetime
import json
import os
import platform
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from soak import descendants, proc_stats  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent


def judge(samples, warm_s, report, leftover):
    post = [s for s in samples if s["t"] >= warm_s]
    if len(post) < 6 or report is None:
        return {"enough samples after warm-up and a final report": False}, {}
    third = max(2, len(post) // 3)
    first, last = post[:third], post[-third:]

    def mx(rows, k):
        return max(r[k] for r in rows)

    rss0, rss1 = statistics.median(r["rss_kb"] for r in first), statistics.median(r["rss_kb"] for r in last)
    streams = report["streams"].values()
    expected_cycles = max(1, (report["seconds"] - 30) // 60 + 1)
    c = {
        "RSS: last third median <= first third + 1 MB": rss1 <= rss0 + 1024,
        # Medians: a package cycle adds a plugin and a kill removes one for a
        # moment, so peaks and floors depend on when a sample falls; a leak
        # lifts the median.
        "fds do not grow (median)": statistics.median(r["fds"] for r in last)
        <= statistics.median(r["fds"] for r in first) + 2,
        "threads do not grow (median)": statistics.median(r["threads"] for r in last)
        <= statistics.median(r["threads"] for r in first),
        # Restarts jitter the count by one (see soak.py).
        "plugin processes do not grow": statistics.median(r["procs"] for r in last) <= mx(first, "procs") + 1,
        "/dev/shm entries do not grow": mx(last, "shm") <= mx(first, "shm"),
        "no zombie lasts two samples": not any(set(a["zombie_ids"]) & set(b["zombie_ids"])
                                               for a, b in zip(samples, samples[1:])),
        "both streams flowing at the end (last record < 2 s ago)": all(s["last_s_ago"] < 2 for s in streams),
        # A kill can race a plugin that is exiting by itself (the `b` relay
        # crashes on purpose): a few misses are that, many would mean stale status.
        "kills hit a running plugin (misses <= 5%)": report["kills"] > 0
        and report["kill_misses"] <= max(1, report["kills"] // 20),
        "no plugin left failed": not report["failed"],
        "every package install/use/remove cycle worked":
            report["package_cycles"] >= expected_cycles and not report["package_errors"],
        "Host::stop within 10 s": report["stop_s"] <= 10,
        "no plugin process left after the application exits": not leftover,
    }
    summary = {"rss_kb_first_third_median": rss0, "rss_kb_last_third_median": rss1,
               "fds_max": [mx(first, "fds"), mx(last, "fds")], "threads_max": [mx(first, "threads"), mx(last, "threads")],
               "procs_max": [mx(first, "procs"), mx(last, "procs")], "shm_max": [mx(first, "shm"), mx(last, "shm")]}
    return c, summary


CHURN_MIN_CYCLES = 5000
CHURN_KB_PER_CYCLE = 0.05


def judge_churn(samples, report, leftover):
    """Package churn: RSS levels off (second against last quarter)."""
    if len(samples) < 8 or report is None:
        return {"enough samples and a final report": False}, {}
    q = len(samples) // 4
    second, last = samples[q:2 * q], samples[-q:]

    def mx(rows, k):
        return max(r[k] for r in rows)

    def mn(rows, k):
        return min(r[k] for r in rows)

    rss0, rss1 = statistics.median(r["rss_kb"] for r in second), statistics.median(r["rss_kb"] for r in last)
    span_s = statistics.mean(r["t"] for r in last) - statistics.mean(r["t"] for r in second)
    cycles = report["package_cycles"] * span_s / max(1, report["seconds"])
    allowed = CHURN_KB_PER_CYCLE * cycles
    c = {
        f"at least {CHURN_MIN_CYCLES} package cycles": report["package_cycles"] >= CHURN_MIN_CYCLES,
        "every package install/use/remove cycle worked": not report["package_errors"],
        f"RSS levels off: second to last quarter <= {CHURN_KB_PER_CYCLE} KB per package cycle": rss1 - rss0 <= allowed,
        # Each sample lands inside some install/remove cycle (files open for
        # a moment): a leak raises the floor, so compare the lowest counts.
        "fds do not grow (floor)": mn(last, "fds") <= mn(second, "fds") + 2,
        "threads do not grow": mx(last, "threads") <= mx(second, "threads"),
        "/dev/shm entries do not grow": mx(last, "shm") <= mx(second, "shm"),
        "both streams flowing at the end (last record < 2 s ago)":
            all(s["last_s_ago"] < 2 for s in report["streams"].values()),
        "no plugin left failed": not report["failed"],
        "no plugin process left after the application exits": not leftover,
    }
    summary = {"rss_kb_second_quarter_median": rss0, "rss_kb_last_quarter_median": rss1,
               "rss_kb_first": samples[0]["rss_kb"], "rss_kb_max": mx(samples, "rss_kb"),
               "fds_floor": [mn(second, "fds"), mn(last, "fds")],
               "package_cycles": report["package_cycles"], "cycles_between_quarters": round(cycles),
               "rss_kb_allowed_growth": round(allowed)}
    return c, summary


def leftovers(work):
    """Processes still running a binary from the work folder or the relay."""
    out = []
    for p in Path("/proc").glob("[0-9]*"):
        try:
            cmd = (p / "cmdline").read_bytes().replace(b"\0", b" ").decode(errors="replace")
        except OSError:
            continue
        if "serveslot-demo-relay" in cmd or str(work) in cmd:
            out.append(f"{p.name} {cmd.strip()}")
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin")
    ap.add_argument("--duration", type=int, default=1800)
    # Not a multiple of the 15 s kill period: samples would all fall on a
    # kill (one plugin restarting) for minutes and skew every third.
    ap.add_argument("--every", type=int, default=29)
    ap.add_argument("--churn", action="store_true", help="leak check: package cycle every 20 ms, no kills")
    ap.add_argument("--out")
    a = ap.parse_args()
    env = dict(os.environ)
    if a.churn:
        env.update(SERVESLOT_SOAK_KILL_MS="0", SERVESLOT_SOAK_PACKAGE_MS="20")
    if a.bin:
        bins = Path(a.bin)
    else:
        subprocess.run(["cargo", "build", "-q", "--release", "--locked", "-p", "serveslot", "--bins"],
                       cwd=ROOT, check=True)
        bins = ROOT / "target/release"
    warm_s = min(120, a.duration // 5)
    with tempfile.TemporaryDirectory(prefix="serveslot-esoak-") as work:
        errf = open(Path(work) / "app.err", "w+")
        app = subprocess.Popen([str(bins / "serveslot-demo-soak"), work, str(a.duration)],
                               stdout=subprocess.PIPE, stderr=errf, text=True, env=env)
        ready = app.stdout.readline()
        if not ready.startswith("{\"ready\""):
            app.kill()
            errf.seek(0)
            sys.exit(f"application did not start: {ready!r} {errf.read()[-2000:]}")
        t0, samples = time.monotonic(), []
        while app.poll() is None:
            now = time.monotonic() - t0
            try:
                st = proc_stats(app.pid)
                procs, zombies = descendants(app.pid)
            except OSError:
                break
            samples.append({"t": round(now, 1), "rss_kb": st.get("VmRSS"), "threads": st.get("Threads"),
                            "fds": st.get("fds"), "procs": len(procs), "zombies": len(zombies), "zombie_ids": zombies,
                            "shm": len(os.listdir("/dev/shm")) if os.path.isdir("/dev/shm") else 0})
            print(f"[{now:7.0f}s] rss {st.get('VmRSS')} KB, fds {st.get('fds')}, threads {st.get('Threads')}, "
                  f"plugins {len(procs)}", flush=True)
            deadline = time.monotonic() + a.every
            while app.poll() is None and time.monotonic() < deadline:
                time.sleep(0.5)
        out, _ = app.communicate(timeout=60)
        errf.seek(0)
        err = errf.read()
        errf.close()
        report = None
        for line in out.splitlines():
            if line.startswith("{\"seconds\""):
                report = json.loads(line)
        time.sleep(1)
        left = leftovers(work)
        if a.churn:
            checks, summary = judge_churn(samples, report, left)
        else:
            checks, summary = judge(samples, warm_s, report, left)
        checks["application exited 0"] = app.returncode == 0
    passed = all(checks.values())
    cpu = next((l.split(":", 1)[1].strip() for l in Path("/proc/cpuinfo").read_text().splitlines()
                if l.lower().startswith(("model name", "cpu model"))), None)
    load = {"streams": 2, "records_per_s_per_stream": 1000, "record_bytes": 64, "kill_every_s": 15,
            "package_cycle_every_s": 60, "self_crash_after_records": 30000}
    if a.churn:
        load.update(kill_every_s=None, package_cycle_every_s=0.02)
    res = {"check": "embedded-churn" if a.churn else "embedded-soak", "date": datetime.date.today().isoformat(), "passed": passed,
           "duration_s": a.duration, "every_s": a.every, "warm_up_s": warm_s, "user": os.getuid(),
           "machine": {"arch": platform.machine(), "kernel": platform.release(), "cpu": cpu, "cpus": os.cpu_count()},
           "load": load,
           "checks": checks, "summary": summary, "report": report, "leftover_processes": left,
           "samples": samples, "stderr_tail": err[-2000:]}
    for k, v in checks.items():
        print(f"  {'ok  ' if v else 'FAIL'}  {k}")
    if a.out:
        Path(a.out).write_text(json.dumps(res, indent=1) + "\n")
    print(f"embedded {'churn' if a.churn else 'soak'}: {'PASS' if passed else 'FAIL'} ({sum(checks.values())}/{len(checks)})")
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
