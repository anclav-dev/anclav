#!/bin/bash
# Finishes an image from its mounted root (ADR 0012): copies the kernel and the
# initrd out, makes the system layer (system.img: the guest agent, its units and
# the kernel's modules, one compressed read-only file every machine boots with)
# and writes the manifest. Runs as root in the builder, from build-rootfs.sh and
# update-image.sh.
# Usage: build-system.sh <mounted root> <src-dir> <out-dir> <proxy-url>
set -euo pipefail
ROOT=$1 SRC=$2 OUT=$3 PROXY=${4:-}
. "$SRC/builder/base-ids.sh"

if ! command -v mksquashfs >/dev/null; then
  export DEBIAN_FRONTEND=noninteractive
  http_proxy=$PROXY https_proxy=$PROXY apt-get update -q >/dev/null
  http_proxy=$PROXY https_proxy=$PROXY apt-get install -y -q squashfs-tools >/dev/null
fi

KVER=$(ls "$ROOT/usr/lib/modules" | sort -V | tail -1)
case "$(printf '%s' "$KVER" | tr '[:upper:]' '[:lower:]')" in
  *anclav*|*nclave*) # nclave: enclave and the former name
    echo "build-system.sh: kernel release '$KVER' names the project; the guest must not" >&2
    exit 1 ;;
esac
IMG_ARCH="${ARCH:-$(dpkg --print-architecture)}"
if [ "$IMG_ARCH" = "amd64" ]; then
  KERNEL_FORMAT="elf"
  # Extract uncompressed ELF vmlinux from Debian's x86_64 bzImage for libkrun.
  # Use streaming decompressors / non-strict exit codes because bzImage has
  # trailing bytes after the compressed payload (same approach as Linux's
  # scripts/extract-vmlinux).
  python3 - "$ROOT/boot/vmlinuz-$KVER" "$OUT/vmlinuz" <<'PY'
import lzma, subprocess, sys, zlib
src, dst = sys.argv[1], sys.argv[2]
data = open(src, "rb").read()
if data[:4] == b"\x7fELF":
    open(dst, "wb").write(data)
    sys.exit(0)
def try_extract(magic, fn):
    pos = 0
    while True:
        idx = data.find(magic, pos)
        if idx < 0:
            return None
        try:
            out = fn(data[idx:])
            if len(out) > 1_000_000 and out[:4] == b"\x7fELF":
                return out
        except Exception:
            pass
        pos = idx + 1
for magic, fn in [
    (b"\x1f\x8b\x08", lambda b: zlib.decompressobj(16 + zlib.MAX_WBITS).decompress(b)),
    (b"\xfd7zXZ\x00", lambda b: lzma.LZMADecompressor().decompress(b)),
    (b"\x28\xb5\x2f\xfd", lambda b: subprocess.run(["zstd", "-d", "-c"], input=b, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=False).stdout),
    (b"\x02\x21\x4c\x18", lambda b: subprocess.run(["lz4", "-d", "-c"], input=b, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=False).stdout),
]:
    out = try_extract(magic, fn)
    if out:
        open(dst, "wb").write(out)
        print(f"extracted ELF vmlinux ({len(out)} bytes) from {src}")
        sys.exit(0)
sys.exit(f"failed to extract ELF vmlinux from {src}")
PY
else
  KERNEL_FORMAT="raw"
  cp "$ROOT/boot/vmlinuz-$KVER" "$OUT/vmlinuz"
fi
cp "$ROOT/boot/initrd.img-$KVER" "$OUT/initrd.img"
rm -f "$ROOT"/boot/config-* "$ROOT"/boot/System.map-*

STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
# Traverse-only layer root and execute-only agent binary: unprivileged sessions
# can exec shims/ForceCommand, while listing the layer or reading the binary fails.
chmod 711 "$STAGE"
install -m 111 "$OUT/guest-agent.bin" "$STAGE/guest-agent"
mkdir "$STAGE/units" "$STAGE/modules"
chmod 700 "$STAGE/units"
chmod 755 "$STAGE/modules"
install -m 600 "$SRC"/system/units/* "$STAGE/units/"
cp -a "$ROOT/usr/lib/modules/$KVER" "$STAGE/modules/"
# Which commands Debian provides for this image's apt sources (ADR 0030): a
# missing one of these is the machine's to install, never asked of the computer.
bash "$SRC/builder/linux-commands.sh" "$ROOT" "$IMG_ARCH" "$PROXY" > "$STAGE/linux-commands"
chmod 600 "$STAGE/linux-commands"
# Fixed times and owners: two builds of the same files are the same layer, and
# nothing of the builder is in it.
rm -f "$OUT/system.img"
mksquashfs "$STAGE" "$OUT/system.img" -comp zstd -Xcompression-level 19 \
  -all-root -all-time 0 -mkfs-time 0 -noappend -quiet
PROTOCOL=$("$OUT/guest-agent.bin" --protocol)

# The time zones a machine can take: the database's names (tzdata.zi) this image
# has a file for, without Factory (a placeholder, not a place). Debian ships the
# old aliases (US/Pacific…) apart, in tzdata-legacy, which the image does not
# have. run-builder.sh makes this the list the app accepts and offers
# (crates/domain/src/timezones.txt). Checked in the image's root, as the agent
# does (links resolve there).
chroot "$ROOT" /bin/sh -c 'cd /usr/share/zoneinfo &&
  awk '\''$1 == "Z" { print $2 } $1 == "L" { print $3 }'\'' tzdata.zi |
  while read -r zone; do if [ -f "$zone" ] && [ "$zone" != Factory ]; then echo "$zone"; fi; done' |
  LC_ALL=C sort -u > "$OUT/timezones.txt"

# Where those zones are (ADR 0013): the database's country and principal place of
# each zone (zone.tab: code, ISO 6709 coordinates, name), so the browser's
# language, time zone and position can be checked against each other.
awk -F'\t' '!/^#/ { print $3, $1, $2 }' "$ROOT/usr/share/zoneinfo/zone.tab" |
  while read -r zone country place; do
    if grep -qxF "$zone" "$OUT/timezones.txt"; then echo "$zone $country $place"; fi
  done | LC_ALL=C sort -u > "$OUT/zone-places.txt"

# The languages a machine can take: the image's UTF-8 locales the agent can
# generate (/usr/share/i18n/SUPPORTED) in the form a device names them, and
# C.UTF-8. run-builder.sh makes this crates/domain/src/locales.txt.
{ echo C.UTF-8; awk '$2 == "UTF-8" { print $1 }' "$ROOT/usr/share/i18n/SUPPORTED" |
  grep -E '^[a-z]{2,3}_[A-Z]{2}\.UTF-8$'; } | LC_ALL=C sort -u > "$OUT/locales.txt"

cat > "$OUT/manifest.json" <<JSON
{
  "os": "Debian GNU/Linux 13 (trixie)",
  "kernel_release": "$KVER",
  "kernel_format": "$KERNEL_FORMAT",
  "root_partition": 1,
  "base_fs_uuid": "$FS_UUID",
  "base_part_uuid": "$PART_UUID",
  "built_at": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "packages": $(chroot "$ROOT" dpkg-query -W -f '${Package}\n' | wc -l),
  "guest_protocol": $PROTOCOL
}
JSON
du -sm "$STAGE" | awk '{print "system layer unpacked MB", $1}'
du -m "$OUT/system.img" | awk '{print "system layer file MB", $1}'
