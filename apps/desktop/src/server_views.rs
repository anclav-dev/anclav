//! Wire shapes and error mappings for Settings → Servers (`servers.rs`).

use anclav_app::{AppError, DiscoveredSshHost, ProfileStore};
use anclav_domain::{
    KeySetupError, PartSkew, PartVersion, Profile, Server, ServerError, ServerHealth, ServerHop, ServerKey,
    ServerMode, ServerProblem, SshRefusal, part_skew,
};
use serde::Serialize;

use crate::error::{Code, CommandError};
use crate::views::{self, ExitView};

#[path = "server_facts_view.rs"]
mod facts_view;
use facts_view::{FactsView, facts};

#[expect(clippy::struct_excessive_bools, reason = "serialized UI view fields")]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerView {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    /// It logs in as `root` (offers onboarding to the dedicated `anclav` user).
    pub is_root: bool,
    /// Names of profiles hosted on this server.
    pub profiles: Vec<String>,
    /// Default runtime mode chosen for new profiles (`micro_vm` or `direct_host`).
    pub default_mode: Option<ServerMode>,
    /// Whether this server supports full KVM microVMs.
    pub supports_micro_vm: bool,
    /// Whether this server supports Direct VPS mode (1 VPS = 1 profile, no `/dev/kvm`).
    pub supports_direct_host: bool,
    /// Whether any profile hosted on this server currently runs in `DirectHost` mode.
    pub has_direct_profile: bool,
    /// Problems that block Direct VPS mode (separate from KVM problems).
    pub direct_problems: Vec<&'static str>,
    /// A key pair's name in `~/.ssh`; none for a key in the Keychain.
    pub own_key: Option<String>,
    /// The public half of a key in the Keychain, for `authorized_keys`.
    pub public_key: Option<String>,
    pub route: ExitView,
    /// The id of the server it is reached through; none when it is not.
    pub via: Option<String>,
    pub auto_start: bool,
    pub health: HealthView,
    /// New profiles may live there.
    pub usable: bool,
    /// The remote part may be installed (or updated) there now.
    pub installable: bool,
    /// The host key pinned at the first connection (`SHA256:…`, as `ssh-keygen
    /// -lf` prints it on the server); none before it.
    pub host_key: Option<String>,
    /// The person confirmed that pinned host key is their server's.
    pub host_key_confirmed: bool,
    /// The server part this app carries, when it is newer than the one there.
    pub part_update: Option<String>,
}

/// A remote SSH host discovered from the person's `~/.ssh/config`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredSshHostView {
    pub alias: String,
    pub host: String,
    pub port: u16,
    pub user: Option<String>,
}

pub(crate) fn discovered_view(host: DiscoveredSshHost) -> DiscoveredSshHostView {
    DiscoveredSshHostView {
        alias: host.alias,
        host: host.host,
        port: host.port,
        user: host.user,
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthView {
    /// unchecked, unreachable or checked.
    pub state: &'static str,
    /// route or server: which part of the way failed.
    pub hop: Option<&'static str>,
    /// Why the server turned the app away, as a code the page words:
    /// keyRefused (a password may add the app's key), keysOnly (it takes keys
    /// only), hostKeyChanged or noAnswer; none for other reasons.
    pub refusal: Option<&'static str>,
    /// ssh's (or the proxy's) words, when the app has no words of its own for them.
    pub reason: Option<String>,
    pub facts: Option<FactsView>,
    /// What keeps machines from running there, as codes the page words.
    pub problems: Vec<&'static str>,
}

const fn problem(p: ServerProblem) -> &'static str {
    match p {
        ServerProblem::NotLinux => "notLinux",
        ServerProblem::Arch => "arch",
        ServerProblem::NoKvm => "noKvm",
        ServerProblem::KvmDenied => "kvmDenied",
        ServerProblem::NoSystemdUser => "noSystemdUser",
        ServerProblem::LowDisk { .. } => "lowDisk",
        ServerProblem::NoLinger => "noLinger",
    }
}

/// Why ssh did not get in, as the page's code (`HealthView::refusal`).
fn refusal(hop: ServerHop, reason: &str) -> Option<&'static str> {
    if hop == ServerHop::Route {
        return None;
    }
    Some(match SshRefusal::read(reason)? {
        SshRefusal::Denied { keys_only: false } => "keyRefused",
        SshRefusal::Denied { keys_only: true } => "keysOnly",
        SshRefusal::HostKeyChanged => "hostKeyChanged",
        SshRefusal::NoAnswer => "noAnswer",
    })
}

fn health(h: &ServerHealth) -> HealthView {
    match h {
        ServerHealth::Unchecked => HealthView {
            state: "unchecked",
            hop: None,
            refusal: None,
            reason: None,
            facts: None,
            problems: Vec::new(),
        },
        ServerHealth::Unreachable { hop, reason } => {
            let refusal = refusal(*hop, reason);
            HealthView {
                state: "unreachable",
                hop: Some(match hop {
                    ServerHop::Route => "route",
                    ServerHop::Server => "server",
                }),
                refusal,
                reason: refusal.is_none().then(|| reason.clone()),
                facts: None,
                problems: Vec::new(),
            }
        }
        ServerHealth::Checked { facts: f } => HealthView {
            state: "checked",
            hop: None,
            refusal: None,
            reason: None,
            facts: Some(facts(f)),
            problems: f.problems().into_iter().map(problem).collect(),
        },
    }
}

pub fn view(s: &Server) -> ServerView {
    ServerView {
        id: s.id.to_string(),
        name: s.name.to_string(),
        host: s.host.to_string(),
        port: s.port.get(),
        user: s.user.to_string(),
        is_root: s.is_root(),
        profiles: Vec::new(),
        default_mode: s.default_mode(),
        supports_micro_vm: s.supports(ServerMode::MicroVm),
        supports_direct_host: s.supports(ServerMode::DirectHost),
        has_direct_profile: false,
        direct_problems: match &s.health {
            ServerHealth::Checked { facts } => facts.direct_problems().into_iter().map(problem).collect(),
            _ => Vec::new(),
        },
        own_key: match &s.key {
            ServerKey::Own(name) => Some(name.to_string()),
            ServerKey::Keychain(_) => None,
        },
        public_key: match &s.key {
            ServerKey::Keychain(public) => Some(public.to_string()),
            ServerKey::Own(_) => None,
        },
        route: views::exit(&s.route),
        via: s.via.as_ref().map(ToString::to_string),
        auto_start: s.auto_start,
        health: health(&s.health),
        usable: s.usable(),
        installable: matches!(&s.health, ServerHealth::Checked { facts } if facts.installable()),
        host_key: None,
        host_key_confirmed: false,
        part_update: None,
    }
}

/// The version `carried` (the server part this app has for the server's
/// architecture) when the part on the server is older: «Update to …».
pub(crate) fn part_update(
    s: &Server,
    carried: impl FnOnce(anclav_domain::Arch) -> Option<PartVersion>,
) -> Option<String> {
    let ServerHealth::Checked { facts } = &s.health else {
        return None;
    };
    let installed = facts.part.as_ref()?;
    let carried = carried(s.arch.or_else(|| facts.arch())?)?;
    (part_skew(installed, &carried) == PartSkew::Older).then(|| carried.to_string())
}

/// Whether `s` can take a first install or an in-place part update (matching
/// `ServersService::install`, which allows low-disk updates that still fit).
pub(crate) fn can_install_or_update(s: &Server, part_bytes: Option<u64>) -> bool {
    let ServerHealth::Checked { facts } = &s.health else {
        return false;
    };
    facts.installable() || part_bytes.is_some_and(|bytes| facts.updatable(bytes))
}

/// The view with its pinned host key and hosted profiles.
pub(crate) fn view_keyed(core: &crate::core::Core, s: &Server) -> ServerView {
    let profiles = core.profiles.list().unwrap_or_default();
    view_keyed_with_profiles(core, s, &profiles)
}

/// Like [`view_keyed`], reusing an already-loaded profile list.
pub(super) fn view_keyed_with_profiles(
    core: &crate::core::Core,
    s: &Server,
    profiles: &[Profile],
) -> ServerView {
    let mut v = view(s);
    // A key that cannot be read shows as none yet; the next check pins it.
    let pinned = core.servers().host_key(&s.id).ok().flatten();
    v.host_key_confirmed = matches!(
        (&pinned, &s.host_key_confirmed),
        (Some(pin), Some(confirmed)) if &pin.fingerprint == confirmed
    );
    v.host_key = pinned.map(|k| format!("{} {}", k.kind, k.fingerprint));
    let parts = anclav_remote::LocalParts::new(crate::servers::parts_dir());
    let server_arch = s.arch.or_else(|| match &s.health {
        ServerHealth::Checked { facts } => facts.arch(),
        _ => None,
    });
    let carried = server_arch.and_then(|arch| parts.version_and_size(arch).ok().flatten());
    let carried_size = carried.as_ref().and_then(|(_, size)| *size);
    v.part_update = part_update(s, |_| carried.map(|(ver, _)| ver));
    v.installable = can_install_or_update(s, carried_size);
    let hosted_profiles: Vec<&Profile> = profiles
        .iter()
        .filter(|p| p.location.server() == Some(&s.id))
        .collect();
    v.has_direct_profile = hosted_profiles.iter().any(|p| p.is_direct_host());
    let mut hosted: Vec<String> = hosted_profiles.into_iter().map(|p| p.name.clone()).collect();
    hosted.sort();
    v.profiles = hosted;
    v
}

/// Which server value was refused, for the page's words.
const fn server_why(e: &ServerError) -> &'static str {
    match e {
        ServerError::Id => "id",
        ServerError::Name { .. } => "name",
        ServerError::Host => "host",
        ServerError::User => "user",
        ServerError::KeyName => "keyName",
        ServerError::PublicKey => "publicKey",
        ServerError::Port => "port",
        ServerError::Route => "route",
        ServerError::Via => "via",
    }
}

/// Normalizes a server-part install or removal step into a UI step key.
fn server_part_step(step: &str) -> &'static str {
    match step {
        "checking" | "preparing the folder" => "checking",
        "uploading" | "upload the server part" => "uploading",
        "unpacking" => "unpacking",
        "uninstalling" | "removing the server part" => "uninstalling",
        "creating the anclav user" => "creatingUser",
        "adding the key" => "addingKey",
        "turning swap off" => "swapOff",
        _ => "installing",
    }
}

/// Why the app's key could not be added, as the page's code; ssh's own words
/// only when the app has none for them.
fn key_setup_error(server: &str, why: &KeySetupError) -> CommandError {
    let code = match why {
        KeySetupError::WrongPassword => "wrongPassword",
        KeySetupError::NoPasswords => "noPasswords",
        KeySetupError::HostKeyChanged => "hostKeyChanged",
        KeySetupError::NoAnswer => "noAnswer",
        KeySetupError::Route => "route",
        KeySetupError::StillRefused => "stillRefused",
        KeySetupError::PasswordLine => "passwordLine",
        KeySetupError::HostKeyUnconfirmed => "hostKeyUnconfirmed",
        KeySetupError::KeyRefused => "keyRefused",
        KeySetupError::KeyHasPassphrase => "keyHasPassphrase",
        KeySetupError::Other(said) => {
            return CommandError::new(Code::ServerKeySetup)
                .with("name", server)
                .with("why", "other")
                .detail(said);
        }
    };
    CommandError::new(Code::ServerKeySetup)
        .with("name", server)
        .with("why", code)
}

/// The servers' errors as the page's codes (`error_codes.rs` passes them here).
pub fn command_error(e: &AppError) -> CommandError {
    match e {
        AppError::OnServer(_) => CommandError::new(Code::OnServer),
        AppError::ServerCpuIdentityUnsupported(err) => {
            CommandError::new(Code::ServerCpuIdentityUnsupported).with("name", &err.server)
        }
        AppError::ServerPartSkew(skew) => CommandError::new(Code::ServerPartSkew)
            .with("name", &skew.server)
            .with("installed", &skew.installed)
            .with("app", &skew.app)
            .with("newer", skew.newer.to_string()),
        AppError::ServerNotFound(_) => CommandError::new(Code::ServerNotFound),
        AppError::ServerUnusable(name) => CommandError::new(Code::ServerUnusable).with("name", name),
        AppError::ServerIsVia { servers, .. } => {
            CommandError::new(Code::ServerIsVia).with("servers", servers.join(", "))
        }
        AppError::ServerInUse { profiles, .. } => {
            CommandError::new(Code::ServerInUse).with("profiles", profiles.join(", "))
        }
        AppError::ExitKeyStaysHere { server } => {
            CommandError::new(Code::ExitKeyStaysHere).with("name", server)
        }
        AppError::ServerIsEntry {
            profiles, default, ..
        } => CommandError::new(Code::ServerIsEntry)
            .with("profiles", profiles.join(", "))
            .with("default", if *default { "true" } else { "false" }),
        AppError::ServerDirectHostLimit { server, existing } => {
            CommandError::new(Code::ServerDirectHostLimit)
                .with("name", server)
                .with("existing", existing)
        }
        AppError::DirectHostUnsupported { feature } => {
            CommandError::new(Code::DirectHostUnsupported).with("feature", feature)
        }
        AppError::NoServerPart { arch } => CommandError::new(Code::NoServerPart).with("arch", arch),
        AppError::ServerPartFailed { server, step, said } => {
            let err = CommandError::new(Code::ServerPartFailed)
                .with("name", server)
                .with("step", server_part_step(step));
            if said.is_empty() { err } else { err.detail(said) }
        }
        AppError::ServerKeySetup { server, why } => key_setup_error(server, why),
        AppError::ServerNeedsRoot { server } => CommandError::new(Code::ServerNeedsRoot).with("name", server),
        AppError::ServerSwapNoRoom {
            server,
            in_swap_mib,
            free_mib,
        } => CommandError::new(Code::ServerSwapNoRoom)
            .with("name", server)
            .with("inSwap", in_swap_mib)
            .with("free", free_mib),
        AppError::Server(why) => CommandError::new(Code::ServerValue).with("why", server_why(why)),
        AppError::Route { source, .. } => source.into(),
        other => CommandError::failed(other),
    }
}

#[cfg(test)]
#[path = "server_views_tests.rs"]
mod tests;
