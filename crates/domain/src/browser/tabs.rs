//! The browser's open tabs as the machine tells them (ADR 0009, «Its tabs»):
//! a title, an address, the icon the browser shows for the tab, and whether
//! it is the one shown or asleep. Whatever sends them (the browser's own
//! tab list, or any program in the machine), what is kept is bounded here,
//! as it is read.

use std::fmt;
use std::marker::PhantomData;

use base64::Engine;
use serde::de::{IgnoredAny, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use super::addons::sha256_hex;

/// At most this many tabs are kept; [`BrowserTabs::total`] counts them all.
pub const TABS_MAX: usize = 100;
/// More open tabs than this are told as this many.
pub const TABS_TOTAL_MAX: u32 = 10_000;
/// A tab's title is cut to this many characters.
pub const TAB_TITLE_MAX: usize = 300;
/// A tab's address is cut to this many bytes.
pub const TAB_URL_MAX: usize = 2048;
/// A tab's icon, as a `data:` address, is at most this many bytes; a larger
/// one is dropped (the browser's tab list makes them small first).
pub const TAB_ICON_MAX: usize = 12 * 1024;
/// All icons of one list together are at most this many bytes; the icons
/// past it are dropped, so a list stays small however many tabs it has.
pub const TAB_ICONS_MAX: usize = 256 * 1024;

/// The picture types a tab's icon may be: what browsers show in a tab strip.
const ICON_TYPES: [&str; 8] = [
    "png",
    "gif",
    "jpeg",
    "webp",
    "bmp",
    "x-icon",
    "vnd.microsoft.icon",
    "svg+xml",
];

/// The icon the browser shows for a tab: `data:image/<type>;base64,<bytes>`
/// of one of the picture types above, never an address to fetch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TabIcon(String);

impl TabIcon {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Its short name, from what it is: the same picture has the same key
    /// wherever it is made.
    pub fn key(&self) -> IconKey {
        let mut hex = sha256_hex(self.0.as_bytes());
        hex.truncate(ICON_KEY_LEN);
        IconKey(hex)
    }
}

/// Hex digits of an icon's key: the start of its SHA-256.
pub const ICON_KEY_LEN: usize = 16;

/// An icon's key ([`TabIcon::key`]): a tab names its icon by it, so a list
/// carries each picture once, and only when the other side lacks it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct IconKey(String);

impl TryFrom<String> for IconKey {
    type Error = TabIconError;
    fn try_from(s: String) -> Result<Self, TabIconError> {
        let ok = s.len() == ICON_KEY_LEN
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if ok { Ok(Self(s)) } else { Err(TabIconError) }
    }
}

impl From<IconKey> for String {
    fn from(key: IconKey) -> Self {
        key.0
    }
}

/// Why a tab's icon was not kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a tab's icon must be a small base64 data address of a picture")]
pub struct TabIconError;

impl TryFrom<String> for TabIcon {
    type Error = TabIconError;
    fn try_from(s: String) -> Result<Self, TabIconError> {
        if s.len() > TAB_ICON_MAX {
            return Err(TabIconError);
        }
        let rest = s.strip_prefix("data:image/").ok_or(TabIconError)?;
        let (kind, bytes) = rest.split_once(";base64,").ok_or(TabIconError)?;
        if !ICON_TYPES.contains(&kind) || bytes.is_empty() {
            return Err(TabIconError);
        }
        match base64::engine::general_purpose::STANDARD.decode(bytes) {
            Ok(decoded) if !decoded.is_empty() => Ok(Self(s)),
            _ => Err(TabIconError),
        }
    }
}

impl From<TabIcon> for String {
    fn from(icon: TabIcon) -> Self {
        icon.0
    }
}

/// One open tab.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "WireTab")]
pub struct BrowserTab {
    pub title: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<TabIcon>,
    /// The tab its window shows.
    #[serde(default)]
    pub active: bool,
    /// Put to sleep (discarded): it holds no page until it is shown again.
    #[serde(default)]
    pub sleeping: bool,
}

/// A tab as it arrives: any text, any icon; [`BrowserTab`] keeps what fits.
#[derive(Deserialize)]
struct WireTab {
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    icon: Loose<TabIcon>,
    #[serde(default)]
    active: bool,
    #[serde(default)]
    sleeping: bool,
}

impl From<WireTab> for BrowserTab {
    fn from(w: WireTab) -> Self {
        Self {
            title: cut_chars(&w.title, TAB_TITLE_MAX),
            url: cut(w.url, TAB_URL_MAX),
            icon: w.icon.0,
            active: w.active,
            sleeping: w.sleeping,
        }
    }
}

/// `text` cut to at most `max` characters.
pub(super) fn cut_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// `text` cut to at most `max` bytes, on a character boundary.
pub(super) fn cut(mut text: String, max: usize) -> String {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text
}

/// The browser's open tabs in its own order, at most [`TABS_MAX`] of them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "WireTabs")]
pub struct BrowserTabs {
    pub tabs: Vec<BrowserTab>,
    /// How many tabs are open, those past [`TABS_MAX`] included (at most
    /// [`TABS_TOTAL_MAX`]).
    pub total: u32,
}

#[derive(Deserialize)]
struct WireTabs {
    #[serde(default)]
    tabs: Capped<BrowserTab>,
    #[serde(default)]
    total: u32,
}

impl From<WireTabs> for BrowserTabs {
    fn from(w: WireTabs) -> Self {
        let mut tabs = w.tabs.kept;
        keep_icon_budget(&mut tabs);
        Self {
            tabs,
            total: total_of(w.total, w.tabs.seen),
        }
    }
}

/// How many tabs a list says it has: at least those it carries, at most
/// [`TABS_TOTAL_MAX`].
pub(super) fn total_of(said: u32, seen: usize) -> u32 {
    let seen = u32::try_from(seen).unwrap_or(u32::MAX);
    said.max(seen).min(TABS_TOTAL_MAX)
}

/// Drops the icons past [`TAB_ICONS_MAX`], counted tab by tab in order.
pub(super) fn keep_icon_budget(tabs: &mut [BrowserTab]) {
    let mut icons = 0usize;
    for tab in tabs {
        let size = tab.icon.as_ref().map_or(0, |i| i.as_str().len());
        if icons + size > TAB_ICONS_MAX {
            tab.icon = None;
        } else {
            icons += size;
        }
    }
}

/// The first [`TABS_MAX`] elements of a list, read one by one; the rest are
/// skipped without being kept, only counted. A list as long as a message
/// allows never becomes a list in memory.
#[derive(Debug)]
pub(super) struct Capped<T> {
    pub(super) kept: Vec<T>,
    pub(super) seen: usize,
}

impl<T> Default for Capped<T> {
    fn default() -> Self {
        Self {
            kept: Vec::new(),
            seen: 0,
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Capped<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Seq<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for Seq<T> {
            type Value = Capped<T>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Capped<T>, A::Error> {
                let mut out = Capped::default();
                while out.kept.len() < TABS_MAX {
                    let Some(item) = seq.next_element::<T>()? else {
                        out.seen = out.kept.len();
                        return Ok(out);
                    };
                    out.kept.push(item);
                }
                out.seen = out.kept.len();
                while seq.next_element::<IgnoredAny>()?.is_some() {
                    out.seen += 1;
                }
                Ok(out)
            }
        }
        d.deserialize_seq(Seq(PhantomData))
    }
}

/// A value kept when it reads as a `T`, left out (none) when it does not: one
/// odd field never costs the whole list.
#[derive(Debug)]
pub(super) struct Loose<T>(pub(super) Option<T>);

impl<T> Default for Loose<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<'de, T: serde::de::DeserializeOwned> Deserialize<'de> for Loose<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(d)?;
        Ok(Self(T::deserialize(value).ok()))
    }
}

#[path = "tabs_wire.rs"]
mod wire;
pub use wire::{SentTab, TabsReceiver, TabsSender, TabsUpdate};

#[cfg(test)]
#[path = "tabs_tests.rs"]
mod tests;
