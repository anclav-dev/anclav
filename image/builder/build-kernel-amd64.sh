#!/bin/bash
# Builds a Debian-compatible x86_64 Linux 6.12 LTS microVM kernel with
# CONFIG_VIRTIO_MMIO=y and CONFIG_VIRTIO_MMIO_CMDLINE_DEVICES=y so libkrun's
# x86_64 MMIO command-line device discovery works out of the box.
#
# Debian's stock linux-image-cloud-amd64 disables VIRTIO_MMIO_CMDLINE_DEVICES;
# we inherit its exact config, enable the required VirtIO/FS/initrd options
# built-in, strip unused physical hardware drivers for fast builds, and
# regenerate initrd.img inside the target rootfs with the system-layer hook.
#
# Usage: build-kernel-amd64.sh <mounted-root> <src-dir> [cache-dir]
set -euo pipefail

ROOT=$1
SRC=$2
CACHE_DIR=${3:-}

KERNEL_VER="6.12.122"
KERNEL_URL="https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-${KERNEL_VER}.tar.xz"
# Neutral, Debian-style suffix: nothing inside the guest is named after the project.
LOCAL_VER="-cloud-amd64"
KVER="${KERNEL_VER}${LOCAL_VER}"

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

install_from_artifacts() {
  local art_dir=$1
  rm -rf "$ROOT"/usr/lib/modules/* "$ROOT"/boot/vmlinuz-* "$ROOT"/boot/initrd.img-* \
    "$ROOT"/boot/System.map-* "$ROOT"/boot/config-*
  install -m 644 "$art_dir/vmlinux" "$ROOT/boot/vmlinuz-$KVER"
  install -m 644 "$art_dir/config" "$ROOT/boot/config-$KVER"
  mkdir -p "$ROOT/usr/lib/modules"
  tar -I zstd -xf "$art_dir/modules.tar.zst" -C "$ROOT/usr/lib/modules"

  # customize.sh removes system-layer after its initramfs pass; restore it for
  # our kernel's initrd build and remove it again immediately after.
  mkdir -p "$ROOT/etc/initramfs-tools/scripts/local-bottom"
  install -m 755 "$SRC/rootfs/etc/initramfs-tools/scripts/local-bottom/system-layer" \
    "$ROOT/etc/initramfs-tools/scripts/local-bottom/system-layer"
  local mounted_proc=0
  if [ ! -e "$ROOT/proc/self" ]; then
    mkdir -p "$ROOT/proc"
    mount -t proc proc "$ROOT/proc"
    mounted_proc=1
  fi
  chroot "$ROOT" depmod -a "$KVER"
  chroot "$ROOT" update-initramfs -c -k "$KVER"
  if [ "$mounted_proc" -eq 1 ]; then
    umount "$ROOT/proc"
  fi
  rm -f "$ROOT/etc/initramfs-tools/scripts/local-bottom/system-layer"
  rm -f "$ROOT"/boot/config-* "$ROOT"/boot/System.map-*

  test -s "$ROOT/boot/vmlinuz-$KVER"
  test -s "$ROOT/boot/initrd.img-$KVER"
  echo "installed amd64 microVM kernel $KVER ($(du -h "$ROOT/boot/vmlinuz-$KVER" | awk '{print $1}') vmlinux, $(du -h "$ROOT/boot/initrd.img-$KVER" | awk '{print $1}') initrd)"
}

if [ -n "$CACHE_DIR" ] && [ -f "$CACHE_DIR/kernel.release" ] \
  && [ "$(cat "$CACHE_DIR/kernel.release")" = "$KVER" ] \
  && [ -s "$CACHE_DIR/vmlinux" ] && [ -s "$CACHE_DIR/modules.tar.zst" ]; then
  echo "reusing cached amd64 microVM kernel $KVER from $CACHE_DIR"
  install_from_artifacts "$CACHE_DIR"
  exit 0
fi

STOCK_CFG=$(ls "$ROOT"/boot/config-* 2>/dev/null | sort -V | tail -1 || true)
if [ -z "$STOCK_CFG" ]; then
  echo "build-kernel-amd64.sh: no /boot/config-* found in $ROOT" >&2
  exit 1
fi

echo "downloading Linux $KERNEL_VER for amd64 microVM kernel build..."
curl -fsSL -o "$WORK/linux.tar.xz" "$KERNEL_URL"
tar -xf "$WORK/linux.tar.xz" -C "$WORK"
KSRC="$WORK/linux-$KERNEL_VER"

cp "$STOCK_CFG" "$KSRC/.config"
cd "$KSRC"

./scripts/config --file .config \
  --set-str CONFIG_LOCALVERSION "$LOCAL_VER" \
  --disable CONFIG_LOCALVERSION_AUTO \
  --enable CONFIG_X86_MPPARSE \
  --enable CONFIG_VIRTIO \
  --enable CONFIG_VIRTIO_MMIO \
  --enable CONFIG_VIRTIO_MMIO_CMDLINE_DEVICES \
  --enable CONFIG_VIRTIO_BLK \
  --enable CONFIG_VIRTIO_NET \
  --enable CONFIG_VIRTIO_CONSOLE \
  --enable CONFIG_HVC_DRIVER \
  --enable CONFIG_VSOCKETS \
  --enable CONFIG_VIRTIO_VSOCKETS \
  --enable CONFIG_VIRTIO_VSOCKETS_COMMON \
  --enable CONFIG_VIRTIO_BALLOON \
  --enable CONFIG_BLK_DEV_INITRD \
  --enable CONFIG_RD_LZ4 \
  --enable CONFIG_RD_GZIP \
  --enable CONFIG_RD_ZSTD \
  --enable CONFIG_EXT4_FS \
  --enable CONFIG_SQUASHFS \
  --enable CONFIG_SQUASHFS_ZSTD \
  --enable CONFIG_SQUASHFS_XATTR \
  --enable CONFIG_OVERLAY_FS \
  --enable CONFIG_ISO9660_FS \
  --enable CONFIG_JOLIET \
  --enable CONFIG_ZISOFS \
  --enable CONFIG_ZRAM \
  --enable CONFIG_ZRAM_BACKEND_ZSTD \
  --enable CONFIG_ZRAM_BACKEND_LZ4 \
  --enable CONFIG_CRYPTO_ZSTD \
  --enable CONFIG_CRYPTO_LZ4 \
  --enable CONFIG_FUSE_FS \
  --enable CONFIG_TUN \
  --disable CONFIG_WERROR \
  --disable CONFIG_DEBUG_INFO \
  --disable CONFIG_DEBUG_INFO_DWARF_TOOLCHAIN_DEFAULT \
  --disable CONFIG_DEBUG_INFO_BTF \
  --disable CONFIG_MODULE_SIG \
  --disable CONFIG_MODULE_SIG_ALL \
  --set-str CONFIG_SYSTEM_TRUSTED_KEYS "" \
  --set-str CONFIG_SYSTEM_REVOCATION_KEYS "" \
  --disable CONFIG_XEN \
  --disable CONFIG_HYPERV \
  --disable CONFIG_VMWARE_BALLOON \
  --disable CONFIG_VMWARE_VMCI \
  --disable CONFIG_DRM \
  --disable CONFIG_SOUND \
  --disable CONFIG_USB_SUPPORT \
  --disable CONFIG_WLAN \
  --disable CONFIG_WIRELESS \
  --disable CONFIG_BT \
  --disable CONFIG_NET_VENDOR_INTEL \
  --disable CONFIG_NET_VENDOR_AMAZON \
  --disable CONFIG_NET_VENDOR_GOOGLE \
  --disable CONFIG_NET_VENDOR_MICROSOFT \
  --disable CONFIG_NET_VENDOR_MELLANOX \
  --disable CONFIG_NET_VENDOR_BROADCOM \
  --disable CONFIG_NET_VENDOR_REALTEK \
  --disable CONFIG_NET_VENDOR_CISCO \
  --disable CONFIG_NET_VENDOR_MARVELL \
  --disable CONFIG_NET_VENDOR_CHELSIO \
  --disable CONFIG_NET_VENDOR_EMULEX \
  --disable CONFIG_NET_VENDOR_QLOGIC \
  --disable CONFIG_NET_VENDOR_SOLARFLARE \
  --disable CONFIG_NET_VENDOR_NETRONOME \
  --disable CONFIG_NET_VENDOR_PENSANDO \
  --disable CONFIG_NET_VENDOR_FUNGIBLE \
  --disable CONFIG_SCSI_LOWLEVEL \
  --disable CONFIG_ATA \
  --disable CONFIG_MD \
  --disable CONFIG_NVME_CORE \
  --disable CONFIG_BLK_DEV_NVME \
  --disable CONFIG_INFINIBAND \
  --disable CONFIG_BTRFS_FS \
  --disable CONFIG_XFS_FS \
  --disable CONFIG_F2FS_FS \
  --disable CONFIG_BCACHEFS_FS \
  --disable CONFIG_NFS_FS \
  --disable CONFIG_NFSD \
  --disable CONFIG_CEPH_FS \
  --disable CONFIG_CIFS \
  --disable CONFIG_SMB_SERVER \
  --disable CONFIG_GFS2_FS \
  --disable CONFIG_OCFS2_FS \
  --disable CONFIG_NILFS2_FS \
  --disable CONFIG_JFS_FS \
  --disable CONFIG_NTFS3_FS \
  --disable CONFIG_EXFAT_FS \
  --disable CONFIG_BLK_DEV_DRBD \
  --disable CONFIG_BLK_DEV_RBD \
  --disable CONFIG_VIRTUALIZATION \
  --disable CONFIG_NET_SCHED \
  --disable CONFIG_IP_VS \
  --disable CONFIG_OPENVSWITCH \
  --disable CONFIG_IP_SCTP \
  --disable CONFIG_TIPC \
  --disable CONFIG_RDS \
  --disable CONFIG_MPLS \
  --disable CONFIG_L2TP \
  --disable CONFIG_PPP \
  --disable CONFIG_MEDIA_SUPPORT \
  --disable CONFIG_HID_SUPPORT \
  --disable CONFIG_IIO \
  --disable CONFIG_HWMON \
  --disable CONFIG_STAGING

make ARCH=x86_64 KBUILD_BUILD_USER=debian KBUILD_BUILD_HOST=debian olddefconfig >/dev/null

grep -qx 'CONFIG_X86_MPPARSE=y' .config || { echo "CONFIG_X86_MPPARSE=y missing" >&2; exit 1; }
grep -qx 'CONFIG_VIRTIO_MMIO=y' .config || { echo "CONFIG_VIRTIO_MMIO=y missing" >&2; exit 1; }
grep -qx 'CONFIG_VIRTIO_MMIO_CMDLINE_DEVICES=y' .config || { echo "CONFIG_VIRTIO_MMIO_CMDLINE_DEVICES=y missing" >&2; exit 1; }
grep -qx 'CONFIG_VIRTIO_CONSOLE=y' .config || { echo "CONFIG_VIRTIO_CONSOLE=y missing" >&2; exit 1; }
grep -qx 'CONFIG_VIRTIO_BLK=y' .config || { echo "CONFIG_VIRTIO_BLK=y missing" >&2; exit 1; }
grep -qx 'CONFIG_VIRTIO_VSOCKETS=y' .config || { echo "CONFIG_VIRTIO_VSOCKETS=y missing" >&2; exit 1; }

echo "building Linux $KVER (vmlinux + modules) with $(nproc) jobs..."
make ARCH=x86_64 KBUILD_BUILD_USER=debian KBUILD_BUILD_HOST=debian -j"$(nproc)" vmlinux modules

ART="$WORK/art"
mkdir -p "$ART" "$WORK/modroot"
cp vmlinux "$ART/vmlinux"
"${CROSS_COMPILE:-}strip" --strip-debug "$ART/vmlinux"
cp .config "$ART/config"
make ARCH=x86_64 INSTALL_MOD_PATH="$WORK/modroot" INSTALL_MOD_STRIP=1 modules_install >/dev/null
rm -f "$WORK/modroot/lib/modules/$KVER/build" "$WORK/modroot/lib/modules/$KVER/source"
tar -I 'zstd -T0 -6' -cf "$ART/modules.tar.zst" -C "$WORK/modroot/lib/modules" "$KVER"
printf '%s\n' "$KVER" > "$ART/kernel.release"

if [ -n "$CACHE_DIR" ]; then
  mkdir -p "$CACHE_DIR"
  cp -a "$ART/." "$CACHE_DIR/"
fi

install_from_artifacts "$ART"
