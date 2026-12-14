#!/bin/bash
# Builds libkrun at the pinned tag with our patches into build/libkrun/.
# Features: block and net devices; no built-in init (the guest boots its own systemd).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HERE="$ROOT/third_party/libkrun"
TAG="$(cat "$HERE/VERSION")"
SRC="$ROOT/build/libkrun-src"
OUT="$ROOT/build/libkrun"

if [ ! -d "$SRC/.git" ]; then
  git clone -q --depth 1 --branch "$TAG" https://github.com/containers/libkrun.git "$SRC"
fi
git -C "$SRC" checkout -q "$TAG" -- . && git -C "$SRC" clean -qfd -e target
for p in "$HERE"/patches/*.patch; do git -C "$SRC" apply "$p"; done

if [ "$(uname -s)" = "Darwin" ]; then
  (cd "$SRC" && nice -n 10 cargo build -q --release -p libkrun --no-default-features --features blk,net)
  mkdir -p "$OUT/lib" "$OUT/include"
  cp "$SRC/target/release/libkrun.dylib" "$OUT/lib/libkrun.1.dylib"
  install_name_tool -id @rpath/libkrun.1.dylib "$OUT/lib/libkrun.1.dylib"
  ln -sf libkrun.1.dylib "$OUT/lib/libkrun.dylib"
else
  (cd "$SRC" && RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-soname,libkrun.so.1" nice -n 10 cargo build -q --release -p libkrun --no-default-features --features blk,net)
  mkdir -p "$OUT/lib" "$OUT/include"
  cp "$SRC/target/release/libkrun.so" "$OUT/lib/libkrun.so.1"
  ln -sf libkrun.so.1 "$OUT/lib/libkrun.so"
fi
cp "$SRC/include/libkrun.h" "$OUT/include/"
echo "libkrun $TAG ($(ls "$HERE"/patches | wc -l | tr -d ' ') patches) -> $OUT/lib"
