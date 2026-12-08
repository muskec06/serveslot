#!/usr/bin/env bash
# Linux packages (faz-4/03a, 03b): a .tar.gz, a .deb and (when rpmbuild is
# installed) an .rpm of serveslotd, the embedding library and the plugin
# SDKs, for the architecture of this machine. Build on the oldest glibc you
# support (CI: debian:12, D-053). With --sign <name.key>, SHA256SUMS is
# signed into SHA256SUMS-linux-<arch>.sig (`serveslotd verify-sums`).
# Archives are reproducible: file times are SOURCE_DATE_EPOCH (default: the
# last commit's time), entries are sorted, gzip stores no name or time
# (faz-4/06).
#
#   bash scripts/package_linux.sh [--out dist] [--no-build] [--sign key] [--test-version V]
#
# --test-version V packages the committed HEAD as version V, built in a temporary
# git worktree with the workspace version changed: a second version for the
# upgrade check (faz-5/01). Never published.
#
# Layout (the .deb; the .tar.gz holds the same tree under
# serveslot-<version>-linux-<arch>/ with the unit's paths unchanged):
#   /usr/bin/serveslotd
#   /usr/lib/systemd/system/serveslotd.service
#   /usr/lib/systemd/user/serveslotd.service (user session, off by default)
#   /usr/lib/<multiarch>/libserveslot.so (static library: build from source)
#   /usr/include/serveslot.h, serveslot_plugin.h
#   /usr/lib/python3/dist-packages/serveslot_plugin.py
#   /usr/share/doc/serveslot/{copyright,CHANGELOG.md,THIRD_PARTY_NOTICES.md}
#   /etc/apparmor.d/serveslotd (.deb only: user namespaces on Ubuntu)
#   folders made at install: /var/lib/serveslot/{slots,state}, /etc/serveslot/trusted
# The .rpm differs where Fedora/RHEL put things: /usr/lib64/libserveslot.so
# and /usr/share/serveslot/python/serveslot_plugin.py (site-packages is
# versioned there); erasing it keeps /var/lib/serveslot and /etc/serveslot.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT="$ROOT/dist"
BUILD=1
KEY=
TESTV=
while [ $# -gt 0 ]; do
  case "$1" in
    --out) OUT=$(realpath -m "$2"); shift 2 ;;
    --no-build) BUILD=0; shift ;;
    --sign) KEY=$(realpath "$2"); shift 2 ;;
    --test-version) TESTV=$2; shift 2 ;;
    *) echo "usage: $0 [--out dir] [--no-build] [--sign key]" >&2; exit 2 ;;
  esac
done
cd "$ROOT"
if [ -n "$TESTV" ]; then
  [ "$BUILD" = 1 ] || { echo "--test-version builds; drop --no-build" >&2; exit 2; }
  WT=$(mktemp -d)
  git worktree add -q --detach "$WT" HEAD
  trap 'git -C "$ROOT" worktree remove --force "$WT"' EXIT
  sed -i "0,/^version = \".*\"/s//version = \"$TESTV\"/" "$WT/Cargo.toml"
  (cd "$WT" && CARGO_TARGET_DIR="$ROOT/target/testv" cargo update -q -w --offline)
  mkdir -p "$ROOT/target/testv"
  ln -s "$ROOT/target/testv" "$WT/target"
  args=(--out "$OUT")
  [ -n "$KEY" ] && args+=(--sign "$KEY")
  bash "$WT/scripts/package_linux.sh" "${args[@]}"
  exit
fi
SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct 2>/dev/null || date +%s)}
export SOURCE_DATE_EPOCH
stamp() { find "$1" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +; }
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
case "$(uname -m)" in
  x86_64) ARCH=x86_64; DEB_ARCH=amd64; MULTI=x86_64-linux-gnu ;;
  aarch64) ARCH=aarch64; DEB_ARCH=arm64; MULTI=aarch64-linux-gnu ;;
  *) echo "unsupported architecture $(uname -m)" >&2; exit 1 ;;
esac
[ "$BUILD" = 1 ] && cargo build --release --locked -p serveslotd -p serveslot
REL=target/release
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
T="$STAGE/root"

install -Dm755 "$REL/serveslotd" "$T/usr/bin/serveslotd"
strip "$T/usr/bin/serveslotd" 2>/dev/null || true
sed 's#/usr/local/bin/serveslotd#/usr/bin/serveslotd#' packaging/serveslotd.service \
  | install -Dm644 /dev/stdin "$T/usr/lib/systemd/system/serveslotd.service"
sed 's#/usr/local/bin/serveslotd#/usr/bin/serveslotd#' packaging/serveslotd-user.service \
  | install -Dm644 /dev/stdin "$T/usr/lib/systemd/user/serveslotd.service"
install -Dm644 "$REL/libserveslot.so" "$T/usr/lib/$MULTI/libserveslot.so"
strip --strip-unneeded "$T/usr/lib/$MULTI/libserveslot.so" 2>/dev/null || true
install -Dm644 crates/serveslot/include/serveslot.h "$T/usr/include/serveslot.h"
install -Dm644 sdk/c/serveslot_plugin.h "$T/usr/include/serveslot_plugin.h"
install -Dm644 sdk/python/serveslot_plugin.py "$T/usr/lib/python3/dist-packages/serveslot_plugin.py"
D="$T/usr/share/doc/serveslot"
install -Dm644 LICENSE "$D/copyright"
install -Dm644 CHANGELOG.md "$D/CHANGELOG.md"
install -Dm644 THIRD_PARTY_NOTICES.md "$D/THIRD_PARTY_NOTICES.md"

mkdir -p "$OUT"
# .tar.gz
TGZ="serveslot-$VERSION-linux-$ARCH"
cp -a "$T" "$STAGE/$TGZ"
cat > "$STAGE/$TGZ/INSTALL.txt" <<EOF
Serveslot $VERSION for Linux $ARCH. As root, from this folder:
  cp -a usr/. /usr/ && mkdir -p /var/lib/serveslot/slots /etc/serveslot/trusted
  systemctl daemon-reload && systemctl enable --now serveslotd
See docs/SERVER.md in the source for what the unit does.
EOF
stamp "$STAGE/$TGZ"
tar -C "$STAGE" --sort=name --owner=0 --group=0 --numeric-owner -cf - "$TGZ" | gzip -9n > "$OUT/$TGZ.tar.gz"

# .deb
# AppArmor (Ubuntu): lets serveslotd give plugins user namespaces.
install -Dm644 packaging/apparmor/serveslotd "$T/etc/apparmor.d/serveslotd"
mkdir -p "$T/DEBIAN"
SIZE=$(du -sk "$T/usr" | cut -f1)
cat > "$T/DEBIAN/control" <<EOF
Package: serveslot
Version: $VERSION
Architecture: $DEB_ARCH
Maintainer: Serveslot <https://github.com/muskec06/serveslot>
Installed-Size: $SIZE
Depends: libc6 (>= 2.36)
Section: admin
Priority: optional
Homepage: https://github.com/muskec06/serveslot
Description: plugin host with zero-copy data paths and crash isolation
 serveslotd runs every plugin in its own sandboxed process at native
 speed; plugins exchange records through shared memory without copies.
 Includes the embedding library and the C and Python plugin SDKs.
EOF
cat > "$T/DEBIAN/conffiles" <<EOF
/etc/apparmor.d/serveslotd
EOF
cat > "$T/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
mkdir -p /var/lib/serveslot/slots /var/lib/serveslot/state /etc/serveslot/trusted
# Older AppArmor (no abi 4.0) cannot parse the profile and needs none.
if command -v apparmor_parser >/dev/null && [ -d /sys/kernel/security/apparmor ]; then
  apparmor_parser -r -T -W /etc/apparmor.d/serveslotd 2>/dev/null || true
fi
if [ -d /run/systemd/system ]; then
  systemctl daemon-reload || true
  # upgrade or downgrade: a running service moves to the new binary
  if [ "$1" = configure ] && [ -n "${2:-}" ]; then systemctl try-restart serveslotd || true; fi
fi
[ -n "${2:-}" ] || echo "serveslot: start with 'systemctl enable --now serveslotd'; plugins go in /var/lib/serveslot/slots"
EOF
cat > "$T/DEBIAN/prerm" <<'EOF'
#!/bin/sh
set -e
if [ -d /run/systemd/system ] && [ "$1" = remove ]; then
  systemctl disable --now serveslotd >/dev/null 2>&1 || true
fi
EOF
cat > "$T/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if [ -d /run/systemd/system ]; then
  systemctl daemon-reload || true
fi
if [ "$1" = remove ] && command -v apparmor_parser >/dev/null && [ -f /etc/apparmor.d/serveslotd ]; then
  apparmor_parser -R /etc/apparmor.d/serveslotd 2>/dev/null || true
fi
if [ "$1" = purge ]; then
  rm -rf /var/lib/serveslot /etc/serveslot
fi
EOF
chmod 755 "$T/DEBIAN/postinst" "$T/DEBIAN/prerm" "$T/DEBIAN/postrm"
DEB="serveslot_${VERSION}_${DEB_ARCH}.deb"
stamp "$T"
dpkg-deb --root-owner-group -Zxz --build "$T" "$OUT/$DEB" >/dev/null

# .rpm (same files; Fedora/RHEL paths for the library and the Python module)
FILES=("$TGZ.tar.gz" "$DEB")
if command -v rpmbuild >/dev/null; then
  R="$STAGE/rpmroot"
  mkdir -p "$R"
  cp -a "$T/usr" "$R/usr"
  mkdir -p "$R/usr/lib64" "$R/usr/share/serveslot/python"
  mv "$R/usr/lib/$MULTI/libserveslot.so" "$R/usr/lib64/"
  rmdir "$R/usr/lib/$MULTI"
  mv "$R/usr/lib/python3/dist-packages/serveslot_plugin.py" "$R/usr/share/serveslot/python/"
  rm -r "$R/usr/lib/python3"
  cat > "$STAGE/serveslot.spec" <<EOF
Name: serveslot
Version: $VERSION
Release: 1
Summary: Plugin host with zero-copy data paths and crash isolation
License: AGPL-3.0-only
URL: https://github.com/muskec06/serveslot
AutoReqProv: no
Requires: glibc >= 2.36
%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none
%global use_source_date_epoch_as_buildtime 1
%global clamp_mtime_to_source_epoch 1
%global _buildhost serveslot
%description
serveslotd runs every plugin in its own sandboxed process at native
speed; plugins exchange records through shared memory without copies.
Includes the embedding library and the C and Python plugin SDKs.
%install
cp -a $R/. %{buildroot}/
%files
/usr/bin/serveslotd
/usr/lib/systemd/system/serveslotd.service
/usr/lib/systemd/user/serveslotd.service
/usr/lib64/libserveslot.so
/usr/include/serveslot.h
/usr/include/serveslot_plugin.h
/usr/share/serveslot
/usr/share/doc/serveslot
%post
mkdir -p /var/lib/serveslot/slots /var/lib/serveslot/state /etc/serveslot/trusted
/sbin/ldconfig || true
if [ -d /run/systemd/system ]; then systemctl daemon-reload || true; fi
echo "serveslot: start with 'systemctl enable --now serveslotd'; plugins go in /var/lib/serveslot/slots"
%preun
if [ \$1 -eq 0 ] && [ -d /run/systemd/system ]; then systemctl disable --now serveslotd >/dev/null 2>&1 || true; fi
%postun
/sbin/ldconfig || true
if [ -d /run/systemd/system ]; then systemctl daemon-reload || true; fi
if [ \$1 -ge 1 ] && [ -d /run/systemd/system ]; then systemctl try-restart serveslotd || true; fi
EOF
  stamp "$R"
  rpmbuild -bb --quiet --target "$ARCH" --define "_topdir $STAGE/rpm" "$STAGE/serveslot.spec" >/dev/null
  RPM="serveslot-$VERSION-1.$ARCH.rpm"
  cp "$STAGE/rpm/RPMS/$ARCH/$RPM" "$OUT/$RPM"
  FILES+=("$RPM")
else
  echo "rpmbuild not found: no .rpm" >&2
fi

SUMS="SHA256SUMS-linux-$ARCH"
(cd "$OUT" && sha256sum "${FILES[@]}" > "$SUMS")
if [ -n "$KEY" ]; then
  "$REL/serveslotd" sign-sums "$OUT/$SUMS" --sign "$KEY"
fi
ls -l "$OUT"
