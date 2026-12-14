#!/bin/bash
# Builds the servers' remote part (ADR 0019, Phase 2) for arm64 and x86_64:
# libkrun (our patches; KVM on Linux), anclav-vmm linked to it with rpath
# $ORIGIN, and the helper anclav-remote. Built in a Debian 12 root, so the
# binaries need only Debian 12's glibc (2.36) and run on any current
# distribution; arm64 natively, x86_64 with Debian's cross compiler. Runs as
# root in the builder, from run-builder.sh remote; `cargo xtask remote-part`
# packs what it leaves in <out>/remote/<arch>/.
#
# The guest's CPU identity on arm64 KVM is patch 0004 (KVM_SET_ONE_REG); the
# x86_64 libkrun has no such calls yet (its CPUID persona is ADR 0019 Phase 9),
# so its VMM refuses to start a machine rather than show the server's CPU.
# Usage: build-remote.sh <repo-dir> <out-dir> <proxy-url>
set -euo pipefail
REPO=$1 OUT=$2 PROXY=$3
TOOLCHAIN=$(awk -F'"' '/^channel/ {print $2}' "$REPO/rust-toolchain.toml")
LIBKRUN_TAG=$(cat "$REPO/third_party/libkrun/VERSION")
# Kept on the builder's own disk between runs: the root, the toolchain, caches.
BASE=/var/cache/remote-build
if [ -b /dev/vdc ]; then
  mkdir -p "$BASE"
  if ! mountpoint -q "$BASE"; then
    rm -rf "${BASE:?}"/*
    blkid /dev/vdc >/dev/null 2>&1 || mkfs.ext4 -q -F /dev/vdc
    mount /dev/vdc "$BASE"
  fi
fi
CHROOT=$BASE/bookworm
export http_proxy=$PROXY https_proxy=$PROXY DEBIAN_FRONTEND=noninteractive
if ! command -v mmdebstrap >/dev/null || ! command -v rsync >/dev/null; then
  apt-get update -q
  apt-get install -y -q mmdebstrap rsync
fi

if [ ! -x "$CHROOT/usr/bin/x86_64-linux-gnu-gcc" ]; then
  rm -rf "$CHROOT"
  mkdir -p "$BASE"
  mmdebstrap --variant=buildd \
    --aptopt="Acquire::http::Proxy \"$PROXY\"" \
    --aptopt="Acquire::https::Proxy \"$PROXY\"" \
    --include=ca-certificates,curl,git,pkg-config,gcc-x86-64-linux-gnu,libc6-dev-amd64-cross,binutils-x86-64-linux-gnu \
    bookworm "$CHROOT" http://deb.debian.org/debian
fi
in_root() {
  chroot "$CHROOT" /usr/bin/env -i HOME=/root PATH=/root/.cargo/bin:/usr/bin:/bin \
    http_proxy="$PROXY" https_proxy="$PROXY" CARGO_BUILD_JOBS=3 /bin/bash -euo pipefail -c "$1"
}
mountpoint -q "$CHROOT/proc" || mount -t proc proc "$CHROOT/proc"
trap 'umount "$CHROOT/proc" 2>/dev/null || true; sync; umount "$BASE" 2>/dev/null || true' EXIT

in_root "[ -x /root/.cargo/bin/rustup ] || curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none"
in_root "if ! /root/.cargo/bin/rustc +$TOOLCHAIN --version >/dev/null 2>&1; then rustup toolchain uninstall $TOOLCHAIN >/dev/null 2>&1 || true; fi; rustup toolchain install $TOOLCHAIN --profile minimal --target x86_64-unknown-linux-gnu"

# Our sources without builds; libkrun at its tag with our patches.
mkdir -p "$CHROOT/build"
rsync -a --delete --exclude target --exclude node_modules \
  --include='/Cargo.toml' --include='/Cargo.lock' --include='/rust-toolchain.toml' \
  --include='/.cargo/***' --include='/crates/***' --include='/apps/***' \
  --include='/xtask/***' --include='/third_party/***' --exclude='*' \
  "$REPO/" "$CHROOT/build/src/"
in_root "cd /build
  if [ ! -f libkrun/include/libkrun.h ] || ! git -C libkrun rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    rm -rf libkrun
    git clone -q --depth 1 --branch $LIBKRUN_TAG https://github.com/containers/libkrun.git libkrun
  fi
  git -C libkrun checkout -q $LIBKRUN_TAG -- . && git -C libkrun clean -qfd -e target
  for p in /build/src/third_party/libkrun/patches/*.patch; do git -C libkrun apply \"\$p\"; done"
sync

build_arch() {
  local arch=$1 target=$2
  in_root "cd /build
    export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc CC_x86_64_unknown_linux_gnu=x86_64-linux-gnu-gcc
    # libkrun names itself libkrun.so.1, the file the part ships.
    (cd libkrun && RUSTFLAGS='-C link-arg=-Wl,-soname,libkrun.so.1' \
      cargo +$TOOLCHAIN build -q --release --target $target -p libkrun --no-default-features --features blk,net)
    lib=/build/libkrun/target/$target/release
    ln -sf libkrun.so \$lib/libkrun.so.1
    cd src
    RUSTFLAGS='--remap-path-prefix=/build=/build --remap-path-prefix=/root=/home/build' LIBKRUN_DIR=\$lib \
      cargo +$TOOLCHAIN build -q --release --target $target -p anclav-vmm -p anclav-remote-helper"
  local from="$CHROOT/build" to="$OUT/remote/$arch"
  rm -rf "$to"; mkdir -p "$to"
  install -m 755 "$from/src/target/$target/release/anclav-vmm" "$to/anclav-vmm"
  install -m 755 "$from/src/target/$target/release/anclav-remote" "$to/anclav-remote"
  install -m 644 "$from/libkrun/target/$target/release/libkrun.so" "$to/libkrun.so.1"
  # The VMM must ask for the file the part ships, and find it beside itself.
  local dyn; dyn=$(chroot "$CHROOT" readelf -d "/build/src/target/$target/release/anclav-vmm")
  grep -q 'NEEDED.*\[libkrun\.so\.1\]' <<<"$dyn" || { echo "$arch: anclav-vmm does not ask for libkrun.so.1"; exit 1; }
  grep -q 'PATH.*\[\$ORIGIN\]' <<<"$dyn" || { echo "$arch: anclav-vmm has no \$ORIGIN rpath"; exit 1; }
}
build_arch arm64 aarch64-unknown-linux-gnu
build_arch x86_64 x86_64-unknown-linux-gnu
echo "remote parts built in $OUT/remote"
