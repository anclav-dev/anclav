//! A running Direct VPS profile's vault proxy (ADR 0032): the API keys stay in
//! this computer's memory, in the proxy of the one process that serves them.
//!
//! Serving is a lease every process of this computer sees (`held_files`,
//! `<machine>.<run>.vault-proxy.lock`): whoever holds it is the only one that
//! hands the server's daemon a proxy token and publishes its socket there.
//! Any other process (`anclav list`, the extension's popup, an `ssh` login, an
//! MCP call) reads the machine's status and leaves both alone, so it never
//! cuts the serving process off. A process that serves for longer than one
//! command (the app) takes the lease over once its holder is gone, as after
//! the app restarted while the machine kept running.
//!
//! The lease is the run's, not the machine's: each start draws a run of its
//! own (`<machine>.vault-run.json`). So a process that still serves a stopped
//! run (an agent's MCP server, after the person stopped the machine in the
//! app) never keeps the next start waiting, and it lets its proxy go at its
//! next read, once it sees the run is no longer its own.

use std::ops::Deref;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_app::{ProfileStore, RemoteHost, SecretVault, ServerStore, ServerVault};
use anclav_domain::{ProfileId, RemoteFolder, SecretValue, SecretVar, Server};

use crate::held_files::{self, Held};
use crate::machine_direct::DIRECT_FORWARDED;
use crate::machines::{RemoteMachines, Result, private_dir, short_dir_name};
use crate::vault_proxy::VaultProxyHandle;

pub(crate) const DIRECT_PROXY_TOKEN_VAR: &str = "ANCLAV_DIRECT_PROXY_TOKEN";
pub(crate) const PROXY_ANTHROPIC_VAR: &str = "ANCLAV_PROXY_ANTHROPIC";
pub(crate) const PROXY_OPENAI_VAR: &str = "ANCLAV_PROXY_OPENAI";
static VAULT_PROXY_SEQ: AtomicU64 = AtomicU64::new(0);

/// Builds the `ControlRequest::SessionSecrets` payload for a `DirectHost` VPS daemon.
///
/// Security invariant: real `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, and `CODEX_API_KEY`
/// NEVER leave host RAM — they are replaced by non-secret `"1"` markers
/// (`ANCLAV_PROXY_ANTHROPIC` / `ANCLAV_PROXY_OPENAI`) so the daemon knows which
/// loopback proxy env vars to export. All other provider/endpoint keys (e.g.
/// `NEARAI_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`, custom endpoint keys)
/// are forwarded for RAM-only delivery via `session.sock` (never written to VPS disk).
pub(crate) fn direct_session_vars(secrets: &[SecretVar], proxy_token: Option<&str>) -> Vec<SecretVar> {
    let mut out = Vec::with_capacity(secrets.len() + 1);
    if let Some(tok) = proxy_token
        && let Ok(value) = SecretValue::try_from(tok.to_owned())
    {
        out.push(SecretVar {
            name: DIRECT_PROXY_TOKEN_VAR.to_owned(),
            value,
        });
    }
    let mut has_anthropic = false;
    let mut has_openai = false;
    for s in secrets {
        match s.name.as_str() {
            "ANTHROPIC_API_KEY" => {
                if !s.value.expose().is_empty() {
                    has_anthropic = true;
                }
            }
            "OPENAI_API_KEY" | "CODEX_API_KEY" => {
                if !s.value.expose().is_empty() {
                    has_openai = true;
                }
            }
            DIRECT_PROXY_TOKEN_VAR | PROXY_ANTHROPIC_VAR | PROXY_OPENAI_VAR => {}
            _ => out.push(s.clone()),
        }
    }
    if has_anthropic && let Ok(value) = SecretValue::try_from("1".to_owned()) {
        out.push(SecretVar {
            name: PROXY_ANTHROPIC_VAR.to_owned(),
            value,
        });
    }
    if has_openai && let Ok(value) = SecretValue::try_from("1".to_owned()) {
        out.push(SecretVar {
            name: PROXY_OPENAI_VAR.to_owned(),
            value,
        });
    }
    out
}
/// The run a machine's keys are served for, and the lock its change is made under.
const RUN_FILE: &str = "vault-run.json";
const RUN_LOCK: &str = "vault-run.lock";

pub(crate) fn next_vault_proxy_socket(dir: &std::path::Path) -> PathBuf {
    let seq = VAULT_PROXY_SEQ.fetch_add(1, Ordering::Relaxed);
    dir.join(format!("vp-{}-{seq}.sock", std::process::id()))
}

/// A new run's name, unlike any other this computer drew: this process's id,
/// the time and a count.
fn new_run() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let seq = VAULT_PROXY_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{:x}-{nanos:x}-{seq:x}", std::process::id())
}

/// A vault proxy this process serves, with the lease of the run that makes it
/// the one.
#[derive(Debug)]
pub(crate) struct Served {
    proxy: VaultProxyHandle,
    _lease: Held,
    run: String,
}

impl Served {
    pub(crate) fn new(proxy: VaultProxyHandle, lease: Lease) -> Self {
        Self {
            proxy,
            _lease: lease.held,
            run: lease.run,
        }
    }
}

/// The lease of one run of a machine.
#[derive(Debug)]
pub(crate) struct Lease {
    held: Held,
    run: String,
}

impl Deref for Served {
    type Target = VaultProxyHandle;
    fn deref(&self) -> &VaultProxyHandle {
        &self.proxy
    }
}

impl<P, S, K> RemoteMachines<P, S, K> {
    fn run_paths(&self, id: &ProfileId) -> (PathBuf, PathBuf) {
        let short = short_dir_name(id);
        (
            held_files::path(&self.state_root, &short, RUN_LOCK),
            held_files::path(&self.state_root, &short, RUN_FILE),
        )
    }

    /// The run profile `id`'s keys are served for now; `None` before any.
    fn current_run(&self, id: &ProfileId) -> Result<Option<String>> {
        let (_, file) = self.run_paths(id);
        let run: String = held_files::read(&file)?;
        Ok((!run.is_empty()).then_some(run))
    }

    /// Profile `id`'s run: a new one (`fresh`, a start), or the one there is,
    /// drawn when there is none (a machine started before runs were kept).
    fn vault_run(&self, id: &ProfileId, fresh: bool) -> Result<String> {
        let (lock, file) = self.run_paths(id);
        Ok(held_files::update(&lock, &file, |run: &mut String| {
            let draw = fresh || run.is_empty();
            if draw {
                *run = new_run();
            }
            (run.clone(), draw)
        })?)
    }

    /// The serving lease of run `run` of profile `id` when no process holds
    /// it; `None` while one does.
    fn vault_lease(&self, id: &ProfileId, run: &str) -> Result<Option<Lease>> {
        let what = format!("{run}.vault-proxy.lock");
        let path = held_files::path(&self.state_root, &short_dir_name(id), &what);
        Ok(held_files::try_hold(&path)?.map(|held| Lease {
            held,
            run: run.to_owned(),
        }))
    }

    /// A new run of profile `id` and its lease, for a start: no process
    /// serves a run drawn just now. The files of the runs before it go.
    pub(crate) fn new_vault_lease(&self, id: &ProfileId) -> Result<Lease> {
        let run = self.vault_run(id, true)?;
        let lease = self
            .vault_lease(id, &run)?
            .ok_or_else(|| format!("{id}'s new run is served already"))?;
        let held = self.state_root.join("held");
        let ours = format!("{}.", short_dir_name(id));
        let mine = format!("{ours}{run}.vault-proxy.lock");
        for e in std::fs::read_dir(&held).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let old_lease = name.starts_with(&ours) && name.ends_with(".vault-proxy.lock") && name != mine;
            // Only one no process holds: a holder lets go at its next read.
            if old_lease && matches!(held_files::try_hold(&e.path()), Ok(Some(_))) {
                let _ = std::fs::remove_file(e.path());
            }
        }
        Ok(lease)
    }

    /// Whether this process serves profile `id`'s keys for a run that is not
    /// the current one (the machine was stopped and started again elsewhere).
    pub(crate) fn serves_old_run(&self, id: &ProfileId) -> bool {
        let proxies = self.vault_proxies.lock().unwrap_or_else(PoisonError::into_inner);
        proxies
            .get(id)
            .is_some_and(|served| self.current_run(id).ok().flatten().as_deref() != Some(served.run.as_str()))
    }

    /// Whether this process would serve profile `id`'s keys now: it serves
    /// for longer than one command and no other process does.
    pub(crate) fn could_serve(&self, id: &ProfileId) -> bool {
        if !self.serves_vault {
            return false;
        }
        match self.current_run(id) {
            Ok(Some(run)) => matches!(self.vault_lease(id, &run), Ok(Some(_))),
            Ok(None) => true,
            Err(_) => false,
        }
    }

    pub(crate) fn stop_vault_proxy(&self, id: &ProfileId) {
        let served = self
            .vault_proxies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        if let Some(served) = served {
            served.stop();
        }
    }

    /// Hot-updates in-RAM API keys on the host `vault_proxy` when `id` is a running
    /// `DirectHost` profile this process serves. `None` otherwise.
    pub(crate) fn update_direct_secrets(&self, id: &ProfileId, secrets: &[SecretVar]) -> Option<bool> {
        let proxies = self.vault_proxies.lock().unwrap_or_else(PoisonError::into_inner);
        let served = proxies.get(id)?;
        served.update_secrets(secrets);
        Some(true)
    }

    /// The gate of profile `id`'s vault proxy attach (see `direct_attach`).
    pub(crate) fn attach_gate(&self, id: &ProfileId) -> Arc<Mutex<()>> {
        let mut gates = self.direct_attach.lock().unwrap_or_else(PoisonError::into_inner);
        gates.entry(id.clone()).or_default().clone()
    }
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> RemoteMachines<P, S, K> {
    /// Keeps `kept` as profile `id`'s; one it replaces stops, and its reverse
    /// forward goes too, so no reconnect publishes the dead socket again.
    pub(crate) fn keep_vault_proxy(&self, server: &Server, id: &ProfileId, kept: Served) {
        let new_sock = kept.socket_path().to_path_buf();
        let old = self
            .vault_proxies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.clone(), kept);
        if let Some(old) = old {
            let old_sock = old.socket_path().to_path_buf();
            old.stop();
            if old_sock != new_sock {
                self.remote.forget_stale_reverse_under(server, &old_sock);
            }
        }
    }

    pub(crate) fn forward_direct(&self, server: &Server, id: &ProfileId, run: &RemoteFolder) -> Result<()> {
        let gate = self.attach_gate(id);
        let _attaching = gate.lock().unwrap_or_else(PoisonError::into_inner);
        self.forward_direct_attaching(server, id, run)
    }

    /// [`Self::forward_direct`] with the profile's attach gate held: whether a
    /// proxy is there is read and acted on as one step.
    pub(crate) fn forward_direct_attaching(
        &self,
        server: &Server,
        id: &ProfileId,
        run: &RemoteFolder,
    ) -> Result<()> {
        let dir = self.dir(id);
        private_dir(&dir)?;
        for socket in DIRECT_FORWARDED {
            self.remote
                .forward(server, &dir.join(socket), &format!("{}/{socket}", run.as_str()))?;
        }
        // A proxy this process kept of a run that ended serves nothing: it
        // and its lease go, and its socket's forward with them.
        if self.serves_old_run(id) {
            let old = self
                .vault_proxies
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(id);
            if let Some(old) = old {
                let old_sock = old.socket_path().to_path_buf();
                old.stop();
                self.remote.forget_stale_reverse_under(server, &old_sock);
            }
        }
        let existing_sock = self
            .vault_proxies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .map(|h| h.socket_path().to_path_buf());
        if let Some(local_sock) = existing_sock {
            self.remote.forward_reverse(server, &local_sock, run.as_str())?;
            return Ok(());
        }
        // A short-lived command never takes over: its proxy would die with it.
        if !self.serves_vault {
            return Ok(());
        }
        // Another process serves the keys: its proxy, socket and token stay.
        let current = self.vault_run(id, false)?;
        let Some(lease) = self.vault_lease(id, &current)? else {
            return Ok(());
        };
        // No one serves them (the app restarted while the machine ran on): a
        // fresh proxy with the current keys, dialing from the server, its socket
        // published there and its token handed to the running daemon.
        let profile = self.profiles.load(id)?;
        let secrets = self.profile_session_secrets(profile.as_ref())?;
        let proxy =
            VaultProxyHandle::on_server(next_vault_proxy_socket(&dir), &secrets, self.dial_from(server))?;
        let local_sock = proxy.socket_path().to_path_buf();
        let rotated_token = proxy.token().to_owned();
        self.remote.forward_reverse(server, &local_sock, run.as_str())?;
        let session_vars = direct_session_vars(&secrets, Some(&rotated_token));
        let told = self.machine(id).set_session_secrets(&session_vars);
        if told.is_err() {
            self.remote.unforward_dir(Some(server), &local_sock);
            proxy.stop();
            return told.map(|_| ());
        }
        self.keep_vault_proxy(server, id, Served::new(proxy, lease));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(name: &str, value: &str) -> SecretVar {
        SecretVar {
            name: name.to_owned(),
            value: SecretValue::try_from(value.to_owned()).unwrap(),
        }
    }

    #[test]
    fn direct_session_vars_forwards_other_keys_and_replaces_proxied_keys_with_markers() {
        let secrets = vec![
            var("ANTHROPIC_API_KEY", "sk-ant-real-secret"),
            var("NEARAI_API_KEY", "sk-near-real"),
            var("OPENROUTER_API_KEY", "sk-or-real"),
            var(PROXY_OPENAI_VAR, "1"), // forged marker must be stripped
        ];
        let out = direct_session_vars(&secrets, Some("deadbeef"));
        let pairs: Vec<(&str, &str)> = out.iter().map(|s| (s.name.as_str(), s.value.expose())).collect();
        assert!(pairs.contains(&(DIRECT_PROXY_TOKEN_VAR, "deadbeef")));
        assert!(pairs.contains(&(PROXY_ANTHROPIC_VAR, "1")));
        assert!(!pairs.iter().any(|(n, _)| *n == PROXY_OPENAI_VAR));
        assert!(!pairs.iter().any(|(n, _)| *n == "ANTHROPIC_API_KEY"));
        assert!(!pairs.iter().any(|(_, v)| v.contains("sk-ant-real-secret")));
        assert!(pairs.contains(&("NEARAI_API_KEY", "sk-near-real")));
        assert!(pairs.contains(&("OPENROUTER_API_KEY", "sk-or-real")));

        // Neither Anthropic nor OpenAI configured -> neither marker emitted.
        let near_only = direct_session_vars(&[var("NEARAI_API_KEY", "sk-near-only")], None);
        assert_eq!(near_only.len(), 1);
        assert_eq!(near_only[0].name, "NEARAI_API_KEY");
        assert_eq!(near_only[0].value.expose(), "sk-near-only");

        // OpenAI / Codex configured -> only OPENAI marker emitted, never the real key.
        for key_name in ["OPENAI_API_KEY", "CODEX_API_KEY"] {
            let oai = direct_session_vars(&[var(key_name, "sk-oai-secret")], None);
            assert_eq!(oai.len(), 1, "{key_name}");
            assert_eq!(oai[0].name, PROXY_OPENAI_VAR);
            assert_eq!(oai[0].value.expose(), "1");
        }
    }
}
