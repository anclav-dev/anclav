#!/bin/bash
# Bootstraps the self-contained Debian 13 arm64 builder VM state directory:
# downloads and verifies the pinned Debian 13 genericcloud image, prepares
# root.qcow2, generates an ephemeral ed25519 SSH keypair + ssh_config, and
# builds a minimal NoCloud seed.iso (builder user + vsock bridges only).
#
# Usage: image/builder/bootstrap.sh [builder-dir]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
B="${1:-$ROOT/build/builder}"
mkdir -p "$B/run"
chmod 700 "$B" "$B/run"
B="$(cd "$B" && pwd)"

# Pinned Debian 13 (trixie) genericcloud arm64 release and its official SHA-512
# digest from https://cloud.debian.org/images/cloud/trixie/<ver>/SHA512SUMS.
DEBIAN_IMG_VER="20261209-2687"
DEBIAN_IMG_FILE="debian-13-genericcloud-arm64-${DEBIAN_IMG_VER}.qcow2"
DEBIAN_IMG_URL="https://cloud.debian.org/images/cloud/trixie/${DEBIAN_IMG_VER}/${DEBIAN_IMG_FILE}"
DEBIAN_IMG_SHA512="ecb250c842fa90a6053f0c7c6967e114337b49cd293d5cca2bf2ae2944de706b18d7f2f32f7b8ed54fb73357c14609c8dea4314f5a0c79b5cf6835bcf72a4911"
BUILDER_DISK_SIZE="${ANCLAV_BUILDER_DISK_SIZE:-24G}"

CACHE="$B/debian-13-arm64.qcow2"
SEED_DIR=""
cleanup() {
  rm -f "$CACHE.part" "$B/root.qcow2.tmp"
  if [ -n "$SEED_DIR" ]; then
    rm -rf "$SEED_DIR"
  fi
}
trap cleanup EXIT

verify_image() {
  printf '%s  %s\n' "$DEBIAN_IMG_SHA512" "$1" | shasum -a 512 -c - >/dev/null 2>&1
}

if [ ! -f "$CACHE" ] || ! verify_image "$CACHE"; then
  echo "Downloading Debian 13 genericcloud arm64 (${DEBIAN_IMG_VER})..." >&2
  PART="$CACHE.part"
  rm -f "$PART"
  curl -fsSL --proto '=https' --proto-redir '=https' --tlsv1.2 -o "$PART" "$DEBIAN_IMG_URL"
  if ! verify_image "$PART"; then
    rm -f "$PART"
    echo "SHA-512 verification failed for ${DEBIAN_IMG_URL}" >&2
    exit 1
  fi
  mv -f "$PART" "$CACHE"
fi

if [ ! -f "$B/root.qcow2" ]; then
  ROOT_TMP="$B/root.qcow2.tmp"
  rm -f "$ROOT_TMP"
  cp "$CACHE" "$ROOT_TMP"
  if command -v qemu-img >/dev/null 2>&1; then
    qemu-img resize -q "$ROOT_TMP" "$BUILDER_DISK_SIZE"
  else
    echo "Note: qemu-img not found; keeping default root.qcow2 size. Install qemu (brew install qemu) and run 'qemu-img resize \"$B/root.qcow2\" $BUILDER_DISK_SIZE' if builds run out of disk space." >&2
  fi
  mv -f "$ROOT_TMP" "$B/root.qcow2"
  rm -f "$B/known_hosts"
fi

KEY_REGENERATED=0
if [ ! -f "$B/id_builder" ] || [ ! -f "$B/id_builder.pub" ]; then
  rm -f "$B/id_builder" "$B/id_builder.pub"
  ssh-keygen -q -t ed25519 -N '' -C builder -f "$B/id_builder"
  KEY_REGENERATED=1
fi
chmod 600 "$B/id_builder"

cat > "$B/ssh_config" <<EOF
Host builder
  User builder
  HostName builder
  ProxyCommand nc -U "$B/run/ssh.sock"
  IdentityFile "$B/id_builder"
  IdentitiesOnly yes
  UserKnownHostsFile "$B/known_hosts"
  StrictHostKeyChecking accept-new
  ForwardAgent no
  ForwardX11 no
  SendEnv -*
  LogLevel ERROR
EOF

if [ ! -f "$B/seed.iso" ] || [ "$KEY_REGENERATED" -eq 1 ]; then
  SEED_DIR="$(mktemp -d)"
  PUB="$(cat "$B/id_builder.pub")"
  INSTANCE_ID="builder-$(shasum -a 256 "$B/id_builder.pub" | cut -c1-12)"

  cat > "$SEED_DIR/meta-data" <<EOF
instance-id: $INSTANCE_ID
local-hostname: builder
EOF

  cat > "$SEED_DIR/network-config" <<'EOF'
version: 2
ethernets: {}
EOF

  cat > "$SEED_DIR/user-data" <<EOF
#cloud-config
hostname: builder
fqdn: builder
manage_etc_hosts: true
ssh_pwauth: false
disable_root: true
users:
  - name: builder
    shell: /bin/bash
    sudo: ALL=(ALL) NOPASSWD:ALL
    ssh_authorized_keys: ["$PUB"]
EOF

  cat >> "$SEED_DIR/user-data" <<'EOF'
bootcmd:
  - [systemctl, mask, --no-block, systemd-networkd-wait-online.service]
write_files:
  - path: /usr/local/sbin/vsock-bridge.py
    permissions: "0755"
    content: |
      #!/usr/bin/python3
      import asyncio
      import socket
      import sys

      HOST_CID = 2

      async def pipe(reader, writer):
          try:
              while True:
                  data = await reader.read(65536)
                  if not data:
                      break
                  writer.write(data)
                  await writer.drain()
              if writer.can_write_eof():
                  writer.write_eof()
          except Exception:
              try:
                  writer.close()
              except Exception:
                  pass

      async def splice(cr, cw, ur, uw):
          try:
              await asyncio.gather(pipe(cr, uw), pipe(ur, cw))
          finally:
              for w in (cw, uw):
                  try:
                      w.close()
                  except Exception:
                      pass

      async def run_in(vsock_port, tcp_port):
          sock = socket.socket(socket.AF_VSOCK, socket.SOCK_STREAM)
          sock.bind((socket.VMADDR_CID_ANY, vsock_port))
          sock.listen(64)
          sock.setblocking(False)

          async def handle(cr, cw):
              try:
                  ur, uw = await asyncio.open_connection("127.0.0.1", tcp_port)
              except Exception:
                  cw.close()
                  return
              await splice(cr, cw, ur, uw)

          srv = await asyncio.start_server(handle, sock=sock)
          await srv.serve_forever()

      async def run_out(tcp_port, vsock_port):
          async def handle(cr, cw):
              sock = socket.socket(socket.AF_VSOCK, socket.SOCK_STREAM)
              try:
                  sock.setblocking(False)
                  await asyncio.get_running_loop().sock_connect(sock, (HOST_CID, vsock_port))
                  ur, uw = await asyncio.open_connection(sock=sock)
              except Exception:
                  try:
                      sock.close()
                  except Exception:
                      pass
                  cw.close()
                  return
              await splice(cr, cw, ur, uw)

          srv = await asyncio.start_server(handle, "127.0.0.1", tcp_port)
          await srv.serve_forever()

      def main():
          mode = sys.argv[1]
          if mode == "in":
              asyncio.run(run_in(int(sys.argv[2]), int(sys.argv[3])))
          elif mode == "out":
              asyncio.run(run_out(int(sys.argv[2]), int(sys.argv[3])))
          else:
              sys.exit(2)

      if __name__ == "__main__":
          main()
  - path: /etc/systemd/system/vsock-ssh.service
    permissions: "0644"
    content: |
      [Unit]
      Description=vsock SSH bridge
      After=ssh.service

      [Service]
      ExecStartPre=-/sbin/modprobe vmw_vsock_virtio_transport
      ExecStart=/usr/bin/python3 /usr/local/sbin/vsock-bridge.py in 2222 22
      Restart=always
      RestartSec=1

      [Install]
      WantedBy=multi-user.target
  - path: /etc/systemd/system/vsock-proxy.service
    permissions: "0644"
    content: |
      [Unit]
      Description=vsock HTTP proxy bridge

      [Service]
      ExecStartPre=-/sbin/modprobe vmw_vsock_virtio_transport
      ExecStart=/usr/bin/python3 /usr/local/sbin/vsock-bridge.py out 3128 1024
      Restart=always
      RestartSec=1

      [Install]
      WantedBy=multi-user.target
runcmd:
  - [systemctl, daemon-reload]
  - [systemctl, enable, --now, vsock-ssh.service, vsock-proxy.service]
EOF

  rm -f "$B/seed.iso"
  hdiutil makehybrid -quiet -iso -joliet -default-volume-name cidata -o "$B/seed.iso" "$SEED_DIR"
fi

echo "builder ready: $B"
