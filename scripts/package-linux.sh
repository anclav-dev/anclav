#!/bin/bash
# Packages Linux release assets for anclav (CLI tarball, Debian .deb, and AppImage/AppDir).
# Must be run on a Linux host (x86_64 or aarch64) with built release binaries:
#   anclav, anclav-vmm, anclav-desktop (built with --features tauri/custom-protocol), libkrun.so.1.
#
# Usage:
#   scripts/package-linux.sh <version> <bin-dir> <out-dir>
set -euo pipefail

if [ "$#" -ne 3 ]; then
  echo "usage: $0 <version> <bin-dir> <out-dir>" >&2
  exit 2
fi

VERSION="${1#v}"
BIN_DIR="$(cd "$2" && pwd)"
OUT_DIR="$3"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

UNAME_ARCH="$(uname -m)"
case "$UNAME_ARCH" in
  x86_64|amd64)
    ASSET_ARCH="x86_64"
    DEB_ARCH="amd64"
    ;;
  aarch64|arm64)
    ASSET_ARCH="arm64"
    DEB_ARCH="arm64"
    ;;
  *)
    echo "package-linux.sh: unsupported arch: $UNAME_ARCH" >&2
    exit 1
    ;;
esac

for req in anclav anclav-vmm anclav-desktop libkrun.so.1; do
  if [ ! -f "$BIN_DIR/$req" ]; then
    echo "package-linux.sh: missing $BIN_DIR/$req" >&2
    exit 1
  fi
done

mkdir -p "$OUT_DIR"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/anclav-pkg-linux.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

# 1. CLI + VMM tarball (`anclav-cli-<ver>-linux-<arch>.tar.gz`)
CLI_STAGE="$WORK/anclav-cli-${VERSION}-linux-${ASSET_ARCH}"
mkdir -p "$CLI_STAGE"
install -m 755 "$BIN_DIR/anclav" "$CLI_STAGE/anclav"
install -m 755 "$BIN_DIR/anclav-vmm" "$CLI_STAGE/anclav-vmm"
install -m 644 "$BIN_DIR/libkrun.so.1" "$CLI_STAGE/libkrun.so.1"
ln -sf libkrun.so.1 "$CLI_STAGE/libkrun.so"
cat > "$CLI_STAGE/README-linux.txt" <<'EOF'
anclav for Linux (CLI + VMM)

1. Put `anclav`, `anclav-vmm`, and `libkrun.so.1` in the same directory
   (e.g. ~/.local/lib/anclav) and symlink `anclav` into ~/.local/bin/anclav.
2. Ensure KVM access is enabled for your user:
     sudo usermod -aG kvm "$USER"
   Then log out and back in.
3. Verify your setup:
     anclav doctor
EOF
CLI_TAR="$OUT_DIR/anclav-cli-${VERSION}-linux-${ASSET_ARCH}.tar.gz"
tar -C "$WORK" -czf "$CLI_TAR" "anclav-cli-${VERSION}-linux-${ASSET_ARCH}"
echo "packed $CLI_TAR"

# 2. Debian package (`anclav_<ver>_<deb_arch>.deb`)
if command -v dpkg-deb >/dev/null 2>&1; then
  DEB_ROOT="$WORK/deb"
  mkdir -p "$DEB_ROOT/DEBIAN" \
    "$DEB_ROOT/usr/lib/anclav" \
    "$DEB_ROOT/usr/bin" \
    "$DEB_ROOT/usr/share/applications" \
    "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps"

  install -m 755 "$BIN_DIR/anclav-desktop" "$DEB_ROOT/usr/lib/anclav/anclav-desktop"
  install -m 755 "$BIN_DIR/anclav" "$DEB_ROOT/usr/lib/anclav/anclav"
  install -m 755 "$BIN_DIR/anclav-vmm" "$DEB_ROOT/usr/lib/anclav/anclav-vmm"
  install -m 644 "$BIN_DIR/libkrun.so.1" "$DEB_ROOT/usr/lib/anclav/libkrun.so.1"
  ln -sf libkrun.so.1 "$DEB_ROOT/usr/lib/anclav/libkrun.so"
  ln -sf ../lib/anclav/anclav "$DEB_ROOT/usr/bin/anclav"
  ln -sf ../lib/anclav/anclav-desktop "$DEB_ROOT/usr/bin/anclav-desktop"
  install -m 644 "$ROOT/apps/desktop/icons/128x128@2x.png" \
    "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps/anclav.png"

  cat > "$DEB_ROOT/usr/share/applications/anclav.desktop" <<'EOF'
[Desktop Entry]
Name=anclav
Comment=Isolated Linux microVMs with private networking and built-in browser
Exec=/usr/lib/anclav/anclav-desktop
Icon=anclav
Terminal=false
Type=Application
Categories=Development;System;Utility;
StartupWMClass=anclav-desktop
EOF

  INSTALLED_KB="$(du -sk "$DEB_ROOT/usr" | awk '{print $1}')"
  cat > "$DEB_ROOT/DEBIAN/control" <<EOF
Package: anclav
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${DEB_ARCH}
Installed-Size: ${INSTALLED_KB}
Depends: libwebkit2gtk-4.1-0, libgtk-3-0t64 | libgtk-3-0, libayatana-appindicator3-1 | libappindicator3-1, openssh-client
Recommends: libsecret-tools, wl-clipboard | xclip, gocryptfs, fuse3
Maintainer: anclav <hello@anclav.sh>
Homepage: https://anclav.sh
Description: Isolated Linux microVMs with private networking and built-in browser
 anclav runs each workspace in its own hardware-virtualized KVM microVM
 with isolated networking, encrypted Secret Store, and built-in browser.
EOF

  chmod 644 "$DEB_ROOT/usr/share/applications/anclav.desktop"
  chmod 644 "$DEB_ROOT/DEBIAN/control"
  find "$DEB_ROOT" -type d -exec chmod 755 {} +

  DEB_OUT="$OUT_DIR/anclav_${VERSION}_${DEB_ARCH}.deb"
  dpkg-deb --root-owner-group --build "$DEB_ROOT" "$DEB_OUT" >/dev/null
  echo "packed $DEB_OUT"
fi

# 3. Portable AppDir & AppImage (`anclav-<ver>-linux-<arch>.AppImage`)
APPDIR="$WORK/anclav.AppDir"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/icons/hicolor/256x256/apps"
install -m 755 "$BIN_DIR/anclav-desktop" "$APPDIR/usr/bin/anclav-desktop"
install -m 755 "$BIN_DIR/anclav" "$APPDIR/usr/bin/anclav"
install -m 755 "$BIN_DIR/anclav-vmm" "$APPDIR/usr/bin/anclav-vmm"
install -m 644 "$BIN_DIR/libkrun.so.1" "$APPDIR/usr/bin/libkrun.so.1"
ln -sf libkrun.so.1 "$APPDIR/usr/bin/libkrun.so"
install -m 644 "$ROOT/apps/desktop/icons/128x128@2x.png" "$APPDIR/anclav.png"
install -m 644 "$ROOT/apps/desktop/icons/128x128@2x.png" \
  "$APPDIR/usr/share/icons/hicolor/256x256/apps/anclav.png"

cat > "$APPDIR/anclav.desktop" <<'EOF'
[Desktop Entry]
Name=anclav
Comment=Isolated Linux microVMs with private networking and built-in browser
Exec=anclav-desktop
Icon=anclav
Terminal=false
Type=Application
Categories=Development;System;Utility;
EOF

cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export PATH="${HERE}/usr/bin:${PATH}"
if [ "${1:-}" = "--cli" ]; then
  shift
  exec "${HERE}/usr/bin/anclav" "$@"
fi
exec "${HERE}/usr/bin/anclav-desktop" "$@"
EOF
chmod 755 "$APPDIR/AppRun"

if command -v appimagetool >/dev/null 2>&1; then
  APPIMAGE_OUT="$OUT_DIR/anclav-${VERSION}-linux-${ASSET_ARCH}.AppImage"
  APPIMAGE_EXTRACT_AND_RUN=1 ARCH="$UNAME_ARCH" appimagetool --no-appstream "$APPDIR" "$APPIMAGE_OUT" >/dev/null
  chmod 755 "$APPIMAGE_OUT"
  echo "packed $APPIMAGE_OUT"
else
  DESKTOP_TAR="$OUT_DIR/anclav-${VERSION}-linux-${ASSET_ARCH}.tar.gz"
  tar -C "$WORK" -czf "$DESKTOP_TAR" anclav.AppDir
  echo "packed $DESKTOP_TAR (install appimagetool to produce .AppImage directly)"
fi
