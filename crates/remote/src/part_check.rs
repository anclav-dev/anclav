//! A start on a server checks that the server's remote part is the one this app
//! carries (ADR 0019): the machine would run that part's VMM, so a part from
//! another release (an update of the app never updates the servers) speaks
//! another control protocol and drops what it does not know, and restarting
//! it never helps. The start is refused with what to update instead.

use anclav_app::{ServerPartSkew, ServerParts};
use anclav_domain::{PartSkew, Server, ServerHealth, part_skew};

use crate::machines::{RemoteMachines, Result};
use crate::parts::LocalParts;

impl<P, S, K> RemoteMachines<P, S, K> {
    /// Compares every server's part with `parts` (the ones this app carries)
    /// before a start there.
    #[must_use]
    pub fn with_parts(mut self, parts: LocalParts) -> Self {
        self.parts = Some(parts);
        self
    }

    /// Refuses a start on `server` when its last check found a remote part that
    /// is not this app's (see [`check_part`]).
    pub(crate) fn check_part(&self, server: &Server) -> Result<()> {
        check_part(self.parts.as_ref(), server)
    }
}

/// Refuses a start on `server` when its last check found a remote part that is
/// not the one in `parts`. Nothing to compare (no part there yet, a build that
/// carries none, an unchecked server) is left to the start itself.
fn check_part(parts: Option<&LocalParts>, server: &Server) -> Result<()> {
    let Some(parts) = parts else {
        return Ok(());
    };
    let ServerHealth::Checked { facts } = &server.health else {
        return Ok(());
    };
    let (Some(installed), Some(arch)) = (&facts.part, server.arch.or_else(|| facts.arch())) else {
        return Ok(());
    };
    let Some(carried) = parts.version(arch)? else {
        return Ok(());
    };
    let newer = match part_skew(installed, &carried) {
        PartSkew::Same => return Ok(()),
        PartSkew::Older => false,
        PartSkew::Newer => true,
    };
    Err(Box::new(ServerPartSkew {
        server: server.name.to_string(),
        installed: installed.to_string(),
        app: carried.to_string(),
        newer,
    }))
}

#[cfg(test)]
mod tests {
    use anclav_domain::{
        KeyName, SSH_PORT, ServerFacts, ServerHost, ServerId, ServerKey, ServerName, ServerUser,
    };

    use super::*;
    use crate::MANIFEST;

    const FACTS: &str = "os=Linux\nmachine=aarch64\nkernel=6.15.0\nkvm=usable\nfree_kib=209715200\n\
                         systemd_user=yes\nlinger=yes\n";

    fn server(part: Option<&str>) -> Server {
        let mut server = Server::new(
            ServerId::try_from("0123456789abcdef").unwrap(),
            ServerName::try_from("box").unwrap(),
            ServerHost::try_from("box.example.com").unwrap(),
            SSH_PORT,
            ServerUser::try_from("anclav").unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        );
        let probe = match part {
            Some(v) => format!("{FACTS}part={v}\n"),
            None => FACTS.to_owned(),
        };
        server.health = ServerHealth::Checked {
            facts: ServerFacts::parse(&probe),
        };
        server
    }

    fn carried(dir: &std::path::Path) -> LocalParts {
        let manifest = r#"{"parts":[{"arch":"arm64","version":"0.3.7+abc1234567","file":"p.tar.gz","sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}]}"#;
        std::fs::write(dir.join(MANIFEST), manifest).unwrap();
        LocalParts::new(Some(dir.to_owned()))
    }

    #[test]
    fn a_start_is_refused_on_a_server_whose_part_is_another_releases() {
        let dir = tempfile::tempdir().unwrap();
        let parts = carried(dir.path());
        let check = |part: Option<&str>| {
            check_part(Some(&parts), &server(part))
                .err()
                .map(|e| *e.downcast::<ServerPartSkew>().unwrap())
        };
        assert!(
            check_part(None, &server(Some("0.1.0"))).is_ok(),
            "nothing to compare with"
        );

        assert!(check(Some("0.3.7+abc1234567")).is_none(), "the same part");
        assert!(check(None).is_none(), "no part yet: the start says so itself");
        let older = check(Some("0.3.5+0123456789")).unwrap();
        assert!(!older.newer);
        assert_eq!(
            (older.installed.as_str(), older.app.as_str()),
            ("0.3.5+0123456789", "0.3.7+abc1234567")
        );
        assert!(older.to_string().contains("update the server part"), "{older}");
        assert!(
            check(Some("0.3.7+fff0000000")).is_some_and(|s| !s.newer),
            "another build"
        );
        let newer = check(Some("0.4.0+fff0000000")).unwrap();
        assert!(newer.newer);
        assert!(newer.to_string().contains("update this app"), "{newer}");
    }
}
