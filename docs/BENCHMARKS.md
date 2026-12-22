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

| record | Core ring | Unix stream | pipe | gRPC stream | gRPC unary |
| --- | --- | --- | --- | --- | --- |
| 64 KiB | 9006 MB/s, 0.20 CPU s/GB | 3843, 0.41 | 1979, 0.67 | 1745, 1.16 | 420, 2.94 |
| 1 MiB | 11523, 0.16 | 5069, 0.34 | 1661, 0.58 | 2081, 1.03 | 1198, 1.17 |
| 4 MiB | 7755, 0.17 | 4309, 0.43 | 1388, 0.70 | 2113, 0.92 | 1364, 1.05 |

The ring is 1.8–6.9× faster than standard IPC and 3.7–21× faster than gRPC
at 64 KiB and above, with 2–17× less CPU per GB. Unix seqpacket cannot
carry 1 MiB messages with default buffers. Below 64 KiB the advantage is
smaller: see `results/2026-12-04-x86-ipc-kiyas.json` (all sizes from 4 KiB).
gRPC: tonic 0.14 over a Unix socketpair, 64 MiB max message, adaptive window.

## Large records through the SDK borrow API

`python3 scripts/kiyas_bench.py --reps 3 --docker` (CI job `zero-copy`):
the comparison above plus the SDK paths, rerun at 64 KiB-4 MiB on GitHub
runners, 4 vCPU each, medians of 3
(`results/2026-12-13-x86-epyc7763-buyuk-kiyas.json`, AMD EPYC 7763;
`results/2026-12-13-arm64-buyuk-kiyas.json`, arm64). Producer fills every
byte, consumer reads every byte, lossless. MB/s, EPYC 7763 / arm64:

| path | 1 MiB | 4 MiB |
| --- | --- | --- |
| Rust `loan` / `borrow` | 38 564 / 32 703 | 20 972 / 31 230 |
| C `ssp_send_begin` / `ssp_recv_begin` | 37 128 / 23 838 | 19 413 / 22 642 |
| Unix stream socket (Rust) | 6 741 / 7 636 | 6 276 / 7 412 |
| gRPC stream (tonic) | 2 542 / 2 606 | 2 127 / 2 504 |
| gRPC unary | 1 678 / 1 648 | 1 584 / 1 780 |

The Rust and C borrow paths move 3.1-5.7x a Unix socket at 1-4 MiB on both
machines, with 3.1-6.2x less CPU per record, and 7.9-22x gRPC
(`serveslot-bench` ring, same slot access as the borrow API). Python with a
workload that touches every byte (the producer writes the record, the
consumer runs zlib CRC-32 over it; same work over a Python Unix socket):
`Topic.loan`/`Topic.borrow` reach 3 188-3 889 MB/s against 2 380-2 739, 1.3-1.5x
with 0.60-0.67x the CPU. Here the consumer's CRC-32 sets the pace (the copying
ring path reaches 3 044-3 297 MB/s with the same work), so the transport
cannot make this workload 3x faster; the borrow path removes the copy, not
the work.

WebAssembly at 1-4 MiB (`serveslot-bench wasm`, same filter compiled native
and to wasm): an Extism call moves 594-748 MB/s, a Serveslot plugin process
reading in place 6 227-11 137 MB/s, 8-18x. Docker at 1 MiB records every
millisecond (`scripts/docker_compare.py --size 1048576`): the same two
stages start in 15-20 ms vs 170-212 ms, use 22-23 MB vs 159 MB RSS with the
Docker daemons, and 0.06-0.09 vs 0.26-0.35 CPU s/s; latency is close (p50
609-782 vs 697-871 us).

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
| Core ring, subscribers copy out | 8415 | 15771 | 21990 | 0.134 |
| shared memory read in place (hand-written) | 9558 | 22483 | 33872 | 0.098 |

MB/s counts every consumer's copy (K × records × size). Socket delivery
stays flat because the producer's K writes are the bottleneck; the ring's
grows with K because the record is written once.

## Large records through serveslotd

`python3 scripts/large_records.py`; `results/2026-12-05-x86-kayipsiz.json`.
The same `serveslot-stage` binaries run source → sink, as plugins under
`serveslotd` and as two plain processes over a Unix socket. The manifest
topic has capacity 8. The source writes each record in place. The sink
checks every byte with a byte loop, and latency is taken after that pass.
The rate is fixed, or as fast as the slower side allows. CPU is that of
both processes over 5 s.

| record, rate | ring, lossy (copy out) | lossless, in place | lossless, copy out | Unix socket |
| --- | --- | --- | --- | --- |
| 1 MiB, 400/s: CPU ms/rec, p99 | 0.94, 1.3 ms | 1.05, 1.3 ms | 0.95, 1.2 ms | 1.22, 1.8 ms |
| 4 MiB, 100/s: CPU ms/rec, p99 | 4.0, 5.8 ms | 5.5, 6.4 ms | 4.0, 4.9 ms | 5.2, 7.8 ms |
| 4 MiB, 400/s | 1 014 records lost | 0 lost (source slowed to 1 004 MB/s) | 0 lost, 1 317 MB/s | 0 lost, 1 155 MB/s |
| 1 MiB, full speed: MB/s | — | 1 108 | 1 541 | 1 242 |
| 4 MiB, full speed: MB/s | — | 940 | 1 327 | 1 171 |

A lossless topic loses nothing. A lossy ring drops records once the sink
falls behind. With this byte-by-byte sink, reading in place is slower than
copying the record out first. A likely cause, not profiled: the record was just
written by another core, and `memcpy` may fetch those cache lines faster
than the byte loop does. An in-process test without the fresh writes
shows in place faster. A
sink that reads 8-byte words is the other way round. In the IPC benchmark
(`results/2026-12-05-x86-ipc-kayipsiz.json`, one consumer, maximum rate),
`ring-lossless` (SDK `recv_with`, 0 copies) moves 11 065 MB/s at 4 MB:

| 4 MB records | MB/s | CPU s/GB |
| --- | --- | --- |
| Unix stream | 3 999 | 0.428 |
| Core ring, lossy, copy out | 6 269 | 0.230 |
| shared memory in place (hand-written) | 10 231 | 0.159 |
| SDK lossless topic, `recv_with` | 11 065 | 0.152 |

So both read modes stay in the SDK: `recv_with` (in place) and `recv`
(copy out). Measure your own consumer to choose. At full speed the queue
fills all 8 slots, so ring latency there is queue depth, not transport
time.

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
| Core ring, copying `recv` (1 copy) | 84.3 | 13.7 | 13.8 ms |
| shared memory read in place (0 copies) | 88.2 | 13.0 | 12.5 ms |

The work is compute-bound, so frame rate differs little; the transport
shows in CPU and latency. The ring paths use the core ring directly
(memfds) with credit flow control.

### The same pipeline as plugins under serveslotd

`python3 scripts/media_serveslotd.py`; `results/2026-12-05-x86-medya-serveslotd.json`
(same VM, a day later, median of 3; all rows from one back-to-back run).
The three stages are plugins under `serveslotd run`, with the default
sandbox. They are linked by manifest topics with capacity 8 and
`lossless = true`. Filter and sink read frames in place (`recv_with`). The
other rows come from `serveslot-bench pipeline` in the same run.

| per link | max fps | CPU ms/frame | p50 latency at 30 fps |
| --- | --- | --- | --- |
| Unix stream | 64.0 | 19.8 | 19.0 ms |
| SDK ring, lossy, copy out (bench credit) | 68.0 | 17.4 | 17.7 ms |
| SDK lossless topic, in place (memfds direct) | 71.0 | 16.1 | 15.8 ms |
| **plugins under serveslotd, lossless manifest topics** | **72.1** | **16.3** | **15.7 ms** |

Running under the daemon, in sandboxes, through manifests costs nothing
measurable here: within run-to-run noise of the direct ring. Against Unix
sockets it is 18 % less CPU per frame, 13 % more frames per second and
17 % lower latency. Frames were neither lost nor corrupted. CPU is
measured differently: for serveslotd from /proc over 3 s in steady state,
for the other rows by getrusage over the whole run. The VM was slower than
on 2026-12-04 (Unix stream 64 vs 79 fps), so compare rows within one
table only.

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
With the runtime's own update (`results/2026-12-05-x86-systemd-check.json`):
16/16 checks; a new runtime version exec'd in place (same pid, 0 restarts),
plugin gap 28.6–30.4 ms over three runs; a version that dies on start is
rolled back after one systemd restart.
`sudo python3 scripts/cgroup_v2_check.py` (Debian 13 VM, cgroup v2,
emulated CPU: functional only, `results/2026-12-05-x86-cgroup-v2.json`): 14/14.

## Embedded mode

`bash scripts/embedded_demo.sh`; `results/2026-12-04-x86-gomulu.json`.
64 KiB frames at 1000/s through a plugin that crashes every 2000 frames:
the application stays up, 4 restarts of ~22 ms each, 106 of 10 000 frames
lost (1.1 %), none corrupted.

### Desktop example

`scripts/desktop_demo_check.py`; `examples/desktop/app.py` headless under Xvfb
on GitHub runners, x86_64 (Xeon 6975P-C) and arm64: 3 plugin crashes in 30 s
cost 13 of about 860 frames at 28 frames/s; a crashed plugin is back in about
0.2 s (`results/2026-12-08-{x86,arm64}-masaustu.json`).

The same chain of three filters over Unix sockets (each filter's `--stdio`
mode, same driver, frames and rate; `scripts/desktop_bench.py`,
`results/2026-12-09-{arm64,x86}-masaustu-kiyas-kayipsiz*.json`). At
30-60 frames/s the pixel work dominates: every path delivers every frame
(1080p median latency 2.7-5.4 ms), with shared memory at equal or lower CPU
per frame. Driven past what the chain can do (1080p, 1000 frames/s
requested):

- lossy rings waste work: a stage drops frames an earlier stage already
  processed (4000-8600 lost in 15 s);
- with every topic lossless (back-pressure up to the application) nothing is
  lost and CPU per frame is the lowest of the three (3.0-4.2 ms against
  4.2-4.8 ms over sockets);
- throughput against sockets is 1.06x on arm64, and 1.03x and 0.86x on two
  x86_64 runners (EPYC 9V74, EPYC 7763): no throughput lead;
- lossless rings queue whole frames, so their latency under overload is
  higher (median 26-37 ms against 5-6 ms).

## macOS (Apple Silicon)

`serveslot-bench` and `serveslot-bench fanout` in the `bench` job of
`.github/workflows/macos.yml` (manual dispatch); run
[47574471358](https://github.com/muskec06/serveslot/actions/runs/47574471358).
Machine: Apple M1 (Virtual), 3 vCPU, 7 GB, macOS 15.8.2, GitHub Actions
macos-15 runner, rustc 1.100.1. Same work as on Linux (median of 5 after a
warm-up). All columns come from one job on one VM: absolute numbers
differ about 3× between runner VMs (an earlier run, 47570579730, gave the
ring 8.5–12.6 GB/s, same ordering), so compare only within the table.

macOS gives a Unix socket pair an 8 KiB buffer by default, which makes it
look far slower than it can be. To be fair to sockets and gRPC the socket
paths were run a second time with 4 MiB send/receive buffers
(`SERVESLOT_BENCH_SOCKBUF=4194304`); the core ring keeps the capacity the
runtime gives it.

| record | Core ring | SDK lossless topic | in place | Unix stream, 4 MiB buf | Unix stream, default | pipe | gRPC stream, 4 MiB buf | gRPC unary, 4 MiB buf |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 4 KiB | 4678 MB/s, 0.41 CPU s/GB | 3549 | 4771 | 5123, 0.38 | 604, 1.63 | 2303 | 1133 | 56 |
| 64 KiB | 25617, 0.072 | 49038 | 33808 | 16642, 0.120 | 703, 1.43 | 3929 | 2855 | 685 |
| 1 MiB | 18776, 0.089 | 35768 | 43666 | 16687, 0.114 | 751, 1.34 | 3818 | 3010 | 2398 |
| 4 MiB | 13952, 0.113 | 14997 | 17828 | 13853, 0.143 | 741, 1.36 | 4025 | 1889 | 1916 |

Files: `results/2026-12-05-arm64-ipc-kiyas.json` (default buffers, all
paths), `results/2026-12-05-arm64-ipc-kiyas-sockbuf.json` (4 MiB buffers).
With enlarged buffers a macOS Unix socket comes close to the ring for one
consumer: the ring is 1.5× faster at 64 KiB, level at 4 MiB and slower at
4 KiB, with 20–40 % less CPU per GB from 64 KiB up. Against gRPC the
ring stays 4.1–9× faster. Unix seqpacket is not offered by macOS.

Fan-out, 1 MB records (`results/2026-12-05-arm64-dagitim.json`,
`results/2026-12-05-arm64-dagitim-sockbuf.json`, same job):

| path | K = 1 MB/s | K = 2 | K = 4 | CPU s/GB, K = 4 |
| --- | --- | --- | --- | --- |
| Unix stream, 4 MiB buf | 19595 | 15686 | 8534 | 0.213 |
| Unix stream, default | 749 | 760 | 743 | 1.367 |
| gRPC stream, 4 MiB buf | 3257 | 3161 | 3214 | 0.896 |
| Core ring, subscribers copy out | 23422 | 46077 | 50105 | 0.059 |
| shared memory read in place | 52361 | 63241 | 119753 | 0.023 |

With several consumers the record is written once into the ring, so it is
2.9× (K = 2) and 5.9× (K = 4) faster than enlarged-buffer sockets, at a
quarter of the CPU.

### Media pipeline on macOS

Run [47605597641](https://github.com/muskec06/serveslot/actions/runs/47605597641),
same runner type (Apple M1 (Virtual), 3 vCPU, macOS 15.8.2); one job, so
the rows can be compared. Same 1080p pipeline as on Linux, median of 3.
Sockets and gRPC with 4 MiB buffers (D-031); with default buffers a Unix
socket reaches only 33 fps at 43.9 ms CPU per frame.

| per link | max fps | CPU ms/frame | p50 latency at 30 fps |
| --- | --- | --- | --- |
| Unix stream, 4 MiB buf | 59.9 | 21.5 | 34.6 ms |
| gRPC stream, 4 MiB buf | 52.3 | 38.6 | 60.4 ms |
| gRPC unary, 4 MiB buf | 56.6 | 35.3 | 45.3 ms |
| Core ring, copying `recv` (1 copy) | 65.0 | 17.4 | 32.2 ms |
| SDK lossless topic, in place | 68.3 | 16.0 | 30.3 ms |
| **plugins under serveslotd, lossless manifest topics** | **65.8** | **16.6** | **32.1 ms** |

Files: `results/2026-12-06-arm64-medya-serveslotd.json` (serveslotd rows
and the Unix stream and ring rows, all one back-to-back run),
`results/2026-12-06-arm64-medya-hatti-sockbuf.json` (gRPC rows),
`results/2026-12-06-arm64-medya-hatti.json` (every path, default buffers).
Plugins under serveslotd, sandboxed by Seatbelt, use 23 % less CPU per
frame than Unix sockets, run 10 % more frames per second and have 7 %
lower latency; no frame lost or corrupted. CPU of the serveslotd rows is
read with `ps` (10 ms resolution) over 3 s.

### Native code vs WebAssembly on macOS

Same run; `scripts/bench_wasm.sh --reps 1` five times in turn, median per
size (D-027); `results/2026-12-06-arm64-wasm-kiyas.json`. ns per record:

| record | wasmtime 49 | native (aarch64-apple-darwin default, M1 level) | native, `target-cpu=native` |
| --- | --- | --- | --- |
| 4 KiB | 238 | 159 | 157 |
| 64 KiB | 3662 | 2471 | 2460 |
| 1 MiB | 61121 | 50900 | 39467 |
| 4 MiB | 288654 | 161782 | 175352 |

On Apple Silicon native code is 1.2–1.8× faster than wasmtime even in the
default build, because the target's default CPU already has NEON and the
M1 extensions. Extism tops out near 760 MB/s, as on Linux.

### Docker on macOS: not measured

`results/2026-12-06-arm64-docker-kiyas.json`. The GitHub macOS runner is
itself a VM (`hw.model` VirtualMac2,1) and exposes no hypervisor to its
guest (`kern.hv_support` is absent). Docker Desktop, colima, Podman and
lima all need to start a Linux VM, and none is installed.

## Windows (x86_64)

`serveslot-bench` in the `IPC comparison` step of
`.github/workflows/windows.yml`; run
[47691435223](https://github.com/muskec06/serveslot/actions/runs/47691435223).
Machine: AMD EPYC 7763, 4 vCPU, Windows Server 2025 (10.0.26100), GitHub
Actions windows-2025 runner (image win25-vs2026 20261129.326.1), rustc
1.100.1. Same work as on Linux and macOS: producer and consumer processes,
every byte written and read, median of 5 after a warm-up. Rivals on
Windows: AF_UNIX stream sockets (Winsock), TCP loopback with
TCP_NODELAY, a named pipe (byte mode), gRPC over TCP loopback (go-plugin's
transport on Windows). As on macOS (D-031) the rivals ran twice: default
buffers (named pipe 64 KiB, the Linux pipe default) and 4 MiB
(`SERVESLOT_BENCH_SOCKBUF=4194304`), in the same job. The rings wake the
other side through events (D-036); the ring keeps the capacity the runtime
gives it.

MB/s (CPU s/GB of both processes), max rate:

| record | SDK lossless topic (0 copies) | Core ring (1 copy) | AF_UNIX, default | AF_UNIX, 4 MiB buf | TCP loopback, default / 4 MiB | named pipe, 64 KiB / 4 MiB | gRPC stream, default / 4 MiB | gRPC unary |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 4 KiB | 10132 (0.191) | 12629 (0.153) | 2434 (0.839) | 2507 (0.763) | 344 / 349 | 1087 / 845 | 427 / 403 | 22 |
| 64 KiB | 16538 (0.116) | 16778 (0.116) | 8507 (0.204) | 9816 (0.175) | 2897 / 2924 | 5918 / 7042 | 736 / 750 | 249 |
| 1 MiB | 41482 (0.058) | 18223 (0.058) | 7368 (0.233) | 7227 (0.233) | 4084 / 6237 | 6268 / 6027 | 842 / 882 | 632 |
| 4 MiB | 17297 (0.093) | 7856 (0.186) | 8240 (0.205) | 7687 (0.205) | 2937 / 6422 | 7680 / 6492 | 754 / 885 | 526 |

Files: `results/2026-12-06-x86-win-ipc.json` (all paths, default buffers,
max and fixed rate), `results/2026-12-06-x86-win-ipc-buf.json` (rivals
with 4 MiB buffers). Against the fastest rival at each size (AF_UNIX) the
zero-copy lossless topic moves 1.7× (64 KiB) to 5.6× (1 MiB) more data,
at 34 % (64 KiB) to 4× (1 MiB) less CPU per GB; against gRPC it is 19–47×
faster. The ring that copies out (today's C/Python path) is level with
AF_UNIX at 4 MiB (7856 vs 8240 MB/s): there the copy costs as much as the
socket. At a fixed 200 MB/s the lossless topic delivers a 4 MiB record in
18 µs (p50; AF_UNIX 460 µs, named pipe 529 µs, gRPC stream 6.4 ms) and a
1 MiB record in 19 µs (AF_UNIX 135 µs). One VM, one run: the lossless row
varied 25.6–42.7 GB/s at 1 MiB between repetitions.

### Fan-out on Windows

Run [47698831699](https://github.com/muskec06/serveslot/actions/runs/47698831699),
windows-2025 runner on another VM (AMD EPYC 9V74, 4 vCPU, Server 2025
10.0.26100), one job. 1 MB records, 2000 per run, median of 3 after a
warm-up; K consumer processes each read every byte. `ring-lossless` is the
SDK's lossless topic with K cursors: every subscriber reads the slot in
place and the publisher waits for the slowest (new in 07b, measured on
Windows only so far).

| path | K = 1 MB/s | K = 2 | K = 4 | CPU s/GB, K = 4 |
| --- | --- | --- | --- | --- |
| AF_UNIX, default / 4 MiB buf | 8490 / 9116 | 9610 / 9323 | 9900 / 9798 | 0.143 / 0.153 |
| gRPC stream (TCP), default / 4 MiB buf | 1240 / 1246 | 1806 / 1846 | 2256 / 2209 | 1.615 / 1.606 |
| Core ring, subscribers copy out | 24029 | 18808 | 24542 | 0.093 |
| **SDK lossless topic, in place** | **44137** | **20456** | **34214** | **0.039** |

Files: `results/2026-12-06-x86-win-dagitim.json`,
`results/2026-12-06-x86-win-dagitim-buf.json`. At K = 4 the lossless
topic delivers 3.5× the AF_UNIX rate at 27 % of its CPU per GB, and 15×
gRPC. K = 4 runs five processes on four vCPUs; the K = 2 dip of both
rings is not explained (one run).

### Native code vs WebAssembly on Windows

Run [47702022004](https://github.com/muskec06/serveslot/actions/runs/47702022004),
windows-2025 runner (AMD EPYC 9V45, 4 vCPU, Server 2025); `bash
scripts/bench_wasm.sh --reps 1` five times in turn, median per size
(D-027); `results/2026-12-06-x86-win-wasm.json`. ns per record, same
filter in process:

| record | wasmtime 49 | native, x86-64 baseline | native, `target-cpu=native` | Extism |
| --- | --- | --- | --- | --- |
| 4 KiB | 188 | 179 | 43 | 8009 |
| 64 KiB | 2671 | 2789 | 701 | 80151 |
| 1 MiB | 42577 | 45707 | 20279 | 1122206 |
| 4 MiB | 168934 | 179255 | 93852 | 4703612 |

As on Linux: native code built for the CPU is 1.8–4.4× faster than
wasmtime; the portable baseline build is level with it (0.93–1.05×).
Extism stays near 900 MB/s.

### Media pipeline on Windows

Run [47745316275](https://github.com/muskec06/serveslot/actions/runs/47745316275),
windows-2025 runner (AMD EPYC 9V45, 4 vCPU, Server 2025), one job. Same
1080p pipeline as on Linux, median of 3. Plugins under serveslotd run in
their AppContainer and job object (D-035). Rivals were also run with
4 MiB buffers (D-031, `results/2026-12-07-x86-win-medya-buf.json`):
AF_UNIX 583 fps, named pipe 578, gRPC stream 196, i.e. the same as with
default buffers.

| per link | max fps | CPU ms/frame at 30 fps | p50 latency at 30 fps |
| --- | --- | --- | --- |
| AF_UNIX stream | 569 | 3.33 | 2.89 ms |
| named pipe | 566 | 3.33 | 3.05 ms |
| gRPC stream (TCP) | 193 | 12.5 | 7.74 ms |
| gRPC unary (TCP) | 162 | 15.6 | 10.6 ms |
| Core ring, copying `recv` (1 copy) | 529 | 2.87 | 2.21 ms |
| SDK lossless topic, in place | 632 | 2.19 | 1.76 ms |
| **plugins under serveslotd, lossless manifest topics** | **636** | **1.61** | **1.77 ms** |

Files: `results/2026-12-07-x86-win-medya-serveslotd.json` (serveslotd
rows and back-to-back AF_UNIX/ring rows), `results/2026-12-07-x86-win-medya.json`
(every path). At 30 fps, plugins under serveslotd use half the CPU of
AF_UNIX per frame and deliver a frame 39 % sooner (4.4× sooner than gRPC
stream); at full speed they run 12 % more frames per second. CPU times on
Windows come in 15.6 ms ticks (GetProcessTimes), so the CPU column is
coarse. At full speed the lossless rows queue up to the ring's capacity
(p50 24 ms against 8 ms for AF_UNIX): throughput, not latency, is the
measure there.

### Idle subscriber and Docker on Windows

GitHub Actions windows-2025, AMD EPYC 7763, 4 vCPU (run 47762272494):
one subscriber thread blocked in `recv` on an idle topic for 20 s, 3 reps
(`serveslot-bench idle`). The wait wakes every 2 ms to re-check (D-036).

| Path | CPU cycles/s (median of 3) | Wake-up of one record (median) |
| --- | --- | --- |
| process only sleeping | 0.01 M | — |
| core ring | 1.57 M | 53 µs |
| lossless topic | 1.79 M | 46 µs |

About 1.6–1.8 M cycles per second: under 0.1 % of one core at the
EPYC 7763's clock. GetProcessTimes shows 0–1.6 ms/s, because it counts
in 15.6 ms ticks. Cycles come from QueryProcessCycleTime. File:
`results/2026-12-07-x86-win-uyandirma.json`.

With the spin before blocking (D-048, run 47808861231, EPYC 7763): core
ring 1.10 M cycles/s, lossless topic 1.09 M, wake-up 30–40 µs
(`results/2026-12-07-x86-win-uyandirma-spin.json`). A thread whose last
wait timed out blocks at once, so an idle topic costs no more than before.

### 64 KiB records and the wait spin on Windows

Before the spin, the waiting side slept in the kernel for nearly every
record. On EPYC 9V74 runners that held all three rings to 5.2–6.2 GB/s at
64 KiB, below AF_UNIX (6.8–11.0 GB/s): the phase-3 gate failed there
(run 47787542016). The 2 ms slice was not the cause: timeouts were ~0.
Eight runners per run, two rounds each, 4 MiB socket buffers, 64 KiB
(run 47805599473, `results/2026-12-07-x86-win-64k-spin.json`):

| CPU | AF_UNIX | lossless topic, no spin | lossless topic, 1000 checks |
| --- | --- | --- | --- |
| EPYC 9V74 | 6.8–11.3 GB/s | 5.5 GB/s | 29.4–37.1 GB/s |
| EPYC 7763 | 9.1–11.0 GB/s | 12.5–16.7 GB/s | 19.8–31.5 GB/s |
| EPYC 9V45 | 18.9–21.4 GB/s | 43.8–55.5 GB/s | 37.1–61.1 GB/s |
| Xeon 8573C | 7.0–8.2 GB/s | 15.6–15.8 GB/s | 20.6–24.4 GB/s |

4000 checks were not better than 1000. AF_UNIX does not use the spin:
it is the SDK's own wait, part of the product.

The default (1000) checked against no spin, seven EPYC 9V74 runners and
one Xeon 8573C (run 47814959386,
`results/2026-12-07-x86-win-64k-spin-default.json`): on 9V74 the best ring
went from 4.3–6.8 GB/s to 17.7–38.1 GB/s, AF_UNIX 6.3–11.5 GB/s; in all 16
rounds the best ring moved more MB/s with less CPU per GB than AF_UNIX.

Docker on the runner serves only Windows containers (server
windows/amd64 29.7.2, process isolation). `docker run --platform
linux/amd64` fails: "no matching manifest". A Linux container cannot
be measured there (`results/2026-12-07-x86-win-docker.json`).

## Not measured

- Bare metal (all numbers are from one VM).
- ARM64 Linux servers; macOS outside CI VMs.
- Windows: Docker with Linux containers. The CI runner has only Windows containers.
- Fan-out through the lossless topic on Linux and macOS.
- Docker/Podman on macOS (no nested virtualization on the CI runner).
- cgroup v2 timings (the v2 run is emulated).
- Extism and wasmtime in the media pipeline.
