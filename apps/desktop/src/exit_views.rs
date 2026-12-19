//! Exit summary and detail wire views (`views.rs`).

use anclav_app::ProxyStore;
use anclav_domain::{ProxyKind, ProxyNames, PublicExit, SavedProxy};
use serde::Serialize;

use crate::ssh_exit::SshExitView;

pub fn exit_kind(exit: &PublicExit) -> &'static str {
    match exit {
        PublicExit::None => "none",
        PublicExit::System => "system",
        PublicExit::Http(_) => "http",
        PublicExit::Socks5(_) | PublicExit::Saved { .. } => "socks5",
        PublicExit::WireGuard(_) => "wireguard",
        PublicExit::Tor(_) => "tor",
        PublicExit::Ssh(_) => "ssh",
    }
}

pub fn exit_kind_for(exit: &PublicExit, saved: Option<&SavedProxy>) -> &'static str {
    if let PublicExit::Saved { .. } = exit
        && let Some(saved) = saved
    {
        return match saved.kind {
            ProxyKind::Http => "http",
            ProxyKind::Socks5 => "socks5",
        };
    }
    exit_kind(exit)
}

pub fn exit_kind_with(exit: &PublicExit, proxies: &impl ProxyStore) -> &'static str {
    let saved = match exit {
        PublicExit::Saved { id } => proxies.load(id).ok().flatten(),
        _ => None,
    };
    exit_kind_for(exit, saved.as_ref())
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitView {
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// A password is saved (it is never sent here).
    pub has_password: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub names: Option<&'static str>,
    /// WireGuard: the address inside the tunnel.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Shared proxy library id when the profile references a saved proxy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_proxy_id: Option<String>,
    /// Optional user-assigned name of the referenced saved proxy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_proxy_name: Option<String>,
    /// Optional Tor bridge lines when `kind == "tor"`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bridges: Vec<String>,
    /// Public SSH proxy exit metadata when `kind == "ssh"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ssh: Option<SshExitView>,
}

pub fn exit_for(e: &PublicExit, saved: Option<&SavedProxy>) -> ExitView {
    if let PublicExit::Saved { id } = e
        && let Some(saved) = saved
    {
        let mut view = exit(&saved.public_exit());
        view.saved_proxy_id = Some(id.to_string());
        view.saved_proxy_name.clone_from(&saved.name);
        return view;
    }
    exit(e)
}

pub fn exit(e: &PublicExit) -> ExitView {
    let kind = exit_kind(e);
    match e {
        PublicExit::None | PublicExit::System => ExitView {
            kind,
            ..ExitView::default()
        },
        PublicExit::Http(p) | PublicExit::Socks5(p) => ExitView {
            kind,
            endpoint: Some(if p.host.contains(':') {
                format!("[{}]:{}", p.host, p.port)
            } else {
                format!("{}:{}", p.host, p.port)
            }),
            user: p.user.clone(),
            // A proxy login is a user with a password, kept in the vault.
            has_password: p.user.is_some(),
            names: Some(match p.names {
                ProxyNames::Proxy => "proxy",
                ProxyNames::Host => "host",
            }),
            ..ExitView::default()
        },
        PublicExit::WireGuard(w) => ExitView {
            kind,
            endpoint: Some(w.endpoint.to_string()),
            address: Some(format!("{}/{}", w.address.addr, w.address.prefix)),
            ..ExitView::default()
        },
        PublicExit::Saved { id } => ExitView {
            kind,
            saved_proxy_id: Some(id.to_string()),
            ..ExitView::default()
        },
        PublicExit::Tor(cfg) => ExitView {
            kind,
            bridges: cfg.bridges.clone(),
            ..ExitView::default()
        },
        PublicExit::Ssh(s) => crate::ssh_exit::exit_view(s),
    }
}
