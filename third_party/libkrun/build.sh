#!/bin/bash
# Builds libkrun at the pinned tag with our patches into build/libkrun/ (or <out-dir>).
# Features: block and net devices; no built-in init (the guest boots its own systemd).
# Built as for people: no folder of this machine in it (`cargo xtask release-env`) and
# no debug info. <out-dir>/libkrun.stamp records the tag, the sha256 of every patch,
# the flags and the library's sha256 (its code signature left out); `cargo xtask
# bundle-parts` and the release check refuse a library whose stamp is not this tree's.
# Usage: build.sh [<out-dir>]
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HERE="$ROOT/third_party/libkrun"
TAG="$(cat "$HERE/VERSION")"
SRC="$ROOT/build/libkrun-src"
OUT="${1:-$ROOT/build/libkrun}"
case "$OUT" in /*) ;; *) OUT="$PWD/$OUT" ;; esac
# Where cargo puts what it builds: its own folder, or one set for every build.
TARGET="${CARGO_TARGET_DIR:-target}"
case "$TARGET" in /*) ;; *) TARGET="$SRC/$TARGET" ;; esac

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1
}

if [ ! -d "$SRC/.git" ]; then
  git -c advice.detachedHead=false clone -q --depth 1 --branch "$TAG" https://github.com/containers/libkrun.git "$SRC"
fi
git -C "$SRC" checkout -q "$TAG" -- . && git -C "$SRC" clean -qfd -e target
for p in "$HERE"/patches/*.patch; do git -C "$SRC" apply "$p"; done

# The same maps as every release build, and libkrun's checkout as /libkrun.
RELEASE_ENV="$(cd "$ROOT" && cargo xtask release-env "$SRC=/libkrun")"
eval "$RELEASE_ENV"
export CARGO_PROFILE_RELEASE_DEBUG=false CARGO_PROFILE_RELEASE_STRIP=debuginfo
rm -rf "$OUT/lib" "$OUT/include" "$OUT/libkrun.stamp"
mkdir -p "$OUT/lib" "$OUT/include"

if [ "$(uname -s)" = "Darwin" ]; then
  (cd "$SRC" && nice -n 10 cargo build -q --release -p libkrun --no-default-features --features blk,net)
  LIB=libkrun.1.dylib
  cp "$TARGET/release/libkrun.dylib" "$OUT/lib/$LIB"
  install_name_tool -id @rpath/libkrun.1.dylib "$OUT/lib/$LIB"
  # Normalize linker-signed __LINKEDIT once so later codesign + --remove-signature
  # checks hash the exact same bare bytes as libkrun.stamp.
  codesign --force --sign - "$OUT/lib/$LIB"
  ln -sf "$LIB" "$OUT/lib/libkrun.dylib"
  # Signing rewrites the file: the stamp names the library without a signature.
  BARE="$(mktemp "${TMPDIR:-/tmp}/libkrun-bare.XXXXXX")"
  trap 'rm -f "$BARE"' EXIT
  cp "$OUT/lib/$LIB" "$BARE"
  codesign --remove-signature "$BARE"
  LIB_SHA="$(sha256 "$BARE")"
else
  (cd "$SRC" && RUSTFLAGS="$RUSTFLAGS -C link-arg=-Wl,-soname,libkrun.so.1" nice -n 10 cargo build -q --release -p libkrun --no-default-features --features blk,net)
  LIB=libkrun.so.1
  cp "$TARGET/release/libkrun.so" "$OUT/lib/$LIB"
  ln -sf "$LIB" "$OUT/lib/libkrun.so"
  LIB_SHA="$(sha256 "$OUT/lib/$LIB")"
fi
cp "$SRC/include/libkrun.h" "$OUT/include/"

PATCHES=""
for p in "$HERE"/patches/*.patch; do
  PATCHES="${PATCHES:+$PATCHES, }\"$(basename "$p")\": \"$(sha256 "$p")\""
done
cat >"$OUT/libkrun.stamp" <<EOF
{
  "tag": "$TAG",
  "commit": "$(git -C "$SRC" rev-parse HEAD)",
  "patches": {$PATCHES},
  "rustflags": "$RUSTFLAGS",
  "cflags": "$CFLAGS",
  "profile": "debug=$CARGO_PROFILE_RELEASE_DEBUG strip=$CARGO_PROFILE_RELEASE_STRIP",
  "lib": "$LIB",
  "lib_sha256": "$LIB_SHA"
}
EOF
echo "libkrun $TAG ($(ls "$HERE"/patches | wc -l | tr -d ' ') patches) -> $OUT/lib"
