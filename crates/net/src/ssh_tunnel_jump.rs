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
    push_opt, ssh_option_path, validate_host_port,
};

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
        fs::create_dir(&dir)?;
        let guard = WorkDirGuard(Some(dir.clone()));
        let hosts = dir.join("known_hosts");
        ops::write_new_file(
            &hosts,
            format!("{}\n", jump.known_hosts_line()).as_bytes(),
            ops::PRIVATE_FILE,
        )?;
        let agent = Agent::start(&dir, &jump.private_key, jump.passphrase.as_deref(), noted)?;
        let ssh = ops::clean_command(OsStr::new("ssh"));
        let mut args = vec![
            ssh.get_program().to_owned(),
            OsString::from("-F"),
            "none".into(),
            "-T".into(),
            "-W".into(),
            format!("[{target}]:{port}").into(),
        ];
        args.extend(login_args(jump.port, &dir.join("id.pub"), agent.socket(), &hosts));
        args.push("--".into());
        args.push(format!("{}@{}", jump.user, jump.host).into());
        // ProxyCommand is expanded by ssh, then interpreted by the user's shell.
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
    let mut child = ops::clean_command(OsStr::new("ssh"))
        .args([
            "-F",
            "none",
            "-N",
            "-T",
            "-p",
            &port.to_string(),
            "-o",
            "BatchMode=yes",
            "-o",
            "PreferredAuthentications=none",
            "-o",
            "IdentityAgent=none",
            "-o",
            "IdentityFile=none",
            "-o",
            "ConnectTimeout=12",
            "-o",
            "UpdateHostKeys=no",
            "-o",
            "GlobalKnownHostsFile=/dev/null",
            "-o",
            "StrictHostKeyChecking=accept-new",
            "-o",
            &format!("UserKnownHostsFile={}", ssh_option_path(&observed)),
            "-o",
            &format!("ProxyCommand={}", forward.command),
            "--",
            &format!("probe@{host}"),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(SshTunnelError::SpawnFailed)?;
    let since = Instant::now();
    while since.elapsed() < STARTUP_TIMEOUT && matches!(child.try_wait(), Ok(None)) && !observed.exists() {
        std::thread::sleep(Duration::from_millis(40));
    }
    ops::stop_child(&mut child);
    let output = fs::read_to_string(observed).map_err(|_| {
        SshTunnelError::KeyscanFailed("could not read the target host key through the SSH jump host".into())
    })?;
    keyscan::parse_keyscan_output(&output)
}
