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

On macOS (faz-7/02) the same numbers come from proc_pidinfo(PROC_PIDTASKINFO):
context switches (pti_csw), CPU time and resident size; plugins are found
with `ps`.
On Windows (faz-7/03) there is no per-process context switch count without
admin rights: the budget is CPU time instead (<= 0.1 %, D-081), read with
GetProcessTimes (15.6 ms ticks), with QueryProcessCycleTime cycles as
finer detail; plugins and thread counts come from a Toolhelp snapshot.
The pause check (SIGSTOP) does not apply there.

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
WIN = sys.platform == "win32"
TICK = 100 if WIN else os.sysconf("SC_CLK_TCK")
def nominal_mhz():
    """Windows: the processor's nominal clock in MHz (None if unknown)."""
    try:
        import winreg
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,
                            r"HARDWARE\DESCRIPTION\System\CentralProcessor\0") as k:
            return int(winreg.QueryValueEx(k, "~MHz")[0]) or None
    except (ImportError, OSError, ValueError):
        return None


BUDGET = {"serveslotd_wakeups_per_s": 2.0, "plugin_wakeups_per_s": 0.5, "serveslotd_rss_kb": 5 * 1024,
          "windows_cpu_percent": 0.1}


MAC = sys.platform == "darwin"


if MAC:
    import ctypes

    class _TaskInfo(ctypes.Structure):
        _fields_ = [(n, ctypes.c_uint64) for n in ("virtual_size", "resident_size", "total_user", "total_system",
                                                     "threads_user", "threads_system")] + \
                   [(n, ctypes.c_int32) for n in ("policy", "faults", "pageins", "cow_faults", "messages_sent",
                                                  "messages_received", "syscalls_mach", "syscalls_unix", "csw",
                                                  "threadnum", "numrunning", "priority")]

    class _Timebase(ctypes.Structure):
        _fields_ = [("numer", ctypes.c_uint32), ("denom", ctypes.c_uint32)]

    _libc = ctypes.CDLL("/usr/lib/libSystem.B.dylib")
    _tb = _Timebase()
    _libc.mach_timebase_info(ctypes.byref(_tb))
    PROC_PIDTASKINFO = 4

    def _task(pid):
        ti = _TaskInfo()
        n = _libc.proc_pidinfo(pid, PROC_PIDTASKINFO, ctypes.c_uint64(0), ctypes.byref(ti), ctypes.sizeof(ti))
        return ti if n == ctypes.sizeof(ti) else None


if WIN:
    import ctypes
    from ctypes import wintypes

    _k32 = ctypes.WinDLL("kernel32", use_last_error=True)
    _k32.OpenProcess.restype = wintypes.HANDLE
    _k32.CreateToolhelp32Snapshot.restype = wintypes.HANDLE

    class _Entry(ctypes.Structure):
        _fields_ = [("dwSize", wintypes.DWORD), ("cntUsage", wintypes.DWORD), ("th32ProcessID", wintypes.DWORD),
                    ("th32DefaultHeapID", ctypes.c_size_t), ("th32ModuleID", wintypes.DWORD),
                    ("cntThreads", wintypes.DWORD), ("th32ParentProcessID", wintypes.DWORD),
                    ("pcPriClassBase", ctypes.c_long), ("dwFlags", wintypes.DWORD),
                    ("szExeFile", ctypes.c_wchar * 260)]

    class _Mem(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD)] + \
                   [(n, ctypes.c_size_t) for n in ("PeakWorkingSetSize", "WorkingSetSize", "QuotaPeakPagedPoolUsage",
                                                   "QuotaPagedPoolUsage", "QuotaPeakNonPagedPoolUsage",
                                                   "QuotaNonPagedPoolUsage", "PagefileUsage", "PeakPagefileUsage")]

    def _procs():
        """{pid: (parent, threads)} from a Toolhelp snapshot."""
        snap = _k32.CreateToolhelp32Snapshot(2, 0)  # TH32CS_SNAPPROCESS
        out, e = {}, _Entry()
        e.dwSize = ctypes.sizeof(e)
        ok = _k32.Process32FirstW(snap, ctypes.byref(e))
        while ok:
            out[e.th32ProcessID] = (e.th32ParentProcessID, e.cntThreads, e.szExeFile)
            ok = _k32.Process32NextW(snap, ctypes.byref(e))
        _k32.CloseHandle(snap)
        return out

    def _with_process(pid, f, default):
        h = _k32.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
        if not h:
            return default
        try:
            return f(h)
        finally:
            _k32.CloseHandle(h)

    def _cpu(h):
        t = [wintypes.FILETIME() for _ in range(4)]
        if not _k32.GetProcessTimes(h, *[ctypes.byref(x) for x in t]):
            return 0.0
        return sum((x.dwHighDateTime << 32 | x.dwLowDateTime) for x in t[2:]) / 1e7

    def _cycles(h):
        c = ctypes.c_uint64()
        return c.value if _k32.QueryProcessCycleTime(h, ctypes.byref(c)) else 0

    class _ThreadEntry(ctypes.Structure):
        _fields_ = [("dwSize", wintypes.DWORD), ("cntUsage", wintypes.DWORD), ("th32ThreadID", wintypes.DWORD),
                    ("th32OwnerProcessID", wintypes.DWORD), ("tpBasePri", ctypes.c_long),
                    ("tpDeltaPri", ctypes.c_long), ("dwFlags", wintypes.DWORD)]

    _k32.OpenThread.restype = wintypes.HANDLE

    def thread_cycles(pid):
        """{thread name or id: cycles} of one process (Rust names its threads)."""
        snap = _k32.CreateToolhelp32Snapshot(4, 0)  # TH32CS_SNAPTHREAD
        out, e = {}, _ThreadEntry()
        e.dwSize = ctypes.sizeof(e)
        ok = _k32.Thread32First(snap, ctypes.byref(e))
        while ok:
            if e.th32OwnerProcessID == pid:
                h = _k32.OpenThread(0x0800, False, e.th32ThreadID)  # THREAD_QUERY_LIMITED_INFORMATION
                if h:
                    c, name = ctypes.c_uint64(), ctypes.c_wchar_p()
                    _k32.QueryThreadCycleTime(h, ctypes.byref(c))
                    label = str(e.th32ThreadID)
                    if _k32.GetThreadDescription(h, ctypes.byref(name)) >= 0 and name.value:
                        label = f"{name.value}#{e.th32ThreadID}"
                        _k32.LocalFree(name)
                    out[label] = c.value
                    _k32.CloseHandle(h)
            ok = _k32.Thread32Next(snap, ctypes.byref(e))
        _k32.CloseHandle(snap)
        return out

    def _rss(h):
        m = _Mem()
        m.cb = ctypes.sizeof(m)
        ok = ctypes.WinDLL("psapi").GetProcessMemoryInfo(h, ctypes.byref(m), m.cb)
        return m.WorkingSetSize // 1024 if ok else 0


def switches(pid):
    if WIN:  # not readable without admin rights: see the CPU budget
        return 0
    if MAC:
        t = _task(pid)
        return t.csw if t else 0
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
    if WIN:
        return _with_process(pid, _cpu, 0.0)
    if MAC:  # mach absolute time units
        t = _task(pid)
        return (t.total_user + t.total_system) * _tb.numer / _tb.denom / 1e9 if t else 0.0
    try:
        f = Path(f"/proc/{pid}/stat").read_text()
    except OSError:
        return 0.0
    rest = f[f.rindex(")") + 2:].split()
    return (int(rest[11]) + int(rest[12])) / TICK


def rss_kb(pid):
    if WIN:
        return _with_process(pid, _rss, 0)
    if MAC:
        t = _task(pid)
        return t.resident_size // 1024 if t else 0
    try:
        for line in Path(f"/proc/{pid}/status").read_text().splitlines():
            if line.startswith("VmRSS"):
                return int(line.split()[1])
    except OSError:
        pass
    return 0


def threads(pid):
    if WIN:
        return _procs().get(pid, (0, 0, ""))[1]
    if MAC:
        t = _task(pid)
        return t.threadnum if t else 0
    return len(list(Path(f"/proc/{pid}/task").iterdir()))


def plugin_pids(sd_pid):
    """Plugin processes under serveslotd (not its own threads)."""
    if MAC or WIN:
        kids = {}
        if WIN:
            for c, (par, _, name) in _procs().items():
                if name.lower() != "conhost.exe":  # console hosts are not plugins
                    kids.setdefault(par, []).append(c)
        for line in [] if WIN else subprocess.run(["ps", "-A", "-o", "pid=,ppid="], capture_output=True, text=True).stdout.split("\n"):
            if line.split():
                c, par = map(int, line.split())
                kids.setdefault(par, []).append(c)
        out, todo = [], [sd_pid]
        while todo:
            for c in kids.get(todo.pop(), []):
                out.append(c)
                todo.append(c)
        return sorted(out)
    procs, _ = descendants(sd_pid)
    return procs


def cycles(pid):
    """Windows: CPU cycles (finer than the 15.6 ms CPU time ticks)."""
    return _with_process(pid, _cycles, 0) if WIN else 0


def sample(sd_pid, pids):
    return {"sd_cyc": cycles(sd_pid), "pl_cyc": sum(cycles(p) for p in pids),"sd_sw": switches(sd_pid), "sd_cpu": cpu_s(sd_pid),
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
    exe = ".exe" if WIN else ""
    sd, relay = str(b / f"serveslotd{exe}"), b / f"serveslot-demo-relay{exe}"
    root = not WIN and os.geteuid() == 0
    d = Path(tempfile.mkdtemp(prefix="serveslot-idle-"))
    os.chmod(d, 0o755)
    slots, state = d / "slots", d / "state"
    # Plugins run as nobody in system mode: the binary must be reachable
    # (a home folder often is not).
    shutil.copy2(relay, d / relay.name)
    relay = d / relay.name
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
               f"h = chain.Serveslot({str(b / ('serveslot.dll' if WIN else 'libserveslot.dylib' if MAC else 'libserveslot.so'))!r}, {str(slots)!r}, {str(state)!r}); "
               "print('ready', flush=True); time.sleep(10**6)")
        p = subprocess.Popen([sys.executable, "-c", app], stdout=log, stderr=log)
        # The same interpreter doing nothing: what the application costs
        # without the host.
        base = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(10**6)"])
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
        b0 = sample(base.pid, []) if a.embedded else None
        s0 = sample(p.pid, pids)
        t0 = thread_cycles(p.pid) if WIN else {}
        rss0 = rss_kb(p.pid)
        time.sleep(a.seconds)
        s1 = sample(p.pid, pids)
        t1 = thread_cycles(p.pid) if WIN else {}
        b1 = sample(base.pid, []) if a.embedded else None
        el = s1["t"] - s0["t"]
        res["idle"] = {
            "seconds": round(el, 1), "plugins": len(pids),
            "serveslotd_wakeups_per_s": round((s1["sd_sw"] - s0["sd_sw"]) / el, 2),
            "plugin_wakeups_per_s_each": round((s1["pl_sw"] - s0["pl_sw"]) / el / max(1, len(pids)), 3),
            "serveslotd_cpu_percent": round(100 * (s1["sd_cpu"] - s0["sd_cpu"]) / el, 3),
            "plugins_cpu_percent": round(100 * (s1["pl_cpu"] - s0["pl_cpu"]) / el, 3),
            "serveslotd_rss_kb": [rss0, rss_kb(p.pid)],
            "serveslotd_threads": threads(p.pid),
            "plugins_rss_kb": sum(rss_kb(x) for x in pids),
        }
        i = res["idle"]
        if a.embedded:
            i["bare_interpreter"] = {"wakeups_per_s": round((b1["sd_sw"] - b0["sd_sw"]) / el, 2),
                                     "cpu_percent": round(100 * (b1["sd_cpu"] - b0["sd_cpu"]) / el, 3),
                                     "mcycles_per_s": round((b1["sd_cyc"] - b0["sd_cyc"]) / el / 1e6, 3)}
        if WIN:
            for k in ("serveslotd_wakeups_per_s", "plugin_wakeups_per_s_each"):
                i[k] = None  # not measurable without admin rights
            i["serveslotd_mcycles_per_s"] = round((s1["sd_cyc"] - s0["sd_cyc"]) / el / 1e6, 3)
            i["plugin_mcycles_per_s_each"] = round((s1["pl_cyc"] - s0["pl_cyc"]) / el / 1e6 / max(1, len(pids)), 3)
            busy = {k: round((v - t0.get(k, 0)) / el / 1e6, 3) for k, v in t1.items()}
            i["host_threads_mcycles_per_s"] = dict(sorted(busy.items(), key=lambda kv: -kv[1])[:8])
            cap = BUDGET["windows_cpu_percent"]
            # CPU times tick at 15.6 ms: over 60 s one tick is 0.026 %, so
            # the cap of 0.1 % sits between 3 and 4 ticks. Cycle counts are
            # exact; at the nominal clock they give the finer percentage.
            mhz = nominal_mhz()
            host_pct = i["serveslotd_cpu_percent"]
            if mhz:
                i["nominal_mhz"] = mhz
                i["serveslotd_cpu_percent_from_cycles"] = round(100 * i["serveslotd_mcycles_per_s"] / mhz, 4)
                host_pct = i["serveslotd_cpu_percent_from_cycles"]
            checks[f"host CPU <= {cap} %"] = host_pct <= cap
            checks[f"plugins CPU <= {cap} % each"] = i["plugins_cpu_percent"] / max(1, len(pids)) <= cap
        else:
            checks[f"serveslotd <= {BUDGET['serveslotd_wakeups_per_s']} wake-ups/s"] = \
                i["serveslotd_wakeups_per_s"] <= BUDGET["serveslotd_wakeups_per_s"]
            checks[f"plugins <= {BUDGET['plugin_wakeups_per_s']} wake-ups/s each"] = \
                i["plugin_wakeups_per_s_each"] <= BUDGET["plugin_wakeups_per_s"]
        if not a.embedded:  # embedded: the process is the application (here a Python interpreter)
            checks["serveslotd RSS <= 5 MB"] = max(i["serveslotd_rss_kb"]) <= BUDGET["serveslotd_rss_kb"]

        # Suspend: serveslotd and the plugins stop, the clock goes on
        # (no SIGSTOP on Windows).
        if not WIN:
            pause(a, p, pids, sd, state, status, checks, res)
        t = time.monotonic()
        p.terminate()
        p.wait(20)
        res["stop_s"] = round(time.monotonic() - t, 3)
        checks["stops within 10 s"] = res["stop_s"] <= 10
    finally:
        if p.poll() is None:
            p.kill()
        if a.embedded:
            base.kill()
    _report(a, d, root, checks, res)


def pause(a, p, pids, sd, state, status, checks, res):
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


def _report(a, d, root, checks, res):
    if WIN:
        cpu = platform.processor() or None
    elif MAC:
        cpu = subprocess.run(["sysctl", "-n", "machdep.cpu.brand_string"], capture_output=True,
                             text=True).stdout.strip() or None
    else:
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
