#!/bin/sh
# Offline Linux installer tests for CLI symlink replacement and relative install paths.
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

# Launch from outside the directory where the installer ran.
(cd "$tmp" && ANCLAV_INSTALL_DIR="local app" sh) < "$installer"
test "$(cd "$tmp/bin" && ./anclav doctor)" = "$(printf '%s\n' --cli doctor)"
desktop="$HOME/.local/share/applications/anclav.desktop"
grep -Fxq "Exec=\"$tmp/local app/anclav.AppImage\"" "$desktop"

# A dollar sign in the working directory must survive both launcher formats.
work="$tmp/\$sample"
mkdir "$work"
(cd "$work" && ANCLAV_INSTALL_DIR="local app" sh) < "$installer"
test "$(cd "$tmp/bin" && sample=wrong ./anclav new 'my profile')" = "$(printf '%s\n' --cli new 'my profile')"
grep -Fxq "Exec=\"$tmp/\\\\\$sample/local app/anclav.AppImage\"" "$desktop"

# Command substitution must not redirect an install into a sibling directory.
newline='
'
work="$tmp/project$newline$newline"
mkdir "$work" "$tmp/project" "$tmp/project/app"
printf 'keep me\n' > "$tmp/project/app/anclav.AppImage"
(cd "$work" && ANCLAV_INSTALL_DIR=app sh) < "$installer"
test "$(cat "$tmp/project/app/anclav.AppImage")" = 'keep me'
test -x "$work/app/anclav.AppImage"
test "$(cd "$tmp/bin" && ./anclav doctor)" = "$(printf '%s\n' --cli doctor)"
grep -Fxq "Exec=\"$tmp/project\\n\\n/app/anclav.AppImage\"" "$desktop"

# A literal percent must not turn into a desktop field code.
ANCLAV_INSTALL_DIR="$tmp/100%f" sh "$installer"
test "$("$tmp/bin/anclav" doctor)" = "$(printf '%s\n' --cli doctor)"
grep -Fxq "Exec=env \"$tmp/100%%f/anclav.AppImage\"" "$desktop"

# A relative symlink target would resolve against the bin directory.
(
  cd "$tmp"
  stage=anclav-cli-1.0.0-linux-x86_64
  mkdir "$stage"
  printf '#!/bin/sh\necho standalone\n' > "$stage/anclav"
  touch "$stage/anclav-vmm" "$stage/libkrun.so.1"
  tar -czf "$stage.tar.gz" "$stage"
  sha256sum "$stage.tar.gz" >> SHA256SUMS.txt
  ANCLAV_CLI_ONLY=1 ANCLAV_INSTALL_DIR=local-cli sh
) < "$installer"
test "$("$tmp/bin/anclav" doctor)" = standalone

(cd "$work" && ANCLAV_CLI_ONLY=1 ANCLAV_INSTALL_DIR=local-cli sh) < "$installer"
test ! -e "$tmp/project/local-cli"
test "$(readlink "$tmp/bin/anclav")" = "$work/local-cli/anclav"
test "$("$tmp/bin/anclav" doctor)" = standalone
