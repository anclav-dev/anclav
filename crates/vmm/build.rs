//! Links the patched libkrun from `build/libkrun` (`third_party/libkrun/build.sh`).
//! `LIBKRUN_DIR` overrides the directory. In a second working copy (`git worktree`)
//! without its own build, the main checkout's library is used.

use std::path::{Path, PathBuf};
use std::process::Command;

const LIB_DIR: &str = "build/libkrun/lib";

fn default_dir(manifest: &Path) -> PathBuf {
    let own = manifest.join("../..").join(LIB_DIR);
    if own.exists() {
        return own;
    }
    // `git rev-parse --git-common-dir` is the main checkout's .git in any worktree.
    let common = Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .current_dir(manifest)
        .output()
        .ok()
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()));
    common
        .and_then(|git| git.parent().map(|main| main.join(LIB_DIR)))
        .filter(|p| p.exists())
        .unwrap_or(own)
}

fn main() {
    println!("cargo:rerun-if-env-changed=LIBKRUN_DIR");
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let dir = std::env::var_os("LIBKRUN_DIR").map_or_else(|| default_dir(&manifest), PathBuf::from);
    let dir = dir.canonicalize().unwrap_or(dir);
    println!("cargo:rerun-if-changed={}", dir.display());
    println!("cargo:rustc-link-search=native={}", dir.display());
    println!("cargo:rustc-link-lib=dylib=krun");
    // Where it was linked from: a test that runs this build's VMM on Linux
    // (where only `$ORIGIN` is searched) names it to the loader.
    println!("cargo:rustc-env=ANCLAV_LIBKRUN_LINKED={}", dir.display());
    // A server's VMM (ADR 0019) finds libkrun beside it in its version's
    // folder, and names no folder of the build.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN");
        return;
    }
    println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../Frameworks");
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", dir.display());
}
