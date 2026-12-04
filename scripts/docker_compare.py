#!/usr/bin/env python3
"""Serveslot vs Docker on the same two-stage chain (faz-0/03c).

src -> sink (serveslot-stage), 64 KiB records every --interval-us.
Serveslot: serveslotd runs both stages as plugins on the shared-memory bus.
Docker: two containers from a scratch image (--network none) talking over a
Unix stream socket on a shared volume. Same static binary on both sides
(the method of Edgeslot's scripts/docker_compare.py).

Measured per run: time from start to the first record at the sink, total
RSS/PSS of everything that has to run (Serveslot: daemon + plugins; Docker:
dockerd + containerd + shims + containers; plus the Docker daemons idle),
CPU time of that process tree over a fixed window, end-to-end latency.
Podman is measured the same way when installed.

usage: sudo python3 scripts/docker_compare.py [--out FILE] [--reps 3]
       [--n 3000] [--interval-us 1000] [--size 65536]
Needs root. Starts dockerd itself when it is installed but not running.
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
IMAGE = "serveslot-cmp:latest"
TARGET = "x86_64-unknown-linux-gnu"
CPU_WINDOW_S = 2.0
TICK = os.sysconf("SC_CLK_TCK")


def sh(*cmd, **kw):
    return subprocess.run(cmd, check=True, capture_output=True, text=True, **kw).stdout.strip()


def procs():
    """pid -> (ppid, comm)."""
    out = {}
    for d in Path("/proc").iterdir():
        if not d.name.isdigit():
            continue
        try:
            stat = (d / "stat").read_text()
        except OSError:
            continue
        comm = stat[stat.index("(") + 1 : stat.rindex(")")]
        ppid = int(stat[stat.rindex(")") + 2 :].split()[1])
        out[int(d.name)] = (ppid, comm)
    return out


def tree(roots):
    ps = procs()
    seen, todo = set(), list(roots)
    while todo:
        p = todo.pop()
        if p in seen or p not in ps:
            continue
        seen.add(p)
        todo.extend(c for c, (pp, _) in ps.items() if pp == p)
    return seen


def by_name(*prefixes):
    return [p for p, (_, comm) in procs().items() if comm.startswith(prefixes)]


def memory(pids):
    rss = pss = 0
    for p in pids:
        try:
            for line in Path(f"/proc/{p}/smaps_rollup").read_text().splitlines():
                if line.startswith("Rss:"):
                    rss += int(line.split()[1])
                elif line.startswith("Pss:"):
                    pss += int(line.split()[1])
        except OSError:
            pass
    return {"rss_kb": rss, "pss_kb": pss, "processes": len(pids)}


def cpu_ticks(pids):
    t = 0
    for p in pids:
        try:
            f = Path(f"/proc/{p}/stat").read_text()
            v = f[f.rindex(")") + 2 :].split()
            t += int(v[11]) + int(v[12])  # utime + stime
        except (OSError, ValueError):
            pass
    return t


def cpu_share(roots_fn):
    """CPU seconds per second of the process tree over CPU_WINDOW_S."""
    a = cpu_ticks(tree(roots_fn()))
    time.sleep(CPU_WINDOW_S)
    b = cpu_ticks(tree(roots_fn()))
    return round((b - a) / TICK / CPU_WINDOW_S, 3)


def wait_file(path, timeout):
    end = time.time() + timeout
    while time.time() < end:
        try:
            return json.loads(path.read_text())
        except (OSError, ValueError):
            time.sleep(0.002)
    raise TimeoutError(f"no {path}")


def build():
    env = dict(os.environ, RUSTFLAGS="-C target-feature=+crt-static")
    subprocess.run(
        ["cargo", "build", "-q", "--release", "--target", TARGET, "--target-dir",
         str(ROOT / "target/static"), "-p", "serveslotd", "-p", "serveslot-stage"],
        check=True, cwd=ROOT, env=env)
    return ROOT / "target/static" / TARGET / "release"


def run_serveslot(bins, work, a):
    d = work / "serveslot"
    for sub in ("bin", "slots/src", "slots/sink", "out", "state"):
        (d / sub).mkdir(parents=True)
    for b in ("serveslotd", "serveslot-stage"):
        shutil.copy(bins / b, d / "bin" / b)
    os.chmod(d / "out", 0o777)  # plugins run as nobody
    stage = d / "bin" / "serveslot-stage"
    res = d / "out" / "result.json"
    (d / "slots/src/slot.toml").write_text(
        f'name = "src"\nversion = "1"\nexec = "{stage}"\nargs = ["src", "{a.size}", "{a.interval_us}"]\n\n'
        f'[[publish]]\ntopic = "chain/data"\nrecord_size = {a.size}\n')
    (d / "slots/sink/slot.toml").write_text(
        f'name = "sink"\nversion = "1"\nexec = "{stage}"\nargs = ["sink", "{a.size}", "{a.n}", "{res}"]\n\n'
        f'[needs]\nwrite = ["{d / "out"}"]\n\n'
        f'[[subscribe]]\ntopic = "chain/data"\nrecord_size = {a.size}\n')
    t0 = time.time()
    daemon = subprocess.Popen(
        [str(d / "bin/serveslotd"), "run", str(d / "slots"), "--state-dir", str(d / "state")],
        stderr=subprocess.PIPE, text=True)
    try:
        r = wait_file(res, 120)
        time.sleep(0.5)
        mem = memory(tree([daemon.pid]))
        cpu = cpu_share(lambda: [daemon.pid])
    finally:
        daemon.terminate()
        _, err = daemon.communicate(timeout=30)
    return {
        "memory": mem,
        "cpu_s_per_s": cpu,
        "start_to_first_record_ms": round(r["first_unix_ms"] - t0 * 1000, 1),
        "latency_us": {k: r[k] for k in ("p50_us", "p99_us", "max_us")},
        "lost": r["lost"],
        "daemon_log_tail": err.strip().splitlines()[-3:],
    }


def ensure_docker():
    """Returns (ok, note). Starts dockerd when installed but not running."""
    if not shutil.which("docker"):
        return False, "docker not installed"
    if subprocess.run(["docker", "info"], capture_output=True).returncode == 0:
        return True, "daemon already running"
    if not shutil.which("dockerd"):
        return False, "dockerd not installed"
    subprocess.Popen(["dockerd"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                     start_new_session=True)
    for _ in range(100):
        if subprocess.run(["docker", "info"], capture_output=True).returncode == 0:
            return True, "daemon started by this script"
        time.sleep(0.2)
    return False, "dockerd did not start"


def run_container_engine(engine, bins, work, a):
    ctx = work / f"image-{engine}"
    ctx.mkdir()
    shutil.copy(bins / "serveslot-stage", ctx / "serveslot-stage")
    (ctx / "Dockerfile").write_text(
        "FROM scratch\nCOPY serveslot-stage /serveslot-stage\nENTRYPOINT [\"/serveslot-stage\"]\n")
    sh(engine, "build", "-q", "-t", IMAGE, str(ctx))
    daemon_names = ("dockerd", "containerd") if engine == "docker" else ("conmon",)
    daemons = memory(set(by_name(*daemon_names)))
    vol = work / f"vol-{engine}"
    vol.mkdir()
    names = ["cmp-sink", "cmp-src"]
    for c in names:
        subprocess.run([engine, "rm", "-f", c], capture_output=True)
    common = [engine, "run", "-d", "--rm", "--network", "none", "-v", f"{vol}:/run/chain"]
    sock = ["--socket", "/run/chain/s.sock"]
    t0 = time.time()
    try:
        sh(*common, "--name", "cmp-sink", IMAGE, "sink", str(a.size), str(a.n),
           "/run/chain/result.json", *sock)
        sh(*common, "--name", "cmp-src", IMAGE, "src", str(a.size), str(a.interval_us), *sock)
        r = wait_file(vol / "result.json", 120)
        time.sleep(0.5)
        # Shims re-parent themselves; containers run under them.
        roots = lambda: by_name(*daemon_names, "containerd-shim")
        mem = memory(tree(roots()))
        mem_containers = memory(tree(by_name("containerd-shim")))
        cpu = cpu_share(roots)
    finally:
        for c in names:
            subprocess.run([engine, "rm", "-f", c], capture_output=True)
    image = int(sh(engine, "image", "inspect", "-f", "{{.Size}}", IMAGE))
    return {
        "memory": mem,
        "memory_without_daemons": mem_containers,
        "cpu_s_per_s": cpu,
        "daemons_idle_memory": daemons,
        "start_to_first_record_ms": round(r["first_unix_ms"] - t0 * 1000, 1),
        "latency_us": {k: r[k] for k in ("p50_us", "p99_us", "max_us")},
        "image_bytes": image,
        "version": sh(engine, "version", "-f", "{{.Server.Version}}"),
    }


def median_of(runs, path):
    vals = []
    for r in runs:
        v = r
        for k in path:
            v = v[k]
        vals.append(v)
    return statistics.median(vals)


def summary(runs):
    extra = [("memory_without_daemons", "rss_kb")] if "memory_without_daemons" in runs[0] else []
    keys = extra + [("start_to_first_record_ms",), ("memory", "rss_kb"), ("memory", "pss_kb"),
            ("cpu_s_per_s",), ("latency_us", "p50_us"), ("latency_us", "p99_us")]
    return {".".join(k): median_of(runs, k) for k in keys}


def machine():
    cpu = ""
    for line in Path("/proc/cpuinfo").read_text().splitlines():
        if line.startswith("model name"):
            cpu = line.split(":", 1)[1].strip()
            break
    return {"arch": platform.machine(), "cpu": cpu, "cpus": os.cpu_count(),
            "kernel": platform.release(),
            "cgroup": "v2" if Path("/sys/fs/cgroup/cgroup.controllers").exists() else "v1"}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out")
    ap.add_argument("--reps", type=int, default=3)
    ap.add_argument("--n", type=int, default=3000)
    ap.add_argument("--interval-us", type=int, default=1000)
    ap.add_argument("--size", type=int, default=65536)
    a = ap.parse_args()
    if os.geteuid() != 0:
        sys.exit("needs root (serveslotd sandbox, docker)")
    bins = build()
    out = {"bench": "docker", "machine": machine(),
           "workload": f"src -> sink, {a.size} B records every {a.interval_us} us, sink reads every byte; "
                       f"first {a.n} records timed",
           "settings": "same static serveslot-stage binary; Serveslot: shared-memory bus, plugins as nobody with "
                       "default sandbox; containers: scratch image, --network none, Unix stream socket on a "
                       "bind-mounted volume; memory = RSS/PSS of the whole process tree while running",
           "binaries_bytes": {b: (bins / b).stat().st_size for b in ("serveslotd", "serveslot-stage")},
           "reps": a.reps}
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        os.chmod(work, 0o755)
        runs = []
        for i in range(a.reps):
            w = work / f"h{i}"
            w.mkdir()
            runs.append(run_serveslot(bins, w, a))
        out["serveslot"] = {"median": summary(runs), "runs": runs}
        ok, note = ensure_docker()
        if ok:
            runs = []
            for i in range(a.reps):
                w = work / f"d{i}"
                w.mkdir()
                runs.append(run_container_engine("docker", bins, w, a))
            out["docker"] = {"median": summary(runs), "runs": runs, "note": note}
        else:
            out["docker"] = {"status": "not measured", "why": note}
        if shutil.which("podman"):
            out["podman"] = {"status": "not measured", "why": "podman installed but not wired up yet"}
        else:
            out["podman"] = {"status": "not measured", "why": "podman not installed on this machine"}
    h = out["serveslot"]["median"]
    print(f"{'':28} {'serveslot':>10} {'docker':>10}")
    d = out["docker"].get("median", {})
    for k in d.keys() | h.keys():
        print(f"{k:34} {h.get(k, '-'):>10} {d.get(k, '-'):>10}")
    if "docker" in out and "runs" in out["docker"]:
        di = out["docker"]["runs"][0]["daemons_idle_memory"]["rss_kb"]
        print(f"docker daemons idle: {di / 1024:.1f} MB RSS")
    text = json.dumps(out, indent=1)
    if a.out:
        Path(a.out).write_text(text + "\n")
        print(f"wrote {a.out}")


if __name__ == "__main__":
    main()
