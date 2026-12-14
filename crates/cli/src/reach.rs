//! `anclav reach <profile>`: checks whether a profile's exit lets its agents'
//! needed endpoints through (ADR 0022 & ADR 0029), never leaking credentials.

use anclav_domain::{ExitReach, HostOutcome, HostReach, NeededBy, ProfileId, redact};
use anyhow::Result;

use crate::ctx::Ctx;

pub fn run(ctx: &Ctx, id: &str) -> Result<()> {
    let pid = ProfileId::try_from(id)?;
    let report = ctx.check_reach(&pid)?;
    for line in format_report(&report) {
        println!("{line}");
    }
    if has_unreachable(&report) {
        anyhow::bail!("one or more required agent hosts could not be reached");
    }
    Ok(())
}

pub(crate) fn has_unreachable(report: &ExitReach) -> bool {
    matches!(
        report,
        ExitReach::Checked(hosts) if hosts.iter().any(|h| h.reached.outcome != HostOutcome::Open)
    )
}

#[cfg(test)]
pub(crate) fn check_with(
    ctx: &Ctx,
    id: &ProfileId,
    exits: &impl anclav_app::ExitReachability,
) -> Result<ExitReach> {
    let default_entry = ctx.settings.load().unwrap_or_default().default_entry;
    let ssh_sock = ctx.layout.run(id).join(anclav_vmm_protocol::ENTRY_SSH_SOCKET);
    let svc = anclav_app::ReachService {
        store: &ctx.profiles,
        vault: &*ctx.vault,
        exits,
        proxies: &ctx.proxies,
    };
    Ok(svc.check_with_entry(id, &default_entry, Some(&ssh_sock))?)
}

pub(crate) fn format_report(report: &ExitReach) -> Vec<String> {
    match report {
        ExitReach::NoExit => vec!["no exit configured: nothing leaves until an exit is set".to_owned()],
        ExitReach::Tunnel => {
            vec!["wireguard tunnel: carries packets directly (no per-host proxy filter)".to_owned()]
        }
        ExitReach::Tor => {
            vec!["tor network: traffic routes through Tor when the machine runs".to_owned()]
        }
        ExitReach::Elsewhere => {
            vec![
                "remote server profile: reachability is checked from the server, not this computer"
                    .to_owned(),
            ]
        }
        ExitReach::Checked(hosts) if hosts.is_empty() => {
            vec!["no agent hosts needed (install a harness or add an endpoint first)".to_owned()]
        }
        ExitReach::Checked(hosts) => hosts.iter().map(format_host).collect(),
    }
}

fn format_host(h: &HostReach) -> String {
    let endpoint = format!("{}:{}", h.needed.host, h.needed.port);
    let status = match h.reached.outcome {
        HostOutcome::Open => "ok",
        other => other.code(),
    };
    let mut notes = Vec::new();
    if let Some(why) = h.reached.why.as_deref().map(sanitize).filter(|s| !s.is_empty()) {
        notes.push(why);
    }
    if let Some(detail) = h
        .reached
        .detail
        .as_deref()
        .map(sanitize)
        .filter(|s| !s.is_empty())
        && notes.last().map(String::as_str) != Some(detail.as_str())
    {
        notes.push(detail);
    }
    let owners: Vec<String> = h
        .needed
        .by
        .iter()
        .map(|b| match b {
            NeededBy::Harness(harness) => harness.id().to_owned(),
            NeededBy::Endpoint(name) => name.as_str().to_owned(),
        })
        .collect();
    let by = if owners.is_empty() {
        String::new()
    } else {
        format!(" [{}]", owners.join(", "))
    };
    let reason = if notes.is_empty() {
        String::new()
    } else {
        format!("  {}", notes.join(": "))
    };
    format!("{endpoint:<32} {status:<12}{reason}{by}")
}

fn sanitize(text: &str) -> String {
    redact(text)
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}') {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use anclav_app::{AdapterError, BootEntry, ExitReachability, ProfileStore};
    use anclav_domain::{Exit, Harness, NeededHost, Reached};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    struct FakeExits(Vec<Reached>);

    impl ExitReachability for FakeExits {
        fn reach(
            &self,
            _entry: &BootEntry,
            _exit: &Exit,
            _hosts: &[(String, u16)],
        ) -> Result<Vec<Reached>, AdapterError> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn reach_formats_all_variants_and_redacts_secrets_and_control_chars() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_tests(dir.path());
        let p = ctx
            .profile_service()
            .create("ReachBox", &mut StdRng::seed_from_u64(31))
            .unwrap();

        // Default profile has no exit.
        let r = check_with(&ctx, &p.id, &FakeExits(Vec::new())).unwrap();
        assert_eq!(r, ExitReach::NoExit);
        assert!(format_report(&r)[0].contains("no exit"));

        // Set system exit and add a harness so needed_hosts is non-empty.
        ctx.profile_service().set_exit(&p.id, &Exit::System).unwrap();
        let mut stored = ctx.profiles.load(&p.id).unwrap().unwrap();
        stored.harnesses.insert(Harness::ClaudeCode, "1.0.0".into());
        ctx.profiles.save(&stored).unwrap();

        let needed = anclav_domain::needed_hosts(&stored);
        assert!(!needed.is_empty());
        let mut answers = vec![
            Reached {
                outcome: HostOutcome::Open,
                why: None,
                detail: None,
            };
            needed.len()
        ];
        if answers.len() > 1 {
            answers[1] = Reached {
                outcome: HostOutcome::Refused,
                why: None,
                detail: Some("denied for https://u:secret-pw-99@proxy.example\x1b[31m".into()),
            };
        }
        let checked = check_with(&ctx, &p.id, &FakeExits(answers)).unwrap();
        let lines = format_report(&checked);
        assert_eq!(lines.len(), needed.len());
        assert!(
            lines[0].contains("ok") && lines[0].contains("claude"),
            "{}",
            lines[0]
        );
        for line in &lines {
            assert!(!line.contains("secret-pw-99"), "{line}");
            assert!(!line.chars().any(char::is_control), "{line}");
        }

        // Direct formatting of Tunnel / Elsewhere / ExitDown.
        assert!(format_report(&ExitReach::Tunnel)[0].contains("wireguard"));
        let elsewhere = &format_report(&ExitReach::Elsewhere)[0];
        assert!(elsewhere.contains("server") && elsewhere.contains("this computer"));
        assert!(!elsewhere.contains("Mac"));
        assert!(!has_unreachable(&ExitReach::NoExit));
        assert!(!has_unreachable(&ExitReach::Elsewhere));
        assert_eq!(has_unreachable(&checked), needed.len() > 1);
        let down = format_host(&HostReach {
            needed: NeededHost {
                host: "api.openai.com".into(),
                port: 443,
                by: vec![NeededBy::Harness(Harness::Codex)],
            },
            reached: Reached {
                outcome: HostOutcome::ExitDown,
                why: Some("proxyUnreachable".into()),
                detail: Some("connection refused".into()),
            },
        });
        assert!(down.contains("api.openai.com:443") && down.contains("exitDown"));
        assert!(
            down.contains("proxyUnreachable") && down.contains("[codex]"),
            "{down}"
        );
    }
}
