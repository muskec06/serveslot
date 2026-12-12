# `.slot` packages

One file carries a plugin for every architecture, like a multi-arch
container image but without layers, a registry or a daemon.

```sh
serveslotd keygen release            # release.key (secret, mode 600) + release.pub
serveslotd pack meter/ -o meter.slot --sign release.key \
    --bin out/aarch64/meter --bin out/armv7/meter --bin out/x86_64/meter --bin out/i686/meter
serveslotd inspect meter.slot
# on the device: release.pub in /etc/serveslot/trusted/
serveslotd unpack meter.slot /var/lib/serveslot/plugins/meter   # picks this machine's binary
```

## Layout

An uncompressed ustar archive (readable with `tar -tvf`) with these
members, in this order:

| Member | Content |
| --- | --- |
| `slot.toml` | the manifest; `exec` must be a plain file name |
| `bin/<arch>/<exec>` | one per architecture: `aarch64`, `armv7`, `x86_64`, `i686`, or `any` (scripts) |
| `data/<path>` | other files of the plugin folder, unpacked next to `slot.toml` |
| `data/arch/<arch>/<path>` | files for one architecture (e.g. bundled libraries), unpacked only on that architecture |
| `SHA256SUMS` | `<sha256 hex>  <member>` for every other member, sorted by name |
| `SIGNATURE` | optional, last: `ed25519 <public key hex> <signature hex>`, one line per signer |

The architecture of each `--bin` is read from its ELF header (machine and
class, little-endian only); a file without an ELF header is `any`.
Without `--bin`, `pack` uses `<folder>/<exec>`. Packing is reproducible:
member order is fixed, and owner and time fields are zero.

## Unpacking

`unpack` chooses, unless `--arch` is given, the first binary this runtime
can run: its own architecture, then the 32-bit one its kernel usually also
runs (`i686` on `x86_64`, `armv7` on `aarch64`), then `any`. The chosen
binary is written as `<dest>/<exec>` (mode 755), `data/x` as `<dest>/x`.

## What a reader refuses

- any member type but a regular file (links, devices, directories, pax);
- names that are absolute, contain `..`, `.`, empty parts or `\`, are not
  UTF-8, are longer than 100 bytes, or use the ustar prefix field;
- duplicate names, members after `SHA256SUMS` other than one `SIGNATURE`,
  members outside the layout;
- a member over 64 MiB, more than 256 MiB in total, more than 4096 members;
- any member whose SHA-256 differs from `SHA256SUMS`, or a missing entry.

`unpack` creates the destination itself (it must not exist), opens every
file with `O_CREAT|O_EXCL`, reads and verifies the archive again while
writing, and removes the destination on any error.

## Signatures

A signature is Ed25519 over `serveslot .slot v1\n` followed by the
`SHA256SUMS` text; since every other member is checked against those sums,
it covers the manifest, every binary and every data file. `SIGNATURE`
itself is not in the sums, so signers can be added without repacking.

`unpack` verifies before writing anything and requires a valid signature
by a key in the trust folder: every `*.pub` in `/etc/serveslot/trusted`, or
`--trust <dir>`. A malformed key file there is an error, an empty folder
too. Only `--allow-unsigned` turns the check off (development); it cannot
be combined with `--trust`. Lines by unknown keys are ignored as long as
one trusted key signed; `inspect` lists every signer and marks invalid ones.

Key files are text: `serveslot-secret-key-v1 <32-byte seed hex>` and
`serveslot-public-key-v1 <32-byte key hex> [comment]`. `keygen` never
overwrites a secret key. Distributing and revoking keys is not part of the
runtime yet (Faz 4).

A trusted public key may be limited to some plugin names (faz-8/06f, D-099)
with a second line `allow <pattern>...` (`keygen --allow <pattern>`). A
pattern is a name, a prefix ending in `*` (`acme-*`) or `*` (every plugin).
The runtime's own package (`serveslotd`) and release `SHA256SUMS`
signatures need the exact entry `serveslotd`; no wildcard matches it. A
key file without an `allow` line signs any plugin but not the runtime. A
signature by a trusted key outside its scope does not count, and
`install` says so (`trusted, but not for this name`):

    serveslotd keygen acme --allow 'acme-*'           # a plugin vendor
    serveslotd keygen release --allow serveslotd --allow '*'   # the runtime and every plugin

## Installing

```sh
serveslotd install meter.slot                 # into /var/lib/serveslot/slots (--root to change)
serveslotd run /var/lib/serveslot/slots
```

`install` verifies like `unpack`, then keeps versions side by side:

```text
<root>/meter/.serveslot-slot        marker: managed by install
<root>/meter/1.2.0/                unpacked package (+ .serveslot-sums)
<root>/meter/current -> 1.2.0
<root>/meter/previous -> 1.1.0
```

The package is unpacked into a temporary folder, every file and folder is
fsynced, the folder is renamed to its version, then `previous` and
`current` are replaced by renaming new links over them. After a crash or
power cut at any point the slot is on the old or the new version; the
leftovers are removed by the next `install` or `run`. A slot whose first
install never got its `current` link is emptied. Only the versions
`current` and `previous` name are kept. Reinstalling a version that is
still there only moves the links; the same version with other content is
refused. A folder without the marker is never touched.

`run` reads the manifest of `current` with the link resolved, so a running
plugin's files never change under it. Once a second it checks the links:
when `current` names another version, only that plugin is stopped and
started on the new version; a new slot is started. A new topic gets its
ring when the plugin starts. A version that would change an existing
topic's `record_size`, capacity or flow, or that conflicts with another
plugin, is not applied: the daemon logs `not applied` once and keeps the
running version (the shared rings cannot change under their readers;
restart serveslotd to apply it).

## Health and rollback

A version that `run` switches to is on probation. Its manifest says when
it counts as healthy:

```toml
[health]
ready_seconds = 10   # must complete Hello on its control socket in time; 0 (default): not required
stable_seconds = 30  # must run this long without a crash (default 30)
```

If it crashes during probation, or does not say Hello in time, `run`
points `current` (and `previous`) back at the version it replaced, starts
that again, and removes the failed version. A failed version is not tried
again until it is installed again. Every outcome is written to the slot's
`update.json`, e.g.

```json
{"event": "rolled_back", "tried": "2.0", "running": "1.0", "reason": "crashed (Some(Code(3)))", "unix_time": 1796342400}
```

`event` is `ok` (probation passed), `rolled_back` or `not_applied` (the
version cannot be applied live, see above; `current` is set back too).
Probation is held in memory: if serveslotd itself restarts during it, the
new version is kept as is.

## Updating the runtime

serveslotd is installed like a plugin, into its own root, and the service
starts it through the `current` link (drop-in
`packaging/serveslotd-runtime.conf` for `packaging/serveslotd.service`):

```sh
serveslotd pack rt/ -o serveslotd.slot --sign release.key --bin ...   # rt/slot.toml: name = "serveslotd"
serveslotd install serveslotd.slot --root /var/lib/serveslot/runtime
```

`run ... --runtime-root <dir>` checks that link once a second. For a new
version it first runs `<new> --version`, which must answer `serveslotd ...`
within 10 s; if not, `current` goes back and the plugins are not touched
(`update.json`: `not_applied`). Otherwise it writes a trial file, stops
the plugins and `execve`s the new binary with the same arguments, so the
pid stays and the service manager sees no exit. The new version counts its
start in the trial file. If it dies during its trial (`health.stable_seconds`
of the runtime's slot.toml), the service manager starts it again, it sees
that it already started once on this trial, points `current` back at
`previous` and execs that (`rolled_back`). After the trial it is kept (`ok`).

Plugins are not handed over to the new process: they are stopped and
started again. Under systemd 255 (`scripts/systemd_check.py`, x86 4-vCPU
VM, results/2026-12-05-x86-systemd-check.json) the gap between a plugin's
last line from the old process and its first from the new one was
28.6–30.4 ms over three runs; `crates/serveslotd/tests/runtime_update.rs`
prints the same gap as `MEASURE` (35–44 ms, debug build).
