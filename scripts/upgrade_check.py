#!/usr/bin/env python3
"""Upgrade and downgrade of the Linux packages under a running service
(faz-5/01).

Boots systemd in a privileged container (ubuntu:24.04 for the .deb,
fedora:42 for the .rpm), installs the OLD package, enables the service with
one plugin, a trusted key and a manifest, then installs the NEW package
while the service runs, and afterwards the OLD one again (downgrade). For
each move it checks: the package and `serveslotd --version` changed, the
service is active and enabled, its main process was restarted (the package
scripts run `systemctl try-restart`), exactly one serveslotd runs, the
plugin runs again under a new pid, and the plugin folder, the manifest, its
state folder and the trusted keys are unchanged. A sampler inside the
container records the plugin's pid every 20 ms; the gap is the time between
the last sample with the old plugin and the first with the new one.

usage: sudo python3 scripts/upgrade_check.py --old <dir> --new <dir> [--kind deb|rpm|both] [--out results/<date>-<arch>-yukseltme.json]
Each dir holds one version's packages (scripts/package_linux.sh; the second
version from --test-version). Needs root and docker.
"""

import argparse
import datetime
import json
import platform
import re
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import docker_compare as dc  # noqa: E402  (ensure_docker())

ROOT = Path(__file__).resolve().parent.parent
IMAGES = {
    "deb": ("serveslot-upgrade-deb:24.04", """FROM ubuntu:24.04
RUN apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq systemd systemd-sysv >/dev/null \\
 && apt-get clean
STOPSIGNAL SIGRTMIN+3
CMD ["/lib/systemd/systemd"]
"""),
    "rpm": ("serveslot-upgrade-rpm:42", """FROM fedora:42
RUN dnf install -y -q systemd && dnf clean all
STOPSIGNAL SIGRTMIN+3
CMD ["/usr/sbin/init"]
"""),
}
NAME = "serveslot-upgrade-check"
# Inside the container; not /tmp, which systemd may mount a tmpfs over.
WORK = "/opt/upgrade-check"
PLUGIN = """#!/bin/sh
echo "upslot started"
while :; do sleep 1; done
"""
SAMPLER = """#!/bin/sh
# one line every 20 ms: <unix time> <pids of upslot.sh>
while :; do
  p=
  for d in /proc/[0-9]*; do
    case "$(tr '\\0' ' ' < "$d/cmdline" 2>/dev/null)" in *upslot.sh*) p="$p${d#/proc/},";; esac
  done
  echo "$(date +%s.%N) $p"
  sleep 0.02
done
"""
FINGERPRINT = ("cd / && sha256sum /var/lib/serveslot/slots/up/slot.toml /var/lib/serveslot/slots/up/upslot.sh "
               "/etc/serveslot/trusted/upgrade.pub && ls /var/lib/serveslot/state/up")


def run(*cmd, check=True, timeout=900):
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
    if check and r.returncode != 0:
        raise RuntimeError(f"{' '.join(cmd)}: {(r.stdout + r.stderr).strip()[-800:]}")
    return (r.stdout + r.stderr).strip()


def ex(cmd, check=True, timeout=900):
    return run("docker", "exec", NAME, "sh", "-c", cmd, check=check, timeout=timeout)


def pkg_file(d, kind):
    arch = platform.machine()
    pat = {"deb": f"serveslot_*_{ {'x86_64': 'amd64', 'aarch64': 'arm64'}[arch] }.deb",
           "rpm": f"serveslot-*.{arch}.rpm"}[kind].replace(" ", "")
    files = sorted(Path(d).glob(pat))
    if len(files) != 1:
        raise SystemExit(f"{d}: expected one {pat}, found {[f.name for f in files]}")
    return files[0]


def version_of(f):
    m = re.match(r"serveslot[_-](\d+\.\d+\.\d+[^_-]*)", f.name)
    return m.group(1)


def install(kind, path, downgrade=False):
    name = f"{WORK}/{path.name}"
    run("docker", "cp", str(path), f"{NAME}:{name}")
    if kind == "deb":
        extra = "--allow-downgrades" if downgrade else ""
        return ex(f"DEBIAN_FRONTEND=noninteractive apt-get install -y -qq {extra} {name}", check=False)
    return ex(f"rpm -U {'--oldpackage' if downgrade else ''} {name}", check=False)


def state():
    pid = ex("systemctl show -p MainPID --value serveslotd", check=False)
    return {
        "active": ex("systemctl is-active serveslotd", check=False),
        "enabled": ex("systemctl is-enabled serveslotd", check=False),
        "main_pid": pid,
        "version": ex("serveslotd --version", check=False),
        "daemons": len([l for l in ex("for d in /proc/[0-9]*; do readlink $d/exe; done 2>/dev/null",
                                      check=False).splitlines() if l.endswith("/serveslotd")]),
        "fingerprint": ex(FINGERPRINT, check=False),
    }


def gap_ms(samples, old_pid):
    """(last time old plugin seen, first time a new plugin seen) -> ms."""
    last_old = first_new = None
    for line in samples.splitlines():
        parts = line.split(" ", 1)
        if len(parts) < 2:
            continue
        t, pids = float(parts[0]), [p for p in parts[1].split(",") if p.strip()]
        if old_pid in pids:
            last_old = t
        elif pids and last_old is not None and first_new is None:
            first_new = t
    if last_old is None or first_new is None:
        return None
    return round((first_new - last_old) * 1000, 1)


def move(kind, path, want, downgrade, before):
    old_plugin = ex("for d in /proc/[0-9]*; do grep -q upslot.sh $d/cmdline 2>/dev/null && echo ${d#/proc/}; done",
                    check=False).split()
    ex(f"rm -f {WORK}/samples; nohup {WORK}/sampler.sh > {WORK}/samples 2>/dev/null &", check=False)
    time.sleep(0.5)
    t0 = time.time()
    out = install(kind, path, downgrade)
    took = round(time.time() - t0, 2)
    for _ in range(100):  # the plugin comes back within the restart
        new = ex("for d in /proc/[0-9]*; do grep -q upslot.sh $d/cmdline 2>/dev/null && echo ${d#/proc/}; done",
                 check=False).split()
        if new and new != old_plugin:
            break
        time.sleep(0.1)
    time.sleep(0.5)
    ex("pkill -f sampler.sh || kill $(for d in /proc/[0-9]*; do grep -q sampler.sh $d/cmdline 2>/dev/null "
       "&& echo ${d#/proc/}; done) 2>/dev/null; true", check=False)
    samples = ex(f"cat {WORK}/samples", check=False)
    after = state()
    pkgv = ex("dpkg-query -W -f '${Version}' serveslot" if kind == "deb" else "rpm -q --qf '%{VERSION}' serveslot",
              check=False)
    checks = {
        "package version": pkgv == want,
        "serveslotd --version": after["version"] == f"serveslotd {want}",
        "service active and enabled": after["active"] == "active" and after["enabled"] == "enabled",
        "service restarted": after["main_pid"] not in ("", "0", before["main_pid"]),
        "one serveslotd": after["daemons"] == 1,
        "plugin back under a new pid": bool(new) and new != old_plugin,
        "plugin, manifest, state, keys kept": after["fingerprint"] == before["fingerprint"]
        and "upgrade.pub" in after["fingerprint"],
    }
    info = {"install_seconds": took, "plugin_gap_ms": gap_ms(samples, old_plugin[0] if old_plugin else ""),
            "old_plugin_pids": old_plugin, "new_plugin_pids": new, "before": before, "after": after,
            "package_output": out[-500:]}
    return checks, info, after


def check_kind(kind, old, new):
    image, dockerfile = IMAGES[kind]
    ctx = Path(f"/tmp/{image.split(':')[0]}")
    ctx.mkdir(exist_ok=True)
    (ctx / "Dockerfile").write_text(dockerfile)
    if subprocess.run(["docker", "image", "inspect", image], capture_output=True).returncode != 0:
        run("docker", "build", "-q", "-t", image, str(ctx), timeout=1800)
    run("docker", "rm", "-f", NAME, check=False)
    run("docker", "run", "-d", "--name", NAME, "--privileged", "--cgroupns=host",
        "-v", "/sys/fs/cgroup:/sys/fs/cgroup:rw", "--tmpfs", "/run", "--tmpfs", "/run/lock", image)
    try:
        for _ in range(150):
            if ex("systemctl is-system-running", check=False) in ("running", "degraded"):
                break
            time.sleep(0.1)
        ex(f"mkdir -p {WORK}")
        old_f, new_f = pkg_file(old, kind), pkg_file(new, kind)
        vo, vn = version_of(old_f), version_of(new_f)
        res = {"systemd": ex("systemctl --version | head -1"), "old": vo, "new": vn}
        out = install(kind, old_f)
        Path("/tmp/upslot.sh").write_text(PLUGIN)
        Path("/tmp/sampler.sh").write_text(SAMPLER)
        run("docker", "cp", "/tmp/sampler.sh", f"{NAME}:{WORK}/sampler.sh")
        ex(f"chmod 755 {WORK}/sampler.sh && mkdir -p /var/lib/serveslot/slots/up")
        run("docker", "cp", "/tmp/upslot.sh", f"{NAME}:/var/lib/serveslot/slots/up/upslot.sh")
        ex("chmod 755 /var/lib/serveslot/slots/up/upslot.sh && printf 'name = \"up\"\\nversion = \"1\"\\n"
           "exec = \"upslot.sh\"\\n' > /var/lib/serveslot/slots/up/slot.toml && "
           f"serveslotd keygen {WORK}/upgrade >/dev/null && cp {WORK}/upgrade.pub /etc/serveslot/trusted/upgrade.pub && "
           "systemctl enable --now serveslotd")
        for _ in range(100):
            if ex("ls /var/lib/serveslot/state/up 2>/dev/null", check=False):
                break
            time.sleep(0.1)
        before = state()
        res["install_old"] = {"output": out[-300:], "state": before}
        c_up, i_up, after = move(kind, new_f, vn, False, before)
        c_down, i_down, _ = move(kind, old_f, vo, True, after)
        res.update(upgrade=i_up, downgrade=i_down)
        checks = {f"{kind} upgrade {vo} -> {vn}: {k}": v for k, v in c_up.items()}
        checks.update({f"{kind} downgrade {vn} -> {vo}: {k}": v for k, v in c_down.items()})
        return checks, res
    finally:
        run("docker", "rm", "-f", NAME, check=False)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--old", required=True)
    ap.add_argument("--new", required=True)
    ap.add_argument("--kind", default="both", choices=["deb", "rpm", "both"])
    ap.add_argument("--out")
    a = ap.parse_args()
    ok, note = dc.ensure_docker()
    if not ok:
        sys.exit(f"docker: {note}")
    arch = platform.machine()
    tag = {"x86_64": "x86", "aarch64": "arm64"}.get(arch, arch)
    today = datetime.date.today().isoformat()
    out = Path(a.out or ROOT / f"results/{today}-{tag}-yukseltme.json")
    checks, details = {}, {}
    for kind in (["deb", "rpm"] if a.kind == "both" else [a.kind]):
        try:
            c, d = check_kind(kind, a.old, a.new)
        except Exception as e:  # a crashed check fails its kind
            c, d = {f"{kind}: check ran": False}, {"error": str(e)[-1000:]}
        checks.update(c)
        details[kind] = d
    for k, v in checks.items():
        print(f"{'ok  ' if v else 'FAIL'}  {k}")
    for kind, d in details.items():
        for m in ("upgrade", "downgrade"):
            if m in d:
                print(f"      {kind} {m}: plugin gap {d[m]['plugin_gap_ms']} ms, package step {d[m]['install_seconds']} s")
    passed = all(checks.values())
    cpu = run("sh", "-c", "grep -m1 'model name' /proc/cpuinfo | cut -d: -f2", check=False)
    res = {"check": "upgrade and downgrade under a running service", "date": today, "passed": passed,
           "machine": {"arch": arch, "kernel": platform.release(), "cpu": cpu.strip() or None},
           "checks": checks, "details": details}
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(res, indent=1) + "\n")
    print("upgrade check:", "PASSED" if passed else "FAILED", "->", out)
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
