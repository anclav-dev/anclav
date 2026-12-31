//! The system layer in a real machine (part of the `vm` test binary, ADR 0012):
//! the agent runs from the layer with its modules, ssh comes through its relay
//! without delay, and a disk an older image made (its own agent and units) runs
//! the layer's agent and relay and loses its old copies (and the second list of
//! package sources those images left, and Debian's login banner). A login shows
//! the shell and nothing before it: the terminal's greeting is the app's.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::{Anclav, one_vm};

/// Prints `name=value` lines about where the agent comes from.
const WHERE: &str = r#"
pid=$(systemctl show -p MainPID --value guest-agent.service)
echo "agent=$(sudo -n readlink /proc/$pid/exe)"
echo "on_disk=$(ls /usr/sbin/guest-agent /etc/systemd/system/guest-agent.service \
  /etc/systemd/system/sshd-vsock.socket /etc/systemd/system/sshd-vsock@.service 2>/dev/null | wc -l)"
echo "layer=$(findmnt -no FSTYPE /run/guest-agent/system)"
echo "modules=$(findmnt -no FSTYPE /usr/lib/modules)"
echo "loaded=$(grep -c '^virtio_net ' /proc/modules)"
echo "opener=$(readlink /usr/local/bin/xdg-open 2>/dev/null || true)"
echo "client=${SSH_CLIENT%% *}"
echo "sources=$(ls /etc/apt/sources.list /etc/apt/sources.list.d/debian.sources 2>/dev/null | wc -l)"
echo "motd=$(wc -c < /etc/motd)"
echo "uname_banner=$(ls /etc/update-motd.d | wc -l)"
echo "login_conf=$(sudo -n ls /etc/ssh/sshd_config.d/60-login.conf 2>/dev/null | wc -l)"
echo "sshd_hidden=$(ls /etc/ssh/sshd_config.d 2>/dev/null | wc -l)"
echo "passwd_shell=$(getent passwd "$USER" | cut -d: -f7)"
"#;

/// What an image before the system layer left on a disk: the agent and its unit,
/// sshd served straight on vsock, a session per connection, mmdebstrap's list of
/// sources beside the image's own, and Debian's login banner (its message of the
/// day and the kernel line) with no sshd setting against it.
const AS_BEFORE: &str = "sudo -n sh -c '\
cp /usr/share/base-files/motd /etc/motd && \
printf \"#!/bin/sh\\nuname -snrvm\\n\" > /etc/update-motd.d/10-uname && \
chmod 755 /etc/update-motd.d/10-uname && rm -f /etc/ssh/sshd_config.d/60-login.conf && \
echo \"deb http://deb.debian.org/debian trixie main\" > /etc/apt/sources.list && \
install -m 755 /run/guest-agent/system/guest-agent /usr/sbin/guest-agent && \
sed s#/run/guest-agent/system/guest-agent#/usr/sbin/guest-agent# \
/run/systemd/system/guest-agent.service > /etc/systemd/system/guest-agent.service && \
ln -s /etc/systemd/system/guest-agent.service /etc/systemd/system/multi-user.target.wants/ && \
printf \"[Socket]\\nListenStream=vsock::22\\nAccept=yes\\n[Install]\\nWantedBy=sockets.target\\n\" \
> /etc/systemd/system/sshd-vsock.socket && \
printf \"[Service]\\nExecStart=-/usr/sbin/sshd -i\\nStandardInput=socket\\nRuntimeDirectory=sshd\\nRuntimeDirectoryPreserve=yes\\n\" \
> /etc/systemd/system/sshd-vsock@.service && \
mkdir -p /etc/systemd/system/sockets.target.wants && \
ln -s /etc/systemd/system/sshd-vsock.socket /etc/systemd/system/sockets.target.wants/'";

const AGENT: &str = "/run/guest-agent/system/guest-agent";

/// A warm command takes ~12 ms (the CLI's start and ssh's shared connection);
/// a relay that holds small writes back made it 44 ms. This checks the floor, not
/// the typical time: the fastest of a few must be under the limit, because a delay
/// in the path (as that relay's) is paid by every command, while a loaded Mac
/// slows only some of them. A slowdown that is not every command's is not seen here.
const WARM_COMMAND_LIMIT: Duration = Duration::from_millis(25);
const WARM_COMMANDS: usize = 15;

fn facts(text: &str) -> std::collections::BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_owned(), v.trim().to_owned()))
        .collect()
}

/// What a person sees after logging in: ssh's output on a terminal, a command
/// typed to the shell that ends it. The machine's login messages come with the
/// connection's first session only (later ones share it), so this is the first
/// login after a start.
fn login_screen(e: &Anclav, id: &str) -> String {
    let mut login = Command::new("script")
        .args(["-q", "/dev/null"])
        .arg(&e.bin)
        .args(["ssh", id])
        .env("ANCLAV_HOME", e.data())
        .env("ANCLAV_VAULT", "file")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    login
        .stdin
        .take()
        .unwrap()
        .write_all(b"echo shell-is-up; exit\n")
        .unwrap();
    let out = login.wait_with_output().unwrap();
    // The test copy's own notice (the host CLI's, not the machine's) is not the screen.
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| !l.starts_with("WARNING: ANCLAV_VAULT"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Nothing before the shell: no Debian text, no kernel line, no last login,
/// nothing of the app.
fn assert_bare_login(screen: &str) {
    assert!(screen.contains("shell-is-up"), "no shell: {screen:?}");
    // (A machine may be named «debian-…», so «Debian» alone is no sign of the banner.)
    for text in [
        "GNU/Linux",
        "free software",
        "Linux ",
        "Last login",
        "anclav",
        "enclave",
    ] {
        assert!(
            !screen.to_lowercase().contains(&text.to_lowercase()),
            "{text}: {screen:?}"
        );
    }
}

fn warm_command(e: &Anclav, id: &str) -> Duration {
    e.ok(&["ssh", id, "true"]);
    (0..WARM_COMMANDS)
        .map(|_| {
            let t = Instant::now();
            e.ok(&["ssh", id, "true"]);
            t.elapsed()
        })
        .min()
        .unwrap_or_default()
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn the_agent_runs_from_the_system_layer_and_an_old_disk_is_settled() {
    let _one = one_vm();
    let e = Anclav::new("Layer Test", "layer-test", &[]);
    e.ok(&["start", "layer-test"]);
    assert_bare_login(&login_screen(&e, "layer-test"));
    let fresh = facts(&e.ok(&["ssh", "layer-test", WHERE]));
    assert_eq!(fresh["agent"], AGENT, "{fresh:?}");
    assert_eq!(fresh["on_disk"], "0", "{fresh:?}");
    assert_eq!(fresh["sources"], "1", "one list of sources: {fresh:?}");
    assert_eq!(fresh["layer"], "squashfs", "{fresh:?}");
    assert_eq!(fresh["modules"], "overlay", "{fresh:?}");
    assert_eq!(
        fresh["loaded"], "1",
        "the network's module came from the layer: {fresh:?}"
    );
    assert_eq!(fresh["opener"], "", "no browser opener without browser layer: {fresh:?}");
    assert_eq!(fresh["sshd_hidden"], "0", "sshd_config.d is 0700: {fresh:?}");
    assert_eq!(fresh["passwd_shell"], "/bin/bash", "standard login shell in /etc/passwd: {fresh:?}");
    assert_eq!(
        fresh["client"], "127.0.0.1",
        "ssh arrives from loopback: {fresh:?}"
    );
    assert_eq!(
        [&fresh["motd"], &fresh["uname_banner"], &fresh["login_conf"]],
        ["0", "0", "1"],
        "no banner files, sshd's motd off: {fresh:?}"
    );
    let warm = warm_command(&e, "layer-test");
    eprintln!("warm command: {warm:?}");
    assert!(warm < WARM_COMMAND_LIMIT, "a warm command took {warm:?}");

    e.ok(&["ssh", "layer-test", AS_BEFORE]);
    let before = facts(&e.ok(&["ssh", "layer-test", WHERE]));
    assert_eq!(before["on_disk"], "4", "{before:?}");
    assert_eq!(before["sources"], "2", "{before:?}");
    assert_eq!(
        [&before["motd"], &before["uname_banner"], &before["login_conf"]],
        ["286", "1", "0"],
        "Debian's own banner is back, as on a disk made before: {before:?}"
    );
    let t = Instant::now();
    e.ok(&["stop", "layer-test"]);
    e.ok(&["start", "layer-test"]);
    assert_bare_login(&login_screen(&e, "layer-test"));
    let settled = facts(&e.ok(&["ssh", "layer-test", WHERE]));
    assert_eq!(settled["agent"], AGENT, "the layer's agent ran: {settled:?}");
    assert_eq!(settled["on_disk"], "0", "the old copies went: {settled:?}");
    assert_eq!(settled["sources"], "1", "the old list went: {settled:?}");
    assert_eq!(
        settled["client"], "127.0.0.1",
        "the old disk's ssh came through the relay: {settled:?}"
    );
    assert_eq!(
        [&settled["motd"], &settled["uname_banner"], &settled["login_conf"]],
        ["0", "0", "1"],
        "the banner went from the old disk: {settled:?}"
    );
    eprintln!("restart of a disk made before the layer: {:?}", t.elapsed());
    e.ok(&["stop", "layer-test"]);
}
