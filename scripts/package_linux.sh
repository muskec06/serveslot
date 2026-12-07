#!/usr/bin/env bash
# Linux packages (faz-4/03a): a .tar.gz and a .deb of serveslotd, the
# embedding library and the plugin SDKs, for the architecture of this
# machine. Build on the oldest glibc you support (CI: debian:12, D-053).
#
#   bash scripts/package_linux.sh [--out dist] [--no-build]
#
# Layout (the .deb; the .tar.gz holds the same tree under
# serveslot-<version>-linux-<arch>/ with the unit's paths unchanged):
#   /usr/bin/serveslotd
#   /usr/lib/systemd/system/serveslotd.service
#   /usr/lib/<multiarch>/libserveslot.so (static library: build from source)
#   /usr/include/serveslot.h, serveslot_plugin.h
#   /usr/lib/python3/dist-packages/serveslot_plugin.py
#   /usr/share/doc/serveslot/{copyright,CHANGELOG.md,THIRD_PARTY_NOTICES.md}
#   folders made at install: /var/lib/serveslot/{slots,state}, /etc/serveslot/trusted
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT="$ROOT/dist"
BUILD=1
while [ $# -gt 0 ]; do
  case "$1" in
    --out) OUT=$(realpath -m "$2"); shift 2 ;;
    --no-build) BUILD=0; shift ;;
    *) echo "usage: $0 [--out dir] [--no-build]" >&2; exit 2 ;;
  esac
done
cd "$ROOT"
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
tar -C "$STAGE" --owner=0 --group=0 --numeric-owner -czf "$OUT/$TGZ.tar.gz" "$TGZ"

# .deb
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
EOF
cat > "$T/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
mkdir -p /var/lib/serveslot/slots /var/lib/serveslot/state /etc/serveslot/trusted
if [ -d /run/systemd/system ]; then
  systemctl daemon-reload || true
fi
echo "serveslot: start with 'systemctl enable --now serveslotd'; plugins go in /var/lib/serveslot/slots"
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
if [ "$1" = purge ]; then
  rm -rf /var/lib/serveslot /etc/serveslot
fi
EOF
rm "$T/DEBIAN/conffiles"
chmod 755 "$T/DEBIAN/postinst" "$T/DEBIAN/prerm" "$T/DEBIAN/postrm"
DEB="serveslot_${VERSION}_${DEB_ARCH}.deb"
dpkg-deb --root-owner-group -Zxz --build "$T" "$OUT/$DEB" >/dev/null

(cd "$OUT" && sha256sum "$TGZ.tar.gz" "$DEB" > "SHA256SUMS-linux-$ARCH")
ls -l "$OUT"
