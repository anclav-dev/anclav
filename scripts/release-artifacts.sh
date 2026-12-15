#!/usr/bin/env bash
# Packages a built anclav.app into a release DMG (or ZIP), writes SHA256SUMS.txt,
# and renders an updated Homebrew Cask (anclav.rb) with exact version and SHA-256.
#
# Usage:
#   scripts/release-artifacts.sh --app <path/to/anclav.app> \
#     [--version <X.Y.Z>] [--out <dir>] [--format dmg|zip] \
#     [--template <path/to/anclav.rb>] [--arch arm64]
#
# Outputs (default: build/release/):
#   anclav-<version>-macos-arm64.dmg  (or .zip with --format zip)
#   SHA256SUMS.txt
#   anclav.rb
set -euo pipefail

export LC_ALL=C

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd -P)"
TEMPLATE_PATH="${REPO_ROOT}/packaging/homebrew/anclav.rb"
OUT_DIR="${REPO_ROOT}/build/release"
FORMAT="dmg"
ARCH="arm64"
APP_PATH=""
VERSION=""

usage() {
  cat >&2 <<'EOF'
usage: scripts/release-artifacts.sh --app <path/to/anclav.app> [--version <X.Y.Z>] [--out <dir>] [--format dmg|zip] [--template <cask.rb>] [--arch <arm64>]
EOF
  exit 2
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --app)
      [[ $# -ge 2 ]] || usage
      APP_PATH="$2"
      shift 2
      ;;
    --version)
      [[ $# -ge 2 ]] || usage
      VERSION="$2"
      shift 2
      ;;
    --out)
      [[ $# -ge 2 ]] || usage
      OUT_DIR="$2"
      shift 2
      ;;
    --format)
      [[ $# -ge 2 ]] || usage
      FORMAT="$2"
      shift 2
      ;;
    --template)
      [[ $# -ge 2 ]] || usage
      TEMPLATE_PATH="$2"
      shift 2
      ;;
    --arch)
      [[ $# -ge 2 ]] || usage
      ARCH="$2"
      shift 2
      ;;
    -h|--help)
      usage
      ;;
    *)
      usage
      ;;
  esac
done

[[ -n "$APP_PATH" ]] || usage

if [[ "$FORMAT" != "dmg" && "$FORMAT" != "zip" ]]; then
  echo "release-artifacts: --format must be 'dmg' or 'zip' (got '$FORMAT')" >&2
  exit 2
fi

APP_PATH="${APP_PATH%/}"

if [[ ! -d "$APP_PATH" || "${APP_PATH##*.}" != "app" || ! -f "${APP_PATH}/Contents/Info.plist" ]]; then
  echo "release-artifacts: --app must point to a built .app bundle containing Contents/Info.plist: $APP_PATH" >&2
  exit 1
fi

if [[ ! -f "$TEMPLATE_PATH" ]]; then
  echo "release-artifacts: Homebrew Cask template not found: $TEMPLATE_PATH" >&2
  exit 1
fi

for cmd in ditto shasum python3 codesign otool; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "release-artifacts: required tool not found: $cmd" >&2
    exit 1
  fi
done

if [[ "$FORMAT" == "dmg" ]] && ! command -v hdiutil >/dev/null 2>&1; then
  echo "release-artifacts: hdiutil not found (use --format zip if not on macOS)" >&2
  exit 1
fi

read_workspace_version() {
  python3 - "$1" <<'PY'
import re
import sys

with open(sys.argv[1], "r", encoding="utf-8") as fh:
    text = fh.read()
in_pkg = False
for line in text.splitlines():
    stripped = line.strip()
    if stripped.startswith("["):
        in_pkg = stripped == "[workspace.package]"
        continue
    if in_pkg:
        m = re.match(r'^version\s*=\s*"([^"]+)"', stripped)
        if m:
            print(m.group(1))
            sys.exit(0)
sys.exit(1)
PY
}

# Default version to workspace.package.version from Cargo.toml if not passed.
if [[ -z "$VERSION" ]]; then
  VERSION="$(read_workspace_version "${REPO_ROOT}/Cargo.toml")"
fi

if ! [[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$ ]]; then
  echo "release-artifacts: invalid semver version: $VERSION" >&2
  exit 1
fi

if ! [[ "$ARCH" =~ ^[A-Za-z0-9_]+$ ]]; then
  echo "release-artifacts: invalid architecture label: $ARCH" >&2
  exit 1
fi

APP_PATH="$(cd "$APP_PATH" && pwd -P)"
TEMPLATE_PATH="$(cd "$(dirname "$TEMPLATE_PATH")" && pwd -P)/$(basename "$TEMPLATE_PATH")"

# Fail-closed pre-packaging verification of the built .app bundle.
for rel in \
  "Contents/MacOS/anclav-desktop" \
  "Contents/MacOS/anclav" \
  "Contents/MacOS/anclav-vmm"; do
  if [[ ! -f "${APP_PATH}/${rel}" || ! -x "${APP_PATH}/${rel}" ]]; then
    echo "release-artifacts: missing or non-executable bundle binary: ${rel}" >&2
    exit 1
  fi
done

for rel in \
  "Contents/Frameworks/libkrun.1.dylib" \
  "Contents/Resources/extensions/session-transfer/manifest.json"; do
  if [[ ! -f "${APP_PATH}/${rel}" ]]; then
    echo "release-artifacts: missing required bundle file: ${rel}" >&2
    exit 1
  fi
done

BUNDLE_VERSION="$(python3 - "${APP_PATH}/Contents/Info.plist" <<'PY'
import plistlib
import sys

with open(sys.argv[1], "rb") as fh:
    plist = plistlib.load(fh)
ver = plist.get("CFBundleShortVersionString")
if not isinstance(ver, str) or not ver:
    sys.exit(1)
print(ver)
PY
)"
if [[ "$BUNDLE_VERSION" != "$VERSION" ]]; then
  echo "release-artifacts: Info.plist CFBundleShortVersionString ($BUNDLE_VERSION) != version ($VERSION)" >&2
  exit 1
fi

EXT_VERSION="$(python3 - "${APP_PATH}/Contents/Resources/extensions/session-transfer/manifest.json" <<'PY'
import json
import sys

with open(sys.argv[1], "r", encoding="utf-8") as fh:
    data = json.load(fh)
ver = data.get("version")
if not isinstance(ver, str) or not ver:
    sys.exit(1)
print(ver)
PY
)"

if ! codesign --verify --deep --strict "$APP_PATH" 2>&1; then
  echo "release-artifacts: codesign --verify --deep --strict failed: $APP_PATH" >&2
  exit 1
fi

VMM_BIN="${APP_PATH}/Contents/MacOS/anclav-vmm"
VMM_ENTITLEMENTS="$(codesign -d --entitlements - --xml "$VMM_BIN" 2>/dev/null || true)"
if [[ "$VMM_ENTITLEMENTS" != *"com.apple.security.hypervisor"* ]]; then
  echo "release-artifacts: anclav-vmm is missing com.apple.security.hypervisor entitlement" >&2
  exit 1
fi

for signed_target in \
  "$APP_PATH" \
  "${APP_PATH}/Contents/MacOS/anclav-desktop" \
  "${APP_PATH}/Contents/MacOS/anclav" \
  "$VMM_BIN" \
  "${APP_PATH}/Contents/Frameworks/libkrun.1.dylib"; do
  sign_info="$(codesign -dvv "$signed_target" 2>&1 || true)"
  if [[ "$sign_info" == *"Anclav Local Dev"* ]]; then
    echo "release-artifacts: refusing dev-signed artifact (Anclav Local Dev): $signed_target" >&2
    exit 1
  fi
done

VMM_OTOOL="$(otool -l "$VMM_BIN")"
python3 - "$VMM_OTOOL" <<'PY'
import sys

rpaths = []
in_rpath = False
for raw in sys.argv[1].splitlines():
    line = raw.strip()
    if line.startswith("cmd "):
        in_rpath = line.split() == ["cmd", "LC_RPATH"]
        continue
    if in_rpath and line.startswith("path "):
        rest = line[len("path "):]
        path = rest.rsplit(" (offset ", 1)[0].strip()
        if path:
            rpaths.append(path)
        in_rpath = False

if "@executable_path/../Frameworks" not in rpaths:
    print(f"release-artifacts: anclav-vmm missing @executable_path/../Frameworks LC_RPATH (found {rpaths})", file=sys.stderr)
    sys.exit(1)

for rp in rpaths:
    if "/Users/" in rp or not (rp == "@executable_path" or rp.startswith("@executable_path/")):
        print(f"release-artifacts: anclav-vmm contains disallowed build-host LC_RPATH: {rp}", file=sys.stderr)
        sys.exit(1)
PY

mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd -P)"

TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/anclav-release.XXXXXX")"
trap 'rm -rf "$TMP_DIR"' EXIT

# Stage under strictly lowercase anclav.app regardless of build bundle casing.
STAGE_DIR="${TMP_DIR}/stage"
mkdir -p "$STAGE_DIR"
ditto "$APP_PATH" "${STAGE_DIR}/anclav.app"

ARCHIVE_NAME="anclav-${VERSION}-macos-${ARCH}.${FORMAT}"
ARCHIVE_PATH="${OUT_DIR}/${ARCHIVE_NAME}"
rm -f "$ARCHIVE_PATH"

if [[ "$FORMAT" == "dmg" ]]; then
  ln -s /Applications "${STAGE_DIR}/Applications"
  BG_SCRIPT="${SCRIPT_DIR}/dmg-background.py"
  BG_FILE=""
  if [[ -f "$BG_SCRIPT" ]] && python3 -c "import PIL" >/dev/null 2>&1; then
    mkdir -p "${STAGE_DIR}/.background"
    if command -v tiffutil >/dev/null 2>&1; then
      BG_NAME="background.tiff"
    else
      BG_NAME="background.png"
    fi
    python3 "$BG_SCRIPT" "${STAGE_DIR}/.background/${BG_NAME}"
    BG_FILE="${BG_NAME}"
  fi

  RW_DMG="${TMP_DIR}/anclav-rw.dmg"
  hdiutil create \
    -volname "anclav" \
    -srcfolder "$STAGE_DIR" \
    -fs HFS+ \
    -fsargs "-c c=64,a=16,e=16" \
    -ov \
    -format UDRW \
    "$RW_DMG" >/dev/null

  ATTACH_OUT="$(hdiutil attach -readwrite -noverify -noautoopen "$RW_DMG")"
  ATTACH_DEV="$(printf '%s\n' "$ATTACH_OUT" | awk '/^\/dev\// { print $1; exit }')"
  MOUNT_DIR="$(printf '%s\n' "$ATTACH_OUT" | sed -n 's/.*\(\/Volumes\/.*\)$/\1/p' | head -n 1)"
  if [[ -z "$ATTACH_DEV" || -z "$MOUNT_DIR" || ! -d "$MOUNT_DIR" ]]; then
    echo "release-artifacts: failed to attach RW DMG" >&2
    exit 1
  fi
  cleanup_dmg() {
    if [[ -n "${ATTACH_DEV:-}" ]]; then
      hdiutil detach "$ATTACH_DEV" -force >/dev/null 2>&1 || true
    fi
    rm -rf "$TMP_DIR"
  }
  trap cleanup_dmg EXIT

  if [[ -n "$BG_FILE" && -d "${MOUNT_DIR}/.background" ]]; then
    chflags hidden "${MOUNT_DIR}/.background" 2>/dev/null || true
    if command -v SetFile >/dev/null 2>&1; then
      SetFile -a V "${MOUNT_DIR}/.background" 2>/dev/null || true
    fi
  fi

  if command -v osascript >/dev/null 2>&1; then
    osascript - "$MOUNT_DIR" "$BG_FILE" <<'APPLESCRIPT'
on run argv
  set mountPath to item 1 of argv
  set bgName to item 2 of argv
  set mountAlias to (POSIX file mountPath) as alias
  tell application "Finder"
    open mountAlias
    delay 0.8
    set win to front Finder window
    set current view of win to icon view
    set toolbar visible of win to false
    set statusbar visible of win to false
    set pathbar visible of win to false
    set the bounds of win to {220, 160, 760, 528}
    set viewOptions to the icon view options of win
    set arrangement of viewOptions to not arranged
    set icon size of viewOptions to 112
    set text size of viewOptions to 13
    if bgName is not "" then
      set bgAlias to (POSIX file (mountPath & "/.background/" & bgName)) as alias
      set background picture of viewOptions to bgAlias
    end if
    set position of item "anclav.app" of win to {145, 142}
    set position of item "Applications" of win to {395, 142}
    update mountAlias without registering applications
    delay 1.5
    close win
  end tell
end run
APPLESCRIPT
  fi

  sync
  rm -rf "${MOUNT_DIR}/.fseventsd" "${MOUNT_DIR}/.Trashes" 2>/dev/null || true
  chmod -Rf go-w "$MOUNT_DIR" 2>/dev/null || true
  hdiutil detach "$ATTACH_DEV" >/dev/null 2>&1 || hdiutil detach "$ATTACH_DEV" -force >/dev/null
  ATTACH_DEV=""

  hdiutil convert \
    "$RW_DMG" \
    -format UDZO \
    -imagekey zlib-level=9 \
    -ov \
    -o "$ARCHIVE_PATH" >/dev/null
else
  ditto -c -k --sequesterRsrc --keepParent "${STAGE_DIR}/anclav.app" "$ARCHIVE_PATH"
fi

ARCHIVE_SHA256="$(shasum -a 256 "$ARCHIVE_PATH" | awk '{print $1}')"

# Write SHA256SUMS.txt covering the packaged app archive plus current-version
# extension ZIPs present in OUT_DIR (ignoring stale older extension ZIPs).
SUMS_PATH="${OUT_DIR}/SHA256SUMS.txt"
(
  cd "$OUT_DIR"
  files=("$ARCHIVE_NAME")
  for browser in chrome firefox; do
    ext_zip="anclav-session-transfer-${browser}-${EXT_VERSION}.zip"
    if [[ -f "$ext_zip" ]]; then
      files+=("$ext_zip")
    fi
  done
  shasum -a 256 "${files[@]}" > "$SUMS_PATH"
  shasum -a 256 -c "$SUMS_PATH" >/dev/null
)

# Render updated Homebrew Cask with exact version, SHA-256, and archive extension.
CASK_OUT="${OUT_DIR}/anclav.rb"
python3 - "$TEMPLATE_PATH" "$CASK_OUT" "$VERSION" "$ARCHIVE_SHA256" "$FORMAT" <<'PY'
import re
import sys

template_path, out_path, version, sha256, fmt = sys.argv[1:6]
with open(template_path, "r", encoding="utf-8") as fh:
    text = fh.read()

text, n_ver = re.subn(r'^(\s*version\s+)"[^"]*"', rf'\1"{version}"', text, count=1, flags=re.MULTILINE)
text, n_sha = re.subn(r'^(\s*sha256\s+)"[^"]*"', rf'\1"{sha256}"', text, count=1, flags=re.MULTILINE)
text, n_ext = re.subn(
    r'(anclav-#\{version\}-macos-#\{arch\}\.)(?:dmg|zip)',
    rf'\g<1>{fmt}',
    text,
    count=1,
)

if n_ver != 1 or n_sha != 1 or n_ext != 1:
    print(
        f"release-artifacts: template substitution failed (version={n_ver}, sha256={n_sha}, ext={n_ext})",
        file=sys.stderr,
    )
    sys.exit(1)

with open(out_path, "w", encoding="utf-8") as fh:
    fh.write(text)
PY

printf 'packaged: %s\n' "$ARCHIVE_PATH"
printf 'sha256:   %s\n' "$ARCHIVE_SHA256"
printf 'sums:     %s\n' "$SUMS_PATH"
printf 'cask:     %s\n' "$CASK_OUT"
