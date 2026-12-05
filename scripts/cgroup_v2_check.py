#!/usr/bin/env python3
"""serveslotd under systemd with cgroup v2, checked in a VM (faz-1/08).

The build machine runs cgroup v1 with memory/cpu bound to v1, so cgroup v2
cannot be mounted with those controllers there. This script boots a Debian
13 cloud image (systemd, cgroup v2 only) in qemu, without KVM when there is
none (TCG), hands it the static serveslotd and serveslot-stage, the unit and
scripts/vm/cgroup_v2_test.sh on an ISO, and reads the checks back from the
serial console:
per-plugin cgroup under the service (Delegate=yes), memory.max and cpu.max
from the manifest, CPU held at the limit, OOM kill of the plugin over its
memory limit with only that plugin restarted, clean stop.

usage: sudo python3 scripts/cgroup_v2_check.py [--out results/<date>-x86-cgroup-v2.json]
Needs qemu-system-x86_64, qemu-img, genisoimage; downloads the image (~330 MB)
into /tmp/serveslot-vm unless it is there.
"""

import argparse
import json
import os
import platform
import shutil
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import docker_compare as dc  # noqa: E402  (build())

ROOT = Path(__file__).resolve().parent.parent
WORK = Path("/tmp/serveslot-vm")
IMAGE_URL = "https://cloud.debian.org/images/cloud/trixie/latest/debian-13-genericcloud-amd64.qcow2"
BASE = WORK / "debian13.qcow2"
# serial-getty on ttyS0 hangs up the console when it starts (SIGHUP to
# anything writing there): mask it, write to a file, copy it at the end.
USER_DATA = """#cloud-config
bootcmd:
  - [systemctl, mask, --now, serial-getty@ttyS0.service]
runcmd:
  - [sh, -c, "mkdir -p /mnt/p && mount -o ro LABEL=PAYLOAD /mnt/p && setsid bash /mnt/p/cgroup_v2_test.sh > /root/ss.log 2>&1 < /dev/null; cat /root/ss.log > /dev/ttyS0; sync; poweroff"]
"""


def run(*cmd):
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out")
    ap.add_argument("--timeout", type=int, default=1500, help="seconds for the whole VM run")
    a = ap.parse_args()
    for tool in ("qemu-system-x86_64", "qemu-img", "genisoimage"):
        if not shutil.which(tool):
            sys.exit(f"needs {tool} (apt-get install qemu-system-x86 qemu-utils genisoimage)")
    bins = dc.build()
    WORK.mkdir(exist_ok=True)
    if not BASE.exists():
        run("curl", "-sfL", "-o", str(BASE), IMAGE_URL)
    disk = WORK / "overlay.qcow2"
    disk.unlink(missing_ok=True)
    run("qemu-img", "create", "-q", "-f", "qcow2", "-F", "qcow2", "-b", str(BASE), str(disk), "4G")
    seed, payload = WORK / "seed", WORK / "payload"
    for d in (seed, payload):
        shutil.rmtree(d, ignore_errors=True)
        d.mkdir()
    (seed / "meta-data").write_text("instance-id: serveslot-cg2\nlocal-hostname: serveslot-cg2\n")
    (seed / "user-data").write_text(USER_DATA)
    for f in (bins / "serveslotd", bins / "serveslot-stage", ROOT / "packaging/serveslotd.service",
              ROOT / "scripts/vm/cgroup_v2_test.sh"):
        shutil.copy(f, payload / f.name)
    run("genisoimage", "-quiet", "-o", str(WORK / "seed.iso"), "-V", "cidata", "-r", "-J", str(seed))
    run("genisoimage", "-quiet", "-o", str(WORK / "payload.iso"), "-V", "PAYLOAD", "-r", "-J", str(payload))
    kvm = os.access("/dev/kvm", os.W_OK)
    serial = WORK / "serial.log"
    cmd = ["qemu-system-x86_64", "-m", "1536", "-smp", "2", "-nographic", "-no-reboot",
           "-accel", "kvm" if kvm else "tcg,thread=multi",
           "-drive", f"file={disk},if=virtio",
           "-drive", f"file={WORK / 'seed.iso'},media=cdrom,readonly=on",
           "-drive", f"file={WORK / 'payload.iso'},media=cdrom,readonly=on",
           "-nic", "user,model=virtio-net-pci",
           "-serial", f"file:{serial}", "-monitor", "none"]
    t0 = time.time()
    try:
        subprocess.run(cmd, timeout=a.timeout, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    except subprocess.TimeoutExpired:
        print(f"VM did not power off within {a.timeout} s", file=sys.stderr)
    vm_s = round(time.time() - t0, 1)
    checks, info, journal, done = {}, {}, [], False
    for raw in serial.read_text(errors="replace").splitlines():
        line = raw.strip()
        at = line.find("SS")
        line = line[at:] if at >= 0 else line
        if line.startswith("SSCHK "):
            body = line[6:]
            name, _, verdict = body.rpartition(" ")
            checks[name] = verdict == "ok"
        elif line.startswith("SSINFO journal "):
            journal.append(line[15:])
        elif line.startswith("SSINFO "):
            k, _, v = line[7:].partition(" ")
            info[k] = v
        elif line == "SSDONE":
            done = True
    checks["test script finished"] = done
    width = max(len(k) for k in checks)
    for k, v in checks.items():
        print(f"  {'ok  ' if v else 'FAIL'}  {k:<{width}}")
    for k, v in info.items():
        print(f"  info  {k}: {v}")
    out = {"check": "cgroup-v2",
           "host": {"arch": platform.machine(), "kernel": platform.release(), "cpus": os.cpu_count(),
                    "accel": "kvm" if kvm else "tcg (no KVM: emulated CPU, timings not representative)"},
           "vm": {"image": IMAGE_URL, "memory_mb": 1536, "vcpus": 2, "run_s": vm_s},
           "unit": "packaging/serveslotd.service",
           "slots": {"ticker": "no limits", "hog": "memory_mb = 32, allocates 40 MiB/s",
                     "spin": "cpu_percent = 20, busy loop"},
           "checks": checks, "info": info, "journal": journal, "all_ok": all(checks.values())}
    if a.out:
        Path(a.out).write_text(json.dumps(out, indent=1) + "\n")
        print(f"wrote {a.out}")
    sys.exit(0 if out["all_ok"] else 1)


if __name__ == "__main__":
    main()
