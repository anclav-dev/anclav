//! A project sync's status formatting and stop fault mapping.

use anclav_domain::{Fault, SyncRefusal, SyncReport, ToReview};
use anclav_sync::retry::Refused;
use anclav_sync::{Status, Stop};
use anclav_vmm_protocol::ProjectStatus;

/// What the status shows of a project: the line `anclav project list` prints, and
/// its parts for the app.
pub(super) fn reported(name: &str, s: &Status) -> ProjectStatus {
    ProjectStatus {
        name: name.to_owned(),
        state: s.to_string(),
        report: Some(SyncReport {
            pending: s.pending,
            files: s.files,
            conflicts: s.conflicts.clone(),
            conflict_count: s.conflicts.len(),
            held_back: s.held.clone(),
            held_back_count: s.held.len(),
            guest_kept: s.guest_kept.clone(),
            guest_kept_count: s.guest_kept.len(),
            not_synced: s.skipped,
            external_links: s.external_links,
            put_back: s.put_back,
            review_count: s.review.len(),
            to_review: s
                .review
                .iter()
                .map(|r| ToReview {
                    path: r.path.clone(),
                    hash: r.hash.to_string(),
                })
                .collect(),
            mac_hooks: s.mac_hooks.clone(),
            error: s.error.as_ref().map(ToString::to_string),
            fault: s.error.as_ref().map(fault),
        }),
    }
}

/// A project whose sync does not run at all; `detail`: the log's English.
pub(super) fn failed(name: &str, fault: Fault, detail: &str) -> ProjectStatus {
    let mut status = reported(name, &Status::default());
    status.state = format!("error: {detail}");
    if let Some(r) = status.report.as_mut() {
        r.error = Some(detail.to_owned());
        r.fault = Some(fault);
    }
    status
}

/// Before the first cycle: no parts to show yet.
pub(super) fn starting(name: &str) -> ProjectStatus {
    ProjectStatus {
        name: name.to_owned(),
        state: "starting".into(),
        report: None,
    }
}

/// A sync's stop as the code the app words.
fn fault(stop: &Stop) -> Fault {
    match stop {
        Stop::TooLarge { limit_gib } => Fault::TooLarge {
            limit_gib: *limit_gib,
        },
        Stop::DiskNearlyFull => Fault::DiskNearlyFull,
        Stop::BothChanged { path } => Fault::BothChanged { path: path.clone() },
        Stop::Unreachable(_) => Fault::SyncUnreachable,
        Stop::Broke(_) => Fault::SyncBroke,
        Stop::FolderGone => Fault::ProjectFolderGone,
        Stop::FolderReplaced => Fault::ProjectFolderReplaced,
        Stop::ObjectsWaiting(o) => Fault::GitObjectsWaiting {
            path: o.path.clone(),
            on_machine: o.on_guest,
        },
        Stop::MassDeletion(m) => Fault::MassDeletion {
            files: u64::try_from(m.files).unwrap_or(u64::MAX),
            on_machine: m.on_guest,
        },
        Stop::Refused(t) => Fault::SyncRefused {
            path: t.path.clone(),
            why: match t.kind {
                Refused::DiskFull => SyncRefusal::DiskFull,
                Refused::NameTooLong => SyncRefusal::NameTooLong,
                Refused::NotWritable => SyncRefusal::NotWritable,
                Refused::RecoveryFull => SyncRefusal::RecoveryFull,
                Refused::TooLargeToKeep => SyncRefusal::TooLargeToKeep,
                Refused::Other => SyncRefusal::Other,
            },
            on_machine: t.on_guest,
        },
    }
}
