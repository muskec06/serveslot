# Serveslot

**Status: 0.1.0 in preparation, not released yet.** License: `AGPL-3.0-only` or a commercial license (see [License](#license)).

Serveslot runs plugins as separate native processes on Linux servers and
desktops, hands them only the resources their manifest lists (as file
descriptors), and lets them exchange data through shared memory without
copying. A plugin that crashes is restarted alone; an application that
embeds Serveslot keeps running. Packages are signed and a bad version is
rolled back automatically.

The core lives in this repository: `serveslot-core` (manifests,
supervisor, sandbox, topic bus, packages), `serveslot-proto` (wire
protocol, `docs/PROTOCOL.md`) and `serveslot-sdk` (Rust plugins); C and
Python plugin SDKs are single files in `sdk/`.

How it compares with Unix sockets, gRPC plugins, WebAssembly and containers
is measured, with the machine and result file for every number, in
[docs/BENCHMARKS.md](docs/BENCHMARKS.md); this README makes no performance
claims of its own.

## Quick start (Linux)

Packages for x86_64 and aarch64 (Debian 12+, Ubuntu 23.04+, Fedora, RHEL 10
family) come with each release. In the folder with the downloaded package:

<!-- install-check deb systemd -->
```sh
sudo apt-get install -y ./serveslot_*.deb      # or: sudo dnf install -y ./serveslot-*.rpm
sudo systemctl enable --now serveslotd         # plugins: /var/lib/serveslot/slots/<name>/slot.toml
```

The whole path (checksums, a first plugin, upgrade, removal) is in
[docs/INSTALL.md](docs/INSTALL.md), which CI runs as written on five
distributions; this block runs too (scripts/install_doc_check.sh). macOS and Windows: build from source for now.

## Build

Needs stable Rust 1.85 or later (the minimum is checked in CI); every crate
is in this repository. Versioning and compatibility: [docs/VERSIONING.md](docs/VERSIONING.md);
changes: [CHANGELOG.md](CHANGELOG.md); how a release is signed and cut:
[docs/RELEASING.md](docs/RELEASING.md).

```sh
cargo build --release                 # target/release/serveslotd
bash scripts/check.sh                 # fmt, clippy -D warnings, tests, release build
```

## Run

```sh
serveslotd check <slots-folder>        # validate every slot.toml
serveslotd run <slots-folder> [--state-dir <dir>]   # default state: /var/lib/serveslot/state
```

Install from a package: `docs/INSTALL.md`; the systemd unit: `docs/SERVER.md`.

## Plugins in any language

A plugin is any executable that speaks the Serveslot protocol over its Unix
socket (`docs/PROTOCOL.md`). Rust uses the `serveslot-sdk` crate; C and
Python use the single-file SDKs in `sdk/` (`serveslot_plugin.py` goes into
the plugin's slot folder). Example relays:
`examples/polyglot/relay.c`, `examples/polyglot/relay.py`; the test
`crates/serveslot-stage/tests/polyglot.rs` runs Rust -> C -> Python -> Rust.

## Embedding

The `serveslot` crate runs the plugin host inside an application: plugins
stay separate, sandboxed processes; the application publishes to topics its
plugins subscribe to, reads what they publish, and gets crash/restart events.
The C ABI (version 1: error text, event details, version check) is in
`crates/serveslot/include/serveslot.h`; `crates/serveslot/tests/c/abi.c` uses it.

```sh
bash scripts/embedded_demo.sh          # frames through a crashing plugin -> results/<date>-x86-gomulu.json
```

### Desktop demo

`examples/desktop/app.py` is a Tk window that embeds the host through the C
ABI and streams grey frames through plugins in three languages: invert (C),
posterize (Python), gain (Rust). Each plugin has a *Crash* button: the window
stays up, a banner says what happened, and the plugin is restarted
(docs/EMBEDDING.md, "Desktop demo").

## Benchmarks

Serveslot is built for large records and many readers: a record is written
once into shared memory and read in place. The measurements, against Unix
sockets, gRPC, WebAssembly and Docker, are in
[docs/BENCHMARKS.md](docs/BENCHMARKS.md), including the cases where Serveslot
does not win. To run them on your machine:

```sh
bash scripts/bench_ipc.sh             # IPC comparison -> results/<date>-x86-ipc-kiyas.json
bash scripts/bench_rakip.sh           # vs gRPC (go-plugin style) -> results/<date>-x86-rakip-kiyas.json
sudo python3 scripts/docker_compare.py --out results/<date>-x86-docker-kiyas.json   # vs Docker
bash scripts/bench_wasm.sh            # same filter native vs wasmtime/Extism -> results/<date>-x86-wasm-kiyas*.json
python3 scripts/kiyas_bench.py --docker --out results/<date>-<arch>-buyuk-kiyas.json   # 64 KB-4 MB, all of the above + SDKs
target/release/serveslot-bench pipeline --out results/<date>-x86-medya-hatti.json   # media pipeline
target/release/serveslot-bench fanout --out results/<date>-x86-dagitim.json         # one producer, K consumers
```

## Documentation

Manifests are `slot.toml` files (`docs/MANIFEST.md`). Each plugin runs as its own
process; a plugin that dies is restarted alone. Stop with SIGTERM or SIGINT.

Docs: `docs/PLUGINS.md` (writing plugins), `docs/EMBEDDING.md` (Rust and C),
`docs/SERVER.md` (systemd, packages), `docs/BENCHMARKS.md` (every measured
number with its source file). `python3 scripts/doc_check.py` runs the
commands in those docs against a clean clone.

## License

Copyright (C) 2026 muskec06. Serveslot is free software under the GNU Affero
General Public License, version 3 only ([LICENSE](LICENSE)). You may use,
change and share it; if you distribute it, or let others use a changed
version over a network, you must offer the complete source of that version
under the same license. This covers the runtime, the embedding crate and
the plugin SDKs.

Serveslot is dual-licensed: besides the AGPL, a commercial license (for
example, for closed-source embedding or plugins) is available from the
copyright holder: open an issue on
https://github.com/muskec06/serveslot. Contributions are accepted under the
terms in [CONTRIBUTING.md](CONTRIBUTING.md). Third-party crates in the shipped
programs and their licenses: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)
(all permissive, checked in CI with `scripts/license_audit.py`).
