//! A server's route as the page picks it (ADR 0019): directly, the app's own
//! Tor client, a proxy of the person's library (`saved`: its address and
//! password are copied into the server's route, kept in the Keychain), a
//! WireGuard tunnel, or another kept server to go through (`server`).

use anclav_domain::{Exit, ServerId};

use crate::core::Core;
use crate::error::CommandResult;
use crate::proxy_views::parse_proxy_id;
use crate::servers::server_id;
use crate::servers_wg::{PendingRestore, PendingServerWg, RouteInput, resolve_route};

/// What the page picked: a route, or another server to go through.
pub(crate) enum Picked {
    Route(Box<PickedRoute>),
    Via(ServerId),
}

/// A route, with what to give back to the pending WireGuard store if keeping
/// it fails.
pub(crate) struct PickedRoute {
    pub(crate) route: Exit,
    pub(crate) restore: Option<PendingRestore>,
}

fn route(route: Exit, restore: Option<PendingRestore>) -> Picked {
    Picked::Route(Box::new(PickedRoute { route, restore }))
}

pub(crate) fn picked_route(
    core: &Core,
    input: &RouteInput,
    current: &Exit,
    pending: &PendingServerWg,
) -> CommandResult<Picked> {
    match input.kind.as_str() {
        "server" => Ok(Picked::Via(server_id(
            input.server_id.as_deref().unwrap_or_default(),
        )?)),
        "saved" => {
            let id = parse_proxy_id(input.proxy_id.as_deref().unwrap_or_default())?;
            Ok(route(core.proxy_library().resolve(&id)?, None))
        }
        _ => {
            let (exit, restore) = resolve_route(input, current, pending)?;
            Ok(route(exit, restore))
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails by panicking")]

    use anclav_app::SaveProxyInput;
    use anclav_domain::{ProxyKind, ProxyNames};

    use super::*;

    fn test_core(dir: &std::path::Path) -> Core {
        let layout = anclav_store_fs::Layout::new(dir);
        let vault =
            anclav_store_fs::Vault::for_tests(&layout, anclav_store_fs::ProgramDirs::only(Vec::new()));
        Core::new(
            layout,
            vault,
            std::path::PathBuf::new(),
            std::path::PathBuf::new(),
        )
    }

    fn input(kind: &str) -> RouteInput {
        RouteInput {
            kind: kind.into(),
            ..RouteInput::default()
        }
    }

    #[test]
    fn the_page_picks_tor_a_library_proxy_or_another_server() {
        let dir = tempfile::tempdir().unwrap();
        let core = test_core(dir.path());
        let pending = PendingServerWg::default();

        let Picked::Route(tor) = picked_route(&core, &input("tor"), &Exit::None, &pending).unwrap() else {
            unreachable!("Tor is a route")
        };
        assert!(
            matches!(tor.route, Exit::Tor(_)) && tor.restore.is_none(),
            "{:?}",
            tor.route
        );

        let (saved, _) = core
            .proxy_library()
            .save_or_find(
                SaveProxyInput {
                    name: Some("home".into()),
                    kind: ProxyKind::Socks5,
                    host: "proxy.example.com".into(),
                    port: 1080,
                    user: Some("alice".into()),
                    password: Some("pw".into()),
                    names: ProxyNames::Proxy,
                    last_check: None,
                },
                &mut rand::rng(),
            )
            .unwrap();
        let picked = RouteInput {
            proxy_id: Some(saved.id.to_string()),
            ..input("saved")
        };
        let Picked::Route(saved) = picked_route(&core, &picked, &Exit::None, &pending).unwrap() else {
            unreachable!("a library proxy is a route")
        };
        let Exit::Socks5(p) = saved.route else {
            unreachable!("a library SOCKS5 proxy")
        };
        assert_eq!((p.host(), p.port()), ("proxy.example.com", 1080));
        assert_eq!(
            p.auth().map(|a| a.password.as_str()),
            Some("pw"),
            "its password from the vault"
        );

        let via = RouteInput {
            server_id: Some("00112233445566aa".into()),
            ..input("server")
        };
        assert!(matches!(
            picked_route(&core, &via, &Exit::None, &pending).unwrap(),
            Picked::Via(id) if id.as_str() == "00112233445566aa"
        ));
        assert!(picked_route(&core, &input("server"), &Exit::None, &pending).is_err());
    }
}
