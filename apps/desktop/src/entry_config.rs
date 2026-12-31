//! An entry hop as the page sends it (ADR 0029), made into the hop's config.

use anclav_domain::{DEFAULT_TOR_PORT, EntryConfig, Exit, ServerId};

use crate::core::Core;
use crate::entry::EntryRouteInput;
use crate::error::{Code, CommandError};
use crate::proxy_views::{parse_proxy_id, typed_proxy};

fn non_empty(s: Option<&String>) -> Option<&str> {
    s.map(|v| v.trim()).filter(|v| !v.is_empty())
}

/// The entry hop the page picked. A proxy comes from the person's proxy list
/// (`saved`, its address and password copied into the hop, as a server's route
/// does); typed `http`/`socks5` hops of older pages still load and save.
pub(crate) fn config_from(
    core: &Core,
    input: &EntryRouteInput,
    current: &EntryConfig,
) -> Result<EntryConfig, CommandError> {
    if input.kind == "saved" {
        let id = parse_proxy_id(input.proxy_id.as_deref().unwrap_or_default())?;
        return match core.proxy_library().resolve(&id)? {
            Exit::Http(p) => Ok(EntryConfig::Http(p)),
            Exit::Socks5(p) => Ok(EntryConfig::Socks5(p)),
            _ => Err(CommandError::new(Code::ProxyNotFound)),
        };
    }
    typed(input, current)
}

fn typed(input: &EntryRouteInput, current: &EntryConfig) -> Result<EntryConfig, CommandError> {
    let build_proxy = || {
        let previous = match (input.kind.as_str(), current) {
            ("http", EntryConfig::Http(p)) | ("socks5", EntryConfig::Socks5(p)) => Some(p),
            _ => None,
        };
        typed_proxy(
            input.endpoint.as_deref(),
            input.user.as_deref(),
            input.password.as_deref(),
            previous,
        )
    };
    match input.kind.as_str() {
        "off" => Ok(EntryConfig::Off),
        "http" => Ok(EntryConfig::Http(build_proxy()?)),
        "socks5" => Ok(EntryConfig::Socks5(build_proxy()?)),
        "tor" => {
            let port = input.port.unwrap_or(DEFAULT_TOR_PORT);
            if port == 0 {
                return Err(CommandError::new(Code::ProxyPort));
            }
            Ok(EntryConfig::Tor { port })
        }
        "sshServer" => {
            let raw = non_empty(input.server_id.as_ref())
                .ok_or_else(|| CommandError::internal("missing entry SSH server id"))?;
            let id = ServerId::try_from(raw)
                .map_err(|_| CommandError::internal(format!("bad server id: {raw}")))?;
            Ok(EntryConfig::SshServer(id))
        }
        "wireguard" => Err(CommandError::internal(
            "a WireGuard entry comes from its .conf file",
        )),
        other => Err(CommandError::internal(format!("unknown entry kind {other}"))),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails by panicking")]

    use anclav_app::SaveProxyInput;
    use anclav_domain::{ProxyKind, ProxyNames};

    use super::*;

    #[test]
    fn typed_hops_never_forward_credentials_to_a_different_endpoint() {
        let mut input = EntryRouteInput {
            kind: "socks5".into(),
            endpoint: Some("hop.example:1080".into()),
            user: Some("alice".into()),
            password: Some(" pw ".into()),
            ..EntryRouteInput::default()
        };
        let saved = typed(&input, &EntryConfig::Off).unwrap();
        input.password = None;
        assert_eq!(typed(&input, &saved).unwrap(), saved);
        input.kind = "http".into();
        assert_eq!(typed(&input, &saved).unwrap_err().code, Code::ProxyPassword);
        input.kind = "socks5".into();
        input.endpoint = Some("other.example:1080".into());
        assert_eq!(typed(&input, &saved).unwrap_err().code, Code::ProxyPassword);
    }

    #[test]
    fn an_entry_hop_takes_a_proxy_of_the_list_with_its_password() {
        let dir = tempfile::tempdir().unwrap();
        let layout = anclav_store_fs::Layout::new(dir.path());
        let vault =
            anclav_store_fs::Vault::for_tests(&layout, anclav_store_fs::ProgramDirs::only(Vec::new()));
        let core = Core::new(
            layout,
            vault,
            std::path::PathBuf::new(),
            std::path::PathBuf::new(),
        );
        let (saved, _) = core
            .proxy_library()
            .save_or_find(
                SaveProxyInput {
                    name: None,
                    kind: ProxyKind::Http,
                    host: "hop.example.com".into(),
                    port: 3128,
                    user: Some("me".into()),
                    password: Some("pw".into()),
                    names: ProxyNames::Proxy,
                    last_check: None,
                },
                &mut rand::rng(),
            )
            .unwrap();
        let input = EntryRouteInput {
            kind: "saved".into(),
            proxy_id: Some(saved.id.to_string()),
            ..EntryRouteInput::default()
        };
        let EntryConfig::Http(p) = config_from(&core, &input, &EntryConfig::Off).unwrap() else {
            unreachable!("an HTTP proxy of the list")
        };
        assert_eq!((p.host(), p.port()), ("hop.example.com", 3128));
        assert_eq!(p.auth().map(|a| a.password.as_str()), Some("pw"));
        let missing = EntryRouteInput {
            kind: "saved".into(),
            proxy_id: Some("abcdef012345".into()),
            ..EntryRouteInput::default()
        };
        assert!(config_from(&core, &missing, &EntryConfig::Off).is_err());
    }
}
