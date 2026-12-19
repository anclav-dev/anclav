//! The harnesses Anclav installs, pinned: Linux `arm64` and `x86_64` artifacts each,
//! with the digest its vendor publishes for it. Checked against the release manifests
//! and sums files named per entry. A version moves only with a new entry here (ADR 0011).

use super::{Artifact, Opens, Pack, Package, SignIn, SignInFolder, Sum};
use crate::harness::Harness;
use crate::provider::Provider;

/// Claude Code 2.1.337: `downloads.claude.ai/claude-code-releases/2.1.337/manifest.json`
/// (`platforms.linux-arm64.checksum`). The native binary; nothing else needed.
const CLAUDE_CODE: Package = Package {
    version: "2.1.337",
    artifact: Artifact {
        url: "https://downloads.claude.ai/claude-code-releases/2.1.337/linux-arm64/claude",
        sum: Sum::Sha256("1159d8c5981163c3c988f8f543f0314ae2decee19d9c97926bad203ce93fb5ca"),
        pack: Pack::File("claude"),
    },
    artifact_x86_64: Artifact {
        url: "https://downloads.claude.ai/claude-code-releases/2.1.337/linux-x64/claude",
        sum: Sum::Sha256("e102f5752019657477a0f39f9c8eed2bab7bf99e6adbbe4be10f939a8990e282"),
        pack: Pack::File("claude"),
    },
    commands: &[("claude", "claude")],
    providers: &[Provider::Anthropic],
    needs: &[
        "api.anthropic.com",
        "claude.ai",
        "platform.claude.com",
        "claude.com",
    ],
    env: &[("DISABLE_AUTOUPDATER", "1")],
    opens: Opens::Always,
    sign_in: SignIn {
        login: "claude auth login",
        headless_login: None,
        token: Some(".claude/.credentials.json"),
        also: &[],
        folder: Some(SignInFolder {
            var: "CLAUDE_CONFIG_DIR",
            dir: ".claude",
        }),
        accounts_apart: true,
    },
};

/// Codex CLI 0.174.0: the release's `codex-package_SHA256SUMS` (the package its
/// installer takes: the binary with its helpers and `rg`).
const CODEX: Package = Package {
    version: "0.174.0",
    artifact: Artifact {
        url: "https://github.com/openai/codex/releases/download/rust-v0.174.0/codex-package-aarch64-unknown-linux-musl.tar.gz",
        sum: Sum::Sha256("9f1bb312a958178ac3e08a1cadb39a9f1a7eaa8db49de69108e53c4500a5e90a"),
        pack: Pack::TarGz,
    },
    artifact_x86_64: Artifact {
        url: "https://github.com/openai/codex/releases/download/rust-v0.174.0/codex-package-x86_64-unknown-linux-musl.tar.gz",
        sum: Sum::Sha256("c354d08714521549f1b7f68de00c1eceab1672ef621f421e803ba056a7a51013"),
        pack: Pack::TarGz,
    },
    commands: &[("codex", "bin/codex")],
    providers: &[Provider::OpenAi],
    needs: &["api.openai.com", "auth.openai.com", "chatgpt.com"],
    env: &[],
    opens: Opens::Always,
    sign_in: SignIn {
        login: "codex login",
        headless_login: Some("codex login --device-auth"),
        token: Some(".codex/auth.json"),
        also: &[],
        folder: Some(SignInFolder {
            var: "CODEX_HOME",
            dir: ".codex",
        }),
        accounts_apart: true,
    },
};

/// Antigravity CLI 1.5.26: the manifest its installer reads
/// (`antigravity-cli-auto-updater-…run.app/manifests/linux_arm64.json`, its sha512).
/// Signs in with a Google account; no key variable is documented. Its installer
/// then runs the binary's own `install` step, which is not run here.
const ANTIGRAVITY: Package = Package {
    version: "1.5.26",
    artifact: Artifact {
        url: "https://storage.googleapis.com/antigravity-public/antigravity-cli/1.5.26-5842117080252416/linux-arm/cli_linux_arm64.tar.gz",
        sum: Sum::Sha512(
            "e4c21ab9f2d4e201f987eac13a57a984874d5ac5baea8f8aed7a976bd218f1a691c6cb6ac67aa9316f1653c4da83bc1df2d44748d00b4748cfe507ee5f0c7f4a",
        ),
        pack: Pack::TarGz,
    },
    artifact_x86_64: Artifact {
        url: "https://storage.googleapis.com/antigravity-public/antigravity-cli/1.5.26-5842117080252416/linux-x64/cli_linux_x64.tar.gz",
        sum: Sum::Sha512(
            "329e6075826b130477140cc53d19c51dc92336d417283902d33414a0bef4e3fbc9c504c93d8c3174ed5e2449d9378edffefbaeaca0c0a1c40a4b2fb74fb7fe81",
        ),
        pack: Pack::TarGz,
    },
    commands: &[("agy", "antigravity")],
    providers: &[],
    needs: &[
        "cloudcode-pa.googleapis.com",
        "oauth2.googleapis.com",
        "accounts.google.com",
        "antigravity.google",
    ],
    // Its token in a file of its data folder, never a keyring: the machine has
    // none, and without this it tries one first and falls back for an hour.
    env: &[("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1")],
    // Prints the sign-in page instead of opening it when `SSH_CONNECTION` is set.
    opens: Opens::NotOverSsh,
    // Its sign-in is «Google OAuth» on its own first screen. In the file store
    // the token is named after its keyring item: `antigravity-oauth-token`, and
    // `…-unified` beside it for its unified login (`AGY_UNIFIED_LOGIN`; from
    // 1.5.30 on by default and chosen by an `…-unified-session` file beside them).
    sign_in: SignIn {
        login: "agy",
        headless_login: None,
        token: Some(".gemini/antigravity-cli/antigravity-oauth-token"),
        also: &[".gemini/antigravity-cli/antigravity-oauth-token-unified"],
        folder: None,
        accounts_apart: true,
    },
};

/// `OpenCode` 2.2.5 (the version its preset was checked on): the release's
/// `SHA256SUMS` on github.com/anomalyco/opencode.
const OPENCODE: Package = Package {
    version: "2.2.5",
    artifact: Artifact {
        url: "https://github.com/anomalyco/opencode/releases/download/v2.2.5/opencode-linux-arm64.tar.gz",
        sum: Sum::Sha256("5a528f42caf576c6cdece6a191eb273d3db54effa5518e0402684d8f8026aeb6"),
        pack: Pack::TarGz,
    },
    artifact_x86_64: Artifact {
        url: "https://github.com/anomalyco/opencode/releases/download/v2.2.5/opencode-linux-x64.tar.gz",
        sum: Sum::Sha256("09f44302c10fd036912f59c81fd1aef5df45dd06f649197f9dfc9bbe2a79614e"),
        pack: Pack::TarGz,
    },
    commands: &[("opencode", "opencode")],
    providers: &Provider::ALL,
    // Only its providers' APIs, by the keys the profile has.
    needs: &[],
    env: &[("OPENCODE_DISABLE_AUTOUPDATE", "1")],
    opens: Opens::Always,
    sign_in: SignIn {
        login: "opencode auth login",
        headless_login: Some("opencode auth login --standalone"),
        token: Some(".local/share/opencode/opencode.db"),
        also: &[],
        folder: Some(SignInFolder {
            var: "XDG_DATA_HOME",
            dir: ".local/share",
        }),
        accounts_apart: true,
    },
};

/// Kimi Code 2.9.1 (Kimi's Python CLI is retired): `cdn.kimi.com/kimi-code/binaries/2.9.1/manifest.json`
/// (`platforms.linux-arm64.zstd.sha256`, the compressed file's).
const KIMI: Package = Package {
    version: "2.9.1",
    artifact: Artifact {
        url: "https://cdn.kimi.com/kimi-code/binaries/2.9.1/kimi-code-linux-arm64.zst",
        sum: Sum::Sha256("d9b4936d4a56f1972357ce2f90097e938d5ce4b3b6491f04e63e27ffe14a9e37"),
        pack: Pack::Zstd("kimi"),
    },
    artifact_x86_64: Artifact {
        url: "https://cdn.kimi.com/kimi-code/binaries/2.9.1/kimi-code-linux-x64.zst",
        sum: Sum::Sha256("09b9328a655d2e521609baa2f4a689dc464fc4dafb7191501914bea461c89abd"),
        pack: Pack::Zstd("kimi"),
    },
    commands: &[("kimi", "kimi")],
    providers: &[Provider::Moonshot],
    needs: &["api.kimi.com", "auth.kimi.com", "www.kimi.com"],
    env: &[("KIMI_CODE_NO_AUTO_UPDATE", "1")],
    opens: Opens::Always,
    sign_in: SignIn {
        login: "kimi login",
        headless_login: None,
        token: Some(".kimi-code/credentials/kimi-code.json"),
        also: &[],
        folder: Some(SignInFolder {
            var: "KIMI_CODE_HOME",
            dir: ".kimi-code",
        }),
        accounts_apart: true,
    },
};

/// GitHub Copilot CLI 1.0.122 (the version its preset was checked on): the
/// release's `SHA256SUMS.txt` on github.com/github/copilot-cli.
const COPILOT: Package = Package {
    version: "1.0.122",
    artifact: Artifact {
        url: "https://github.com/github/copilot-cli/releases/download/v1.0.122/copilot-linux-arm64.tar.gz",
        sum: Sum::Sha256("64cd036c115c1accb2a4bf5225e2c1656b4afe46554d69004d12ab46b7c45db8"),
        pack: Pack::TarGz,
    },
    artifact_x86_64: Artifact {
        url: "https://github.com/github/copilot-cli/releases/download/v1.0.122/copilot-linux-x64.tar.gz",
        sum: Sum::Sha256("c9ec5266742fda0c9f0bcdf7c68bb5a8cb85780ebbcbf58108f2070fd1f47de6"),
        pack: Pack::TarGz,
    },
    commands: &[("copilot", "copilot")],
    providers: &[Provider::GitHub],
    needs: &["api.githubcopilot.com", "api.github.com", "github.com"],
    env: &[("COPILOT_AUTO_UPDATE", "false")],
    opens: Opens::Always,
    // Without a keyring in the machine it keeps its token in its config.
    sign_in: SignIn {
        login: "copilot login",
        headless_login: None,
        token: Some(".copilot/config.json"),
        also: &[],
        folder: Some(SignInFolder {
            var: "COPILOT_HOME",
            dir: ".copilot",
        }),
        accounts_apart: true,
    },
};

/// Cursor agent 2026.12.04-3564be9: the package `cursor.com/install` fetches, with the
/// digest the vendor publishes beside it (`agent-cli-package.tar.gz.sha256` on
/// `downloads.cursor.com`; the installer itself checks nothing). It brings its own
/// Node. Signs in with a Cursor account (`cursor-agent login`); it also reads
/// `CURSOR_API_KEY`, which is not a provider's key here.
const CURSOR: Package = Package {
    version: "2026.12.04-3564be9",
    artifact: Artifact {
        url: "https://downloads.cursor.com/lab/2026.12.04-3564be9/linux/arm64/agent-cli-package.tar.gz",
        sum: Sum::Sha256("53792978c23e6fdd50f7153908a3e0a4afa41d861026c16fd745959eaaf5ee44"),
        pack: Pack::TarGz,
    },
    artifact_x86_64: Artifact {
        url: "https://downloads.cursor.com/lab/2026.12.04-3564be9/linux/x64/agent-cli-package.tar.gz",
        sum: Sum::Sha256("49a6a2d2c1aa87ad1156d1e639bdefc679c698e90191f7ef591803824063bc68"),
        pack: Pack::TarGz,
    },
    commands: &[("cursor-agent", "dist-package/cursor-agent")],
    providers: &[],
    needs: &["api2.cursor.sh", "cursor.com", "authenticate.cursor.sh"],
    env: &[],
    // Opens nothing in an ssh session (`SSH_*`): it prints the sign-in page.
    opens: Opens::NotOverSsh,
    sign_in: SignIn {
        login: "cursor-agent login",
        headless_login: None,
        token: Some(".config/cursor/auth.json"),
        also: &[],
        folder: Some(SignInFolder {
            var: "XDG_CONFIG_HOME",
            dir: ".config",
        }),
        accounts_apart: true,
    },
};

/// The package of a harness.
pub(super) const fn package(h: Harness) -> &'static Package {
    match h {
        Harness::ClaudeCode => &CLAUDE_CODE,
        Harness::Codex => &CODEX,
        Harness::Antigravity => &ANTIGRAVITY,
        Harness::OpenCode => &OPENCODE,
        Harness::Kimi => &KIMI,
        Harness::Copilot => &COPILOT,
        Harness::Cursor => &CURSOR,
    }
}
