//! The page's keys (`shared/lib/keybindings.ts`, `mod+alt+,`) as the menu's
//! accelerators (`CmdOrCtrl+Alt+,`): the menu's «Settings…» and «Profile
//! Settings…» show and take the keys the person chose, not fixed ones.

/// The page's own defaults for the menu's two actions (its `KEY_ACTIONS`).
pub const DEFAULTS: [(&str, &str); 2] = [("settings.open", "mod+,"), ("profile.settings", "mod+alt+,")];

/// The accelerator for `keys` («mod+alt+,» → «CmdOrCtrl+Alt+,»); none for no keys.
pub fn accelerator(keys: &str) -> Option<String> {
    let keys = keys.trim();
    if keys.is_empty() {
        return None;
    }
    let (mods, key) = match keys.rsplit_once('+') {
        // «mod++»: the key is «+» itself.
        Some((mods, "")) => (mods.trim_end_matches('+'), "+"),
        Some((mods, key)) => (mods, key),
        None => ("", keys),
    };
    let mut parts: Vec<String> = Vec::new();
    for m in mods.split('+').filter(|m| !m.is_empty()) {
        parts.push(
            match m {
                "mod" => "CmdOrCtrl",
                "ctrl" => "Ctrl",
                "alt" => "Alt",
                "shift" => "Shift",
                "meta" => "Super",
                _ => return None,
            }
            .to_owned(),
        );
    }
    parts.push(if key.chars().count() == 1 {
        key.to_uppercase()
    } else {
        let mut chars = key.chars();
        chars
            .next()
            .map(|c| c.to_uppercase().chain(chars).collect())
            .unwrap_or_default()
    });
    Some(parts.join("+"))
}

/// The keys of action `id`: the person's own (`overrides`, empty for none), or the default.
pub fn keys_of(id: &str, overrides: &std::collections::BTreeMap<String, String>) -> Option<String> {
    let keys = overrides.get(id).map(String::as_str).or_else(|| {
        DEFAULTS
            .iter()
            .find(|(action, _)| *action == id)
            .map(|(_, keys)| *keys)
    })?;
    accelerator(keys)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn the_pages_keys_become_the_menus() {
        assert_eq!(accelerator("mod+,").as_deref(), Some("CmdOrCtrl+,"));
        assert_eq!(accelerator("mod+alt+,").as_deref(), Some("CmdOrCtrl+Alt+,"));
        assert_eq!(accelerator("mod+shift+s").as_deref(), Some("CmdOrCtrl+Shift+S"));
        assert_eq!(accelerator("ctrl+alt+enter").as_deref(), Some("Ctrl+Alt+Enter"));
        assert_eq!(accelerator(""), None);
        assert_eq!(
            accelerator("hyper+k"),
            None,
            "an unknown modifier: no accelerator"
        );
    }

    #[test]
    fn the_persons_rebinding_wins_and_an_empty_one_means_none() {
        let mut overrides = BTreeMap::new();
        assert_eq!(
            keys_of("profile.settings", &overrides).as_deref(),
            Some("CmdOrCtrl+Alt+,")
        );
        overrides.insert("profile.settings".to_owned(), "mod+shift+p".to_owned());
        assert_eq!(
            keys_of("profile.settings", &overrides).as_deref(),
            Some("CmdOrCtrl+Shift+P")
        );
        overrides.insert("settings.open".to_owned(), String::new());
        assert_eq!(keys_of("settings.open", &overrides), None);
    }
}
