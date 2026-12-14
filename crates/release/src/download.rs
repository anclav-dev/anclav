//! A release's files into a folder `anclav image-import` takes. Each file
//! arrives as `<file>.part` and goes on from where it stopped (HTTP Range) on
//! the next try; once whole it is checked against the signed size and SHA-256
//! and only then unpacked to its name, so a file under its own name is always
//! a checked one. A damaged file's part is deleted. Before the first byte the
//! disk is asked for room for what is left to fetch and unpack.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anclav_app::{ImageProgress as Progress, ImageStep as Step};

use crate::error::ReleaseError;
use crate::fetch::{Releases, not_redirected};
use crate::manifest::{Artifact, Packing, Release, sha256_of_file};
use crate::unpack;

/// What one read from the network takes at most.
const CHUNK: usize = 256 * 1024;
const PART_SUFFIX: &str = ".part";
/// Room kept free beyond what the release itself takes: the files are
/// imported next, and the machines and the system need space of their own.
const FREE_SPACE_MARGIN: u64 = 1 << 30;

impl Releases {
    /// Fetches what of `release` is not in `root/<image>` yet and returns that
    /// folder, complete and checked. Folders of other releases in `root` (an
    /// older try) are removed first. `cancel` stops it between two reads; what
    /// arrived stays for the next try.
    pub fn download(
        &self,
        release: &Release,
        root: &Path,
        progress: &mut dyn FnMut(Progress),
        cancel: &AtomicBool,
    ) -> Result<PathBuf, ReleaseError> {
        if !anclav_domain::is_image_id(&release.image) {
            return Err(ReleaseError::Malformed(format!("image {:?}", release.image)));
        }
        remove_others(root, &release.image)?;
        let dir = root.join(&release.image);
        fs::create_dir_all(&dir)?;
        self.enough_space(release, &dir)?;
        let total = release.bytes();
        let mut done: u64 = 0;
        for a in &release.artifacts {
            if dir.join(&a.name).is_file() {
                done = done.saturating_add(a.bytes);
                continue;
            }
            let part = dir.join(format!("{}{PART_SUFFIX}", a.file()));
            let mut tally = Tally {
                before: done,
                total,
                progress: &mut *progress,
                cancel,
            };
            self.fetch(&release.image, a, &part, &mut tally)?;
            progress(Progress {
                step: Step::Check,
                done: done.saturating_add(a.bytes),
                total,
            });
            check(a, &part)?;
            unpack::into_place(a, &part, &dir.join(&a.name))?;
            done = done.saturating_add(a.bytes);
        }
        Ok(dir)
    }

    /// Fails unless the volume of `dir` has room for what is left of
    /// `release`: the bytes still to fetch, each packed file's unpacked size
    /// (it sits beside its packed part while unpacking) and a margin. A volume
    /// that cannot be asked is taken to have it.
    fn enough_space(&self, release: &Release, dir: &Path) -> Result<(), ReleaseError> {
        let Some(free) = (self.free_space)(dir) else {
            return Ok(());
        };
        let mut need = FREE_SPACE_MARGIN;
        for a in release.artifacts.iter().filter(|a| !dir.join(&a.name).is_file()) {
            let have = fs::metadata(dir.join(format!("{}{PART_SUFFIX}", a.file()))).map_or(0, |m| m.len());
            need = need.saturating_add(a.bytes.saturating_sub(have));
            if a.packing == Packing::Zstd {
                need = need.saturating_add(a.unpacked_bytes());
            }
        }
        if free < need {
            return Err(ReleaseError::NoSpace { need, free });
        }
        Ok(())
    }

    /// The artifact's bytes into `part`, going on from what is there.
    fn fetch(
        &self,
        image: &str,
        a: &Artifact,
        part: &Path,
        tally: &mut Tally<'_>,
    ) -> Result<(), ReleaseError> {
        let mut have = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
        if have > a.bytes {
            fs::remove_file(part)?;
            have = 0;
        }
        if have == a.bytes {
            return Ok(());
        }
        let url = self.url(&format!("{image}/{}", a.file()));
        let mut request = self.agent.get(&url);
        if have > 0 {
            request = request.header("Range", format!("bytes={have}-"));
        }
        let response = match request.call() {
            // The server holds a shorter file than the part (or none of that
            // range): what is there is no use, start the file again.
            Err(ureq::Error::StatusCode(416)) if have > 0 => {
                fs::remove_file(part)?;
                have = 0;
                self.agent.get(&url).call()?
            }
            r => r?,
        };
        let mut response = not_redirected(response)?;
        let resumed = response.status().as_u16() == 206
            && response
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .and_then(range_start)
                == Some(have);
        if !resumed {
            // A whole file (the server ignores ranges, or the range is not
            // the one asked): start again.
            have = 0;
        }
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(part)?;
        file.set_len(have)?;
        file.seek(SeekFrom::Start(have))?;
        let mut body = response.body_mut().as_reader();
        let mut buf = vec![0u8; CHUNK];
        loop {
            if tally.cancel.load(Ordering::Relaxed) {
                return Err(ReleaseError::Cancelled);
            }
            let n = body.read(&mut buf)?;
            if n == 0 {
                break;
            }
            have += n as u64;
            if have > a.bytes {
                drop(file);
                fs::remove_file(part)?;
                return Err(ReleaseError::Damaged(a.name.clone()));
            }
            file.write_all(&buf[..n])?;
            (tally.progress)(Progress {
                step: Step::Download,
                done: tally.before.saturating_add(have),
                total: tally.total,
            });
        }
        file.sync_all()?;
        if have < a.bytes {
            // The connection ended early: what came stays for the next try.
            return Err(ReleaseError::Network(format!("{} stopped arriving", a.name)));
        }
        Ok(())
    }
}

/// The whole release's progress as one file arrives.
struct Tally<'a> {
    /// What the files before this one brought.
    before: u64,
    total: u64,
    progress: &'a mut dyn FnMut(Progress),
    cancel: &'a AtomicBool,
}

/// `bytes 100-199/200` → 100.
fn range_start(value: &str) -> Option<u64> {
    value
        .strip_prefix("bytes ")?
        .split('-')
        .next()?
        .trim()
        .parse()
        .ok()
}

/// The part's size and checksum against the signed ones; a wrong part goes.
fn check(a: &Artifact, part: &Path) -> Result<(), ReleaseError> {
    let size = File::open(part)?.metadata()?.len();
    if size != a.bytes || sha256_of_file(part)? != a.sha256 {
        fs::remove_file(part)?;
        return Err(ReleaseError::Damaged(a.name.clone()));
    }
    Ok(())
}

fn remove_others(root: &Path, keep: &str) -> Result<(), ReleaseError> {
    let entries = match fs::read_dir(root) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    for entry in entries.flatten() {
        if entry.file_name() != keep {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                fs::remove_dir_all(path)?;
            } else {
                fs::remove_file(path)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "download_tests.rs"]
mod tests;
