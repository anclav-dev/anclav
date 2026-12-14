//! The profile's no-telemetry presets (ADR 0007): a switch per harness (in its
//! row of «Providers»), and the person's own blocked hosts (in «Network»). Changes go through the same use case as
//! `anclav set --preset/--block/--unblock` and apply on the next start.

use anclav_domain::{BlockedHost, Harness, PresetChange, PresetError, Presets};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::error::CommandResult;
use crate::off_main;
use crate::profiles::{changed, detail};
use crate::views::ProfileDetail;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetView {
    pub id: &'static str,
    pub title: &'static str,
    pub on: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyView {
    pub presets: Vec<PresetView>,
    /// The person's own list, in order.
    pub blocked: Vec<BlockedView>,
}

/// A host on the person's list: `name` as kept, which the page sends back to
/// unblock it; `shown` in its own script, for reading only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedView {
    pub name: String,
    pub shown: String,
}

pub fn view(p: &Presets) -> PrivacyView {
    PrivacyView {
        presets: Harness::with_presets()
            .map(|h| PresetView {
                id: h.id(),
                title: h.title(),
                on: p.is_on(h),
            })
            .collect(),
        blocked: p
            .custom()
            .map(|h| BlockedView {
                name: h.as_str().to_owned(),
                shown: h.unicode(),
            })
            .collect(),
    }
}

/// A change as the page sends it: what the person typed is checked here, so a
/// host that is not one is refused with its reason, not as a malformed call.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ChangeInput {
    Set { preset: String, on: bool },
    Block { host: String },
    Unblock { host: String },
}

fn change(input: ChangeInput) -> Result<PresetChange, PresetError> {
    Ok(match input {
        ChangeInput::Set { preset, on } => PresetChange::Set {
            preset: preset.parse()?,
            on,
        },
        ChangeInput::Block { host } => PresetChange::Block {
            host: host.trim().parse()?,
        },
        ChangeInput::Unblock { host } => PresetChange::Unblock {
            host: BlockedHost::listed(&host)?,
        },
    })
}

/// Applies the page's changes (a switch, a host added or removed) together.
#[tauri::command]
pub async fn change_presets(
    app: AppHandle,
    id: String,
    changes: Vec<ChangeInput>,
) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let changes = changes.into_iter().map(change).collect::<Result<Vec<_>, _>>()?;
        let profile = shared.core.profile(&id)?;
        let profile = shared
            .core
            .profile_service()
            .change_presets(&profile.id, &changes)?;
        changed(app, shared, &profile.id);
        detail(shared, &profile)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_is_a_row_and_only_own_hosts_are_listed() {
        let mut p = Presets::default();
        let changes = [
            PresetChange::Set {
                preset: Harness::Codex,
                on: false,
            },
            PresetChange::Block {
                host: "metrics.example.com".parse().unwrap(),
            },
            PresetChange::Block {
                host: "статистика.рф".parse().unwrap(),
            },
        ];
        for c in changes {
            p.apply(c).unwrap();
        }
        let v = view(&p);
        assert_eq!(v.presets.len(), Harness::with_presets().count());
        let codex = v.presets.iter().find(|r| r.id == "codex").unwrap();
        assert!(!codex.on);
        let rows: Vec<(&str, &str)> = v.blocked.iter().map(|b| (&*b.name, &*b.shown)).collect();
        assert_eq!(
            rows,
            [
                ("metrics.example.com", "metrics.example.com"),
                ("xn--80aaxak2bcfbc.xn--p1ai", "статистика.рф")
            ]
        );
        let json = serde_json::to_value(&v).unwrap();
        assert_eq!(json["presets"][0]["title"], "Claude Code");
    }

    #[test]
    fn a_row_comes_off_by_the_name_kept_even_one_that_no_longer_parses() {
        let typed = |json: &str| change(serde_json::from_str(json).unwrap());
        assert!(matches!(
            typed(r#"{"kind":"unblock","host":"xn--ab.com"}"#),
            Ok(PresetChange::Unblock { host }) if host.as_str() == "xn--ab.com"
        ));
        assert_eq!(
            typed(r#"{"kind":"block","host":"xn--ab.com"}"#),
            Err(PresetError::BadHost)
        );
    }

    #[test]
    fn a_host_that_is_not_one_is_refused_with_its_reason() {
        let typed = |json: &str| change(serde_json::from_str(json).unwrap());
        assert!(matches!(
            typed(r#"{"kind":"block","host":" metrics.example.com "}"#),
            Ok(PresetChange::Block { .. })
        ));
        let refused = typed(r#"{"kind":"block","host":"not a host"}"#).unwrap_err();
        assert_eq!(refused, PresetError::BadHost);
        let error = crate::error::CommandError::from(refused);
        assert_eq!(error.code, crate::error::Code::BlockedHost);
    }
}
