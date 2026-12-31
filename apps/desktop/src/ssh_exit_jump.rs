//! A bastion has no saved-server binding, DNS policy or further hop.
use super::{Code, CommandError, CommandResult, Core, non_empty};
use anclav_domain::{
    DEFAULT_SSH_PORT, Exit, PublicSshJumpHost, SshExitError, SshJumpHost, validate_ssh_host_key,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JumpInput {
    pub host: String,
    pub port: Option<u16>,
    pub user: String,
    pub host_key: String,
    pub private_key: Option<String>,
    pub private_key_token: Option<String>,
    pub passphrase: Option<String>,
    #[serde(default)]
    pub clear_passphrase: bool,
}

impl std::fmt::Debug for JumpInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JumpInput").finish_non_exhaustive()
    }
}

impl Drop for JumpInput {
    fn drop(&mut self) {
        use zeroize::Zeroize as _;
        self.private_key.zeroize();
        self.private_key_token.zeroize();
        self.passphrase.zeroize();
    }
}

impl zeroize::ZeroizeOnDrop for JumpInput {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JumpView {
    host: String,
    port: u16,
    user: String,
    host_key: String,
    fingerprint: String,
    has_passphrase: bool,
}

impl From<&PublicSshJumpHost> for JumpView {
    fn from(j: &PublicSshJumpHost) -> Self {
        Self {
            host: j.host.clone(),
            port: j.port,
            user: j.user.clone(),
            host_key: j.host_key.clone(),
            fingerprint: j.fingerprint(),
            has_passphrase: j.has_passphrase,
        }
    }
}

pub(super) fn resolve_jump(
    core: Option<&Core>,
    input: &JumpInput,
    current: &Exit,
) -> CommandResult<Box<SshJumpHost>> {
    let host = input.host.trim();
    let port = input.port.unwrap_or(DEFAULT_SSH_PORT);
    let user = input.user.trim();
    let saved = match current {
        Exit::Ssh(target) => target
            .jump
            .as_deref()
            .filter(|j| j.host.eq_ignore_ascii_case(host) && j.port == port && j.user == user),
        _ => None,
    };
    let picked = crate::ssh_key_picks::picked_key(input.private_key_token.as_ref())?;
    let supplied = picked
        .as_deref()
        .map(String::as_str)
        .or_else(|| non_empty(input.private_key.as_ref()));
    let key = supplied
        .or_else(|| saved.map(|j| j.private_key.as_str()))
        .ok_or(SshExitError::InvalidPrivateKey)?;
    let pass = if input.clear_passphrase {
        None
    } else {
        input.passphrase.clone().filter(|p| !p.is_empty()).or_else(|| {
            saved
                .filter(|_| supplied.is_none())
                .and_then(|j| j.passphrase.clone())
        })
    };
    let jump = SshJumpHost::new(host, port, user, &input.host_key, key.to_owned(), pass)?;
    if let Some(core) = core
        && let Some(server) = anclav_app::routed_at(&core.servers().list()?, &jump.host, jump.port)
    {
        return Err(CommandError::new(Code::SshExitRouted)
            .with("server", server.id.as_str())
            .with("name", server.name.as_str()));
    }
    Ok(Box::new(jump))
}

/// Remote profiles use the same explicit target pin as CLI --ssh-host-key.
/// No credentials or probes leave this machine to calculate the fingerprint.
pub(super) fn supplied_key(key: Option<&str>) -> CommandResult<ProbedSshHostKeyView> {
    let key = key.ok_or_else(|| CommandError::new(Code::SshExit).with("why", "remoteJumpKey"))?;
    let (host_key, fingerprint) = validate_ssh_host_key(key.trim())?;
    let (kind, _) = host_key.split_once(' ').ok_or(SshExitError::InvalidHostKey)?;
    Ok(ProbedSshHostKeyView {
        key_type: kind.into(),
        host_key,
        fingerprint,
    })
}
/// Host key returned by [`super::probe_ssh_exit_host_key`] for explicit TOFU confirmation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbedSshHostKeyView {
    pub key_type: String,
    pub host_key: String,
    pub fingerprint: String,
}
