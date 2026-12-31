//! Custom model endpoints for `DirectHost` VPS profiles (ADR 0016 / ADR 0032):
//! merges `anclav`-managed providers into `~/.config/opencode/opencode.json`,
//! `~/.codex/config.toml`, and `~/.kimi-code/config.toml` without touching user
//! keys or MCP registrations, and fetches endpoint model lists via `curl` with
//! headers passed strictly over stdin (never in `argv`).

#[path = "direct_endpoints_fetch.rs"]
mod fetch;

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use anclav_domain::{CODEX_CONFIG, ConfigFile, Endpoint, KIMI_CONFIG, OPENCODE_CONFIG, harness_configs_with};
use anyhow::{Context, Result, bail};
use rustix::fs::{Mode, OFlags, open};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use toml_edit::{DocumentMut, Item, Table};

use crate::direct_tools::{remove_if_present, write_if_changed};
use crate::machine::private_dir;
pub use fetch::fetch_models;

const OPENCODE_REL: &str = ".config/opencode/opencode.json";
const CODEX_REL: &str = ".codex/config.toml";
const KIMI_REL: &str = ".kimi-code/config.toml";
const STATE_REL: &str = ".config/env-bridge/direct-endpoints.json";
const LEGACY_STATE_REL: &str = ".config/anclav/direct-endpoints.json";
const OPENCODE_SCHEMA: &str = "https://opencode.ai/config.json";
const CONFIG_MAX_BYTES: u64 = 256 * 1024;
const STATE_MAX_BYTES: u64 = 64 * 1024;
const PRIVATE_FILE: u32 = 0o600;

#[derive(Debug, Default, Serialize, Deserialize)]
struct ManagedEndpoints {
    #[serde(default)]
    opencode: BTreeSet<String>,
    #[serde(default)]
    codex: BTreeSet<String>,
    #[serde(default)]
    kimi: BTreeSet<String>,
}

impl ManagedEndpoints {
    fn is_empty(&self) -> bool {
        self.opencode.is_empty() && self.codex.is_empty() && self.kimi.is_empty()
    }
    fn extend(&mut self, other: Self) {
        self.opencode.extend(other.opencode);
        self.codex.extend(other.codex);
        self.kimi.extend(other.kimi);
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredManaged {
    V2(ManagedEndpoints),
    V1(BTreeSet<String>),
}

/// Merges `anclav`-managed custom endpoints into `OpenCode`, Codex, and Kimi
/// configs under `$HOME`, preserving MCP entries and all user-defined keys.
/// Tracks managed provider names in `$HOME/.config/env-bridge/direct-endpoints.json`
/// (migrating any legacy `$HOME/.config/anclav/direct-endpoints.json`) so removed
/// endpoints are cleanly pruned without disturbing user entries.
pub fn sync_direct_endpoints(home: &Path, endpoints: &[Endpoint]) -> Result<()> {
    let configs = harness_configs_with(endpoints, false);
    let desired_oc = desired_opencode_providers(&configs)?;
    let desired_codex = desired_toml_providers(&configs, CODEX_CONFIG, "model_providers")?;
    let desired_kimi = desired_toml_providers(&configs, KIMI_CONFIG, "providers")?;

    let state_path = home.join(STATE_REL);
    let legacy_state_path = home.join(LEGACY_STATE_REL);
    let prev = read_managed_state(&state_path, &legacy_state_path);
    if desired_oc.is_empty() && desired_codex.is_empty() && desired_kimi.is_empty() && prev.is_empty() {
        cleanup_legacy_state(&legacy_state_path);
        return Ok(());
    }
    let opencode = sync_opencode_providers(&home.join(OPENCODE_REL), desired_oc, &prev.opencode)?;
    let codex = sync_toml_providers(
        &home.join(CODEX_REL),
        "codex",
        "model_providers",
        desired_codex,
        &prev.codex,
    )?;
    let kimi = sync_toml_providers(
        &home.join(KIMI_REL),
        "kimi",
        "providers",
        desired_kimi,
        &prev.kimi,
    )?;
    write_managed_names(
        &state_path,
        &legacy_state_path,
        &ManagedEndpoints {
            opencode,
            codex,
            kimi,
        },
    )
}

fn sync_opencode_providers(
    opencode_path: &Path,
    desired: Map<String, Value>,
    prev_managed: &BTreeSet<String>,
) -> Result<BTreeSet<String>> {
    if desired.is_empty() && prev_managed.is_empty() {
        return Ok(BTreeSet::new());
    }
    let (existing, mode) = read_regular_no_follow(opencode_path, CONFIG_MAX_BYTES)?;
    if existing.as_deref().is_none_or(<[u8]>::is_empty) && desired.is_empty() {
        return Ok(BTreeSet::new());
    }

    let mut root: Map<String, Value> = match existing.as_deref() {
        None | Some(b"") => {
            let mut map = Map::new();
            map.insert("$schema".into(), Value::String(OPENCODE_SCHEMA.into()));
            map
        }
        Some(bytes) => serde_json::from_slice(bytes).context("parse opencode.json")?,
    };

    let new_managed: BTreeSet<String> = desired.keys().cloned().collect();
    if let Some(providers) = root.get_mut("providers").and_then(Value::as_object_mut) {
        for old in prev_managed {
            if !new_managed.contains(old) {
                providers.remove(old);
            }
        }
    }
    if !desired.is_empty() {
        let providers = root
            .entry("providers")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| anyhow::anyhow!("opencode.json providers is not an object"))?;
        for (name, spec) in desired {
            providers.insert(name, spec);
        }
    }
    if root
        .get("providers")
        .and_then(Value::as_object)
        .is_some_and(Map::is_empty)
    {
        root.remove("providers");
    }

    let only_schema = root.is_empty() || (root.len() == 1 && root.contains_key("$schema"));
    if only_schema {
        remove_if_present(opencode_path).with_context(|| format!("remove {}", opencode_path.display()))?;
    } else {
        if let Some(parent) = opencode_path.parent() {
            fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
        }
        let mut out = serde_json::to_vec_pretty(&Value::Object(root))?;
        out.push(b'\n');
        write_if_changed(opencode_path, &out, mode)
            .with_context(|| format!("write {}", opencode_path.display()))?;
    }
    Ok(new_managed)
}

fn sync_toml_providers(
    path: &Path,
    label: &str,
    section: &str,
    desired: Vec<(String, Item)>,
    prev_managed: &BTreeSet<String>,
) -> Result<BTreeSet<String>> {
    if desired.is_empty() && prev_managed.is_empty() {
        return Ok(BTreeSet::new());
    }
    let (existing, mode) = read_regular_no_follow(path, CONFIG_MAX_BYTES)?;
    if existing.as_deref().is_none_or(<[u8]>::is_empty) && desired.is_empty() {
        return Ok(BTreeSet::new());
    }
    let text = match existing.as_deref() {
        None => "",
        Some(bytes) => {
            std::str::from_utf8(bytes).with_context(|| format!("{label} config.toml is not UTF-8"))?
        }
    };
    let mut doc: DocumentMut = text
        .parse()
        .with_context(|| format!("parse {label} config.toml"))?;

    let new_managed: BTreeSet<String> = desired.iter().map(|(k, _)| k.clone()).collect();
    if let Some(table) = doc.get_mut(section).and_then(Item::as_table_mut) {
        for old in prev_managed {
            if !new_managed.contains(old) {
                table.remove(old);
            }
        }
    }
    if !desired.is_empty() {
        let entry = doc.entry(section).or_insert_with(|| {
            let mut t = Table::new();
            t.set_implicit(true);
            Item::Table(t)
        });
        let Some(table) = entry.as_table_mut() else {
            bail!("{label} config.toml `{section}` is not a table");
        };
        for (name, item) in desired {
            table.insert(&name, item);
        }
    }
    if doc
        .get(section)
        .and_then(Item::as_table)
        .is_some_and(Table::is_empty)
    {
        doc.remove(section);
    }

    let mut rendered = doc.to_string();
    if doc.is_empty() && rendered.trim().is_empty() {
        remove_if_present(path).with_context(|| format!("remove {}", path.display()))?;
    } else {
        if !rendered.ends_with('\n') {
            rendered.push('\n');
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
        }
        write_if_changed(path, rendered.as_bytes(), mode)
            .with_context(|| format!("write {}", path.display()))?;
    }
    Ok(new_managed)
}

fn desired_opencode_providers(configs: &[ConfigFile]) -> Result<Map<String, Value>> {
    let Some(content) = configs
        .iter()
        .find(|f| f.path == OPENCODE_CONFIG)
        .and_then(|f| f.content.as_deref())
    else {
        return Ok(Map::new());
    };
    let parsed: Value = serde_json::from_str(content).context("parse generated opencode config")?;
    Ok(parsed
        .get("providers")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default())
}

fn desired_toml_providers(
    configs: &[ConfigFile],
    config_path: &str,
    section: &str,
) -> Result<Vec<(String, Item)>> {
    let Some(content) = configs
        .iter()
        .find(|f| f.path == config_path)
        .and_then(|f| f.content.as_deref())
    else {
        return Ok(Vec::new());
    };
    let doc: DocumentMut = content
        .parse()
        .with_context(|| format!("parse generated {config_path}"))?;
    let Some(table) = doc.get(section).and_then(Item::as_table) else {
        return Ok(Vec::new());
    };
    Ok(table.iter().map(|(k, v)| (k.to_owned(), v.clone())).collect())
}

fn read_managed_state(path: &Path, legacy_path: &Path) -> ManagedEndpoints {
    let mut managed = read_managed_names(path);
    managed.extend(read_managed_names(legacy_path));
    managed
}

fn read_managed_names(path: &Path) -> ManagedEndpoints {
    let Ok((Some(bytes), _)) = read_regular_no_follow(path, STATE_MAX_BYTES) else {
        return ManagedEndpoints::default();
    };
    match serde_json::from_slice::<StoredManaged>(&bytes) {
        Ok(StoredManaged::V2(m)) => m,
        Ok(StoredManaged::V1(opencode)) => ManagedEndpoints {
            opencode,
            ..ManagedEndpoints::default()
        },
        Err(_) => ManagedEndpoints::default(),
    }
}

fn write_managed_names(path: &Path, legacy_path: &Path, managed: &ManagedEndpoints) -> Result<()> {
    if managed.is_empty() {
        remove_if_present(path).with_context(|| format!("remove {}", path.display()))?;
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir(parent);
        }
        cleanup_legacy_state(legacy_path);
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        private_dir(parent)?;
    }
    let mut bytes = serde_json::to_vec(managed)?;
    bytes.push(b'\n');
    write_if_changed(path, &bytes, PRIVATE_FILE).with_context(|| format!("write {}", path.display()))?;
    cleanup_legacy_state(legacy_path);
    Ok(())
}

fn cleanup_legacy_state(legacy_path: &Path) {
    let _ = remove_if_present(legacy_path);
    if let Some(parent) = legacy_path.parent() {
        let _ = fs::remove_dir(parent);
    }
}

fn read_regular_no_follow(path: &Path, max_bytes: u64) -> Result<(Option<Vec<u8>>, u32)> {
    match open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::empty(),
    ) {
        Ok(fd) => {
            let file = File::from(fd);
            let meta = file
                .metadata()
                .with_context(|| format!("stat {}", path.display()))?;
            if !meta.file_type().is_file() {
                bail!("refusing non-regular file at {}", path.display());
            }
            if meta.len() > max_bytes {
                bail!("{} exceeds size limit", path.display());
            }
            let mut bytes = Vec::new();
            file.take(max_bytes.saturating_add(1))
                .read_to_end(&mut bytes)
                .with_context(|| format!("read {}", path.display()))?;
            if bytes.len() as u64 > max_bytes {
                bail!("{} exceeds size limit", path.display());
            }
            Ok((Some(bytes), meta.permissions().mode() & 0o7777))
        }
        Err(rustix::io::Errno::NOENT) => Ok((None, PRIVATE_FILE)),
        Err(rustix::io::Errno::LOOP) => bail!("refusing symlink at {}", path.display()),
        Err(e) => {
            let err = std::io::Error::from(e);
            if err.kind() == ErrorKind::NotFound {
                Ok((None, PRIVATE_FILE))
            } else {
                Err(err).with_context(|| format!("open {}", path.display()))
            }
        }
    }
}

#[cfg(test)]
#[path = "direct_endpoints_tests.rs"]
mod tests;
