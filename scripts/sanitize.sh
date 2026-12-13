#!/usr/bin/env bash
# faz-8/04: runs the shared-memory, wire and C-ABI tests under a sanitizer
# (nightly). Usage: scripts/sanitize.sh address|thread [--out file.json]
# Prints one line per package and "sanitize: OK|FAIL".
set -uo pipefail
cd "$(dirname "$0")/.."
SAN="${1:?address|thread}"; shift
OUT=""
[ "${1:-}" = "--out" ] && OUT="$2"
TARGET="$(rustc -vV | sed -n 's/^host: //p')"
LOG="/tmp/serveslot-sanitize-$SAN.log"
: >"$LOG"
# rustix_use_libc: mmap/munmap go through libc, so the sanitizer sees an
# unmap and does not report a later mapping at the same address.
export RUSTFLAGS="-Zsanitizer=$SAN --cfg=rustix_use_libc"
export RUSTDOCFLAGS="-Zsanitizer=$SAN"
export ASAN_OPTIONS="detect_leaks=0"
export TSAN_OPTIONS="halt_on_error=1"
# Timing tests scale their rates down under a sanitizer (code runs several
# times slower).
export SERVESLOT_SANITIZER="$SAN"
# serveslot-proto: wire and fd passing; serveslot-sdk: ring and mmap;
# serveslot: the C ABI and the embedded host (its C-program test builds
# the cdylib with a nested plain cargo call, so it is skipped here).
PKGS="serveslot-proto serveslot-sdk serveslot"
FAILED=0
RESULTS=""
for p in $PKGS; do
    t0=$(date +%s)
    if cargo +nightly test -Zbuild-std --target "$TARGET" -p "$p" --lib --tests \
        --target-dir target/san-"$SAN" -- --skip c_program_uses_the_abi >>"$LOG" 2>&1; then r=ok; else r=FAIL; FAILED=1; fi
    echo "  $r  $p ($(( $(date +%s) - t0 )) s)"
    RESULTS="$RESULTS{\"package\":\"$p\",\"result\":\"$r\"},"
done
if [ -n "$OUT" ]; then
    printf '{"sanitizer":"%s","target":"%s","rustc":"%s","packages":[%s]}\n' \
        "$SAN" "$TARGET" "$(rustc +nightly -V)" "${RESULTS%,}" >"$OUT"
fi
grep -E 'ERROR: (Address|Thread)Sanitizer|WARNING: ThreadSanitizer' "$LOG" | sort | uniq -c | head
echo "  log $LOG"
if [ "$FAILED" = 0 ]; then echo "sanitize: OK"; else echo "sanitize: FAIL"; exit 1; fi
