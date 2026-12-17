//! Turning swap off on a server (ADR 0019): with swap on, the memory of the
//! machines there, keys included, may be written to the server's disk. The
//! app turns it off now (`swapoff -a`) and after restarts: swap lines of
//! `/etc/fstab` are commented out (a dated copy of the file is kept first),
//! and swap units, swap files and zram swap set up by systemd are stopped and
//! masked. It needs root: the login user is root, or may use `sudo` without a
//! password; otherwise nothing is changed and the person runs it themselves.

/// What [`swap_off_command`] ends with when it may not act as root.
pub const SWAP_OFF_NEEDS_ROOT: i32 = 10;

/// Comments out every swap line of the `fstab` it reads (lines that are not
/// comments and whose third field is `swap`), printing the rest as it is.
pub const FSTAB_SWAP_OFF_AWK: &str = r##"{ if ($1 !~ /^#/ && $3 == "swap") print "#" $0; else print }"##;

/// The login user's command: it runs [`swap_off_script`] (its `stdin`) as
/// root, or through `sudo -n`, or ends with [`SWAP_OFF_NEEDS_ROOT`]. It has no
/// single quote inside, so it runs as `sh -c '…'` whatever the login shell is.
pub fn swap_off_command() -> &'static str {
    concat!(
        "sh -c '",
        "if [ \"$(id -u)\" -eq 0 ]; then exec sh -s; ",
        "elif command -v sudo >/dev/null 2>&1 && sudo -n true 2>/dev/null; then exec sudo -n sh -s; ",
        "else exit 10; fi'"
    )
}

/// What the script ends with when what is in swap would not fit in memory: it
/// prints `in_swap_kib=<n> free_kib=<m>` and changes nothing.
pub const SWAP_OFF_NO_ROOM: i32 = 14;

/// Memory kept free beyond what comes back from swap (KiB), so the server does
/// not start killing programs the moment swap is off.
const ROOM_MARGIN_KIB: u64 = 128 * 1024;

/// `rewrite_fstab <file>`: comments out its swap lines without ever leaving a
/// half-written file: the new one is made beside it, checked (not empty, as
/// many lines, one byte more per line commented out), given the old one's
/// owner, mode and `SELinux` label, synced,
/// then moved over it in one step. A dated copy is kept first. The real file
/// behind a link is the one changed.
pub fn rewrite_fstab_sh() -> String {
    format!(
        r#"rewrite_fstab() {{
  target=$(readlink -f "$1" 2>/dev/null || printf '%s' "$1")
  dir=$(dirname "$target")
  awk '$1 !~ /^#/ && $3 == "swap" {{ found = 1 }} END {{ exit !found }}' "$target" || return 0
  cp -p "$target" "$target.before-swap-off-$(date +%Y%m%d%H%M%S)" || {{ echo "could not keep a copy of $target" >&2; return 12; }}
  new="$dir/.fstab-swap-off.$$"
  # A copy first, then written over: its owner and mode stay the target's.
  cp -p "$target" "$new" || {{ rm -f "$new"; return 12; }}
  awk '{FSTAB_SWAP_OFF_AWK}' "$target" > "$new" || {{ rm -f "$new"; return 12; }}
  # As many lines, and one byte more («#») for each line commented out.
  added=$(awk '$1 !~ /^#/ && $3 == "swap"' "$target" | wc -l)
  if [ ! -s "$new" ] || [ "$(awk 'END {{ print NR }}' "$new")" -ne "$(awk 'END {{ print NR }}' "$target")" ] \
    || [ "$(wc -c < "$new")" -ne $(( $(wc -c < "$target") + added )) ]; then
    rm -f "$new"; echo "the new $target did not come out whole; it was left as it was" >&2; return 12
  fi
  if command -v chcon >/dev/null 2>&1; then chcon --reference="$target" "$new" 2>/dev/null || true; fi
  sync
  mv -f "$new" "$target" || {{ rm -f "$new"; return 12; }}
}}"#
    )
}

/// The POSIX `sh` script that turns swap off as root, now and after restarts.
/// First it checks that what is in swap fits in memory ([`SWAP_OFF_NO_ROOM`]).
/// Swap files listed before are written down, then (once off, and only when
/// they carry the swap signature) overwritten with zeros and removed; a run
/// cut short leaves the list for the next one to finish. A swap
/// partition is listed on stdout as `partition=<device>` (its old contents stay
/// on the disk: the person is told, nothing wipes a partition). Ends with 0
/// once `/proc/swaps` lists nothing, else with a reason on `stderr`.
pub fn swap_off_script() -> String {
    format!(
        r#"set -u
{rewrite}
{wipe}
stamp=$(date +%Y%m%d%H%M%S)
avail=$(awk '/^MemAvailable:/ {{ print $2 }}' /proc/meminfo)
# A kernel without MemAvailable: the free memory alone, never more.
[ -n "$avail" ] || avail=$(awk '/^MemFree:/ {{ print $2 }}' /proc/meminfo)
avail=${{avail:-0}}
total=$(awk '/^SwapTotal:/ {{ print $2 }}' /proc/meminfo)
free=$(awk '/^SwapFree:/ {{ print $2 }}' /proc/meminfo)
in_swap=$(( ${{total:-0}} - ${{free:-0}} ))
if [ "$in_swap" -gt 0 ] && [ $(( in_swap + {ROOM_MARGIN_KIB} )) -gt "$avail" ]; then
  echo "in_swap_kib=$in_swap free_kib=$avail"
  exit 14
fi
files=$(awk 'NR > 1 && $2 == "file" {{ print $1 }}' /proc/swaps 2>/dev/null)
# The swap files to wipe are written down first: a run cut short (too slow
# on a big file) leaves the list, and the next run finishes it.
if [ -n "$files" ]; then
  set -f
  for f in $files; do printf '%s\n' "$f"; done >> {WIPE_LIST}
  set +f
fi
parts=$(awk 'NR > 1 && $2 == "partition" && $1 !~ /zram/ {{ print $1 }}' /proc/swaps 2>/dev/null)
swapoff -a || {{ echo "swapoff -a failed" >&2; exit 11; }}
if [ -f /etc/fstab ]; then rewrite_fstab /etc/fstab || exit 12; fi
if command -v systemctl >/dev/null 2>&1 && [ -d /run/systemd/system ]; then
  systemctl daemon-reload >/dev/null 2>&1 || true
  for unit in $(systemctl list-units --type=swap --all --plain --no-legend 2>/dev/null | awk '{{ for (i = 1; i <= NF; i++) if ($i ~ /\.swap$/) {{ print $i; break }} }}')       $(systemctl list-units 'systemd-zram-setup@*' --all --plain --no-legend 2>/dev/null | awk '{{ for (i = 1; i <= NF; i++) if ($i ~ /\.service$/) {{ print $i; break }} }}')       zramswap.service zram-config.service dphys-swapfile.service; do
    if systemctl cat "$unit" >/dev/null 2>&1; then
      systemctl disable --now "$unit" >/dev/null 2>&1 || true
      systemctl mask "$unit" >/dev/null 2>&1 || true
    fi
  done
  if [ -e /usr/lib/systemd/system-generators/zram-generator ] || [ -e /lib/systemd/system-generators/zram-generator ]; then
    if [ -e /etc/systemd/zram-generator.conf ]; then
      cp -p /etc/systemd/zram-generator.conf "/etc/systemd/zram-generator.conf.before-swap-off-$stamp" || exit 12
    fi
    : > /etc/systemd/zram-generator.conf
    for drop in /etc/systemd/zram-generator.conf.d/*.conf /usr/lib/systemd/zram-generator.conf.d/*.conf; do
      [ -e "$drop" ] || continue
      mkdir -p /etc/systemd/zram-generator.conf.d
      over="/etc/systemd/zram-generator.conf.d/$(basename "$drop")"
      if [ -s "$over" ]; then cp -p "$over" "$over.before-swap-off-$stamp" || exit 12; fi
      : > "$over"
    done
  fi
fi
swapoff -a 2>/dev/null || true
if [ -r /proc/swaps ] && [ "$(wc -l < /proc/swaps)" -gt 1 ]; then
  echo "swap is still on" >&2
  exit 13
fi
wipe_listed {WIPE_LIST}
for p in $parts; do echo "partition=$p"; done
"#,
        rewrite = rewrite_fstab_sh(),
        wipe = wipe_listed_sh(),
    )
}

/// `wipe_listed <list>`: the swap files the list names, one per line, each
/// overwritten with one pass of zeros and removed when it carries the swap
/// signature (`SWAPSPACE2` at the end of its first page); any other file is
/// kept and named (`kept=<file>`). The list goes once done.
pub fn wipe_listed_sh() -> String {
    r#"wipe_listed() {
  [ -f "$1" ] || return 0
  page=$(getconf PAGESIZE 2>/dev/null || echo 4096)
  set -f
  while IFS= read -r f; do
    [ -f "$f" ] || continue
    if [ "$(dd if="$f" bs=1 skip=$(( page - 10 )) count=10 2>/dev/null)" != "SWAPSPACE2" ]; then
      echo "kept=$f"
      continue
    fi
    if command -v shred >/dev/null 2>&1; then shred -n 0 -z "$f" 2>/dev/null
    else dd if=/dev/zero of="$f" bs=1M count=$(( $(wc -c < "$f") / 1048576 + 1 )) conv=notrunc 2>/dev/null; fi
    rm -f "$f"
  done < "$1"
  set +f
  rm -f "$1"
}"#
    .to_owned()
}

/// Where the swap-off script writes down the swap files it is to wipe.
pub(crate) const WIPE_LIST: &str = "/var/lib/swap-off.wipe";

/// What a finished swap-off printed: the swap partitions whose old contents
/// stay on the disk, or (when it ended with [`SWAP_OFF_NO_ROOM`]) how much was
/// in swap and how much memory was free, in KiB.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SwapOffSaid {
    pub partitions: Vec<String>,
    pub in_swap_kib: Option<u64>,
    pub free_kib: Option<u64>,
}

impl SwapOffSaid {
    pub fn read(stdout: &str) -> Self {
        let mut said = Self::default();
        for word in stdout.split_whitespace() {
            if let Some(device) = word.strip_prefix("partition=") {
                said.partitions.push(device.to_owned());
            } else if let Some(n) = word.strip_prefix("in_swap_kib=") {
                said.in_swap_kib = n.parse().ok();
            } else if let Some(n) = word.strip_prefix("free_kib=") {
                said.free_kib = n.parse().ok();
            }
        }
        said
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::process::{Command, Stdio};

    use super::*;

    fn run(program: &str, args: &[&str], input: &str) -> std::process::Output {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        child.wait_with_output().unwrap()
    }

    #[test]
    fn only_swap_lines_of_fstab_are_commented_out() {
        let fstab = "# <file system> <mount point> <type>\n\
                     UUID=abc / ext4 defaults 0 1\n\
                     /swapfile none swap sw 0 0\n\
                     /dev/sda2\tnone\tswap\tsw\t0\t0\n\
                     # /old none swap sw 0 0\n\
                     tmpfs /tmp tmpfs defaults 0 0\n\
                     /data/swap /mnt/swap ext4 defaults 0 2\n";
        let out = run("awk", &[FSTAB_SWAP_OFF_AWK], fstab);
        assert!(out.status.success());
        let text = String::from_utf8(out.stdout).unwrap();
        assert_eq!(
            text,
            "# <file system> <mount point> <type>\n\
             UUID=abc / ext4 defaults 0 1\n\
             #/swapfile none swap sw 0 0\n\
             #/dev/sda2\tnone\tswap\tsw\t0\t0\n\
             # /old none swap sw 0 0\n\
             tmpfs /tmp tmpfs defaults 0 0\n\
             /data/swap /mnt/swap ext4 defaults 0 2\n"
        );
    }

    #[test]
    fn the_command_runs_the_script_as_root_or_says_it_cannot() {
        let command = swap_off_command();
        assert_eq!(command.matches('\'').count(), 2, "one quoted argument");
        assert!(command.contains("sudo -n sh -s") && command.contains("exit 10"));
        assert_eq!(SWAP_OFF_NEEDS_ROOT, 10);
        let script = swap_off_script();
        assert!(script.contains(&rewrite_fstab_sh()) && script.contains("MemAvailable"));
        let syntax = run("sh", &["-n"], &script);
        assert!(
            syntax.status.success(),
            "{}",
            String::from_utf8_lossy(&syntax.stderr)
        );
        let syntax = run(
            "sh",
            &[
                "-n",
                "-c",
                command.trim_start_matches("sh -c '").trim_end_matches('\''),
            ],
            "",
        );
        assert!(syntax.status.success());
    }

    fn rewrite(dir: &std::path::Path, file: &str) -> std::process::Output {
        run(
            "sh",
            &[
                "-c",
                &format!("{}\nrewrite_fstab \"$1\"\n", rewrite_fstab_sh()),
                "sh",
                &dir.join(file).to_string_lossy(),
            ],
            "",
        )
    }

    #[test]
    fn fstab_is_replaced_whole_with_a_dated_copy_kept_and_a_link_followed() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let fstab = dir.path().join("fstab");
        std::fs::write(&fstab, "UUID=a / ext4 defaults 0 1\n/swapfile none swap sw 0 0\n").unwrap();
        std::fs::set_permissions(&fstab, std::fs::Permissions::from_mode(0o640)).unwrap();
        let out = rewrite(dir.path(), "fstab");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(
            std::fs::read_to_string(&fstab).unwrap(),
            "UUID=a / ext4 defaults 0 1\n#/swapfile none swap sw 0 0\n"
        );
        assert_eq!(
            std::fs::metadata(&fstab).unwrap().permissions().mode() & 0o777,
            0o640,
            "mode kept"
        );
        let names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            names.iter().any(|n| n.starts_with("fstab.before-swap-off-")),
            "{names:?}"
        );
        assert!(
            !names.iter().any(|n| n.starts_with(".fstab-swap-off")),
            "no temp file left: {names:?}"
        );

        // Nothing to change: nothing is copied or written.
        let quiet = tempfile::tempdir().unwrap();
        std::fs::write(quiet.path().join("fstab"), "UUID=a / ext4 defaults 0 1\n").unwrap();
        assert!(rewrite(quiet.path(), "fstab").status.success());
        assert_eq!(std::fs::read_dir(quiet.path()).unwrap().count(), 1);

        // A link: the file behind it is changed, the link stays.
        let linked = tempfile::tempdir().unwrap();
        std::fs::write(linked.path().join("real"), "/swap none swap sw 0 0\n").unwrap();
        std::os::unix::fs::symlink(linked.path().join("real"), linked.path().join("fstab")).unwrap();
        assert!(rewrite(linked.path(), "fstab").status.success());
        assert!(
            std::fs::symlink_metadata(linked.path().join("fstab"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            std::fs::read_to_string(linked.path().join("real")).unwrap(),
            "#/swap none swap sw 0 0\n"
        );
    }

    #[test]
    fn only_listed_swap_files_are_wiped_and_the_list_goes() {
        let dir = tempfile::tempdir().unwrap();
        let page: usize = String::from_utf8(run("getconf", &["PAGESIZE"], "").stdout)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let mut swap = vec![0xAA_u8; page * 2];
        swap[page - 10..page].copy_from_slice(b"SWAPSPACE2");
        let (swapfile, other) = (dir.path().join("swap file*"), dir.path().join("notes"));
        std::fs::write(&swapfile, &swap).unwrap();
        std::fs::write(&other, b"not swap").unwrap();
        let list = dir.path().join("wipe.list");
        std::fs::write(
            &list,
            format!("{}\n{}\n/nowhere\n", swapfile.display(), other.display()),
        )
        .unwrap();
        let out = run(
            "sh",
            &[
                "-c",
                &format!("{}\nwipe_listed \"$1\"\n", wipe_listed_sh()),
                "sh",
                &list.to_string_lossy(),
            ],
            "",
        );
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert!(!swapfile.exists(), "the swap file is wiped and gone");
        assert_eq!(
            std::fs::read(&other).unwrap(),
            b"not swap",
            "anything else is left"
        );
        assert!(String::from_utf8_lossy(&out.stdout).contains("kept="));
        assert!(!list.exists(), "the list goes once done");
    }

    #[test]
    fn what_the_script_said_is_read() {
        let said = SwapOffSaid::read("partition=/dev/sda2\npartition=/dev/vdb1\n");
        assert_eq!(said.partitions, ["/dev/sda2", "/dev/vdb1"]);
        let full = SwapOffSaid::read("in_swap_kib=900000 free_kib=400000\n");
        assert_eq!((full.in_swap_kib, full.free_kib), (Some(900_000), Some(400_000)));
        assert_eq!(SWAP_OFF_NO_ROOM, 14);
    }

    #[test]
    fn empty_swap_files_never_creates_wipe_list() {
        let script = swap_off_script();
        assert!(script.contains("if [ -n \"$files\" ]; then"));
        let dir = tempfile::tempdir().unwrap();
        let list = dir.path().join("swap-off.wipe");
        let snippet = "files=\"\"\nif [ -n \"$files\" ]; then\n  set -f\n  for f in $files; do printf '%s\\n' \"$f\"; done >> \"$1\"\n  set +f\nfi\n";
        let out = run("sh", &["-c", snippet, "sh", &list.to_string_lossy()], "");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert!(
            !list.exists(),
            "no empty wipe list created when no swap files exist"
        );
    }
}
