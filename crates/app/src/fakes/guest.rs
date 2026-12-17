//! The guest's side of work the host asks for: the browser's data, the files;
//! and this computer's files a transfer reads and writes.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use anclav_domain::{
    AddonAnswer, AddonAsk, Bytes, ClearKind, DataAnswer, DataAsk, DataRefusal, Entry, EntryKind, FileAnswer,
    FileAsk, FileRefusal, GuestPath, Listing,
};

use super::FakeRuntime;
use crate::ports::{HostFile, HostFiles, PortResult};

pub(super) fn browser_data(runtime: &FakeRuntime, ask: DataAsk) -> Result<DataAnswer, DataRefusal> {
    if !matches!(ask, DataAsk::ExportCookies)
        && matches!(
            *runtime.browser_status.borrow(),
            Some(crate::browser::BrowserStatus::Running { .. })
        )
    {
        return Err(DataRefusal::BrowserRunning);
    }
    let mut jar = runtime.cookies.borrow_mut();
    Ok(match ask {
        DataAsk::ExportCookies => DataAnswer::Cookies { cookies: jar.clone() },
        DataAsk::ImportCookies { cookies } => {
            let count = u32::try_from(cookies.len()).unwrap_or(u32::MAX);
            jar.extend(cookies);
            DataAnswer::Imported { count }
        }
        DataAsk::Clear { kinds } => {
            if kinds.contains(&ClearKind::Cookies) {
                jar.clear();
            }
            DataAnswer::Cleared
        }
    })
}

pub(super) fn browser_addon(runtime: &FakeRuntime, ask: AddonAsk) -> Result<AddonAnswer, DataRefusal> {
    if matches!(
        *runtime.browser_status.borrow(),
        Some(crate::browser::BrowserStatus::Running { .. })
    ) {
        return Err(DataRefusal::BrowserRunning);
    }
    let mut addons = runtime.addons.borrow_mut();
    Ok(match ask {
        AddonAsk::Begin { id, .. } => {
            addons.insert(id.as_str().to_owned(), Vec::new());
            AddonAnswer::Transfer { transfer: 1 }
        }
        AddonAsk::Chunk { bytes, .. } => {
            if let Some((_, buf)) = addons.iter_mut().next_back() {
                buf.extend_from_slice(&bytes.0);
            }
            AddonAnswer::Done
        }
        AddonAsk::Finish { .. } | AddonAsk::Cancel { .. } => AddonAnswer::Done,
        AddonAsk::Remove { id } => {
            addons.remove(id.as_str());
            AddonAnswer::Done
        }
    })
}

#[derive(Debug)]
enum Transfer {
    Down { bytes: Vec<u8>, at: usize },
    Up { path: String, bytes: Vec<u8> },
}

/// The machine's files: regular files by path, folders, open transfers.
#[derive(Debug, Default)]
pub struct FakeFiles {
    pub files: BTreeMap<String, Vec<u8>>,
    pub folders: BTreeSet<String>,
    /// Of `folders`, the ones that are links.
    pub links: BTreeSet<String>,
    transfers: HashMap<u64, Transfer>,
    next: u64,
    /// Transfers the host cancelled.
    pub cancelled: Vec<u64>,
    /// Set: a download's chunks are this long, whatever the host can take.
    pub chunk: Option<usize>,
    /// What the host asked, in order, as [`FileAsk::what`] names it.
    pub asked: Vec<&'static str>,
}

impl FakeFiles {
    pub fn transfers(&self) -> usize {
        self.transfers.len()
    }

    /// A folder (with what is under it) or a file to `to`, never over an entry.
    fn move_to(&mut self, from: &str, to: &str) -> Result<FileAnswer, FileRefusal> {
        if self.files.contains_key(to) || self.folders.contains(to) {
            return Err(FileRefusal::Exists);
        }
        let under = |p: &str| p == from || p.starts_with(&format!("{from}/"));
        let moved = |p: &str| format!("{to}{}", &p[from.len()..]);
        let files: Vec<String> = self.files.keys().filter(|p| under(p)).cloned().collect();
        let folders: Vec<String> = self.folders.iter().filter(|p| under(p)).cloned().collect();
        if files.is_empty() && folders.is_empty() {
            return Err(FileRefusal::NotFound);
        }
        for p in files {
            if let Some(bytes) = self.files.remove(&p) {
                self.files.insert(moved(&p), bytes);
            }
        }
        for p in folders {
            self.folders.remove(&p);
            self.folders.insert(moved(&p));
        }
        Ok(FileAnswer::Done)
    }

    pub fn ask(&mut self, ask: FileAsk) -> Result<FileAnswer, FileRefusal> {
        self.asked.push(ask.what());
        Ok(match ask {
            FileAsk::Home => FileAnswer::Home {
                path: GuestPath::try_from("/home/dev").map_err(|_| FileRefusal::Failed)?,
            },
            FileAsk::List { path } => FileAnswer::Listing {
                listing: self.list(&path),
            },
            FileAsk::Download { path } => {
                let bytes = self
                    .files
                    .get(path.as_str())
                    .ok_or(FileRefusal::NotFound)?
                    .clone();
                let size = Some(bytes.len() as u64);
                FileAnswer::Opened {
                    transfer: self.open(Transfer::Down { bytes, at: 0 }),
                    size,
                }
            }
            FileAsk::Upload {
                folder,
                name,
                overwrite,
            } => {
                let path = folder.join(&name).map_err(|_| FileRefusal::Failed)?;
                if !overwrite && self.files.contains_key(path.as_str()) {
                    return Err(FileRefusal::Exists);
                }
                let up = Transfer::Up {
                    path: path.into(),
                    bytes: Vec::new(),
                };
                FileAnswer::Opened {
                    transfer: self.open(up),
                    size: None,
                }
            }
            FileAsk::Read { transfer } => self.read(transfer)?,
            FileAsk::Write { transfer, bytes } => match self.transfers.get_mut(&transfer) {
                Some(Transfer::Up { bytes: kept, .. }) => {
                    kept.extend(bytes.0);
                    FileAnswer::Done
                }
                _ => return Err(FileRefusal::NoTransfer),
            },
            FileAsk::Finish { transfer } => match self.transfers.remove(&transfer) {
                Some(Transfer::Up { path, bytes }) => {
                    self.files.insert(path, bytes);
                    FileAnswer::Done
                }
                _ => return Err(FileRefusal::NoTransfer),
            },
            FileAsk::Cancel { transfer } => {
                self.transfers.remove(&transfer);
                self.cancelled.push(transfer);
                FileAnswer::Done
            }
            FileAsk::Rename { path, to } => {
                let parent = path.parent().ok_or(FileRefusal::Failed)?;
                let to = parent.join(&to).map_err(|_| FileRefusal::Failed)?;
                self.move_to(path.as_str(), to.as_str())?
            }
            FileAsk::Move { path, to } => self.move_to(path.as_str(), to.as_str())?,
            FileAsk::Delete { path } => {
                let (p, count) = (path.as_str(), self.files.len() + self.folders.len());
                let under = |q: &str| q == p || q.starts_with(&format!("{p}/"));
                self.files.retain(|q, _| !under(q));
                self.folders.retain(|q| !under(q));
                if self.files.len() + self.folders.len() == count {
                    return Err(FileRefusal::NotFound);
                }
                FileAnswer::Done
            }
            FileAsk::MakeFolder { path } => {
                self.folders.insert(path.into());
                FileAnswer::Done
            }
            FileAsk::Peek { path, offset } => {
                let bytes = self.files.get(path.as_str()).ok_or(FileRefusal::NotFound)?;
                let from = usize::try_from(offset).unwrap_or(usize::MAX).min(bytes.len());
                FileAnswer::Peeked {
                    bytes: Bytes(bytes[from..].to_vec()),
                    size: bytes.len() as u64,
                }
            }
        })
    }

    fn open(&mut self, transfer: Transfer) -> u64 {
        self.next += 1;
        self.transfers.insert(self.next, transfer);
        self.next
    }

    fn read(&mut self, transfer: u64) -> Result<FileAnswer, FileRefusal> {
        let chunk = self.chunk.unwrap_or(anclav_domain::CHUNK_BYTES);
        let Some(Transfer::Down { bytes, at }) = self.transfers.get_mut(&transfer) else {
            return Err(FileRefusal::NoTransfer);
        };
        let to = (*at + chunk).min(bytes.len());
        let part = bytes[*at..to].to_vec();
        *at = to;
        let end = to == bytes.len();
        if end {
            self.transfers.remove(&transfer);
        }
        Ok(FileAnswer::Chunk {
            bytes: Bytes(part),
            end,
        })
    }

    fn list(&self, path: &GuestPath) -> Listing {
        let prefix = format!("{}/", path.as_str().trim_end_matches('/'));
        let folders = self.folders.iter().filter_map(|p| {
            Some(Entry {
                name: p.strip_prefix(&prefix)?.try_into().ok()?,
                kind: EntryKind::Folder,
                link: self.links.contains(p),
                size: 0,
                modified: None,
            })
        });
        let files = self.files.iter().filter_map(|(p, bytes)| {
            let name = p.strip_prefix(&prefix)?;
            Some(Entry {
                name: name.try_into().ok()?,
                kind: EntryKind::File,
                link: false,
                size: bytes.len() as u64,
                modified: None,
            })
        });
        let entries = folders.chain(files).collect();
        Listing {
            entries,
            ..Listing::default()
        }
    }
}

/// This computer's files: what can be uploaded, and what downloads kept.
#[derive(Debug, Default)]
pub struct FakeLocal {
    pub sources: BTreeMap<PathBuf, Vec<u8>>,
    pub kept: Arc<Mutex<BTreeMap<PathBuf, Vec<u8>>>>,
}

impl FakeLocal {
    pub fn kept(&self, at: &str) -> Option<Vec<u8>> {
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(Path::new(at))
            .cloned()
    }
}

struct Download {
    at: PathBuf,
    bytes: Vec<u8>,
    kept: Arc<Mutex<BTreeMap<PathBuf, Vec<u8>>>>,
}

impl HostFile for Download {
    fn write(&mut self, bytes: &[u8]) -> PortResult<()> {
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }

    fn keep(self: Box<Self>) -> PortResult<()> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.insert(self.at, self.bytes);
        Ok(())
    }
}

impl HostFiles for FakeLocal {
    fn create(&self, at: &Path) -> PortResult<Box<dyn HostFile>> {
        Ok(Box::new(Download {
            at: at.to_owned(),
            bytes: Vec::new(),
            kept: Arc::clone(&self.kept),
        }))
    }

    fn open(&self, at: &Path) -> PortResult<(u64, Box<dyn Read + Send>)> {
        let bytes = self.sources.get(at).ok_or("no such file")?.clone();
        Ok((bytes.len() as u64, Box::new(std::io::Cursor::new(bytes))))
    }
}
