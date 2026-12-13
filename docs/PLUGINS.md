# Writing plugins

A plugin is any executable. `serveslotd` starts it as its own process, in a
sandbox that allows only what its manifest (`slot.toml`) declares, and
restarts it alone if it crashes. Plugins exchange fixed-size records over
shared-memory rings ("topics"); the bus speaks the Serveslot protocol (`docs/PROTOCOL.md`) over a
Unix socket the plugin inherits, so any language can join.

## The manifest

One folder per plugin, with a `slot.toml`:

```toml
name = "filter"                 # a-z, 0-9, -; names the log and the install slot
version = "1.0"
exec = "filter"                 # relative to this folder, or absolute
args = ["--gain", "1.5"]

[limits]
memory_mb = 64                  # cgroup v2 memory.max; over it, killed and restarted
cpu_percent = 50                # share of one core (cgroup v2 cpu.max)

[needs]
read = ["/etc/filter"]          # extra paths it may read (absolute)
write = ["/var/lib/filter"]     # extra paths it may write

[[subscribe]]
topic = "camera/raw"
record_size = 4096              # bytes, up to 64 MiB

[[publish]]
topic = "camera/clean"
record_size = 4096
capacity = 64                   # ring slots (power of two, 2..1024); only the publisher sets it
lossless = true                 # wait for the slowest subscriber instead of dropping (publisher only)

[health]
stable_seconds = 30             # a new installed version must run this long, or it is rolled back
```

One publisher per topic; any number of subscribers. A subscriber reads
from the newest record on. By default a slow subscriber loses old records
(counted as `lost`) rather than slowing the publisher. With `lossless =
true`, the publisher instead waits for the slowest subscriber. Such a
subscriber reads records in place, without a copy: Rust
`Subscriber::recv_with(|bytes| ..)`.
In Rust both ends can also work on the ring slot directly:
`Publisher::loan(len)` lends the next slot (write it, then `commit()`;
dropping the loan publishes nothing) and `Subscriber::borrow()` /
`borrow_timeout(t)` lend the next record until the borrow is dropped. On a
lossy topic the publisher may overwrite a borrowed record:
`Borrowed::intact()` says whether it did, and an overwritten record counts
as lost. In C the same is `ssp_send_begin(t, len, &ptr, timeout_ms)` then
`ssp_send_commit(t)` (or `ssp_send_abort(t)`), and `ssp_recv_begin(t, &ptr,
&len, timeout_ms)` then `ssp_recv_end(t)`, which returns 1 if the record
was intact (see `examples/sdk/c/counter.c`, modes `lend-pub` and `lend`).
In Python, `with topic.loan(n) as mv:` gives a writable memoryview of the
slot, published when the block ends (not if it raises), and `with
topic.borrow(timeout) as mv:` a read-only one of the next record (None on
timeout), with `topic.intact()`; both views are released at the end of the
block (`numpy.frombuffer(mv, ...)` works inside it; see
`examples/sdk/python/counter.py`).
Reading in place pays off most when the reading loop keeps
many loads in flight: a record that still sits in the writer core's cache
(up to about the L2 size, 1-2 MB) is fetched line by line from that core.
On an Intel Xeon with 2 MB L2 a plain byte/word loop built for baseline
x86-64 read 1 MB records in place only as fast as copying them (1.04x);
built with `-C target-cpu=x86-64-v3` (or native) it was 1.47x
(results/2026-12-12-x86-xeon-yerel-1mb-vektor.json). On AMD EPYC 7763 and
arm64 the in-place path led copying by 1.7-1.8x at 1 MB either way
(results/2026-12-12-*-odunc-api-r3.json).
A plugin built with an SDK that speaks protocol 3 reads it lossy. A
subscriber that exits or crashes, or closes the topic (`ssp_close`,
`Topic.close()`), stops holding back the publisher. A subscriber installed while serveslotd
runs reads lossy until serveslotd restarts. Size the ring (`capacity`) for
the bursts a subscriber must absorb; `record_size × capacity` is at most
1 GiB. The full field reference is
`docs/MANIFEST.md`; `serveslotd check
<folder>` validates every manifest in a folder.

Without cgroup v2 the limits fall back to `RLIMIT_DATA` (memory only);
on macOS the runtime enforces `memory_mb` itself (see MANIFEST.md).
`scripts/cgroup_v2_check.py` checks the cgroup v2 behaviour in a VM.

What the Linux sandbox refuses even when declared (faz-8): leaving the
process group (`setsid`, `setpgid`: a plugin and everything it starts stop
together; `start_new_session=True` in Python fails), signals to the
runtime, device nodes, raw sockets, and without `needs.net` every socket
but Unix and netlink, plus `/run`, `/tmp` and `/var/tmp` (empty for the
plugin; use the work folder, which `TMPDIR` points to).

## SDKs

| Language | How | Example |
| --- | --- | --- |
| Rust | `serveslot-sdk` crate (`Client::from_env()?.publisher(..)` / `.subscriber(..)`) | `crates/serveslot-stage` |
| C | single header `sdk/c/serveslot_plugin.h` (`ssp_init`, `ssp_publish`, `ssp_subscribe`, `ssp_send`, `ssp_recv`; in place: `ssp_send_begin`/`_commit`, `ssp_recv_begin`/`_end`) | `examples/polyglot/relay.c` |
| Python | single file `sdk/python/serveslot_plugin.py`, standard library only (`send`, `recv`; in place: `loan`, `borrow`) | `examples/polyglot/relay.py` |

The C and Python SDKs are single files in `sdk/` and speak protocol 4:
they honour lossless topics (`ssp_send_timeout` / `send(data, timeout=..)`
bound the publisher's wait). A Python plugin keeps its script
and `serveslot_plugin.py` in its own slot folder: the sandbox lets a plugin
read its folder, not the rest of the file system.

On Windows the C header builds with clang (`clang -fms-runtime-lib=static
-I sdk/c ...`; cl.exe lacks the `__atomic` builtins), and device or socket
values are `HANDLE`s (`ssp_handle`). Windows starts no script by its `#!`
line: a Python plugin's `exec` is the interpreter (`python.exe`), its
first argument the script (`"${SLOT_DIR}/relay.py"`). The Python
installation must be readable by AppContainers: under Program Files it
is; elsewhere grant it once (`icacls <prefix> /grant
*S-1-15-2-1:(OI)(CI)RX`; `needs.read` also works but rewrites the
tree's ACL at every start). `ssp_connect` / `Client.connect` are not available on Windows yet.

## Four languages in one chain

A Rust source, a C relay, a Python relay and a Rust sink (the sink checks
every record and reports the tags the relays wrote). Run from the
repository root after `cargo build --release`, with `target/release` on
`PATH`. As root, plugins run as `nobody`, hence the `chmod`s.

<!-- doc-check os=unix expect="records": 200, "lost": 0, .*"bad": 0, "tags": "c1b2 -->
```sh
SDK=sdk
STAGE=$(command -v serveslot-stage)
mkdir -p slots/src slots/crelay slots/pyrelay slots/sink out && chmod 755 . slots && chmod 777 out
cc -O2 -I "$SDK/c" -o slots/crelay/relay examples/polyglot/relay.c
cp examples/polyglot/relay.py "$SDK/python/serveslot_plugin.py" slots/pyrelay/
topic() { printf '[[%s]]\ntopic = "%s"\nrecord_size = 4096\n\n' "$1" "$2"; }
{ printf 'name = "src"\nversion = "1"\nexec = "%s"\nargs = ["src", "4096", "2000", "--topic", "in"]\n\n' "$STAGE"
  topic publish in; } > slots/src/slot.toml
{ printf 'name = "crelay"\nversion = "1"\nexec = "relay"\nargs = ["in", "c", "16", "0xC1"]\n\n'
  topic subscribe in; topic publish c; } > slots/crelay/slot.toml
{ printf 'name = "pyrelay"\nversion = "1"\nexec = "relay.py"\nargs = ["c", "py", "17", "0xB2"]\n\n'
  topic subscribe c; topic publish py; } > slots/pyrelay/slot.toml
{ printf 'name = "sink"\nversion = "1"\nexec = "%s"\nargs = ["sink", "4096", "200", "%s/out/r.json", "--topic", "py"]\n\n' "$STAGE" "$PWD"
  printf '[needs]\nwrite = ["%s/out"]\n\n' "$PWD"; topic subscribe py; } > slots/sink/slot.toml
serveslotd check slots
serveslotd run slots --state-dir state 2>serveslotd.log &
for _ in $(seq 100); do [ -f out/r.json ] && break; sleep 0.1; done
kill %1; wait
cat out/r.json
```

Each plugin's output is in `state/<name>/plugin.log` (under systemd: the
journal, with the plugin's name as identifier).

## Shipping plugins

Signed `.slot` packages, installs side by side and automatic rollback of a
version that crashes: `docs/SERVER.md` ("Packages and rollback").
