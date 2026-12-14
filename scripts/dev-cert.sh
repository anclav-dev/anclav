#!/usr/bin/env bash
# Creates a local self-signed Code Signing certificate ("Anclav Local Dev")
# in the user's login Keychain so dev builds keep a stable code-signing identity
# across rebuilds — eliminating repeated macOS Keychain password prompts.
#
# Run once by hand:
#   ./scripts/dev-cert.sh
set -euo pipefail

CERT_NAME="Anclav Local Dev"
KEYCHAIN="${HOME}/Library/Keychains/login.keychain-db"
VALID_DAYS=3650

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "error: this script is for macOS only" >&2
  exit 1
fi

if security find-identity -v -p codesigning "$KEYCHAIN" 2>/dev/null | grep -Fq "\"${CERT_NAME}\""; then
  echo "Certificate \"${CERT_NAME}\" is already installed in ${KEYCHAIN}."
  echo "  - cargo xtask build / bundle-parts / vm-test will use it automatically."
  echo "  - For local Tauri app builds: APPLE_SIGNING_IDENTITY=\"${CERT_NAME}\""
  exit 0
fi

TMPDIR_CERT="$(mktemp -d)"
trap 'rm -rf "$TMPDIR_CERT"' EXIT

CFG="${TMPDIR_CERT}/codesign.cnf"
KEY="${TMPDIR_CERT}/dev.key"
CRT="${TMPDIR_CERT}/dev.crt"
P12="${TMPDIR_CERT}/dev.p12"
PASS="$(/usr/bin/openssl rand -hex 24)"

cat > "$CFG" <<EOF
[req]
distinguished_name = dn
x509_extensions = v3_codesign
prompt = no

[dn]
CN = ${CERT_NAME}

[v3_codesign]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
EOF

echo "Generating self-signed Code Signing certificate \"${CERT_NAME}\"..."
/usr/bin/openssl req -x509 -newkey rsa:2048 -nodes \
  -keyout "$KEY" -out "$CRT" \
  -days "$VALID_DAYS" -config "$CFG" 2>/dev/null

/usr/bin/openssl pkcs12 -export \
  -inkey "$KEY" -in "$CRT" -out "$P12" \
  -passout "pass:${PASS}"

echo "Importing into ${KEYCHAIN}..."
security import "$P12" -k "$KEYCHAIN" -P "$PASS" \
  -T /usr/bin/codesign -T /usr/bin/security >/dev/null

echo "Marking certificate as trusted for Code Signing (macOS may ask once to confirm)..."
if ! security add-trusted-cert -p codeSign -k "$KEYCHAIN" "$CRT"; then
  echo ""
  echo "Could not set trust automatically. To trust it manually:"
  echo "  1. Open Keychain Access -> login -> My Certificates."
  echo "  2. Double-click \"${CERT_NAME}\" -> Trust -> Code Signing -> Always Trust."
fi

echo ""
echo "Done. \"${CERT_NAME}\" is ready:"
echo "  - cargo xtask build / bundle-parts / vm-test pick it up automatically."
echo "  - For local Tauri app builds, set: APPLE_SIGNING_IDENTITY=\"${CERT_NAME}\""
echo "  - Release builds (ANCLAV_RELEASE_SIGN=1) refuse this cert and require a Developer ID."
echo "  - To remove it later: security delete-identity -c \"${CERT_NAME}\" \"${KEYCHAIN}\""
