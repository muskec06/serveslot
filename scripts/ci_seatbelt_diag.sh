#!/bin/bash
# macOS CI diagnostics for the Seatbelt profile (faz-2/04): which looser
# variants let /usr/bin/true run, and what the kernel denied.
SYS='(subpath "/usr") (subpath "/bin") (subpath "/System") (subpath "/Library") (subpath "/private/etc")'
try() {
  sandbox-exec -p "$2" /usr/bin/true >/dev/null 2>&1
  echo "variant $1: exit $?"
}
BASE='(version 1)(deny default)(allow process-fork)(allow sysctl-read)(allow file-read-metadata)'
try allow-default '(version 1)(allow default)'
try read-all-exec-all "$BASE (allow file-read*)(allow process-exec)(allow file-map-executable)(allow mach-lookup)"
try read-all "$BASE (allow file-read*)(allow process-exec* $SYS)(allow file-map-executable $SYS)"
try sys-only "$BASE (allow file-read* file-map-executable process-exec $SYS)"
try sys-mach "$BASE (allow file-read* file-map-executable process-exec $SYS)(allow mach-lookup)"
try sys+root "$BASE (allow file-read* file-map-executable process-exec $SYS (literal \"/\"))"
try sys+db "$BASE (allow file-read* file-map-executable process-exec $SYS (subpath \"/private/var/db\"))"
try sys+preboot "$BASE (allow file-read* file-map-executable process-exec $SYS (subpath \"/private/preboot\"))"
try sys-root "$BASE (allow file-read* file-map-executable process-exec $SYS (literal \"/\") (subpath \"/private/var/db\") (subpath \"/private/preboot\"))"
echo "--- sandbox denials (last 3 min)"
log show --last 3m --style compact --predicate 'sender == "Sandbox" OR eventMessage CONTAINS "Sandbox:"' 2>/dev/null \
  | grep -i deny | sed -E 's/^.{0,40}//' | sort | uniq -c | sort -rn | head -60
