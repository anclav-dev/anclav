//! `Script-Gated` path classification and normalization ([ADR 0030]).

/// Exact lowercased filenames that can execute commands or steer a host build.
const EXACT_SCRIPT_FILENAMES: &[&str] = &[
    "build.rs",
    "cargo.toml",
    "package.swift",
    "project.swift",
    "workspace.swift",
    "project.yml",
    "package.json",
    ".npmrc",
    ".yarnrc",
    ".yarnrc.yml",
    ".pnpmfile.cjs",
    "pnpmfile.js",
    "pnpm-workspace.yaml",
    "makefile",
    "gnumakefile",
    "bsdmakefile",
    "cmakelists.txt",
    "procfile",
    "justfile",
    ".justfile",
    "rakefile",
    "podfile",
    "gemfile",
    "fastfile",
    "tauri.conf.json",
    "rust-toolchain",
    "rust-toolchain.toml",
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "settings.gradle.kts",
    "meson.build",
    "build.ninja",
    "workspace",
    "workspace.bazel",
    "module.bazel",
    "build",
    "build.bazel",
    ".envrc",
];

/// Lowercased filename prefixes for JS/TS build and test runner configs.
const CONFIG_PREFIXES: &[&str] = &[
    "vite.config.",
    "webpack.config.",
    "rollup.config.",
    "esbuild.config.",
    "next.config.",
    "postcss.config.",
    "tailwind.config.",
    "babel.config.",
    "vitest.config.",
    "jest.config.",
    "eslint.config.",
    "tsup.config.",
];

/// Lowercased file extensions that denote build scripts or build configuration.
const SCRIPT_EXTENSIONS: &[&str] = &[
    "pbxproj",
    "xcconfig",
    "xcscheme",
    "xcworkspacedata",
    "mk",
    "cmake",
    "sh",
    "bash",
    "zsh",
    "command",
    "fish",
    "bzl",
];

/// Normalizes a relative path for deterministic APFS-compatible matching:
/// replaces `\` with `/`, strips leading `./` or `/`, and drops empty segments.
pub fn normalize_relative_path(rel_path: &str) -> String {
    let slashed = rel_path.replace('\\', "/");
    let mut parts = Vec::new();
    for raw in slashed.split('/') {
        if raw.is_empty() || raw == "." {
            continue;
        }
        parts.push(raw);
    }
    parts.join("/")
}

/// Returns `true` if `rel_path` names a build-affecting script, manifest, or hook.
///
/// Matching is path-normalized and ASCII case-insensitive so APFS case variants
/// (`BUILD.RS`, `Makefile`, `Package.SWIFT`, `.CARGO/CONFIG.TOML`) are caught.
pub fn is_build_script(rel_path: &str) -> bool {
    let normalized = normalize_relative_path(rel_path);
    if normalized.is_empty() {
        return false;
    }
    let lower = normalized.to_ascii_lowercase();
    let segments: Vec<&str> = lower.split('/').collect();
    let Some(&file_name) = segments.last() else {
        return false;
    };

    if EXACT_SCRIPT_FILENAMES.contains(&file_name)
        || CONFIG_PREFIXES.iter().any(|p| file_name.starts_with(p))
        || is_tsconfig_or_tauri_variant(file_name)
    {
        return true;
    }

    // Match `.cargo/config` and `.cargo/config.*` at any depth.
    if segments.len() >= 2
        && segments[segments.len() - 2] == ".cargo"
        && (file_name == "config" || file_name.starts_with("config."))
    {
        return true;
    }

    // Any binary/shim under `node_modules/.bin/` executes during npm/pnpm scripts.
    if segments.windows(2).any(|w| w == ["node_modules", ".bin"]) && segments.len() >= 3 {
        return true;
    }

    if let Some((_, ext)) = file_name.rsplit_once('.')
        && SCRIPT_EXTENSIONS.contains(&ext)
    {
        return true;
    }

    false
}

fn is_tsconfig_or_tauri_variant(file_name: &str) -> bool {
    let is_json = std::path::Path::new(file_name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
    let is_tsconfig = file_name == "tsconfig.json" || (file_name.starts_with("tsconfig.") && is_json);
    let is_tauri = file_name.starts_with("tauri.") && file_name.ends_with(".conf.json");
    is_tsconfig || is_tauri
}
