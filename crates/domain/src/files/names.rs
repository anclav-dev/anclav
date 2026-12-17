//! Names and paths of the machine's files (ADR 0017). Both come from an untrusted
//! guest and go back to it, so they are checked when made and when decoded.

use std::fmt::{self, Write};

use serde::{Deserialize, Serialize};

use super::FileError;

/// The longest name a Linux file system keeps, in bytes.
pub const NAME_MAX: usize = 255;
/// The longest path the kernel takes, in bytes.
pub const PATH_MAX: usize = 4095;
/// The standard temporary directory inside the guest.
pub const TMP_PATH: &str = "/tmp";

/// The root directory a file explorer view is anchored to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileRoot {
    /// The guest user's home directory (`~`).
    Home,
    /// The guest's temporary directory (`/tmp`).
    Tmp,
    /// The guest's filesystem root (`/`).
    Root,
}

impl FileRoot {
    /// Resolves this root selector to its concrete absolute [`GuestPath`].
    pub fn resolve(self, home: &GuestPath) -> GuestPath {
        match self {
            Self::Home => home.clone(),
            Self::Tmp => GuestPath::tmp(),
            Self::Root => GuestPath::root(),
        }
    }
}

/// One name in a folder: not empty, at most [`NAME_MAX`] bytes, no `/` or NUL,
/// not `.` or `..`. Anything else a Linux name may hold (a newline, U+202E) it
/// may hold: such names are shown by their codes, never trusted.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct EntryName(String);

impl EntryName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for EntryName {
    type Error = FileError;
    fn try_from(s: String) -> Result<Self, FileError> {
        let ok = !s.is_empty() && s.len() <= NAME_MAX && !s.contains(['/', '\0']) && s != "." && s != "..";
        if ok { Ok(Self(s)) } else { Err(FileError::Name) }
    }
}

impl TryFrom<&str> for EntryName {
    type Error = FileError;
    fn try_from(s: &str) -> Result<Self, FileError> {
        Self::try_from(s.to_owned())
    }
}

impl From<EntryName> for String {
    fn from(n: EntryName) -> Self {
        n.0
    }
}

impl fmt::Debug for EntryName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "EntryName({})", shown(&self.0))
    }
}

/// A path in the machine: `/` or `/` and [`EntryName`]s joined by `/`, at most
/// [`PATH_MAX`] bytes. Nothing in it walks up or stays in place.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct GuestPath(String);

impl GuestPath {
    pub fn root() -> Self {
        Self("/".into())
    }

    pub fn tmp() -> Self {
        Self(TMP_PATH.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_root(&self) -> bool {
        self.0 == "/"
    }

    /// Whether this path is one of the protected explorer roots (`/`, `/tmp`, or `home`).
    pub fn is_protected_root(&self, home: &Self) -> bool {
        self.is_root() || self.0 == TMP_PATH || self == home
    }

    /// Whether this path is `root` itself or strictly inside `root` (at a `/` boundary).
    pub fn within(&self, root: &Self) -> bool {
        if root.is_root() {
            return true;
        }
        self.0
            .strip_prefix(root.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }

    /// Resolves an absolute or relative `path` strictly within `root`.
    /// Rejects NUL bytes, empty segments, `.` / `..` traversal, lengths past [`PATH_MAX`],
    /// and absolute paths outside `root`.
    pub fn resolve_under(root: &Self, path: &str) -> Result<Self, FileError> {
        if path.is_empty() {
            return Ok(root.clone());
        }
        if path.starts_with('/') {
            let parsed = Self::try_from(path)?;
            return if parsed.within(root) {
                Ok(parsed)
            } else {
                Err(FileError::Path)
            };
        }
        let mut current = root.clone();
        for segment in path.split('/') {
            let name = EntryName::try_from(segment).map_err(|_| FileError::Path)?;
            current = current.join(&name)?;
        }
        Ok(current)
    }

    /// The names from the root down.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.split('/').filter(|n| !n.is_empty())
    }

    /// The last name; none for the root.
    pub fn name(&self) -> Option<EntryName> {
        self.names().last().map(|n| EntryName(n.to_owned()))
    }

    /// The folder it is in; none for the root.
    pub fn parent(&self) -> Option<Self> {
        if self.is_root() {
            return None;
        }
        let (head, _) = self.0.rsplit_once('/')?;
        Some(if head.is_empty() {
            Self::root()
        } else {
            Self(head.to_owned())
        })
    }

    /// `name` in this folder.
    pub fn join(&self, name: &EntryName) -> Result<Self, FileError> {
        let joined = if self.is_root() {
            format!("/{}", name.0)
        } else {
            format!("{}/{}", self.0, name.0)
        };
        Self::try_from(joined)
    }
}

impl TryFrom<String> for GuestPath {
    type Error = FileError;
    fn try_from(s: String) -> Result<Self, FileError> {
        if s == "/" {
            return Ok(Self(s));
        }
        let Some(rest) = s.strip_prefix('/') else {
            return Err(FileError::Path);
        };
        let ok = s.len() <= PATH_MAX && rest.split('/').all(|n| EntryName::try_from(n).is_ok());
        if ok { Ok(Self(s)) } else { Err(FileError::Path) }
    }
}

impl TryFrom<&str> for GuestPath {
    type Error = FileError;
    fn try_from(s: &str) -> Result<Self, FileError> {
        Self::try_from(s.to_owned())
    }
}

impl From<GuestPath> for String {
    fn from(p: GuestPath) -> Self {
        p.0
    }
}

impl fmt::Debug for GuestPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GuestPath({})", shown(&self.0))
    }
}

/// A character that changes how text looks without showing itself: a control,
/// a format character (bidi overrides and isolates, zero-width ones, the BOM)
/// or a line or paragraph separator. A tab is not one.
pub fn is_hidden(c: char) -> bool {
    (c.is_control() && c != '\t')
        || matches!(u32::from(c),
            0xAD | 0x600..=0x605 | 0x61C | 0x6DD | 0x70F | 0x890..=0x891 | 0x8E2 | 0x180E
            | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF
            | 0xFFF9..=0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x1343F | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A | 0xE0001 | 0xE0020..=0xE007F)
}

/// `text` with every hidden character as `\u{…}` and a backslash doubled, so a
/// terminal shows it as it is and cannot be steered by it.
pub fn shown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '\\' {
            out.push_str("\\\\");
        } else if is_hidden(c) {
            let _ = write!(out, "\\u{{{:x}}}", u32::from(c));
        } else {
            out.push(c);
        }
    }
    out
}

/// [`shown`] for text of several lines: each line written out, the line
/// breaks kept.
pub fn shown_lines(text: &str) -> String {
    text.split('\n').map(shown).collect::<Vec<_>>().join("\n")
}

/// Text of several lines as it reads, for a person to review (a diff):
/// backslashes and every visible character as they are, a carriage return
/// before a line break as nothing (a Windows line end), and any other hidden
/// character as `⟨U+1B⟩`, which cannot steer a terminal.
pub fn shown_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' => out.push(c),
            c if is_hidden(c) => {
                let _ = write!(out, "⟨U+{:X}⟩", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out
}

/// What the save panel of this computer suggests for a file named `name` in the
/// machine: hidden characters, `/` and `:` become `_`, a leading dot goes (a
/// hidden file would not show where it was saved), never empty.
pub fn suggested_name(name: &str) -> String {
    let plain: String = name
        .chars()
        .map(|c| {
            if is_hidden(c) || c == '/' || c == ':' {
                '_'
            } else {
                c
            }
        })
        .collect();
    let plain = plain.trim_start_matches('.').trim();
    if plain.is_empty() {
        "file".into()
    } else {
        plain.to_owned()
    }
}
