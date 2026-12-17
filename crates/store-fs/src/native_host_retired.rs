//! Firefox add-on ids the native host no longer lets in. Up to 0.3.7 every
//! install let in the fixed id the extension shipped with, which anyone could
//! claim on addons.mozilla.org; an install made then keeps it in its manifest.
//! Such a manifest is never shown as healthy, and the app's start rewrites one
//! of its own to this data directory's id ([`firefox_addon_id`]).

use std::path::Path;

use serde_json::Value;

use super::status::{manifest_points_to, read_regular_manifest};
use super::{
    BrowserKind, MANIFEST_FILE, NativeHostError, TARGETS, WRAPPER_FILE, atomic_write, firefox_addon_id,
};
use crate::json::PRIVATE_FILE;

/// Ids a manifest must not let in any more.
pub const RETIRED_FIREFOX_IDS: [&str; 1] = ["transfer@anclav.dev"];

const ALLOWED_KEY: &str = "allowed_extensions";

/// Whether the Firefox manifest `manifest` lets in a retired id.
pub(super) fn allows_retired(manifest: &Value) -> bool {
    manifest
        .get(ALLOWED_KEY)
        .and_then(Value::as_array)
        .is_some_and(|ids| ids.iter().filter_map(Value::as_str).any(is_retired))
}

pub(super) fn is_retired(id: &str) -> bool {
    RETIRED_FIREFOX_IDS.contains(&id)
}

/// Rewrites each Firefox manifest under `user_home` that runs this data
/// directory's wrapper and lets in a retired id: the retired ids go, this data
/// directory's own id comes in, the rest stays. Another data directory's
/// manifest is left alone. `true` when one was rewritten.
pub fn retire_firefox_ids(user_home: &Path, data_dir: &Path) -> Result<bool, NativeHostError> {
    let wrapper = data_dir.join(WRAPPER_FILE);
    let canon = wrapper.canonicalize().ok();
    let mut rewrote = false;
    for target in TARGETS.iter().filter(|t| t.kind == BrowserKind::Firefox) {
        let path = user_home.join(target.rel_dir).join(MANIFEST_FILE);
        let Some(mut manifest) = read_regular_manifest(&path) else {
            continue;
        };
        if !allows_retired(&manifest) || !manifest_points_to(&manifest, &wrapper, canon.as_deref()) {
            continue;
        }
        let own = firefox_addon_id(data_dir)?;
        let mut ids: Vec<Value> = manifest
            .get(ALLOWED_KEY)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|v| v.as_str().is_some_and(|id| !is_retired(id) && id != own))
            .cloned()
            .collect();
        ids.push(Value::String(own));
        if let Some(fields) = manifest.as_object_mut() {
            fields.insert(ALLOWED_KEY.into(), Value::Array(ids));
        }
        let mut text = serde_json::to_string_pretty(&manifest)
            .map_err(|e| NativeHostError::Io(std::io::Error::other(e)))?;
        text.push('\n');
        atomic_write(&path, text.as_bytes(), PRIVATE_FILE)?;
        rewrote = true;
    }
    Ok(rewrote)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::native_host::{install_in, status_in};

    const OLD: &str = "transfer@anclav.dev";

    /// A home and data directory with the helper installed as 0.3.7 left it:
    /// Firefox lets in the fixed id. Returns the Firefox manifest's path.
    fn installed_by_0_3_7(home: &Path, data: &Path) -> std::path::PathBuf {
        fs::create_dir_all(home).unwrap();
        let exe = home.join("anclav");
        fs::write(&exe, "#!/bin/sh\n").unwrap();
        let report = install_in(home, data, &exe, None, Some(OLD)).unwrap();
        report.manifests.into_iter().next().unwrap()
    }

    fn firefox_status(home: &Path, data: &Path) -> (bool, Option<String>) {
        let s = status_in(home, data)
            .into_iter()
            .find(|s| s.kind == BrowserKind::Firefox)
            .unwrap();
        assert!(s.installed);
        (s.valid_wrapper, s.allowed_id)
    }

    #[test]
    fn an_old_manifest_is_not_healthy_until_rewritten_to_this_directorys_id() {
        let tmp = tempfile::tempdir().unwrap();
        let (home, data) = (tmp.path().join("home"), tmp.path().join("data"));
        let path = installed_by_0_3_7(&home, &data);
        assert_eq!(firefox_status(&home, &data), (false, Some(OLD.to_owned())));

        assert!(retire_firefox_ids(&home, &data).unwrap());
        let own = firefox_addon_id(&data).unwrap();
        assert_eq!(firefox_status(&home, &data), (true, Some(own.clone())));
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v[ALLOWED_KEY], serde_json::json!([own]));
        assert_eq!(v["type"], "stdio");
        assert!(!retire_firefox_ids(&home, &data).unwrap(), "nothing left to do");
    }

    #[test]
    fn installing_again_lets_in_only_the_id_asked_for_and_anclavs_own() {
        let tmp = tempfile::tempdir().unwrap();
        let (home, data) = (tmp.path().join("home"), tmp.path().join("data"));
        let firefox = installed_by_0_3_7(&home, &data);
        let exe = home.join("anclav");
        let typed = "abcdefghijklmnopabcdefghijklmnop";
        let default = crate::native_host::DEFAULT_CHROME_ID;
        let own = firefox_addon_id(&data).unwrap();
        let read = |p: &Path| serde_json::from_str::<Value>(&fs::read_to_string(p).unwrap()).unwrap();
        let origin = |id: &str| format!("chrome-extension://{id}/");

        let report = install_in(&home, &data, &exe, Some(typed), Some("mine@example.org")).unwrap();
        let chrome = report.manifests.iter().find(|p| p != &&firefox).unwrap().clone();
        assert_eq!(
            read(&firefox)[ALLOWED_KEY],
            serde_json::json!(["mine@example.org", own])
        );
        assert_eq!(
            read(&chrome)["allowed_origins"],
            serde_json::json!([origin(typed), origin(default)]),
            "a custom id and the copy's own, the retired one gone"
        );
        let shown = status_in(&home, &data)
            .into_iter()
            .find(|s| s.manifest_path == chrome)
            .unwrap();
        assert_eq!(
            shown.allowed_ids,
            [typed, default],
            "Settings lists every id let in"
        );

        // Applying the default again drops the custom id: nothing earlier stays let in.
        install_in(&home, &data, &exe, Some(default), None).unwrap();
        assert_eq!(read(&firefox)[ALLOWED_KEY], serde_json::json!([own]));
        assert_eq!(
            read(&chrome)["allowed_origins"],
            serde_json::json!([origin(default)])
        );
        assert_eq!(firefox_status(&home, &data), (true, Some(own)));
    }

    #[test]
    fn another_data_directorys_manifest_is_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let (home, data) = (tmp.path().join("home"), tmp.path().join("data"));
        let path = installed_by_0_3_7(&home, &data);
        let before = fs::read(&path).unwrap();
        assert!(!retire_firefox_ids(&home, &tmp.path().join("other")).unwrap());
        assert_eq!(fs::read(&path).unwrap(), before);
    }
}
