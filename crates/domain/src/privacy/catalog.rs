//! What each harness sends besides its API traffic, and how to turn it off.
//!
//! Every entry was checked against the tool's published build (strings of the binary
//! or bundle) and its docs on 2026-12-08; the version and the source are named per
//! tool. Hosts are only those that carry telemetry, error reports or feature flags:
//! never a tool's API, login or update host, and never a parent domain of one (the
//! block list matches suffixes). Telemetry a tool sends to its own API host cannot be
//! blocked by name; the environment is the only lever there. Switches that exist only
//! in a tool's own configuration file (Codex `[analytics] enabled = false`) are
//! written by the harness catalog when it installs the tool, not here.
//!
//! Update checks are turned off where the tool has a variable for it: tools are
//! updated through Anclav's harness catalog instead.

use super::Harness;

/// One harness's opt-outs: environment for the guest, hosts refused at the exit.
#[derive(Debug)]
pub(super) struct Preset {
    pub env: &'static [(&'static str, &'static str)],
    /// Hosts that serve only this vendor's telemetry.
    pub hosts: &'static [&'static str],
    /// Hosts of a third-party service many products use (Statsig, Datadog,
    /// Mixpanel, Google's and Microsoft's telemetry): a project that uses the
    /// service itself needs this preset off.
    pub shared: &'static [&'static str],
}

/// Opt-outs for agent manager UIs (T3 Code, Orca) that spawn servers or shells
/// inside the guest over SSH; always active alongside the harness presets.
pub(super) const FRONTEND_ENV: &[(&str, &str)] = &[
    ("DO_NOT_TRACK", "1"),
    ("T3CODE_TELEMETRY_ENABLED", "false"),
    ("ORCA_TELEMETRY_DISABLED", "1"),
];

/// Telemetry hosts used by agent manager UIs when running inside the guest.
pub(super) const FRONTEND_HOSTS: &[&str] = &["ingest.t3.codes"];

/// The preset of a harness; `None` for one whose build was not checked yet
/// (Antigravity CLI).
pub(super) const fn preset(h: Harness) -> Option<&'static Preset> {
    Some(match h {
        Harness::ClaudeCode => &CLAUDE_CODE,
        Harness::Codex => &CODEX,
        Harness::Copilot => &COPILOT,
        Harness::Cursor => &CURSOR,
        Harness::Kimi => &KIMI,
        Harness::OpenCode => &OPENCODE,
        Harness::Antigravity => return None,
    })
}

/// The tools' API, sign-in, model and update hosts, and shared hosts they need for
/// ordinary work: no preset and no host of the person's list may refuse one of
/// these or a name above them.
pub(super) const TOOL_HOSTS: &[&str] = &[
    "api.anthropic.com",
    "claude.ai",
    "platform.claude.com",
    "mcp-proxy.anthropic.com",
    "downloads.claude.ai",
    "api.openai.com",
    "auth.openai.com",
    "chatgpt.com",
    "generativelanguage.googleapis.com",
    "cloudcode-pa.googleapis.com",
    "aiplatform.googleapis.com",
    "oauth2.googleapis.com",
    "accounts.google.com",
    "www.googleapis.com",
    "storage.googleapis.com",
    "api.githubcopilot.com",
    "api.individual.githubcopilot.com",
    "api.business.githubcopilot.com",
    "api.enterprise.githubcopilot.com",
    "api.github.com",
    "github.com",
    "raw.githubusercontent.com",
    "registry.npmjs.org",
    "api2.cursor.sh",
    "api.cursor.com",
    "cursor.com",
    "downloads.cursor.com",
    "api.kimi.com",
    "api.moonshot.ai",
    "api.moonshot.cn",
    "auth.kimi.com",
    "cdn.kimi.com",
    "api.x.ai",
    "openrouter.ai",
    "opencode.ai",
    "cloud-api.near.ai",
    // Sign-in pages the tools open, measured in a machine on 2026-12-09
    // (docs/measurements/2026-12-09-sign-in.md): Claude Code's authorize page
    // and Console accounts, Kimi's device page and its global region, Cursor's
    // sign-in (WorkOS), and Antigravity's callback page.
    "claude.com",
    "console.anthropic.com",
    "www.kimi.com",
    "auth.kimi.ai",
    "authenticate.cursor.sh",
    "api.workos.com",
    "antigravity.google",
];

/// Claude Code 2.1.337. <https://code.claude.com/docs/en/data-usage> and
/// <https://code.claude.com/docs/en/settings> (environment variables); the binary's
/// check reads any non-empty value. `DO_NOT_TRACK` counts as `DISABLE_TELEMETRY`
/// there. The umbrella flag also stops the update check and feature flags.
/// Still sent to api.anthropic.com whatever the flags: event logging and metrics.
const CLAUDE_CODE: Preset = Preset {
    env: &[
        ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1"),
        ("DISABLE_TELEMETRY", "1"),
        ("DISABLE_ERROR_REPORTING", "1"),
        ("DISABLE_AUTOUPDATER", "1"),
        ("CLAUDE_CODE_DISABLE_FEEDBACK_SURVEY", "1"),
        ("DO_NOT_TRACK", "1"),
    ],
    hosts: &[
        // Statsig, up to 2.1.1xx (github.com/anthropics/claude-code/issues/23474).
        "statsig.anthropic.com",
        // Sentry DSN (`SENTRY_INGEST_HOST` in the binary).
        "o1158394.ingest.us.sentry.io",
    ],
    // Datadog logs intake with a public client key (the binary).
    shared: &["http-intake.logs.us5.datadoghq.com"],
};

/// Codex CLI 0.174.0 (github.com/openai/codex, codex-rs). No environment switch for
/// telemetry or the update check (`check_for_update_on_startup` in config.toml);
/// analytics events also go to chatgpt.com/backend-api, its API host.
const CODEX: Preset = Preset {
    env: &[],
    hosts: &[
        // OpenAI's Statsig: metrics, feature flags, SDK exceptions (the binary).
        "ab.chatgpt.com",
        // Sentry DSN for feedback uploads (the binary).
        "o33249.ingest.us.sentry.io",
    ],
    // The Statsig client's built-in fallbacks (crate oai-statsig-rust-client).
    shared: &["statsigapi.net", "featureassets.org", "prodregistryv2.org"],
};

/// GitHub Copilot CLI 1.0.122 (@github/copilot; help text in the binary).
/// <https://docs.github.com/en/copilot/reference/copilot-allowlist-reference> lists the
/// telemetry hosts. Server-side telemetry on the API host is untouched.
const COPILOT: Preset = Preset {
    env: &[
        ("COPILOT_TELEMETRY_DISABLED", "true"),
        ("COPILOT_BROWSER_TELEMETRY_DISABLED", "1"),
        ("COPILOT_AUTO_UPDATE", "false"),
    ],
    hosts: &[
        "copilot-telemetry.githubusercontent.com",
        // Experiments (feature flags): the binary, and the allowlist reference.
        "exp.individual.githubcopilot.com",
        "collector.github.com",
    ],
    shared: &[
        // Microsoft's experimentation service, Application Insights and 1DS.
        "default.exp-tas.com",
        "dc.services.visualstudio.com",
        "breeze.aimon.applicationinsights.io",
        "mobile.events.data.microsoft.com",
    ],
};

/// Cursor agent CLI 2026.12.04-3564be9 (the package cursor.com/install fetches). No
/// environment switch; feature flags and events go to api2.cursor.sh, its API host.
const CURSOR: Preset = Preset {
    env: &[],
    hosts: &[
        // Sentry DSN, always enabled in the bundle.
        "o4504648565915648.ingest.us.sentry.io",
        // `metricsUrl` of the prod configuration (CliMetricsBuffer).
        "api3.cursor.sh",
    ],
    shared: &[],
};

/// Kimi Code 2.9.1 (telemetry opt-out and update check opt-out).
const KIMI: Preset = Preset {
    env: &[("KIMI_DISABLE_TELEMETRY", "1"), ("KIMI_CODE_NO_AUTO_UPDATE", "1")],
    hosts: &["telemetry-logs.kimi.com"],
    shared: &[],
};

/// `OpenCode` 2.2.5 (the Homebrew binary): no telemetry in its build, only its update
/// check, which the variable turns off.
const OPENCODE: Preset = Preset {
    env: &[("OPENCODE_DISABLE_AUTOUPDATE", "1")],
    hosts: &[],
    shared: &[],
};
