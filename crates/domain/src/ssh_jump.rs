//! A single SSH forwarding endpoint. DNS policy and saved routes belong to the exit.
use super::{
    SshExitError, canonicalize_ssh_host, format_endpoint_label, format_known_hosts_line,
    ssh_host_key_fingerprint, validate_all_fields, validate_ssh_host, validate_ssh_host_key,
    validate_ssh_port, validate_ssh_user,
};
use serde::{Deserialize, Serialize};
use std::fmt;
use zeroize::Zeroize as _;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawSshJumpHost")]
pub struct SshJumpHost {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub host_key: String,
    pub private_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub passphrase: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSshJumpHost {
    host: String,
    port: u16,
    user: String,
    host_key: String,
    private_key: String,
    #[serde(default)]
    passphrase: Option<String>,
}

impl TryFrom<RawSshJumpHost> for SshJumpHost {
    type Error = SshExitError;

    fn try_from(raw: RawSshJumpHost) -> Result<Self, Self::Error> {
        Self::new(
            &raw.host,
            raw.port,
            &raw.user,
            &raw.host_key,
            raw.private_key,
            raw.passphrase,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicSshJumpHost {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub host_key: String,
    pub has_passphrase: bool,
}

impl Drop for SshJumpHost {
    fn drop(&mut self) {
        self.private_key.zeroize();
        self.passphrase.zeroize();
    }
}

impl fmt::Debug for SshJumpHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.metadata().fmt(f)
    }
}

impl SshJumpHost {
    pub fn new(
        host: &str,
        port: u16,
        user: &str,
        host_key: &str,
        private_key: String,
        passphrase: Option<String>,
    ) -> Result<Self, SshExitError> {
        let mut jump = Self {
            host: canonicalize_ssh_host(host),
            port,
            user: user.into(),
            host_key: host_key.into(),
            private_key,
            passphrase: passphrase.filter(|p| !p.is_empty()),
        };
        jump.host_key = jump.checked_key()?;
        Ok(jump)
    }
    fn checked_key(&self) -> Result<String, SshExitError> {
        validate_all_fields(
            &self.host,
            self.port,
            &self.user,
            &self.host_key,
            &self.private_key,
            self.passphrase.as_deref(),
        )
    }
    pub fn validate(&self) -> Result<(), SshExitError> {
        self.checked_key().map(|_| ())
    }
    pub fn metadata(&self) -> PublicSshJumpHost {
        PublicSshJumpHost {
            host: self.host.clone(),
            port: self.port,
            user: self.user.clone(),
            host_key: self.host_key.clone(),
            has_passphrase: self.passphrase.as_ref().is_some_and(|p| !p.is_empty()),
        }
    }
    pub fn known_hosts_line(&self) -> String {
        format_known_hosts_line(&self.host, self.port, &self.host_key)
    }
}
impl PublicSshJumpHost {
    pub(super) fn canonicalize(self) -> Result<Self, SshExitError> {
        validate_ssh_host(&self.host)?;
        validate_ssh_port(self.port)?;
        validate_ssh_user(&self.user)?;
        let (host_key, _) = validate_ssh_host_key(&self.host_key)?;
        Ok(Self {
            host: canonicalize_ssh_host(&self.host),
            port: self.port,
            user: self.user,
            host_key,
            has_passphrase: self.has_passphrase,
        })
    }
    pub fn validate(&self) -> Result<(), SshExitError> {
        validate_ssh_host(&self.host)?;
        validate_ssh_port(self.port)?;
        validate_ssh_user(&self.user)?;
        validate_ssh_host_key(&self.host_key).map(|_| ())
    }
    pub fn fingerprint(&self) -> String {
        ssh_host_key_fingerprint(&self.host_key).unwrap_or_default()
    }
    pub fn endpoint_label(&self) -> String {
        format_endpoint_label(&self.user, &self.host, self.port)
    }
}
