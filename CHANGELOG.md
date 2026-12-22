# Changelog

All notable changes to Serveslot. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[docs/VERSIONING.md](docs/VERSIONING.md).

## [Unreleased]

## [0.1.0] - unreleased

First version meant for installation. Measured claims and the machines
they were measured on are in [docs/BENCHMARKS.md](docs/BENCHMARKS.md).

### Added
- `serveslotd`: runs every plugin (any executable) in its own process,
  restarts only the one that crashed, and checks manifests (`serveslotd check`).
- Plugins exchange records through shared-memory topics: lossy rings and
  lossless topics with in-place reads, records above 64 KiB included.
- Capabilities as handles: a plugin gets only the files, folders, devices and
  network addresses its manifest declares.
- Sandboxes: Landlock, seccomp and network namespaces on Linux; Seatbelt on
  macOS; AppContainer on Windows. Limits: cgroup v2 on Linux, rlimits on
  macOS, job objects on Windows.
- Services: systemd (journal, watchdog), launchd (unified log) and the
  Windows Service Control Manager (event log).
- Signed packages: `keygen`, `pack`, `inspect`, `unpack`, `install`,
  `uninstall`; a plugin version that crashes during probation is rolled back.
  The runtime updates itself and rolls back the same way.
- SDKs: Rust (`serveslot-sdk`), C (`sdk/c/serveslot_plugin.h`) and Python
  (`sdk/python/serveslot_plugin.py`); embedded mode for applications through
  the `serveslot` crate and its C ABI (`crates/serveslot/include/serveslot.h`).
- Zero-copy records in every SDK: `Publisher::loan` / `Subscriber::borrow`
  (Rust), `ssp_send_begin` / `ssp_recv_begin` (C), `Topic.loan` /
  `Topic.borrow` (Python), `serveslot_publish_begin` / `serveslot_recv_begin`
  (embedded C ABI): a record is written and read where it lies in shared
  memory.
- Lossless topics with back-pressure across plugins and the embedded host
  (`lossless = true`, `HostBuilder::lossless`, `serveslot_start_lossless`);
  each lossless reader has a cursor page of its own.
- Runs per user without root: `serveslotd run` in a user session with
  `serveslotd-user.service`, plugins in their own user namespace.
- Embedded host installs, removes and reports signed packages while it runs
  (`Host::install`, `serveslot_install`, `serveslot_status`).
- Observability: `serveslotd status [--json]`, `run --metrics-file`
  (Prometheus text), journal / unified log / event log.
- Idle cost: the daemon and the embedded host sleep until an event (plugin
  exit, request) on Linux, macOS and Windows.
- Desktop example: a Tk application streaming frames through C, Python and
  Rust plugins, each with a Crash button (`examples/desktop`).
- Platforms: Linux (x86_64, aarch64), macOS (Apple Silicon), Windows (x86_64).
  The test suite runs on Linux x86_64, macOS and Windows; packages, soak,
  hostile-plugin and benchmark jobs also run on Linux aarch64.
- Linux packages: `.deb`, `.rpm` and `.tar.gz` for x86_64 and aarch64, with a
  systemd unit; `serveslotd sign-sums` / `verify-sums` sign and check a
  release's SHA256SUMS.
- Benchmarks against Unix and AF_UNIX sockets, named pipes, TCP, gRPC,
  wasmtime/Extism and Docker (`serveslot-bench`, `scripts/kiyas_bench.py`,
  not shipped); results and machines in docs/BENCHMARKS.md.

### Security
- Threat model with twelve trust boundaries, each tied to a test
  (docs/THREAT_MODEL.md); hostile-plugin suites on Linux, macOS and Windows,
  shared-memory attacks against every SDK's readers.
- Linux plugins: seccomp blocks escapes from the process group (`setsid`,
  signals to the runtime), device nodes and, without `needs.net`, sockets
  other than AF_UNIX; capabilities dropped; `/run`, `/tmp` and `/var/tmp`
  hidden; plugin process count limited (`limits.processes`).
- Shared memory: a publisher never passes its readers' cursors, stalled
  lossless readers are restarted; a broken slot folder cannot stop the
  daemon.
- Packages: older versions refused unless `install --allow-downgrade`;
  signing keys are scoped (`keygen --allow`): only a key allowed for
  `serveslotd` signs the runtime.
- Releases: signed `SHA256SUMS-linux-<arch>`; every release run checks each
  package and refuses tampered packages, edited checksums, out-of-scope and
  untrusted keys (`scripts/release_rehearsal.py`, docs/RELEASING.md). The
  release key is used in a job of its own that runs no build output.
- Dependency audit (RUSTSEC) on every push, every `unsafe` with a reason,
  ASan/TSan, fuzzing of manifests, packages, signatures, messages and rings.

### Versions
- Plugin control protocol 5 (runtime serves 3-5), shared-memory layout 2,
  embedded C ABI 1 (docs/VERSIONING.md).

[Unreleased]: https://github.com/muskec06/serveslot/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/muskec06/serveslot/releases/tag/v0.1.0
