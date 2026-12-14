#!/bin/sh
# Official one-line installer for anclav (macOS Apple Silicon).
#
# Usage:
#   curl -fsSL https://anclav.sh/install.sh | sh
#   ANCLAV_VERSION=0.1.1 curl -fsSL https://anclav.sh/install.sh | sh
#
# Environment overrides:
#   ANCLAV_VERSION      Install a specific version (e.g. 0.1.1); default: latest
#   ANCLAV_INSTALL_DIR  Destination folder for anclav.app; default: /Applications
#   ANCLAV_BIN_DIR      Destination folder for the `anclav` CLI symlink
#   ANCLAV_NO_CLI=1     Skip installing the `anclav` CLI symlink
set -eu

REPO="anclav-dev/anclav"
RELEASES_BASE="https://github.com/${REPO}/releases"

info() {
  printf '%s\n' "$*"
}

fail() {
  printf 'anclav installer: %s\n' "$*" >&2
  exit 1
}

need_cmd() {
  command -v "$1" >/dev/null 2>&1 || fail "required tool not found: $1"
}

json_field() {
  # Extracts a flat string value from app-update.json without python3/jq
  # (avoids triggering the macOS Xcode Command Line Tools stub popup).
  sed -n "s/^[[:space:]]*\"$1\"[[:space:]]*:[[:space:]]*\"\([^\"]*\)\".*/\1/p" "$2" | head -n 1
}

OS="$(uname -s)"
ARCH="$(uname -m)"
if [ "$OS" != "Darwin" ]; then
  fail "anclav desktop currently supports macOS Apple Silicon only (detected: ${OS} ${ARCH})."
fi
if [ "$ARCH" != "arm64" ]; then
  fail "anclav requires Apple Silicon (arm64); Intel Macs (${ARCH}) are not supported."
fi

for cmd in curl tar shasum xattr mktemp sed awk grep codesign; do
  need_cmd "$cmd"
done

TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/anclav-install.XXXXXX")"
cleanup() {
  rm -rf "$TMP_DIR"
}
trap cleanup EXIT INT TERM

REQ_VERSION="${ANCLAV_VERSION:-}"
if [ -n "$REQ_VERSION" ]; then
  REQ_VERSION="${REQ_VERSION#v}"
  printf '%s\n' "$REQ_VERSION" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.-]+)?$' \
    || fail "invalid ANCLAV_VERSION: ${REQ_VERSION}"
  META_BASE="${RELEASES_BASE}/download/v${REQ_VERSION}"
else
  META_BASE="${RELEASES_BASE}/latest/download"
fi

MANIFEST="${TMP_DIR}/app-update.json"
SUMS="${TMP_DIR}/SHA256SUMS.txt"

info "==> Checking latest anclav release..."
curl --proto '=https' --tlsv1.2 -fsSL "${META_BASE}/app-update.json" -o "$MANIFEST" \
  || fail "failed to fetch release metadata from ${META_BASE}/app-update.json"
curl --proto '=https' --tlsv1.2 -fsSL "${META_BASE}/SHA256SUMS.txt" -o "$SUMS" \
  || fail "failed to fetch checksums from ${META_BASE}/SHA256SUMS.txt"

VERSION="$(json_field version "$MANIFEST")"
ASSET_FILE="$(json_field file "$MANIFEST")"
ASSET_URL="$(json_field url "$MANIFEST")"
EXPECTED_SHA="$(json_field sha256 "$MANIFEST")"

printf '%s\n' "$VERSION" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.-]+)?$' \
  || fail "unexpected version in release manifest"
printf '%s\n' "$ASSET_FILE" | grep -Eq '^anclav-[0-9A-Za-z._-]+-macos-arm64\.app\.tar\.gz$' \
  || fail "unexpected archive name in release manifest"
printf '%s\n' "$EXPECTED_SHA" | grep -Eq '^[0-9a-f]{64}$' \
  || fail "unexpected sha256 in release manifest"

EXPECTED_URL="${RELEASES_BASE}/download/v${VERSION}/${ASSET_FILE}"
if [ "$ASSET_URL" != "$EXPECTED_URL" ]; then
  fail "release manifest URL mismatch (expected ${EXPECTED_URL})"
fi

SUMS_SHA="$(awk -v f="$ASSET_FILE" '$2 == f { print $1; exit }' "$SUMS")"
if [ "$SUMS_SHA" != "$EXPECTED_SHA" ]; then
  fail "checksum mismatch between app-update.json and SHA256SUMS.txt"
fi

ARCHIVE="${TMP_DIR}/${ASSET_FILE}"
info "==> Downloading anclav v${VERSION} (macOS arm64)..."
if [ -t 2 ]; then
  curl --proto '=https' --tlsv1.2 --fail --location --progress-bar "$ASSET_URL" -o "$ARCHIVE" \
    || fail "download failed: ${ASSET_URL}"
else
  curl --proto '=https' --tlsv1.2 -fsSL "$ASSET_URL" -o "$ARCHIVE" \
    || fail "download failed: ${ASSET_URL}"
fi

info "==> Verifying SHA-256 checksum..."
ACTUAL_SHA="$(shasum -a 256 "$ARCHIVE" | awk '{print $1}')"
if [ "$ACTUAL_SHA" != "$EXPECTED_SHA" ]; then
  fail "SHA-256 verification failed (expected ${EXPECTED_SHA}, got ${ACTUAL_SHA})"
fi

STAGE_DIR="${TMP_DIR}/stage"
mkdir -p "$STAGE_DIR"
tar -xzf "$ARCHIVE" -C "$STAGE_DIR" || fail "failed to extract ${ASSET_FILE}"

STAGED_APP="${STAGE_DIR}/anclav.app"
[ -x "${STAGED_APP}/Contents/MacOS/anclav-desktop" ] || fail "archive is missing anclav-desktop"
[ -x "${STAGED_APP}/Contents/MacOS/anclav" ] || fail "archive is missing anclav CLI"
[ -x "${STAGED_APP}/Contents/MacOS/anclav-vmm" ] || fail "archive is missing anclav-vmm"

# Clear quarantine on the SHA-256-verified app bundle before verification and install.
xattr -dr com.apple.quarantine "$STAGED_APP" 2>/dev/null || true

codesign --verify --deep --strict "$STAGED_APP" >/dev/null 2>&1 \
  || fail "app bundle signature verification failed"
codesign -d --entitlements - --xml "${STAGED_APP}/Contents/MacOS/anclav-vmm" 2>/dev/null \
  | grep -q 'com.apple.security.hypervisor' \
  || fail "anclav-vmm is missing com.apple.security.hypervisor entitlement"

if [ -n "${ANCLAV_INSTALL_DIR:-}" ]; then
  INSTALL_DIR="$ANCLAV_INSTALL_DIR"
  mkdir -p "$INSTALL_DIR" || fail "cannot create ${INSTALL_DIR}"
  [ -w "$INSTALL_DIR" ] || fail "destination directory is not writable: ${INSTALL_DIR}"
else
  if [ -d "/Applications" ] && [ -w "/Applications" ]; then
    INSTALL_DIR="/Applications"
  else
    INSTALL_DIR="${HOME}/Applications"
    mkdir -p "$INSTALL_DIR" || fail "cannot create ${INSTALL_DIR}"
  fi
fi

DEST_APP="${INSTALL_DIR}/anclav.app"
BACKUP_APP="${INSTALL_DIR}/.anclav.app.prev.$$"

info "==> Installing to ${DEST_APP}..."
rm -rf "$BACKUP_APP"
if [ -d "$DEST_APP" ]; then
  mv "$DEST_APP" "$BACKUP_APP" || fail "failed to move existing ${DEST_APP} aside"
fi
if ! mv "$STAGED_APP" "$DEST_APP"; then
  if [ -d "$BACKUP_APP" ]; then
    mv "$BACKUP_APP" "$DEST_APP" 2>/dev/null || true
  fi
  fail "failed to install ${DEST_APP}"
fi
rm -rf "$BACKUP_APP"
xattr -dr com.apple.quarantine "$DEST_APP" 2>/dev/null || true

CLI_LINK=""
if [ "${ANCLAV_NO_CLI:-0}" != "1" ]; then
  BIN_DIR="${ANCLAV_BIN_DIR:-}"
  if [ -z "$BIN_DIR" ]; then
    if [ -d "/opt/homebrew/bin" ] && [ -w "/opt/homebrew/bin" ]; then
      BIN_DIR="/opt/homebrew/bin"
    elif [ -d "/usr/local/bin" ] && [ -w "/usr/local/bin" ]; then
      BIN_DIR="/usr/local/bin"
    else
      BIN_DIR="${HOME}/.local/bin"
      mkdir -p "$BIN_DIR"
    fi
  else
    mkdir -p "$BIN_DIR"
  fi
  if [ -w "$BIN_DIR" ]; then
    ln -sf "${DEST_APP}/Contents/MacOS/anclav" "${BIN_DIR}/anclav"
    CLI_LINK="${BIN_DIR}/anclav"
  fi
fi

info ""
info "anclav v${VERSION} installed successfully."
info "  App: ${DEST_APP}"
if [ -n "$CLI_LINK" ]; then
  info "  CLI: ${CLI_LINK}"
  case ":${PATH}:" in
    *":${BIN_DIR}:"*) ;;
    *)
      info ""
      info "Add the CLI to your PATH:"
      info "  export PATH=\"${BIN_DIR}:\$PATH\""
      ;;
  esac
fi
info ""
info "Launch with:"
info "  open \"${DEST_APP}\""
