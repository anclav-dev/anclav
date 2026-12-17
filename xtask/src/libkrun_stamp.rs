//! The bundled libkrun must be the one this tree builds (`third_party/libkrun`: the
//! tag in `VERSION` and every patch), built as for people. `build.sh` writes
//! `libkrun.stamp` beside the library's `lib/`; a library without a stamp, or with
//! one for another tag, another patch set, other flags or another file, is refused.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::remote_part::sha256;

pub const STAMP: &str = "libkrun.stamp";
const HERE: &str = "third_party/libkrun";
/// What every flag list must map: the home folder, Cargo's home and the checkouts
/// (`remap.rs`, and `build.sh`'s `/libkrun`).
const MAPPED: [&str; 4] = ["=/home/build", "=/cargo", "=/build/src", "=/libkrun"];
const PROFILE: &str = "debug=false strip=debuginfo";

/// The tree's libkrun: its tag and each patch's name with its sha256.
fn tree(root: &Path) -> Result<(String, Vec<(String, String)>)> {
    let here = root.join(HERE);
    let tag = fs::read_to_string(here.join("VERSION"))
        .context("third_party/libkrun/VERSION")?
        .trim()
        .to_owned();
    let mut patches = Vec::new();
    for e in fs::read_dir(here.join("patches"))? {
        let path = e?.path();
        // `build.sh` applies `patches/*.patch`.
        if path.extension().is_some_and(|e| e == "patch")
            && let Some(name) = path.file_name()
        {
            patches.push((name.to_string_lossy().into_owned(), sha256(&path)?));
        }
    }
    patches.sort();
    Ok((tag, patches))
}

/// Why `stamp` is not a build of `tag` with `patches` as for people, if it is not.
pub fn mismatch(stamp: &Value, tag: &str, patches: &[(String, String)]) -> Option<String> {
    let text = |k: &str| stamp.get(k).and_then(Value::as_str).unwrap_or_default();
    if text("tag") != tag {
        return Some(format!("tag {:?}, the tree pins {tag:?}", text("tag")));
    }
    let got: Option<Vec<(String, String)>> = stamp.get("patches").and_then(Value::as_object).map(|m| {
        let mut v: Vec<_> = m
            .iter()
            .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned()))
            .collect();
        v.sort();
        v
    });
    if got.as_deref() != Some(patches) {
        return Some("its patches are not the tree's (names or sha256)".to_owned());
    }
    for key in ["rustflags", "cflags"] {
        if let Some(name) = MAPPED.iter().find(|m| !text(key).contains(*m)) {
            return Some(format!("its {key} do not map a folder to {:?}", &name[1..]));
        }
    }
    if text("profile") != PROFILE {
        return Some(format!("profile {:?}, not {PROFILE:?}", text("profile")));
    }
    None
}

/// The library's sha256 without its code signature (signing rewrites the file).
fn bare_sha256(lib: &Path, scratch: &Path) -> Result<String> {
    if !cfg!(target_os = "macos") {
        return sha256(lib);
    }
    let bare = scratch.join(".libkrun-bare");
    fs::copy(lib, &bare).with_context(|| format!("copy {}", lib.display()))?;
    let ok = Command::new("codesign")
        .arg("--remove-signature")
        .arg(&bare)
        .status()?
        .success();
    let sum = if ok {
        sha256(&bare)
    } else {
        Err(anyhow::anyhow!("codesign --remove-signature failed"))
    };
    let _ = fs::remove_file(&bare);
    sum
}

/// Checks the stamp of `lib` (in `<dir>/lib/`) against the tree and the file;
/// returns the stamp's path. `scratch` takes a temporary copy.
pub fn verify(root: &Path, lib: &Path, scratch: &Path) -> Result<PathBuf> {
    let stamp_path = lib
        .parent()
        .and_then(Path::parent)
        .map(|d| d.join(STAMP))
        .context("libkrun has no parent folder")?;
    let rebuild = "rebuild it: third_party/libkrun/build.sh";
    let bytes =
        fs::read(&stamp_path).with_context(|| format!("{} has no {STAMP}: {rebuild}", lib.display()))?;
    let stamp: Value =
        serde_json::from_slice(&bytes).with_context(|| format!("parse {}", stamp_path.display()))?;
    let (tag, patches) = tree(root)?;
    if let Some(why) = mismatch(&stamp, &tag, &patches) {
        bail!("{} is not this tree's libkrun: {why}; {rebuild}", lib.display());
    }
    let want = stamp
        .get("lib_sha256")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if bare_sha256(lib, scratch)? != want {
        bail!(
            "{} is not the library its {STAMP} names; {rebuild}",
            lib.display()
        );
    }
    Ok(stamp_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(tag: &str, patch_sha: &str, rustflags: &str) -> Value {
        serde_json::json!({
            "tag": tag,
            "patches": {"0001-a.patch": "aa", "0002-b.patch": patch_sha},
            "rustflags": rustflags,
            "cflags": "-ffile-prefix-map=/h=/home/build -ffile-prefix-map=/c=/cargo \
                       -ffile-prefix-map=/w=/build/src -ffile-prefix-map=/w/build/s=/libkrun",
            "profile": "debug=false strip=debuginfo",
        })
    }

    const FLAGS: &str = "--remap-path-prefix=/h=/home/build --remap-path-prefix=/c=/cargo \
                         --remap-path-prefix=/w=/build/src --remap-path-prefix=/w/build/s=/libkrun";

    fn tree_patches() -> Vec<(String, String)> {
        vec![
            ("0001-a.patch".into(), "aa".into()),
            ("0002-b.patch".into(), "bb".into()),
        ]
    }

    #[test]
    fn accepts_the_trees_build() {
        assert_eq!(mismatch(&stamp("v1", "bb", FLAGS), "v1", &tree_patches()), None);
    }

    #[test]
    fn refuses_another_tag_patch_set_or_unmapped_flags() {
        let p = tree_patches();
        assert!(mismatch(&stamp("v0", "bb", FLAGS), "v1", &p).is_some_and(|w| w.contains("tag")));
        assert!(mismatch(&stamp("v1", "cc", FLAGS), "v1", &p).is_some_and(|w| w.contains("patches")));
        let mut fewer = p.clone();
        fewer.pop();
        assert!(mismatch(&stamp("v1", "bb", FLAGS), "v1", &fewer).is_some());
        let unmapped = "--remap-path-prefix=/w=/build/src";
        assert!(mismatch(&stamp("v1", "bb", unmapped), "v1", &p).is_some_and(|w| w.contains("rustflags")));
        let mut debug = stamp("v1", "bb", FLAGS);
        debug["profile"] = "debug=true strip=none".into();
        assert!(mismatch(&debug, "v1", &p).is_some_and(|w| w.contains("profile")));
        assert!(mismatch(&serde_json::json!({}), "v1", &p).is_some());
    }

    #[test]
    fn verify_refuses_a_library_without_a_stamp() {
        let dir = tempfile::tempdir().expect("tempdir");
        let lib_dir = dir.path().join("lib");
        fs::create_dir_all(&lib_dir).expect("mkdir");
        let lib = lib_dir.join("libkrun.1.dylib");
        fs::write(&lib, b"x").expect("write");
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let err = verify(&root, &lib, dir.path()).expect_err("no stamp");
        assert!(err.to_string().contains(STAMP));
    }
}
