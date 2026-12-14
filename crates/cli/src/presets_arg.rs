//! The no-telemetry presets on the command line: `--preset claude-code=off`,
//! `--block host`, `--unblock host`, and how `show` lists them.

use anclav_domain::{BlockedBy, BlockedHost, Harness, PresetChange, Presets};
use anyhow::Result;

#[derive(clap::Args, Debug, Default)]
pub struct PresetArgs {
    /// Turn a harness's preset (telemetry, error reports, update checks) on or off:
    /// <preset>=on|off, repeatable (claude-code, codex, copilot, cursor, kimi,
    /// opencode). Takes effect on the next start.
    #[arg(long = "preset", value_parser = parse_preset)]
    pub presets: Vec<(Harness, bool)>,
    /// Refuse a host and every name under it at the exit, repeatable.
    #[arg(long, value_parser = parse_host)]
    pub block: Vec<BlockedHost>,
    /// Take a host off the profile's own block list, repeatable.
    #[arg(long, value_parser = parse_listed)]
    pub unblock: Vec<BlockedHost>,
}

fn parse_preset(s: &str) -> Result<(Harness, bool), String> {
    let (id, state) = s.split_once('=').ok_or("<preset>=on|off")?;
    let on = match state {
        "on" => true,
        "off" => false,
        _ => return Err("<preset>=on|off".into()),
    };
    Ok((id.parse().map_err(|e| format!("{e}"))?, on))
}

fn parse_host(s: &str) -> Result<BlockedHost, String> {
    s.parse().map_err(|e| format!("{e}"))
}

/// A host on the list, as `show` prints it, or typed in its own script.
fn parse_listed(s: &str) -> Result<BlockedHost, String> {
    BlockedHost::listed(s)
        .or_else(|_| s.parse())
        .map_err(|e| format!("{e}"))
}

impl PresetArgs {
    /// The changes asked for, in order: switches, then hosts added, then removed.
    pub fn changes(&self) -> Vec<PresetChange> {
        let set = self
            .presets
            .iter()
            .map(|&(preset, on)| PresetChange::Set { preset, on });
        let block = self.block.iter().map(|h| PresetChange::Block { host: h.clone() });
        let unblock = self
            .unblock
            .iter()
            .map(|h| PresetChange::Unblock { host: h.clone() });
        set.chain(block).chain(unblock).collect()
    }
}

/// The presets and the hosts they refuse, for `anclav show`.
pub fn show(p: &Presets, agents_enabled: bool) {
    let effective = p.effective(agents_enabled);
    let on: Vec<&str> = Harness::with_presets()
        .filter(|h| effective.is_on(*h))
        .map(Harness::id)
        .collect();
    let off: Vec<&str> = Harness::with_presets()
        .filter(|h| !effective.is_on(*h))
        .map(Harness::id)
        .collect();
    let list = |v: &[&str]| {
        if v.is_empty() {
            "none".to_owned()
        } else {
            v.join(", ")
        }
    };
    println!("  presets     on: {}; off: {}", list(&on), list(&off));
    let blocked = p.blocked_for(agents_enabled);
    let pick = |want: fn(BlockedBy) -> bool| -> Vec<&str> {
        blocked
            .iter()
            .filter(|(_, by)| want(*by))
            .map(|(h, _)| h.as_str())
            .collect()
    };
    let custom = pick(|by| by == BlockedBy::List);
    let shared = pick(|by| matches!(by, BlockedBy::Preset { shared: true, .. }));
    println!(
        "  blocked     {} hosts by presets; own list: {}",
        blocked.len() - custom.len(),
        list(&custom)
    );
    if !shared.is_empty() {
        println!(
            "  shared      {} (services other products use too: a project that uses one \
             needs its preset off)",
            shared.join(", ")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_switches_parse() {
        assert_eq!(parse_preset("claude-code=off"), Ok((Harness::ClaudeCode, false)));
        assert_eq!(parse_preset("opencode=on"), Ok((Harness::OpenCode, true)));
        assert!(parse_preset("claude-code").is_err());
        assert!(parse_preset("claude-code=maybe").is_err());
        assert!(parse_preset("vim=on").unwrap_err().contains("claude-code"));
    }

    #[test]
    fn switches_and_hosts_become_changes_in_order() {
        let host: BlockedHost = "a.example".parse().unwrap();
        let args = PresetArgs {
            presets: vec![(Harness::Codex, false)],
            block: vec![host.clone()],
            unblock: vec![host.clone()],
        };
        assert_eq!(
            args.changes(),
            [
                PresetChange::Set {
                    preset: Harness::Codex,
                    on: false
                },
                PresetChange::Block { host: host.clone() },
                PresetChange::Unblock { host },
            ]
        );
        assert!(PresetArgs::default().changes().is_empty());
    }
}
