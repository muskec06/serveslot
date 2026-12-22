# Releasing Serveslot

How a Serveslot release is cut, signed, checked and, if needed, withdrawn.
Publishing is always a person's decision: the pipeline only ever makes a
**draft**. Linux packages only for now (macOS and Windows packages come
later).

The pieces:

- `.github/workflows/release.yml`: builds `.deb`, `.rpm` and `.tar.gz` for
  x86_64 and aarch64 twice (the two builds must match byte for byte),
  install-checks them on five distributions, signs `SHA256SUMS-linux-<arch>`
  and puts everything on a draft GitHub Release.
- `scripts/release_rehearsal.py`: checks a signed `dist/` the way a user and
  an attacker would meet it (every package verifies; a changed package, an
  edited checksum line, an out-of-scope key and an untrusted key are all
  refused).
- `packaging/release-keys/`: the public key(s) users trust for releases.

## 1. The release key (once)

Make the key on an offline machine you control, never in CI and never on a
shared server. Give it the runtime scope **only**: a key that signs releases
should not also be able to sign plugins (use a separate key for those).

```
serveslotd keygen serveslot-release --comment "Serveslot release key" --allow serveslotd
```

This writes `serveslot-release.key` (secret, mode 0600) and
`serveslot-release.pub`. A key without `--allow serveslotd`, including one
with `--allow '*'`, cannot sign the runtime: `verify-sums` refuses it.

Keep the secret key:

- in two offline copies (for example an encrypted USB stick and a printed
  copy of the one-line file in a safe);
- out of git, chat, e-mail and cloud drives.

Then, from the offline machine or by moving only what is needed:

```
gh secret set SERVESLOT_RELEASE_KEY < serveslot-release.key
cp serveslot-release.pub packaging/release-keys/
git add packaging/release-keys/ && git commit -m "Add release public key"
```

Commit the `.pub` first or together with the secret: a run that finds the
secret but not its public key (with `allow serveslotd`) in
`packaging/release-keys/` stops without a draft.

Only the `sign` job of `release.yml` gets the secret. That job installs
nothing and runs nothing the build produced, neither a dependency's build
script nor the new `serveslotd`: `scripts/sign_release.py` signs with Python
and the runner's OpenSSL. The jobs that build and check the packages never
see the key. Anyone who can push a workflow to this repository can still
reach the secret, so keep write access narrow.

## 2. Rehearse

Before the first real release, and after any change to signing, run the
rehearsal. It uses a throwaway key made inside the run (never uploaded),
runs every check of a real release and makes **no** draft:

```
gh workflow run release.yml -f tag=v0.1.0-rc.1 -f rehearse=true
```

The `verify` job writes `yayin-provasi-<arch>.json` into the artifact
`release-verify`; all checks must say `passed`. On every push `linux.yml`
runs the same checks with a CI key and compares the signature of
`sign_release.py` with that of `serveslotd sign-sums`, byte for byte.

## 3. Release candidate

1. `main` is green (`bash scripts/check.sh`, CI on all platforms).
2. `CHANGELOG.md` has a `## [X.Y.Z]` section; `Cargo.toml` says `X.Y.Z`.
3. Run the pipeline with an rc tag (no git tag is created):

   ```
   gh workflow run release.yml -f tag=vX.Y.Z-rc.N
   ```

4. With `SERVESLOT_RELEASE_KEY` set and the `.pub` in
   `packaging/release-keys/`, the `sign` job signs both checksum files once
   the builds match and install, and the `verify` job runs
   `release_rehearsal.py` against the real public key
   (`yayin-imza-<arch>.json` in the artifact `release-verify`). Without the secret the run warns
   and the draft is unsigned: do not publish such a draft.
5. The `gate` job installs the draft's packages on real runners
   (`scripts/gate_faz4.py`).
6. Download the draft's assets and check them yourself:

   ```
   serveslotd verify-sums SHA256SUMS-linux-x86_64 --trust packaging/release-keys
   ```

Re-running with the same rc tag replaces the old draft; a published release
is never overwritten.

## 4. Release

When an rc is good, run the pipeline again from the **same commit** with
the final tag, or push the tag itself:

```
git tag -s vX.Y.Z <commit> -m "Serveslot vX.Y.Z" && git push origin vX.Y.Z
```

Check the draft (all assets present, signatures verify, notes match the
changelog), then publish it in the GitHub web UI. Publishing creates the
release page users download from; nothing else is published (no crates.io,
PyPI or package repository today).

## 5. Withdraw a release

If a published release is broken or a package is suspect:

1. Mark it as such at once: edit the release, set it to pre-release and put
   a warning at the top of its notes. Do not delete it silently; users
   need to see why.
2. If an asset is malicious or the build was compromised, delete the assets
   (or the release) and say so in `SECURITY.md`'s advisory channel.
3. Fix on `main`, cut `vX.Y.(Z+1)`. Version numbers are never reused: a
   withdrawn `vX.Y.Z` stays withdrawn.

Servers that installed the bad version roll back with the package manager
(`docs/INSTALL.md`, "4. Upgrade": `apt-get install --allow-downgrades`, `dnf downgrade`).

## 6. Rotate or revoke the key

Rotate on a schedule you choose (for example yearly) and at once if the
secret key may have leaked.

1. Make a new key as in step 1.
2. Add the new `.pub` to `packaging/release-keys/` next to the old one and
   replace the `SERVESLOT_RELEASE_KEY` secret.
3. Release with the new key. Users who still have only the old `.pub` must
   fetch the new one from the repository (over HTTPS, from a commit they
   trust).
4. Remove the old `.pub` once one release has gone out with the new key.

If the key **leaked**: remove its `.pub` from `packaging/release-keys/` at
once, replace the secret, say which key id is revoked in a security
advisory, and re-sign the latest release's checksums with the new key
(`serveslotd sign-sums SHA256SUMS-linux-<arch> --sign new.key`, replace the
`.sig` assets). `verify-sums` prints the key id that signed (`signed:
<id>`), so users can tell old signatures apart.
