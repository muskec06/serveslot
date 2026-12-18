#!/usr/bin/env bash
# Full check: fmt, clippy, tests, release build.
# Full log goes to /tmp; the screen shows one line per stage plus errors.
# Last line is always "check: OK" or "check: FAIL".
set -uo pipefail
cd "$(dirname "$0")/.."

LOG="${CHECK_LOG:-/tmp/serveslot-check.log}"
: >"$LOG"
FAILED=0

stage() { # name, command...
    local name="$1"; shift
    echo "=== $name: $*" >>"$LOG"
    if "$@" >>"$LOG" 2>&1; then
        echo "  ok    $name"
    else
        echo "  FAIL  $name"
        FAILED=1
        awk -v n="=== $name:" 'index($0,n)==1{p=1;next} p' "$LOG" \
            | grep -E '^(error|warning|thread|test .* FAILED|failures:|Diff in|---- )' \
            | head -n 30
    fi
}

if [ -f Cargo.toml ]; then
    stage fmt cargo fmt --all -- --check
    stage clippy cargo clippy --workspace --all-targets -- -D warnings
    stage test cargo test --workspace
    stage build-release cargo build --workspace --release
else
    echo "  skip  cargo (no workspace yet: faz-0/01)"
fi
stage unsafe-audit python3 scripts/unsafe_audit.py
stage docs-present test -f README.md -a -f CHANGELOG.md -a -f SECURITY.md -a -f docs/INSTALL.md
stage docs-check python3 scripts/docs_check.py --quiet

echo "  log   $LOG"
if [ "$FAILED" = 0 ]; then echo "check: OK"; else echo "check: FAIL"; exit 1; fi
