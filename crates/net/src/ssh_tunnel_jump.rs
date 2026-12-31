//! A pinned, independently authenticated OpenSSH stdio forward. Only the
//! bastion resolves the target, both on first inspection and at every login.
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use anclav_domain::SshJumpHost;

use super::{
    ProbedHostKey, STARTUP_TIMEOUT, SshTunnelError, WorkDirGuard, agent::Agent, invalid, keyscan, ops,
    path_utf8, push_opt, ssh_option_path, validate_host_port,
};

const PROBE_EXIT_GRACE: Duration = Duration::from_millis(250);
/// Supported non-certificate host key algorithms matching `ALLOWED_HOST_KEY_TYPES`
/// (plus SHA-2 RSA signature variants that negotiate `ssh-rsa` host keys).
const PROBE_HOST_KEY_ALGORITHMS: &str = "ssh-ed25519,sk-ssh-ed25519@openssh.com,\
ecdsa-sha2-nistp256,sk-ecdsa-sha2-nistp256@openssh.com,\
ecdsa-sha2-nistp384,ecdsa-sha2-nistp521,rsa-sha2-512,rsa-sha2-256,ssh-rsa";

pub(super) fn validate(jump: &SshJumpHost) -> Result<(), SshTunnelError> {
    jump.validate().map_err(|e| invalid("jump", &e.to_string()))?;
    validate_host_port(&jump.host, jump.port)
}

pub(super) fn login_args(port: u16, public_key: &Path, agent: &Path, known_hosts: &Path) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("-p"),
        OsString::from(port.to_string()),
        OsString::from("-i"),
        // `-i` expands `%` tokens; a standalone argv element needs no quotes.
        OsString::from(public_key.to_string_lossy().replace('%', "%%")),
    ];
    push_opt(&mut args, "ExitOnForwardFailure", "yes");
    push_opt(&mut args, "IdentitiesOnly", "yes");
    push_opt(&mut args, "IdentityAgent", ssh_option_path(agent));
    for (key, value) in [
        ("BatchMode", "yes"),
        ("StreamLocalBindMask", "0177"),
        ("StreamLocalBindUnlink", "yes"),
        ("PubkeyAuthentication", "yes"),
        ("PasswordAuthentication", "no"),
        ("KbdInteractiveAuthentication", "no"),
        ("ForwardAgent", "no"),
        ("ForwardX11", "no"),
        ("PermitLocalCommand", "no"),
        ("Tunnel", "no"),
        ("UpdateHostKeys", "no"),
        ("ServerAliveInterval", "15"),
        ("ServerAliveCountMax", "3"),
        ("ConnectTimeout", "15"),
        ("StrictHostKeyChecking", "yes"),
        ("GlobalKnownHostsFile", "/dev/null"),
        ("ControlMaster", "no"),
        ("ControlPath", "none"),
        ("ControlPersist", "no"),
    ] {
        push_opt(&mut args, key, value);
    }
    push_opt(&mut args, "UserKnownHostsFile", ssh_option_path(known_hosts));
    args
}

pub(super) struct Jump {
    pub agent: Agent,
    pub command: String,
    _dir: WorkDirGuard,
}

impl Jump {
    pub(super) fn start(
        work: &Path,
        jump: &SshJumpHost,
        target: &str,
        port: u16,
        noted: &dyn Fn(u32) -> std::io::Result<()>,
    ) -> Result<Self, SshTunnelError> {
        let dir = work.join("j");
        ops::create_private_dir(&dir)?;
        let guard = WorkDirGuard(Some(dir.clone()));
        let hosts = dir.join("known_hosts");
        ops::write_new_file(
            &hosts,
            format!("{}\n", jump.known_hosts_line()).as_bytes(),
            ops::PRIVATE_FILE,
        )?;
        let agent = Agent::start(&dir, &jump.private_key, jump.passphrase.as_deref(), noted)?;
        let ssh = ops::clean_command(OsStr::new("ssh"));
        let program = path_utf8(Path::new(ssh.get_program()))?;
        let mut args = vec![
            OsString::from(program),
            OsString::from("-F"),
            "none".into(),
            "-T".into(),
            "-W".into(),
            format!("[{target}]:{port}").into(),
        ];
        args.extend(login_args(jump.port, &dir.join("id.pub"), agent.socket(), &hosts));
        args.push("--".into());
        args.push(format!("{}@{}", jump.user, jump.host).into());
        // ProxyCommand is expanded by ssh, then interpreted by `/bin/sh`.
        let command = args
            .iter()
            .map(|arg| {
                format!(
                    "'{}'",
                    arg.to_string_lossy().replace('%', "%%").replace('\'', r"'\''")
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        Ok(Self {
            agent,
            command,
            _dir: guard,
        })
    }
}

fn probe_args(port: u16, observed: &Path, proxy_command: &str, host: &str) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("-F"),
        "none".into(),
        "-N".into(),
        "-T".into(),
        "-p".into(),
        port.to_string().into(),
    ];
    for (key, value) in [
        ("BatchMode", "yes"),
        ("PreferredAuthentications", "publickey"),
        ("PubkeyAuthentication", "yes"),
        ("IdentitiesOnly", "yes"),
        ("IdentityAgent", "none"),
        ("IdentityFile", "none"),
        ("PasswordAuthentication", "no"),
        ("KbdInteractiveAuthentication", "no"),
        ("ForwardAgent", "no"),
        ("ForwardX11", "no"),
        ("PermitLocalCommand", "no"),
        ("Tunnel", "no"),
        ("ClearAllForwardings", "yes"),
        ("ControlMaster", "no"),
        ("ControlPath", "none"),
        ("ControlPersist", "no"),
        ("CheckHostIP", "no"),
        ("ConnectTimeout", "12"),
        ("ServerAliveInterval", "5"),
        ("ServerAliveCountMax", "2"),
        ("HostKeyAlgorithms", PROBE_HOST_KEY_ALGORITHMS),
        ("UpdateHostKeys", "no"),
        ("GlobalKnownHostsFile", "/dev/null"),
        ("StrictHostKeyChecking", "accept-new"),
    ] {
        push_opt(&mut args, key, value);
    }
    push_opt(&mut args, "UserKnownHostsFile", ssh_option_path(observed));
    push_opt(&mut args, "ProxyCommand", proxy_command);
    args.push("--".into());
    args.push(format!("probe@{host}").into());
    args
}

/// Inspect the target through the exact same forward as the tunnel. OpenSSH
/// writes the observed key to a fresh, disposable file. No target credentials
/// are available here. The caller must still ask the person to verify the key.
pub fn probe_ssh_host_key_via(
    host: &str,
    port: u16,
    jump: &SshJumpHost,
) -> Result<ProbedHostKey, SshTunnelError> {
    validate_host_port(host, port)?;
    validate(jump)?;
    let dir = ops::create_private_work_dir(&std::env::temp_dir())?;
    let _guard = WorkDirGuard(Some(dir.clone()));
    let forward = Jump::start(&dir, jump, host, port, &|_| Ok(()))?;
    let observed = dir.join("observed");
    let stderr_path = dir.join("probe.err");
    let stderr = ops::stderr_file(&stderr_path)?;
    let mut child = ops::clean_command(OsStr::new("ssh"))
        .env("SHELL", "/bin/sh")
        .args(probe_args(port, &observed, &forward.command, host))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(stderr))
        .spawn()
        .map_err(SshTunnelError::SpawnFailed)?;
    let since = Instant::now();
    let mut observed_at: Option<Instant> = None;
    while since.elapsed() < STARTUP_TIMEOUT && matches!(child.try_wait(), Ok(None)) {
        if observed_at.is_none() && fs::read_to_string(&observed).is_ok_and(|s| s.contains('\n')) {
            observed_at = Some(Instant::now());
        }
        if observed_at.is_some_and(|at| at.elapsed() >= PROBE_EXIT_GRACE) {
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    ops::stop_child(&mut child);
    let probe_err = || {
        let detail = ops::read_bounded_stderr(&stderr_path);
        if detail.is_empty() {
            SshTunnelError::KeyscanFailed(
                "could not read the target host key through the SSH jump host".into(),
            )
        } else {
            SshTunnelError::KeyscanFailed(detail)
        }
    };
    let output = fs::read_to_string(observed).map_err(|_| probe_err())?;
    keyscan::parse_keyscan_output(&output).map_err(|_| probe_err())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_args_harden_outer_ssh_and_force_empty_publickey_auth() {
        let line = probe_args(2222, Path::new("/tmp/obs"), "'/usr/bin/ssh' -W ...", "target.internal")
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ");
        for opt in [
            "BatchMode=yes",
            "PreferredAuthentications=publickey",
            "PubkeyAuthentication=yes",
            "IdentitiesOnly=yes",
            "IdentityAgent=none",
            "IdentityFile=none",
            "PasswordAuthentication=no",
            "KbdInteractiveAuthentication=no",
            "ForwardAgent=no",
            "ForwardX11=no",
            "PermitLocalCommand=no",
            "Tunnel=no",
            "ClearAllForwardings=yes",
            "ControlMaster=no",
            "ControlPath=none",
            "ControlPersist=no",
            "CheckHostIP=no",
            "ServerAliveInterval=5",
            "ServerAliveCountMax=2",
            "StrictHostKeyChecking=accept-new",
            "UserKnownHostsFile=/tmp/obs",
        ] {
            let needle = format!("-o {opt}");
            assert!(line.contains(&needle), "missing {needle} in: {line}");
        }
        assert!(
            line.contains(&format!("-o HostKeyAlgorithms={PROBE_HOST_KEY_ALGORITHMS}")),
            "missing HostKeyAlgorithms in: {line}"
        );
        assert!(!line.contains("-cert-v01"), "must not allow cert host keys: {line}");
        assert!(!line.contains("PreferredAuthentications=none"), "{line}");
        assert!(line.ends_with(" -- probe@target.internal"), "{line}");
    }
}
