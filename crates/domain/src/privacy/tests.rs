use super::*;

fn host(s: &str) -> BlockedHost {
    s.parse().unwrap()
}

fn set(p: &mut Presets, preset: Harness, on: bool) {
    p.apply(PresetChange::Set { preset, on }).unwrap();
}

#[test]
fn every_catalog_entry_is_valid() {
    for h in Harness::with_presets() {
        let p = catalog::preset(h).unwrap();
        assert!(
            !p.env.is_empty() || !p.hosts.is_empty() || !p.shared.is_empty(),
            "{} does nothing",
            h.id()
        );
        for (n, v) in p.env {
            assert!(EnvVar::new(n, v).is_ok(), "{}: {n}={v}", h.id());
        }
        for name in p.hosts.iter().chain(p.shared) {
            assert_eq!(name.parse::<BlockedHost>().unwrap().as_str(), *name, "{}", h.id());
        }
    }
    for (n, v) in catalog::FRONTEND_ENV {
        assert!(EnvVar::new(n, v).is_ok(), "frontend: {n}={v}");
    }
    for name in catalog::FRONTEND_HOSTS {
        assert_eq!(name.parse::<BlockedHost>().unwrap().as_str(), *name, "frontend");
    }
}

#[test]
fn presets_never_touch_the_tools_own_hosts() {
    for (blocked, by) in Presets::default().blocked() {
        assert!(!too_broad(&blocked), "{blocked} ({by:?}) is too broad");
    }
}

#[test]
fn what_the_agents_need_is_a_tool_host_no_preset_refuses() {
    let needed = Harness::ALL
        .into_iter()
        .flat_map(|h| h.package().needs.iter().copied())
        .chain(crate::Provider::ALL.map(crate::Provider::api_host));
    for host in needed {
        assert!(catalog::TOOL_HOSTS.contains(&host), "{host} is not a tool host");
    }
}

#[test]
fn presets_never_set_one_variable_two_ways() {
    let all: Vec<EnvVar> = Harness::ALL.into_iter().flat_map(Harness::environment).collect();
    for a in &all {
        for b in &all {
            assert!(a.name() != b.name() || a.value() == b.value(), "{a} vs {b}");
        }
    }
}

#[test]
fn all_presets_are_on_for_a_new_profile() {
    let p = Presets::default();
    assert!(Harness::ALL.iter().all(|h| p.is_on(*h)));
    let env = p.environment();
    assert!(
        env.iter()
            .any(|v| v.to_string() == "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1")
    );
    assert!(env.iter().any(|v| v.to_string() == "DISABLE_GROWTHBOOK=1"));
    assert!(
        env.iter()
            .any(|v| v.to_string() == "OPENCODE_DISABLE_AUTOUPDATE=1")
    );
    assert!(!env.iter().any(|v| v.name() == "T3CODE_TELEMETRY_ENABLED"));
    assert!(!env.iter().any(|v| v.name() == "ORCA_TELEMETRY_DISABLED"));
    assert_eq!(env.iter().filter(|v| v.name() == "DO_NOT_TRACK").count(), 1);
    let reason = |name: &str| {
        p.blocked()
            .into_iter()
            .find(|(h, _)| h.as_str() == name)
            .map(|(_, by)| by)
    };
    assert_eq!(reason("ingest.t3.codes"), Some(BlockedBy::Default));
    assert_eq!(
        reason("statsig.anthropic.com").and_then(BlockedBy::preset),
        Some("claude-code")
    );
    assert_eq!(
        reason("s-cdn.anthropic.com"),
        Some(BlockedBy::Preset {
            harness: Harness::ClaudeCode,
            shared: false,
        })
    );
    assert_eq!(
        reason("hexagon-cdn.com"),
        Some(BlockedBy::Preset {
            harness: Harness::ClaudeCode,
            shared: true,
        })
    );
    assert_eq!(
        reason("statsigapi.net"),
        Some(BlockedBy::Preset {
            harness: Harness::Codex,
            shared: true
        })
    );
}

#[test]
fn a_preset_turned_off_takes_its_variables_and_hosts_away() {
    let mut p = Presets::default();
    set(&mut p, Harness::Kimi, false);
    assert!(
        !p.environment()
            .iter()
            .any(|v| v.name() == "KIMI_DISABLE_TELEMETRY")
    );
    assert!(
        !p.blocked()
            .iter()
            .any(|(h, _)| h.as_str() == "telemetry-logs.kimi.com")
    );
    // Another preset's variables stay.
    assert!(p.environment().iter().any(|v| v.name() == "DISABLE_TELEMETRY"));
    set(&mut p, Harness::Kimi, true);
    assert!(p.is_on(Harness::Kimi));
}

#[test]
fn the_persons_hosts_are_added_and_removed_but_preset_hosts_stay() {
    let mut p = Presets::default();
    let mine = host("metrics.example.com");
    p.apply(PresetChange::Block { host: mine.clone() }).unwrap();
    let (_, by) = p.blocked().into_iter().find(|(h, _)| *h == mine).unwrap();
    assert_eq!(by, BlockedBy::List);
    p.apply(PresetChange::Unblock { host: mine.clone() }).unwrap();
    assert_eq!(
        p.apply(PresetChange::Unblock { host: mine.clone() }),
        Err(PresetError::NotBlocked(mine.to_string()))
    );
    let theirs = host("statsig.anthropic.com");
    assert!(matches!(
        p.apply(PresetChange::Unblock { host: theirs.clone() }),
        Err(PresetError::ByPreset {
            preset: "claude-code",
            ..
        })
    ));
    // On both lists, the preset's reason is the one given.
    p.apply(PresetChange::Block { host: theirs.clone() }).unwrap();
    let (_, by) = p.blocked().into_iter().find(|(h, _)| *h == theirs).unwrap();
    assert!(matches!(
        by,
        BlockedBy::Preset {
            harness: Harness::ClaudeCode,
            ..
        }
    ));
}

#[test]
fn hosts_too_broad_for_the_persons_list_are_refused() {
    let mut p = Presets::default();
    for broad in [
        "co.uk",
        "github.io",
        "anthropic.com",
        "githubusercontent.com",
        "googleapis.com",
    ] {
        assert_eq!(
            p.apply(PresetChange::Block { host: host(broad) }),
            Err(PresetError::TooBroad(broad.into())),
            "{broad}"
        );
    }
    for fine in [
        "sentry.io",
        "metrics.example.co.uk",
        "someone.github.io",
        "statsig.anthropic.com",
    ] {
        assert_eq!(
            p.apply(PresetChange::Block { host: host(fine) }),
            Ok(()),
            "{fine}"
        );
    }
}

#[test]
fn stored_presets_round_trip_and_unknown_ones_are_skipped() {
    let mut p = Presets::default();
    set(&mut p, Harness::Codex, false);
    p.apply(PresetChange::Block {
        host: host("x.example"),
    })
    .unwrap();
    let json = serde_json::to_string(&p).unwrap();
    assert_eq!(json, r#"{"off":["codex"],"block":["x.example"]}"#);
    assert_eq!(serde_json::from_str::<Presets>(&json).unwrap(), p);
    let later = r#"{"off":["codex","some-future-tool"],"seen":2}"#;
    let read: Presets = serde_json::from_str(later).unwrap();
    assert!(!read.is_on(Harness::Codex));
    assert!(serde_json::from_str::<Presets>(r#"{"block":["com"]}"#).is_err());
}

#[test]
fn a_profile_that_turned_off_removed_tools_still_loads() {
    // T3 Code (a chat UI, not a provider), Gemini CLI (replaced by Antigravity CLI)
    // and Grok CLI were presets once.
    let kept = r#"{"off":["t3-code","gemini","grok","kimi"]}"#;
    let read: Presets = serde_json::from_str(kept).unwrap();
    assert!(!read.is_on(Harness::Kimi));
    assert!(read.is_on(Harness::Codex));
    assert_eq!(serde_json::to_string(&read).unwrap(), r#"{"off":["kimi"]}"#);
}

#[test]
fn a_kept_name_that_no_longer_parses_still_loads_and_comes_off() {
    let mut p: Presets = serde_json::from_str(r#"{"block":["xn--ab.com"]}"#).unwrap();
    assert_eq!(
        p.custom().map(BlockedHost::unicode).collect::<Vec<_>>(),
        ["xn--ab.com"]
    );
    p.apply(PresetChange::Unblock {
        host: BlockedHost::listed("xn--ab.com").unwrap(),
    })
    .unwrap();
    assert_eq!(p.custom().count(), 0);
}

#[test]
fn changes_read_as_the_page_sends_them() {
    let change: PresetChange =
        serde_json::from_str(r#"{"kind":"set","preset":"opencode","on":false}"#).unwrap();
    assert_eq!(
        change,
        PresetChange::Set {
            preset: Harness::OpenCode,
            on: false
        }
    );
    assert!(serde_json::from_str::<PresetChange>(r#"{"kind":"block","host":"io"}"#).is_err());
}

#[test]
fn preset_ids_parse_back() {
    assert!("antigravity".parse::<Harness>().is_err(), "no preset yet");
    for h in Harness::with_presets() {
        assert_eq!(h.id().parse::<Harness>(), Ok(h));
        let json = serde_json::to_string(&h).unwrap();
        assert_eq!(json, format!("\"{}\"", h.id()));
    }
    assert!(matches!(
        "vim".parse::<Harness>(),
        Err(PresetError::UnknownPreset(_))
    ));
}

#[test]
fn agents_disabled_suppresses_harness_presets_while_keeping_custom_block_list() {
    let all_off = Presets::all_off();
    assert!(Harness::with_presets().all(|h| !all_off.is_on(h)));
    assert!(all_off.blocked_for(false).is_empty());

    let mut p = Presets::default();
    p.apply(PresetChange::Block {
        host: host("metrics.example.com"),
    })
    .unwrap();
    // With agents on, GitHub Copilot CLI preset blocks collector.github.com.
    assert!(
        p.blocked_for(true)
            .iter()
            .any(|(h, _)| h.as_str() == "collector.github.com")
    );
    // With agents off, only the person's own custom block list stays active.
    let off_blocked = p.blocked_for(false);
    assert_eq!(off_blocked, [(host("metrics.example.com"), BlockedBy::List)]);
    // Stored preset toggles remain untouched for when agents are re-enabled.
    assert!(p.is_on(Harness::Copilot));
    assert_eq!(p.blocking_for(true, "ingest.t3.codes"), Some(BlockedBy::Default));
    assert_eq!(p.blocking_for(false, "ingest.t3.codes"), None);
    assert_eq!(p.blocking_for(false, "collector.github.com"), None);
    assert_eq!(
        p.blocking_for(false, "metrics.example.com"),
        Some(BlockedBy::List)
    );
    assert_eq!(
        p.environment_for(false),
        vec![EnvVar::new("DO_NOT_TRACK", "1").unwrap()]
    );
}

#[test]
fn environment_for_installed_scopes_variables_to_installed_and_enabled_harnesses() {
    let mut p = Presets::default();
    let dnt = vec![EnvVar::new("DO_NOT_TRACK", "1").unwrap()];

    // No harnesses installed -> only standard DO_NOT_TRACK.
    assert_eq!(p.environment_for_installed(true, []), dnt);

    // Only Claude Code installed -> only Claude Code + DO_NOT_TRACK (deduplicated).
    let claude = p.environment_for_installed(true, [Harness::ClaudeCode, Harness::ClaudeCode]);
    assert!(
        claude
            .iter()
            .any(|v| v.to_string() == "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1")
    );
    assert!(claude.iter().any(|v| v.to_string() == "DISABLE_GROWTHBOOK=1"));
    assert_eq!(claude.iter().filter(|v| v.name() == "DO_NOT_TRACK").count(), 1);
    assert!(!claude.iter().any(|v| v.name() == "KIMI_DISABLE_TELEMETRY"));
    assert!(!claude.iter().any(|v| v.name() == "OPENCODE_DISABLE_AUTOUPDATE"));
    assert!(!claude.iter().any(|v| v.name() == "COPILOT_TELEMETRY_DISABLED"));

    // Agents disabled -> harness vars suppressed even if installed.
    assert_eq!(p.environment_for_installed(false, [Harness::ClaudeCode]), dnt);

    // Preset turned off -> its vars omitted even when installed.
    set(&mut p, Harness::ClaudeCode, false);
    assert_eq!(p.environment_for_installed(true, [Harness::ClaudeCode]), dnt);
}
