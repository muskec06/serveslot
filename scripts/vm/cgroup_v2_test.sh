#!/bin/bash
# Runs inside the cgroup v2 VM (scripts/cgroup_v2_check.py): serveslotd as a
# systemd service with per-plugin limits. Output lines: "SSCHK <name> ok|FAIL",
# "SSINFO <key> <value>", finally "SSDONE".
set -u
P=/mnt/p
say() { if [ "$2" = 1 ]; then echo "SSCHK $1 ok"; else echo "SSCHK $1 FAIL"; fi; }
info() { echo "SSINFO $1 $2"; }
info cgroup_fs "$(stat -fc %T /sys/fs/cgroup)"
info systemd "$(systemctl --version | head -1)"
info kernel "$(uname -r)"
info cpus "$(nproc)"
install -m755 "$P/serveslotd" "$P/serveslot-stage" /usr/local/bin/
cp "$P/serveslotd.service" /etc/systemd/system/
S=/var/lib/serveslot/slots
slot() { # name, args, extra
    mkdir -p "$S/$1"
    printf 'name = "%s"\nversion = "1"\nexec = "/usr/local/bin/serveslot-stage"\nargs = %s\n\n%s' "$1" "$2" "$3" >"$S/$1/slot.toml"
}
slot ticker '["ticker", "500"]' ''
slot hog '["hog", "40"]' $'[limits]\nmemory_mb = 32\n'
slot spin '["spin"]' $'[limits]\ncpu_percent = 20\n'
systemctl daemon-reload
systemctl start serveslotd
say "service active" "$([ "$(systemctl is-active serveslotd)" = active ] && echo 1)"
sleep 3
TICK0=$(pgrep -f 'serveslot-stage ticker' | head -1)
HOG=$(find /sys/fs/cgroup -type d -name slot-hog | head -1)
SPIN=$(find /sys/fs/cgroup -type d -name slot-spin | head -1)
info hog_cgroup "$HOG"
say "cgroup per plugin under the service" "$(case "$HOG" in */serveslotd.service/slot-hog) echo 1;; esac)"
info memory_max "$(cat "$HOG/memory.max" 2>/dev/null)"
say "memory.max = 32 MiB" "$([ "$(cat "$HOG/memory.max" 2>/dev/null)" = 33554432 ] && echo 1)"
info cpu_max "$(cat "$SPIN/cpu.max" 2>/dev/null)"
say "cpu.max = 20%" "$([ "$(cat "$SPIN/cpu.max" 2>/dev/null)" = "20000 100000" ] && echo 1)"
SPID=$(pgrep -f 'serveslot-stage spin' | head -1)
say "spin process in its cgroup" "$(grep -qx "$SPID" "$SPIN/cgroup.procs" 2>/dev/null && echo 1)"
u0=$(awk '/^usage_usec/{print $2}' "$SPIN/cpu.stat"); t0=$(date +%s%N)
sleep 5
u1=$(awk '/^usage_usec/{print $2}' "$SPIN/cpu.stat"); t1=$(date +%s%N)
PCT=$(( (u1 - u0) * 100000 / ((t1 - t0) / 1000) ))  # percent x 1000
info spin_cpu_percent_x1000 "$PCT"
say "spin held at <= 22% CPU" "$([ "$PCT" -le 22000 ] && [ "$PCT" -ge 5000 ] && echo 1)"
OOM=0
for _ in $(seq 1 60); do
    OOM=$(awk '/^oom_kill /{print $2}' "$HOG/memory.events" 2>/dev/null)
    [ "${OOM:-0}" -ge 2 ] && break
    sleep 0.5
done
info hog_oom_kills "$OOM"
say "hog OOM-killed (twice: restarted in between)" "$([ "${OOM:-0}" -ge 2 ] && echo 1)"
J=$(journalctl -u serveslotd --no-pager -o cat)
echo "$J" | grep -E 'hog|ticker|spin' | head -12 | sed 's/^/SSINFO journal /'
say "runtime log names the OOM" "$(echo "$J" | grep -q 'hog.*OutOfMemory' && echo 1)"
TICK1=$(pgrep -f 'serveslot-stage ticker' | head -1)
say "ticker untouched (same pid, restarts 0)" "$([ -n "$TICK0" ] && [ "$TICK0" = "$TICK1" ] && ! echo "$J" | grep -qE 'ticker .*\(restarts [1-9]' && echo 1)"
SPID1=$(pgrep -f 'serveslot-stage spin' | head -1)
say "spin untouched (same pid)" "$([ -n "$SPID" ] && [ "$SPID" = "$SPID1" ] && echo 1)"
say "service still active" "$([ "$(systemctl is-active serveslotd)" = active ] && echo 1)"
systemctl stop serveslotd
sleep 1
say "stop leaves no plugin process" "$([ -z "$(pgrep -f serveslot-stage)" ] && echo 1)"
say "plugin cgroups removed" "$([ -z "$(find /sys/fs/cgroup -type d -name 'slot-*')" ] && echo 1)"
echo SSDONE
