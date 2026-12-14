//! `profile.json` as earlier versions wrote it too: before the machine's cores,
//! memory and disk had a place of their own (`resources`), they sat in the
//! device among its made-up values. Read in either shape; written in the new
//! one at the next change.

use std::io;
use std::path::Path;

use anclav_domain::Profile;
use serde_json::{Map, Value};

use crate::json;

/// The sizes an older file keeps in its device.
const SIZES: [&str; 3] = ["cores", "memory_mib", "disk_gib"];

/// `None` when the file does not exist.
pub fn read(path: &Path) -> io::Result<Option<Profile>> {
    let Some(mut value) = json::read::<Value>(path)? else {
        return Ok(None);
    };
    lift_sizes(&mut value);
    Ok(Some(serde_json::from_value(value)?))
}

/// Moves the device's sizes into `resources` when the file has none.
fn lift_sizes(profile: &mut Value) {
    let Some(fields) = profile.as_object_mut() else {
        return;
    };
    if fields.contains_key("resources") {
        return;
    }
    let Some(device) = fields.get_mut("device").and_then(Value::as_object_mut) else {
        return;
    };
    let sizes: Map<String, Value> = SIZES
        .iter()
        .filter_map(|k| device.remove(*k).map(|v| ((*k).to_owned(), v)))
        .collect();
    fields.insert("resources".into(), Value::Object(sizes));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::tests::profile;
    use anclav_domain::Resources;

    #[test]
    fn a_profile_from_before_resources_keeps_its_sizes() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = profile("p1");
        p.resources = Resources {
            cores: 3,
            memory_mib: 2048,
            disk_mib: 96 * 1024,
        };
        let mut old = serde_json::to_value(&p).unwrap();
        let mut sizes = old.as_object_mut().unwrap().remove("resources").unwrap();
        // That old, the disk was kept in GiB.
        let sizes = sizes.as_object_mut().unwrap();
        let mib = sizes.remove("disk_mib").unwrap().as_u64().unwrap();
        sizes.insert("disk_gib".into(), (mib / 1024).into());
        old["device"].as_object_mut().unwrap().extend(sizes.clone());
        let path = dir.path().join("profile.json");
        std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
        assert_eq!(read(&path).unwrap(), Some(p.clone()));
        json::write(&path, &p).unwrap();
        assert_eq!(read(&path).unwrap(), Some(p));
        assert_eq!(read(&dir.path().join("none.json")).unwrap(), None);
    }

    #[test]
    fn a_profile_with_its_disk_in_gib_reads_it_in_mib_and_is_written_so() {
        let dir = tempfile::tempdir().unwrap();
        let p = profile("p1");
        let mut old = serde_json::to_value(&p).unwrap();
        let sizes = old["resources"].as_object_mut().unwrap();
        sizes.remove("disk_mib");
        sizes.insert("disk_gib".into(), 70.into());
        let path = dir.path().join("profile.json");
        std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
        let read_back = read(&path).unwrap().unwrap();
        assert_eq!(read_back.resources.disk_mib, 70 * 1024);
        json::write(&path, &read_back).unwrap();
        let written: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(written["resources"]["disk_mib"], 70 * 1024);
        assert!(written["resources"].get("disk_gib").is_none());
    }
}
