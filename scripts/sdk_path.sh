#!/usr/bin/env bash
# Prints the sdk/ folder of the pinned Edgeslot rev (C header, Python module).
# Serveslot does not copy the SDK files (D-016): they come from the same rev
# as the core crates. usage: bash scripts/sdk_path.sh
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
cargo metadata --format-version 1 2>/dev/null | python3 -c '
import json, sys, pathlib
m = json.load(sys.stdin)
p = next(p for p in m["packages"] if p["name"] == "edgeslot-sdk")
print(pathlib.Path(p["manifest_path"]).parents[2] / "sdk")'
