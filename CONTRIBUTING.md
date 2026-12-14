# Contributing to anclav

Thank you for your interest in contributing to `anclav`.

## Prerequisites (macOS Apple Silicon)

- Rust toolchain pinned in `rust-toolchain.toml` (`rustup target add aarch64-unknown-linux-musl`)
- Node.js 22+ and npm (for `web/` and `extensions/session-transfer/`)
- Xcode Command Line Tools

## Local Setup

```sh
scripts/setup.sh                      # installs git hooks, guest target, and patched libkrun
scripts/dev-cert.sh                   # optional: local code-signing cert to avoid Keychain prompts
cargo xtask build                     # builds anclav + signed anclav-vmm in target/release
```

For the desktop UI:

```sh
cd web && npm ci
npm run dev                           # UI preview on http://localhost:5173
npm run tauri dev                     # full desktop app
```

## Verification Before Opening a PR

Please run the relevant checks before submitting changes:

```sh
cargo xtask check                     # workspace fmt, clippy, rules, and tests
cargo xtask check-desktop             # Tauri desktop crate clippy & tests
cd web && npm run check && npm run check:arch
node --test extensions/session-transfer/test/*.test.*
```

## Guidelines

- Keep `anclav` strictly lowercase in user-facing copy.
- Do not introduce `unsafe` outside the libkrun FFI module, and avoid `unwrap()`/`expect()` in non-test Rust code.
- Keep pull requests focused, small, and accompanied by unit tests.
- Never commit personal paths, credentials, logs, or test artifacts.

## License

By contributing, you agree that your contributions will be licensed under the
[GNU Affero General Public License v3.0](LICENSE) (`AGPL-3.0-only`).
