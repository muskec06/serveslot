#!/bin/sh
# Runs the install guide (docs/INSTALL.md) and the README's Quick start as
# written, as root in a clean container (faz-4/07, faz-10/02). Checked
# blocks are the ```sh blocks right after
#   <!-- install-check all|deb|rpm [systemd] [expect=REGEX] -->
# `all` runs for both package kinds; `systemd` blocks run only where systemd
# is running (scripts/quickstart_smoke.py boots it in a container) and are
# reported as skipped elsewhere. Each block runs with `sh -e` in the folder
# holding the downloaded packages, with `sudo` as a no-op wrapper
# (containers run as root); with expect=, its output must match REGEX
# (grep -E). Prints one line per block; exits non-zero if any fails. With a
# third argument, also writes the results there as JSON.
#
#   sh scripts/install_doc_check.sh deb|rpm <folder with packages and SHA256SUMS> [<out.json>]
set -u
KIND=$1
DIR=$(cd "$2" && pwd)
JSON=${3:-}
TOP=$(cd "$(dirname "$0")/.." && pwd)
W=$(mktemp -d)
export DEBIAN_FRONTEND=noninteractive
SYSTEMD=no
[ -d /run/systemd/system ] && SYSTEMD=yes
# Split the checked blocks into $W/<doc>-NN.sh, with .kind, .sd and .expect.
for doc in docs/INSTALL.md README.md; do
  awk -v w="$W" -v d="$(basename "$doc" .md)" '
    /^<!-- install-check / {
      kind = $3; sd = ($4 == "systemd") ? "yes" : "no"; ex = ""
      if (match($0, /expect=.* -->/)) ex = substr($0, RSTART + 7, RLENGTH - 11)
      want = 1; next
    }
    want && /^```sh$/ {
      n++; f = sprintf("%s/%s-%02d", w, d, n)
      print kind > (f ".kind"); print sd > (f ".sd"); printf "%s", ex > (f ".expect")
      inb = 1; want = 0; next
    }
    inb && /^```$/ { inb = 0; close(f ".sh"); next }
    inb { print > (f ".sh") }
    { want = 0 }
  ' "$TOP/$doc"
done
[ "$KIND" = deb ] && command -v apt-get >/dev/null && apt-get update -qq
FAIL=0; RAN=0; ROWS=
esc() { printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g'; }
row() { # block, kind, result, seconds
  ROWS="$ROWS${ROWS:+,}
  {\"block\": \"$(esc "$1")\", \"kind\": \"$2\", \"result\": \"$3\", \"seconds\": $4}"
}
for b in "$W"/*.sh; do
  [ -e "$b" ] || continue
  base=${b%.sh}; k=$(cat "$base.kind"); sd=$(cat "$base.sd"); e=$(cat "$base.expect")
  [ "$k" = all ] || [ "$k" = "$KIND" ] || continue
  name="$(basename "$base") ($k${sd#no}): $(head -1 "$b" | cut -c1-60)"
  name=$(echo "$name" | sed 's/ (\([a-z]*\)yes)/ (\1, systemd)/')
  if [ "$sd" = yes ] && [ "$SYSTEMD" = no ]; then
    echo "skip  $name (no systemd here)"
    row "$name" "$k" skip 0
    continue
  fi
  RAN=$((RAN + 1))
  { echo 'sudo() { "$@"; }'; cat "$b"; } > "$base.run"
  t0=$(date +%s)
  if (cd "$DIR" && sh -e "$base.run") >"$base.out" 2>&1 \
     && { [ -z "$e" ] || grep -Eq "$e" "$base.out"; }; then
    echo "ok    $name"; r=ok
  else
    echo "FAIL  $name"; sed 's/^/      /' "$base.out" | tail -15
    [ -n "$e" ] && echo "      (expected output matching: $e)"
    FAIL=1; r=fail
  fi
  row "$name" "$k" "$r" $(( $(date +%s) - t0 ))
done
[ "$RAN" -gt 0 ] || { echo "FAIL  no checked blocks for $KIND"; FAIL=1; }
if [ -n "$JSON" ]; then
  . /etc/os-release 2>/dev/null || true
  printf '{"check": "install-doc", "kind": "%s", "os": "%s", "arch": "%s", "systemd": "%s", "passed": %s, "blocks": [%s\n]}\n' \
    "$KIND" "$(esc "${PRETTY_NAME:-unknown}")" "$(uname -m)" "$SYSTEMD" \
    "$([ $FAIL = 0 ] && echo true || echo false)" "$ROWS" > "$JSON"
fi
exit $FAIL
