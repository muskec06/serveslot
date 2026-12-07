#!/bin/sh
# Runs the install guide (docs/INSTALL.md) as written, as root in a clean
# container (faz-4/07). Checked blocks are the ```sh blocks right after
#   <!-- install-check all|deb|rpm [expect=REGEX] -->
# `all` runs for both package kinds. Each block runs with `sh -e` in the
# folder holding the downloaded packages, with `sudo` as a no-op wrapper
# (containers run as root); with expect=, its output must match REGEX
# (grep -E). Prints one line per block; exits non-zero if any fails.
#
#   sh scripts/install_doc_check.sh deb|rpm <folder with packages and SHA256SUMS>
set -u
KIND=$1
DIR=$(cd "$2" && pwd)
DOC=$(cd "$(dirname "$0")/.." && pwd)/docs/INSTALL.md
W=$(mktemp -d)
export DEBIAN_FRONTEND=noninteractive
# Split the checked blocks into $W/NN.sh, with $W/NN.kind and $W/NN.expect.
awk -v w="$W" '
  /^<!-- install-check / {
    kind = $3; ex = ""
    if (match($0, /expect=.* -->/)) ex = substr($0, RSTART + 7, RLENGTH - 11)
    want = 1; next
  }
  want && /^```sh$/ { n++; f = sprintf("%s/%02d", w, n); print kind > (f ".kind"); printf "%s", ex > (f ".expect"); inb = 1; want = 0; next }
  inb && /^```$/ { inb = 0; close(f ".sh"); next }
  inb { print > (f ".sh") }
  { want = 0 }
' "$DOC"
[ "$KIND" = deb ] && command -v apt-get >/dev/null && apt-get update -qq
FAIL=0; RAN=0
for b in "$W"/*.sh; do
  [ -e "$b" ] || continue
  base=${b%.sh}; k=$(cat "$base.kind"); e=$(cat "$base.expect")
  [ "$k" = all ] || [ "$k" = "$KIND" ] || continue
  RAN=$((RAN + 1))
  name="block $(basename "$base") ($k): $(head -1 "$b" | cut -c1-60)"
  { echo 'sudo() { "$@"; }'; cat "$b"; } > "$base.run"
  if (cd "$DIR" && sh -e "$base.run") >"$base.out" 2>&1 \
     && { [ -z "$e" ] || grep -Eq "$e" "$base.out"; }; then
    echo "ok    $name"
  else
    echo "FAIL  $name"; sed 's/^/      /' "$base.out" | tail -15
    [ -n "$e" ] && echo "      (expected output matching: $e)"
    FAIL=1
  fi
done
[ "$RAN" -gt 0 ] || { echo "FAIL  no checked blocks for $KIND in $DOC"; FAIL=1; }
exit $FAIL
