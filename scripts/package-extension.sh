#!/usr/bin/env bash
# Builds reproducible, store-ready Chrome and Firefox ZIP packages for the
# anclav session transfer WebExtension.
#
# Usage:
#   scripts/package-extension.sh [--source <dir>] [--out <dir>]
#
# Outputs (default: build/release/):
#   anclav-session-transfer-chrome-<version>.zip
#   anclav-session-transfer-firefox-<version>.zip
set -euo pipefail

export LC_ALL=C
export TZ=UTC

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd -P)"
SOURCE_DIR="${REPO_ROOT}/extensions/session-transfer"
OUT_DIR="${REPO_ROOT}/build/release"
FIXED_TIMESTAMP="${ANCLAV_EXT_TIMESTAMP:-202601010000}"

usage() {
  cat >&2 <<'EOF'
usage: scripts/package-extension.sh [--source <extension-dir>] [--out <output-dir>]
EOF
  exit 2
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --source)
      [[ $# -ge 2 ]] || usage
      SOURCE_DIR="$2"
      shift 2
      ;;
    --out)
      [[ $# -ge 2 ]] || usage
      OUT_DIR="$2"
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

for cmd in zip unzip python3 shasum; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "package-extension: required tool not found: $cmd" >&2
    exit 1
  fi
done

if [[ ! -d "$SOURCE_DIR" ]]; then
  echo "package-extension: extension source directory not found: $SOURCE_DIR" >&2
  exit 1
fi

SOURCE_DIR="$(cd "$SOURCE_DIR" && pwd -P)"
mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd -P)"

# Validate manifests, JSON syntax, icon PNG headers/dimensions, _locales parity,
# and strict lowercase "anclav" branding before staging anything.
validate_extension() {
  python3 - "$1" <<'PY'
import json
import os
import re
import struct
import sys

ext_root = sys.argv[1]
required_icons = ("16", "32", "48", "128")
action_icons = ("16", "32", "48")
required_locales = ("en", "es", "ja", "ko", "ru", "zh_CN")
required_files = (
    "background.js",
    "helpers.js",
    "chain.js",
    "update.js",
    "psl.js",
    "popup.html",
    "popup.css",
    "popup-icons.js",
    "popup-ui.js",
    "popup.js",
    "fonts/Geist-Regular.woff2",
    "fonts/Geist-Medium.woff2",
    "fonts/Geist-SemiBold.woff2",
)
semver_re = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+$")
msg_ref_re = re.compile(r"__MSG_([A-Za-z0-9_]+)__")
anclav_re = re.compile(r"anclav", re.IGNORECASE)
enclave_re = re.compile(r"enclave", re.IGNORECASE)
mac_re = re.compile(r"\bmac(os)?\b", re.IGNORECASE)
png_magic = b"\x89PNG\r\n\x1a\n"


def fail(msg: str) -> None:
    print(f"package-extension: validation failed: {msg}", file=sys.stderr)
    sys.exit(1)


def load_json(rel_path: str):
    full = os.path.join(ext_root, rel_path)
    if not os.path.isfile(full):
        fail(f"missing required file: {rel_path}")
    try:
        with open(full, "r", encoding="utf-8") as fh:
            return json.load(fh)
    except (OSError, json.JSONDecodeError) as exc:
        fail(f"invalid JSON in {rel_path}: {exc}")


for rel in required_files:
    if not os.path.isfile(os.path.join(ext_root, rel)):
        fail(f"missing required extension file: {rel}")

chrome_manifest = load_json("manifest.json")
firefox_manifest = load_json("manifest.firefox.json")

chrome_ver = chrome_manifest.get("version")
firefox_ver = firefox_manifest.get("version")
if not isinstance(chrome_ver, str) or not semver_re.match(chrome_ver):
    fail(f"manifest.json version must be X.Y.Z, got {chrome_ver!r}")
if chrome_ver != firefox_ver:
    fail(f"manifest version mismatch: chrome={chrome_ver!r} firefox={firefox_ver!r}")

if "service_worker" not in (chrome_manifest.get("background") or {}):
    fail("manifest.json must declare background.service_worker")
if "browser_specific_settings" in chrome_manifest:
    fail("manifest.json must not contain browser_specific_settings")

ff_bg = firefox_manifest.get("background") or {}
if not isinstance(ff_bg.get("scripts"), list) or not ff_bg["scripts"]:
    fail("manifest.firefox.json must declare background.scripts")
gecko = (firefox_manifest.get("browser_specific_settings") or {}).get("gecko") or {}
if not isinstance(gecko.get("id"), str) or not gecko["id"].strip():
    fail("manifest.firefox.json must declare browser_specific_settings.gecko.id")

# Verify icons exist and match PNG magic + declared dimensions.
for size in required_icons:
    icon_rel = f"icons/icon-{size}.png"
    icon_path = os.path.join(ext_root, icon_rel)
    if not os.path.isfile(icon_path):
        fail(f"missing required icon: {icon_rel}")
    with open(icon_path, "rb") as fh:
        header = fh.read(24)
    if len(header) < 24 or header[:8] != png_magic or header[12:16] != b"IHDR":
        fail(f"{icon_rel} is not a valid PNG file")
    width, height = struct.unpack(">II", header[16:24])
    expected = int(size)
    if width != expected or height != expected:
        fail(f"{icon_rel} must be {expected}x{expected}, got {width}x{height}")

# Validate _locales directory & exact parity across all locales.
locales_dir = os.path.join(ext_root, "_locales")
if not os.path.isdir(locales_dir):
    fail("missing _locales directory")
found_locales = sorted(
    entry for entry in os.listdir(locales_dir)
    if os.path.isdir(os.path.join(locales_dir, entry)) and not entry.startswith(".")
)
if tuple(found_locales) != required_locales:
    fail(f"_locales mismatch: expected {list(required_locales)}, found {found_locales}")

en_messages = load_json("_locales/en/messages.json")
if not isinstance(en_messages, dict) or not en_messages:
    fail("_locales/en/messages.json must be a non-empty object")
en_keys = sorted(en_messages.keys())

for locale in required_locales:
    rel = f"_locales/{locale}/messages.json"
    messages = load_json(rel)
    if not isinstance(messages, dict):
        fail(f"{rel} must be a JSON object")
    keys = sorted(messages.keys())
    if keys != en_keys:
        missing = sorted(set(en_keys) - set(keys))
        extra = sorted(set(keys) - set(en_keys))
        fail(f"{rel} key mismatch with en (missing={missing}, extra={extra})")
    for key, entry in messages.items():
        if not isinstance(entry, dict) or not isinstance(entry.get("message"), str):
            fail(f"{rel}:{key} missing string message")
        msg = entry["message"]
        if not msg.strip():
            fail(f"{rel}:{key} has empty message")
        for match in anclav_re.findall(msg):
            if match != "anclav":
                fail(f"{rel}:{key} must use strictly lowercase 'anclav' (got {match!r})")
        if enclave_re.search(msg):
            fail(f"{rel}:{key} contains leftover 'enclave'")
        if mac_re.search(msg):
            fail(f"{rel}:{key} mentions Mac/macOS")
        en_ph = en_messages[key].get("placeholders") or {}
        loc_ph = entry.get("placeholders") or {}
        if sorted(loc_ph.keys()) != sorted(en_ph.keys()):
            fail(f"{rel}:{key} placeholder keys differ from en")
        for ph_name, ph_spec in en_ph.items():
            if (loc_ph.get(ph_name) or {}).get("content") != ph_spec.get("content"):
                fail(f"{rel}:{key} placeholder {ph_name} content differs from en")

# Validate both manifests' structure, icon declarations, __MSG__ refs, and branding.
for name, manifest in (("manifest.json", chrome_manifest), ("manifest.firefox.json", firefox_manifest)):
    if manifest.get("manifest_version") != 3:
        fail(f"{name} must have manifest_version 3")
    if manifest.get("default_locale") != "en":
        fail(f"{name} must have default_locale 'en'")
    icons = manifest.get("icons") or {}
    for size in required_icons:
        if icons.get(size) != f"icons/icon-{size}.png":
            fail(f"{name} icons.{size} must be icons/icon-{size}.png")
    default_icon = (manifest.get("action") or {}).get("default_icon") or {}
    for size in action_icons:
        if default_icon.get(size) != f"icons/icon-{size}.png":
            fail(f"{name} action.default_icon.{size} must be icons/icon-{size}.png")
    raw = json.dumps(manifest)
    for match in anclav_re.findall(raw):
        if match != "anclav":
            fail(f"{name} must use strictly lowercase 'anclav' (got {match!r})")
    if enclave_re.search(raw):
        fail(f"{name} contains leftover 'enclave'")
    for key in msg_ref_re.findall(raw):
        if key not in en_messages:
            fail(f"{name} references unknown __MSG_{key}__")

print(chrome_ver)
PY
}

VERSION="$(validate_extension "$SOURCE_DIR")"

TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/anclav-ext-pkg.XXXXXX")"
trap 'rm -rf "$TMP_DIR"' EXIT

CORE_FILES=(
  "background.js"
  "helpers.js"
  "chain.js"
  "update.js"
  "psl.js"
  "popup.html"
  "popup.css"
  "popup-icons.js"
  "popup-ui.js"
  "popup.js"
)
ICON_FILES=(
  "icons/icon-16.png"
  "icons/icon-32.png"
  "icons/icon-48.png"
  "icons/icon-128.png"
)
# Geist (SIL OFL 1.1; the copyright and licence notice live in each font's name table).
FONT_FILES=(
  "fonts/Geist-Regular.woff2"
  "fonts/Geist-Medium.woff2"
  "fonts/Geist-SemiBold.woff2"
)
LOCALE_DIRS=(
  "en"
  "es"
  "ja"
  "ko"
  "ru"
  "zh_CN"
)

build_zip() {
  local browser="$1"
  local manifest_src="$2"
  local out_zip="${OUT_DIR}/anclav-session-transfer-${browser}-${VERSION}.zip"
  local stage="${TMP_DIR}/${browser}"

  mkdir -p "${stage}/icons" "${stage}/fonts"
  cp "${SOURCE_DIR}/${manifest_src}" "${stage}/manifest.json"
  if [[ "$browser" == "chrome" ]]; then
    # Chrome Web Store rejects store uploads whose manifest.json contains "key"
    # (kept in source manifest.json only for deterministic unpacked loading).
    python3 - "${stage}/manifest.json" <<'PY'
import json
import sys

manifest_path = sys.argv[1]
with open(manifest_path, "r", encoding="utf-8") as fh:
    data = json.load(fh)
data.pop("key", None)
with open(manifest_path, "w", encoding="utf-8") as fh:
    json.dump(data, fh, indent=2, ensure_ascii=False)
    fh.write("\n")
PY
  fi
  for rel in "${CORE_FILES[@]}"; do
    cp "${SOURCE_DIR}/${rel}" "${stage}/${rel}"
  done
  for rel in "${ICON_FILES[@]}" "${FONT_FILES[@]}"; do
    cp "${SOURCE_DIR}/${rel}" "${stage}/${rel}"
  done
  for loc in "${LOCALE_DIRS[@]}"; do
    mkdir -p "${stage}/_locales/${loc}"
    cp "${SOURCE_DIR}/_locales/${loc}/messages.json" "${stage}/_locales/${loc}/messages.json"
  done

  # Normalize permissions and timestamps for byte-for-byte reproducibility.
  find "$stage" -type d -exec chmod 0755 {} +
  find "$stage" -type f -exec chmod 0644 {} +
  find "$stage" -exec touch -t "$FIXED_TIMESTAMP" {} +

  rm -f "$out_zip"
  (
    cd "$stage"
    find . -type f | sed 's|^\./||' | LC_ALL=C sort | zip -X -q -@ "$out_zip"
  )

  # Post-package sanity verification: strict manifest presence, zero forbidden entries.
  local entries
  entries="$(unzip -Z1 "$out_zip")"
  if ! printf '%s\n' "$entries" | grep -qx 'manifest\.json'; then
    echo "package-extension: ${out_zip} is missing manifest.json" >&2
    exit 1
  fi
  if printf '%s\n' "$entries" | grep -Eq '(^|/)(\.DS_Store|__MACOSX|manifest\.firefox\.json|README\.md|test(/|$)|firefox(/|$))'; then
    echo "package-extension: ${out_zip} contains forbidden file(s)" >&2
    exit 1
  fi
  if [[ "$browser" == "chrome" ]]; then
    python3 - "$out_zip" <<'PY'
import json
import sys
import zipfile

with zipfile.ZipFile(sys.argv[1], "r") as zf:
    manifest = json.loads(zf.read("manifest.json").decode("utf-8"))
if "key" in manifest:
    print(f"package-extension: {sys.argv[1]} manifest.json must not contain 'key'", file=sys.stderr)
    sys.exit(1)
PY
  fi

  local sha
  sha="$(shasum -a 256 "$out_zip" | awk '{print $1}')"
  printf '%s  %s\n' "$sha" "$out_zip"
}

build_zip "chrome" "manifest.json"
build_zip "firefox" "manifest.firefox.json"
