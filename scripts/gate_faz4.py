#!/usr/bin/env python3
"""Phase 4 gate (faz-4/08a): can a user install the released Linux packages
and run Serveslot from them? (Linux only for now: D-055.)

Runs as a normal user with passwordless sudo on a clean machine that boots
systemd (CI: the `gate` job of .github/workflows/release.yml on GitHub's
ubuntu-24.04 and ubuntu-24.04-arm runners), with the draft release's files
in --pkg. Criteria (docs/steps/faz-4/08-faz4-kapisi.md):
  1. release: SHA256SUMS-linux-<arch> matches every package of this
     architecture; a .sig, if there is one, verifies against
     packaging/release-keys (an unsigned draft is reported, not failed);
  2. install: the .deb installs with apt, `serveslotd --version` is the
     workspace version, files and folders are where docs/INSTALL.md says;
  3. polyglot: a Rust source, a C relay (packaged serveslot_plugin.h), a
     Python relay (packaged serveslot_plugin.py) and a Rust sink pass 200
     records through the packaged serveslotd without loss;
  4. service: the packaged unit starts (Type=notify), reports its plugins,
     sends plugin output to the journal under the plugin's name;
  5. crash isolation: under the service, a plugin that keeps crashing is
     restarted while its neighbour keeps its pid;
  6. signed packages: a signed plugin installs into the running service, a
     crashing second version is rolled back, an untrusted signer is refused;
  7. removal: `apt-get purge` stops the service and leaves no files,
     folders, unit links, cgroup or processes;
  8. license and advisory audit clean, THIRD_PARTY_NOTICES.md current;
  9. docs: docs/INSTALL.md runs as written (scripts/install_doc_check.sh)
     and the Unix doc blocks run on a clean clone (scripts/doc_check.py).
The gate passes only when every criterion passes.

usage: python3 scripts/gate_faz4.py --pkg <dir> --stage <serveslot-stage> [--out results/<date>-<arch>-gate-faz4.json]
"""

import argparse
import datetime
import json
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
UNIT = "serveslotd.service"
SLOTS = Path("/var/lib/serveslot/slots")


def sh(cmd, root=False, check=False, timeout=600):
    """Runs a bash command (as root with sudo); returns (rc, output)."""
    full = ["sudo", "bash", "-c", cmd] if root else ["bash", "-c", cmd]
    r = subprocess.run(full, capture_output=True, text=True, timeout=timeout)
    out = (r.stdout + r.stderr).strip()
    if check and r.returncode != 0:
        raise RuntimeError(f"{cmd}: {out[-800:]}")
    return r.returncode, out


def programs(names):
    """pids whose program (argv[0] file name) is one of names."""
    found = []
    for c in Path("/proc").glob("[0-9]*/cmdline"):
        try:
            argv0 = c.read_bytes().split(b"\0")[0].decode(errors="replace")
        except OSError:
            continue
        if Path(argv0).name in names:
            found.append(int(c.parent.name))
    return found


def running_under(folder):
    """True if a process was started from an executable inside folder
    (argv[0]; /proc/<pid>/exe of a plugin user's process is not readable)."""
    for c in Path("/proc").glob("[0-9]*/cmdline"):
        try:
            argv0 = c.read_bytes().split(b"\0")[0].decode(errors="replace")
        except OSError:
            continue
        if argv0.startswith(str(folder) + "/"):
            return True
    return False


def procs(pattern):
    """pids whose command line matches the regex."""
    found = []
    for c in Path("/proc").glob("[0-9]*/cmdline"):
        try:
            line = c.read_bytes().replace(b"\0", b" ").decode(errors="replace")
        except OSError:
            continue
        if re.search(pattern, line):
            found.append(int(c.parent.name))
    return found


def wait(pred, seconds):
    end = time.time() + seconds
    while time.time() < end:
        if pred():
            return True
        time.sleep(0.2)
    return pred()


def slot(dirname, toml, files=()):
    """Writes a plugin folder under /var/lib/serveslot/slots (root-owned, 755)."""
    tmp = Path(tempfile.mkdtemp())
    (tmp / "slot.toml").write_text(toml)
    for f in files:
        shutil.copy(f, tmp / Path(f).name)
    sh(f"rm -rf {SLOTS / dirname} && cp -r {tmp} {SLOTS / dirname} && chmod -R a+rX {SLOTS / dirname}",
       root=True, check=True)
    shutil.rmtree(tmp)


def c_release(pkg, arch, info):
    sums = pkg / f"SHA256SUMS-linux-{arch}"
    rc, out = sh(f"cd {pkg} && sha256sum -c {sums.name}")
    info["sha256sum"] = out
    info["signed"] = (pkg / f"{sums.name}.sig").exists()
    files = [l.split()[-1] for l in sums.read_text().splitlines() if l.strip()]
    kinds = {k: any(f.endswith(k) for f in files) for k in (".deb", ".rpm", ".tar.gz")}
    info["files"] = files
    return rc == 0 and all(kinds.values())


def c_signature(pkg, arch, info):
    """After install: verify the .sig with the packaged serveslotd, if signed."""
    sig = pkg / f"SHA256SUMS-linux-{arch}.sig"
    if not sig.exists():
        info["signature"] = "unsigned draft (no SERVESLOT_RELEASE_KEY): not checked"
        return True
    rc, out = sh(f"serveslotd verify-sums {pkg}/SHA256SUMS-linux-{arch} --trust {ROOT}/packaging/release-keys")
    info["signature"] = out
    return rc == 0


def c_install(pkg, version, info):
    debs = sorted(pkg.glob("serveslot_*.deb"))
    arch_deb = {"x86_64": "amd64", "aarch64": "arm64"}[platform.machine()]
    deb = next(d for d in debs if d.name.endswith(f"_{arch_deb}.deb"))
    rc, out = sh(f"DEBIAN_FRONTEND=noninteractive apt-get install -y -qq {deb}", root=True, timeout=900)
    info["apt"] = out[-400:]
    _, ver = sh("serveslotd --version")
    info["version"] = ver
    want = ["/usr/bin/serveslotd", f"/usr/lib/systemd/system/{UNIT}", "/usr/include/serveslot.h",
            "/usr/include/serveslot_plugin.h", "/usr/lib/python3/dist-packages/serveslot_plugin.py",
            "/var/lib/serveslot/slots", "/var/lib/serveslot/state", "/etc/serveslot/trusted"]
    missing = [p for p in want if not Path(p).exists()]
    _, lib = sh("ls /usr/lib/*/libserveslot.so")
    info["missing"] = missing
    info["library"] = lib
    return rc == 0 and ver == f"serveslotd {version}" and not missing and lib.endswith("libserveslot.so")


def c_polyglot(stage, info):
    w = Path(tempfile.mkdtemp(prefix="gate4-"))
    for d in ("slots/src", "slots/crelay", "slots/pyrelay", "slots/sink", "out"):
        (w / d).mkdir(parents=True)
    rc, out = sh(f"cc -O2 -o {w}/slots/crelay/relay {ROOT}/examples/polyglot/relay.c")  # packaged header
    info["cc"] = out
    shutil.copy(ROOT / "examples/polyglot/relay.py", w / "slots/pyrelay/relay.py")
    shutil.copy("/usr/lib/python3/dist-packages/serveslot_plugin.py", w / "slots/pyrelay/")
    for d in ("src", "sink"):
        shutil.copy(stage, w / f"slots/{d}/serveslot-stage")

    def topic(kind, name):
        return f'[[{kind}]]\ntopic = "{name}"\nrecord_size = 4096\n\n'

    (w / "slots/src/slot.toml").write_text(
        'name = "src"\nversion = "1"\nexec = "serveslot-stage"\n'
        'args = ["src", "4096", "2000", "--topic", "in"]\n\n' + topic("publish", "in"))
    (w / "slots/crelay/slot.toml").write_text(
        'name = "crelay"\nversion = "1"\nexec = "relay"\nargs = ["in", "c", "16", "0xC1"]\n\n'
        + topic("subscribe", "in") + topic("publish", "c"))
    (w / "slots/pyrelay/slot.toml").write_text(
        'name = "pyrelay"\nversion = "1"\nexec = "relay.py"\nargs = ["c", "py", "17", "0xB2"]\n\n'
        + topic("subscribe", "c") + topic("publish", "py"))
    (w / "slots/sink/slot.toml").write_text(
        'name = "sink"\nversion = "1"\nexec = "serveslot-stage"\n'
        f'args = ["sink", "4096", "200", "{w}/out/r.json", "--topic", "py"]\n\n'
        f'[needs]\nwrite = ["{w}/out"]\n\n' + topic("subscribe", "py"))
    sh(f"chmod -R a+rX {w} && chmod 777 {w}/out", check=True)
    rc, out = sh(f"cd {w} && serveslotd check slots && "
                 f"(timeout 30 serveslotd run slots --state-dir state > daemon.log 2>&1 & pid=$!; "
                 f"for _ in $(seq 200); do [ -s out/r.json ] && break; sleep 0.1; done; "
                 f"kill -TERM $pid; wait; cat out/r.json)", root=True, timeout=120)
    info["output"] = out[-600:]
    m = re.search(r"\{.*\}", out, re.S)
    try:
        r = json.loads(m.group(0)) if m else {}
    except ValueError:
        r = {}
    info["result"] = r
    sh(f"rm -rf {w}", root=True)
    return r.get("records") == 200 and r.get("lost") == 0 and r.get("bad") == 0 \
        and str(r.get("tags", "")).startswith("c1b2")


def c_service_and_isolation(stage, info):
    slot("steady", 'name = "steady"\nversion = "1"\nexec = "serveslot-stage"\nargs = ["ticker", "300"]\n', [stage])
    slot("crasher", 'name = "crasher"\nversion = "1"\nexec = "serveslot-stage"\nargs = ["crash", "300"]\n', [stage])
    rc, out = sh(f"systemctl enable --now {UNIT}", root=True, timeout=60)
    info["start"] = out
    active = sh(f"systemctl is-active {UNIT}")[1] == "active"
    up = wait(lambda: procs(r"serveslot-stage ticker"), 10)
    status = sh(f"systemctl show -p StatusText --value {UNIT}")[1]
    info["status_text"] = status
    steady0 = procs(r"serveslot-stage ticker")
    crash_pids = set()
    end = time.time() + 5
    while time.time() < end:
        crash_pids.update(procs(r"serveslot-stage crash"))
        time.sleep(0.05)
    steady1 = procs(r"serveslot-stage ticker")
    _, journal = sh("journalctl -t steady --no-pager -n 5 -o cat", root=True)
    info.update(steady_pids=[steady0, steady1], crasher_pids_seen=len(crash_pids), journal_steady=journal[-300:])
    service = active and bool(up) and "running" in status and bool(journal.strip())
    isolation = bool(steady0) and steady0 == steady1 and len(crash_pids) >= 2
    return service, isolation


def c_signed(stage, info):
    tmp = Path(tempfile.mkdtemp(prefix="gate4-pkg-"))
    sh(f"cd {tmp} && serveslotd keygen release && serveslotd keygen other", check=True)
    sh(f"cp {tmp}/release.pub /etc/serveslot/trusted/gate.pub", root=True, check=True)
    files = {}
    for version, args, key in (("1", '["ticker", "300"]', "release"), ("2", '["crash", "100"]', "release"),
                               ("3", '["ticker", "300"]', "other")):
        d = tmp / f"pkg-{version}"
        d.mkdir()
        (d / "slot.toml").write_text(f'name = "pkg"\nversion = "{version}"\nexec = "serveslot-stage"\n'
                                     f'args = {args}\n\n[health]\nstable_seconds = 3\n')
        f = tmp / f"pkg-{version}.slot"
        sh(f"serveslotd pack {d} -o {f} --bin {stage} --sign {tmp}/{key}.key", check=True)
        files[version] = f
    upd = SLOTS / "pkg/update.json"

    def update():
        return sh(f"cat {upd}", root=True)[1] if sh(f"test -e {upd}", root=True)[0] == 0 else ""

    rc1, out1 = sh(f"serveslotd install {files['1']}", root=True)
    # A first install is not a switch: no update.json yet, the plugin just starts.
    ok1 = wait(lambda: sh(f"ls {SLOTS}/pkg/current/", root=True)[0] == 0 and running_under(SLOTS / "pkg"), 20)
    info["install_v1"] = out1
    info["v1_running"] = ok1
    rc2, out2 = sh(f"serveslotd install {files['2']}", root=True)
    rolled = wait(lambda: "rolled_back" in update(), 30)
    info["install_v2"] = out2
    info["update_json"] = update()
    _, cur = sh(f"readlink {SLOTS}/pkg/current", root=True)
    info["current"] = cur
    rc3, out3 = sh(f"serveslotd install {files['3']}", root=True)
    info["install_untrusted"] = out3
    shutil.rmtree(tmp)
    return rc1 == 0 and ok1 and rc2 == 0 and rolled and cur.rstrip("/").endswith("1") and rc3 != 0 \
        and "trusted" in out3


def c_remove(info):
    rc, out = sh("DEBIAN_FRONTEND=noninteractive apt-get purge -y -qq serveslot", root=True, timeout=300)
    info["purge"] = out[-400:]
    time.sleep(1)
    left = [p for p in ("/usr/bin/serveslotd", f"/usr/lib/systemd/system/{UNIT}", "/var/lib/serveslot",
                        "/etc/serveslot", f"/etc/systemd/system/multi-user.target.wants/{UNIT}",
                        f"/sys/fs/cgroup/system.slice/{UNIT}", "/usr/include/serveslot.h")
            if Path(p).exists()]
    _, libs = sh("ls /usr/lib/*/libserveslot.so 2>/dev/null")
    running = programs({"serveslotd", "serveslot-stage", "relay", "relay.py"})
    known = sh(f"systemctl cat {UNIT}")[0] == 0
    dpkg = sh("dpkg -s serveslot")[0] == 0
    info.update(left=left, libs=libs, processes=running, unit_known=known, dpkg_installed=dpkg)
    return rc == 0 and not left and not libs and not running and not known and not dpkg


def c_audit(info):
    tmp = Path(tempfile.mkdtemp())
    rc, out = sh(f"python3 {ROOT}/scripts/license_audit.py --out {tmp}/a.json --notices {tmp}/n.md", timeout=300)
    same = (tmp / "n.md").exists() and (tmp / "n.md").read_text() == (ROOT / "THIRD_PARTY_NOTICES.md").read_text()
    info.update(output=out, notices_current=same)
    shutil.rmtree(tmp)
    return rc == 0 and same


def c_docs(pkg, arch, info):
    # What a user downloads: this architecture's files only (docs/INSTALL.md 1.).
    mine = Path(tempfile.mkdtemp(prefix="gate4-dl-"))
    sums = pkg / f"SHA256SUMS-linux-{arch}"
    for f in [sums] + [pkg / l.split()[-1] for l in sums.read_text().splitlines() if l.strip()]:
        shutil.copy(f, mine)
    sh(f"chmod -R a+rX {mine}")
    rc1, out1 = sh(f"sh {ROOT}/scripts/install_doc_check.sh deb {mine}", root=True, timeout=900)
    shutil.rmtree(mine)
    rc2, out2 = sh(f"python3 {ROOT}/scripts/doc_check.py", timeout=1800)
    info.update(install_doc=out1, doc_check=out2[-800:])
    return rc1 == 0 and rc2 == 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--pkg", required=True, type=Path)
    ap.add_argument("--stage", required=True, type=Path)
    ap.add_argument("--tag", default="")
    ap.add_argument("--out")
    a = ap.parse_args()
    arch = platform.machine()
    tag = {"x86_64": "x86", "aarch64": "arm64"}.get(arch, arch)
    today = datetime.date.today().isoformat()
    out = Path(a.out or ROOT / f"results/{today}-{tag}-gate-faz4.json")
    version = re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text(), re.M).group(1)
    pkg, stage = a.pkg.resolve(), a.stage.resolve()
    info, crit = {}, {}

    def run(name, fn, *args):
        info[name] = {}
        try:
            v = fn(*args, info[name])
        except Exception as e:  # a crashed check is a failed criterion
            info[name]["error"] = str(e)[-800:]
            v = False
        print(f"{'ok  ' if v is True else 'FAIL' if v is False else '    '}  {name}", flush=True)
        return v

    crit["1 release checksums match"] = run("release", c_release, pkg, arch)
    crit["2 .deb installs as documented"] = run("install", c_install, pkg, version)
    crit["1 release signature (if signed)"] = run("signature", c_signature, pkg, arch)
    crit["3 C, Python, Rust plugins under the packaged serveslotd"] = run("polyglot", c_polyglot, stage)
    pair = run("service", lambda i: c_service_and_isolation(stage, i))
    if isinstance(pair, tuple):
        crit["4 systemd service (notify, status, journal)"], crit["5 crash isolation under the service"] = pair
    else:
        crit["4 systemd service (notify, status, journal)"] = crit["5 crash isolation under the service"] = False
    crit["6 signed install, rollback, untrusted refused"] = run("signed", c_signed, stage)
    crit["7 purge leaves nothing"] = run("remove", c_remove)
    crit["8 license and advisory audit"] = run("audit", c_audit)
    crit["9 docs as written (INSTALL.md, clean clone)"] = run("docs", c_docs, pkg, arch)
    passed = all(crit.values())
    for k, v in crit.items():
        print(f"{'ok  ' if v else 'FAIL'}  {k}")
    print("gate faz-4:", "PASSED" if passed else "FAILED")
    _, kernel = sh("uname -r")
    _, osname = sh(". /etc/os-release && echo $PRETTY_NAME")
    _, cpu = sh("grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 || true")
    res = {"gate": "faz-4", "date": today, "tag": a.tag, "version": version, "passed": passed,
           "machine": {"arch": arch, "os": osname, "kernel": kernel, "cpu": cpu.strip() or None},
           "signed": info.get("release", {}).get("signed"), "criteria": crit, "details": info}
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(res, indent=1, default=str) + "\n")
    print("wrote", out)
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
