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
/// (ADR 0012), so both go, sshd's own motd stays off, and sshd routes logins
/// through `ForceCommand` so `/etc/passwd` keeps standard `/bin/bash`.
pub const SESSION_SHELL: &str = "/usr/lib/guest-agent/session-shell";
pub const SSHD_CONFIG_DIR: &str = "/etc/ssh/sshd_config.d";
pub const SSHD_DIR_MODE: u32 = 0o700;
pub const SSHD_FILE_MODE: u32 = 0o600;
pub const SSHD_LOGIN_FILE: &str = "/etc/ssh/sshd_config.d/60-login.conf";
pub const SSHD_LOGIN_TEXT: &str = "PrintMotd no\nForceCommand /usr/lib/guest-agent/session-shell\n";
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
/// Neutral CLI symlink for computer tools (`vsock:7003`, ADR 0038).
pub const HOST_BUILD_CLI: &str = "/usr/local/bin/host-build";
/// Stdio MCP server symlink for enabled computer tools (`vsock:7003`, ADR 0038).
pub const TOOLS_MCP_CLI: &str = "/usr/local/bin/host-tools-mcp";

/// The folder of today's links ([`OPENERS`], [`HOST_BUILD_CLI`], [`TOOLS_MCP_CLI`]).
pub const LINK_DIR: &str = "/usr/local/bin";
/// The agent's own name: the only one it runs as the agent under (its unit's).
pub const AGENT_NAME: &str = "guest-agent";

/// Whether this binary, started as `argv0` with no role of its own, is the agent.
pub fn starts_agent(argv0: &str) -> bool {
    Path::new(argv0)
        .file_name()
        .is_some_and(|name| name == AGENT_NAME)
}

/// Whether the link at `link` to `target` is ours from an earlier image and not
/// one of today's: a name linked to the forwarder (0.3.7 linked tool names to
/// it) or to an agent's binary. Today's links and anything else stay.
pub fn stale_link(link: &Path, target: &Path) -> bool {
    if OPENERS
        .iter()
        .chain([&HOST_BUILD_CLI, &TOOLS_MCP_CLI])
        .any(|ours| link == Path::new(ours))
    {
        return false;
    }
    let forwarder = Path::new(HOST_BUILD_CLI);
    let to_forwarder =
        target == forwarder || (target.is_relative() && target.file_name() == forwarder.file_name());
    to_forwarder || target.file_name().is_some_and(|name| name == AGENT_NAME)
}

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

/// Whether `at` is a symlink pointing to an agent binary (safe to remove when a
/// feature is disabled without touching a user-owned file or link).
pub fn is_agent_link(at: &AtOpener) -> bool {
    matches!(
        at,
        AtOpener::Link(target) if target.file_name().is_some_and(|name| name == AGENT_NAME)
    )
}

/// Updates the `/` mount line in `/etc/fstab` to `root_line`, preserving any
/// other entries (such as `/proc` mounted with `hidepid=invisible`).
pub fn update_fstab(existing: &str, root_line: &str) -> String {
    let mut out = String::new();
    let mut replaced = false;
    for line in existing.lines() {
        let trimmed = line.trim();
        let is_root = !trimmed.starts_with('#') && trimmed.split_whitespace().nth(1) == Some("/");
        if is_root {
            if !replaced {
                out.push_str(root_line);
                out.push('\n');
                replaced = true;
            }
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !replaced {
        let mut prefixed = String::with_capacity(root_line.len() + 1 + out.len());
        prefixed.push_str(root_line);
        prefixed.push('\n');
        prefixed.push_str(&out);
        return prefixed;
    }
    out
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
        file(SSHD_FILE, sshd, Some(SSHD_FILE_MODE)),
        file(SYSTEMD_FILE, systemd, None),
        file(SUDOERS_FILE, sudo, Some(SUDOERS_MODE)),
    ]
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
