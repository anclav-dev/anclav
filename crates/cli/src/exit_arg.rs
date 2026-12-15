//! The `--exit` arguments. Secrets never go on the command line (they would stay in
//! the shell's history and the process list): a proxy URL names only its user and
//! the password is typed without echo, read from `--password-file`, or read from
//! standard input; a WireGuard exit is a file. The one exception is `--proxy`, the
//! line a proxy provider hands out, which the person chose to paste whole: `--proxy -`
//! reads it without echo or from standard input instead.

use std::path::{Path, PathBuf};

use anclav_domain::{
    Credentials, Exit, Proxy, ProxyKind, ProxyLine, ProxyNames, PublicExit, TorConfig, UrlPassword, WireGuard,
};
use anyhow::{Context, Result, bail};

use crate::secret_input::{first_line, read_secret};

#[derive(clap::Args, Debug, Default)]
#[command(group = clap::ArgGroup::new("exit_source").args(["exit", "proxy", "wg"]))]
pub struct ExitArgs {
    /// Where the machine's traffic leaves: none, direct/system, tor, http://[user@]host:port,
    /// socks5://[user@]host:port or wireguard:<wg-quick .conf file>. Takes effect on
    /// the next start.
    #[arg(long)]
    pub exit: Option<String>,
    /// Optional Tor bridge line (`obfs4 ...`, `snowflake ...`, `webtunnel ...`); repeatable.
    /// Implies `--exit tor` when no other exit flag is given.
    #[arg(long = "tor-bridge", value_name = "LINE")]
    pub tor_bridge: Vec<String>,
    /// A proxy as one line: scheme://user:pass@host:port, user:pass@host:port,
    /// host:port:user:pass, host:port@user:pass or host:port (an IPv6 host in
    /// brackets; user and password may be % escaped in the forms with an @). Without a scheme (http,
    /// socks5, socks5h, socks) the profile's current proxy type is kept. The line
    /// holds the password, so the shell keeps it in its history: `-` reads the line
    /// from standard input (typed without echo at a terminal) instead.
    #[arg(long)]
    pub proxy: Option<String>,
    /// A WireGuard `wg-quick` `.conf` file (keeps private keys off the command line).
    #[arg(long)]
    pub wg: Option<PathBuf>,
    /// A proxy's password, from the first line of this file (else it is asked for,
    /// or read from standard input when that is not a terminal).
    #[arg(long, requires = "exit_source")]
    pub password_file: Option<PathBuf>,
    /// Who resolves names for a proxy: proxy (default) or host.
    #[arg(long, requires = "exit_source", value_parser = parse_names)]
    pub names: Option<ProxyNames>,
}

/// Printed as `WARNING: …` when `--names host` is given.
pub(crate) const HOST_NAMES_WARNING: &str = "with --names host this computer's DNS and your internet provider \
see every site name the machine visits, leaking visited domains outside the proxy exit; the default, proxy, keeps DNS inside the proxy";

fn parse_names(s: &str) -> Result<ProxyNames, String> {
    match s {
        "proxy" => Ok(ProxyNames::Proxy),
        "host" => Ok(ProxyNames::Host),
        _ => Err("proxy or host".into()),
    }
}

impl ExitArgs {
    /// The exit a new profile gets, if any: it has no proxy type to keep.
    pub fn exit_for_new(&self) -> Result<Option<Exit>> {
        self.exit(&PublicExit::None)
    }

    /// The exit these arguments describe, if any. `current`: the profile's exit now;
    /// a `--proxy` line without a scheme keeps its type of proxy.
    pub fn exit(&self, current: &PublicExit) -> Result<Option<Exit>> {
        let exit = match (&self.exit, &self.proxy, &self.wg) {
            (Some(url), _, _) => parse(url, self.password_file.as_ref())?,
            (None, Some(line), _) => from_line(line, current, self.password_file.as_ref())?,
            (None, None, Some(path)) => {
                if self.password_file.is_some() {
                    bail!("--password-file is for proxy exits");
                }
                from_wg_file(path)?
            }
            (None, None, None) if !self.tor_bridge.is_empty() => Exit::Tor(TorConfig::default()),
            (None, None, None) => return Ok(None),
        };
        let exit = if self.tor_bridge.is_empty() {
            exit
        } else {
            match exit {
                Exit::Tor(_) => Exit::Tor(TorConfig::new(self.tor_bridge.clone())?),
                _ => bail!("--tor-bridge is only for Tor exits"),
            }
        };
        let Some(names) = self.names else {
            return Ok(Some(exit));
        };
        if names == ProxyNames::Host {
            println!("WARNING: {HOST_NAMES_WARNING}");
        }
        match exit {
            Exit::Http(p) => Ok(Some(Exit::Http(p.with_names(names)))),
            Exit::Socks5(p) => Ok(Some(Exit::Socks5(p.with_names(names)))),
            _ => bail!("--names is for proxy exits"),
        }
    }
}

fn from_line(line: &str, current: &PublicExit, password_file: Option<&PathBuf>) -> Result<Exit> {
    let from_stdin = line == "-";
    let line = if from_stdin {
        read_secret("proxy line: ")?
    } else {
        line.to_owned()
    };
    let parsed = ProxyLine::parse(&line)?;
    // A password on the command line is seen by every process and kept by the shell.
    if parsed.password.is_some() && !from_stdin {
        bail!("this line carries a password: pass `--proxy -` and paste it at the prompt");
    }
    let kept = match current {
        PublicExit::Http(_) => Some(ProxyKind::Http),
        PublicExit::Socks5(_) => Some(ProxyKind::Socks5),
        _ => None,
    };
    let kind = parsed
        .kind
        .or(kept)
        .context("the line names no type and the profile has no proxy: start it with http:// or socks5://")?;
    let auth = match (parsed.user, parsed.password) {
        (None, _) => None,
        (Some(_), Some(_)) if password_file.is_some() => bail!("the password was given twice"),
        (Some(user), Some(password)) => Some(Credentials { user, password }),
        (Some(user), None) => Some(Credentials {
            user,
            password: password(password_file)?,
        }),
    };
    let proxy = Proxy::new(&parsed.host, parsed.port, auth)?;
    Ok(match kind {
        ProxyKind::Http => Exit::Http(proxy),
        ProxyKind::Socks5 => Exit::Socks5(proxy),
    })
}

fn from_wg_file(path: &Path) -> Result<Exit> {
    // A file, so the keys stay off the command line too.
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    Ok(Exit::WireGuard(Box::new(WireGuard::from_conf(&text)?)))
}

fn parse(url: &str, password_file: Option<&PathBuf>) -> Result<Exit> {
    if url.trim().eq_ignore_ascii_case("direct") {
        return Ok(Exit::System);
    }
    if let Some(path) = url.strip_prefix("wireguard:") {
        return from_wg_file(Path::new(path));
    }
    match Exit::url_password(url) {
        UrlPassword::Included => bail!(
            "leave the password out of the URL: give user@host:port, then type the \
             password when asked or give --password-file"
        ),
        UrlPassword::NotNeeded => Ok(Exit::from_url(url, None)?),
        UrlPassword::Wanted => Ok(Exit::from_url(url, Some(&password(password_file)?))?),
    }
}

fn password(file: Option<&PathBuf>) -> Result<String> {
    if let Some(path) = file {
        let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        return Ok(first_line(&text));
    }
    read_secret("proxy password: ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(exit: &str) -> ExitArgs {
        ExitArgs {
            exit: Some(exit.into()),
            ..ExitArgs::default()
        }
    }

    #[test]
    fn a_password_in_the_url_is_refused_without_repeating_it() {
        let err = args("socks5://alice:s3cret@127.0.0.1:1080")
            .exit(&PublicExit::None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("leave the password out"), "{err}");
        assert!(!err.contains("s3cret"));
        assert_eq!(
            args("system").exit(&PublicExit::None).unwrap(),
            Some(Exit::System)
        );
        assert_eq!(
            args("direct").exit(&PublicExit::None).unwrap(),
            Some(Exit::System)
        );
        assert_eq!(args("none").exit(&PublicExit::None).unwrap(), Some(Exit::None));
        assert_eq!(
            args("tor").exit(&PublicExit::None).unwrap(),
            Some(Exit::Tor(TorConfig::default()))
        );
    }

    #[test]
    fn tor_bridge_flag_configures_tor_exit_and_rejects_other_exits() {
        let bridge = "obfs4 192.0.2.1:443 0123456789ABCDEF0123456789ABCDEF01234567 cert=abcd iat-mode=0";
        let a = ExitArgs {
            tor_bridge: vec![bridge.into()],
            ..ExitArgs::default()
        };
        assert_eq!(
            a.exit(&PublicExit::None).unwrap(),
            Some(Exit::Tor(TorConfig::new(vec![bridge.into()]).unwrap()))
        );
        let conflict = ExitArgs {
            exit: Some("system".into()),
            tor_bridge: vec![bridge.into()],
            ..ExitArgs::default()
        };
        assert!(conflict.exit(&PublicExit::None).is_err());
    }

    #[test]
    fn wg_flag_loads_wireguard_conf_without_leaking_keys() {
        let dir = tempfile::tempdir().unwrap();
        let conf = dir.path().join("wg0.conf");
        let priv_key = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
        let pub_key = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";
        std::fs::write(
            &conf,
            format!(
                "[Interface]\nPrivateKey = {priv_key}\nAddress = 10.66.0.2/32\n\
                 [Peer]\nPublicKey = {pub_key}\nEndpoint = vpn.example.com:51820\nAllowedIPs = 0.0.0.0/0\n"
            ),
        )
        .unwrap();
        let parsed = ExitArgs {
            wg: Some(conf),
            ..ExitArgs::default()
        }
        .exit(&PublicExit::None)
        .unwrap();
        let Some(Exit::WireGuard(wg)) = parsed else {
            unreachable!("a WireGuard exit");
        };
        assert_eq!(wg.endpoint.host, "vpn.example.com");
        assert!(!Exit::WireGuard(wg).public().to_string().contains(priv_key));
    }

    #[test]
    fn the_password_comes_from_a_file_and_names_from_a_flag() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pw");
        std::fs::write(&file, "s3cret\nignored\n").unwrap();
        let a = ExitArgs {
            exit: Some("socks5://alice@127.0.0.1:1080".into()),
            password_file: Some(file),
            names: Some(ProxyNames::Host),
            ..ExitArgs::default()
        };
        let Some(Exit::Socks5(p)) = a.exit(&PublicExit::None).unwrap() else {
            unreachable!("a SOCKS5 exit");
        };
        assert_eq!(p.auth().unwrap().password, "s3cret");
        assert_eq!(p.names(), ProxyNames::Host);
    }

    #[test]
    fn names_go_through_the_proxy_unless_the_host_is_asked_for() {
        let Some(Exit::Socks5(p)) = args("socks5://127.0.0.1:1080").exit(&PublicExit::None).unwrap() else {
            unreachable!("a SOCKS5 exit");
        };
        assert_eq!(p.names(), ProxyNames::Proxy);
        let Some(Exit::Http(p)) = line("1.2.3.4:3128").exit(&http_exit()).unwrap() else {
            unreachable!("an HTTP exit");
        };
        assert_eq!(p.names(), ProxyNames::Proxy, "a line names no resolver");
        assert!(HOST_NAMES_WARNING.contains("DNS") && HOST_NAMES_WARNING.contains("internet provider"));
    }

    fn http_exit() -> PublicExit {
        "http://h.example:3128".parse::<Exit>().unwrap().public()
    }

    fn line(text: &str) -> ExitArgs {
        ExitArgs {
            proxy: Some(text.into()),
            ..ExitArgs::default()
        }
    }

    #[test]
    fn a_proxy_line_sets_the_type_and_keeps_the_current_one_without_a_scheme() {
        let Some(Exit::Socks5(p)) = line("socks5h://1.2.3.4:1080").exit(&PublicExit::None).unwrap() else {
            unreachable!("a SOCKS5 exit");
        };
        assert_eq!((p.host(), p.port()), ("1.2.3.4", 1080));
        let kept = line("1.2.3.4:3128").exit(&http_exit()).unwrap();
        assert!(matches!(kept, Some(Exit::Http(_))), "the profile's type is kept");
        let err = line("1.2.3.4:3128")
            .exit(&PublicExit::None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("names no type"), "{err}");
    }

    #[test]
    fn a_line_with_a_password_is_refused_on_the_command_line() {
        for with_password in ["socks5://u:s3cret@1.2.3.4:1080", "1.2.3.4:3128:u:s3cret"] {
            let err = line(with_password).exit(&http_exit()).unwrap_err().to_string();
            assert!(err.contains("--proxy -") && !err.contains("s3cret"), "{err}");
        }
    }

    #[test]
    fn a_bad_line_is_refused_without_repeating_it() {
        for bad in [
            "https://u:s3cret@1.2.3.4:443",
            "u:s3cret@1.2.3.4",
            "u:s3cret%zz@1.2.3.4:1",
        ] {
            let err = line(bad).exit(&PublicExit::None).unwrap_err().to_string();
            assert!(!err.contains("s3cret"), "{bad}: {err}");
        }
    }
}
