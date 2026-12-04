#!/usr/bin/env bash
# Phase 0 IPC comparison (faz-0/02): one command, writes results/<date>-<arch>-ipc-kiyas.json.
# Extra arguments go to serveslot-bench (e.g. --reps 3, --sizes 4k,64k).
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release -q -p serveslot-bench
arch=$(uname -m); [ "$arch" = x86_64 ] && arch=x86
out="results/$(date +%F)-${arch}-ipc-kiyas.json"
mkdir -p results
./target/release/serveslot-bench --out "$out" "$@"
