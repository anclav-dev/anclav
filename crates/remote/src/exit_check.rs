//! A profile on a server never takes a saved server's login key along as its
//! exit (ADR 0034): an exit's key reaches the machine's server, and a key of a
//! login user forwards everything that user may reach there (its Unix sockets,
//! other profiles' machines, root's when the login is root).

use anclav_app::{ExitOnLoginUser, ServerStore};
use anclav_domain::{Exit, Server};

use crate::machines::Result;

/// Refuses `exit` for a machine on server `on` when it signs in as the login
/// user of another of `servers` (on `on` itself, the machine's VMM already
/// runs as that user).
pub(crate) fn refuse_login_exit(servers: &impl ServerStore, on: &Server, exit: &Exit) -> Result<()> {
    let Exit::Ssh(ssh) = exit else {
        return Ok(());
    };
    let login = |s: &Server| {
        let matches = |host: &str, port: u16, user: &str| {
            host.eq_ignore_ascii_case(s.host.as_str()) && port == s.port.get() && user == s.user.as_str()
        };
        s.id != on.id
            && (matches(&ssh.host, ssh.port, &ssh.user)
                || ssh
                    .jump
                    .as_deref()
                    .is_some_and(|j| matches(&j.host, j.port, &j.user)))
    };
    match servers.list()?.into_iter().find(login) {
        Some(server) => Err(Box::new(ExitOnLoginUser {
            server: server.name.to_string(),
        })),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use anclav_app::{AdapterError, AppError};
    use anclav_domain::{
        KeyName, ProxyNames, SSH_PORT, ServerHost, ServerId, ServerKey, ServerName, ServerUser, SshExit,
        TUNNEL_USER,
    };

    use super::*;

    struct Saved(Server);
    impl ServerStore for Saved {
        fn list(&self) -> std::result::Result<Vec<Server>, AdapterError> {
            Ok(vec![self.0.clone()])
        }
        fn save(&self, _: &Server) -> std::result::Result<(), AdapterError> {
            unreachable!()
        }
        fn update(
            &self,
            _: &ServerId,
            _: &mut dyn FnMut(&mut Server),
        ) -> std::result::Result<Option<Server>, AdapterError> {
            unreachable!()
        }
        fn delete(&self, _: &ServerId) -> std::result::Result<(), AdapterError> {
            unreachable!()
        }
    }

    fn exit(user: &str) -> Exit {
        Exit::Ssh(Box::new(SshExit {
            host: "box.example.com".into(),
            port: 22,
            user: user.into(),
            host_key: String::new(),
            names: ProxyNames::Proxy,
            private_key: String::new(),
            passphrase: None,
            jump: None,
            server: None,
        }))
    }

    fn server(id: &str, host: &str) -> Server {
        Server::new(
            ServerId::try_from(id).unwrap(),
            ServerName::try_from("box").unwrap(),
            ServerHost::try_from(host).unwrap(),
            SSH_PORT,
            ServerUser::try_from("root").unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        )
    }

    #[test]
    fn a_machine_on_a_server_never_exits_as_another_servers_login_user() {
        let saved = Saved(server("0123456789abcdef", "box.example.com"));
        let other = server("fedcba9876543210", "a.example.com");
        let refused = refuse_login_exit(&saved, &other, &exit("root")).unwrap_err();
        assert!(matches!(
            AppError::at("start the machine", refused),
            AppError::ExitKeyStaysHere { server } if server == "box"
        ));
        refuse_login_exit(&saved, &other, &exit(TUNNEL_USER)).unwrap();
        if let (Exit::Ssh(mut target), Exit::Ssh(jump)) = (exit(TUNNEL_USER), exit("root")) {
            target.jump = Some(Box::new(anclav_domain::SshJumpHost {
                host: jump.host.clone(),
                port: jump.port,
                user: jump.user.clone(),
                host_key: String::new(),
                private_key: String::new(),
                passphrase: None,
            }));
            assert!(refuse_login_exit(&saved, &other, &Exit::Ssh(target)).is_err());
        }
        refuse_login_exit(&saved, &other, &Exit::System).unwrap();
        refuse_login_exit(&saved, &saved.0, &exit("root")).unwrap();
    }
}
