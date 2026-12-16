//! Dedicated non-root server user onboarding (ADR 0019, Phase 8).
//!
//! When a server is configured with `user = "root"`, the app identifies it via
//! [`Server::is_root`] and offers optional 1-click onboarding to create a
//! dedicated `anclav` user without `sudo`, add it to `kvm`, enable systemd
//! lingering, install only this server's public key into
//! `~anclav/.ssh/authorized_keys`, and switch the server's login to `anclav`.

use crate::server::{Server, ServerError};

/// The unprivileged user created on a Linux server for running machines.
pub const DEDICATED_SERVER_USER: &str = "anclav";
/// The privileged login identified for optional dedicated-user onboarding.
const ROOT_SERVER_USER: &str = "root";
/// Maximum byte length accepted when reading a single `.pub` file from `~/.ssh`.
pub const PUBLIC_KEY_MAX_BYTES: usize = 8192;

/// OpenSSH public key algorithm prefixes accepted for `~anclav/.ssh/authorized_keys`.
const ALLOWED_KEY_TYPES: &[&str] = &[
    "ssh-ed25519",
    "ssh-rsa",
    "ecdsa-sha2-nistp256",
    "ecdsa-sha2-nistp384",
    "ecdsa-sha2-nistp521",
    "sk-ssh-ed25519@openssh.com",
    "sk-ecdsa-sha2-nistp256@openssh.com",
];

impl Server {
    /// Whether this server logs in as `root` (used to offer optional dedicated `anclav` user onboarding).
    pub fn is_root(&self) -> bool {
        self.user.as_str() == ROOT_SERVER_USER
    }
}

/// Validates a single-line OpenSSH public key (e.g. from `~/.ssh/<name>.pub` or a
/// Keychain key) and returns only `<type> <base64>` without any trailing comment,
/// so no host username or hostname comment ever leaves this computer.
pub fn parse_authorized_key_line(raw: &str) -> Result<String, ServerError> {
    if raw.len() > PUBLIC_KEY_MAX_BYTES {
        return Err(ServerError::PublicKey);
    }
    let line = raw.strip_suffix('\n').unwrap_or(raw);
    let line = line.strip_suffix('\r').unwrap_or(line);
    if line.is_empty() || line.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err(ServerError::PublicKey);
    }
    let mut parts = line.split(' ');
    let kind = parts.next().ok_or(ServerError::PublicKey)?;
    let blob = parts.next().ok_or(ServerError::PublicKey)?;
    let valid_kind = ALLOWED_KEY_TYPES.contains(&kind);
    let valid_blob = !blob.is_empty()
        && blob
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='));
    if !valid_kind || !valid_blob {
        return Err(ServerError::PublicKey);
    }
    Ok(format!("{kind} {blob}"))
}

/// Pure POSIX `sh` script to create the dedicated `anclav` user on a Linux server
/// as `root` and install ONE validated OpenSSH public key line read from `stdin`.
///
/// Contains zero shell-interpolated untrusted input and zero single quotes so it
/// can be invoked directly via `sh -c '<script>'` regardless of `root`'s login shell.
pub fn setup_dedicated_user_script() -> &'static str {
    concat!(
        "set -eu; ",
        "if [ \"$(id -u)\" -ne 0 ]; then echo \"must run as root\" >&2; exit 1; fi; ",
        "if [ \"$(uname -s)\" != \"Linux\" ]; then echo \"must run on Linux\" >&2; exit 1; fi; ",
        "KEY=\"\"; IFS= read -r KEY || true; ",
        "if [ -z \"$KEY\" ]; then echo \"missing public key\" >&2; exit 1; fi; ",
        "EXTRA=\"\"; IFS= read -r EXTRA || true; ",
        "if [ -n \"$EXTRA\" ]; then echo \"unexpected extra input\" >&2; exit 1; fi; ",
        "if ! id -u anclav >/dev/null 2>&1; then ",
        "if command -v useradd >/dev/null 2>&1; then ",
        "useradd -m -s /bin/sh anclav; ",
        "if command -v usermod >/dev/null 2>&1; then usermod -p \"*\" anclav; fi; ",
        "elif command -v adduser >/dev/null 2>&1; then adduser --disabled-password --gecos \"\" anclav; ",
        "else echo \"neither useradd nor adduser is available\" >&2; exit 1; fi; ",
        "fi; ",
        "if command -v getent >/dev/null 2>&1 && getent group kvm >/dev/null 2>&1; then ",
        "if command -v usermod >/dev/null 2>&1; then usermod -aG kvm anclav; ",
        "elif command -v adduser >/dev/null 2>&1; then adduser anclav kvm; fi; ",
        "fi; ",
        "if command -v loginctl >/dev/null 2>&1; then loginctl enable-linger anclav || true; fi; ",
        "HOME_DIR=\"\"; ",
        "if command -v getent >/dev/null 2>&1; then HOME_DIR=\"$(getent passwd anclav | cut -d: -f6)\"; fi; ",
        "if [ -z \"$HOME_DIR\" ]; then HOME_DIR=\"$(grep \"^anclav:\" /etc/passwd | head -n 1 | cut -d: -f6)\"; fi; ",
        "case \"$HOME_DIR\" in /*) ;; *) echo \"invalid home directory for anclav\" >&2; exit 1 ;; esac; ",
        "if [ \"$HOME_DIR\" = \"/\" ] || [ \"$HOME_DIR\" = \"/root\" ] || [ -L \"$HOME_DIR\" ] || [ ! -d \"$HOME_DIR\" ]; then ",
        "echo \"invalid home directory for anclav\" >&2; exit 1; ",
        "fi; ",
        "umask 077; ",
        "SSH_DIR=\"$HOME_DIR/.ssh\"; ",
        "if [ -L \"$SSH_DIR\" ] || { [ -e \"$SSH_DIR\" ] && [ ! -d \"$SSH_DIR\" ]; }; then ",
        "echo \"invalid .ssh path for anclav\" >&2; exit 1; ",
        "fi; ",
        "[ -d \"$SSH_DIR\" ] || mkdir -m 700 \"$SSH_DIR\"; ",
        "chmod 700 \"$SSH_DIR\"; ",
        "AUTH_KEYS=\"$SSH_DIR/authorized_keys\"; ",
        "if [ -L \"$AUTH_KEYS\" ] || { [ -e \"$AUTH_KEYS\" ] && [ ! -f \"$AUTH_KEYS\" ]; }; then ",
        "echo \"invalid authorized_keys path for anclav\" >&2; exit 1; ",
        "fi; ",
        "[ -f \"$AUTH_KEYS\" ] || touch \"$AUTH_KEYS\"; ",
        "chmod 600 \"$AUTH_KEYS\"; ",
        "if ! grep -qxF -- \"$KEY\" \"$AUTH_KEYS\"; then ",
        "if [ -s \"$AUTH_KEYS\" ] && [ -n \"$(tail -c 1 \"$AUTH_KEYS\")\" ]; then printf \"\\n\" >> \"$AUTH_KEYS\"; fi; ",
        "printf \"%s\\n\" \"$KEY\" >> \"$AUTH_KEYS\"; ",
        "fi; ",
        "GROUP=\"$(id -gn anclav)\"; ",
        "chown \"anclav:$GROUP\" \"$SSH_DIR\" \"$AUTH_KEYS\"",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::{KeyName, SSH_PORT, ServerHost, ServerId, ServerKey, ServerName, ServerUser};

    fn sample_server(user: &str) -> Server {
        Server::new(
            ServerId::try_from("0123456789abcdef").unwrap(),
            ServerName::try_from("box").unwrap(),
            ServerHost::try_from("box.example.com").unwrap(),
            SSH_PORT,
            ServerUser::try_from(user).unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        )
    }

    #[test]
    fn server_is_root_identifies_only_root_user_without_blocking_use() {
        use crate::server_health::{ServerFacts, ServerHealth, ServerMode};
        let facts = ServerFacts::parse(
            "os=Linux\nmachine=aarch64\nkernel=6.15.0\nkvm=usable\n\
             free_kib=209715200\nsystemd_user=yes\ngocryptfs=yes\nlinger=yes\n",
        );
        let mut root = sample_server("root");
        root.health = ServerHealth::Checked { facts: facts.clone() };
        assert!(root.is_root());
        assert!(root.usable(), "a checked root server remains usable");
        assert_eq!(root.default_mode(), Some(ServerMode::MicroVm));
        assert!(root.supports(ServerMode::MicroVm));
        assert!(root.supports(ServerMode::DirectHost));

        let mut dedicated = sample_server("anclav");
        dedicated.health = ServerHealth::Checked { facts };
        assert!(!dedicated.is_root());
        assert!(dedicated.usable());
        assert!(!sample_server("deploy").is_root());
        assert!(!sample_server("rootuser").is_root());
    }

    #[test]
    fn authorized_key_parser_strips_comments_and_rejects_bad_input() {
        let ed =
            parse_authorized_key_line("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIA+/= alice@mac.local\n").unwrap();
        assert_eq!(ed, "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIA+/=");

        let rsa = parse_authorized_key_line("ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQ==\r\n").unwrap();
        assert_eq!(rsa, "ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQ==");

        let ecdsa = parse_authorized_key_line("ecdsa-sha2-nistp256 AAAAE2VjZHNh").unwrap();
        assert_eq!(ecdsa, "ecdsa-sha2-nistp256 AAAAE2VjZHNh");

        let sk = parse_authorized_key_line("sk-ssh-ed25519@openssh.com AAAAGnNr").unwrap();
        assert_eq!(sk, "sk-ssh-ed25519@openssh.com AAAAGnNr");

        let oversized = format!("ssh-ed25519 {}", "A".repeat(PUBLIC_KEY_MAX_BYTES));
        for bad in [
            "",
            "\n",
            "ssh-ed25519",
            "ssh-ed25519 ",
            "ssh-ed25519 not$base64",
            "command=\"id\" ssh-ed25519 AAAA",
            "ssh-dss AAAAB3",
            "ssh-ed25519 AAAA\nssh-ed25519 BBBB\n",
            "ssh-ed25519 AA\x00AA",
            "ssh-ed25519 AA\x1bAA",
            "ssh-ed25519 AA\tAA",
            oversized.as_str(),
        ] {
            assert_eq!(
                parse_authorized_key_line(bad),
                Err(ServerError::PublicKey),
                "must reject {bad:?}"
            );
        }
    }

    #[test]
    fn setup_dedicated_user_script_is_safe_posix_without_sudo_or_root_keys() {
        let script = setup_dedicated_user_script();
        assert!(!script.contains('\''), "must not contain single quotes for sh -c");
        assert!(!script.contains("sudo"), "must never grant sudo");
        assert!(
            !script.contains("/root/.ssh"),
            "must never copy root's authorized_keys"
        );
        assert!(!script.contains("chown -R"), "must never recursively chown");
        assert!(
            !script.contains("mkdir -p"),
            "must not create arbitrary parent dirs"
        );
        for required in [
            "id -u",
            "uname -s",
            "useradd -m -s /bin/sh anclav",
            "usermod -p \"*\" anclav",
            "adduser --disabled-password --gecos \"\" anclav",
            "getent group kvm",
            "usermod -aG kvm anclav",
            "loginctl enable-linger anclav",
            "[ -L \"$HOME_DIR\" ]",
            "[ -L \"$SSH_DIR\" ]",
            "[ -L \"$AUTH_KEYS\" ]",
            "mkdir -m 700 \"$SSH_DIR\"",
            "chmod 700",
            "chmod 600",
            "tail -c 1 \"$AUTH_KEYS\"",
            "grep -qxF",
            "GROUP=\"$(id -gn anclav)\"",
            "chown \"anclav:$GROUP\" \"$SSH_DIR\" \"$AUTH_KEYS\"",
        ] {
            assert!(script.contains(required), "missing {required:?} in script");
        }
    }
}
