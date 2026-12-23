#!/bin/bash
# Packages Linux release assets for anclav (CLI tarball, Debian .deb, and AppImage/AppDir).
# Must be run on a Linux host (x86_64 or aarch64) with built release binaries:
#   anclav, anclav-vmm, anclav-desktop (built with --features tauri/custom-protocol), libkrun.so.1.
#
# Usage:
#   scripts/package-linux.sh <version> <bin-dir> <out-dir>
#
# Environment:
#   PARTS_DIR             Directory with remote server parts (default: <repo>/build/remote)
#   REQUIRE_SERVER_PARTS  Set to 1 to fail if <PARTS_DIR>/parts.json is missing or invalid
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

# Stage shared resources once (browser extension without tests, plus optional remote server parts).
EXT_SRC="$ROOT/extensions/session-transfer"
if [ -L "$EXT_SRC" ] || [ ! -d "$EXT_SRC" ] || [ -L "$EXT_SRC/manifest.json" ] || [ ! -f "$EXT_SRC/manifest.json" ]; then
  echo "package-linux.sh: missing $EXT_SRC/manifest.json" >&2
  exit 1
fi
EXT_STAGE="$WORK/resources/extensions/session-transfer"
mkdir -p "$EXT_STAGE"
cp -RP --preserve=mode,timestamps "$EXT_SRC/." "$EXT_STAGE/"
rm -rf "$EXT_STAGE/test"
find "$EXT_STAGE" -name '.DS_Store' -delete
if [ -n "$(find "$EXT_STAGE" -type l -print -quit)" ]; then
  echo "package-linux.sh: refusing symlink inside $EXT_SRC" >&2
  exit 1
fi
chmod -R a+rX "$EXT_STAGE"

PARTS_SRC="${PARTS_DIR:-$ROOT/build/remote}"
PARTS_STAGE=""
if [ -L "$PARTS_SRC" ] || [ -L "$PARTS_SRC/parts.json" ]; then
  echo "package-linux.sh: refusing symlink in $PARTS_SRC" >&2
  exit 1
fi
if [ -f "$PARTS_SRC/parts.json" ]; then
  PARTS_STAGE="$WORK/resources/server-parts"
  mkdir -p "$PARTS_STAGE"
  install -m 644 "$PARTS_SRC/parts.json" "$PARTS_STAGE/parts.json"
  if command -v python3 >/dev/null 2>&1; then
    PART_FILES="$(python3 -B - "$PARTS_SRC" "$VERSION" "${REQUIRE_SERVER_PARTS:-0}" <<'PY'
import hashlib, json, re, sys
from pathlib import Path

src = Path(sys.argv[1])
version = sys.argv[2]
strict = sys.argv[3] == "1"
manifest_path = src / "parts.json"
data = json.loads(manifest_path.read_text(encoding="utf-8"))
parts = data.get("parts")
if not isinstance(parts, list) or not parts:
    sys.exit(f"package-linux.sh: {manifest_path} has no parts entries")
name_re = re.compile(r"^anclav-remote-[A-Za-z0-9._+-]+\.tar\.gz$")
seen = set()
for entry in parts:
    if not isinstance(entry, dict):
        sys.exit(f"package-linux.sh: invalid entry in {manifest_path}")
    name = entry.get("file", "")
    arch = entry.get("arch", "")
    part_ver = entry.get("version", "")
    want_sha = entry.get("sha256", "")
    if not isinstance(name, str) or ".." in name or not name_re.match(name):
        sys.exit(f"package-linux.sh: disallowed part filename in {manifest_path}: {name!r}")
    p = src / name
    if p.is_symlink() or not p.is_file():
        sys.exit(f"package-linux.sh: missing or symlinked remote part {p}")
    if strict:
        if not isinstance(part_ver, str) or not part_ver.startswith(f"{version}+"):
            sys.exit(f"package-linux.sh: remote part {name} has version {part_ver!r}, expected {version}+*")
        if not isinstance(arch, str) or name != f"anclav-remote-{part_ver}-{arch}.tar.gz":
            sys.exit(f"package-linux.sh: remote part {name} does not match arch={arch!r} version={part_ver!r}")
        h = hashlib.sha256()
        with open(p, "rb") as fh:
            for chunk in iter(lambda: fh.read(1 << 20), b""):
                h.update(chunk)
        if h.hexdigest() != want_sha:
            sys.exit(f"package-linux.sh: sha256 mismatch for {p}")
    if name not in seen:
        seen.add(name)
        print(name)
PY
)"
    while IFS= read -r part_name; do
      [ -n "$part_name" ] || continue
      install -m 644 "$PARTS_SRC/$part_name" "$PARTS_STAGE/$part_name"
    done <<< "$PART_FILES"
  elif [ "${REQUIRE_SERVER_PARTS:-0}" = "1" ]; then
    echo "package-linux.sh: python3 is required to verify server-parts when REQUIRE_SERVER_PARTS=1" >&2
    exit 1
  else
    part_count=0
    for part_file in "$PARTS_SRC"/anclav-remote-*.tar.gz; do
      [ -e "$part_file" ] || continue
      if [ -L "$part_file" ] || [ ! -f "$part_file" ]; then
        echo "package-linux.sh: refusing non-regular remote part $part_file" >&2
        exit 1
      fi
      install -m 644 "$part_file" "$PARTS_STAGE/$(basename "$part_file")"
      part_count=$((part_count + 1))
    done
    if [ "$part_count" -eq 0 ]; then
      echo "package-linux.sh: $PARTS_SRC/parts.json exists but no anclav-remote-*.tar.gz found" >&2
      exit 1
    fi
  fi
elif [ "${REQUIRE_SERVER_PARTS:-0}" = "1" ]; then
  echo "package-linux.sh: missing $PARTS_SRC/parts.json (REQUIRE_SERVER_PARTS=1)" >&2
  exit 1
else
  echo "package-linux.sh: warning: $PARTS_SRC/parts.json not found; skipping server-parts" >&2
fi

install_shared_resources() {
  local share_dir="$1"
  mkdir -p "$share_dir/extensions/session-transfer"
  cp -RP --preserve=mode,timestamps "$EXT_STAGE/." "$share_dir/extensions/session-transfer/"
  if [ -n "$PARTS_STAGE" ]; then
    mkdir -p "$share_dir/server-parts"
    cp -RP --preserve=mode,timestamps "$PARTS_STAGE/." "$share_dir/server-parts/"
  fi
  find "$share_dir" -type d -exec chmod 755 {} +
}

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
  install_shared_resources "$DEB_ROOT/usr/share/anclav"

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
install_shared_resources "$APPDIR/usr/share/anclav"

cat > "$APPDIR/anclav.desktop" <<'EOF'
[Desktop Entry]
Name=anclav
Comment=Isolated Linux microVMs with private networking and built-in browser
Exec=anclav-desktop
Icon=anclav
Terminal=false
Type=Application
Categories=Development;System;Utility;
StartupWMClass=anclav-desktop
EOF

if ! command -v python3 >/dev/null 2>&1; then
  echo "package-linux.sh: python3 is required to bundle AppImage runtime libraries" >&2
  exit 1
fi
python3 -B "$ROOT/scripts/bundle-appimage-deps.py" "$APPDIR"

cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
set -eu
if [ -n "${APPDIR:-}" ] && [ -d "${APPDIR}" ]; then
  HERE="${APPDIR}"
else
  HERE="$(dirname "$(readlink -f "$0")")"
fi
export PATH="${HERE}/usr/bin${PATH:+:${PATH}}"
if [ "${1:-}" = "--cli" ]; then
  shift
  exec "${HERE}/usr/bin/anclav" "$@"
fi
export LD_LIBRARY_PATH="${HERE}/usr/lib:${HERE}/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders${LD_LIBRARY_PATH:+:${LD_LIBRARY_PATH}}"
export XDG_DATA_DIRS="${HERE}/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
if [ -f "${HERE}/usr/share/glib-2.0/schemas/gschemas.compiled" ]; then
  export GSETTINGS_SCHEMA_DIR="${HERE}/usr/share/glib-2.0/schemas"
fi
export WEBKIT_EXEC_PATH="${HERE}/usr/lib/webkit2gtk-4.1"
export WEBKIT_INJECTED_BUNDLE_PATH="${HERE}/usr/lib/webkit2gtk-4.1/injected-bundle"
if [ -d "${HERE}/usr/lib/gio/modules" ]; then
  export GIO_MODULE_DIR="${HERE}/usr/lib/gio/modules"
fi
if [ -f "${HERE}/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache" ]; then
  export GDK_PIXBUF_MODULE_FILE="${HERE}/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache"
  export GDK_PIXBUF_MODULEDIR="${HERE}/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders"
fi
cd "${HERE}"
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
