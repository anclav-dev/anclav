//! Publishing the guest image (ADR 0027), on the person's computer:
//!
//! - `release-key [--out <file>]` makes the signing key: its secret into the
//!   Keychain (service `anclav.release`) or a new file (mode 600) the person
//!   names, never into the repository; its public half into
//!   `crates/release/published.json`.
//! - `release <build> <out> [--key-file <file>]` makes a release of a built
//!   image (`build/image`): the files (the root disk and kernel packed with
//!   zstd), `release.json` with their sizes and SHA-256, its signature, and
//!   `latest`; then pins it in `published.json`. `<out>` is what gets uploaded,
//!   as it is, to the address the app fetches from.

use std::fs;
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use anclav_domain::{IMAGE_BROWSER_LAYER, IMAGE_FILES, IMAGE_MANIFEST};
use anclav_release::{
    Artifact, FORMAT, Packing, RELEASE_FILE, Release, SIGNATURE_FILE, SigningKey, Unpacked, sha256_hex,
};
use anyhow::{Context, Result, bail};
use serde_json::Value;

/// The Keychain item holding the signing key's secret.
const KEYCHAIN_SERVICE: &str = "anclav.release";
#[cfg(target_os = "macos")]
const KEYCHAIN_ACCOUNT: &str = "signing-key";
const PUBLISHED: &str = "crates/release/published.json";
/// Packed: mostly empty space (the disk) or plain code (the kernel); the
/// squashfs layers and the initrd are compressed already.
const PACKED: [&str; 2] = [IMAGE_FILES[0], IMAGE_FILES[1]];
/// zstd's level for a file made once and fetched many times.
const ZSTD_LEVEL: i32 = 19;

pub fn key(root: &Path, args: &[String]) -> Result<()> {
    let out = flag(args, "--out")?.map(PathBuf::from);
    let (key, secret) = SigningKey::generate()?;
    set_published(root, |p| {
        if !p["public_key"].as_str().unwrap_or_default().is_empty() {
            bail!(
                "{PUBLISHED} has a public key: releases signed with it would no longer \
                 install; remove it there first if that is meant"
            );
        }
        Ok(())
    })?;
    if let Some(out) = out {
        outside_repo(root, &out)?;
        write_secret(&out, &secret)?;
        eprintln!("the signing key's secret is in {}", out.display());
    } else {
        keychain::store(&secret)?;
        eprintln!("the signing key's secret is in the Keychain ({KEYCHAIN_SERVICE})");
    }
    let public = key.public_key().to_text();
    set_published(root, |p| {
        p["public_key"] = Value::String(public.clone());
        Ok(())
    })?;
    eprintln!("public key {public} written to {PUBLISHED}: commit it");
    Ok(())
}

pub fn make(root: &Path, args: &[String]) -> Result<()> {
    let [build, out, ..] = args else {
        bail!("usage: cargo xtask release <build/image> <out> [--key-file <file>]");
    };
    let (build, out) = (PathBuf::from(build), PathBuf::from(out));
    let arch = flag(&args[2..], "--arch")?.unwrap_or("arm64");
    let (latest_name, pin_field, arch) = match arch {
        "arm64" | "aarch64" => ("latest", "pin", "aarch64"),
        "x86_64" | "amd64" => ("latest-x86_64", "pin_x86_64", "x86_64"),
        other => bail!("unsupported --arch {other} (expected arm64 or x86_64)"),
    };
    let key = SigningKey::from_text(&match flag(&args[2..], "--key-file")? {
        Some(f) => fs::read_to_string(f).with_context(|| format!("read {f}"))?,
        None => keychain::read()?,
    })?;
    let public = key.public_key().to_text();
    check_published_key(root, &public)?;
    let manifest: Value =
        serde_json::from_slice(&fs::read(build.join("manifest.json")).context("manifest.json")?)?;
    let built_at = manifest["built_at"].as_str().context("manifest.json: built_at")?;
    let guest_protocol = manifest["guest_protocol"]
        .as_u64()
        .and_then(|p| u32::try_from(p).ok())
        .context("manifest.json: guest_protocol (an image built before it had one)")?;
    let image = anclav_domain::image_id(built_at);
    let dir = out.join(&image);
    fs::create_dir_all(&dir)?;
    let mut artifacts = Vec::new();
    // As `anclav image-import` takes them: the manifest, the files every
    // image has, the browser layer when the build has it.
    let optional = [IMAGE_BROWSER_LAYER]
        .into_iter()
        .filter(|f| build.join(f).is_file());
    let names = [IMAGE_MANIFEST].into_iter().chain(IMAGE_FILES).chain(optional);
    for name in names {
        let from = build.join(name);
        let packing = if PACKED.contains(&name) {
            Packing::Zstd
        } else {
            Packing::None
        };
        let mut a = Artifact {
            name: name.into(),
            version: image.clone(),
            bytes: 0,
            sha256: String::new(),
            packing,
            unpacked: None,
        };
        let to = dir.join(a.file());
        eprintln!("{name}…");
        match packing {
            Packing::Zstd => {
                pack(&from, &to)?;
                // What the app holds the unpacking to: the file as built.
                a.unpacked = Some(Unpacked {
                    bytes: fs::metadata(&from)?.len(),
                    sha256: anclav_release::sha256_of_file(&from)?,
                });
            }
            Packing::None => {
                fs::copy(&from, &to).with_context(|| format!("copy {}", from.display()))?;
            }
        }
        a.bytes = fs::metadata(&to)?.len();
        a.sha256 = anclav_release::sha256_of_file(&to)?;
        artifacts.push(a);
    }
    let release = Release {
        format: FORMAT,
        image: image.clone(),
        guest_protocol,
        arch: Some(arch.to_owned()),
        artifacts,
    };
    let bytes = release.to_bytes()?;
    let signature = key.sign(&bytes);
    key.public_key().verify(&bytes, &signature)?;
    fs::write(dir.join(RELEASE_FILE), &bytes)?;
    fs::write(dir.join(SIGNATURE_FILE), signature)?;
    fs::write(out.join(latest_name), format!("{image}\n"))?;
    let pin = sha256_hex(&bytes);
    set_published(root, |p| {
        if p["public_key"].as_str() != Some(public.as_str()) {
            bail!("{PUBLISHED} names another public key than this signing key's");
        }
        p[pin_field] = serde_json::json!({ "image": image, "sha256": pin });
        Ok(())
    })?;
    eprintln!(
        "release {image} ({} MB to download) in {}; pinned in {PUBLISHED}: commit it, then upload {} as it is",
        release.bytes() / 1_000_000,
        dir.display(),
        out.display()
    );
    Ok(())
}

fn pack(from: &Path, to: &Path) -> Result<()> {
    let input = BufReader::new(fs::File::open(from).with_context(|| format!("open {}", from.display()))?);
    let output = BufWriter::new(fs::File::create(to)?);
    let mut enc = zstd::stream::Encoder::new(output, ZSTD_LEVEL)?;
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    enc.multithread(u32::try_from(threads).unwrap_or(1))?;
    enc.include_checksum(true)?;
    let mut input = input;
    std::io::copy(&mut input, &mut enc)?;
    enc.finish()?.flush()?;
    Ok(())
}

fn flag<'a>(args: &'a [String], name: &str) -> Result<Option<&'a str>> {
    let Some(i) = args.iter().position(|a| a == name) else {
        return Ok(None);
    };
    let Some(value) = args.get(i + 1).filter(|v| !v.is_empty()) else {
        bail!("{name} needs a value");
    };
    Ok(Some(value.as_str()))
}

fn check_published_key(root: &Path, public: &str) -> Result<()> {
    let p: Value = serde_json::from_slice(&fs::read(root.join(PUBLISHED))?)?;
    if p["public_key"].as_str() != Some(public) {
        bail!("{PUBLISHED} names another public key than this signing key's");
    }
    Ok(())
}

/// The secret never goes into the repository, where a commit would carry it.
fn outside_repo(root: &Path, path: &Path) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let dir = fs::canonicalize(parent).with_context(|| format!("{}", parent.display()))?;
    if dir.starts_with(fs::canonicalize(root)?) {
        bail!("keep the signing key outside the repository");
    }
    Ok(())
}

fn write_secret(path: &Path, secret: &str) -> Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .with_context(|| format!("create {} (an existing key is never overwritten)", path.display()))?;
    f.write_all(secret.as_bytes())?;
    Ok(())
}

fn set_published(root: &Path, change: impl FnOnce(&mut Value) -> Result<()>) -> Result<()> {
    let path = root.join(PUBLISHED);
    let mut p: Value = serde_json::from_slice(&fs::read(&path)?)?;
    change(&mut p)?;
    let mut text = serde_json::to_string_pretty(&p)?;
    text.push('\n');
    fs::write(path, text)?;
    Ok(())
}

#[cfg(target_os = "macos")]
mod keychain {
    use anyhow::{Context, Result};
    use security_framework::passwords::{get_generic_password, set_generic_password};

    use super::{KEYCHAIN_ACCOUNT, KEYCHAIN_SERVICE};

    pub fn store(secret: &str) -> Result<()> {
        if get_generic_password(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT).is_ok() {
            anyhow::bail!(
                "the Keychain has a signing key already ({KEYCHAIN_SERVICE}); it is never replaced"
            );
        }
        set_generic_password(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT, secret.as_bytes()).context("the Keychain")
    }

    pub fn read() -> Result<String> {
        let bytes = get_generic_password(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
            .context("no signing key in the Keychain (cargo xtask release-key, or --key-file)")?;
        String::from_utf8(bytes).context("the Keychain's signing key")
    }
}

#[cfg(not(target_os = "macos"))]
mod keychain {
    use anyhow::{Result, bail};

    pub fn store(_: &str) -> Result<()> {
        bail!("no Keychain here: give --out <file>")
    }

    pub fn read() -> Result<String> {
        bail!("no Keychain here: give --key-file <file>")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_of_a_build_is_signed_packed_and_pinned() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("crates/release")).unwrap();
        fs::write(
            root.path().join(PUBLISHED),
            r#"{"url":"","public_key":"","pin":null}"#,
        )
        .unwrap();
        let away = tempfile::tempdir().unwrap();
        let key_file = away.path().join("release.key");
        let inside = root.path().join("k");
        assert!(key(root.path(), &["--out".into(), inside.display().to_string()]).is_err());
        assert!(!inside.exists(), "never a secret in the repository");
        key(root.path(), &["--out".into(), key_file.display().to_string()]).unwrap();
        assert!(
            key(
                root.path(),
                &["--out".into(), away.path().join("2").display().to_string()]
            )
            .is_err(),
            "a key is never replaced silently"
        );
        let build = tempfile::tempdir().unwrap();
        for f in IMAGE_FILES {
            fs::write(build.path().join(f), vec![0u8; 100_000]).unwrap();
        }
        fs::write(
            build.path().join("manifest.json"),
            r#"{"built_at":"2026-12-10T07:15:38Z","guest_protocol":7}"#,
        )
        .unwrap();
        let out = away.path().join("out");
        let args = |b: &Path| {
            vec![
                b.display().to_string(),
                out.display().to_string(),
                "--key-file".into(),
                key_file.display().to_string(),
            ]
        };
        make(root.path(), &args(build.path())).unwrap();
        let image = "debian-13-20261210t071538z";
        assert_eq!(
            fs::read_to_string(out.join("latest")).unwrap(),
            format!("{image}\n")
        );
        let bytes = fs::read(out.join(image).join(RELEASE_FILE)).unwrap();
        let sig = fs::read_to_string(out.join(image).join(SIGNATURE_FILE)).unwrap();
        let published =
            anclav_release::BuiltIn::parse(&fs::read_to_string(root.path().join(PUBLISHED)).unwrap())
                .unwrap();
        let trust = published.trust().unwrap().unwrap();
        let release = trust.key.verify(&bytes, &sig).unwrap();
        assert_eq!(trust.pin.unwrap().sha256, sha256_hex(&bytes));
        let disk = release.artifacts.iter().find(|a| a.name == "rootfs.raw").unwrap();
        assert_eq!(disk.packing, Packing::Zstd);
        assert!(disk.bytes < 1000, "zeros pack small");
        assert_eq!(disk.unpacked_bytes(), 100_000, "what it unpacks to is signed");
        assert_eq!(disk.unpacked_sha256(), sha256_hex(&vec![0u8; 100_000]));
        let system = release
            .artifacts
            .iter()
            .find(|a| a.name == IMAGE_FILES[3])
            .unwrap();
        assert_eq!(
            system.unpacked, None,
            "a file published as it is has nothing to unpack"
        );
        assert!(out.join(image).join("rootfs.raw.zst").is_file());
        assert_eq!(
            release.artifacts.len(),
            IMAGE_FILES.len() + 1,
            "no browser layer in this build"
        );
    }

    #[test]
    fn missing_flag_values_and_wrong_key_fail_early() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("crates/release")).unwrap();
        fs::write(
            root.path().join(PUBLISHED),
            r#"{"url":"","public_key":"other","pin":null}"#,
        )
        .unwrap();
        assert!(key(root.path(), &["--out".into()]).is_err());

        let away = tempfile::tempdir().unwrap();
        let build = away.path().join("build");
        let out = away.path().join("out");
        assert!(
            make(
                root.path(),
                &[
                    build.display().to_string(),
                    out.display().to_string(),
                    "--key-file".into(),
                ]
            )
            .is_err()
        );

        let (_, secret) = SigningKey::generate().unwrap();
        let key_file = away.path().join("wrong.key");
        fs::write(&key_file, secret).unwrap();
        let err = make(
            root.path(),
            &[
                build.display().to_string(),
                out.display().to_string(),
                "--key-file".into(),
                key_file.display().to_string(),
            ],
        )
        .unwrap_err();
        assert!(err.to_string().contains("public key"), "{err}");
        assert!(!out.exists(), "refused before creating output or compressing");
    }
}
