//! The machine's files as the person browses and moves them (ADR 0017): what the
//! host asks the guest agent, what it answers, the caps and the previews.

mod names;
mod preview;

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

pub use names::{
    EntryName, FileRoot, GuestPath, NAME_MAX, PATH_MAX, TMP_PATH, is_hidden, shown, shown_lines, shown_text,
    suggested_name,
};
pub use preview::{ImageType, Preview, sniff, text_prefix};

/// The most bytes one ask moves: a chunk of a transfer, a part of a preview.
pub const CHUNK_BYTES: usize = 1 << 20;
/// The largest download or upload; the host counts the bytes as they come.
pub const TRANSFER_MAX: u64 = 4 << 30;
/// The most entries a listing carries; the rest are counted.
pub const LIST_MAX: usize = 10_000;
/// How far into a file a text preview goes, a chunk at a time.
pub const PREVIEW_MAX: u64 = 16 << 20;
/// The largest image shown.
pub const IMAGE_MAX: u64 = 16 << 20;
/// The most files one upload takes.
pub const UPLOAD_FILES_MAX: usize = 100;
/// The most transfers open in a machine at a time.
pub const TRANSFERS_MAX: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FileError {
    #[error("not a name of a file: empty, `.`, `..`, with `/` or NUL, or longer than {NAME_MAX} bytes")]
    Name,
    #[error("not a path in the machine: absolute, plain names, at most {PATH_MAX} bytes")]
    Path,
}

/// Bytes of a file, as base64 on the wire; their count only in a log.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Bytes(pub Vec<u8>);

impl fmt::Debug for Bytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Bytes({})", self.0.len())
    }
}

impl Serialize for Bytes {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&STANDARD.encode(&self.0))
    }
}

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        // A chunk's base64 is a third longer than the chunk.
        if text.len() > CHUNK_BYTES / 3 * 4 + 4 {
            return Err(serde::de::Error::custom("more than a chunk"));
        }
        STANDARD.decode(text).map(Self).map_err(serde::de::Error::custom)
    }
}

/// What the host asks of the machine's files. Every ask works as the profile's
/// user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum FileAsk {
    /// The user's home.
    Home,
    List {
        path: GuestPath,
    },
    /// Up to [`CHUNK_BYTES`] of a regular file from `offset`.
    Peek {
        path: GuestPath,
        offset: u64,
    },
    MakeFolder {
        path: GuestPath,
    },
    /// Gives the entry another name in the same folder; an existing one is refused.
    Rename {
        path: GuestPath,
        to: EntryName,
    },
    /// Moves the entry to `to`, a new path in another folder of the same disk;
    /// an existing one is refused. An agent that did not say it `moves_files`
    /// is never sent this ask.
    Move {
        path: GuestPath,
        to: GuestPath,
    },
    /// Removes a file or a link, or a folder with everything in it.
    Delete {
        path: GuestPath,
    },
    /// Opens a transfer of a regular file, or of a folder as a tar.
    Download {
        path: GuestPath,
    },
    /// Opens a transfer into `name` in `folder`; put there by `Finish` only.
    Upload {
        folder: GuestPath,
        name: EntryName,
        overwrite: bool,
    },
    /// The next chunk of a download.
    Read {
        transfer: u64,
    },
    /// The next chunk of an upload.
    Write {
        transfer: u64,
        bytes: Bytes,
    },
    /// An upload is complete: its file takes its name.
    Finish {
        transfer: u64,
    },
    /// Ends a transfer; an upload leaves nothing.
    Cancel {
        transfer: u64,
    },
}

impl FileAsk {
    /// The ask as the agent's journal names it: never a path or a byte.
    pub const fn what(&self) -> &'static str {
        match self {
            Self::Home => "files home",
            Self::List { .. } => "files list",
            Self::Peek { .. } => "files peek",
            Self::MakeFolder { .. } => "files make folder",
            Self::Rename { .. } => "files rename",
            Self::Move { .. } => "files move",
            Self::Delete { .. } => "files delete",
            Self::Download { .. } => "files download",
            Self::Upload { .. } => "files upload",
            Self::Read { .. } => "files read",
            Self::Write { .. } => "files write",
            Self::Finish { .. } => "files finish",
            Self::Cancel { .. } => "files cancel",
        }
    }
}

/// What an entry is; a link is what it leads to (`Other` when it leads nowhere).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    File,
    Folder,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub name: EntryName,
    pub kind: EntryKind,
    /// A symbolic link (to what `kind` says).
    #[serde(default)]
    pub link: bool,
    /// In bytes, as the guest says.
    pub size: u64,
    /// Seconds since 1970, as the guest says.
    pub modified: Option<i64>,
}

/// A folder's entries, folders first, then by name; at most [`LIST_MAX`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    pub entries: Vec<Entry>,
    /// Entries past [`LIST_MAX`].
    #[serde(default)]
    pub more: u64,
    /// Entries whose names are not UTF-8, left out.
    #[serde(default)]
    pub unnamed: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "answer", rename_all = "snake_case")]
pub enum FileAnswer {
    Home {
        path: GuestPath,
    },
    Listing {
        listing: Listing,
    },
    /// Part of a file and the file's whole size.
    Peeked {
        bytes: Bytes,
        size: u64,
    },
    /// A transfer is open; `size` (a file's, as the guest says) draws the bar only.
    Opened {
        transfer: u64,
        size: Option<u64>,
    },
    /// A download's next chunk; `end` once nothing follows it.
    Chunk {
        bytes: Bytes,
        end: bool,
    },
    Done,
}

/// Why an ask was not done, as the page tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Error)]
#[serde(rename_all = "snake_case")]
pub enum FileRefusal {
    #[error("no such file or folder")]
    NotFound,
    #[error("the machine's user may not do that")]
    Denied,
    #[error("an entry of that name exists")]
    Exists,
    #[error("not a folder")]
    NotAFolder,
    #[error("not a regular file")]
    NotAFile,
    #[error("larger than allowed")]
    TooLarge,
    #[error("too many transfers at once")]
    Busy,
    #[error("the transfer is over")]
    NoTransfer,
    #[error("the machine could not do it")]
    Failed,
    /// Said by the host, never by an agent: the machine's agent is older than
    /// the ask (a newer image has it).
    #[error("the machine's image is too old for that")]
    OlderImage,
}

impl FileRefusal {
    /// As the page tells it apart.
    pub const fn code(self) -> &'static str {
        match self {
            Self::NotFound => "notFound",
            Self::Denied => "denied",
            Self::Exists => "exists",
            Self::NotAFolder => "notAFolder",
            Self::NotAFile => "notAFile",
            Self::TooLarge => "tooLarge",
            Self::Busy => "busy",
            Self::NoTransfer => "noTransfer",
            Self::Failed => "failed",
            Self::OlderImage => "olderImage",
        }
    }
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
