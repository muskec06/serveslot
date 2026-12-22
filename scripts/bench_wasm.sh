#!/usr/bin/env bash
# Phase 0 WASM comparison (faz-0/03b): one command, writes
# results/<date>-<arch>-wasm-kiyas.json (+ -cpu-native.json: native rows built
# with -C target-cpu=native); BENCH_DATE overrides <date>. Needs the wasm32-unknown-unknown target.
set -euo pipefail
cd "$(dirname "$0")/.."
rustup target add wasm32-unknown-unknown >/dev/null 2>&1 || true
(cd crates/serveslot-bench/guest &&
    RUSTFLAGS="-C target-feature=+simd128" cargo build --release -q --target wasm32-unknown-unknown)
guests=crates/serveslot-bench/guest/target/wasm32-unknown-unknown/release
cargo build --release -q -p serveslot-bench
RUSTFLAGS="-C target-cpu=native" cargo build --release -q -p serveslot-bench --target-dir target/cpu-native
arch=$(uname -m); [ "$arch" = x86_64 ] && arch=x86
base="results/${BENCH_DATE:-$(date +%F)}-${arch}-wasm-kiyas"
mkdir -p results
./target/release/serveslot-bench wasm --guests "$guests" --out "$base.json" "$@"
./target/cpu-native/release/serveslot-bench wasm --native-only --out "$base-cpu-native.json" "$@"
