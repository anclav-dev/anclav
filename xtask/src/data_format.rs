//! `data-format`: the stored types' shape against `crates/store-fs/data-format.snapshot`
//! (ADR 0021). Each store is written whole in the running copy's types, so a
//! change to one of them must either raise `DATA_FORMAT` (an older copy would lose
//! data by rewriting it) or be accepted as compatible, on purpose: run
//! `cargo xtask data-format --accept` and say why in the commit. Either way the
//! snapshot changes in the same commit, where a review sees it.
//!
//! The shape is each type's definition with its attributes (serde's included),
//! comments and spacing left out: a renamed, added or removed field or variant,
//! or a changed `#[serde(...)]`, changes it.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};

const SNAPSHOT: &str = "crates/store-fs/data-format.snapshot";
const FORMAT_SOURCE: &str = "crates/store-fs/src/data_format.rs";
const FORMAT_CONST: &str = "pub const DATA_FORMAT: u32 = ";

/// Every type a store writes, with the file that defines it. A type added to a
/// stored one is added here too.
const STORED: &[(&str, &str)] = &[
    ("crates/store-fs/src/settings.rs", "Settings"),
    ("crates/store-fs/src/settings.rs", "Language"),
    ("crates/store-fs/src/settings.rs", "ImageSource"),
    ("crates/store-fs/src/settings.rs", "WindowSize"),
    ("crates/store-fs/src/settings_idle.rs", "IdleSettings"),
    ("crates/store-fs/src/terminal_settings.rs", "TerminalSettings"),
    ("crates/store-fs/src/store_settings.rs", "SecretStoreSettings"),
    ("crates/store-fs/src/store_settings.rs", "MasterKeyBackend"),
    ("crates/store-fs/src/vault_crypto.rs", "VaultBlob"),
    ("crates/store-fs/src/profiles.rs", "StateFile"),
    ("crates/store-fs/src/server_autostart.rs", "AutoStartTable"),
    ("crates/store-fs/src/host_build_trust.rs", "TrustTable"),
    ("crates/domain/src/secrets.rs", "ExitSecrets"),
    ("crates/domain/src/secrets.rs", "ProfileSecrets"),
    ("crates/domain/src/secrets.rs", "PublicExit"),
    ("crates/domain/src/server_secrets.rs", "ServerSecrets"),
    ("crates/domain/src/proxy_library.rs", "ProxySecrets"),
    ("crates/domain/src/proxy_library.rs", "SavedProxy"),
    ("crates/domain/src/profile_stored.rs", "StoredProfile"),
    ("crates/domain/src/entry.rs", "EntryRoute"),
    ("crates/domain/src/entry.rs", "EntryOverride"),
    ("crates/domain/src/server.rs", "Server"),
    ("crates/domain/src/server.rs", "ServerKey"),
    ("crates/domain/src/server.rs", "Location"),
    ("crates/domain/src/server_health.rs", "ServerHealth"),
    ("crates/domain/src/folder.rs", "ProfileFolder"),
    ("crates/domain/src/template.rs", "ProfileTemplate"),
    ("crates/domain/src/harness/permission.rs", "HarnessPermissions"),
    ("crates/domain/src/resources.rs", "Resources"),
    ("crates/domain/src/device.rs", "Device"),
    ("crates/domain/src/exit_pin.rs", "ExitPin"),
    ("crates/domain/src/journal/mod.rs", "JournalSettings"),
    ("crates/domain/src/computer_tools.rs", "PermissionsState"),
    ("crates/domain/src/computer_tools.rs", "CustomTool"),
    ("crates/domain/src/computer_tools.rs", "CustomToolKind"),
    ("crates/domain/src/permission.rs", "Permissions"),
    ("crates/domain/src/permission.rs", "Permission"),
    ("crates/domain/src/permission.rs", "Grant"),
];

/// `cargo xtask data-format [--accept]`: problems found, or the snapshot written.
pub fn check(root: &Path, accept: bool) -> Result<Vec<String>> {
    let now = snapshot(root)?;
    let path = root.join(SNAPSHOT);
    if accept {
        fs::write(&path, &now).with_context(|| format!("write {}", path.display()))?;
        return Ok(Vec::new());
    }
    let kept = fs::read_to_string(&path).unwrap_or_default();
    let changed: Vec<String> = now
        .lines()
        .filter(|line| !line.starts_with('#') && !kept.lines().any(|k| k == *line))
        .map(|line| line.split(' ').take(2).collect::<Vec<_>>().join(" "))
        .collect();
    Ok(changed
        .into_iter()
        .map(|what| {
            format!(
                "{SNAPSHOT}: {what} changed: raise DATA_FORMAT ({FORMAT_SOURCE}) if an older copy would \
                 lose data by rewriting it, then run `cargo xtask data-format --accept`; for a compatible \
                 change run it as it is and say why in the commit (ADR 0021)"
            )
        })
        .collect())
}

/// The snapshot as it would be written now.
fn snapshot(root: &Path) -> Result<String> {
    let source = fs::read_to_string(root.join(FORMAT_SOURCE))?;
    let Some(format) = source
        .lines()
        .find_map(|l| l.trim().strip_prefix(FORMAT_CONST)?.strip_suffix(';'))
    else {
        bail!("{FORMAT_SOURCE}: no `{FORMAT_CONST}…;`");
    };
    let mut out =
        String::from("# The stored types' shape (ADR 0021): `cargo xtask data-format --accept` writes it.\n");
    writeln!(out, "format {format}")?;
    for (file, name) in STORED {
        let text = fs::read_to_string(root.join(file)).with_context(|| format!("read {file}"))?;
        let Some(item) = definition(&text, name) else {
            bail!("{file}: no definition of `{name}` (update the list in xtask/src/data_format.rs)");
        };
        writeln!(out, "{name} {file} {:016x}", fnv1a(&normalized(&item)))?;
    }
    Ok(out)
}

/// The definition of struct, enum or type alias `name` with the attributes
/// right above it.
fn definition(text: &str, name: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().position(|l| declares(l, name))?;
    let mut first = start;
    while first > 0 {
        let above = lines[first - 1].trim();
        if above.starts_with("#[")
            || above.starts_with("///")
            || above.ends_with(")]")
            || above.ends_with(',')
        {
            first -= 1;
        } else {
            break;
        }
    }
    let (mut opened, mut closed) = (0usize, 0usize);
    let mut item = String::new();
    for line in &lines[first..] {
        item.push_str(line);
        item.push('\n');
        opened += line.matches('{').count();
        closed += line.matches('}').count();
        let ends = line.trim_end().ends_with('}') || line.trim_end().ends_with(';');
        if item.contains(&format!(" {name}")) && opened == closed && ends {
            return Some(item);
        }
    }
    None
}

fn declares(line: &str, name: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    words.windows(2).any(|w| {
        matches!(w[0], "struct" | "enum" | "type")
            && w[1].split(|c: char| !(c.is_alphanumeric() || c == '_')).next() == Some(name)
    })
}

/// Comments and spacing left out.
fn normalized(item: &str) -> String {
    item.lines()
        .map(|l| l.split("//").next().unwrap_or_default().trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// FNV-1a: stable across versions and platforms.
fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_shape_changes_with_a_field_or_its_serde_never_with_a_comment() {
        let base = "/// A thing.\n#[derive(Serialize)]\n#[serde(default)]\npub struct Kept {\n    a: u8, // why\n}\n";
        let kept = normalized(&definition(base, "Kept").unwrap());
        let commented = base.replace("// why", "// another reason");
        assert_eq!(normalized(&definition(&commented, "Kept").unwrap()), kept);
        let field = base.replace("a: u8,", "a: u8,\n    b: u8,");
        assert_ne!(normalized(&definition(&field, "Kept").unwrap()), kept);
        let serde = base.replace("#[serde(default)]", "#[serde(deny_unknown_fields)]");
        assert_ne!(normalized(&definition(&serde, "Kept").unwrap()), kept);
        assert!(definition("type Table = BTreeMap<String, u8>;\n", "Table").is_some());
        assert!(definition("pub struct Wrapped(BTreeMap<String, u8>);\n", "Wrapped").is_some());
        assert!(definition("pub struct Kept2 {\n}\n", "Kept").is_none());
        assert!(definition(base, "Missing").is_none());
    }
}
