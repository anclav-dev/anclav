//! Human-facing names of the isolated device identity: host name, user, time zone and locale.
//! Reading them checks the syntax only (a stored profile always loads); a time
//! zone and a locale must also be ones the guest image has (`image_lists`)
//! before a device with them is accepted.

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum NameError {
    #[error("host name must be 1–63 lowercase letters, digits or '-', not starting or ending with '-'")]
    Hostname,
    #[error("user name must start with a letter and use 1–32 lowercase letters, digits, '-' or '_'")]
    UserName,
    #[error("'{0}' is a system account and cannot be the profile user")]
    ReservedUser(String),
    #[error("time zone must be an IANA name such as Europe/Berlin or UTC")]
    Timezone,
    #[error("locale must look like en_US.UTF-8")]
    Locale,
}

macro_rules! string_newtype {
    ($name:ident, $check:path) => {
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = NameError;
            fn try_from(s: String) -> Result<Self, NameError> {
                $check(&s)?;
                Ok(Self(s))
            }
        }

        impl TryFrom<&str> for $name {
            type Error = NameError;
            fn try_from(s: &str) -> Result<Self, NameError> {
                Self::try_from(s.to_owned())
            }
        }

        impl From<$name> for String {
            fn from(v: $name) -> Self {
                v.0
            }
        }
    };
}

string_newtype!(Hostname, check_hostname);
string_newtype!(Timezone, check_timezone);
string_newtype!(Locale, check_locale);

/// The profile's user. A typed or drawn name follows the guest's rules
/// (`TryFrom`: no system account, as the machine makes it with `useradd`). A
/// Direct VPS profile runs as the server's login user, which may be `root`
/// ([`UserName::direct_host_login`], ADR 0032 §6), so a stored `root` loads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "StoredUser", into = "String")]
pub struct UserName(String);

/// A user name as kept in a profile (see [`UserName`]).
#[derive(Deserialize)]
#[serde(transparent)]
struct StoredUser(String);

const ROOT_USER: &str = "root";

impl UserName {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The login user of a Direct VPS server: the guest's rules, but `root` too.
    pub fn direct_host_login(s: &str) -> Result<Self, NameError> {
        if s == ROOT_USER {
            Ok(Self(ROOT_USER.to_owned()))
        } else {
            Self::try_from(s)
        }
    }

    pub fn is_root(&self) -> bool {
        self.0 == ROOT_USER
    }

    /// The user's home folder: `/root` for root, else `/home/<user>`.
    pub fn home(&self) -> String {
        home_dir(&self.0)
    }
}

/// The home folder of Linux user `user`: `/root` for root, else `/home/<user>`.
pub fn home_dir(user: &str) -> String {
    if user == ROOT_USER {
        "/root".to_owned()
    } else {
        format!("/home/{user}")
    }
}

impl TryFrom<StoredUser> for UserName {
    type Error = NameError;
    fn try_from(s: StoredUser) -> Result<Self, NameError> {
        Self::direct_host_login(&s.0)
    }
}

impl TryFrom<String> for UserName {
    type Error = NameError;
    fn try_from(s: String) -> Result<Self, NameError> {
        check_user(&s)?;
        Ok(Self(s))
    }
}

impl TryFrom<&str> for UserName {
    type Error = NameError;
    fn try_from(s: &str) -> Result<Self, NameError> {
        Self::try_from(s.to_owned())
    }
}

impl From<UserName> for String {
    fn from(v: UserName) -> Self {
        v.0
    }
}

const HOSTNAME_MAX: usize = 63;
const USER_MAX: usize = 32;
/// Users and groups Debian creates itself (base system, systemd, openssh, sudo);
/// the profile user must not collide with them, or `useradd -U` fails in the guest.
const RESERVED_NAMES: [&str; 47] = [
    "root",
    "daemon",
    "bin",
    "sys",
    "sync",
    "games",
    "man",
    "lp",
    "mail",
    "news",
    "uucp",
    "proxy",
    "www-data",
    "backup",
    "list",
    "irc",
    "nobody",
    "nogroup",
    "systemd-network",
    "systemd-timesync",
    "systemd-journal",
    "systemd-resolve",
    "messagebus",
    "sshd",
    "_ssh",
    "_apt",
    "polkitd",
    "sudo",
    "adm",
    "tty",
    "disk",
    "kmem",
    "dialout",
    "fax",
    "voice",
    "cdrom",
    "floppy",
    "tape",
    "audio",
    "dip",
    "operator",
    "src",
    "shadow",
    "utmp",
    "video",
    "sasl",
    "plugdev",
];
/// Group names systemd and udev add; kept apart for readability.
const RESERVED_GROUPS_EXTRA: [&str; 9] = [
    "staff", "users", "input", "sgx", "kvm", "render", "netdev", "crontab", "clock",
];

fn check_hostname(s: &str) -> Result<(), NameError> {
    let ok = (1..=HOSTNAME_MAX).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-');
    if ok { Ok(()) } else { Err(NameError::Hostname) }
}

fn check_user(s: &str) -> Result<(), NameError> {
    let mut bytes = s.bytes();
    let first_ok = bytes.next().is_some_and(|b| b.is_ascii_lowercase());
    let rest_ok = bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
    if !(first_ok && rest_ok && s.len() <= USER_MAX) {
        return Err(NameError::UserName);
    }
    if RESERVED_NAMES.contains(&s) || RESERVED_GROUPS_EXTRA.contains(&s) {
        return Err(NameError::ReservedUser(s.to_owned()));
    }
    Ok(())
}

fn check_timezone(s: &str) -> Result<(), NameError> {
    let part_ok = |p: &str| {
        !p.is_empty()
            && p != "."
            && p != ".."
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_+-".contains(&b))
    };
    if s.split('/').all(part_ok) {
        Ok(())
    } else {
        Err(NameError::Timezone)
    }
}

fn check_locale(s: &str) -> Result<(), NameError> {
    let Some(base) = s.strip_suffix(".UTF-8") else {
        return Err(NameError::Locale);
    };
    let ok = match base.split_once('_') {
        Some((lang, country)) => {
            (2..=3).contains(&lang.len())
                && lang.bytes().all(|b| b.is_ascii_lowercase())
                && country.len() == 2
                && country.bytes().all(|b| b.is_ascii_uppercase())
        }
        None => base == "C",
    };
    if ok { Ok(()) } else { Err(NameError::Locale) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_ordinary_values() {
        assert!(Hostname::try_from("build-01").is_ok());
        assert!(UserName::try_from("dev").is_ok());
        assert!(UserName::try_from("a_b-1").is_ok());
        assert!(Timezone::try_from("America/Argentina/Buenos_Aires").is_ok());
        assert!(Timezone::try_from("Etc/GMT+3").is_ok());
        assert!(Locale::try_from("de_DE.UTF-8").is_ok());
        assert!(Locale::try_from("C.UTF-8").is_ok());
    }

    #[test]
    fn only_zones_of_the_database_are_known() {
        for zone in [
            "UTC",
            "Europe/Berlin",
            "America/Argentina/Buenos_Aires",
            "Etc/GMT+3",
        ] {
            assert!(Timezone::try_from(zone).unwrap().is_known(), "{zone}");
        }
        for missing in ["Mars/Phobos", "US/Pacific", "Europe/Kiev"] {
            assert!(!Timezone::try_from(missing).unwrap().is_known(), "{missing}");
        }
        let zones: Vec<&str> = Timezone::known().collect();
        assert!(
            zones.is_sorted() && zones.len() > 400,
            "one name per line, sorted"
        );
    }

    #[test]
    fn rejects_values_that_break_the_guest() {
        assert_eq!(Hostname::try_from("-x"), Err(NameError::Hostname));
        assert_eq!(Hostname::try_from("My-Mac"), Err(NameError::Hostname));
        assert_eq!(Hostname::try_from("a".repeat(64)), Err(NameError::Hostname));
        assert_eq!(UserName::try_from("1dev"), Err(NameError::UserName));
        assert_eq!(
            UserName::try_from("root"),
            Err(NameError::ReservedUser("root".into()))
        );
        assert_eq!(
            UserName::direct_host_login("operator"),
            Err(NameError::ReservedUser("operator".into()))
        );
        assert_eq!(Timezone::try_from("../etc/passwd"), Err(NameError::Timezone));
        assert_eq!(Timezone::try_from("Europe//Berlin"), Err(NameError::Timezone));
        assert_eq!(Locale::try_from("de_DE"), Err(NameError::Locale));
        assert_eq!(Locale::try_from("de_DE.UTF-8;rm"), Err(NameError::Locale));
    }

    #[test]
    fn a_direct_vps_profile_may_run_as_root_and_its_home_is_root() {
        let root = UserName::direct_host_login("root").unwrap();
        assert!(root.is_root());
        assert_eq!(root.home(), "/root");
        assert_eq!(UserName::try_from("dev").unwrap().home(), "/home/dev");
        let stored: UserName = serde_json::from_str("\"root\"").unwrap();
        assert_eq!(stored, root, "a stored root loads");
        assert!(serde_json::from_str::<UserName>("\"daemon\"").is_err());
        assert_eq!(serde_json::to_string(&root).unwrap(), "\"root\"");
    }
}
