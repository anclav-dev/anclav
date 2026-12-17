//! A server reached through another of the person's servers (ADR 0019): ssh
//! opens the connection from that server (`ssh -W`), so this one sees that
//! server's address, never this computer's. One step only: the server gone
//! through is reached directly or by its own route, never through a third,
//! so no chain or loop can form.

use crate::secrets::PublicExit;
use crate::server::{Server, ServerError, ServerId};

impl Server {
    /// Whether the app reaches it some other way than directly.
    pub fn routed(&self) -> bool {
        self.via.is_some() || !matches!(self.route, PublicExit::System)
    }
}

/// Whether `server` may be reached through `via`, among every kept server:
/// `via` is another one, kept, and reached without a further server, and no
/// server goes through `server` itself.
pub fn check_via(server: &ServerId, via: &ServerId, servers: &[Server]) -> Result<(), ServerError> {
    if server == via {
        return Err(ServerError::Via);
    }
    let through = servers.iter().find(|s| &s.id == via).ok_or(ServerError::Via)?;
    if through.via.is_some() || servers.iter().any(|s| s.via.as_ref() == Some(server)) {
        return Err(ServerError::Via);
    }
    Ok(())
}

/// The names of the servers reached through `id`.
pub fn gone_through(id: &ServerId, servers: &[Server]) -> Vec<String> {
    servers
        .iter()
        .filter(|s| s.via.as_ref() == Some(id))
        .map(|s| s.name.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;

    use super::*;
    use crate::KeyName;
    use crate::server::{SSH_PORT, ServerHost, ServerKey, ServerName, ServerUser};

    fn server(seed: u64, name: &str) -> Server {
        Server::new(
            ServerId::generate(&mut rand::rngs::StdRng::seed_from_u64(seed)),
            ServerName::try_from(name).unwrap(),
            ServerHost::try_from("203.0.113.5").unwrap(),
            SSH_PORT,
            ServerUser::try_from("me").unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        )
    }

    #[test]
    fn a_server_goes_through_one_other_server_only() {
        let (mut a, b, c) = (server(1, "a"), server(2, "b"), server(3, "c"));
        let all = [a.clone(), b.clone(), c.clone()];
        assert!(!a.routed());
        assert_eq!(check_via(&a.id, &b.id, &all), Ok(()));
        assert_eq!(check_via(&a.id, &a.id, &all), Err(ServerError::Via), "not itself");
        let gone = server(9, "gone");
        assert_eq!(
            check_via(&a.id, &gone.id, &all),
            Err(ServerError::Via),
            "kept only"
        );

        a.via = Some(b.id.clone());
        assert!(a.routed());
        let all = [a.clone(), b.clone(), c.clone()];
        assert_eq!(check_via(&c.id, &a.id, &all), Err(ServerError::Via), "no chain");
        assert_eq!(
            check_via(&b.id, &c.id, &all),
            Err(ServerError::Via),
            "b is gone through"
        );
        assert_eq!(
            check_via(&a.id, &c.id, &all),
            Ok(()),
            "a may change where it goes through"
        );
        assert_eq!(gone_through(&b.id, &all), vec!["a".to_owned()]);
        assert!(gone_through(&a.id, &all).is_empty());
    }

    #[test]
    fn a_server_gone_through_is_kept_and_an_older_app_reaches_nothing() {
        let (mut a, b) = (server(1, "a"), server(2, "b"));
        a.via = Some(b.id.clone());
        a.route = PublicExit::None;
        let json = serde_json::to_value(&a).unwrap();
        assert_eq!(json["via"], serde_json::Value::String(b.id.to_string()));
        let read: Server = serde_json::from_value(json).unwrap();
        assert_eq!(read, a);
        let plain = serde_json::to_value(&b).unwrap();
        assert!(plain.get("via").is_none(), "absent when not set: {plain}");
    }
}
