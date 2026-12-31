#!/bin/bash
# Builds the browser layer (ADR 0009) in the builder: the browser's runtime
# packages and Camoufox, with everything they load, as one compressed read-only
# file. The packages are installed over the base image in an overlay; its upper
# directory (with the overlay's whiteouts, which the guest's overlay honours in a
# lower layer) becomes the layer. In the machine the layer lies over the
# profile's own disk, which may come from an older image, so the layer stands on
# its own ("On its own" below). Runs as root in the builder.
# Usage: build-browser.sh <base image device> <scratch device> <src-dir> <out-dir> <proxy-url>
set -euo pipefail
BASE_DEV=$1 SCRATCH_DEV=$2 SRC=$3 OUT=$4 PROXY=${5:-}
ARCH="${ARCH:-$(dpkg --print-architecture)}"
# Pinned: Camoufox for Linux (arm64 / x86_64), and its digest as GitHub lists it.
CAMOUFOX_TAG=v159.0-beta.43
case "$ARCH" in
  arm64)
    CAMOUFOX_ZIP=camoufox-159.0-beta.43-lin.arm64.zip
    CAMOUFOX_SHA256=4b57cba5ae88388c2440200daf2257be240cf1eac2c2b3adff1e2ecda1900c16
    LDSO=/usr/lib/ld-linux-aarch64.so.1
    ;;
  amd64)
    CAMOUFOX_ZIP=camoufox-159.0-beta.43-lin.x86_64.zip
    CAMOUFOX_SHA256=9315ff337b730b697a17298b37575945036a2607b888759e900bc31f7f910cb2
    LDSO=/lib64/ld-linux-x86-64.so.2
    ;;
  *)
    echo "build-browser.sh: unsupported ARCH=$ARCH (expected arm64 or amd64)" >&2
    exit 1
    ;;
esac
# Where it lives in the guest; a plain name.
BROWSER_DIR=opt/browser
# The runtime: the display server, a minimal EWMH window manager (`openbox`,
# giving Xvnc `_NET_ACTIVE_WINDOW` for cross-origin iframe focus without
# forcing window geometry), GTK 3 and what Camoufox loads, Mesa for
# software WebGL, `libavcodec61` for on-demand H.264/MP4/AAC `<video>` decoding
# (dlopened by Firefox only when a video plays), a session bus (Firefox hands a
# page to a running instance over it), and sqlite3, which reads and changes its
# databases (cookies, history) while it is closed (ADR 0013). No recommends:
# nothing the browser does not load.
PACKAGES=(
  tigervnc-standalone-server
  openbox
  libgtk-3-0t64 libdbus-glib-1-2 libasound2t64 libx11-xcb1 libxtst6
  fontconfig libgl1 libegl1 libgl1-mesa-dri libavcodec61
  dbus-bin dbus-session-bus-common
  sqlite3
)
# Font groups a Linux persona reads (Camoufox docs/FONTS.md): L, LM, LMW, LW.
OTHER_OS_FONTS=(M MW W)

# The builder's own tools for this.
export DEBIAN_FRONTEND=noninteractive
if ! command -v curl >/dev/null || ! command -v unzip >/dev/null || ! command -v mksquashfs >/dev/null; then
  http_proxy=$PROXY https_proxy=$PROXY apt-get update -q >/dev/null
  http_proxy=$PROXY https_proxy=$PROXY apt-get install -y -q curl unzip squashfs-tools >/dev/null
fi

W=/mnt/browser-work
mkdir -p "$W"
mkfs.ext4 -q -F "$SCRATCH_DEV"
mount "$SCRATCH_DEV" "$W"
mkdir -p "$W/base" "$W/upper" "$W/work" "$W/root"
case "$BASE_DEV" in
  *loop*|*nvme*) BASE_PART=${BASE_DEV}p1 ;;
  *) BASE_PART=${BASE_DEV}1 ;;
esac
mount -o ro,noload "$BASE_PART" "$W/base"
# metacopy=off: a file brought up from the base (below) is copied whole, never
# left pointing at the base.
mount -t overlay overlay -o "lowerdir=$W/base,upperdir=$W/upper,workdir=$W/work,metacopy=off" "$W/root"
for d in dev proc sys; do mount --bind /$d "$W/root/$d"; done
if [ -z "$PROXY" ] && [ -r /etc/resolv.conf ]; then
  cp -L /etc/resolv.conf "$W/root/etc/resolv.conf"
fi
# Each may be unmounted already (set -e holds in the trap too).
trap 'umount "$W/upper/proc" 2>/dev/null || :; umount -R "$W/root" 2>/dev/null || :; umount "$W/base" 2>/dev/null || :; umount "$W" 2>/dev/null || :' EXIT

APT=(-q -y)
if [ -n "$PROXY" ]; then
  APT=(-o "Acquire::http::Proxy=$PROXY" -o "Acquire::https::Proxy=$PROXY" "${APT[@]}")
fi
chroot "$W/root" apt-get "${APT[@]}" update >/dev/null
chroot "$W/root" apt-get "${APT[@]}" install --no-install-recommends "${PACKAGES[@]}" >/dev/null
chroot "$W/root" apt-get clean

# Kept in the output folder between builds (1.3 GB); checked every time.
ZIP="$OUT/$CAMOUFOX_ZIP"
CURL_PROXY=()
[ -n "$PROXY" ] && CURL_PROXY=(--proxy "$PROXY")
if ! echo "$CAMOUFOX_SHA256  $ZIP" | sha256sum -c --quiet 2>/dev/null; then
  curl -fsSL "${CURL_PROXY[@]}" -o "$ZIP" \
    "https://github.com/daijro/camoufox/releases/download/$CAMOUFOX_TAG/$CAMOUFOX_ZIP"
  echo "$CAMOUFOX_SHA256  $ZIP" | sha256sum -c --quiet
fi
mkdir -p "$W/root/$BROWSER_DIR"
unzip -q "$ZIP" -d "$W/root/$BROWSER_DIR"
for g in "${OTHER_OS_FONTS[@]}"; do rm -rf "$W/root/$BROWSER_DIR/fonts/$g"; done

# On its own: the browser's root is the layer over the profile's disk, made from
# whatever image the profile began with, so the layer cannot count on the disk
# having what this base has (one made before lacked libatomic1, which Camoufox
# loads). Into the layer go, whole and as this base has them: the packages
# Debian promises every system (Essential: the shell and tools the scripts of
# guest-agent/src/browser_plan.rs run), the runtime packages, and every package
# owning a library something in the layer loads, until nothing it loads comes
# from below. Setting a base file's own times on it copies it up into the layer.
export LC_ALL=C
# LDSO is selected by ARCH above (aarch64 vs x86_64).
# The ELF files under $1 not listed in $2, as paths in the guest, sorted.
new_elves() {
  local f m
  (cd "$1" && find . -type f -print0) | while IFS= read -r -d '' f; do
    IFS= read -r -N 4 m < "$1/$f" || continue
    if [ "$m" = $'\x7fELF' ]; then printf '%s\n' "${f#.}"; fi
  done | sort | comm -23 - "$2"
}
# What the ELF files listed in $2 load in root $1, a line each: the library's
# path, or "not found: <what the loader said> (<file>)". A library beside the
# file counts, and for Camoufox's files its own folder (it loads its libraries
# first, then its plugins). The loader fails on a file it does not load (a static
# program) and on a library it cannot find; what it says is read, its status is
# not, so one such file does not end the scan.
loads() {
  local f line dirs
  while IFS= read -r f; do
    dirs=${f%/*}
    case $f in "/$BROWSER_DIR"/*) dirs=$dirs:/$BROWSER_DIR ;; esac
    { chroot "$1" "$LDSO" --library-path "$dirs" --list "$f" 2>&1 </dev/null || :; } |
      while IFS= read -r line; do
        line=${line#"${line%%[![:space:]]*}"}
        case $line in
          *"=> not found") echo "not found: ${line%% =>*} ($f)" ;;
          *"error while loading shared libraries: "*) echo "not found: ${line#*libraries: } ($f)" ;;
          *"=> /"*) line=${line#*=> }; echo "${line% (0x*}" ;;
        esac
      done
  done < "$2"
}
# Copies the files of the packages named up into the layer.
bring_up() {
  chroot "$W/root" sh -c 'dpkg-query -L "$@" | while IFS= read -r f; do
    case $f in /*) ;; *) continue ;; esac
    if [ -L "$f" ] || [ -f "$f" ]; then touch -h -c -r "$f" "$f"; fi
  done' sh "$@"
}
mapfile -t ESSENTIAL < <(chroot "$W/root" dpkg-query -W -f '${Package}\t${Essential}\n' |
  awk '$2 == "yes" {print $1}')
bring_up "${ESSENTIAL[@]}" "${PACKAGES[@]}"
SEEN=$W/elves.seen NEW=$W/elves.new
: > "$SEEN"
while new_elves "$W/upper" "$SEEN" > "$NEW" && [ -s "$NEW" ]; do
  sort -m -o "$SEEN" "$SEEN" "$NEW"
  mapfile -t BELOW < <(loads "$W/root" "$NEW" | grep -v '^not found' | sort -u |
    xargs -r chroot "$W/root" realpath -e -- | sort -u |
    while IFS= read -r p; do [ -e "$W/upper$p" ] || echo "$p"; done)
  if [ ${#BELOW[@]} -eq 0 ]; then break; fi
  mapfile -t OWNERS < <(chroot "$W/root" dpkg-query -S -- "${BELOW[@]}" |
    grep -v '^diversion' | sed 's/: \/.*//; s/, /\n/g' | sort -u)
  echo "layer: $(wc -l < "$NEW") new ELF files load ${#BELOW[@]} files from the base; brought up: ${OWNERS[*]}"
  bring_up "${OWNERS[@]}"
done
# The proof: every ELF file in the layer finds what it loads in the layer alone,
# with no base under it. Rosetta binfmt_misc needs /proc inside chroot.
mkdir -p "$W/upper/proc"
mount --bind /proc "$W/upper/proc"
chroot "$W/upper" test -x "$LDSO" || { echo "The browser layer has no $LDSO" >&2; exit 1; }
MISSING=$(loads "$W/upper" "$SEEN" | grep '^not found' | sort -u || true)
umount "$W/upper/proc"
rmdir "$W/upper/proc" 2>/dev/null || true
if [ -n "$MISSING" ]; then
  echo "The browser layer does not stand on its own; nothing in it has:" >&2
  echo "$MISSING" >&2
  exit 1
fi
wc -l < "$SEEN" | awk '{print "layer ELF files, each finding what it loads in the layer:", $1}'

# Nothing of the build stays: package lists, caches, logs, the resolver it used.
rm -rf "$W/upper/var/lib/apt/lists" "$W/upper/var/cache" "$W/upper/var/log" \
  "$W/upper/etc/resolv.conf" "$W/upper/root" "$W/upper/tmp"
umount -R "$W/root"
rm -f "$OUT/browser.img"
mksquashfs "$W/upper" "$OUT/browser.img" -comp zstd -Xcompression-level 19 \
  -all-root -noappend -quiet
du -sm "$W/upper" | awk '{print "layer unpacked MB", $1}'
du -m "$OUT/browser.img" | awk '{print "layer file MB", $1}'
echo BROWSER-DONE
