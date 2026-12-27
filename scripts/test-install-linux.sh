#!/bin/sh
# Offline regression test for switching from a CLI symlink to the AppImage launcher.
set -eu

installer="$(dirname "$0")/../install.sh"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
export HOME="$tmp" PATH="$tmp:$PATH"
export ANCLAV_BIN_DIR="$tmp/bin" ANCLAV_INSTALL_DIR="$tmp/app"
export ANCLAV_NO_CLI=0 ANCLAV_CLI_ONLY=0
mkdir "$tmp/bin" "$tmp/app"
printf 'standalone CLI\n' > "$tmp/app/anclav"
ln -s "$tmp/app/anclav" "$tmp/bin/anclav"

cat > "$tmp/uname" <<'EOF'
#!/bin/sh
case "$1" in -s) echo Linux ;; -m) echo x86_64 ;; esac
EOF
cat > "$tmp/curl" <<'EOF'
#!/bin/sh
set -eu
while [ "$2" != -o ]; do shift; done
cp "$HOME/${1##*/}" "$3"
EOF
chmod +x "$tmp/uname" "$tmp/curl"
printf '{\n"version": "1.0.0"\n}\n' > "$tmp/app-update.json"
cat > "$tmp/anclav-1.0.0-linux-x86_64.AppImage" <<'EOF'
#!/bin/sh
printf '%s\n' "$@"
EOF
(cd "$tmp" && sha256sum *.AppImage > SHA256SUMS.txt)

sh "$installer"
test "$(cat "$tmp/app/anclav")" = 'standalone CLI'
test ! -L "$tmp/bin/anclav"
test "$("$tmp/bin/anclav" new 'my profile')" = "$(printf '%s\n' --cli new 'my profile')"
