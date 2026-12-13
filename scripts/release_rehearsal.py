#!/usr/bin/env python3
"""Signed-release rehearsal (faz-10/03).

Checks a packaged and signed `dist/` the way a user and an attacker would
meet it, using only `serveslotd verify-sums`:

  * every package verifies on its own against the trusted key;
  * a package changed by one byte is rejected;
  * a SHA256SUMS line changed after signing is rejected;
  * a signature by a key outside the runtime scope (`--allow '*'`, i.e.
    every plugin but not `serveslotd`) is rejected even though that key is
    trusted;
  * a signature by an untrusted key is rejected.

All work happens on copies in a temporary folder; the extra keys are made
there and deleted with it. Writes a JSON result.

    python3 scripts/release_rehearsal.py --bin target/release/serveslotd \
        --dist dist --trust /tmp/k --arch x86_64 --out yayin-provasi.json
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


def run(cmd):
    p = subprocess.run(cmd, capture_output=True, text=True)
    return p.returncode, (p.stdout + p.stderr).strip()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True, help="serveslotd binary")
    ap.add_argument("--dist", required=True, help="folder with SHA256SUMS-linux-<arch>{,.sig} and packages")
    ap.add_argument("--trust", required=True, help="folder holding the signing key's .pub")
    ap.add_argument("--arch", default=platform.machine())
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    exe = os.path.abspath(a.bin)
    sums_name = f"SHA256SUMS-linux-{a.arch}"
    sums = os.path.join(a.dist, sums_name)
    with open(sums) as f:
        lines = [l for l in f.read().splitlines() if l.strip()]
    files = [l.split(None, 1)[1].lstrip("*") for l in lines]
    checks = []

    def check(name, cmd, want_ok, expect=None):
        t = time.time()
        code, out = run(cmd)
        ok = (code == 0) == want_ok and (expect is None or expect in out)
        checks.append({"check": name, "expect": "accept" if want_ok else "reject",
                       "exit": code, "passed": ok, "output": out[-300:],
                       "seconds": round(time.time() - t, 2)})
        print(f"{'OK  ' if ok else 'FAIL'} {name}: {out.splitlines()[-1] if out else code}")
        return ok

    def fresh(tmp, tag, only=None):
        d = os.path.join(tmp, tag)
        os.makedirs(d)
        for n in [sums_name, sums_name + ".sig"] + (files if only is None else [only]):
            shutil.copy(os.path.join(a.dist, n), d)
        return os.path.join(d, sums_name)

    with tempfile.TemporaryDirectory() as tmp:
        check("whole release", [exe, "verify-sums", sums, "--trust", a.trust], True, "ok ")
        for n in files:
            check(f"package {n}", [exe, "verify-sums", fresh(tmp, "one-" + n, n), "--trust", a.trust],
                  True, f"ok {n} ")
        # One byte of the largest package changed.
        big = max(files, key=lambda n: os.path.getsize(os.path.join(a.dist, n)))
        s = fresh(tmp, "tampered", big)
        with open(os.path.join(tmp, "tampered", big), "r+b") as f:
            f.seek(os.path.getsize(f.name) // 2)
            b = f.read(1)
            f.seek(-1, 1)
            f.write(bytes([b[0] ^ 1]))
        check(f"tampered package {big}", [exe, "verify-sums", s, "--trust", a.trust], False,
              "checksum does not match")
        # A SUMS line edited after signing (an attacker swapping a hash).
        s = fresh(tmp, "edited")
        with open(s) as f:
            text = f.read()
        with open(s, "w") as f:
            f.write(text.replace(lines[0][:8], "00000000", 1))
        check("edited SHA256SUMS", [exe, "verify-sums", s, "--trust", a.trust], False, "not valid")
        # Keys for the negative cases.
        keys = os.path.join(tmp, "keys")
        os.makedirs(keys)
        for name, allow in (("plugins", "*"), ("stranger", "serveslotd")):
            code, out = run([exe, "keygen", os.path.join(keys, name), "--comment",
                             f"rehearsal {name}", "--allow", allow])
            if code:
                sys.exit(f"keygen {name}: {out}")
        # Trusted, but only for plugins: may not sign the runtime.
        s = fresh(tmp, "scope")
        run([exe, "sign-sums", s, "--sign", os.path.join(keys, "plugins.key")])
        tdir = os.path.join(tmp, "trust-scope")
        os.makedirs(tdir)
        shutil.copy(os.path.join(keys, "plugins.pub"), tdir)
        for p in os.listdir(a.trust):
            if p.endswith(".pub"):
                shutil.copy(os.path.join(a.trust, p), tdir)
        check("out-of-scope key (allow *)", [exe, "verify-sums", s, "--trust", tdir], False, "not valid")
        # Right scope, but nobody trusts it.
        s = fresh(tmp, "stranger")
        run([exe, "sign-sums", s, "--sign", os.path.join(keys, "stranger.key")])
        check("untrusted key", [exe, "verify-sums", s, "--trust", a.trust], False, "not valid")

    res = {
        "check": "release-rehearsal",
        "arch": a.arch,
        "os": platform.platform(),
        "binary": exe,
        "packages": files,
        "packages_verified": sum(c["passed"] for c in checks if c["check"].startswith("package ")),
        "checks": checks,
        "passed": all(c["passed"] for c in checks) and len(files) > 0,
    }
    with open(a.out, "w") as f:
        json.dump(res, f, indent=1)
    print(("PASS" if res["passed"] else "FAIL"), f"{res['packages_verified']}/{len(files)} packages,",
          f"{sum(c['passed'] for c in checks)}/{len(checks)} checks")
    sys.exit(0 if res["passed"] else 1)


if __name__ == "__main__":
    main()
