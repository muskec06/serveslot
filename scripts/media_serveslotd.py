#!/usr/bin/env python3
"""Media pipeline under serveslotd vs the direct ring (faz-1/07b).

The same three stages as `serveslot-bench pipeline` (1080p RGB frames:
source -> gain filter -> histogram summary) run once as plugins under
`serveslotd run`, linked by manifest topics (capacity 8, lossless = true:
the producer waits, the consumer reads in place), and once through
`serveslot-bench pipeline` itself (memfds handed to child processes) for
Unix stream sockets, the SDK ring with copy-out and the SDK lossless ring.
Same binaries, same machine, back to back.

serveslotd mode: CPU of the three plugin processes (/proc on Linux, `ps`
on macOS, Get-Process on Windows) over a 3 s window after 2 s warm-up; fps and latency from the sink (it skips the
first frames, then summarises a fixed number). Direct mode: the pipeline
command's own numbers (getrusage over the whole run).

usage: python3 scripts/media_serveslotd.py [--reps 3] [--out results/<date>-x86-medya-serveslotd.json]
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
DARWIN = sys.platform == "darwin"
WIN = sys.platform == "win32"
EXE = ".exe" if WIN else ""
if not WIN:
    sys.path.insert(0, str(ROOT / "scripts"))
    import docker_compare as dc  # noqa: E402  (TARGET, static build flags)

FRAME = 1920 * 1080 * 3
TICK = 0 if WIN else os.sysconf("SC_CLK_TCK")
MODES = {"max": (0, 30, 300), "30": (1_000_000_000 // 30, 15, 150)}  # interval ns, skip, frames




def build():
    if DARWIN or WIN:  # no static libc on macOS; same binaries for every row
        subprocess.run(["cargo", "build", "-q", "--release", "-p", "serveslotd", "-p", "serveslot-bench"],
                       check=True, cwd=ROOT)
        return ROOT / "target/release"
    env = dict(os.environ, RUSTFLAGS="-C target-feature=+crt-static")
    subprocess.run(["cargo", "build", "-q", "--release", "--target", dc.TARGET, "--target-dir",
                    str(ROOT / "target/static"), "-p", "serveslotd", "-p", "serveslot-bench"],
                   check=True, cwd=ROOT, env=env)
    return ROOT / "target/static" / dc.TARGET / "release"


def build_stage():
    """macOS: serveslotd and serveslot-stage, dynamically linked (large_records.py)."""
    subprocess.run(["cargo", "build", "-q", "--release", "-p", "serveslotd", "-p", "serveslot-stage"],
                   check=True, cwd=ROOT)
    return ROOT / "target/release"


def powershell(cmd):
    return subprocess.run(["powershell", "-NoProfile", "-Command", cmd], capture_output=True,
                          text=True).stdout


def cpu_total(ps):
    """User + system CPU seconds of running processes, summed."""
    if WIN:  # one call: Get-Process is slow to start
        ids = ",".join(str(p) for p in ps)
        out = powershell(f"Get-Process -Id {ids} | % {{ $_.TotalProcessorTime.TotalSeconds }}")
        return sum(float(x) for x in out.split())
    return sum(cpu_secs(p) for p in ps)


def cpu_secs(pid):
    """User + system CPU seconds of a running process."""
    if DARWIN:
        t = subprocess.run(["ps", "-o", "time=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
        secs = 0.0
        for part in t.replace("-", ":").split(":"):  # [[dd-]hh:]mm:ss.cc
            secs = secs * 60 + float(part)
        return secs
    f = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(f[11]) + int(f[12])) / TICK


def machine():
    m = {"arch": platform.machine(), "kernel": platform.release(), "cpus": os.cpu_count()}
    if DARWIN:
        m["cpu"] = subprocess.run(["sysctl", "-n", "machdep.cpu.brand_string"], capture_output=True,
                                  text=True).stdout.strip()
        m["os"] = "macOS " + platform.mac_ver()[0]
    if WIN:
        m["cpu"] = powershell("(Get-CimInstance Win32_Processor).Name").strip()
        m["os"] = "Windows " + platform.version()
    return m


def pids(pattern):
    if WIN:
        # The command line may quote the executable: match around it.
        q = pattern.replace("'", "''").replace(" ", "*")
        out = powershell("Get-CimInstance Win32_Process | ? { $_.CommandLine -like '*" + q + "*' } | % ProcessId")
        return [int(p) for p in out.split()]
    r = subprocess.run(["pgrep", "-f", pattern], capture_output=True, text=True)
    return [int(p) for p in r.stdout.split()]


def slot(d, name, args, topics):
    (d / "slots" / name).mkdir(parents=True)
    (d / "slots" / name / "slot.toml").write_text(
        f'name = "{name}"\nversion = "1"\nexec = {json.dumps(str(d / ("serveslot-bench" + EXE)))}\n'
        f'args = {json.dumps(args)}\n\n{topics}')


def run_serveslotd(bins, mode):
    interval, skip, n = MODES[mode]
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as t:
        d = Path(t)
        os.chmod(d, 0o755)
        shutil.copy(bins / ("serveslot-bench" + EXE), d / ("serveslot-bench" + EXE))
        out = d / "out"
        out.mkdir()
        os.chmod(out, 0o777)  # as root the plugins run as nobody
        pub = lambda tp: f'[[publish]]\ntopic = "{tp}"\nrecord_size = {FRAME}\ncapacity = 8\nlossless = true\n'  # noqa: E731
        sub = lambda tp: f'[[subscribe]]\ntopic = "{tp}"\nrecord_size = {FRAME}\n'  # noqa: E731
        slot(d, "src", ["plugin-src", "raw", str(FRAME), str(interval)], pub("raw"))
        slot(d, "filter", ["plugin-filter", "raw", "clean", str(FRAME)], sub("raw") + "\n" + pub("clean"))
        slot(d, "sink", ["plugin-sink", "clean", str(FRAME), str(skip), str(n), str(out / "r.json")],
             f'[needs]\nwrite = [{json.dumps(str(out))}]\n\n' + sub("clean"))
        env = {k: v for k, v in os.environ.items() if k not in ("NOTIFY_SOCKET", "JOURNAL_STREAM")}
        daemon = subprocess.Popen([str(bins / ("serveslotd" + EXE)), "run", str(d / "slots"), "--state-dir",
                                   str(d / "state")], stderr=subprocess.DEVNULL, env=env)
        try:
            exe = str(d / ("serveslot-bench" + EXE))
            end = time.time() + 20
            while time.time() < end and len(pids(f"{exe} plugin-")) < 3:
                time.sleep(0.05)
            ps = pids(f"{exe} plugin-")
            time.sleep(2)
            c0, t0 = cpu_total(ps), time.time()
            time.sleep(3)
            c1, t1 = cpu_total(ps), time.time()
            res = out / "r.json"
            end = time.time() + 60
            while not res.exists() and time.time() < end:
                time.sleep(0.1)
            r = json.loads(res.read_text()) if res.exists() else {}
        finally:
            daemon.terminate()
            daemon.wait(timeout=30)
    fps = (r["frames"] - 1) / r["secs"] if r.get("secs") else 0
    cpu_s = c1 - c0
    per_s = fps if mode == "max" else 30
    return {"fps": round(fps, 2), "cpu_ms_per_frame": round(cpu_s / ((t1 - t0) * per_s) * 1e3, 3),
            "cores": round(cpu_s / (t1 - t0), 3), "p50_us": r.get("p50_us"), "p99_us": r.get("p99_us"),
            "gaps": r.get("gaps"), "bad": r.get("bad"), "lost": r.get("lost"), "in_place": r.get("in_place")}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--reps", type=int, default=3)
    ap.add_argument("--out")
    a = ap.parse_args()
    bins = build()
    rows = []
    for mode in MODES:
        runs = [run_serveslotd(bins, mode) for _ in range(a.reps)]
        med = {k: statistics.median(r[k] for r in runs) for k in ("fps", "cpu_ms_per_frame", "cores", "p50_us", "p99_us")}
        ok = all(r["gaps"] == 0 and r["bad"] == 0 and r["lost"] == 0 for r in runs)
        rows.append({"path": "serveslotd-lossless", "fps_target": mode, "median": med, "clean": ok, "runs": runs})
        print(f"serveslotd-lossless  {mode:>4}  fps {med['fps']:>6}  cpu {med['cpu_ms_per_frame']:>6} ms/f  "
              f"p50 {med['p50_us'] / 1e3:.1f} ms  clean {ok}", flush=True)
    direct = Path(tempfile.mkdtemp()) / "pipe.json"
    sock = "afunix-stream" if WIN else "unix-stream"
    subprocess.run([str(bins / ("serveslot-bench" + EXE)), "pipeline", "--reps", str(a.reps), "--fps", "0,30",
                    "--paths", f"{sock},ring,ring-lossless", "--out", str(direct)],
                   check=True, stdout=subprocess.DEVNULL)
    for p in json.loads(direct.read_text())["points"]:
        m = p.get("median") or {}
        rows.append({"path": p["path"], "fps_target": p["fps_target"], "median": m, "clean": p["status"] == "ok"})
        print(f"{p['path']:<20} {p['fps_target']:>4}  fps {m.get('fps')}  cpu {m.get('cpu_ms_per_frame')} ms/f  "
              f"p50 {m.get('p50_us', 0) / 1e3:.1f} ms", flush=True)
    out = {"bench": "media-pipeline-serveslotd", "frame_bytes": FRAME, "reps": a.reps,
           "machine": machine(),
           "workload": "source fills a 1080p RGB frame -> filter (gain 1.5, native) -> sink (256-bin histogram of every byte, sampled check); three processes; latency = source stamp to summary done",
           "settings": "serveslotd-lossless: plugins under serveslotd run (default sandbox; as root as nobody), manifest topics capacity 8, lossless = true, filter and sink read in place (recv_with), CPU from /proc (macOS: ps, 10 ms resolution) over 3 s after 2 s, frames from the sink (max: skip 30, 300 frames; 30 fps: skip 15, 150 frames); others: serveslot-bench pipeline (memfds handed to child processes, getrusage over the run, 300 frames at max), same binary (static on Linux)",
           "socket_buffers": os.environ.get("SERVESLOT_BENCH_SOCKBUF", "default"),
           "rows": rows}
    if a.out:
        Path(a.out).write_text(json.dumps(out, indent=1) + "\n")
        print(f"wrote {a.out}")


if __name__ == "__main__":
    main()
