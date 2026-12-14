#!/bin/bash
# Re-applies the overlay and customize.sh to a built image, then makes its kernel,
# initrd, system layer and manifest anew (build-system.sh). Faster than a full
# build when only our files changed.
# Runs as root in the builder. Usage: update-image.sh <device> <src-dir> <out-dir> <proxy-url>
set -euo pipefail
DEV=$1 SRC=$2 OUT=$3 PROXY=$4 MNT=/mnt/image-root
mkdir -p "$MNT"
mount "${DEV}1" "$MNT"
trap 'umount -R "$MNT" 2>/dev/null || true' EXIT
for d in dev proc sys; do mount --bind /$d "$MNT/$d"; done
cp -r --preserve=mode,timestamps "$SRC/rootfs/." "$MNT/"
chroot "$MNT" /bin/bash -s < "$SRC/builder/customize.sh"
bash "$SRC/builder/build-system.sh" "$MNT" "$SRC" "$OUT" "$PROXY"
umount -R "$MNT"
trap - EXIT
# Removed files leave their old blocks behind, and every profile disk copies them:
# a guest could read a previous build's agent (with its paths) straight off the
# disk. Zero all free blocks.
# The builder reaches the mirror only through the host's proxy.
if ! command -v zerofree >/dev/null; then
  export http_proxy=$PROXY https_proxy=$PROXY DEBIAN_FRONTEND=noninteractive
  apt-get update -q >/dev/null
  apt-get install -y -q zerofree >/dev/null
fi
zerofree "${DEV}1"
echo UPDATE-DONE
