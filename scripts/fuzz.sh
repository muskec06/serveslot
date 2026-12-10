#!/usr/bin/env bash
# Fuzzes the parsers with libFuzzer (faz-5/04). Needs nightly and cargo-fuzz:
#   rustup toolchain install nightly --profile minimal && cargo install cargo-fuzz --locked
# Usage: bash scripts/fuzz.sh <seconds per target> [target ...] [--out file.json]
# Targets: manifest package signature message ring (default: all).
# Each target starts from fuzz/seeds/<target> plus its own fuzz/corpus/<target>;
# a crash is saved under fuzz/artifacts/<target>/ and fails the script.
set -euo pipefail
cd "$(dirname "$0")/.."
secs=${1:?seconds per target}; shift
out=""; targets=()
while [ $# -gt 0 ]; do
  case "$1" in
    --out) out=$2; shift 2 ;;
    *) targets+=("$1"); shift ;;
  esac
done
[ ${#targets[@]} -gt 0 ] || targets=(manifest package signature message ring)
cd fuzz
cargo +nightly fuzz build -O >/dev/null 2>&1
fail=0; json=""
for t in "${targets[@]}"; do
  mkdir -p "corpus/$t"
  log=$(mktemp)
  # 1 MiB inputs at most, 10 s per input, 2 GiB of memory.
  if cargo +nightly fuzz run -O "$t" "corpus/$t" "seeds/$t" -- \
       -max_total_time="$secs" -max_len=1048576 -timeout=10 -rss_limit_mb=2048 \
       -print_final_stats=1 >"$log" 2>&1; then status=ok; else status=crash; fail=1; fi
  runs=$(sed -n 's/^stat::number_of_executed_units: *//p' "$log" | tail -1)
  rss=$(sed -n 's/^stat::peak_rss_mb: *//p' "$log" | tail -1)
  cov=$(grep -o 'cov: [0-9]*' "$log" | tail -1 | cut -d' ' -f2)
  n=$(find "corpus/$t" -type f | wc -l)
  echo "fuzz $t: $status, ${runs:-?} runs in ${secs}s, cov ${cov:-?}, peak ${rss:-?} MB, corpus $n"
  if [ $status != ok ]; then grep -E "panicked|ERROR|SUMMARY|artifact" "$log" | head -20; fi
  json+="${json:+,}{\"target\":\"$t\",\"status\":\"$status\",\"seconds\":$secs,\"runs\":${runs:-0},\"coverage\":${cov:-0},\"peak_rss_mb\":${rss:-0},\"corpus\":$n}"
  rm -f "$log"
done
if [ -n "$out" ]; then
  cd ..
  printf '{"check":"fuzz","date":"%s","machine":{"arch":"%s","cpu":"%s"},"targets":[%s]}\n' \
    "$(date +%F)" "$(uname -m)" "$(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 | sed 's/^ //')" "$json" > "$out"
fi
exit $fail
