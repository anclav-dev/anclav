//! The tabs as they travel (the browser to the machine's agent, the agent to
//! the host): each tab names its icon by key, and the pictures themselves go
//! once a connection, only those the other side has not got. A tab whose
//! title alone changes costs its few words, not every icon again.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::{
    BrowserTab, BrowserTabs, Capped, IconKey, Loose, TAB_TITLE_MAX, TAB_URL_MAX, TabIcon, cut, cut_chars,
    keep_icon_budget, total_of,
};

/// A tab as it travels: its icon by key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "WireSent")]
pub struct SentTab {
    pub title: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconKey>,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub sleeping: bool,
}

#[derive(Deserialize)]
struct WireSent {
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    icon: Loose<IconKey>,
    #[serde(default)]
    active: bool,
    #[serde(default)]
    sleeping: bool,
}

impl From<WireSent> for SentTab {
    fn from(w: WireSent) -> Self {
        Self {
            title: cut_chars(&w.title, TAB_TITLE_MAX),
            url: cut(w.url, TAB_URL_MAX),
            icon: w.icon.0,
            active: w.active,
            sleeping: w.sleeping,
        }
    }
}

/// One telling of the tabs: the list with icons by key, the pictures the
/// receiver lacks, and how many tabs are open. Read bounded as it is read:
/// past [`super::TABS_MAX`] tabs or icons nothing more is kept.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "WireUpdate")]
pub struct TabsUpdate {
    pub tabs: Vec<SentTab>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub icons: Vec<TabIcon>,
    pub total: u32,
}

#[derive(Deserialize)]
struct WireUpdate {
    #[serde(default)]
    tabs: Capped<SentTab>,
    #[serde(default)]
    icons: Capped<Loose<TabIcon>>,
    #[serde(default)]
    total: u32,
}

impl From<WireUpdate> for TabsUpdate {
    fn from(w: WireUpdate) -> Self {
        Self {
            total: total_of(w.total, w.tabs.seen),
            tabs: w.tabs.kept,
            icons: w.icons.kept.into_iter().filter_map(|i| i.0).collect(),
        }
    }
}

/// The sending side of a connection: which pictures the other side has.
#[derive(Debug, Default)]
pub struct TabsSender {
    told: HashSet<IconKey>,
}

impl TabsSender {
    /// `tabs` as an update: each picture the other side lacks, once. The
    /// other side then keeps exactly this list's pictures, as this side
    /// assumes from now on.
    pub fn update(&mut self, tabs: &BrowserTabs) -> TabsUpdate {
        let mut icons = Vec::new();
        let mut keys = HashSet::new();
        let sent = tabs
            .tabs
            .iter()
            .map(|t| SentTab {
                title: t.title.clone(),
                url: t.url.clone(),
                icon: t.icon.as_ref().map(|icon| {
                    let key = icon.key();
                    if !self.told.contains(&key) && !keys.contains(&key) {
                        icons.push(icon.clone());
                    }
                    keys.insert(key.clone());
                    key
                }),
                active: t.active,
                sleeping: t.sleeping,
            })
            .collect();
        self.told = keys;
        TabsUpdate {
            tabs: sent,
            icons,
            total: tabs.total,
        }
    }
}

/// The receiving side of a connection: the pictures it was given, for the
/// keys of the last list only.
#[derive(Debug, Default)]
pub struct TabsReceiver {
    icons: HashMap<IconKey, TabIcon>,
}

impl TabsReceiver {
    /// The tabs with their pictures. A picture is known by the key made from
    /// it here, whatever the sender called it; a key this side lacks leaves
    /// its tab without one.
    pub fn take(&mut self, update: TabsUpdate) -> BrowserTabs {
        for icon in update.icons {
            self.icons.insert(icon.key(), icon);
        }
        let mut used = HashSet::new();
        let mut tabs: Vec<BrowserTab> = update
            .tabs
            .into_iter()
            .map(|t| BrowserTab {
                icon: t.icon.and_then(|key| {
                    let icon = self.icons.get(&key).cloned();
                    used.insert(key);
                    icon
                }),
                title: t.title,
                url: t.url,
                active: t.active,
                sleeping: t.sleeping,
            })
            .collect();
        self.icons.retain(|key, _| used.contains(key));
        keep_icon_budget(&mut tabs);
        BrowserTabs {
            tabs,
            total: update.total,
        }
    }
}

#[cfg(test)]
#[path = "tabs_wire_tests.rs"]
mod tests;
