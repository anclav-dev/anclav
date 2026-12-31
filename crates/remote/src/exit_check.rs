//! A profile on a server never takes a saved server's login key along as its
//! exit (ADR 0034): an exit's key reaches the machine's server, and a key of a
//! login user forwards everything that user may reach there (its Unix sockets,
//! other profiles' machines, root's when the login is root).

use std::net::IpAddr;

use anclav_app::{ExitOnLoginUser, ServerStore};
use anclav_domain::{Exit, PublicExit, Server, ServerId};

use crate::machines::Result;

fn canonical_host(host: &str) -> String {
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V6(v6)) => v6
            .to_ipv4_mapped()
            .map_or(IpAddr::V6(v6), IpAddr::V4)
            .to_string(),
        Ok(IpAddr::V4(v4)) => v4.to_string(),
        Err(_) => host.to_ascii_lowercase(),
    }
}

/// Refuses `exit` for a machine on server `on` when it signs in as the login
/// user of another of `servers` (on `on` itself, the machine's VMM already
/// runs as that user).
pub(crate) fn refuse_login_exit(servers: &impl ServerStore, on: &Server, exit: &Exit) -> Result<()> {
    let Exit::Ssh(ssh) = exit else {
        return Ok(());
    };
    let login = |s: &Server| {
        let server_host = canonical_host(s.host.as_str());
        let matches = |host: &str, port: u16, user: &str| {
            canonical_host(host) == server_host && port == s.port.get() && user == s.user.as_str()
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

/// Refuses an SSH exit on a remote KVM server when its target (`ssh.host` /
/// `ssh.server`) or bastion (`ssh.jump`) matches a saved server that requires a
/// route (`routed_at`), since a remote VMM cannot use this computer's local
/// server link and would dial directly.
pub(crate) fn refuse_routed_exit(
    servers: &impl ServerStore,
    profile_exit: &PublicExit,
    plan_exit: &Exit,
) -> Result<()> {
    let needs_check = matches!(plan_exit, Exit::Ssh(_)) || matches!(profile_exit, PublicExit::Ssh(_));
    if !needs_check {
        return Ok(());
    }
    let all = servers.list()?;
    let check_host = |host: &str, port: u16, what: &str| -> Result<()> {
        if let Some(server) = anclav_app::routed_at(&all, host, port) {
            return Err(format!(
                "the {what} targets routed server {:?}, which requires a saved server route",
                server.name
            )
            .into());
        }
        Ok(())
    };
    let check_server = |id: Option<&ServerId>| -> Result<()> {
        if let Some(id) = id
            && let Some(server) = all.iter().find(|s| &s.id == id && s.routed())
        {
            return Err(format!(
                "the SSH exit targets routed server {:?}, which requires a saved server route",
                server.name
            )
            .into());
        }
        Ok(())
    };
    if let Exit::Ssh(ssh) = plan_exit {
        check_server(ssh.server.as_ref())?;
        check_host(&ssh.host, ssh.port, "SSH exit")?;
        if let Some(jump) = &ssh.jump {
            check_host(&jump.host, jump.port, "SSH jump host")?;
        }
    }
    if let PublicExit::Ssh(ssh) = profile_exit {
        check_server(ssh.server.as_ref())?;
        check_host(&ssh.host, ssh.port, "SSH exit")?;
        if let Some(jump) = &ssh.jump {
            check_host(&jump.host, jump.port, "SSH jump host")?;
        }
    }
    Ok(())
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

    #[test]
    fn login_and_routed_checks_match_non_canonical_ipv6_and_ipv4_mapped_hosts() {
        let other = server("fedcba9876543210", "a.example.com");
        let saved_v6 = Saved(server("0123456789abcdef", "2001:db8::1"));
        let mut exit_v6 = exit("root");
        if let Exit::Ssh(ref mut s) = exit_v6 {
            s.host = "2001:0db8::1".into();
        }
        assert!(refuse_login_exit(&saved_v6, &other, &exit_v6).is_err());

        let mut routed_v4 = server("0123456789abcde0", "198.51.100.10");
        routed_v4.route = "socks5://127.0.0.1:1080"
            .parse::<Exit>()
            .unwrap()
            .split()
            .0;
        let saved_v4 = Saved(routed_v4);
        let mut exit_mapped = exit("root");
        if let Exit::Ssh(ref mut s) = exit_mapped {
            s.host = "::ffff:198.51.100.10".into();
        }
        assert!(refuse_login_exit(&saved_v4, &other, &exit_mapped).is_err());
        assert!(refuse_routed_exit(&saved_v4, &PublicExit::None, &exit_mapped).is_err());

        let mut via_routed_jump = exit(TUNNEL_USER);
        if let Exit::Ssh(ref mut s) = via_routed_jump {
            s.jump = Some(Box::new(anclav_domain::SshJumpHost {
                host: "::ffff:198.51.100.10".into(),
                port: 22,
                user: TUNNEL_USER.into(),
                host_key: String::new(),
                private_key: String::new(),
                passphrase: None,
            }));
        }
        assert!(refuse_routed_exit(&saved_v4, &PublicExit::None, &via_routed_jump).is_err());
    }
}
