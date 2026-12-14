//! Decisions of the agent that need no system: kept apart so they are tested on any
//! host. Each one looks at the state as it is, not at what the last run changed, so a
//! provisioning that failed halfway is finished by the next one.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anclav_domain::{BROWSER_OPENER, EnvVar};

/// Whether `locale -a` lists `name` (it prints `en_US.utf8` for `en_US.UTF-8`).
pub fn locale_available(name: &str, locale_a: &str) -> bool {
    let normal = |s: &str| s.trim().to_ascii_lowercase().replace("utf-8", "utf8");
    let wanted = normal(name);
    locale_a.lines().any(|l| normal(l) == wanted)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserStep {
    Create,
    RenameUser { from: String },
    RenameGroup { from: String },
}

/// What turns the account with uid/gid 1000 into `wanted`. User and group are checked
/// separately: a rename whose `groupmod` failed is completed next time.
pub fn user_steps(user: Option<&str>, group: Option<&str>, wanted: &str) -> Vec<UserStep> {
    let mut steps = Vec::new();
    match user {
        None => return vec![UserStep::Create],
        Some(old) if old != wanted => steps.push(UserStep::RenameUser { from: old.to_owned() }),
        Some(_) => {}
    }
    if let Some(old) = group.filter(|g| *g != wanted) {
        steps.push(UserStep::RenameGroup { from: old.to_owned() });
    }
    steps
}

/// Whether ids made for one machine (ssh host keys, the disk's GUID) must be made
/// again for `machine_id`. `mark` names the machine-id they were made for; without
/// one (made before marks existed) they belong to the machine-id that was on disk.
pub fn ids_stale(mark: Option<&str>, previous_machine_id: &str, machine_id: &str) -> bool {
    let owner = mark
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .or_else(|| Some(previous_machine_id.trim()).filter(|p| !p.is_empty()));
    owner != Some(machine_id)
}

/// Where the system layer is mounted before the machine's own system starts
/// (`image/rootfs/etc/initramfs-tools/scripts/local-bottom/system-layer`).
pub const SYSTEM_LAYER_DIR: &str = "/run/guest-agent/system";

/// What images before the system layer put on the disk, now the layer's
/// (ADR 0012): removed once the agent runs from the layer. The disk keeps the
/// person's data and the base system only.
pub const OLD_SYSTEM_FILES: [&str; 10] = [
    "/usr/sbin/guest-agent",
    "/etc/systemd/system/guest-agent.service",
    "/etc/systemd/system/multi-user.target.wants/guest-agent.service",
    "/etc/systemd/system/sshd-vsock.socket",
    "/etc/systemd/system/sshd-vsock@.service",
    "/etc/systemd/system/sshd-vsock.service",
    "/etc/systemd/system/sshd-local.socket",
    "/etc/systemd/system/sshd-local@.service",
    "/etc/systemd/system/sockets.target.wants/sshd-vsock.socket",
    "/etc/systemd/system/sockets.target.wants/sshd-local.socket",
];

/// The list of package sources earlier images left beside their own
/// (`image/builder/customize.sh`): mmdebstrap's one line, naming the main
/// source a second time, so apt warned of it on every run.
pub const OLD_SOURCES_LIST: &str = "/etc/apt/sources.list";
const OLD_SOURCES_LIST_TEXT: &str = "deb http://deb.debian.org/debian trixie main\n";
/// The image's own list of sources, which names that one too.
pub const SOURCES: &str = "/etc/apt/sources.list.d/debian.sources";
const SOURCES_TEXT: &str = include_str!("../../../image/rootfs/etc/apt/sources.list.d/debian.sources");

/// Whether the old list goes: only while both files are as the image wrote
/// them. One the person changed, or one theirs alone, stays.
pub fn drop_old_sources_list(old: Option<&str>, ours: Option<&str>) -> bool {
    old == Some(OLD_SOURCES_LIST_TEXT) && ours == Some(SOURCES_TEXT)
}

/// What an ssh login prints before the shell: the machine's «message of the
/// day» (`/etc/motd`) and the kernel line a PAM module builds from
/// `/etc/update-motd.d`. The terminal's own greeting is all a session shows
/// (ADR 0012), so both go, and sshd's own motd stays off.
pub const SSHD_LOGIN_FILE: &str = "/etc/ssh/sshd_config.d/60-login.conf";
pub const SSHD_LOGIN_TEXT: &str = "PrintMotd no\n";
pub const MOTD: &str = "/etc/motd";
const MOTD_TEXT: &str = "\nThe programs included with the Debian GNU/Linux system are free software;\n\
the exact distribution terms for each program are described in the\n\
individual files in /usr/share/doc/*/copyright.\n\
\n\
Debian GNU/Linux comes with ABSOLUTELY NO WARRANTY, to the extent\n\
permitted by applicable law.\n";
pub const UNAME_BANNER: &str = "/etc/update-motd.d/10-uname";
const UNAME_BANNER_TEXT: &str = "#!/bin/sh\nuname -snrvm\n";

/// What of the login banner goes from an existing disk: each file only while it
/// is exactly Debian's own, so one the person wrote or edited stays.
#[derive(Debug, PartialEq, Eq)]
pub struct BannerSteps {
    pub empty_motd: bool,
    pub remove_uname: bool,
}

pub fn banner_steps(motd: Option<&str>, uname: Option<&str>) -> BannerSteps {
    BannerSteps {
        empty_motd: motd == Some(MOTD_TEXT),
        remove_uname: uname == Some(UNAME_BANNER_TEXT),
    }
}

/// The names programs open pages with (ADR 0009): links to the agent, kept
/// pointing at the one that runs. `BROWSER` in every session names the first.
pub const OPENERS: [&str; 2] = [BROWSER_OPENER, "/usr/local/bin/xdg-open"];
/// Neutral CLI symlink for the opt-in host build bridge (`vsock:7003`, ADR 0030).
pub const HOST_BUILD_CLI: &str = "/usr/local/bin/host-build";

/// What stands at an opener's path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtOpener {
    Nothing,
    Link(PathBuf),
    /// A file of its own (the person's script) or something unreadable.
    Other,
}

/// Whether the agent at `exe` puts its link at an opener: nothing is there, or
/// a link to another agent's binary (an earlier image's). The person's own
/// program under that name stays theirs.
pub fn replace_opener(at: &AtOpener, exe: &Path) -> bool {
    match at {
        AtOpener::Nothing => true,
        AtOpener::Link(target) => target != exe && target.file_name() == exe.file_name(),
        AtOpener::Other => false,
    }
}

/// Where every session's variables go. Plain names any Debian machine might have
/// and no comment inside: the files are the same in every profile with the same
/// presets, so nothing in them should point at how they came to be.
const PROFILE_FILE: &str = "/etc/profile.d/environment.sh";
/// sshd takes the first `SetEnv` it reads: a file sorted before this one would win.
const SSHD_FILE: &str = "/etc/ssh/sshd_config.d/50-environment.conf";
const SYSTEMD_FILE: &str = "/etc/environment.d/50-environment.conf";
/// No dot in the name: sudo skips files in sudoers.d whose name has one.
const SUDOERS_FILE: &str = "/etc/sudoers.d/environment";
/// Owner and group may read, nobody may write: what sudo expects of its files.
pub const SUDOERS_MODE: u32 = 0o440;
/// Names earlier versions wrote; removed on every boot.
pub const OLD_SESSION_FILES: [&str; 3] = [
    "/etc/profile.d/no-telemetry.sh",
    "/etc/ssh/sshd_config.d/20-no-telemetry.conf",
    "/etc/environment.d/60-no-telemetry.conf",
];

/// A session file: its place, its content, and a mode when it needs its own.
pub struct SessionFile {
    pub path: &'static str,
    pub content: String,
    pub mode: Option<u32>,
}

/// What each file holds: an `export` per variable for login shells, one `SetEnv`
/// line for sshd (every ssh session, commands included), a line each for systemd's
/// user services, and `env_keep` so `sudo` passes them on. `EnvVar` holds only
/// plain characters, so nothing needs quoting.
pub fn session_files(vars: &[EnvVar]) -> [SessionFile; 4] {
    let (mut profile, mut systemd) = (String::new(), String::new());
    let (mut sshd, mut sudo) = ("SetEnv".to_owned(), "Defaults env_keep += \"".to_owned());
    for (i, v) in vars.iter().enumerate() {
        let _ = writeln!(profile, "export {v}");
        let _ = writeln!(systemd, "{v}");
        let _ = write!(sshd, " {v}");
        let _ = write!(sudo, "{}{}", if i == 0 { "" } else { " " }, v.name());
    }
    sshd.push('\n');
    sudo.push_str("\"\n");
    let file = |path, content, mode| SessionFile { path, content, mode };
    [
        file(PROFILE_FILE, profile, None),
        file(SSHD_FILE, sshd, None),
        file(SYSTEMD_FILE, systemd, None),
        file(SUDOERS_FILE, sudo, Some(SUDOERS_MODE)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_opener_or_an_agents_link_is_replaced() {
        let exe = Path::new("/run/guest-agent/system/guest-agent");
        let link = |to: &str| AtOpener::Link(PathBuf::from(to));
        assert!(replace_opener(&AtOpener::Nothing, exe));
        assert!(replace_opener(&link("/usr/sbin/guest-agent"), exe));
        assert!(!replace_opener(&link("/run/guest-agent/system/guest-agent"), exe));
        assert!(!replace_opener(&link("/usr/bin/firefox"), exe));
        assert!(!replace_opener(&AtOpener::Other, exe));
    }

    #[test]
    fn the_layer_the_initrd_mounts_is_where_the_agent_settles_the_disk_from() {
        let image = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../image");
        let hook = std::fs::read_to_string(
            image.join("rootfs/etc/initramfs-tools/scripts/local-bottom/system-layer"),
        )
        .unwrap();
        assert!(hook.contains(&format!("\nLAYER={SYSTEM_LAYER_DIR}\n")));
        let unit = std::fs::read_to_string(image.join("system/units/guest-agent.service")).unwrap();
        assert!(unit.contains(&format!("\nExecStart={SYSTEM_LAYER_DIR}/guest-agent\n")));
        // Every unit the layer brings was on the disks of earlier images, and goes.
        for unit in std::fs::read_dir(image.join("system/units")).unwrap() {
            let name = unit.unwrap().file_name().to_string_lossy().into_owned();
            let on_disk = format!("/etc/systemd/system/{name}");
            assert!(OLD_SYSTEM_FILES.contains(&on_disk.as_str()), "{on_disk}");
        }
    }

    #[test]
    fn the_old_sources_list_goes_only_while_both_lists_are_the_images() {
        let old = Some(OLD_SOURCES_LIST_TEXT);
        let ours = Some(SOURCES_TEXT);
        assert!(SOURCES_TEXT.contains("URIs: http://deb.debian.org/debian\n"));
        assert!(drop_old_sources_list(old, ours));
        assert!(!drop_old_sources_list(None, ours));
        assert!(!drop_old_sources_list(old, None), "the person's only list stays");
        let edited = format!("{OLD_SOURCES_LIST_TEXT}deb http://deb.debian.org/debian trixie contrib\n");
        assert!(!drop_old_sources_list(Some(&edited), ours));
        let theirs = SOURCES_TEXT.replace("main", "main contrib");
        assert!(!drop_old_sources_list(old, Some(&theirs)));
    }

    #[test]
    fn the_login_banner_goes_only_while_it_is_debians_own() {
        // The sizes of Debian's two files (the machine test reads the real one).
        assert_eq!((MOTD_TEXT.len(), UNAME_BANNER_TEXT.len()), (286, 23));
        let both = banner_steps(Some(MOTD_TEXT), Some(UNAME_BANNER_TEXT));
        assert_eq!(
            both,
            BannerSteps {
                empty_motd: true,
                remove_uname: true
            }
        );
        let none = BannerSteps {
            empty_motd: false,
            remove_uname: false,
        };
        assert_eq!(banner_steps(None, None), none, "nothing there, nothing to do");
        assert_eq!(banner_steps(Some(""), Some("")), none, "already gone");
        let edited = format!("{MOTD_TEXT}Mine.\n");
        assert_eq!(banner_steps(Some(&edited), Some("#!/bin/sh\nuname -a\n")), none);
        for text in [SSHD_LOGIN_FILE, SSHD_LOGIN_TEXT] {
            let lower = text.to_lowercase();
            assert!(!lower.contains("anclav") && !lower.contains("enclave"));
        }
    }

    #[test]
    fn locales_are_found_in_locale_a_spelling() {
        let listed = "C\nC.utf8\nPOSIX\nde_DE.utf8\n";
        assert!(locale_available("de_DE.UTF-8", listed));
        assert!(locale_available("C.UTF-8", listed));
        assert!(!locale_available("en_US.UTF-8", listed));
    }

    #[test]
    fn a_half_done_rename_is_finished() {
        assert_eq!(user_steps(None, None, "dev"), [UserStep::Create]);
        assert_eq!(
            user_steps(Some("old"), Some("old"), "dev"),
            [
                UserStep::RenameUser { from: "old".into() },
                UserStep::RenameGroup { from: "old".into() }
            ]
        );
        // usermod worked, groupmod did not.
        assert_eq!(
            user_steps(Some("dev"), Some("old"), "dev"),
            [UserStep::RenameGroup { from: "old".into() }]
        );
        assert!(user_steps(Some("dev"), Some("dev"), "dev").is_empty());
    }

    #[test]
    fn a_new_machine_id_makes_new_host_ids() {
        let (a, b) = ("a".repeat(32), "b".repeat(32));
        // First provisioning: nothing made yet.
        assert!(ids_stale(None, "", &a));
        assert!(!ids_stale(Some(&a), &a, &a));
        assert!(ids_stale(Some(&a), &a, &b));
        // Interrupted after the machine-id was written: the mark still says `a`.
        assert!(ids_stale(Some(&a), &b, &b));
        // Made before marks existed: they belong to the machine-id on disk.
        assert!(!ids_stale(None, &a, &a));
        assert!(ids_stale(Some(""), &a, &b));
    }

    #[test]
    fn each_place_gets_the_session_variables_in_its_own_form() {
        let vars = [
            EnvVar::new("DISABLE_TELEMETRY", "1").unwrap(),
            EnvVar::new("DO_NOT_TRACK", "1").unwrap(),
        ];
        let [profile, sshd, systemd, sudo] = session_files(&vars);
        assert_eq!(
            profile.content,
            "export DISABLE_TELEMETRY=1\nexport DO_NOT_TRACK=1\n"
        );
        assert_eq!(sshd.content, "SetEnv DISABLE_TELEMETRY=1 DO_NOT_TRACK=1\n");
        assert_eq!(systemd.content, "DISABLE_TELEMETRY=1\nDO_NOT_TRACK=1\n");
        assert_eq!(
            sudo.content,
            "Defaults env_keep += \"DISABLE_TELEMETRY DO_NOT_TRACK\"\n"
        );
        assert_eq!(sudo.mode, Some(SUDOERS_MODE));
        assert!(
            !sudo.path.rsplit('/').next().unwrap().contains('.'),
            "sudo would skip it"
        );
        for f in session_files(&vars) {
            for word in ["anclav", "enclave", "telemetry"] {
                assert!(!f.path.contains(word) && !f.content.contains('#'), "{}", f.path);
            }
        }
    }
}
