#!/bin/bash
# Builds the guest base image onto an empty block device. Runs as root inside a
# Debian 13 arm64 builder VM that reaches the mirror through an HTTP proxy.
#
# Usage: build-rootfs.sh <device> <src-dir> <out-dir> <proxy-url>
#   device   empty disk that becomes the image (GPT, one root partition)
#   src-dir  this repository's image/ directory (overlay files, system layer)
#   out-dir  where the kernel, initrd, system layer and manifest are written
#            (it holds the agent binary, guest-agent.bin)
set -euo pipefail
DEV=$1 SRC=$2 OUT=$3 PROXY=${4:-}
SUITE=trixie
MIRROR=http://deb.debian.org/debian
TARGET=/mnt/image-root
ARCH="${ARCH:-$(dpkg --print-architecture)}"
. "$SRC/builder/base-ids.sh"
case "$ARCH" in
  arm64)
    ROOT_TYPE=B921B045-1DF0-41C3-AF44-4C6F280D3FAE
    KERNEL_PKG=linux-image-cloud-arm64
    ;;
  amd64)
    ROOT_TYPE=4F68BCE3-E8CD-4DB1-96E7-FBCAF984B709
    KERNEL_PKG=linux-image-cloud-amd64
    ;;
  *)
    echo "build-rootfs.sh: unsupported ARCH=$ARCH (expected arm64 or amd64)" >&2
    exit 1
    ;;
esac

PACKAGES=(
  systemd systemd-sysv udev dbus libpam-systemd kmod
  "$KERNEL_PKG" initramfs-tools lz4
  openssh-server sudo locales tzdata ca-certificates netbase
  iproute2 iputils-ping procps psmisc less nano file bash-completion
  curl wget git python3 xz-utils zstd unzip fdisk e2fsprogs tmux
  # Node (the harness catalog's runtime, ADR 0011) links it on arm64.
  libatomic1
)

export DEBIAN_FRONTEND=noninteractive
if [ -n "$PROXY" ]; then
  export http_proxy=$PROXY https_proxy=$PROXY
fi
command -v mmdebstrap >/dev/null || { apt-get update -q; apt-get install -y -q mmdebstrap; }

sfdisk -q "$DEV" <<SFDISK
label: gpt
start=2048, type=$ROOT_TYPE, uuid=$PART_UUID, name=root
SFDISK
partx -u "$DEV" 2>/dev/null || true
udevadm settle 2>/dev/null || true
case "$DEV" in
  *loop*|*nvme*) PART=${DEV}p1 ;;
  *) PART=${DEV}1 ;;
esac
if [ ! -b "$PART" ]; then
  partx -a "$DEV" 2>/dev/null || true
  udevadm settle 2>/dev/null || true
fi
# metadata_csum_seed lets the guest change the filesystem UUID while mounted.
mkfs.ext4 -q -F -L root -U "$FS_UUID" -O metadata_csum_seed "$PART"
mkdir -p "$TARGET"
mount "$PART" "$TARGET"
trap 'umount -R "$TARGET" 2>/dev/null || true' EXIT

MM_PROXY=()
if [ -n "$PROXY" ]; then
  MM_PROXY=(
    --aptopt="Acquire::http::Proxy \"$PROXY\""
    --aptopt="Acquire::https::Proxy \"$PROXY\""
  )
fi
mmdebstrap --arch="$ARCH" --variant=minbase --components=main \
  --include="$(IFS=,; echo "${PACKAGES[*]}")" \
  "${MM_PROXY[@]}" \
  --setup-hook="mkdir -p \"\$1/etc/initramfs-tools/conf.d\"" \
  --setup-hook="cp -r --preserve=mode $SRC/rootfs/etc/initramfs-tools/. \"\$1/etc/initramfs-tools/\"" \
  --customize-hook="cp -r --preserve=mode,timestamps $SRC/rootfs/. \"\$1/\"" \
  --customize-hook="chroot \"\$1\" /bin/bash -s < $SRC/builder/customize.sh" \
  "$SUITE" "$TARGET" "$MIRROR"

mkdir -p "$TARGET/proc"
mount -t proc proc "$TARGET/proc"
if [ "$ARCH" = "amd64" ]; then
  bash "$SRC/builder/build-kernel-amd64.sh" "$TARGET" "$SRC" "${KERNEL_CACHE_DIR:-}"
fi

mkdir -p "$OUT"
bash "$SRC/builder/build-system.sh" "$TARGET" "$SRC" "$OUT" "$PROXY"
umount "$TARGET/proc"
du -sh "$TARGET" | tee "$OUT/used-size.txt"
fstrim "$TARGET" || true
umount "$TARGET"
trap - EXIT
e2fsck -fy "$PART" >/dev/null || true
echo IMAGE-DONE
