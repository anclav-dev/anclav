//! Wire shapes and error mappings for Settings → Servers (`servers.rs`).

use anclav_app::{AppError, DiscoveredSshHost, ProfileStore};
use anclav_domain::{
    Profile, Server, ServerError, ServerFacts, ServerHealth, ServerHop, ServerKey, ServerMode, ServerProblem,
};
use serde::Serialize;

use crate::error::{Code, CommandError};
use crate::views::{self, ExitView};

const GIB: u64 = 1024 * 1024 * 1024;

#[expect(clippy::struct_excessive_bools, reason = "serialized UI view fields")]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerView {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    /// Whether this server is configured to log in as `root` (offers optional
    /// 1-click onboarding to the dedicated `anclav` user).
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
    pub auto_start: bool,
    pub health: HealthView,
    /// New profiles may live there.
    pub usable: bool,
    /// The remote part may be installed (or updated) there now.
    pub installable: bool,
    /// The host key pinned at the first connection (`SHA256:…`, as `ssh-keygen
    /// -lf` prints it on the server); none before it.
    pub host_key: Option<String>,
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
    /// ssh's (or the proxy's) words.
    pub reason: Option<String>,
    pub facts: Option<FactsView>,
    /// What keeps machines from running there, as codes the page words.
    pub problems: Vec<&'static str>,
}

#[expect(clippy::struct_excessive_bools, reason = "serialized UI view fields")]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FactsView {
    pub os: String,
    pub machine: String,
    pub kernel: String,
    /// Trimmed kernel release string (`uname -r`), or `None` when absent.
    pub kernel_version: Option<String>,
    /// Whether this server supports custom ARM64 KVM `MIDR_EL1` identity (`Linux >= 6.15` on `arm64`).
    pub supports_cpu_spoof: bool,
    /// usable, denied or missing.
    pub kvm: &'static str,
    pub free_gib: Option<u64>,
    pub systemd_user: bool,
    pub gocryptfs: bool,
    /// Swap is on there: a warning, not a problem.
    pub swap: bool,
    /// The remote part's version in place there.
    pub part: Option<String>,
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

fn facts(f: &ServerFacts) -> FactsView {
    FactsView {
        os: f.os.clone(),
        machine: f.machine.clone(),
        kernel: f.kernel.clone(),
        kernel_version: f.kernel_version(),
        supports_cpu_spoof: f.supports_cpu_spoof(),
        kvm: match f.kvm {
            anclav_domain::Kvm::Usable => "usable",
            anclav_domain::Kvm::Denied => "denied",
            anclav_domain::Kvm::Missing => "missing",
        },
        free_gib: f.free_bytes.map(|b| b / GIB),
        systemd_user: f.systemd_user,
        gocryptfs: f.gocryptfs,
        swap: f.swap,
        part: f.part.as_ref().map(ToString::to_string),
    }
}

fn health(h: &ServerHealth) -> HealthView {
    match h {
        ServerHealth::Unchecked => HealthView {
            state: "unchecked",
            hop: None,
            reason: None,
            facts: None,
            problems: Vec::new(),
        },
        ServerHealth::Unreachable { hop, reason } => HealthView {
            state: "unreachable",
            hop: Some(match hop {
                ServerHop::Route => "route",
                ServerHop::Server => "server",
            }),
            reason: Some(reason.clone()),
            facts: None,
            problems: Vec::new(),
        },
        ServerHealth::Checked { facts: f } => HealthView {
            state: "checked",
            hop: None,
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
        auto_start: s.auto_start,
        health: health(&s.health),
        usable: s.usable(),
        installable: matches!(&s.health, ServerHealth::Checked { facts } if facts.installable()),
        host_key: None,
    }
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
    v.host_key = core
        .servers()
        .host_key(&s.id)
        .ok()
        .flatten()
        .map(|k| format!("{} {}", k.kind, k.fingerprint));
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
        _ => "installing",
    }
}

/// The servers' errors as the page's codes (`error_codes.rs` passes them here).
pub fn command_error(e: &AppError) -> CommandError {
    match e {
        AppError::OnServer(_) => CommandError::new(Code::OnServer),
        AppError::ServerCpuSpoofUnsupported(err) => {
            CommandError::new(Code::ServerCpuSpoofUnsupported).with("name", &err.server)
        }
        AppError::ServerNotFound(_) => CommandError::new(Code::ServerNotFound),
        AppError::ServerUnusable(name) => CommandError::new(Code::ServerUnusable).with("name", name),
        AppError::ServerInUse { profiles, .. } => {
            CommandError::new(Code::ServerInUse).with("profiles", profiles.join(", "))
        }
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
        AppError::Server(why) => CommandError::new(Code::ServerValue).with("why", server_why(why)),
        AppError::Route { source, .. } => source.into(),
        other => CommandError::failed(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_part_failed_moves_stderr_into_detail_and_normalizes_steps() {
        for (raw, normalized) in [
            ("preparing the folder", "checking"),
            ("checking", "checking"),
            ("uploading", "uploading"),
            ("unpacking", "unpacking"),
            ("installing", "installing"),
            ("removing the server part", "uninstalling"),
            ("creating the anclav user", "creatingUser"),
        ] {
            let err = command_error(&AppError::ServerPartFailed {
                server: "box-1".into(),
                step: raw,
                said: "tar: unexpected EOF".into(),
            });
            assert_eq!(err.code, Code::ServerPartFailed);
            assert_eq!(err.params.get("name").map(String::as_str), Some("box-1"));
            assert_eq!(err.params.get("step").map(String::as_str), Some(normalized));
            assert_eq!(
                err.params.get("detail").map(String::as_str),
                Some("tar: unexpected EOF")
            );
            assert!(!err.params.contains_key("said"));
        }
    }

    #[test]
    fn server_value_maps_id_and_public_key_reasons() {
        let id_err = command_error(&AppError::Server(ServerError::Id));
        assert_eq!(id_err.code, Code::ServerValue);
        assert_eq!(id_err.params.get("why").map(String::as_str), Some("id"));

        let key_err = command_error(&AppError::Server(ServerError::PublicKey));
        assert_eq!(key_err.code, Code::ServerValue);
        assert_eq!(key_err.params.get("why").map(String::as_str), Some("publicKey"));
    }

    #[test]
    fn root_server_view_marks_is_root_without_blocking_usable_or_installable() {
        use anclav_domain::{KeyName, SSH_PORT, ServerHost, ServerId, ServerName, ServerUser};
        let facts = ServerFacts::parse(
            "os=Linux\nmachine=aarch64\nkernel=6.15.0\nkvm=usable\n\
             free_kib=209715200\nsystemd_user=yes\ngocryptfs=yes\nlinger=yes\n",
        );
        let make = |user: &str| {
            let mut s = Server::new(
                ServerId::try_from("0123456789abcdef").unwrap(),
                ServerName::try_from("box").unwrap(),
                ServerHost::try_from("box.example.com").unwrap(),
                SSH_PORT,
                ServerUser::try_from(user).unwrap(),
                ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
            );
            s.health = ServerHealth::Checked { facts: facts.clone() };
            view(&s)
        };
        let root_view = make("root");
        assert!(root_view.is_root);
        assert!(root_view.usable);
        assert!(root_view.installable);
        assert_eq!(root_view.default_mode, Some(ServerMode::MicroVm));
        assert!(root_view.supports_micro_vm);
        assert!(root_view.supports_direct_host);
        assert!(root_view.profiles.is_empty());

        let user_view = make("anclav");
        assert!(!user_view.is_root);
        assert!(user_view.usable);
        assert!(user_view.installable);
        let facts_view = user_view.health.facts.as_ref().unwrap();
        assert_eq!(facts_view.kernel_version.as_deref(), Some("6.15.0"));
        assert!(facts_view.supports_cpu_spoof);
    }
}
