//! Making a server's route relay (ADR 0019): the key it is made for (its own
//! route with its secrets, or another of the person's servers to go through)
//! and the relay itself. It is made while the server's gate is held but not
//! the connections' map, as getting a route ready can take long: Tor's first
//! bootstrap, or opening the other server's own connection. A connection
//! opened another way than the route now kept is closed first, so it is never
//! reused.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anclav_app::{AdapterError, ServerStore, ServerVault, Unreached};
use anclav_domain::{Exit, Server, ServerHop, ServerId, ServerSecrets};

use crate::route::{JumpCall, OpenedWith, Relay, RouteDialer, RouteKey};
use crate::{Result, SshRemote};

/// Reads another kept server and its secrets, for a server reached through it.
pub(crate) type ServersReader = Arc<dyn Fn(&ServerId) -> Result<(Server, ServerSecrets)> + Send + Sync>;

impl SshRemote {
    /// Where a server gone through is read: the app's `servers` and their
    /// secrets in `vault`. Without it, a server reached through another one is
    /// not reached at all.
    #[must_use]
    pub fn with_servers<S, V>(mut self, servers: S, vault: V) -> Self
    where
        S: ServerStore + Send + Sync + 'static,
        V: ServerVault + Send + Sync + 'static,
    {
        self.servers = Some(Arc::new(move |id: &ServerId| {
            let server = servers
                .list()?
                .into_iter()
                .find(|s| &s.id == id)
                .ok_or("the server to go through is not kept any more")?;
            Ok((server, vault.get(id)?))
        }));
        self
    }

    /// Where a server's route keeps Tor's state (the store's place for it,
    /// removed with the server). Without it, a Tor route is not made.
    #[must_use]
    pub fn with_tor_state(mut self, place: impl Fn(&ServerId) -> PathBuf + Send + Sync + 'static) -> Self {
        self.tor_state = Some(Arc::new(place));
        self
    }

    /// What `server`'s relay is made for, with its dialer, `route` being its own
    /// route with its secrets; none when it is reached directly. Going through
    /// another server opens that server's connection first: one it cannot open
    /// is this one's route failing, never a reason to go another way.
    fn route_key(&self, server: &Server, route: &Exit) -> Result<Option<(RouteKey, RouteDialer)>> {
        let Some(via) = &server.via else {
            if matches!(route, Exit::System) {
                return Ok(None);
            }
            let tor = self.tor_state.as_ref().map(|place| place(&server.id));
            let dialer = RouteDialer::for_exit(route, tor.as_deref())?;
            return Ok(Some((RouteKey::Exit(route.clone()), dialer)));
        };
        let Some(servers) = &self.servers else {
            return Err(route_down("the server to go through cannot be read here".into()));
        };
        let (other, secrets) = servers(via)?;
        if other.via.is_some() {
            return Err(route_down(format!(
                "{} itself goes through another server",
                other.name
            )));
        }
        if let Err(e) = anclav_app::RemoteHost::connect(self, &other, &secrets) {
            return Err(match e.downcast::<Unreached>() {
                Ok(why) => route_down(format!("{}: {}", other.name, why.reason)),
                Err(e) => e,
            });
        }
        let jump = self.jump_call(via.clone(), server, Arc::clone(servers));
        Ok(Some((RouteKey::Via { id: via.clone() }, RouteDialer::Via(jump))))
    }

    /// The `ssh -W` to `server` through server `via`, built from the store at
    /// each connection: never a snapshot of `via`'s route as it once was.
    fn jump_call(&self, via: ServerId, server: &Server, servers: ServersReader) -> JumpCall {
        let caller = self.caller.clone();
        let host = server.host.as_str();
        let target = if host.contains(':') {
            format!("[{host}]:{}", server.port)
        } else {
            format!("{host}:{}", server.port)
        };
        JumpCall(Arc::new(move || {
            let (other, _) = servers(&via).map_err(|e| io::Error::other(e.to_string()))?;
            if other.via.is_some() {
                return Err(io::Error::other(format!(
                    "{} itself goes through another server",
                    other.name
                )));
            }
            Ok(caller.call(&other, &["-W", &target]))
        }))
    }

    /// The route's relay, made anew when the route changed; a connection opened
    /// with another route is closed first. The caller holds `server`'s gate and
    /// not the connections' map.
    pub(crate) fn ensure_relay(&self, server: &Server, route: &Exit) -> Result<()> {
        let made = self.route_key(server, route)?;
        let key = made.as_ref().map(|(key, _)| key.clone());
        let (host, port) = (server.host.as_str(), server.port.get());
        let (old, stale) = {
            let mut all = self.lock();
            let open = all.entry(server.id.clone()).or_default();
            let stale = open
                .opened_with
                .as_ref()
                .is_some_and(|with| *with != OpenedWith::of(key.as_ref()));
            if stale {
                open.opened_with = None;
            }
            match &key {
                Some(k) if !stale && open.relay.as_ref().is_some_and(|r| r.serves(k, host, port)) => {
                    return Ok(());
                }
                _ => (open.relay.take(), stale),
            }
        };
        if stale {
            self.exit_master(&server.id);
        }
        // Stopped outside the map's lock: it waits for its thread.
        drop(old);
        let Some((key, dialer)) = made else {
            return Ok(());
        };
        let socket = self.paths(server, true).route.ok_or("no route socket")?;
        let relay = Relay::start(&socket, key, dialer, host, port)?;
        self.lock().entry(server.id.clone()).or_default().relay = Some(relay);
        Ok(())
    }

    /// A machine's server link to `server` (ADR 0034): a relay on `socket`
    /// that reaches it the way it is kept now, directly too, so a later way
    /// can cut what this one carried.
    pub(crate) fn link_relay(
        &self,
        server: &Server,
        secrets: &ServerSecrets,
        socket: &Path,
    ) -> Result<Relay> {
        let route = server.route.clone().join(secrets.route.clone())?;
        let (key, dialer) = self
            .route_key(server, &route)?
            .unwrap_or((RouteKey::Direct, RouteDialer::Direct));
        Ok(Relay::start(
            socket,
            key,
            dialer,
            server.host.as_str(),
            server.port.get(),
        )?)
    }

    /// The open servers whose relay goes through `id`.
    pub(crate) fn going_through(&self, id: &ServerId) -> Vec<ServerId> {
        self.lock()
            .iter()
            .filter(|(_, open)| open.relay.as_ref().is_some_and(|r| r.goes_through(id)))
            .map(|(other, _)| other.clone())
            .collect()
    }
}

fn route_down(reason: String) -> AdapterError {
    Box::new(Unreached {
        hop: ServerHop::Route,
        reason,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails by panicking")]

    use std::sync::Mutex;

    use anclav_app::RemoteHost;
    use anclav_domain::{KeyName, PublicExit, SSH_PORT, ServerHost, ServerKey, ServerName, ServerUser};

    use super::*;

    /// The kept servers, changed by the test as the person would.
    #[derive(Default, Clone)]
    struct Kept(Arc<Mutex<Vec<Server>>>);

    impl ServerStore for Kept {
        fn list(&self) -> Result<Vec<Server>> {
            Ok(self.0.lock().unwrap().clone())
        }
        fn save(&self, server: &Server) -> Result<()> {
            let mut all = self.0.lock().unwrap();
            all.retain(|s| s.id != server.id);
            all.push(server.clone());
            Ok(())
        }
        fn update(&self, _: &ServerId, _: &mut dyn FnMut(&mut Server)) -> Result<Option<Server>> {
            unreachable!()
        }
        fn delete(&self, _: &ServerId) -> Result<()> {
            unreachable!()
        }
    }

    struct NoSecrets;
    impl ServerVault for NoSecrets {
        fn get(&self, _: &ServerId) -> Result<ServerSecrets> {
            Ok(ServerSecrets::default())
        }
        fn set(&self, _: &ServerId, _: &ServerSecrets) -> Result<()> {
            Ok(())
        }
    }

    fn server(id: &str, host: &str) -> Server {
        Server::new(
            ServerId::try_from(id).unwrap(),
            ServerName::try_from(id).unwrap(),
            ServerHost::try_from(host).unwrap(),
            SSH_PORT,
            ServerUser::try_from("me").unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        )
    }

    fn proxy_command(call: &crate::command::Call) -> bool {
        call.args
            .iter()
            .any(|a| a.to_string_lossy().starts_with("ProxyCommand="))
    }

    #[test]
    fn a_server_gone_through_is_dialed_the_way_it_is_kept_now() {
        let run = tempfile::tempdir().unwrap();
        let kept = Kept::default();
        let (b, mut a) = (
            server("00000000000000bb", "198.51.100.2"),
            server("00000000000000aa", "203.0.113.1"),
        );
        a.via = Some(b.id.clone());
        a.route = PublicExit::None;
        kept.save(&b).unwrap();
        kept.save(&a).unwrap();
        let remote = SshRemote::new(
            "/bin/false".into(),
            run.path().to_owned(),
            run.path().to_owned(),
            |id| std::env::temp_dir().join(format!("{id}.kh")),
        )
        .with_servers(kept.clone(), NoSecrets);
        let jump = remote.jump_call(b.id.clone(), &a, Arc::clone(remote.servers.as_ref().unwrap()));
        let first = (jump.0)().unwrap();
        assert!(!proxy_command(&first), "B directly: no route socket");
        assert!(
            first.args.iter().any(|x| x == "203.0.113.1:22"),
            "{:?}",
            first.args
        );

        // The person moves B behind a SOCKS5 proxy: the very next connection of A
        // goes through B's route, never straight to B as before (C1).
        let mut routed = b.clone();
        routed.route = "socks5://127.0.0.1:1080".parse::<Exit>().unwrap().split().0;
        kept.save(&routed).unwrap();
        assert!(proxy_command(&(jump.0)().unwrap()), "B's route is used");

        // B now itself goes through another server, or is gone: A's connection fails.
        let mut chained = b.clone();
        chained.via = Some(ServerId::try_from("00000000000000cc").unwrap());
        kept.save(&chained).unwrap();
        assert!((jump.0)().is_err());
        kept.0.lock().unwrap().retain(|s| s.id != b.id);
        assert!((jump.0)().is_err());
    }

    #[test]
    fn closing_a_server_closes_those_going_through_it() {
        let run = tempfile::tempdir().unwrap();
        let kept = Kept::default();
        let (b, a) = (
            server("00000000000000bb", "198.51.100.2"),
            server("00000000000000aa", "203.0.113.1"),
        );
        kept.save(&b).unwrap();
        let remote = SshRemote::new(
            "/bin/false".into(),
            run.path().to_owned(),
            run.path().to_owned(),
            |id| std::env::temp_dir().join(format!("{id}.kh")),
        )
        .with_servers(kept, NoSecrets);
        let jump = remote.jump_call(b.id.clone(), &a, Arc::clone(remote.servers.as_ref().unwrap()));
        let relay = Relay::start(
            &run.path().join("a.route"),
            RouteKey::Via { id: b.id.clone() },
            RouteDialer::Via(jump),
            "203.0.113.1",
            22,
        )
        .unwrap();
        remote.lock().entry(a.id.clone()).or_default().relay = Some(relay);
        remote.lock().entry(b.id.clone()).or_default();
        assert_eq!(remote.going_through(&b.id), vec![a.id.clone()]);
        remote.disconnect(&b.id).unwrap();
        assert!(
            remote.lock().get(&a.id).is_none(),
            "A's connection and relay are gone too"
        );
        assert!(!run.path().join("a.route").exists());
    }
}
