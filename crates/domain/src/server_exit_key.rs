//! A saved server used as an SSH proxy exit (ADR 0034) gets a key of its own,
//! never its login key. The exit's key reaches whatever runs the profile's
//! machine (another server, for a profile placed there), and `port-forwarding`
//! in `authorized_keys` opens every kind of forwarding OpenSSH has (TCP, Unix
//! sockets, remote listens) as the key's user. So where the server's login can
//! make users (root, or `sudo` without a password), the key belongs to a user
//! made for tunnels alone ([`TUNNEL_USER`]: no shell, no groups, owning
//! nothing, its `authorized_keys` root's); elsewhere it is the login user's
//! and may only serve profiles on this computer, where the login key is anyway.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use crate::server::ServerError;
use crate::server_user::parse_authorized_key_line;

/// The user made on a server for exits' keys: a neutral name, nothing of ours.
pub const TUNNEL_USER: &str = "tunnel";

/// `authorized_keys` options for an exit's key: no shell, no pty, no agent or X11
/// forwarding, no `~/.ssh/rc`; the forwarding `ssh -N -D` asks for. A session
/// the key opens runs `/bin/false`.
pub const EXIT_KEY_OPTIONS: &str = "restrict,port-forwarding,command=\"/bin/false\"";

/// [`EXIT_KEY_OPTIONS`] with remote listens limited to a port no unprivileged
/// user can bind (`ssh -R` is useless): OpenSSH 7.8 and later know `permitlisten`.
const EXIT_KEY_OPTIONS_NO_LISTEN: &str =
    "restrict,port-forwarding,permitlisten=\"127.0.0.1:1\",command=\"/bin/false\"";

/// The first OpenSSH release that reads `permitlisten`.
const PERMITLISTEN_SINCE: (u32, u32) = (7, 8);

/// Names an exit's line in the login user's `authorized_keys`, so the person can
/// tell it apart and remove it to revoke the exit.
const LOGIN_EXIT_COMMENT: &str = "anclav-exit";
/// Names an exit's line in the tunnel user's `authorized_keys`.
const TUNNEL_EXIT_COMMENT: &str = "exit-key";

/// Whose `authorized_keys` an exit's key goes into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitKeyHolder {
    /// The tunnel-only user, made by root.
    Tunnel,
    /// The server's login user: for profiles on this computer only.
    Login,
}

/// What the probe of a server says about making the tunnel user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExitKeyProbe {
    /// How root's commands run there; `None`: they cannot.
    pub root: Option<RootBy>,
    /// The server's OpenSSH release, when it says it.
    pub openssh: Option<(u32, u32)>,
}

/// How a command runs as root on a server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootBy {
    /// The login is root.
    Login,
    /// `sudo -n` (no password asked).
    Sudo,
}

/// The command (for the login's shell) that says whether root's commands run
/// and which OpenSSH the server has.
pub const EXIT_KEY_PROBE: &str = "sh -c 'if [ \"$(id -u)\" -eq 0 ]; then echo root=login; \
     elif command -v sudo >/dev/null 2>&1 && sudo -n true >/dev/null 2>&1; then echo root=sudo; \
     else echo root=none; fi; echo \"openssh=$(ssh -V 2>&1 | head -n 1)\"'";

impl ExitKeyProbe {
    /// Reads [`EXIT_KEY_PROBE`]'s output.
    pub fn parse(out: &str) -> Self {
        let value = |key: &str| {
            out.lines()
                .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
                .unwrap_or("")
        };
        let root = match value("root") {
            "login" => Some(RootBy::Login),
            "sudo" => Some(RootBy::Sudo),
            _ => None,
        };
        Self {
            root,
            openssh: openssh_release(value("openssh")),
        }
    }
}

/// `(major, minor)` of `OpenSSH_9.6p1 Ubuntu-3, OpenSSL …`.
fn openssh_release(text: &str) -> Option<(u32, u32)> {
    let rest = text.trim().strip_prefix("OpenSSH_")?;
    let mut parts = rest.split(|c: char| !c.is_ascii_digit());
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

/// The `authorized_keys` line that lets `public` (`<type> <base64>`) open
/// tunnels only, for `holder`; `openssh`: the server's release, to limit remote
/// listens where it can.
pub fn exit_key_line(
    public: &str,
    holder: ExitKeyHolder,
    openssh: Option<(u32, u32)>,
) -> Result<String, ServerError> {
    let key = parse_authorized_key_line(public)?;
    let options = if openssh.is_some_and(|v| v >= PERMITLISTEN_SINCE) {
        EXIT_KEY_OPTIONS_NO_LISTEN
    } else {
        EXIT_KEY_OPTIONS
    };
    let comment = match holder {
        ExitKeyHolder::Tunnel => TUNNEL_EXIT_COMMENT,
        ExitKeyHolder::Login => LOGIN_EXIT_COMMENT,
    };
    Ok(format!("{options} {key} {comment}"))
}

/// The public half (`<type> <base64>`) of an OpenSSH private key: its public
/// part is outside the (possibly encrypted) private section.
pub fn exit_key_public(private_pem: &str) -> Option<String> {
    const MAGIC: &[u8] = b"openssh-key-v1\0";
    let body: String = private_pem
        .lines()
        .filter(|l| !l.starts_with("-----"))
        .map(str::trim)
        .collect();
    let bytes = STANDARD.decode(body).ok()?;
    let mut rest = bytes.strip_prefix(MAGIC)?;
    // The cipher, the kdf and its options, then the number of keys and the first public key.
    for _ in 0..3 {
        rest = take_string(rest)?.1;
    }
    let (count, after) = rest.split_at_checked(4)?;
    if count != [0, 0, 0, 1] {
        return None;
    }
    let (blob, _) = take_string(after)?;
    let (kind, key) = take_string(blob)?;
    // A key type with no key material after it is not a key.
    take_string(key).filter(|(first, _)| !first.is_empty())?;
    let kind = std::str::from_utf8(kind).ok()?;
    parse_authorized_key_line(&format!("{kind} {}", STANDARD.encode(blob))).ok()
}

/// A length-prefixed string of the key format and what follows it.
fn take_string(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (len, rest) = bytes.split_at_checked(4)?;
    let len = usize::try_from(u32::from_be_bytes(len.try_into().ok()?)).ok()?;
    rest.split_at_checked(len)
}

/// Pure POSIX `sh` script, run as root, that keeps the tunnel user and its keys.
/// stdin: `add` or `remove`, the key (`<type> <base64>`), and for `add` the
/// whole line. The user is made once (system user, a shell that refuses
/// logins, its own group only, home `/var/lib/tunnel`); one that exists
/// otherwise is refused. Its `.ssh` and `authorized_keys` are root's (it can
/// change nothing of them); the key's old line goes before the new one is
/// added, so lines never pile up. Has no single quote: it runs as `sh -c '…'`.
pub fn tunnel_key_script() -> &'static str {
    concat!(
        "set -eu; umask 022; U=tunnel; H=/var/lib/tunnel; ",
        "IFS= read -r MODE; IFS= read -r PUB; LINE=\"\"; IFS= read -r LINE || true; ",
        "case \"$PUB\" in \"ssh-ed25519 \"*) ;; *) echo \"not an exit key\" >&2; exit 1 ;; esac; ",
        "case \"$MODE\" in ",
        "add) case \"$LINE\" in \"restrict,port-forwarding,\"*\" $PUB exit-key\") ;; ",
        "*) echo \"refused a key line without its restrictions\" >&2; exit 1 ;; esac ;; ",
        "remove) id -u \"$U\" >/dev/null 2>&1 || exit 0 ;; ",
        "*) echo \"unknown mode\" >&2; exit 1 ;; esac; ",
        "NOLOGIN=\"\"; for s in /usr/sbin/nologin /sbin/nologin /usr/bin/false /bin/false; do ",
        "if [ -x \"$s\" ]; then NOLOGIN=\"$s\"; break; fi; done; ",
        "[ -n \"$NOLOGIN\" ] || { echo \"no shell that refuses logins\" >&2; exit 1; }; ",
        "if ! id -u \"$U\" >/dev/null 2>&1; then ",
        "if command -v useradd >/dev/null 2>&1; then ",
        "useradd --system --home-dir \"$H\" --no-create-home --shell \"$NOLOGIN\" --user-group \"$U\"; ",
        "elif command -v adduser >/dev/null 2>&1; then ",
        "adduser --system --home \"$H\" --no-create-home --shell \"$NOLOGIN\" --group \"$U\"; ",
        "else echo \"neither useradd nor adduser is available\" >&2; exit 1; fi; fi; ",
        "ENTRY=\"$(getent passwd \"$U\" || grep \"^$U:\" /etc/passwd)\"; ",
        "[ \"$(echo \"$ENTRY\" | cut -d: -f3)\" != 0 ] || { echo \"user $U is root\" >&2; exit 1; }; ",
        "[ \"$(echo \"$ENTRY\" | cut -d: -f6)\" = \"$H\" ] || { echo \"user $U exists with another home\" >&2; exit 1; }; ",
        "case \"$(echo \"$ENTRY\" | cut -d: -f7)\" in */nologin|*/false) ;; ",
        "*) echo \"user $U exists and can log in\" >&2; exit 1 ;; esac; ",
        "[ \"$(id -Gn \"$U\")\" = \"$(id -gn \"$U\")\" ] || { echo \"user $U is in other groups\" >&2; exit 1; }; ",
        "for d in \"$H\" \"$H/.ssh\"; do ",
        "if [ -L \"$d\" ] || { [ -e \"$d\" ] && [ ! -d \"$d\" ]; }; then echo \"$d is not a folder\" >&2; exit 1; fi; ",
        "[ -d \"$d\" ] || mkdir \"$d\"; chown root:root \"$d\"; chmod 755 \"$d\"; done; ",
        "AK=\"$H/.ssh/authorized_keys\"; ",
        "if [ -L \"$AK\" ] || { [ -e \"$AK\" ] && [ ! -f \"$AK\" ]; }; then echo \"$AK is not a file\" >&2; exit 1; fi; ",
        "T=\"$AK.new\"; rm -f \"$T\"; ",
        "if [ -f \"$AK\" ]; then grep -vF -- \" $PUB exit-key\" \"$AK\" > \"$T\" || true; else : > \"$T\"; fi; ",
        "if [ \"$MODE\" = add ]; then printf \"%s\\n\" \"$LINE\" >> \"$T\"; fi; ",
        "chown root:root \"$T\"; chmod 644 \"$T\"; mv -f \"$T\" \"$AK\"",
    )
}

/// Pure POSIX `sh` script, run as the server's login user, that adds the ONE line
/// read from `stdin` to its `~/.ssh/authorized_keys` unless it is there already.
/// It refuses a line without the restrictions, only appends (the file is never
/// rewritten), and has no single quote so it runs as `sh -c '<script>'`.
pub fn install_exit_key_script() -> &'static str {
    concat!(
        "set -eu; ",
        "umask 077; ",
        "IFS= read -r LINE; ",
        "case \"$LINE\" in ",
        "\"restrict,port-forwarding,\"*\"command=\\\"/bin/false\\\" \"*\" anclav-exit\") ;; ",
        "*) echo \"refused a key line without its restrictions\" >&2; exit 1 ;; ",
        "esac; ",
        "SSH_DIR=\"$HOME/.ssh\"; ",
        "[ -d \"$SSH_DIR\" ] || mkdir -m 700 \"$SSH_DIR\"; ",
        "AUTH_KEYS=\"$SSH_DIR/authorized_keys\"; ",
        "if [ -e \"$AUTH_KEYS\" ] && [ ! -f \"$AUTH_KEYS\" ]; then ",
        "echo \"authorized_keys is not a file\" >&2; exit 1; ",
        "fi; ",
        "if [ -f \"$AUTH_KEYS\" ] && grep -qxF -- \"$LINE\" \"$AUTH_KEYS\"; then exit 0; fi; ",
        "if [ -s \"$AUTH_KEYS\" ] && [ -n \"$(tail -c 1 \"$AUTH_KEYS\")\" ]; then printf \"\\n\" >> \"$AUTH_KEYS\"; fi; ",
        "printf \"%s\\n\" \"$LINE\" >> \"$AUTH_KEYS\"",
    )
}

/// Pure POSIX `sh` script, run as the server's login user, that takes the line
/// of the exit key read from `stdin` (`<type> <base64>`) out of its
/// `authorized_keys`, every other line kept as it was. A link or a missing file
/// is left alone. Has no single quote.
pub fn remove_exit_key_script() -> &'static str {
    concat!(
        "set -eu; umask 077; IFS= read -r PUB; ",
        "case \"$PUB\" in \"ssh-ed25519 \"*) ;; *) echo \"not an exit key\" >&2; exit 1 ;; esac; ",
        "AK=\"$HOME/.ssh/authorized_keys\"; ",
        "if [ -L \"$AK\" ] || [ ! -f \"$AK\" ]; then exit 0; fi; ",
        "grep -qF -- \" $PUB anclav-exit\" \"$AK\" || exit 0; ",
        "T=\"$(mktemp \"$HOME/.ssh/.authorized_keys.XXXXXX\")\"; ",
        "grep -vF -- \" $PUB anclav-exit\" \"$AK\" > \"$T\" || true; ",
        "chmod 600 \"$T\"; mv -f \"$T\" \"$AK\"",
    )
}

#[cfg(test)]
#[path = "server_exit_key_tests.rs"]
mod tests;
