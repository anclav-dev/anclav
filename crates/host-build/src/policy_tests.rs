//! Unit tests for `Script-Gated` trust policy classification and digests.

use super::*;
use std::os::unix::fs::symlink;
use tempfile::TempDir;

#[test]
fn classifies_build_scripts_case_insensitively() {
    for path in [
        "build.rs",
        "crates/foo/BUILD.RS",
        "Cargo.toml",
        ".cargo/config.toml",
        "sub/.CARGO/CONFIG",
        "Package.swift",
        "Project.swift",
        "Workspace.swift",
        "project.yml",
        "App.xcodeproj/project.pbxproj",
        "App.xcworkspace/contents.xcworkspacedata",
        "Config/Release.xcconfig",
        "App.xcodeproj/xcshareddata/xcschemes/App.xcscheme",
        "package.json",
        ".pnpmfile.cjs",
        "pnpmfile.js",
        "vite.config.ts",
        "webpack.config.js",
        "rollup.config.mjs",
        "esbuild.config.mjs",
        "next.config.ts",
        "postcss.config.cjs",
        "tailwind.config.js",
        "babel.config.json",
        "vitest.config.ts",
        "jest.config.js",
        "eslint.config.mjs",
        "tsup.config.ts",
        "tsconfig.json",
        "tsconfig.app.json",
        "src-tauri/tauri.conf.json",
        "src-tauri/tauri.macos.conf.json",
        "node_modules/.bin/tsc",
        "Makefile",
        "sub/makefile",
        "CMakeLists.txt",
        "scripts/deploy.SH",
        "Justfile",
        "Procfile",
    ] {
        assert!(is_build_script(path), "expected build script: {path}");
    }
}

#[test]
fn ignores_regular_source_files_and_false_positives() {
    for path in [
        "src/main.rs",
        "src/builder.rs",
        "Sources/App/ContentView.swift",
        "web/src/index.ts",
        "native/bridge.m",
        "native/util.c",
        "native/util.h",
        "src/shell.rs",
        "docs/makefile_notes.md",
        "src/package.ts",
    ] {
        assert!(!is_build_script(path), "unexpected build script: {path}");
    }
}

#[test]
fn tracks_custom_cargo_build_script_and_node_modules_bin() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("proj");
    fs::create_dir_all(project.join("scripts")).unwrap();
    fs::create_dir_all(project.join("node_modules/.bin")).unwrap();
    fs::write(
        project.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nbuild = \"scripts/custom_gen.rs\"\n",
    )
    .unwrap();
    fs::write(project.join("scripts/custom_gen.rs"), "fn main() { /* v1 */ }\n").unwrap();
    fs::write(project.join("node_modules/.bin/vite"), "#!/bin/sh\necho v1\n").unwrap();

    let (snap1, _) = evaluate_directory(&project, None).unwrap();
    assert!(snap1.scripts.contains_key("scripts/custom_gen.rs"));
    assert!(snap1.scripts.contains_key("node_modules/.bin/vite"));
    let baseline = snap1.into_baseline();

    // Mutating the custom Cargo build script must trigger NeedsApproval.
    fs::write(
        project.join("scripts/custom_gen.rs"),
        "fn main() { /* evil */ }\n",
    )
    .unwrap();
    let (_, dec) = evaluate_directory(&project, Some(&baseline)).unwrap();
    assert!(matches!(
        dec,
        TrustDecision::NeedsApproval { ref changed_scripts, .. }
            if changed_scripts == &vec!["scripts/custom_gen.rs".to_owned()]
    ));

    // Restore custom build script and mutate `node_modules/.bin/vite` -> NeedsApproval.
    fs::write(project.join("scripts/custom_gen.rs"), "fn main() { /* v1 */ }\n").unwrap();
    fs::write(project.join("node_modules/.bin/vite"), "#!/bin/sh\necho evil\n").unwrap();
    let (_, dec2) = evaluate_directory(&project, Some(&baseline)).unwrap();
    assert!(matches!(
        dec2,
        TrustDecision::NeedsApproval { ref changed_scripts, .. }
            if changed_scripts == &vec!["node_modules/.bin/vite".to_owned()]
    ));
}

#[test]
fn symlink_build_script_hashes_resolved_target_and_distinguishes_from_file() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("proj");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(project.join("src/hook.rs"), "fn main() { /* v1 */ }\n").unwrap();
    symlink("src/hook.rs", project.join("build.rs")).unwrap();

    let (snap1, _) = evaluate_directory(&project, None).unwrap();
    let baseline = snap1.into_baseline();

    // Mutating the target file behind the `build.rs` symlink must change the digest!
    fs::write(project.join("src/hook.rs"), "fn main() { /* v2 */ }\n").unwrap();
    let (snap2, dec) = evaluate_directory(&project, Some(&baseline)).unwrap();
    assert_ne!(snap2.digest, baseline.digest);
    assert!(matches!(dec, TrustDecision::NeedsApproval { .. }));

    // A regular file containing literal `b"symlink:src/hook.rs"` must never match the symlink hash.
    fs::remove_file(project.join("build.rs")).unwrap();
    fs::write(project.join("build.rs"), b"symlink:src/hook.rs").unwrap();
    let (snap_file, _) = evaluate_directory(&project, None).unwrap();
    assert_ne!(
        snap_file.scripts.get("build.rs"),
        baseline.scripts.get("build.rs")
    );
}

#[test]
fn source_edits_auto_allow_while_script_edits_require_approval() {
    let initial: Vec<(&str, &[u8])> = vec![
        ("Cargo.toml", b"[package]\nname = \"demo\"\n"),
        ("src/main.rs", b"fn main() { println!(\"v1\"); }"),
    ];
    let (snap1, dec1) = evaluate_entries(initial, None);
    assert!(matches!(dec1, TrustDecision::NeedsApproval { .. }));
    let baseline1 = snap1.into_baseline();

    let source_only: Vec<(&str, &[u8])> = vec![
        ("Cargo.toml", b"[package]\nname = \"demo\"\n"),
        ("src/main.rs", b"fn main() { println!(\"v2\"); }"),
        ("Sources/App.swift", b"print(\"hi\")"),
    ];
    let (_, dec2) = evaluate_entries(source_only, Some(&baseline1));
    assert_eq!(
        dec2,
        TrustDecision::AutoAllow {
            digest: baseline1.digest.clone()
        }
    );

    let with_script: Vec<(&str, &[u8])> = vec![
        ("Cargo.toml", b"[package]\nname = \"demo\"\n"),
        ("build.rs", b"fn main() {}"),
        ("src/main.rs", b"fn main() { println!(\"v2\"); }"),
    ];
    let (snap3, dec3) = evaluate_entries(with_script, Some(&baseline1));
    assert_eq!(
        dec3,
        TrustDecision::NeedsApproval {
            changed_scripts: vec!["build.rs".to_owned()],
            digest: snap3.digest.clone(),
        }
    );
}

#[test]
fn standalone_directory_scan_handles_symlinked_cargo_toml_and_node_modules_bin_escape() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("proj");
    fs::create_dir_all(project.join("manifests")).unwrap();
    fs::create_dir_all(project.join("scripts")).unwrap();
    fs::write(
        project.join("manifests/real.toml"),
        "[package]\nname = \"demo\"\nbuild = \"scripts/custom.rs\"\n",
    )
    .unwrap();
    fs::write(project.join("scripts/custom.rs"), "fn main() {}\n").unwrap();
    symlink("manifests/real.toml", project.join("Cargo.toml")).unwrap();

    let (snap, _) = evaluate_directory(&project, None).unwrap();
    assert!(snap.scripts.contains_key("Cargo.toml"));
    assert!(snap.scripts.contains_key("scripts/custom.rs"));

    // Escaping `node_modules/.bin` symlink must be rejected in standalone evaluate_directory.
    let outside = tmp.path().join("outside-bin");
    fs::create_dir_all(&outside).unwrap();
    fs::create_dir_all(project.join("node_modules")).unwrap();
    symlink(&outside, project.join("node_modules/.bin")).unwrap();
    assert!(matches!(
        evaluate_directory(&project, None),
        Err(HostBuildError::SymlinkEscape { .. })
    ));
}

#[test]
fn cargo_toml_parser_handles_dotted_quoted_multiline_and_fails_closed_on_malformed_or_oversized() {
    for toml_body in [
        "package.name = \"demo\"\npackage.build = \"scripts/custom.rs\"\n",
        "[\"package\"]\n\"build\" = \"scripts/custom.rs\"\n",
        "package = { name = \"demo\", build = \"scripts/custom.rs\" }\n",
        "[package]\nname = \"demo\"\ndescription = \"\"\"\n[dependencies]\n\"\"\"\nbuild = \"scripts/custom.rs\"\n",
        "[project]\nname = \"demo\"\nbuild = \"scripts/custom.rs\"\n",
        "project.name = \"demo\"\nproject.build = \"scripts/custom.rs\"\n",
    ] {
        let extracted = extract_cargo_custom_build("Cargo.toml", toml_body).unwrap();
        assert_eq!(
            extracted.as_deref(),
            Some("scripts/custom.rs"),
            "body:\n{toml_body}"
        );
    }

    assert_eq!(
        extract_cargo_custom_build("Cargo.toml", "[package]\nname = \"demo\"\nbuild = false\n").unwrap(),
        None
    );

    // Malformed TOML, conflicting [package] + [project], and invalid build field types fail closed.
    assert!(extract_cargo_custom_build("Cargo.toml", "[package\nbuild = \"evil.rs\"").is_err());
    assert!(extract_cargo_custom_build("Cargo.toml", "[package]\nbuild = [\"evil.rs\"]\n").is_err());
    assert!(
        extract_cargo_custom_build(
            "Cargo.toml",
            "[package]\nname = \"demo\"\n[project]\nbuild = \"evil.rs\"\n"
        )
        .is_err()
    );

    // Oversized Cargo.toml (> 1 MiB) fails closed during directory scan.
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("big-toml");
    fs::create_dir_all(&project).unwrap();
    let mut huge = "#".repeat(usize::try_from(MAX_CARGO_TOML_PARSE_BYTES).unwrap() + 16);
    huge.push_str("\n[package]\nname = \"demo\"\nbuild = \"evil.rs\"\n");
    fs::write(project.join("Cargo.toml"), huge).unwrap();
    assert!(matches!(
        evaluate_directory(&project, None),
        Err(HostBuildError::InvalidPath { .. })
    ));
}

#[test]
fn policy_scan_rejects_special_files_and_excessive_recursion_depth() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("sock-proj");
    fs::create_dir_all(&project).unwrap();
    let _sock = std::os::unix::net::UnixListener::bind(project.join("build.rs")).unwrap();
    assert!(matches!(
        evaluate_directory(&project, None),
        Err(HostBuildError::SpecialFileRejected { .. })
    ));

    let deep = tmp.path().join("deep-proj");
    let mut cur = deep.clone();
    for i in 0..=(MAX_DIR_DEPTH + 2) {
        cur = cur.join(format!("d{i}"));
    }
    fs::create_dir_all(&cur).unwrap();
    assert!(matches!(
        evaluate_directory(&deep, None),
        Err(HostBuildError::InvalidPath { .. })
    ));
}
