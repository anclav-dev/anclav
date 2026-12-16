//! A profile's network: the exit its traffic leaves through and the addresses the
//! guest sees. Proxy passwords are secrets: `Display` and `Debug` never show them.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::proxy::{Credentials, Proxy};
use crate::ssh_exit::{SshExit, SshExitError};
use crate::tor::{TorConfig, TorError};
use crate::wireguard::WireGuard;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ExitError {
    #[error(
        "exit must be none, system, tor, http://[user@]host:port, socks5://[user@]host:port or \
         wireguard:<wg-quick .conf file>"
    )]
    Syntax,
    #[error("proxy host must be a host name or an IP address")]
    Host,
    #[error("proxy port must be 1–65535")]
    Port,
    #[error("proxy user and password must be 1–255 bytes without control characters")]
    Credentials,
    #[error("the proxy needs a password for its user")]
    PasswordMissing,
    #[error("the password was given twice")]
    PasswordTwice,
    #[error("{0} is not in the secret store")]
    SecretMissing(&'static str),
    #[error("saved proxy must be resolved before use")]
    SavedUnresolved,
    #[error(transparent)]
    Tor(#[from] TorError),
    #[error(transparent)]
    Ssh(#[from] SshExitError),
}

/// Where a profile's traffic leaves the host. Every connection of the guest goes
/// through it; nothing goes around it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Exit {
    /// None chosen yet: every connection is refused. New profiles start here.
    None,
    /// Connections are made from the host, as any program on it would make them.
    System,
    /// An HTTP proxy that tunnels with CONNECT.
    Http(Proxy),
    /// A SOCKS5 proxy; names are sent to it, never resolved here.
    Socks5(Proxy),
    /// A WireGuard tunnel: the guest's packets go through it as they are.
    #[serde(rename = "wireguard")]
    WireGuard(Box<WireGuard>),
    /// Embedded Tor client (`arti-client`); DNS and TCP route strictly over Tor.
    Tor(TorConfig),
    /// Managed host-side OpenSSH dynamic SOCKS5 tunnel (ADR 0034).
    Ssh(Box<SshExit>),
}

/// `%XX` escapes in the user and password of a URL.
pub(crate) fn percent_decode(s: &str) -> Result<String, ExitError> {
    let mut out = Vec::with_capacity(s.len());
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next(), bytes.next()];
            let [Some(h), Some(l)] = hex else {
                return Err(ExitError::Syntax);
            };
            let pair = std::str::from_utf8(&[h, l])
                .ok()
                .and_then(|p| u8::from_str_radix(p, 16).ok())
                .ok_or(ExitError::Syntax)?;
            out.push(pair);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).map_err(|_| ExitError::Syntax)
}

fn parse_proxy(rest: &str, password: Option<&str>) -> Result<Proxy, ExitError> {
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let (auth, hostport) = match rest.rsplit_once('@') {
        Some((auth, hp)) => {
            let (user, password) = match (auth.split_once(':'), password) {
                (Some(_), Some(_)) => return Err(ExitError::PasswordTwice),
                (Some((user, inline)), None) => (user, percent_decode(inline)?),
                (None, Some(given)) => (auth, given.to_owned()),
                (None, None) => return Err(ExitError::PasswordMissing),
            };
            let creds = Credentials {
                user: percent_decode(user)?,
                password,
            };
            (Some(creds), hp)
        }
        None => (None, rest),
    };
    let (host, port) = if let Some(v6) = hostport.strip_prefix('[') {
        let (h, p) = v6.split_once("]:").ok_or(ExitError::Syntax)?;
        (h, p)
    } else {
        hostport.rsplit_once(':').ok_or(ExitError::Syntax)?
    };
    let port = port.parse().map_err(|_| ExitError::Port)?;
    Proxy::new(host, port, auth)
}

/// What a proxy URL says about its password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UrlPassword {
    /// No user, so no password.
    NotNeeded,
    /// `user@host`: the password has to come from elsewhere.
    Wanted,
    /// `user:password@host`.
    Included,
}

impl Exit {
    /// Parses `none`, `system` or a proxy URL; `password` goes with a URL that names
    /// only its user (so the password need not be on a command line).
    pub fn from_url(s: &str, password: Option<&str>) -> Result<Self, ExitError> {
        let s = s.trim();
        if s.eq_ignore_ascii_case("none") {
            return Ok(Self::None);
        }
        if s.eq_ignore_ascii_case("system") {
            return Ok(Self::System);
        }
        if s.eq_ignore_ascii_case("tor") {
            return Ok(Self::Tor(TorConfig::default()));
        }
        let (scheme, rest) = s.split_once("://").ok_or(ExitError::Syntax)?;
        match scheme.to_ascii_lowercase().as_str() {
            "http" => Ok(Self::Http(parse_proxy(rest, password)?)),
            // curl's socks5h means "names go to the proxy", which is all we ever do.
            "socks5" | "socks5h" => Ok(Self::Socks5(parse_proxy(rest, password)?)),
            _ => Err(ExitError::Syntax),
        }
    }

    pub fn url_password(s: &str) -> UrlPassword {
        let rest = s.split_once("://").map_or("", |(_, r)| r);
        match rest.rsplit_once('@') {
            None => UrlPassword::NotNeeded,
            Some((auth, _)) if auth.contains(':') => UrlPassword::Included,
            Some(_) => UrlPassword::Wanted,
        }
    }

    /// The guest's MTU: smaller inside a tunnel, so its packets fit without
    /// fragments.
    pub fn guest_mtu(&self) -> u16 {
        match self {
            Self::WireGuard(w) => w.mtu(),
            _ => crate::addressing::ETHERNET_MTU,
        }
    }
}

impl FromStr for Exit {
    type Err = ExitError;
    fn from_str(s: &str) -> Result<Self, ExitError> {
        Self::from_url(s, None)
    }
}

/// Shows the exit without its password.
impl fmt::Display for Exit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.public())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exits_parse_from_urls() {
        assert_eq!("system".parse(), Ok(Exit::System));
        assert_eq!("tor".parse(), Ok(Exit::Tor(TorConfig::default())));
        let creds = Credentials {
            user: "u@x".into(),
            password: "p:ss".into(),
        };
        let socks = Proxy::new("127.0.0.1", 1080, Some(creds)).unwrap();
        assert_eq!(
            "socks5://u%40x:p%3Ass@127.0.0.1:1080".parse(),
            Ok(Exit::Socks5(socks))
        );
        let http = Proxy::new("proxy.example", 3128, None).unwrap();
        assert_eq!("http://Proxy.Example:3128/".parse(), Ok(Exit::Http(http)));
        let tor = Proxy::new("::1", 9050, None).unwrap();
        assert_eq!("socks5h://[::1]:9050".parse(), Ok(Exit::Socks5(tor)));
    }

    #[test]
    fn bad_exits_are_refused_without_echoing_the_input() {
        for bad in [
            "",
            "ftp://h:1",
            "http://h",
            "http://h:0",
            "http://h:99999",
            "http://bad host:1",
            "socks5://user@h:1:2",
            "http://u:%zz@h:1",
        ] {
            let err = bad.parse::<Exit>().unwrap_err();
            assert!(!err.to_string().contains("%zz"), "{bad}: {err}");
        }
    }

    #[test]
    fn display_and_debug_hide_the_password() {
        let exit: Exit = "http://alice:s3cret@10.1.2.3:8080".parse().unwrap();
        assert_eq!(exit.to_string(), "http://alice:***@10.1.2.3:8080");
        assert!(!format!("{exit:?}").contains("s3cret"));
    }

    #[test]
    fn stored_exits_round_trip_and_are_checked_on_load() {
        let exit: Exit = "socks5://a:b@h.example:1080".parse().unwrap();
        let json = serde_json::to_string(&exit).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"socks5","host":"h.example","port":1080,"user":"a","password":"b","names":"proxy"}"#
        );
        assert_eq!(serde_json::from_str::<Exit>(&json).unwrap(), exit);
        let bad = r#"{"kind":"http","host":"bad host","port":1}"#;
        assert!(serde_json::from_str::<Exit>(bad).is_err());
        assert_eq!(
            serde_json::from_str::<Exit>(r#"{"kind":"system"}"#).unwrap(),
            Exit::System
        );
    }

    #[test]
    fn a_password_can_come_apart_from_the_url() {
        assert_eq!(Exit::url_password("socks5://u@h:1"), UrlPassword::Wanted);
        assert_eq!(Exit::url_password("socks5://u:p@h:1"), UrlPassword::Included);
        assert_eq!(Exit::url_password("socks5://h:1"), UrlPassword::NotNeeded);
        assert_eq!(Exit::url_password("system"), UrlPassword::NotNeeded);
        let exit = Exit::from_url("socks5://alice@h.example:1080", Some("s3:cret")).unwrap();
        assert_eq!(exit, "socks5://alice:s3%3Acret@h.example:1080".parse().unwrap());
        assert_eq!(
            Exit::from_url("socks5://alice@h:1", None),
            Err(ExitError::PasswordMissing)
        );
        assert_eq!(
            Exit::from_url("socks5://alice:x@h:1", Some("y")),
            Err(ExitError::PasswordTwice)
        );
        assert_eq!(Exit::from_url("none", None), Ok(Exit::None));
    }
}
