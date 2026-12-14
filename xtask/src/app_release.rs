//! `cargo xtask sign-app-update <version> <archive.app.tar.gz> <out-dir> [--notes <text>] [--key-file <file>]`:
//!
//! Writes an Ed25519-signed `app-update.json` and `app-update.json.sig` for
//! in-app macOS updates, signed with the exact same key that signs guest images
//! (`crates/release/published.json`).

use std::fs;
use std::path::{Path, PathBuf};

use anclav_release::{
    APP_UPDATE_DOWNLOAD_PREFIX, APP_UPDATE_MANIFEST_FILE, APP_UPDATE_SIGNATURE_FILE, AppUpdateAsset,
    AppUpdateManifest, FORMAT, SigningKey, sha256_of_file,
};
use anyhow::{Context, Result, bail};
use serde_json::Value;

const PUBLISHED: &str = "crates/release/published.json";
const MAX_NOTES_CHARS: usize = 600;

pub fn sign_app_update(root: &Path, args: &[String]) -> Result<()> {
    let [version, archive, out_dir, rest @ ..] = args else {
        bail!(
            "usage: cargo xtask sign-app-update <version> <archive.app.tar.gz> <out-dir> [--notes <text>] [--key-file <file>]"
        );
    };
    let archive_path = PathBuf::from(archive);
    let out_path = PathBuf::from(out_dir);
    let key_file = flag(rest, "--key-file")?
        .context("--key-file <path> is required (e.g. ~/.anclav-release-key/signing.key)")?;
    let notes = flag(rest, "--notes")?.map(truncate_notes);

    let secret = fs::read_to_string(key_file).with_context(|| format!("read signing key {key_file}"))?;
    let key = SigningKey::from_text(&secret)?;
    let public = key.public_key().to_text();

    let published: Value = serde_json::from_slice(&fs::read(root.join(PUBLISHED))?)?;
    if published["public_key"].as_str() != Some(public.as_str()) {
        bail!("{PUBLISHED} names another public key than this signing key's");
    }

    let linux_x86_64 = flag(rest, "--linux-x86_64")?
        .map(|p| asset_for_file(version, Path::new(p)))
        .transpose()?;
    let linux_arm64 = flag(rest, "--linux-arm64")?
        .map(|p| asset_for_file(version, Path::new(p)))
        .transpose()?;
    let macos_arm64 = asset_for_file(version, &archive_path)?;
    let bytes = macos_arm64.bytes;

    let manifest = AppUpdateManifest {
        format: FORMAT,
        version: version.clone(),
        published_at: None,
        notes,
        release_url: format!("https://github.com/anclav-dev/anclav/releases/tag/v{version}"),
        macos_arm64,
        linux_x86_64,
        linux_arm64,
    };
    let manifest_bytes = manifest.to_bytes()?;
    let signature = key.sign(&manifest_bytes);
    AppUpdateManifest::parse_and_verify(&key.public_key(), &manifest_bytes, &signature, false)?;

    fs::create_dir_all(&out_path)?;
    fs::write(out_path.join(APP_UPDATE_MANIFEST_FILE), &manifest_bytes)?;
    fs::write(out_path.join(APP_UPDATE_SIGNATURE_FILE), signature)?;
    eprintln!(
        "signed app update v{version} ({} MiB) -> {}/{APP_UPDATE_MANIFEST_FILE}",
        bytes / (1024 * 1024),
        out_path.display()
    );
    Ok(())
}

fn asset_for_file(version: &str, path: &Path) -> Result<AppUpdateAsset> {
    let file = path
        .file_name()
        .and_then(|n| n.to_str())
        .context("asset filename must be valid UTF-8")?
        .to_owned();
    let bytes = fs::metadata(path)
        .with_context(|| format!("stat {}", path.display()))?
        .len();
    let sha256 = sha256_of_file(path)?;
    Ok(AppUpdateAsset {
        url: format!("{APP_UPDATE_DOWNLOAD_PREFIX}v{version}/{file}"),
        file,
        bytes,
        sha256,
    })
}

fn truncate_notes(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() <= MAX_NOTES_CHARS {
        return trimmed.to_owned();
    }
    let cut: String = trimmed.chars().take(MAX_NOTES_CHARS).collect();
    format!("{cut}...")
}

fn flag<'a>(args: &'a [String], name: &str) -> Result<Option<&'a str>> {
    let Some(i) = args.iter().position(|a| a == name) else {
        return Ok(None);
    };
    let Some(v) = args.get(i + 1).filter(|v| !v.is_empty()) else {
        bail!("{name} needs a value");
    };
    Ok(Some(v.as_str()))
}
