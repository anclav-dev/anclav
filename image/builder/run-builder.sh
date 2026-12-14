#!/bin/bash
# Image builder: boots the self-contained Debian 13 arm64 builder VM (krunkit +
# EFI) with an empty output disk and two shares, then builds the base image
# inside it (build), puts our files into a built one (update), builds the
# browser layer over it (browser, ADR 0009), or builds the servers' remote part
# from the sources (remote, ADR 0019; then `cargo xtask remote-part`).
# Usage: image/builder/run-builder.sh [build|update|browser|remote]
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
MODE=${1:-build}
case "$MODE" in
  build|update|browser|remote) ;;
  *) echo "usage: $0 [build|update|browser|remote]" >&2; exit 2 ;;
esac

# Worktrees share one builder VM under the common git checkout unless overridden.
if [ -n "${ANCLAV_BUILDER_DIR:-}" ]; then
  B="$ANCLAV_BUILDER_DIR"
else
  COMMON_GIT="$(git -C "$ROOT" rev-parse --path-format=absolute --git-common-dir 2>/dev/null || true)"
  if [ -n "$COMMON_GIT" ]; then
    COMMON_ROOT="$(dirname "$COMMON_GIT")"
  else
    COMMON_ROOT="$ROOT"
  fi
  B="$COMMON_ROOT/build/builder"
fi
mkdir -p "$B/run"
chmod 700 "$B" "$B/run"
B="$(cd "$B" && pwd)"
OUT="$ROOT/build/image"
RUN="$B/run"
mkdir -p "$OUT" "$RUN"

# One builder at a time: several checkouts (agents' worktrees) share this VM and
# its disk; a second run waits here instead of booting the same disk twice.
if [ -z "${ANCLAV_BUILDER_LOCKED:-}" ]; then
  exec env ANCLAV_BUILDER_LOCKED=1 /usr/bin/lockf -k "$RUN/builder.lock" "$0" "$@"
fi

if [ ! -f "$B/root.qcow2" ] || [ ! -f "$B/seed.iso" ] || [ ! -f "$B/ssh_config" ] || [ ! -f "$B/id_builder" ]; then
  "$ROOT/image/builder/bootstrap.sh" "$B"
fi

SSH=(ssh -F "$B/ssh_config" -o ConnectTimeout=5 builder)

PROXY_CARGO_PID=""
KRUNKIT_PID=""
cleanup() {
  for pidfile in "$RUN/krunkit.pid" "$RUN/proxy.pid"; do
    if [ -f "$pidfile" ]; then
      kill "$(cat "$pidfile" 2>/dev/null)" 2>/dev/null || true
    fi
  done
  if [ -n "$KRUNKIT_PID" ]; then
    kill "$KRUNKIT_PID" 2>/dev/null || true
  fi
  if [ -n "$PROXY_CARGO_PID" ]; then
    kill "$PROXY_CARGO_PID" 2>/dev/null || true
  fi
  rm -f "$OUT/scratch.raw" "$RUN/proxy.sock" "$RUN/proxy.pid" "$RUN/ssh.sock" "$RUN/krunkit.pid"
}
trap cleanup EXIT

(cd "$ROOT" && cargo build -q -p xtask)
rm -f "$RUN/proxy.sock" "$RUN/proxy.pid"
(cd "$ROOT" && exec cargo xtask builder-proxy --socket "$RUN/proxy.sock" --pidfile "$RUN/proxy.pid") \
  > "$OUT/builder-proxy.log" 2>&1 &
PROXY_CARGO_PID=$!
for _ in $(seq 100); do
  [ -S "$RUN/proxy.sock" ] && [ -s "$RUN/proxy.pid" ] && break
  kill -0 "$PROXY_CARGO_PID" 2>/dev/null || { cat "$OUT/builder-proxy.log" >&2; exit 1; }
  sleep 0.05
done
if [ ! -S "$RUN/proxy.sock" ] || [ ! -s "$RUN/proxy.pid" ]; then
  echo "builder-proxy did not create $RUN/proxy.sock and $RUN/proxy.pid" >&2
  cat "$OUT/builder-proxy.log" >&2
  exit 1
fi

if [ "$MODE" != remote ]; then
  if [ -n "${CARGO_TARGET_DIR:-}" ]; then
    case "$CARGO_TARGET_DIR" in
      /*) AGENT_TARGET_DIR="$CARGO_TARGET_DIR" ;;
      *)  AGENT_TARGET_DIR="$ROOT/$CARGO_TARGET_DIR" ;;
    esac
  else
    AGENT_TARGET_DIR="$ROOT/target"
  fi
  AGENT_BIN="$AGENT_TARGET_DIR/aarch64-unknown-linux-musl/release/guest-agent"
  # Built without host paths and checked for host values before it goes in.
  (cd "$ROOT" && cargo xtask guest-agent)
  cp "$AGENT_BIN" "$OUT/guest-agent.bin"
  (cd "$ROOT" && cargo xtask scan --our-files "$OUT/guest-agent.bin")
fi
if [ "$MODE" = build ]; then
  rm -f "$OUT/rootfs.raw"
  truncate -s 4G "$OUT/rootfs.raw"
fi
# The browser layer is built on a scratch disk of its own (sparse, removed after).
SCRATCH=()
if [ "$MODE" = browser ]; then
  rm -f "$OUT/scratch.raw"
  truncate -s 8G "$OUT/scratch.raw"
  SCRATCH=(--device "virtio-blk,path=$OUT/scratch.raw,format=raw")
fi
# The image's disk (absent in a checkout that never built one); the remote part
# needs none: it is built from the whole checkout, shared read-only in spirit
# (build-remote.sh copies it into its own root before building).
ROOTFS=(--device "virtio-blk,path=$OUT/rootfs.raw,format=raw")
if [ "$MODE" = remote ]; then
  if [ ! -f "$B/remote-cache.raw" ]; then
    truncate -s 16G "$B/remote-cache.raw"
  fi
  ROOTFS=(--device "virtio-blk,path=$B/remote-cache.raw,format=raw")
  SCRATCH=(--device "virtio-fs,sharedDir=$ROOT,mountTag=repo")
fi
rm -f "$RUN/ssh.sock" "$RUN/krunkit.pid"
arch -arm64 krunkit --cpus "${ANCLAV_BUILDER_CPUS:-4}" --memory "${ANCLAV_BUILDER_MEMORY:-4096}" \
  --device virtio-blk,path="$B/root.qcow2",format=qcow2 \
  --device virtio-blk,path="$B/seed.iso",format=raw \
  ${ROOTFS[@]+"${ROOTFS[@]}"} \
  ${SCRATCH[@]+"${SCRATCH[@]}"} \
  --device virtio-vsock,port=1024,socketURL="$RUN/proxy.sock" \
  --device virtio-vsock,port=2222,socketURL="$RUN/ssh.sock",connect \
  --device virtio-fs,sharedDir="$ROOT/image",mountTag=src \
  --device virtio-fs,sharedDir="$OUT",mountTag=out \
  --krun-log-level 1 --restful-uri none:// --pidfile "$RUN/krunkit.pid" \
  --log-file "$OUT/builder-krunkit.log" > "$OUT/builder-krunkit.out" 2>&1 &
KRUNKIT_PID=$!
sleep 8
until "${SSH[@]}" true 2>/dev/null; do
  # A VM that could not start is not waited for.
  kill -0 "$KRUNKIT_PID" 2>/dev/null || { cat "$OUT/builder-krunkit.out" >&2; exit 1; }
  sleep 3
done
"${SSH[@]}" 'sudo mkdir -p /mnt/src /mnt/out && sudo mount -t virtiofs src /mnt/src && sudo mount -t virtiofs out /mnt/out'
if [ "$MODE" = remote ]; then
  "${SSH[@]}" 'sudo mkdir -p /mnt/repo && sudo mount -t virtiofs repo /mnt/repo'
fi
case "$MODE" in
  build)   "${SSH[@]}" 'sudo bash /mnt/src/builder/build-rootfs.sh /dev/vdc /mnt/src /mnt/out http://127.0.0.1:3128' 2>&1 | tee "$OUT/build.log" ;;
  update)  "${SSH[@]}" 'sudo bash /mnt/src/builder/update-image.sh /dev/vdc /mnt/src /mnt/out http://127.0.0.1:3128' ;;
  remote)  "${SSH[@]}" 'sudo bash /mnt/src/builder/build-remote.sh /mnt/repo /mnt/out http://127.0.0.1:3128' 2>&1 | tee "$OUT/remote.log" ;;
  browser) "${SSH[@]}" 'sudo bash /mnt/src/builder/build-browser.sh /dev/vdc /dev/vdd /mnt/src /mnt/out http://127.0.0.1:3128' 2>&1 | tee "$OUT/browser.log" ;;
esac
"${SSH[@]}" 'sudo umount /mnt/repo 2>/dev/null; sudo umount /mnt/src /mnt/out; sudo systemctl poweroff' || true
# The remote part is scanned as `cargo xtask remote-part` packs it.
if [ "$MODE" = remote ]; then exit 0; fi
# Nothing of the host may be in the finished image.
(cd "$ROOT" && cargo xtask scan "$OUT/rootfs.raw" "$OUT/initrd.img")
# The app accepts and offers the time zones and languages this image has, no other.
if [ "$MODE" != browser ]; then
  for LIST in timezones locales zone-places; do
    TO="$ROOT/crates/domain/src/$LIST.txt"
    if ! cmp -s "$OUT/$LIST.txt" "$TO"; then
      cp "$OUT/$LIST.txt" "$TO"
      echo "The image's $LIST changed: crates/domain/src/$LIST.txt is new, commit it with the image's change."
    fi
  done
fi
