//! LF-only POSIX shell scripts piped via `stdin` to `wsl.exe -e /bin/sh -eu -s`.
//!
//! Using `wsl.exe -e /bin/sh -eu -s` with `stdin` invokes `execve` directly inside
//! WSL2 (no login-shell double expansion and no Windows argv quoting of shell code).

/// Shell snippet run inside `anclav-engine` to collect kernel/KVM/FUSE/interop facts.
/// Verifies per-distro interop isolation (`WSL_INTEROP` unset and `/etc/wsl.conf`
/// `[interop] enabled=false`) rather than kernel-global `binfmt_misc`, which stays
/// registered whenever another WSL2 distro (e.g. Ubuntu/Docker) runs on the host.
pub(crate) const PROBE_SCRIPT: &str = concat!(
    "set -eu\n",
    "if grep -q '\\.boot-done' /usr/lib/anclav/wsl-boot.sh 2>/dev/null; then i=0; while [ ! -e /run/anclav/.boot-done ] && [ $i -lt 120 ]; do sleep 0.05; i=$((i+1)); done; fi\n",
    "echo ARCH=$(uname -m)\n",
    "echo KERNEL=$(uname -r)\n",
    "if grep -qE '(^|[[:space:]])vmx([[:space:]]|$)' /proc/cpuinfo 2>/dev/null; then VIRT=intel-vmx; elif grep -qE '(^|[[:space:]])svm([[:space:]]|$)' /proc/cpuinfo 2>/dev/null; then VIRT=amd-svm; else VIRT=none; fi\n",
    "echo CPU_VIRT=$VIRT\n",
    "j=0; while [ ! -r /dev/kvm -o ! -w /dev/kvm ] && [ $j -lt 20 ]; do sleep 0.05; j=$((j+1)); done\n",
    "if [ -r /dev/kvm ] && [ -w /dev/kvm ]; then echo KVM=rw; elif [ -e /dev/kvm ]; then echo KVM=no-perm; else echo KVM=missing; fi\n",
    "if [ -r /dev/fuse ] && [ -w /dev/fuse ]; then echo FUSE=rw; else echo FUSE=missing; fi\n",
    "if [ -z \"${WSL_INTEROP:-}\" ]; then echo INTEROP_ENV=unset; else echo INTEROP_ENV=set; fi\n",
    "echo VERSION=$(cat /usr/lib/anclav/ENGINE_VERSION 2>/dev/null || echo unknown)\n",
    "echo BUNDLE_SHA=$(cat /usr/lib/anclav/.bundle_sha256 2>/dev/null || echo none)\n",
    "echo WSL_CONF_BEGIN; cat /etc/wsl.conf 2>/dev/null || true; echo; echo WSL_CONF_END\n"
);

/// Temp directory prefix used by [`SYNC_ENGINE_SCRIPT`] (also matched by
/// `lifecycle::command_timeout` to grant a `120s` extraction budget).
pub(crate) const SYNC_TEMP_PREFIX: &str = "/usr/lib/.anclav-sync";

/// Shell snippet run as `root` inside `anclav-engine` to atomically replace
/// `/usr/lib/anclav/*` from the bundled `tar.gz` (`$1`) and stamp `.bundle_sha256`
/// (`$2`), without touching `/home/anclav` or risking `ETXTBSY` on running VMs.
pub(crate) const SYNC_ENGINE_SCRIPT: &str = concat!(
    "set -eu\n",
    "umask 022\n",
    "PATH=/usr/sbin:/usr/bin:/sbin:/bin\n",
    "export PATH\n",
    "TMP=$(mktemp -d /usr/lib/.anclav-sync.XXXXXX)\n",
    "case \"$TMP\" in /usr/lib/.anclav-sync.??????) ;; *) echo \"unexpected tmp: $TMP\" >&2; exit 99 ;; esac\n",
    "trap 'rm -rf \"$TMP\"' EXIT\n",
    "trap 'rm -rf \"$TMP\"; exit 130' HUP INT TERM\n",
    "TAR_HIT=$(tar --force-local -tzf \"$1\" | grep -m1 -E '^(\\./)?usr/lib/anclav/anclav-daemon$' || true)\n",
    "case \"$TAR_HIT\" in\n",
    "  ./usr/lib/anclav/anclav-daemon) MEMBER=./usr/lib/anclav ;;\n",
    "  usr/lib/anclav/anclav-daemon) MEMBER=usr/lib/anclav ;;\n",
    "  *) echo \"missing anclav-daemon in tarball\" >&2; exit 1 ;;\n",
    "esac\n",
    "tar --force-local -xzf \"$1\" -C \"$TMP\" --no-same-owner \"$MEMBER\"\n",
    "for req in anclav-daemon anclav anclav-vmm; do\n",
    "  p=\"$TMP/usr/lib/anclav/$req\"\n",
    "  if [ -L \"$p\" ] || [ ! -f \"$p\" ] || [ ! -x \"$p\" ]; then\n",
    "    echo \"invalid executable: $req\" >&2\n",
    "    exit 1\n",
    "  fi\n",
    "done\n",
    "p=\"$TMP/usr/lib/anclav/libkrun.so.1\"\n",
    "if [ -L \"$p\" ] || [ ! -f \"$p\" ]; then\n",
    "  echo \"invalid library: libkrun.so.1\" >&2\n",
    "  exit 1\n",
    "fi\n",
    "chown -Rh 0:0 \"$TMP/usr/lib/anclav\"\n",
    "mkdir -p /usr/lib/anclav\n",
    "for f in \"$TMP/usr/lib/anclav/\"*; do\n",
    "  [ -e \"$f\" ] || [ -L \"$f\" ] || continue\n",
    "  mv -fT -- \"$f\" \"/usr/lib/anclav/${f##*/}\"\n",
    "done\n",
    "ln -sf ../lib/anclav/anclav /usr/bin/anclav\n",
    "/sbin/ldconfig\n",
    "printf '%s\\n' \"$2\" > \"$TMP/.bundle_sha256.tmp\"\n",
    "chmod 0644 \"$TMP/.bundle_sha256.tmp\"\n",
    "chown 0:0 \"$TMP/.bundle_sha256.tmp\"\n",
    "mv -f \"$TMP/.bundle_sha256.tmp\" /usr/lib/anclav/.bundle_sha256\n"
);

/// Lightweight root script that atomically writes `/usr/lib/anclav/.bundle_sha256`
/// (`$1`) right after a fresh `wsl --import`, avoiding a redundant tarball extraction.
pub(crate) const STAMP_BUNDLE_SHA_SCRIPT: &str = concat!(
    "set -eu\n",
    "umask 022\n",
    "PATH=/usr/sbin:/usr/bin:/sbin:/bin\n",
    "export PATH\n",
    "mkdir -p /usr/lib/anclav\n",
    "TMP=$(mktemp /usr/lib/anclav/.bundle_sha256.XXXXXX)\n",
    "case \"$TMP\" in /usr/lib/anclav/.bundle_sha256.??????) ;; *) echo \"unexpected tmp: $TMP\" >&2; exit 99 ;; esac\n",
    "trap 'rm -f \"$TMP\"' EXIT\n",
    "trap 'rm -f \"$TMP\"; exit 130' HUP INT TERM\n",
    "printf '%s\\n' \"$1\" > \"$TMP\"\n",
    "chmod 0644 \"$TMP\"\n",
    "chown 0:0 \"$TMP\"\n",
    "mv -f \"$TMP\" /usr/lib/anclav/.bundle_sha256\n"
);

/// Repairs `/dev/kvm` permissions when another WSL2 distro (e.g. Ubuntu/Docker)
/// with a different `kvm` GID overwrote the shared devtmpfs node to `0660`.
pub(crate) const REPAIR_KVM_PERMS_SCRIPT: &str =
    "set -eu\nif [ -c /dev/kvm ] && [ ! -L /dev/kvm ]; then chmod 0666 /dev/kvm; fi\n";
