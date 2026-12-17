//! What a crash or a killed process left half done, put right at the app's
//! start and every hour (ADR 0036; the use case is `recover_interrupted`).

use crate::core::Core;

/// Puts right what a crash or a killed process left half done (ADR 0036):
/// with the prune, at the app's start and every hour.
pub fn recover_interrupted(core: &Core) {
    let recovered = core
        .profile_service()
        .recover_interrupted(&anclav_app::RecoverWith {
            runtime: &core.runtime,
            disks: &core.disks,
            keys: &core.keys,
            crypt: core.local_crypt.as_ref(),
            snapshots: &core.snapshots,
        });
    for failed in &recovered.failed {
        eprintln!("anclav: not put right after an interruption: {failed}");
    }
    if let Err(e) = core.bundles.remove_abandoned_staging() {
        eprintln!("anclav: an interrupted import's disk stays in the data folder: {e}");
    }
}
