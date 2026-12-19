//! `anclav files`: the machine's files as its user (ADR 0017), the same use
//! cases as the app's «Files» tab. Names from the machine are printed with
//! their hidden characters as `\u{…}`, so they cannot steer the terminal.

use std::path::{Path, PathBuf};

use crate::ctx::Runtime;
use anclav_app::{FileService, HostFiles, MachineRuntime};
use anclav_domain::{EntryKind, EntryName, GuestPath, ProfileId, ProjectName, shown};
use anclav_store_fs::{FsHostFiles, FsSettings};
use anyhow::{Context, Result};
use clap::Subcommand;

use crate::ctx::Ctx;

#[derive(Debug, Subcommand)]
pub enum FilesCmd {
    /// List a folder (the user's home without one).
    Ls { id: String, path: Option<String> },
    /// Copy a file of the machine (a folder: as a tar) to this computer.
    Get { id: String, path: String, to: PathBuf },
    /// Copy a file of this computer into a folder of the machine.
    Put {
        id: String,
        from: PathBuf,
        folder: String,
        /// Its name there (the file's own without it).
        #[arg(long)]
        name: Option<String>,
        /// Replace an entry of that name.
        #[arg(long)]
        overwrite: bool,
    },
    /// Make a folder.
    Mkdir { id: String, path: String },
    /// Give an entry another name in its folder.
    Mv { id: String, path: String, name: String },
    /// Remove a file, a link, or a folder with everything in it.
    Rm { id: String, path: String },
}

fn service(ctx: &Ctx) -> FileService<'_, Runtime, FsHostFiles> {
    FileService {
        runtime: &ctx.runtime,
        host: &FsHostFiles,
    }
}

fn guest_path(p: &str) -> Result<GuestPath> {
    GuestPath::try_from(p).with_context(|| format!("{:?}", shown(p)))
}

fn name(n: &str) -> Result<EntryName> {
    EntryName::try_from(n).with_context(|| format!("{:?}", shown(n)))
}

/// The profile's projects: their roots in the machine are never renamed or removed here.
fn bound(ctx: &Ctx, id: &ProfileId) -> Result<Vec<ProjectName>> {
    let profile = ctx.profile_service().get(id)?;
    Ok(profile.projects.into_iter().map(|p| p.name).collect())
}

fn put_file<R: MachineRuntime, H: HostFiles>(
    files: &FileService<'_, R, H>,
    settings: &FsSettings,
    id: &ProfileId,
    from: &Path,
    folder: GuestPath,
    given: Option<&str>,
    overwrite: bool,
) -> Result<Option<u64>> {
    let own = from.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let as_name = name(given.unwrap_or(own))?;
    // Unreadable settings never mean "keep the metadata" (W24-01).
    let strip = settings
        .load()
        .map_err(anyhow::Error::from_boxed)?
        .strip_upload_metadata;
    Ok(files.upload_with_strip(id, from, folder, as_name, overwrite, strip, &|_| true)?)
}

pub fn run(ctx: &Ctx, cmd: FilesCmd) -> Result<()> {
    let files = service(ctx);
    let id = |i: &str| -> Result<ProfileId> {
        let pid = ProfileId::try_from(i.to_owned()).context("profile id")?;
        ctx.prepare_secrets_for_profile_id(&pid);
        Ok(pid)
    };
    match cmd {
        FilesCmd::Ls { id: i, path } => {
            let i = id(&i)?;
            let path = match path {
                Some(p) => guest_path(&p)?,
                None => files.home(&i)?,
            };
            let listing = files.list(&i, path)?;
            for e in &listing.entries {
                let kind = match e.kind {
                    EntryKind::Folder => 'd',
                    EntryKind::File => 'f',
                    EntryKind::Other => '-',
                };
                let link = if e.link { "@" } else { " " };
                println!("{kind}{link} {:>12}  {}", e.size, shown(e.name.as_str()));
            }
            if listing.more > 0 {
                println!("… {} more", listing.more);
            }
            if listing.unnamed > 0 {
                println!("{} with names that are not text, not shown", listing.unnamed);
            }
        }
        FilesCmd::Get { id: i, path, to } => {
            let bytes = files.download(&id(&i)?, guest_path(&path)?, &to, &|_| true)?;
            println!("{} bytes", bytes.unwrap_or_default());
        }
        FilesCmd::Put {
            id: i,
            from,
            folder,
            name: given,
            overwrite,
        } => {
            let bytes = put_file(
                &files,
                &ctx.settings,
                &id(&i)?,
                &from,
                guest_path(&folder)?,
                given.as_deref(),
                overwrite,
            )?;
            println!("{} bytes", bytes.unwrap_or_default());
        }
        FilesCmd::Mkdir { id: i, path } => files.make_folder(&id(&i)?, guest_path(&path)?)?,
        FilesCmd::Mv { id: i, path, name: n } => {
            let i = id(&i)?;
            files.rename(&i, guest_path(&path)?, name(&n)?, &bound(ctx, &i)?)?;
        }
        FilesCmd::Rm { id: i, path } => {
            let i = id(&i)?;
            files.delete(&i, guest_path(&path)?, &bound(ctx, &i)?)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::time::Duration;

    use anclav_app::{
        AdapterError, BootPlan, BrowserRequest, IdlePolicy, MachinePhase, MachineReach, ProjectPlan,
        RuntimeStatus,
    };
    use anclav_domain::{
        DataAnswer, DataAsk, DataRefusal, Endpoint, EnvVar, FileAnswer, FileAsk, FileRefusal, GuestVersion,
        Install, ModelId, ModelsAsk, PlainName, SecretVar,
    };
    use anclav_store_fs::Layout;

    use super::*;

    type PortResult<T> = std::result::Result<T, AdapterError>;

    #[derive(Default)]
    struct UploadStub {
        uploads: RefCell<HashMap<u64, (String, Vec<u8>)>>,
        stored: RefCell<HashMap<String, Vec<u8>>>,
    }

    impl MachineRuntime for UploadStub {
        fn guest_protocol(&self) -> u32 {
            1
        }
        fn booted_kernel(&self, _: &ProfileId) -> PortResult<Option<PathBuf>> {
            Ok(None)
        }
        fn status(&self, _: &ProfileId) -> PortResult<RuntimeStatus> {
            Ok(RuntimeStatus::Running {
                phase: MachinePhase::Ready,
                applied_revision: Some(1),
                error: None,
                exit: None,
                identity: None,
                network: None,
                projects: Vec::new(),
                browser: None,
                install: None,
                outdated: false,
                memory_given_back: 0,
                reach: MachineReach::Local,
                ports: Vec::new(),
                idle: None,
                tool_asks_seq: 0,
                tool_runs_seq: 0,
            })
        }
        fn start(&self, _: &ProfileId, _: &BootPlan) -> PortResult<()> {
            unimplemented!()
        }
        fn wait_settled(&self, _: &ProfileId, _: Duration) -> PortResult<RuntimeStatus> {
            unimplemented!()
        }
        fn wait_stopped(&self, _: &ProfileId, _: Duration) -> PortResult<RuntimeStatus> {
            unimplemented!()
        }
        fn stop(&self, _: &ProfileId, _: Duration) -> PortResult<()> {
            unimplemented!()
        }
        fn ssh_socket(&self, _: &ProfileId) -> PathBuf {
            unimplemented!()
        }
        fn set_projects(&self, _: &ProfileId, _: &[ProjectPlan]) -> PortResult<()> {
            unimplemented!()
        }
        fn accept_file(&self, _: &ProfileId, _: &str, _: &str, _: &str) -> PortResult<()> {
            unimplemented!()
        }
        fn guest_version(&self, _: &ProfileId, _: &str, _: &str) -> PortResult<GuestVersion> {
            unimplemented!()
        }
        fn install(&self, _: &ProfileId, _: &[Install], _: &[EnvVar]) -> PortResult<u64> {
            unimplemented!()
        }
        fn uninstall(&self, _: &ProfileId, _: &[PlainName], _: &[EnvVar]) -> PortResult<()> {
            unimplemented!()
        }
        fn set_idle(&self, _: &ProfileId, _: IdlePolicy) -> PortResult<bool> {
            unimplemented!()
        }
        fn set_session_secrets(&self, _: &ProfileId, _: &[SecretVar]) -> PortResult<bool> {
            unimplemented!()
        }
        fn set_endpoints(&self, _: &ProfileId, _: &[Endpoint]) -> PortResult<bool> {
            unimplemented!()
        }
        fn list_models(&self, _: &ProfileId, _: &ModelsAsk) -> PortResult<Vec<ModelId>> {
            unimplemented!()
        }
        fn unsynced_projects(&self, _: &ProfileId) -> PortResult<Vec<String>> {
            unimplemented!()
        }
        fn browser(&self, _: &ProfileId, _: &BrowserRequest) -> PortResult<()> {
            unimplemented!()
        }
        fn browser_data(&self, _: &ProfileId, _: DataAsk) -> PortResult<Result<DataAnswer, DataRefusal>> {
            unimplemented!()
        }
        fn view_socket(&self, _: &ProfileId) -> PathBuf {
            unimplemented!()
        }
        fn remove(&self, _: &ProfileId) -> PortResult<()> {
            unimplemented!()
        }
        fn files(&self, _: &ProfileId, ask: FileAsk) -> PortResult<Result<FileAnswer, FileRefusal>> {
            Ok(match ask {
                FileAsk::Upload { folder, name, .. } => {
                    let mut open = self.uploads.borrow_mut();
                    let id = (open.len() as u64) + 1;
                    let target = format!("{}/{}", folder.as_str(), name.as_str());
                    open.insert(id, (target, Vec::new()));
                    Ok(FileAnswer::Opened {
                        transfer: id,
                        size: None,
                    })
                }
                FileAsk::Write { transfer, bytes } => {
                    if let Some((_, buf)) = self.uploads.borrow_mut().get_mut(&transfer) {
                        buf.extend_from_slice(&bytes.0);
                    }
                    Ok(FileAnswer::Done)
                }
                FileAsk::Finish { transfer } => {
                    if let Some((path, buf)) = self.uploads.borrow_mut().remove(&transfer) {
                        self.stored.borrow_mut().insert(path, buf);
                    }
                    Ok(FileAnswer::Done)
                }
                FileAsk::Cancel { transfer } => {
                    self.uploads.borrow_mut().remove(&transfer);
                    Ok(FileAnswer::Done)
                }
                _ => Err(FileRefusal::Failed),
            })
        }
    }

    #[test]
    fn cli_files_put_honors_strip_upload_metadata_setting() {
        let dir = tempfile::tempdir().unwrap();
        let settings = FsSettings::new(Layout::new(dir.path()));
        let photo = dir.path().join("photo.jpg");
        let mut jpg = vec![0xFF, 0xD8];
        let exif = b"Exif\0\0Secret-Host-GPS";
        let exif_len = u16::try_from(exif.len() + 2).unwrap();
        jpg.extend_from_slice(&[0xFF, 0xE1]);
        jpg.extend_from_slice(&exif_len.to_be_bytes());
        jpg.extend_from_slice(exif);
        jpg.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x04, 0x01, 0x00, 0xAB, 0xCD, 0xFF, 0xD9]);
        std::fs::write(&photo, &jpg).unwrap();

        let runtime = UploadStub::default();
        let files = FileService {
            runtime: &runtime,
            host: &FsHostFiles,
        };
        let pid = ProfileId::try_from("p1".to_owned()).unwrap();

        // Default setting (strip_upload_metadata = false): preserves original bytes.
        put_file(
            &files,
            &settings,
            &pid,
            &photo,
            guest_path("/home/dev").unwrap(),
            Some("raw.jpg"),
            false,
        )
        .unwrap();
        assert_eq!(runtime.stored.borrow()["/home/dev/raw.jpg"], jpg);

        // Enabled setting (strip_upload_metadata = true): scrubs EXIF in memory.
        settings.update(|s| s.strip_upload_metadata = true).unwrap();
        put_file(
            &files,
            &settings,
            &pid,
            &photo,
            guest_path("/home/dev").unwrap(),
            Some("clean.jpg"),
            false,
        )
        .unwrap();
        let clean = &runtime.stored.borrow()["/home/dev/clean.jpg"];
        assert!(
            !clean.windows(exif.len()).any(|w| w == exif),
            "CLI upload must strip EXIF when settings.strip_upload_metadata is enabled"
        );
        assert_eq!(std::fs::read(&photo).unwrap(), jpg, "host file untouched");
    }
}
