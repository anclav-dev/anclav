//! `anclav events <profile> [--limit N]`: reads the profile's machine lifecycle
//! and security events (ADR 0026) newest-first.

use anclav_domain::{EventKind, MachineEvent, ProfileId, redact};
use anyhow::Result;
use clap::Args;

use crate::ctx::Ctx;

/// Default number of recent events printed when `--limit` is omitted.
const DEFAULT_LIMIT: usize = 30;
const SECS_PER_DAY: i64 = 86_400;
const SECS_PER_HOUR: i64 = 3_600;
const SECS_PER_MIN: i64 = 60;

#[derive(Args, Debug)]
pub struct EventsArgs {
    /// Profile id.
    pub id: String,
    /// Maximum number of recent events to show.
    #[arg(long, default_value_t = DEFAULT_LIMIT)]
    pub limit: usize,
}

pub fn run(ctx: &Ctx, args: &EventsArgs) -> Result<()> {
    let pid = ProfileId::try_from(args.id.as_str())?;
    let _ = ctx.profile_service().get(&pid)?;
    let events = ctx.events.list(&pid, args.limit)?;
    if events.is_empty() {
        println!("no events");
        return Ok(());
    }
    for event in &events {
        println!("{}", format_event(event));
    }
    Ok(())
}

pub(crate) fn format_event(event: &MachineEvent) -> String {
    let ts = format_utc_timestamp(event.at);
    let kind = kind_str(event.kind);
    let mut summary = Vec::new();
    for (k, v) in &event.facts {
        summary.push(format!("{}={}", sanitize(k), sanitize(v)));
    }
    if event.count > 1 {
        summary.push(format!("x{}", event.count));
    }
    if let Some(detail) = event.detail.as_deref().map(sanitize).filter(|s| !s.is_empty()) {
        summary.push(detail);
    }
    if summary.is_empty() {
        format!("{ts}  {kind}")
    } else {
        format!("{ts}  {kind:<18} {}", summary.join(" "))
    }
}

pub(crate) const fn kind_str(kind: EventKind) -> &'static str {
    match kind {
        EventKind::Started => "started",
        EventKind::Stopped => "stopped",
        EventKind::Restarted => "restarted",
        EventKind::StartFailed => "start_failed",
        EventKind::Failed => "failed",
        EventKind::ImageOlder => "image_older",
        EventKind::ImageUpdated => "image_updated",
        EventKind::ExitChanged => "exit_changed",
        EventKind::ExitDown => "exit_down",
        EventKind::ExitBack => "exit_back",
        EventKind::ReachChanged => "reach_changed",
        EventKind::BrowserInstalled => "browser_installed",
        EventKind::BrowserRemoved => "browser_removed",
        EventKind::BrowserOpened => "browser_opened",
        EventKind::BrowserFailed => "browser_failed",
        EventKind::HarnessInstalled => "harness_installed",
        EventKind::HarnessUpdated => "harness_updated",
        EventKind::HarnessRemoved => "harness_removed",
        EventKind::HarnessFailed => "harness_failed",
        EventKind::SignedIn => "signed_in",
        EventKind::SignedOut => "signed_out",
        EventKind::SyncConflict => "sync_conflict",
        EventKind::ReviewWaiting => "review_waiting",
        EventKind::MemoryReturned => "memory_returned",
        EventKind::PrivacyChecked => "privacy_checked",
        EventKind::HostBuildChanged => "host_build_changed",
        EventKind::ProfileExported => "profile_exported",
        EventKind::ProfileImported => "profile_imported",
    }
}

/// Formats Unix epoch seconds as `YYYY-MM-DD HH:MM:SSZ` (UTC) using Howard
/// Hinnant's civil-from-days algorithm without external date-time crates.
pub(crate) fn format_utc_timestamp(epoch_secs: u64) -> String {
    let secs = i64::try_from(epoch_secs).unwrap_or(i64::MAX);
    let days = secs.div_euclid(SECS_PER_DAY);
    let tod = secs.rem_euclid(SECS_PER_DAY);
    let hour = tod / SECS_PER_HOUR;
    let minute = (tod % SECS_PER_HOUR) / SECS_PER_MIN;
    let second = tod % SECS_PER_MIN;

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);

    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}Z")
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
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn utc_timestamp_formats_known_dates() {
        assert_eq!(format_utc_timestamp(0), "1970-01-01 00:00:00Z");
        assert_eq!(format_utc_timestamp(1_709_164_800), "2024-02-29 00:00:00Z");
        assert_eq!(format_utc_timestamp(1_700_000_000), "2023-11-14 22:13:20Z");
    }

    #[test]
    fn events_record_list_respects_limit_and_sanitizes_control_chars() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_tests(dir.path());
        let p = ctx
            .profile_service()
            .create("EventBox", &mut StdRng::seed_from_u64(41))
            .unwrap();

        ctx.events
            .record(&p.id, MachineEvent::new(EventKind::Started).fact("by", "you"))
            .unwrap();
        ctx.events
            .record(
                &p.id,
                MachineEvent::new(EventKind::ExitChanged)
                    .fact("exit", "socks5")
                    .detail("switched\nwith\x1b[31m ansi"),
            )
            .unwrap();
        ctx.events
            .record(&p.id, MachineEvent::new(EventKind::MemoryReturned))
            .unwrap();
        ctx.events
            .record(&p.id, MachineEvent::new(EventKind::MemoryReturned))
            .unwrap();

        let limited = ctx.events.list(&p.id, 2).unwrap();
        assert_eq!(limited.len(), 2);
        assert_eq!(limited[0].kind, EventKind::MemoryReturned);
        assert_eq!(limited[0].count, 2);
        let row0 = format_event(&limited[0]);
        assert!(row0.contains("memory_returned") && row0.contains("x2"), "{row0}");

        let row1 = format_event(&limited[1]);
        assert!(
            row1.contains("exit_changed") && row1.contains("exit=socks5"),
            "{row1}"
        );
        assert!(!row1.chars().any(char::is_control), "{row1}");

        // Defense-in-depth redaction even on a raw deserialized MachineEvent.
        let hb_row = format_event(
            &MachineEvent::new(EventKind::HostBuildChanged)
                .fact("mode", "full")
                .fact("later", "yes"),
        );
        assert!(
            hb_row.contains("host_build_changed") && hb_row.contains("mode=full"),
            "{hb_row}"
        );
        let mut raw = MachineEvent::new(EventKind::Failed);
        raw.detail = Some("failed via socks5://alice:top-secret-pw@10.0.0.1:1080".into());
        let raw_row = format_event(&raw);
        assert!(!raw_row.contains("top-secret-pw"), "{raw_row}");
    }
}
