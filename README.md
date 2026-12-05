# Serveslot

**Status: planning / pre-alpha. Not released, no license yet.**

Serveslot runs plugins as separate native processes on Linux servers and
desktops, hands them only the resources their manifest lists (as file
descriptors), and lets them exchange data through shared memory without
copying. A plugin that crashes is restarted alone; an application that
embeds Serveslot keeps running. Packages are signed and a bad version is
rolled back automatically.

It is the server and desktop counterpart of
[Edgeslot](https://github.com/muskec06/edgeslot), the runtime for small
Linux boards, and builds on Edgeslot's core crates.

Phase 0 measures whether the zero-copy path and native speed actually beat
the usual choices (Unix sockets, gRPC plugins, WebAssembly, containers) for
large records. Until those numbers are in `results/`, this README makes no
performance claims.

## Build

Needs stable Rust (1.80+) and git access to the Edgeslot repository: the core
crates are a git dependency pinned to one revision in `Cargo.toml`, fetched with
the git CLI (`.cargo/config.toml`).

```sh
cargo build --release                 # target/release/serveslotd
bash scripts/check.sh                 # fmt, clippy -D warnings, tests, release build
```

## Run

```sh
serveslotd check <slots-folder>        # validate every slot.toml
serveslotd run <slots-folder> [--state-dir <dir>]   # default state: /var/lib/serveslot
```

Server install and the systemd unit: `docs/SERVER.md`.

## Plugins in any language

A plugin is any executable that speaks the Edgeslot protocol over its Unix
socket. Rust uses the `edgeslot-sdk` crate; C and Python use the single-file
SDKs of the pinned Edgeslot rev (`bash scripts/sdk_path.sh` prints their
folder; `edgeslot.py` goes into the plugin's slot folder). Example relays:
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

## Benchmarks

```sh
bash scripts/bench_ipc.sh             # IPC comparison -> results/<date>-x86-ipc-kiyas.json
bash scripts/bench_rakip.sh           # vs gRPC (go-plugin style) -> results/<date>-x86-rakip-kiyas.json
sudo python3 scripts/docker_compare.py --out results/<date>-x86-docker-kiyas.json   # vs Docker
bash scripts/bench_wasm.sh            # same filter native vs wasmtime/Extism -> results/<date>-x86-wasm-kiyas*.json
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
| Edgeslot ring (SDK today, each consumer copies out) | 21 990 | 0.134 |
| shared memory read in place (needs Edgeslot E-2) | 33 872 | 0.098 |

With one consumer the ring moves 1.8x a Unix socket; with four, 5.6x (8.7x
in place) and 7-11x gRPC. `serveslot-bench fanout` reproduces it.

Media pipeline (1080p RGB frames, 6.2 MB: source -> native filter -> summary,
three processes, lossless), measured on a 4-vCPU Xeon VM
(results/2026-12-04-x86-medya-hatti.json, medians of 3). The work is
compute-bound, so frame rate barely depends on the transport (79 fps Unix
socket, 84-88 fps ring and gRPC); the transport shows in CPU and latency:

| per link | CPU ms/frame (3 processes) | p50 latency at 30 fps |
| --- | --- | --- |
| Unix stream socket | 16.3 | 14.3 ms |
| gRPC client stream / unary | 24.7 / 26.6 | 18.7 / 24.0 ms |
| Edgeslot ring (SDK today, 1 copy) | 13.7 | 13.8 ms |
| shared memory read in place (0 copies; needs Edgeslot E-2) | 13.0 | 12.5 ms |

The ring paths here use the Edgeslot core ring directly with credit flow
control; through `serveslotd` manifests, records up to 64 MiB flow
(`docs/BENCHMARKS.md`), but lossless delivery waits for request E-2
(`docs/plans/edgeslot-istekleri.md`). At maximum rate the ring paths queue
up to 8 frames, so their latency there (~185 ms) measures queue depth, not
the transport.

Manifests use the Edgeslot `slot.toml` format. Each plugin runs as its own
process; a plugin that dies is restarted alone. Stop with SIGTERM or SIGINT.

Docs: `docs/PLUGINS.md` (writing plugins), `docs/EMBEDDING.md` (Rust and C),
`docs/SERVER.md` (systemd, packages), `docs/BENCHMARKS.md` (every measured
number with its source file). `python3 scripts/doc_check.py` runs the
commands in those docs against a clean clone.

Project plan and decisions (Turkish): `docs/PROJECT.md`, `docs/STATUS.md`,
`docs/DECISIONS.md`.
