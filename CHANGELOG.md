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
- Platforms: Linux (x86_64), macOS (Apple Silicon), Windows (x86_64). Linux on
  aarch64: packages are built and install-checked in CI; the test suite
  runs on x86_64.
- Linux packages: `.deb`, `.rpm` and `.tar.gz` for x86_64 and aarch64, with a
  systemd unit; `serveslotd sign-sums` / `verify-sums` sign and check a
  release's SHA256SUMS.
- Benchmarks against Unix and AF_UNIX sockets, named pipes, TCP, gRPC and
  wasmtime/Extism (`serveslot-bench`, not shipped).

[Unreleased]: https://github.com/muskec06/serveslot/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/muskec06/serveslot/releases/tag/v0.1.0
