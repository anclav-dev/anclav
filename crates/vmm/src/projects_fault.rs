//! A project sync's stop as the code the app words.

use anclav_domain::{Fault, SyncRefusal};
use anclav_sync::Stop;
use anclav_sync::retry::Refused;

/// A sync's stop as the code the app words.
pub(super) fn fault(stop: &Stop) -> Fault {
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
