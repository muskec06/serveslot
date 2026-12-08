# slot.toml reference

Every plugin folder holds a `slot.toml`. The runtime reads it to know how
to start the plugin and what it may use; nothing outside the manifest is
opened for the plugin. Unknown fields are errors (a typo never silently
widens or narrows access). `serveslotd check <folder>` validates every
manifest in a folder and the set as a whole.

## A complete example

<!-- doc-check expect=1 manifest\(s\), 0 error\(s\), 0 warning\(s\) -->
```sh
mkdir -p slots/meter
cat > slots/meter/slot.toml <<'EOF'
name = "meter"                  # unique; a-z, 0-9, '-'
version = "1.2.0"
exec = "meter"                  # relative to this folder, or absolute
args = ["--poll-ms", "1000"]
strict = false                  # true: refuse to run without the full sandbox

[limits]
memory_mb = 16                  # cgroup memory.max
cpu_percent = 20                # share of one core
processes = 64                  # processes + threads (default 512)

[needs]
serial = [{ path = "/dev/ttyS1", baud = 9600 }]
i2c = [{ bus = 2, addresses = [0x48] }]
gpio = [{ chip = "gpiochip0", lines = [17], direction = "output" }]
connect = ["127.0.0.1:1883"]    # TCP peers the runtime dials for the plugin
read = ["/etc/meter"]           # extra read-only paths
write = ["/var/log/meter"]      # extra writable paths
net = "none"                    # none | local | open

[[publish]]
topic = "meter/values"
record_size = 24                # bytes per record, fixed

[health]
ready_seconds = 5               # Hello within 5 s after start
stable_seconds = 30             # 30 s without a crash after an update
EOF
printf '#!/bin/sh\nexec sleep 3600\n' > slots/meter/meter && chmod +x slots/meter/meter
serveslotd check slots
```

## Top level

| Field | Type | Default | Meaning |
| --- | --- | --- | --- |
| `name` | string | required | 1–64 characters of `a-z`, `0-9`, `-`, starting with a letter. Unique among the plugins of one runtime. Names the log (`<state-dir>/<name>/plugin.log`) and the install slot. |
| `version` | string | required | Free form, not empty. Installs keep versions side by side (`slots/<name>/<version>`). |
| `exec` | string | required | The executable. A relative path is resolved against the manifest's folder. Any language: a binary, or a script with a `#!` line. |
| `args` | list of strings | `[]` | Command-line arguments. `${SLOT_DIR}` is replaced by the plugin's folder (absolute) and `${ARCH}` by the architecture of its executable, so files the package ships can be named although the plugin starts in its work folder. |
| `env` | table of strings | `{}` | Environment variables (`[env]`, `KEY = "value"`). Names are letters, digits and `_`; `PATH`, `HOME`, `TMPDIR` and `SERVESLOT_*` are set by the runtime and refused here. Nothing else from the runtime's environment reaches the plugin. |
| `strict` | bool | `false` | When the kernel cannot enforce part of the sandbox (Landlock, seccomp), `false` starts the plugin with a warning, `true` refuses to start it. |

## `[limits]`

| Field | Type | Default | Meaning |
| --- | --- | --- | --- |
| `memory_mb` | integer > 0 | none | Memory limit (cgroup v2 `memory.max`). Over it, the kernel kills the plugin and the runtime restarts it. |
| `cpu_percent` | 1–100 | none | Share of one CPU core (cgroup v2 `cpu.max`). |
| `processes` | integer > 0 | 512 | Linux: most processes and threads at once (cgroup v2 `pids.max`). A fork bomb stops there. |

Limits use a cgroup v2 group per plugin. Without cgroup v2 the runtime
warns once and limits memory with `RLIMIT_DATA` only (no CPU limit);
without the `pids` controller `processes` becomes `RLIMIT_NPROC`, which
Linux counts per user, so plugins running as the same user share it;
`serveslotd features` tells what this machine has.

On macOS there are no cgroups and `RLIMIT_DATA` does not cap `mmap`, so
the runtime watches each plugin: every supervisor tick (50 ms) it reads
the main process's physical footprint and kills the plugin's process
group once it is over `memory_mb` (exit reported as out of memory, then
restarted like any crash). A fast allocator can overshoot by what it
allocates in one tick, and children of the plugin are not counted.
`cpu_percent` is not enforced on macOS. The sandbox (`strict`) uses
Seatbelt there: files and network as on Linux, no system call filter.

On Windows each plugin runs in a Job object. `memory_mb` caps the
committed memory of all its processes together: an allocation over it
fails, and the runtime then ends the job and reports the exit as out of
memory. `cpu_percent` is a hard cap on the job's CPU rate (a share of one
core, converted to Windows' share of the whole machine). When the runtime
exits, the job closes and its plugins end with it. The sandbox (`strict`)
is an AppContainer per plugin: files through ACL entries for the
container, network only with `net` (the `internetClient` capability), no
system call filter.

## `[needs]`: devices and access

The runtime opens each device itself and hands the plugin an open file
descriptor (see [PROTOCOL.md](PROTOCOL.md)); the plugin never sees `/dev`.
Two plugins cannot claim the same serial port, I2C address or GPIO line.

| Field | Type | Meaning |
| --- | --- | --- |
| `serial` | list of `{ path, baud }` | Serial ports. `path` under `/dev/`, `baud` > 0. The fd arrives configured: raw mode, the given speed, exclusive. |
| `i2c` | list of `{ bus, addresses }` | I2C bus number and the 7-bit addresses the plugin may talk to (not empty). |
| `gpio` | list of `{ chip, lines, direction }` | A gpio chip name (`gpiochip0`), line offsets (not empty), `direction` `"input"` (default) or `"output"`. The fd is a line request for exactly those lines. |
| `connect` | list of `"host:port"` | TCP peers. The runtime connects on the plugin's behalf and passes the socket, so the plugin needs no network access of its own. |
| `read` | list of absolute paths | Extra paths the plugin may read (Landlock). System folders are always readable. |
| `write` | list of absolute paths | Extra paths the plugin may write. Its own work folder (`$HOME`) is always writable. |
| `net` | `"none"`, `"local"`, `"open"` | The plugin's own sockets. `none` (default): no IPv4/IPv6 sockets, and as root an empty network namespace. `open`: normal networking. `local` is currently the same as `open`; prefer `connect`. |

## `[[publish]]` and `[[subscribe]]`: topics

Each entry is `{ topic, record_size }`, and a publisher may add
`capacity` and `lossless`. A topic name is up to 128 characters of `a-z`, `0-9`, `-`,
`_`, `/`; `record_size` is 1 byte to 64 MiB and must match between the
publisher and every subscriber. `capacity` is the number of ring slots, a
power of two from 2 to 1024 (default: about 256 KiB of slots, at least 8);
`record_size × capacity` may not exceed 1 GiB. Large records, e.g. 6 MiB
video frames, usually want a small capacity (4–8). Each topic has
exactly one publisher. `lossless = true` makes the publisher wait for
the slowest subscriber instead of overwriting records it has not read;
subscribers can then read records in place (Rust `recv_with`). The default
is lossy: a slow subscriber skips ahead and counts what it lost. Cursor
slots are given to subscribing plugins at start-up (up to 256 per topic).
A subscriber installed later reads lossy until serveslotd restarts. A
subscriber that exits stops holding back the publisher. A subscriber whose topic no plugin publishes is a
warning (the publisher may be installed later), a size mismatch an error.
A plugin may only open the topics listed here.

## `[health]`: updates and rollback

Used when a new version is installed under a running runtime (see
[PACKAGE.md](PACKAGE.md)).

| Field | Type | Default | Meaning |
| --- | --- | --- | --- |
| `ready_seconds` | 0–3600 | `0` | The new version must say Hello on its control socket within this time. `0`: not required (plugins that do not use the protocol). |
| `stable_seconds` | 0–3600 | `30` | The new version must run this long without exiting. |

A version that fails either check is replaced by the previous one, and
the reason is written to `slots/<name>/update.json`.
