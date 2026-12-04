#!/usr/bin/env bash
# Embedded-mode demo (faz-0/05): frames through a crashing plugin, app stays up.
# Writes results/<date>-<arch>-gomulu.json. Extra args go to serveslot-demo-frames.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release -q -p serveslot --bins
arch=$(uname -m); [ "$arch" = x86_64 ] && arch=x86
out="results/$(date +%F)-${arch}-gomulu.json"
./target/release/serveslot-demo-frames --frames 10000 --fps 1000 --crash-after 2000 --out "$out" "$@"
echo "wrote $out"
