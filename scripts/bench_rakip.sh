#!/usr/bin/env bash
# Phase 0 competitor comparison, gRPC (faz-0/03a), with reference paths from faz-0/02: one command, writes results/<date>-<arch>-rakip-kiyas.json.
# Extra arguments go to serveslot-bench (e.g. --reps 3, --sizes 4k,64k).
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release -q -p serveslot-bench
arch=$(uname -m); [ "$arch" = x86_64 ] && arch=x86
out="results/$(date +%F)-${arch}-rakip-kiyas.json"
mkdir -p results
./target/release/serveslot-bench --paths unix-stream,edgeslot-ring-copy,edgeslot-ring,shm-inplace,grpc-unary,grpc-stream --out "$out" "$@"
