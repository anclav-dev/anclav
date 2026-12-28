#!/bin/sh
# Official one-line installer for anclav (macOS Apple Silicon & Linux x86_64/arm64).
#
# Usage:
#   curl -fsSL https://anclav.sh/install.sh | sh
#   curl -fsSL https://anclav.sh/install.sh | ANCLAV_VERSION=0.3.8 sh
#
# Environment overrides:
#   ANCLAV_VERSION      Install a specific version (e.g. 0.3.8); default: latest
#   ANCLAV_INSTALL_DIR  Destination folder (macOS: /Applications; Linux: ~/.local/share/anclav-app)
#   ANCLAV_BIN_DIR      Destination folder for the `anclav` CLI symlink
#   ANCLAV_NO_CLI=1     Skip installing the `anclav` CLI symlink
#   ANCLAV_CLI_ONLY=1   (Linux) Install only the CLI + VMM tarball without Desktop AppImage
set -eu

REPO="anclav-dev/anclav"
RELEASES_BASE="https://github.com/${REPO}/releases"

info() { printf '%s\n' "$*"; }
fail() { printf 'anclav installer: %s\n' "$*" >&2; exit 1; }
need_cmd() { command -v "$1" >/dev/null 2>&1 || fail "required tool not found: $1"; }

NL='
'

validate_dir_path() {
  case "$2" in
    *"$NL"*|*'"'*|*'\'*|*'`'*|*'$'*)
      fail "unsupported characters in $1"
      ;;
  esac
  if printf '%s' "$2" | LC_ALL=C grep -q '[[:cntrl:]]'; then
    fail "invalid control characters in $1"
  fi
}

sh_single_quote() {
  _sq="$(printf '%s.\n' "$1" | LC_ALL=C sed -e "s/'/'\"'\"'/g")"
  printf "'%s'" "${_sq%.}"
}

sha256_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  else
    fail "neither sha256sum nor shasum found"
  fi
}

json_field() {
  sed -n "s/^[[:space:]]*\"$1\"[[:space:]]*:[[:space:]]*\"\([^\"]*\)\".*/\1/p" "$2" | head -n 1
}

download_file() {
  if [ -t 2 ]; then
    curl --proto '=https' --proto-redir '=https' --tlsv1.2 --fail --location --progress-bar "$1" -o "$2" \
      || fail "download failed: $1"
  else
    curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL "$1" -o "$2" \
      || fail "download failed: $1"
  fi
}

for cmd in curl tar mktemp sed awk grep; do
  need_cmd "$cmd"
done

OS="$(uname -s)"
ARCH="$(uname -m)"

TMP_BASE="${TMPDIR:-/tmp}"
TMP_BASE="${TMP_BASE%/}"
TMP_DIR="$(mktemp -d "${TMP_BASE:-/tmp}/anclav-install.XXXXXX")"
CLI_TMP=""
cleanup() {
  if [ -n "$CLI_TMP" ]; then rm -f "$CLI_TMP"; fi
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

if [ -n "${ANCLAV_INSTALL_DIR:-}" ]; then
  validate_dir_path ANCLAV_INSTALL_DIR "$ANCLAV_INSTALL_DIR"
fi

MANIFEST="${TMP_DIR}/app-update.json"
SUMS="${TMP_DIR}/SHA256SUMS.txt"

info "==> Checking latest anclav release..."
curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL "${META_BASE}/app-update.json" -o "$MANIFEST" \
  || fail "failed to fetch release metadata from ${META_BASE}/app-update.json"
curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL "${META_BASE}/SHA256SUMS.txt" -o "$SUMS" \
  || fail "failed to fetch checksums from ${META_BASE}/SHA256SUMS.txt"

VERSION="$(json_field version "$MANIFEST")"
printf '%s\n' "$VERSION" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.-]+)?$' \
  || fail "unexpected version in release manifest"
if [ -n "$REQ_VERSION" ] && [ "$VERSION" != "$REQ_VERSION" ]; then
  fail "release manifest version mismatch (requested ${REQ_VERSION}, got ${VERSION})"
fi

install_macos() {
  if [ "$ARCH" != "arm64" ]; then
    fail "anclav requires Apple Silicon (arm64); Intel Macs (${ARCH}) are not supported."
  fi
  for cmd in shasum xattr codesign; do need_cmd "$cmd"; done

  ASSET_FILE="$(json_field file "$MANIFEST")"
  ASSET_URL="$(json_field url "$MANIFEST")"
  EXPECTED_SHA="$(json_field sha256 "$MANIFEST")"

  printf '%s\n' "$ASSET_FILE" | grep -Eq '^anclav-[0-9A-Za-z._-]+-macos-arm64\.app\.tar\.gz$' \
    || fail "unexpected archive name in release manifest"
  printf '%s\n' "$EXPECTED_SHA" | grep -Eq '^[0-9a-f]{64}$' \
    || fail "unexpected sha256 in release manifest"

  EXPECTED_URL="${RELEASES_BASE}/download/v${VERSION}/${ASSET_FILE}"
  [ "$ASSET_URL" = "$EXPECTED_URL" ] || fail "release manifest URL mismatch (expected ${EXPECTED_URL})"

  SUMS_SHA="$(awk -v f="$ASSET_FILE" '$2 == f { print $1; exit }' "$SUMS")"
  [ "$SUMS_SHA" = "$EXPECTED_SHA" ] || fail "checksum mismatch between app-update.json and SHA256SUMS.txt"

  ARCHIVE="${TMP_DIR}/${ASSET_FILE}"
  info "==> Downloading anclav v${VERSION} (macOS arm64)..."
  download_file "$ASSET_URL" "$ARCHIVE"

  info "==> Verifying SHA-256 checksum..."
  ACTUAL_SHA="$(sha256_file "$ARCHIVE")"
  [ "$ACTUAL_SHA" = "$EXPECTED_SHA" ] \
    || fail "SHA-256 verification failed (expected ${EXPECTED_SHA}, got ${ACTUAL_SHA})"

  STAGE_DIR="${TMP_DIR}/stage"
  mkdir -p "$STAGE_DIR"
  tar -xzf "$ARCHIVE" -C "$STAGE_DIR" || fail "failed to extract ${ASSET_FILE}"

  STAGED_APP="${STAGE_DIR}/anclav.app"
  [ -x "${STAGED_APP}/Contents/MacOS/anclav-desktop" ] || fail "archive is missing anclav-desktop"
  [ -x "${STAGED_APP}/Contents/MacOS/anclav" ] || fail "archive is missing anclav CLI"
  [ -x "${STAGED_APP}/Contents/MacOS/anclav-vmm" ] || fail "archive is missing anclav-vmm"

  xattr -dr com.apple.quarantine "$STAGED_APP" 2>/dev/null || true
  codesign --verify --deep --strict "$STAGED_APP" >/dev/null 2>&1 \
    || fail "app bundle signature verification failed"
  codesign -d --entitlements - --xml "${STAGED_APP}/Contents/MacOS/anclav-vmm" 2>/dev/null \
    | grep -q 'com.apple.security.hypervisor' \
    || fail "anclav-vmm is missing com.apple.security.hypervisor entitlement"

  if [ -n "${ANCLAV_INSTALL_DIR:-}" ]; then
    INSTALL_DIR="$ANCLAV_INSTALL_DIR"
    case "$INSTALL_DIR" in
      /*) ;;
      *)
        INSTALL_BASE=$(pwd -P && printf .) || fail "cannot resolve the working directory"
        INSTALL_DIR="${INSTALL_BASE%??}/$INSTALL_DIR"
        ;;
    esac
    mkdir -p "$INSTALL_DIR" || fail "cannot create ${INSTALL_DIR}"
    [ -w "$INSTALL_DIR" ] || fail "destination directory is not writable: ${INSTALL_DIR}"
  elif [ -d "/Applications" ] && [ -w "/Applications" ]; then
    INSTALL_DIR="/Applications"
  else
    INSTALL_DIR="${HOME}/Applications"
    mkdir -p "$INSTALL_DIR" || fail "cannot create ${INSTALL_DIR}"
  fi

  DEST_APP="${INSTALL_DIR}/anclav.app"
  BACKUP_APP="${INSTALL_DIR}/.anclav.app.prev.$$"

  info "==> Installing to ${DEST_APP}..."
  rm -rf "$BACKUP_APP"
  [ -d "$DEST_APP" ] && { mv "$DEST_APP" "$BACKUP_APP" || fail "failed to move existing ${DEST_APP} aside"; }
  if ! mv "$STAGED_APP" "$DEST_APP"; then
    [ -d "$BACKUP_APP" ] && mv "$BACKUP_APP" "$DEST_APP" 2>/dev/null || true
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
      *) info ""; info "Add the CLI to your PATH:"; info "  export PATH=\"${BIN_DIR}:\$PATH\"" ;;
    esac
  fi
  info ""
  info "Launch with:"
  info "  open \"${DEST_APP}\""
}

install_linux() {
  case "$ARCH" in
    x86_64|amd64) LINUX_ARCH="x86_64" ;;
    aarch64|arm64) LINUX_ARCH="arm64" ;;
    *) fail "unsupported Linux architecture: ${ARCH} (expected x86_64 or arm64)" ;;
  esac

  INSTALL_DIR="${ANCLAV_INSTALL_DIR:-${HOME}/.local/share/anclav-app}"
  # Launchers and symlinks must work outside the installer's working directory.
  case "$INSTALL_DIR" in
    /*) ;;
    *)
      # Keep trailing newlines in the directory name through command substitution.
      # Strip only the newline printed by pwd and the final dot.
      INSTALL_BASE=$(pwd -P && printf .) || fail "cannot resolve the working directory"
      INSTALL_DIR="${INSTALL_BASE%??}/$INSTALL_DIR"
      ;;
  esac
  BIN_DIR="${ANCLAV_BIN_DIR:-${HOME}/.local/bin}"
  mkdir -p "$INSTALL_DIR" "$BIN_DIR"

  if [ "${ANCLAV_CLI_ONLY:-0}" = "1" ]; then
    ASSET_FILE="anclav-cli-${VERSION}-linux-${LINUX_ARCH}.tar.gz"
  else
    ASSET_FILE="anclav-${VERSION}-linux-${LINUX_ARCH}.AppImage"
    if ! awk -v f="$ASSET_FILE" '$2 == f { found=1 } END { exit !found }' "$SUMS"; then
      ASSET_FILE="anclav-cli-${VERSION}-linux-${LINUX_ARCH}.tar.gz"
    fi
  fi

  EXPECTED_SHA="$(awk -v f="$ASSET_FILE" '$2 == f { print $1; exit }' "$SUMS")"
  printf '%s\n' "$EXPECTED_SHA" | grep -Eq '^[0-9a-f]{64}$' \
    || fail "release v${VERSION} does not include Linux ${LINUX_ARCH} asset (${ASSET_FILE}) yet"

  ASSET_URL="${RELEASES_BASE}/download/v${VERSION}/${ASSET_FILE}"
  DOWNLOAD="${TMP_DIR}/${ASSET_FILE}"
  info "==> Downloading anclav v${VERSION} (Linux ${LINUX_ARCH}: ${ASSET_FILE})..."
  download_file "$ASSET_URL" "$DOWNLOAD"

  info "==> Verifying SHA-256 checksum..."
  ACTUAL_SHA="$(sha256_file "$DOWNLOAD")"
  [ "$ACTUAL_SHA" = "$EXPECTED_SHA" ] \
    || fail "SHA-256 verification failed (expected ${EXPECTED_SHA}, got ${ACTUAL_SHA})"

  case "$ASSET_FILE" in
    *.AppImage)
      DEST_APP="${INSTALL_DIR}/anclav.AppImage"
      cp -f "$DOWNLOAD" "${DEST_APP}.new"
      chmod 755 "${DEST_APP}.new"
      mv -f "${DEST_APP}.new" "$DEST_APP"
      if [ "${ANCLAV_NO_CLI:-0}" != "1" ]; then
        QUOTED_DEST_APP="$(sh_single_quote "$DEST_APP")"
        # Replace a previous CLI symlink without writing through it.
        CLI_TMP="$(mktemp "${BIN_DIR}/.anclav.XXXXXX")"
        cat > "$CLI_TMP" <<EOF
#!/bin/sh
exec ${QUOTED_DEST_APP} --cli "\$@"
EOF
        chmod 755 "$CLI_TMP"
        mv -fT "$CLI_TMP" "${BIN_DIR}/anclav"
        CLI_TMP=""
      fi
      APP_DIR="${HOME}/.local/share/applications"
      mkdir -p "$APP_DIR"
      # Desktop entries decode backslashes before parsing Exec and use %% for a literal %.
      QUOTED_APP=$(printf '%s\n' "$DEST_APP" | LC_ALL=C sed 's/["$`\\]/\\&/g')
      DESKTOP_APP=$(printf '%s\n' "$QUOTED_APP" | LC_ALL=C awk '
        NR > 1 { printf "\\n" }
        { gsub(/[\\%]/, "&&"); gsub(/\r/, "\\\\r"); printf "%s", $0 }
      ')
      DESKTOP_EXEC="\"$DESKTOP_APP\""
      # GIO checks the executable before it expands %% to %. Pass such paths as arguments.
      case "$DEST_APP" in
        *%*) DESKTOP_EXEC="env $DESKTOP_EXEC" ;;
      esac
      cat > "${APP_DIR}/anclav.desktop" <<EOF
[Desktop Entry]
Name=anclav
Comment=Isolated Linux microVMs with private networking and built-in browser
Exec=${DESKTOP_EXEC}
Terminal=false
Type=Application
Categories=Development;System;Utility;
EOF
      info ""
      info "anclav v${VERSION} installed successfully."
      info "  App: ${DEST_APP}"
      [ "${ANCLAV_NO_CLI:-0}" != "1" ] && info "  CLI: ${BIN_DIR}/anclav"
      ;;
    *.tar.gz)
      need_cmd install
      STAGE_DIR="${TMP_DIR}/stage"
      mkdir -p "$STAGE_DIR"
      tar -xzf "$DOWNLOAD" -C "$STAGE_DIR" || fail "failed to extract ${ASSET_FILE}"
      SRC_DIR="${STAGE_DIR}/anclav-cli-${VERSION}-linux-${LINUX_ARCH}"
      install -m 755 "${SRC_DIR}/anclav" "${INSTALL_DIR}/anclav"
      install -m 755 "${SRC_DIR}/anclav-vmm" "${INSTALL_DIR}/anclav-vmm"
      install -m 644 "${SRC_DIR}/libkrun.so.1" "${INSTALL_DIR}/libkrun.so.1"
      ln -sf libkrun.so.1 "${INSTALL_DIR}/libkrun.so"
      if [ "${ANCLAV_NO_CLI:-0}" != "1" ]; then
        ln -sf "${INSTALL_DIR}/anclav" "${BIN_DIR}/anclav"
      fi
      info ""
      info "anclav CLI v${VERSION} installed successfully."
      info "  Dir: ${INSTALL_DIR}"
      [ "${ANCLAV_NO_CLI:-0}" != "1" ] && info "  CLI: ${BIN_DIR}/anclav"
      ;;
  esac

  case ":${PATH}:" in
    *":${BIN_DIR}:"*) ;;
    *) info ""; info "Add the CLI to your PATH:"; info "  export PATH=\"${BIN_DIR}:\$PATH\"" ;;
  esac

  if [ ! -e /dev/kvm ]; then
    info ""
    info "WARNING: /dev/kvm not found. Enable virtualization (KVM) in BIOS/UEFI for local microVMs."
    info "Note: Remote Servers and Direct VPS mode work without local /dev/kvm."
  elif [ ! -r /dev/kvm ] || [ ! -w /dev/kvm ]; then
    info ""
    info "Grant KVM access to your user (then log out and back in):"
    info "  sudo usermod -aG kvm \"\$USER\""
  fi
}

case "$OS" in
  Darwin) install_macos ;;
  Linux) install_linux ;;
  *) fail "unsupported operating system: ${OS} ${ARCH}" ;;
esac
