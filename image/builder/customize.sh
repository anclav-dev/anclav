# Runs inside the image chroot at the end of mmdebstrap.
set -euxo pipefail
BASE_FS_UUID=00000000-0000-4000-8000-000000000001

groupadd -r proc 2>/dev/null || true
printf 'UUID=%s / ext4 errors=remount-ro,discard 0 1\nproc /proc proc defaults,hidepid=invisible,gid=proc 0 0\n' "$BASE_FS_UUID" > /etc/fstab
for unit in dbus.service systemd-logind.service systemd-networkd.service systemd-udevd.service; do
  mkdir -p "/etc/systemd/system/${unit}.d"
  printf '[Service]\nSupplementaryGroups=proc\n' > "/etc/systemd/system/${unit}.d/10-proc.conf"
done
echo debian > /etc/hostname
printf '127.0.0.1\tlocalhost\n127.0.1.1\tdebian\n' > /etc/hosts
echo 'LANG=C.UTF-8' > /etc/locale.conf
ln -sfn ../locale.conf /etc/default/locale
# The guest agent writes the resolver with the network; the builder's must not stay,
# nor mmdebstrap's apt proxy (the guest reaches mirrors through its own network).
rm -f /etc/resolv.conf /etc/apt/apt.conf.d/99mmdebstrap
# One list of package sources, the overlay's (etc/apt/sources.list.d/debian.sources,
# with updates and security); mmdebstrap's one line would name the main one twice.
rm -f /etc/apt/sources.list
# Static eth0 from /etc/systemd/network (written by the guest agent).
systemctl enable systemd-networkd.service

# The host's ssh client must not hand its locale to the guest.
sed -i 's/^AcceptEnv/#AcceptEnv/' /etc/ssh/sshd_config
mkdir -p /etc/ssh/sshd_config.d
chmod 700 /etc/ssh/sshd_config.d
chmod 600 /etc/ssh/sshd_config.d/* 2>/dev/null || true
# No listener on the network: vsock port 22 is relayed to sshd on loopback, run per
# connection, so a session's SSH_CLIENT names a local client rather than
# «UNKNOWN 65535» (sshd's words for a peer without an IP address).
systemctl disable ssh.service ssh.socket 2>/dev/null || true
systemctl mask ssh.service ssh.socket
# (The relay's units are the system layer's, image/system/units.)
rm -f /etc/ssh/ssh_host_*
# An ssh session shows no Debian banner (the host draws its own greeting): no message
# of the day, no kernel line from update-motd. The agent does the same on a disk made
# before, while the files are still Debian's own (it also turns sshd's motd off).
: > /etc/motd
rm -f /etc/update-motd.d/10-uname

# The guest agent and its units come from the system layer on every boot, not
# from the disk (ADR 0012); an image built before had them here.
rm -f /usr/sbin/guest-agent /usr/local/bin/x-www-browser /usr/local/bin/xdg-open \
  /etc/systemd/system/guest-agent.service /etc/systemd/system/sshd-vsock.socket \
  /etc/systemd/system/sshd-vsock@.service /etc/systemd/system/sshd-vsock.service \
  /etc/systemd/system/sshd-local.socket /etc/systemd/system/sshd-local@.service \
  /etc/systemd/system/multi-user.target.wants/guest-agent.service \
  /etc/systemd/system/sockets.target.wants/sshd-vsock.socket \
  /etc/systemd/system/sockets.target.wants/sshd-local.socket
# Mask timers, consoles, binfmt, and Debian 13's tmp.mount (which puts /tmp on
# tmpfs up to 50% of guest RAM): keeping /tmp on ext4 with online discard avoids
# eating guest RAM while leaving /dev/shm untouched for browser IPC.
systemctl mask apt-daily.timer apt-daily-upgrade.timer man-db.timer dpkg-db-backup.timer \
  e2scrub_all.timer e2scrub_reap.service systemd-networkd-wait-online.service \
  getty@tty1.service serial-getty@hvc0.service console-getty.service \
  keyboard-setup.service console-setup.service systemd-pcrmachine.service \
  systemd-binfmt.service proc-sys-fs-binfmt_misc.automount proc-sys-fs-binfmt_misc.mount \
  tmp.mount 2>/dev/null || true

# The kernel comes from the host; never let apt replace it under a running image.
apt-mark hold "linux-image-cloud-$(dpkg --print-architecture)" "linux-image-$(ls /lib/modules | sort -V | tail -1)"
update-initramfs -u -k all
# Only the image's initrd lays the system layer in; the disk keeps nothing of it.
rm -f /etc/initramfs-tools/scripts/local-bottom/system-layer
# Remove world-readable kernel build configs and symbol maps after initramfs.
# On amd64, build-kernel-amd64.sh still reads Debian's stock /boot/config-* as
# its base config and removes /boot/config-* and /boot/System.map-* itself
# (and build-system.sh enforces their removal on every architecture).
rm -f /boot/System.map-*
if [ "$(dpkg --print-architecture)" != "amd64" ]; then
  rm -f /boot/config-*
fi

# Every profile gets its own machine-id on first boot.
: > /etc/machine-id
rm -f /var/lib/dbus/machine-id
apt-get clean
rm -rf /var/lib/apt/lists/* /var/cache/apt/*.bin /var/log/*.log /var/log/apt/* /tmp/* /root/.bash_history
