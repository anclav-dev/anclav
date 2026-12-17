//! Disks in memory: a profile's, named by its id, and the person's fonts.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anclav_domain::{FontSystem, ProfileId};

use super::DiskUuid;
use crate::ports::{BaseImage, FontDisk, MachineDisks, PortResult};

#[derive(Debug, Default)]
pub struct FakeDisks {
    pub uuid: DiskUuid,
    /// The font files a folder holds, as (name, the families each holds).
    pub font_files: RefCell<Vec<(String, Vec<String>)>>,
    /// The font disks made, by system.
    pub font_disks: RefCell<Vec<(FontSystem, FontDisk)>>,
    /// Simulated unencrypted `disk.raw` bytes keyed by profile id.
    pub raw_disks: RefCell<HashMap<ProfileId, Vec<u8>>>,
    /// Simulated copied encrypted `data.img` bytes keyed by `(mount_dir, id)`.
    pub encrypted_disks: RefCell<HashMap<PathBuf, Vec<u8>>>,
    /// When set, `copy_to_encrypted_dir` fails with this message.
    pub fail_copy: RefCell<Option<String>>,
    /// When set, `remove_unencrypted_disk` fails with this message.
    pub fail_remove_unencrypted: RefCell<Option<String>>,
    /// When set, a disk copy (clone) dies midway: its process ends there.
    pub die_copying: RefCell<bool>,
}

impl MachineDisks for FakeDisks {
    fn ensure(&self, id: &ProfileId, _: &BaseImage, _: u32) -> PortResult<PathBuf> {
        Ok(PathBuf::from(format!("/disks/{id}.raw")))
    }
    fn ensure_in(&self, mount_dir: &Path, _: &BaseImage, _: u32) -> PortResult<PathBuf> {
        Ok(mount_dir.join("data.img"))
    }
    fn copy_to_encrypted_dir(&self, id: &ProfileId, mount_dir: &Path) -> PortResult<bool> {
        if let Some(msg) = self.fail_copy.borrow().clone() {
            return Err(msg.into());
        }
        let Some(bytes) = self.raw_disks.borrow().get(id).cloned() else {
            return Ok(false);
        };
        self.encrypted_disks
            .borrow_mut()
            .insert(mount_dir.join("data.img"), bytes);
        Ok(true)
    }
    fn remove_unencrypted_disk(&self, id: &ProfileId) -> PortResult<()> {
        if let Some(msg) = self.fail_remove_unencrypted.borrow().clone() {
            return Err(msg.into());
        }
        self.raw_disks.borrow_mut().remove(id);
        Ok(())
    }
    fn clone_disk(&self, src: &ProfileId, dst: &ProfileId) -> PortResult<bool> {
        assert!(!*self.die_copying.borrow(), "the process died copying the disk");
        if let Some(msg) = self.fail_copy.borrow().clone() {
            return Err(msg.into());
        }
        let Some(bytes) = self.raw_disks.borrow().get(src).cloned() else {
            return Ok(false);
        };
        self.raw_disks.borrow_mut().insert(dst.clone(), bytes);
        Ok(true)
    }
    fn copy_encrypted_disk(
        &self,
        src_mount_dir: &Path,
        _dst_id: &ProfileId,
        dst_mount_dir: &Path,
    ) -> PortResult<bool> {
        if let Some(msg) = self.fail_copy.borrow().clone() {
            return Err(msg.into());
        }
        let Some(bytes) = self
            .encrypted_disks
            .borrow()
            .get(&src_mount_dir.join("data.img"))
            .cloned()
        else {
            return Ok(false);
        };
        self.encrypted_disks
            .borrow_mut()
            .insert(dst_mount_dir.join("data.img"), bytes);
        Ok(true)
    }
    fn root_fs_uuid(&self, _: &ProfileId) -> PortResult<Option<String>> {
        Ok(self.uuid.borrow().clone())
    }
    fn root_fs_uuid_at(&self, _: &Path) -> PortResult<Option<String>> {
        Ok(self.uuid.borrow().clone())
    }
    fn used_bytes(&self, _: &ProfileId) -> PortResult<Option<u64>> {
        Ok(None)
    }
    fn delete(&self, id: &ProfileId) -> PortResult<()> {
        self.raw_disks.borrow_mut().remove(id);
        Ok(())
    }
    fn fonts(&self, system: FontSystem) -> PortResult<Option<FontDisk>> {
        Ok(self
            .font_disks
            .borrow()
            .iter()
            .find(|(s, _)| *s == system)
            .map(|(_, d)| d.clone()))
    }
    fn take_fonts(
        &self,
        system: FontSystem,
        _: &[PathBuf],
        keep: &dyn Fn(&str) -> bool,
    ) -> PortResult<Option<FontDisk>> {
        let families: Vec<String> = self
            .font_files
            .borrow()
            .iter()
            .flat_map(|(_, f)| f.iter().filter(|f| keep(f)).cloned())
            .collect();
        if families.is_empty() {
            return Ok(None);
        }
        let disk = FontDisk {
            path: PathBuf::from(format!("/fonts/{}.iso", system.name())),
            families,
        };
        let mut disks = self.font_disks.borrow_mut();
        disks.retain(|(s, _)| *s != system);
        disks.push((system, disk.clone()));
        Ok(Some(disk))
    }
}
