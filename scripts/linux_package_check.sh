#!/bin/sh
# Installs the .deb or .rpm on a clean system, runs a plugin under
# serveslotd and removes the package again (faz-4/03a, 03b). Runs as root
# inside a container (CI: debian:12, debian:13, ubuntu:24.04 with the .deb;
# fedora:42, almalinux:10 with the .rpm); prints one line per check and
# exits non-zero if any fails.
#
#   sh scripts/linux_package_check.sh <serveslot_*.deb | serveslot-*.rpm>
set -u
DEB=$(realpath "$1")
FAIL=0
check() { # name, command...
  name=$1; shift
  if "$@" >/tmp/check.out 2>&1; then echo "ok    $name"; else echo "FAIL  $name"; sed 's/^/      /' /tmp/check.out | tail -15; FAIL=1; fi
}
export DEBIAN_FRONTEND=noninteractive
case "$DEB" in
  *.rpm) RPM=1; check "install the .rpm (dnf resolves glibc)" sh -c "dnf install -y -q '$DEB'" ;;
  *) RPM=0; check "install the .deb (apt resolves libc6)" sh -c "apt-get update -qq && apt-get install -y -qq '$DEB'" ;;
esac
check "serveslotd --version" sh -c "serveslotd --version | grep -q '^serveslotd [0-9]'"
check "folders made at install" test -d /var/lib/serveslot/slots -a -d /etc/serveslot/trusted
check "systemd unit installed" grep -q '^ExecStart=/usr/bin/serveslotd run' /usr/lib/systemd/system/serveslotd.service
check "user unit installed" grep -q '^ExecStart=/usr/bin/serveslotd run$' /usr/lib/systemd/user/serveslotd.service
if [ "$RPM" = 0 ]; then
  check "AppArmor profile installed (.deb)" grep -q '^  userns,' /etc/apparmor.d/serveslotd
fi
check "embedding library resolves" sh -c "ldconfig -p | grep -q libserveslot.so || ls /usr/lib/*/libserveslot.so /usr/lib64/libserveslot.so 2>/dev/null | grep -q ."

W=$(mktemp -d)
mkdir -p "$W/slots/hello"
chmod 755 "$W" "$W/slots" "$W/slots/hello"   # plugins run as their own user
cat > "$W/slots/hello/hello.sh" <<'EOF'
#!/bin/sh
echo "hello from a packaged serveslotd"
exec sleep 30
EOF
chmod 755 "$W/slots/hello/hello.sh"
printf 'name = "hello"\nversion = "1"\nexec = "hello.sh"\n' > "$W/slots/hello/slot.toml"
check "serveslotd check on a plugin folder" serveslotd check "$W/slots"
serveslotd run "$W/slots" --state-dir "$W/state" >"$W/daemon.log" 2>&1 &
PID=$!
ok=1
for _ in $(seq 1 100); do
  grep -q "hello from a packaged serveslotd" "$W/state/hello/plugin.log" 2>/dev/null && { ok=0; break; }
  sleep 0.1
done
check "plugin runs under the packaged serveslotd" test "$ok" = 0
[ "$ok" = 0 ] || sed 's/^/      /' "$W/daemon.log" | tail -15
kill -TERM "$PID" 2>/dev/null
wait "$PID" 2>/dev/null
left() { for c in /proc/[0-9]*/cmdline; do tr '\0' ' ' < "$c" 2>/dev/null; echo; done | grep -c 'hello\.sh' ; }
check "no plugin left after SIGTERM" test "$(left)" = 0

if [ "$RPM" = 1 ]; then
  check "remove" sh -c "dnf remove -y -q serveslot"
  check "binary gone after remove" test ! -e /usr/bin/serveslotd
  check "remove keeps data folders" test -d /var/lib/serveslot/slots
else
  check "remove" sh -c "apt-get remove -y -qq serveslot"
  check "binary gone after remove" test ! -e /usr/bin/serveslotd
  check "purge removes folders" sh -c "apt-get purge -y -qq serveslot && test ! -e /var/lib/serveslot -a ! -e /etc/serveslot"
fi
exit $FAIL
