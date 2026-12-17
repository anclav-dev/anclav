//! What the app runs on a server for a profile's machine (ADR 0019, Phase 4):
//! the installed helper's command line, and what it prints back.

use std::time::Duration;

use crate::profile::ProfileId;
use crate::server_health::parse_boot_id;
use crate::server_part::{DEFAULT_FOLDER, HELPER, PartError, RemoteFolder};

/// What the helper does to a profile's machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MachineCommand {
    /// Its spec (a line of JSON) and then its secrets come on stdin.
    Start,
    /// Starts a non-KVM `DirectHost` workspace daemon (JSON config on stdin, no libkrun).
    StartDirect,
    Stop,
    Status,
    /// Hands the profile's folder there to this install (the person confirmed it).
    Adopt,
    /// Removes the profile's folder there (refused while it runs).
    Forget,
    /// Removes only anclav service files for a `DirectHost` profile (never touches user files).
    ForgetDirect,
    /// Makes its disk from image `image`'s root once, and grows it.
    Disk {
        image: String,
        size_mib: u32,
    },
    /// Initializes `profiles/<id>.crypt` (gocryptfs) with the passphrase on stdin.
    InitCrypt,
    /// Mounts `profiles/<id>.crypt` onto `profiles/<id>` with the passphrase on stdin.
    Unlock,
    /// Unmounts `profiles/<id>` (refused while the machine is running).
    Lock,
}

/// A status read: a few files and the unit's state.
const QUICK_LIMIT: Duration = Duration::from_secs(60);
/// Waits on the machine's unit (systemd gives a stop 90 s) or on gocryptfs.
const UNIT_LIMIT: Duration = Duration::from_secs(3 * 60);
/// Copies the image's root into a new disk and grows it.
const DISK_LIMIT: Duration = Duration::from_secs(15 * 60);
/// Removes a profile's folder, its disk included.
const FORGET_LIMIT: Duration = Duration::from_secs(10 * 60);

impl MachineCommand {
    /// How long the helper may take for this before the app stops waiting for
    /// it: a command that hangs there (a home on a hung NFS server) never holds
    /// a check, a start or a profile's status for good.
    pub const fn limit(&self) -> Duration {
        match self {
            Self::Status | Self::Adopt => QUICK_LIMIT,
            Self::Start | Self::StartDirect | Self::Stop | Self::InitCrypt | Self::Unlock | Self::Lock => {
                UNIT_LIMIT
            }
            Self::Disk { .. } => DISK_LIMIT,
            Self::Forget | Self::ForgetDirect => FORGET_LIMIT,
        }
    }
}

/// The command line (for the user's own shell, which expands `$HOME`) that
/// runs the current version's helper for profile `id`. An image id that is not
/// plain is refused.
pub fn machine_command(
    folder: Option<&RemoteFolder>,
    id: &ProfileId,
    command: &MachineCommand,
) -> Result<String, PartError> {
    let data = match folder {
        Some(f) => f.as_str().to_owned(),
        None => format!("\"$HOME\"/{DEFAULT_FOLDER}"),
    };
    let (verb, rest) = match command {
        MachineCommand::Start => ("start", String::new()),
        MachineCommand::StartDirect => ("start-direct", String::new()),
        MachineCommand::Stop => ("stop", String::new()),
        MachineCommand::Status => ("status", String::new()),
        MachineCommand::Adopt => ("adopt", String::new()),
        MachineCommand::Forget => ("forget", String::new()),
        MachineCommand::ForgetDirect => ("forget-direct", String::new()),
        MachineCommand::Disk { image, size_mib } => {
            if !plain_name(image) {
                return Err(PartError::Name);
            }
            ("disk", format!(" {image} {size_mib}"))
        }
        MachineCommand::InitCrypt => ("init-crypt", String::new()),
        MachineCommand::Unlock => ("unlock", String::new()),
        MachineCommand::Lock => ("lock", String::new()),
    };
    Ok(format!(
        "{data}/current/{HELPER} {verb} {}{rest} --data {data}",
        id.as_str()
    ))
}

/// Which install a command comes from, as one server knows it: 32 lowercase
/// hex characters, derived for that server alone (ADR 0019). The helper keeps it
/// beside each profile's folder it makes and refuses another install's.
#[derive(Clone, PartialEq, Eq)]
pub struct OwnerToken(String);

impl TryFrom<String> for OwnerToken {
    type Error = PartError;
    fn try_from(s: String) -> Result<Self, PartError> {
        let ok = s.len() == OWNER_TOKEN_LEN && crate::hex_util::is_lower_hex(&s);
        ok.then_some(Self(s)).ok_or(PartError::Name)
    }
}

impl OwnerToken {
    /// The token made of the first bytes of `digest` (a keyed hash), in hex.
    pub fn from_digest(digest: &[u8]) -> Self {
        let len = digest.len().min(OWNER_TOKEN_LEN / 2);
        Self(crate::hex_util::hex_encode(&digest[..len]))
    }
}

impl std::fmt::Debug for OwnerToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OwnerToken(***)")
    }
}

const OWNER_TOKEN_LEN: usize = 32;

/// `line` (a [`machine_command`]) run with the install's token in the helper's
/// environment, for `env …` to set: what the helper reads to tell installs apart.
/// `used_before`: this install's own records show it used the profile's folder
/// there, so a folder from before owners may be claimed by a start.
pub fn owned_command(owner: &OwnerToken, used_before: bool, line: &str) -> String {
    let used = if used_before { "ANCLAV_USED_BEFORE=1 " } else { "" };
    format!("ANCLAV_OWNER={} {used}{line}", owner.0)
}

/// A profile's or an image's id as a name on the server (the helper's rule).
fn plain_name(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('-') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// The unit's state as the helper prints it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitState {
    /// Starting, running or stopping: a VMM holds the machine.
    Running,
    Stopped,
    /// It ended with an error (the VMM's log says why).
    Failed,
}

/// State of a profile's optional `gocryptfs` container on the server (ADR 0019).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CryptState {
    /// No `.crypt` directory exists on the server.
    #[default]
    Plain,
    /// `.crypt` exists and the mountpoint is not mounted.
    Locked,
    /// `.crypt` exists and the mountpoint is mounted.
    Unlocked,
}

/// What the helper prints after any machine command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineReport {
    /// The data folder, absolute.
    pub data: RemoteFolder,
    /// The machine's run folder (in the user's tmpfs), absolute.
    pub run: RemoteFolder,
    pub state: UnitState,
    /// Whether the profile's folder is plain, locked, or unlocked.
    pub crypt: CryptState,
    /// The root filesystem's UUID on its disk, once it has one.
    pub root_uuid: Option<String>,
    /// Its disk, once made.
    pub disk: Option<RemoteFolder>,
    /// The VMM's last status as it wrote it (JSON), once it ran.
    pub vm_status: Option<String>,
    /// The end of the VMM's log, lines joined by « | ».
    pub log: Option<String>,
    /// The server kernel's current boot id; absent from older helpers (ADR 0019, Phase 6).
    pub boot_id: Option<String>,
}

impl MachineReport {
    pub fn parse(output: &str) -> Result<Self, PartError> {
        let field = |key: &str| {
            output
                .lines()
                .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
                .map(str::trim)
        };
        let folder = |key: &str| field(key).map(RemoteFolder::try_from).transpose();
        let state = match field("state").ok_or(PartError::Output)? {
            "active" | "activating" | "deactivating" | "reloading" => UnitState::Running,
            "failed" => UnitState::Failed,
            _ => UnitState::Stopped,
        };
        let crypt = match field("crypt") {
            None | Some("plain") => CryptState::Plain,
            Some("locked") => CryptState::Locked,
            Some("unlocked") => CryptState::Unlocked,
            Some(_) => return Err(PartError::Output),
        };
        let root_uuid = field("uuid")
            .filter(|u| u.len() == UUID_LEN && u.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
            .map(str::to_owned);
        Ok(Self {
            data: folder("data")?.ok_or(PartError::Output)?,
            run: folder("run")?.ok_or(PartError::Output)?,
            state,
            crypt,
            root_uuid,
            disk: folder("disk")?,
            vm_status: field("vmstatus").map(str::to_owned),
            log: field("log").map(str::to_owned),
            boot_id: field("boot_id").and_then(parse_boot_id),
        })
    }
}

/// `8-4-4-4-12` hex digits.
const UUID_LEN: usize = 36;

#[cfg(test)]
mod tests {
    use super::*;

    fn id() -> ProfileId {
        ProfileId::try_from("p1").unwrap()
    }

    #[test]
    fn the_helper_is_run_from_the_current_version_with_plain_words_only() {
        let line = machine_command(None, &id(), &MachineCommand::Start).unwrap();
        assert_eq!(
            line,
            "\"$HOME\"/.local/share/anclav/current/anclav-remote start p1 --data \"$HOME\"/.local/share/anclav"
        );
        let folder = RemoteFolder::try_from("/srv/e").unwrap();
        let disk = MachineCommand::Disk {
            image: "debian-13-x".into(),
            size_mib: 8192,
        };
        assert_eq!(
            machine_command(Some(&folder), &id(), &disk).unwrap(),
            "/srv/e/current/anclav-remote disk p1 debian-13-x 8192 --data /srv/e"
        );
        let bad = MachineCommand::Disk {
            image: "a;b".into(),
            size_mib: 1,
        };
        assert!(machine_command(None, &id(), &bad).is_err());
    }

    #[test]
    fn a_command_names_its_install_only_with_a_plain_token() {
        let token = OwnerToken::try_from("0123456789abcdef0123456789abcdef".to_owned()).unwrap();
        assert_eq!(
            owned_command(
                &token,
                false,
                "/srv/e/current/anclav-remote status p1 --data /srv/e"
            ),
            "ANCLAV_OWNER=0123456789abcdef0123456789abcdef /srv/e/current/anclav-remote status p1 --data /srv/e"
        );
        assert_eq!(
            owned_command(&token, true, "x start p1"),
            "ANCLAV_OWNER=0123456789abcdef0123456789abcdef ANCLAV_USED_BEFORE=1 x start p1"
        );
        for bad in [
            "",
            "0123",
            "0123456789ABCDEF0123456789ABCDEF",
            "0123456789abcdef0123456789abcde;",
        ] {
            assert!(OwnerToken::try_from(bad.to_owned()).is_err(), "{bad}");
        }
        assert!(!format!("{token:?}").contains("0123"));
        let made = OwnerToken::from_digest(&[0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef].repeat(4));
        assert_eq!(made, token, "only its first 16 bytes, in hex");
    }

    #[test]
    fn a_report_reads_its_folders_state_and_disk() {
        let r = MachineReport::parse(
            "data=/home/u/.local/share/anclav\nrun=/run/user/1000/anclav/run/p1\nstate=activating\n\
             uuid=0b9c1f3e-1111-2222-3333-444455556666\ndisk=/home/u/.local/share/anclav/profiles/p1/disk.raw\n",
        )
        .unwrap();
        assert_eq!(r.state, UnitState::Running);
        assert_eq!(r.run.as_str(), "/run/user/1000/anclav/run/p1");
        assert_eq!(
            r.root_uuid.as_deref(),
            Some("0b9c1f3e-1111-2222-3333-444455556666")
        );
        let stopped = MachineReport::parse("data=/d\nrun=/r\nstate=inactive\n").unwrap();
        assert_eq!(stopped.state, UnitState::Stopped);
        assert_eq!(stopped.crypt, CryptState::Plain);
        assert_eq!(stopped.disk, None);
        assert!(MachineReport::parse("state=active\n").is_err());
        assert!(MachineReport::parse("data=/d\nrun=/r;rm\nstate=active\n").is_err());
    }

    #[test]
    fn crypt_commands_and_report_states_round_trip() {
        let folder = RemoteFolder::try_from("/srv/e").unwrap();
        assert_eq!(
            machine_command(Some(&folder), &id(), &MachineCommand::InitCrypt).unwrap(),
            "/srv/e/current/anclav-remote init-crypt p1 --data /srv/e"
        );
        assert_eq!(
            machine_command(Some(&folder), &id(), &MachineCommand::Unlock).unwrap(),
            "/srv/e/current/anclav-remote unlock p1 --data /srv/e"
        );
        assert_eq!(
            machine_command(Some(&folder), &id(), &MachineCommand::Lock).unwrap(),
            "/srv/e/current/anclav-remote lock p1 --data /srv/e"
        );
        for (raw, want) in [
            ("plain", CryptState::Plain),
            ("locked", CryptState::Locked),
            ("unlocked", CryptState::Unlocked),
        ] {
            let parsed =
                MachineReport::parse(&format!("data=/d\nrun=/r\nstate=inactive\ncrypt={raw}\n")).unwrap();
            assert_eq!(parsed.crypt, want);
        }
        assert!(MachineReport::parse("data=/d\nrun=/r\nstate=inactive\ncrypt=bogus\n").is_err());
    }

    #[test]
    fn report_boot_id_parses_valid_and_ignores_missing_or_malformed() {
        let uuid = "01234567-89ab-cdef-0123-456789abcdef";
        let with_id =
            MachineReport::parse(&format!("data=/d\nrun=/r\nstate=inactive\nboot_id={uuid}\n")).unwrap();
        assert_eq!(with_id.boot_id.as_deref(), Some(uuid));

        let older = MachineReport::parse("data=/d\nrun=/r\nstate=inactive\n").unwrap();
        assert_eq!(older.boot_id, None);

        for bad in ["", "-bad", "has space", "bad;cmd", &"f".repeat(65)] {
            let parsed =
                MachineReport::parse(&format!("data=/d\nrun=/r\nstate=inactive\nboot_id={bad}\n")).unwrap();
            assert_eq!(parsed.boot_id, None, "must ignore malformed {bad:?}");
        }
    }
}
