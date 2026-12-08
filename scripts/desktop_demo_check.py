#!/usr/bin/env python3
"""Headless end-to-end check of the desktop demo (faz-6/04a): builds
libserveslot and the plugins, starts Xvfb, runs examples/desktop/app.py
with --auto (each plugin of the C -> Python -> Rust chain is crashed in
turn) and judges what the window saw.

  python3 scripts/desktop_demo_check.py [--bin target/release] [--seconds 30]
                                        [--out result.json]

Needs Xvfb, cc and a Python with tkinter (python3-tk); the first python3
on PATH that has it is used.
"""

import argparse
import datetime
import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def tk_python():
    for exe in ("python3", "/usr/bin/python3", "python3.13", "python3.12", "python3.11"):
        path = shutil.which(exe)
        if path and subprocess.run([path, "-c", "import tkinter"], capture_output=True).returncode == 0:
            return path
    sys.exit("no python3 with tkinter (apt install python3-tk)")


def judge(r, seconds, fps):
    crashes = r["crashes"]
    back = []
    for c in crashes:
        later = [x for x in r["restarts"] if x["plugin"] == c["plugin"] and x["t"] >= c["t"]]
        back.append(round(later[0]["t"] - c["t"], 2) if later else None)
    crash_notes = [n for n in r["notices"] if "crashed" in n["text"]]
    return {
        "window open until the end": r["window_alive"] and r["seconds"] >= seconds - 1,
        "UI kept ticking (>= 80% of the frame clock)": r["ticks"] >= 0.8 * seconds * fps,
        "each plugin (C, Python, Rust) crashed once": [c["plugin"] for c in crashes] == ["invert", "posterize", "gain"]
        and all(c["pid"] for c in crashes),
        "a notification for every crash": len(crash_notes) >= len(crashes) == 3,
        "every crashed plugin back within 2 s": all(b is not None and b <= 2 for b in back),
        "frames shown after the last crash, last one < 1 s ago":
            r["received_after_last_crash"] > 0 and r["last_frame_s_ago"] is not None and r["last_frame_s_ago"] < 1,
        "every plugin running at the end": all(v["state"] == "running" for v in r["status"].values())
        and len(r["status"]) == 3,
        "frames lost: under 1 s of frames per crash": r["lost"] < len(crashes) * fps,
    }, back


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin")
    ap.add_argument("--seconds", type=float, default=30)
    ap.add_argument("--fps", type=float, default=30)
    ap.add_argument("--out")
    a = ap.parse_args()
    if not a.bin:
        subprocess.run(["cargo", "build", "-q", "--release", "--locked", "-p", "serveslot"], cwd=ROOT, check=True)
    bins = Path(a.bin or ROOT / "target/release").resolve()
    py = tk_python()
    with tempfile.TemporaryDirectory(prefix="serveslot-desk-") as d:
        d = Path(d)
        invert = d / "invert"
        subprocess.run(["cc", "-O2", "-I", str(ROOT / "sdk/c"), "-o", str(invert),
                        str(ROOT / "examples/desktop/invert.c")], check=True)
        disp = f":{90 + os.getpid() % 9}"
        xvfb = subprocess.Popen(["Xvfb", disp, "-screen", "0", "1024x768x24", "-nolisten", "tcp"],
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            time.sleep(1.5)
            out = d / "desk.json"
            run = subprocess.run([py, str(ROOT / "examples/desktop/app.py"), "--lib", str(bins / "libserveslot.so"),
                                  "--invert", str(invert), "--gain", str(bins / "serveslot-demo-relay"),
                                  "--fps", str(a.fps), "--auto", str(a.seconds), "--out", str(out)],
                                 env={**os.environ, "DISPLAY": disp}, capture_output=True, text=True,
                                 timeout=a.seconds + 60)
            r = json.loads(out.read_text()) if out.exists() else None
        finally:
            xvfb.terminate()
            xvfb.wait()
    if r is None:
        checks, back = {"app wrote its report": False}, []
    else:
        checks, back = judge(r, a.seconds, a.fps)
    checks["app exited 0"] = run.returncode == 0
    passed = all(checks.values())
    cpu = next((l.split(":", 1)[1].strip() for l in Path("/proc/cpuinfo").read_text().splitlines()
                if l.lower().startswith(("model name", "cpu model"))), None)
    res = {"check": "desktop-demo", "date": datetime.date.today().isoformat(), "passed": passed,
           "machine": {"arch": platform.machine(), "kernel": platform.release(), "cpu": cpu, "cpus": os.cpu_count()},
           "python": subprocess.run([py, "--version"], capture_output=True, text=True).stdout.strip(),
           "checks": checks, "restart_s": back, "app": r, "app_stderr_tail": run.stderr[-2000:]}
    for k, v in checks.items():
        print(f"  {'ok  ' if v else 'FAIL'}  {k}")
    if r:
        print(f"  sent {r['sent']} shown {r['received']} lost {r['lost']} at {r['frames_per_s']} frames/s; "
              f"back after {back} s")
    if a.out:
        Path(a.out).write_text(json.dumps(res, indent=1) + "\n")
    print(f"desktop demo: {'PASS' if passed else 'FAIL'} ({sum(checks.values())}/{len(checks)})")
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
