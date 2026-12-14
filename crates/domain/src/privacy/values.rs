//! The two kinds of value presets hand out: host names to refuse and environment
//! variables for the guest. Both are checked where they are made, since a host name
//! reaches the network's block list and a variable is written into shell files.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::PresetError;

const NAME_MAX: usize = 253;
const LABEL_MAX: usize = 63;
const ENV_NAME_MAX: usize = 64;
const ENV_VALUE_MAX: usize = 256;

/// A host refused with everything under it: lowercase, without a trailing dot, at
/// least two labels (a top-level domain alone would cut off half the internet), and
/// a name, not an address.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct BlockedHost(String);

impl BlockedHost {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// As the person reads it: a name in another script in its own letters.
    pub fn unicode(&self) -> String {
        Self::readable(&self.0)
    }

    /// Any host name as the person reads it (`xn--p1ai` → `рф`); one whose
    /// `xn--` labels do not decode as it is, never with replacement characters.
    pub fn readable(name: &str) -> String {
        match idna::domain_to_unicode(name) {
            (shown, Ok(())) => shown,
            (_, Err(_)) => name.to_owned(),
        }
    }

    /// A name as a block list keeps it (ASCII, as DNS asks for it), checked for
    /// its shape only: one an earlier version kept with an `xn--` label that does
    /// not decode still loads, and can be taken off the list by that name.
    pub fn listed(s: &str) -> Result<Self, PresetError> {
        let name = s.trim().trim_end_matches('.').to_ascii_lowercase();
        if name.is_ascii() && well_formed(&name) {
            Ok(Self(name))
        } else {
            Err(PresetError::BadHost)
        }
    }

    /// Whether `name` is this host or a name under it.
    pub fn covers(&self, name: &str) -> bool {
        name.strip_suffix(self.0.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    }

    /// For the catalog, whose entries a test checks.
    pub(super) fn known(name: &'static str) -> Self {
        Self(name.to_owned())
    }
}

impl FromStr for BlockedHost {
    type Err = PresetError;
    fn from_str(s: &str) -> Result<Self, PresetError> {
        let typed = s.trim().trim_end_matches('.');
        // A name in another script (`статистика.рф`) is kept as DNS asks for it,
        // and an ASCII one's `xn--` labels must decode: else the list would hold
        // a name nobody can read back.
        let name = idna::domain_to_ascii(typed).map_err(|_| PresetError::BadHost)?;
        if let Some(rest) = name.strip_prefix("*.")
            && rest.parse::<Self>().is_ok()
        {
            return Err(PresetError::Wildcard(rest.to_owned()));
        }
        if well_formed(&name) {
            Ok(Self(name))
        } else {
            Err(PresetError::BadHost)
        }
    }
}

/// Lowercase ASCII labels of letters, digits, `-` and `_`, at least two, and a
/// name rather than an address.
fn well_formed(name: &str) -> bool {
    let labels: Vec<&str> = name.split('.').collect();
    (1..=NAME_MAX).contains(&name.len())
        && labels.len() >= 2
        && labels.iter().all(|l| {
            (1..=LABEL_MAX).contains(&l.len())
                && !l.starts_with('-')
                && l.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        })
        && !labels
            .last()
            .is_some_and(|tld| tld.bytes().all(|b| b.is_ascii_digit()))
}

impl TryFrom<String> for BlockedHost {
    type Error = PresetError;
    fn try_from(s: String) -> Result<Self, PresetError> {
        s.parse()
    }
}

impl From<BlockedHost> for String {
    fn from(h: BlockedHost) -> Self {
        h.0
    }
}

impl fmt::Display for BlockedHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One variable of the guest's environment. The name is a shell identifier in
/// capitals and the value plain characters, so both go into a shell file, sshd's
/// configuration and `environment.d` without quoting.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "RawEnvVar")]
pub struct EnvVar {
    name: String,
    value: String,
}

#[derive(Deserialize)]
struct RawEnvVar {
    name: String,
    value: String,
}

impl EnvVar {
    pub fn new(name: &str, value: &str) -> Result<Self, PresetError> {
        let name_ok = (1..=ENV_NAME_MAX).contains(&name.len())
            && !name.starts_with(|c: char| c.is_ascii_digit())
            && name
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
        let value_ok = value.len() <= ENV_VALUE_MAX
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.:/-".contains(&b));
        if name_ok && value_ok {
            Ok(Self {
                name: name.to_owned(),
                value: value.to_owned(),
            })
        } else {
            Err(PresetError::BadVariable)
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn value(&self) -> &str {
        &self.value
    }
}

impl TryFrom<RawEnvVar> for EnvVar {
    type Error = PresetError;
    fn try_from(r: RawEnvVar) -> Result<Self, PresetError> {
        Self::new(&r.name, &r.value)
    }
}

impl fmt::Display for EnvVar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}={}", self.name, self.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_are_normalised_and_checked() {
        let h: BlockedHost = " Sentry.IO. ".parse().unwrap();
        assert_eq!(h.as_str(), "sentry.io");
        for bad in ["", "com", "a..b", "bad host.com", "10.0.0.1", "-a.com", "a/b.com"] {
            assert_eq!(bad.parse::<BlockedHost>(), Err(PresetError::BadHost), "{bad}");
        }
        assert_eq!(
            "*.Foo.com".parse::<BlockedHost>(),
            Err(PresetError::Wildcard("foo.com".into()))
        );
        assert!(serde_json::from_str::<BlockedHost>(r#""io""#).is_err());
    }

    #[test]
    fn a_name_in_another_script_is_kept_as_dns_asks_and_shown_as_typed() {
        let h: BlockedHost = "Статистика.РФ".parse().unwrap();
        assert_eq!(h.as_str(), "xn--80aaxak2bcfbc.xn--p1ai");
        assert_eq!(h.unicode(), "статистика.рф");
        assert_eq!(
            "*.статистика.рф".parse::<BlockedHost>(),
            Err(PresetError::Wildcard("xn--80aaxak2bcfbc.xn--p1ai".into()))
        );
        assert_eq!("sentry.io".parse::<BlockedHost>().unwrap().unicode(), "sentry.io");
    }

    #[test]
    fn an_xn_label_that_does_not_decode_is_refused_but_a_kept_one_still_reads() {
        for broken in ["xn--ab.com", "XN--80.example.com", "a.xn--zz"] {
            assert_eq!(
                broken.parse::<BlockedHost>(),
                Err(PresetError::BadHost),
                "{broken}"
            );
        }
        assert!(
            "_dmarc.example.com".parse::<BlockedHost>().is_ok(),
            "an ASCII name as before"
        );
        let kept = BlockedHost::listed("xn--ab.com").unwrap();
        assert_eq!(kept.as_str(), "xn--ab.com");
        assert_eq!(kept.unicode(), "xn--ab.com", "never replacement characters");
        assert_eq!(BlockedHost::listed("статистика.рф"), Err(PresetError::BadHost));
        assert_eq!(BlockedHost::listed("io"), Err(PresetError::BadHost));
    }

    #[test]
    fn a_host_covers_itself_and_names_under_it_only() {
        let h: BlockedHost = "sentry.io".parse().unwrap();
        assert!(h.covers("sentry.io"));
        assert!(h.covers("o1.ingest.sentry.io"));
        assert!(!h.covers("notsentry.io"));
        assert!(!h.covers("sentry.io.example"));
    }

    #[test]
    fn variables_need_plain_names_and_values() {
        assert!(EnvVar::new("DO_NOT_TRACK", "1").is_ok());
        assert!(EnvVar::new("A_B2", "https://x.example/p-q_r.s").is_ok());
        for (n, v) in [
            ("", "1"),
            ("lower", "1"),
            ("2X", "1"),
            ("A-B", "1"),
            ("A", "two words"),
            ("A", "$(id)"),
            ("A", "x\ny"),
            ("A", "\"q\""),
        ] {
            assert_eq!(EnvVar::new(n, v), Err(PresetError::BadVariable), "{n}={v}");
        }
        let bad = r#"{"name":"PATH","value":"; rm -rf /"}"#;
        assert!(serde_json::from_str::<EnvVar>(bad).is_err());
    }
}
