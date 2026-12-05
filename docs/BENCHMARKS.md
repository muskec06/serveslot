# Benchmarks

Every number below comes from a result file in `results/` and names its
machine. Unless noted: Intel Xeon 2.3 GHz, 4 vCPU VM, 16 GB, Linux 6.18,
cgroup v1, rustc 1.97 (`machine` in each file). Competitors are measured on
the same machine with the same work, never quoted from elsewhere. Anything
not listed under "Not measured" is in a file.

## Moving large records between two processes

`bash scripts/bench_ipc.sh`, `bash scripts/bench_rakip.sh` (gRPC);
re-run by the phase-0 gate: `results/2026-12-04-x86-gate-faz0.json`.
A producer process fills every byte of each record, a consumer process reads
every byte; lossless (credit flow control on the shared-memory paths);
median of 3 runs after a warm-up, as fast as possible.

| record | Edgeslot ring | Unix stream | pipe | gRPC stream | gRPC unary |
| --- | --- | --- | --- | --- | --- |
| 64 KiB | 9006 MB/s, 0.20 CPU s/GB | 3843, 0.41 | 1979, 0.67 | 1745, 1.16 | 420, 2.94 |
| 1 MiB | 11523, 0.16 | 5069, 0.34 | 1661, 0.58 | 2081, 1.03 | 1198, 1.17 |
| 4 MiB | 7755, 0.17 | 4309, 0.43 | 1388, 0.70 | 2113, 0.92 | 1364, 1.05 |

The ring is 1.8–6.9× faster than standard IPC and 3.7–21× faster than gRPC
at 64 KiB and above, with 2–17× less CPU per GB. Unix seqpacket cannot
carry 1 MiB messages with default buffers. Below 64 KiB the advantage is
smaller: see `results/2026-12-04-x86-ipc-kiyas.json` (all sizes from 4 KiB).
gRPC: tonic 0.14 over a Unix socketpair, 64 MiB max message, adaptive window.

## One producer, many consumers

`target/release/serveslot-bench fanout`; `results/2026-12-05-x86-dagitim.json`.
One producer process fills each 1 MB record once; K consumer processes
each receive every record and read every byte; lossless (sockets and gRPC
by backpressure, shared paths by credit from the slowest consumer). Median
of 3; with K = 4 the 5 processes share 4 vCPUs.

| path | K = 1 MB/s | K = 2 | K = 4 | CPU s/GB, K = 4 |
| --- | --- | --- | --- | --- |
| Unix stream (producer writes K times) | 4603 | 4503 | 3899 | 0.383 |
| gRPC stream (K streams) | 2047 | 2651 | 3136 | 1.060 |
| Edgeslot ring, subscribers copy out | 8415 | 15771 | 21990 | 0.134 |
| shared memory read in place (E-2) | 9558 | 22483 | 33872 | 0.098 |

MB/s counts every consumer's copy (K × records × size). Socket delivery
stays flat because the producer's K writes are the bottleneck; the ring's
grows with K because the record is written once.

## Large records through serveslotd

`python3 scripts/large_records.py`; `results/2026-12-05-x86-buyuk-kayit.json`.
The same `serveslot-stage` binaries, source → sink at a fixed rate, as
plugins under `serveslotd` (manifest topic, capacity 8) and as two plain
processes over a Unix socket; CPU of both processes over 5 s.

| record, rate | serveslotd ring: CPU, p50 / p99 | Unix socket: CPU, p50 / p99 |
| --- | --- | --- |
| 1 MiB, 100/s | 10.2 %, 0.34 / 0.86 ms | 12.6 %, 0.44 / 1.00 ms |
| 1 MiB, 400/s | 38.8 %, 0.29 / 0.46 ms | 48.6 %, 0.37 / 0.98 ms |
| 4 MiB, 100/s | 38.6 %, 1.1 / 3.2 ms | 46.6 %, 1.2 / 2.5 ms |
| 4 MiB, 400/s | 127 %, 703 records lost | 122 %, 3.4 / 6.0 ms, none lost |

Most CPU is the stages' own work (fill and read every byte); the ring
saves about 20 % of it while the sink keeps up. At 4 MiB × 400/s the sink
falls behind: the ring (lossy by design today) drops records, a socket
slows the source instead. A lossless mode (E-2) is needed for that case.

## A media pipeline

`target/release/serveslot-bench pipeline`;
`results/2026-12-04-x86-medya-hatti.json`. 1080p RGB frames (6.2 MB):
source → native gain filter → summary (histogram of every byte), three
processes, lossless, median of 3.

| transport per link | max fps | CPU ms/frame | p50 latency at 30 fps |
| --- | --- | --- | --- |
| Unix stream | 79.3 | 16.3 | 14.3 ms |
| gRPC stream | 86.3 | 24.7 | 18.7 ms |
| gRPC unary | 87.7 | 26.6 | 24.0 ms |
| Edgeslot ring, SDK today (1 copy) | 84.3 | 13.7 | 13.8 ms |
| shared memory read in place (0 copies) | 88.2 | 13.0 | 12.5 ms |

The work is compute-bound, so frame rate differs little; the transport
shows in CPU and latency. The ring paths use the core ring directly
(memfds) with credit flow control, which manifests do not offer yet (E-2);
reading in place is not in the SDK yet either.

## Native code vs WebAssembly

`bash scripts/bench_wasm.sh`; `results/2026-12-04-x86-wasm-kiyas.json` and
`...-wasm-kiyas-cpu-native.json`. The same filter (gain 1.5, saturating) in
process, ns per record:

| record | wasmtime 49 | native, x86-64 baseline | native, `target-cpu=native` |
| --- | --- | --- | --- |
| 4 KiB | 175 | 194 | 98 |
| 64 KiB | 2461 | 3097 | 1636 |
| 1 MiB | 39756 | 49572 | 26408 |
| 4 MiB | 182592 | 208602 | 168550 |

Native code is 1.1–1.8× faster only when built for the CPU (AVX); the
portable baseline build is 0.8–0.9× wasmtime (wasmtime's JIT uses AVX).
Extism tops out near 750 MB/s (host↔guest copies).

## Against Docker

`sudo python3 scripts/docker_compare.py`; `results/2026-12-04-x86-docker-kiyas.json`.
The same static two-stage chain as plugins or as two containers (scratch
image, Unix socket on a shared volume), 4 KiB records at 1000/s:
first record 5.7 ms vs 297 ms after start; RSS 5.6 MB vs 190 MB (24.7 MB
without the Docker daemons); latency p50 45 µs vs 47 µs.

## Server mode

`sudo python3 scripts/load_test.py`; `results/2026-12-04-x86-sunucu-yuk.json`.
100 plugins (45 source→sink pairs, 9 loggers, 1 crasher): READY in
160–200 ms, `serveslotd` 3.9 MB RSS; 1 hour: RSS 3900→3988 KB, fds and
threads constant, 329 crasher restarts, no other plugin restarted.

`sudo python3 scripts/systemd_check.py` (systemd 255 in a container,
`results/2026-12-04-x86-systemd-paket.json`): 12/12 checks, READY 57 ms.
`sudo python3 scripts/cgroup_v2_check.py` (Debian 13 VM, cgroup v2,
emulated CPU: functional only, `results/2026-12-05-x86-cgroup-v2.json`): 14/14.

## Embedded mode

`bash scripts/embedded_demo.sh`; `results/2026-12-04-x86-gomulu.json`.
64 KiB frames at 1000/s through a plugin that crashes every 2000 frames:
the application stays up, 4 restarts of ~22 ms each, 106 of 10 000 frames
lost (1.1 %), none corrupted.

## Not measured

- Bare metal (all numbers are from one VM).
- ARM64 servers, macOS, Windows.
- cgroup v2 timings (the v2 run is emulated).
- Zero-copy reads and a lossless mode through the SDK (E-2).
- Extism and wasmtime in the media pipeline.
