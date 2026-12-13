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
stays up, a banner says what happened, and the plugin is back in about
0.2 s (docs/EMBEDDING.md). Measured headless under Xvfb on GitHub runners:
3 crashes in 30 s cost 13 of about 860 frames at 28 frames/s, on x86_64
(Xeon 6975P-C) and arm64 (results/2026-12-08-{x86,arm64}-masaustu.json).

The same chain over Unix sockets (each filter's `--stdio` mode, same driver,
frames and rate; scripts/desktop_bench.py) shows what shared memory buys on a
desktop. At 30-60 frames/s the pixel work dominates: every path delivers every
frame (1080p median latency 2.7-5.4 ms), with shared memory at equal or lower
CPU per frame. Driven past what the chain can do (1080p, 1000 frames/s
requested), lossy rings waste work: a stage drops frames an earlier stage
already processed (4000-8600 lost in 15 s). With every topic lossless
(back-pressure up to the application, faz-7/01c) nothing is lost and CPU per
frame is the lowest of the three (3.0-4.2 ms vs 4.2-4.8 ms over sockets).
Throughput against sockets: 1.06x on arm64, 1.03x and 0.86x on two x86_64
runners (EPYC 9V74, EPYC 7763), so we claim no throughput lead. Lossless rings
queue whole frames: under overload their latency is higher (median 26-37 ms
vs 5-6 ms) (results/2026-12-09-{arm64,x86}-masaustu-kiyas-kayipsiz*.json).
Serveslot's measured advantage is with large records and many readers
(below), not in this chain.

## Benchmarks

```sh
bash scripts/bench_ipc.sh             # IPC comparison -> results/<date>-x86-ipc-kiyas.json
bash scripts/bench_rakip.sh           # vs gRPC (go-plugin style) -> results/<date>-x86-rakip-kiyas.json
sudo python3 scripts/docker_compare.py --out results/<date>-x86-docker-kiyas.json   # vs Docker
bash scripts/bench_wasm.sh            # same filter native vs wasmtime/Extism -> results/<date>-x86-wasm-kiyas*.json
python3 scripts/kiyas_bench.py --docker --out results/<date>-<arch>-buyuk-kiyas.json   # 64 KB-4 MB, all of the above + SDKs
target/release/serveslot-bench pipeline --out results/<date>-x86-medya-hatti.json   # media pipeline
target/release/serveslot-bench fanout --out results/<date>-x86-dagitim.json         # one producer, K consumers
```

Fan-out, where Serveslot is strongest: one producer, every record to K
consumer processes, 1 MB records, lossless, same 4-vCPU Xeon VM
(results/2026-12-05-x86-dagitim.json, medians of 3). A socket or gRPC
producer writes each record K times; on the shared ring it writes it once.

| delivered, K = 4 consumers | MB/s | CPU s per GB delivered |
| --- | --- | --- |
| Unix stream sockets | 3 899 | 0.383 |
| gRPC client streams | 3 136 | 1.060 |
| Core ring, each consumer copies out (`recv`) | 21 990 | 0.134 |
| shared memory read in place (hand-written) | 33 872 | 0.098 |

With one consumer the ring moves 1.8x a Unix socket; with four, 5.6x (8.7x
in place) and 7-11x gRPC. `serveslot-bench fanout` reproduces it.

Lossless topics (`lossless = true`) read in place through the SDK
(`Subscriber::recv_with`). One producer, one consumer, maximum rate, same VM
(results/2026-12-05-x86-ipc-kayipsiz.json, medians of 3; the consumer sums
every 8-byte word):

| 4 MB records | MB/s | CPU s per GB |
| --- | --- | --- |
| Unix stream socket | 3 999 | 0.428 |
| Core ring, lossy, consumer copies out | 6 269 | 0.230 |
| shared memory read in place (hand-written) | 10 231 | 0.159 |
| **SDK lossless topic, `recv_with` (0 copies)** | **11 065** | **0.152** |

Every SDK can write and read records in place (`Publisher::loan` /
`Subscriber::borrow` in Rust, `ssp_send_begin` / `ssp_recv_begin` in C,
`Topic.loan` / `Topic.borrow` in Python, `serveslot_publish_begin` /
`serveslot_recv_begin` in the embedded C ABI; docs/PLUGINS.md). On two
GitHub runners (AMD EPYC 7763 and arm64, 4 vCPU, medians of 3), at 1-4 MiB
the Rust and C borrow paths move 3.1-5.7x a Unix socket and 7.9-22x gRPC,
with 3.1-6.2x less CPU per record. A Python consumer that runs CRC-32 over
every byte gains 1.3-1.5x (0.60-0.67x CPU): there the checksum, not the
transport, sets the pace (results/2026-12-13-{x86-epyc7763,arm64}-buyuk-kiyas.json,
docs/BENCHMARKS.md).

A consumer that scans every byte with a slow loop sees less of this. In
`scripts/large_records.py`, under `serveslotd`, copying the record out first
is faster on this VM: 1 327 vs 940 MB/s at 4 MiB. A Unix socket reaches
1 171 MB/s there. With `lossless = true` nothing is lost either way, while
a lossy ring dropped 1 014 records at 4 MiB × 400/s
(results/2026-12-05-x86-kayipsiz.json).

Media pipeline (1080p RGB frames, 6.2 MB: source -> native filter -> summary,
three processes, lossless), measured on a 4-vCPU Xeon VM
(results/2026-12-04-x86-medya-hatti.json, medians of 3). The work is
compute-bound, so frame rate barely depends on the transport (79 fps Unix
socket, 84-88 fps ring and gRPC); the transport shows in CPU and latency:

| per link | CPU ms/frame (3 processes) | p50 latency at 30 fps |
| --- | --- | --- |
| Unix stream socket | 16.3 | 14.3 ms |
| gRPC client stream / unary | 24.7 / 26.6 | 18.7 / 24.0 ms |
| Core ring, copying `recv` (1 copy) | 13.7 | 13.8 ms |
| shared memory read in place (0 copies, hand-written) | 13.0 | 12.5 ms |

The ring paths here use the core ring directly with credit flow
control. At maximum rate they queue up to 8 frames, so their latency there
(~185 ms) measures queue depth, not the transport.

The same pipeline as three plugins under `serveslotd`, sandboxed, linked by
`lossless = true` manifest topics and reading frames in place, matches the
direct ring. Rows are from one back-to-back run on the same VM
(results/2026-12-05-x86-medya-serveslotd.json, medians of 3; the VM ran
slower that day):

| per link | max fps | CPU ms/frame | p50 latency at 30 fps |
| --- | --- | --- | --- |
| Unix stream socket | 64.0 | 19.8 | 19.0 ms |
| SDK lossless ring, memfds handed over directly | 71.0 | 16.1 | 15.8 ms |
| **plugins under serveslotd** | **72.1** | **16.3** | **15.7 ms** |

Manifests are `slot.toml` files (`docs/MANIFEST.md`). Each plugin runs as its own
process; a plugin that dies is restarted alone. Stop with SIGTERM or SIGINT.

Docs: `docs/PLUGINS.md` (writing plugins), `docs/EMBEDDING.md` (Rust and C),
`docs/SERVER.md` (systemd, packages), `docs/BENCHMARKS.md` (every measured
number with its source file). `python3 scripts/doc_check.py` runs the
commands in those docs against a clean clone.

Project plan and decisions (Turkish): `docs/PROJECT.md`, `docs/STATUS.md`,
`docs/DECISIONS.md`.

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
