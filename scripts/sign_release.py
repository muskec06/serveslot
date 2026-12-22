#!/usr/bin/env python3
"""Signs a release's SHA256SUMS files without running anything the build
produced (release.yml, job `sign`).

The release key must never meet third-party code: a dependency's build
script could read it from the build step, and a tampered build could read it
from inside `serveslotd sign-sums`. This script needs only Python and the
system's OpenSSL (3.0 or later) and writes the same bytes as
`serveslotd sign-sums` (linux.yml compares the two on every push).

For each SHA256SUMS file it checks the listed packages next to it, signs,
checks the signature and writes <file>.sig. The key comes from the
environment variable SERVESLOT_RELEASE_KEY (the text of a `serveslotd keygen`
.key file) and its public key must be in --trust with `allow serveslotd`.

  python3 scripts/sign_release.py --trust packaging/release-keys <SHA256SUMS>...
  python3 scripts/sign_release.py --rehearse <pub-file> <SHA256SUMS>...

--rehearse makes a throwaway key, writes only its public half to <pub-file>
and ignores SERVESLOT_RELEASE_KEY.
"""

import argparse
import hashlib
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

DOMAIN = b"serveslot release sums v1\n"  # RELEASE_DOMAIN in serveslot-core sign.rs
SECRET_TAG = "serveslot-secret-key-v1"
PUBLIC_TAG = "serveslot-public-key-v1"
PKCS8 = bytes.fromhex("302e020100300506032b657004220420")  # RFC 8410, then the 32-byte seed


def die(msg):
    sys.exit(f"sign_release: {msg}")


def openssl(*args):
    r = subprocess.run(["openssl", *map(str, args)], capture_output=True)
    if r.returncode:
        die(f"openssl {args[0]}: {r.stderr.decode(errors='replace').strip()[-300:]}")
    return r.stdout


def parse_secret(text):
    m = re.fullmatch(rf"{SECRET_TAG}\s+([0-9a-fA-F]{{64}})", text.strip())
    if not m:
        die("SERVESLOT_RELEASE_KEY is not the text of a serveslotd .key file")
    return bytes.fromhex(m.group(1))


def trusted_for_runtime(folder, public):
    """Whether a .pub in `folder` holds this key with `allow serveslotd`."""
    for p in sorted(Path(folder).glob("*.pub")):
        lines = [x.split() for x in p.read_text().splitlines() if x.strip() and not x.lstrip().startswith("#")]
        if lines and lines[0][:2] == [PUBLIC_TAG, public.hex()]:
            return any(x[0] == "allow" and "serveslotd" in x[1:] for x in lines[1:])
    return False


def check_files(sums):
    names = []
    for line in sums.read_text().splitlines():
        m = re.fullmatch(r"([0-9a-f]{64}) [ *]([^/\\.][^/\\]*)", line)
        if not m:
            die(f"{sums}: bad line {line!r}")
        f = sums.parent / m.group(2)
        if not f.is_file() or hashlib.sha256(f.read_bytes()).hexdigest() != m.group(1):
            die(f"{f}: missing or its checksum does not match")
        names.append(m.group(2))
    if not names:
        die(f"{sums}: lists no files")
    return names


def main():
    ap = argparse.ArgumentParser()
    how = ap.add_mutually_exclusive_group(required=True)
    how.add_argument("--trust", type=Path, help="folder that must hold the key's .pub")
    how.add_argument("--rehearse", type=Path, metavar="PUB", help="throwaway key; write its public half here")
    ap.add_argument("sums", type=Path, nargs="+")
    a = ap.parse_args()
    secret = os.environ.pop("SERVESLOT_RELEASE_KEY", "")  # not passed on to openssl
    seed = os.urandom(32) if a.rehearse else parse_secret(secret)
    with tempfile.TemporaryDirectory() as tmp:  # mode 0700
        key, pub, msg, raw = (Path(tmp) / n for n in ("key.der", "pub.der", "msg", "sig"))
        key.write_bytes(PKCS8 + seed)
        openssl("pkey", "-inform", "DER", "-in", key, "-pubout", "-outform", "DER", "-out", pub)
        public = pub.read_bytes()[-32:]
        if a.rehearse:
            a.rehearse.write_text(f"{PUBLIC_TAG} {public.hex()} Serveslot release rehearsal\nallow serveslotd\n")
        elif not trusted_for_runtime(a.trust, public):
            die(f"no .pub in {a.trust} holds key {public.hex()[:16]} with `allow serveslotd`: "
                "commit the public key first (docs/RELEASING.md)")
        for sums in a.sums:
            names = check_files(sums)
            msg.write_bytes(DOMAIN + sums.read_bytes())
            openssl("pkeyutl", "-sign", "-rawin", "-keyform", "DER", "-inkey", key, "-in", msg, "-out", raw)
            openssl("pkeyutl", "-verify", "-rawin", "-pubin", "-keyform", "DER", "-inkey", pub, "-in", msg,
                    "-sigfile", raw)
            out = sums.with_name(sums.name + ".sig")
            out.write_text(f"ed25519 {public.hex()} {raw.read_bytes().hex()}\n")
            print(f"signed {sums.name} ({len(names)} packages) with key {public.hex()[:16]}")


if __name__ == "__main__":
    main()
