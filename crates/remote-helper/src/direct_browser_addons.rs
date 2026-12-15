//! Chunked `.xpi` browser extension staging and installation for `DirectHost` VPS.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use anclav_domain::{AddonAnswer, AddonAsk, DataRefusal};

const ADDONS_DIR: &str = ".local/share/browser-addons";

struct AddonStaging {
    id: String,
    sha256: String,
    path: PathBuf,
    file: File,
}

#[derive(Default)]
pub(crate) struct DirectAddons {
    next_transfer: u64,
    staging: HashMap<u64, AddonStaging>,
}

impl DirectAddons {
    pub(crate) fn handle(&mut self, home: &Path, ask: AddonAsk) -> Result<AddonAnswer, DataRefusal> {
        let addons_root = home.join(ADDONS_DIR);
        match ask {
            AddonAsk::Begin { id, sha256, .. } => {
                fs::create_dir_all(&addons_root).map_err(|_| DataRefusal::Failed)?;
                self.next_transfer = self.next_transfer.saturating_add(1);
                let transfer = self.next_transfer;
                let path = addons_root.join(format!(".stage-{transfer}.xpi"));
                let file = File::create(&path).map_err(|_| DataRefusal::Failed)?;
                self.staging.insert(
                    transfer,
                    AddonStaging {
                        id: id.as_str().to_owned(),
                        sha256,
                        path,
                        file,
                    },
                );
                Ok(AddonAnswer::Transfer { transfer })
            }
            AddonAsk::Chunk { transfer, bytes } => {
                let st = self.staging.get_mut(&transfer).ok_or(DataRefusal::Failed)?;
                st.file.write_all(&bytes.0).map_err(|_| DataRefusal::Failed)?;
                Ok(AddonAnswer::Done)
            }
            AddonAsk::Cancel { transfer } => {
                if let Some(st) = self.staging.remove(&transfer) {
                    let _ = fs::remove_file(st.path);
                }
                Ok(AddonAnswer::Done)
            }
            AddonAsk::Finish { transfer } => {
                let Some(mut st) = self.staging.remove(&transfer) else {
                    return Err(DataRefusal::Failed);
                };
                let _ = st.file.flush();
                drop(st.file);
                if !verify_sha256(&st.path, &st.sha256) {
                    let _ = fs::remove_file(&st.path);
                    return Err(DataRefusal::Failed);
                }
                let dest = addons_root.join(&st.id);
                let _ = fs::remove_dir_all(&dest);
                fs::create_dir_all(&dest).map_err(|_| DataRefusal::Failed)?;
                let extracted = Command::new("unzip")
                    .args(["-qq", "-o"])
                    .arg(&st.path)
                    .arg("-d")
                    .arg(&dest)
                    .status()
                    .is_ok_and(|s| s.success());
                let _ = fs::remove_file(&st.path);
                if !extracted {
                    let _ = fs::remove_dir_all(&dest);
                    return Err(DataRefusal::Failed);
                }
                Ok(AddonAnswer::Done)
            }
            AddonAsk::Remove { id } => {
                let _ = fs::remove_dir_all(addons_root.join(id.as_str()));
                Ok(AddonAnswer::Done)
            }
        }
    }
}

fn verify_sha256(path: &Path, expected: &str) -> bool {
    Command::new("sh")
        .args([
            "-c",
            "s=$(sha256sum \"$1\" | cut -d' ' -f1) && [ \"$s\" = \"$2\" ]",
            "--",
        ])
        .arg(path)
        .arg(expected)
        .status()
        .is_ok_and(|s| s.success())
}
