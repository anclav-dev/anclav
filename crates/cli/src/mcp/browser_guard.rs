//! What an agent may not do with the browser it drives (ADR 0031). The wall is
//! the browser's own start: while an agent may drive it, it sees no hidden
//! folder of the home, no `file://` page, no developer tools, no
//! `about:config`/`about:logins` (`browser_limits` in the guest). An agent is
//! only let at a browser that started so; and as a second wall its keys and
//! text are refused here when they reach for those tools or pages.

use anclav_domain::ProfileId;
use anclav_vmm_client::rfb_keys::{CONTROL_L, SHIFT_L, parse_chord};
use anyhow::{Result, bail};

const F5: u32 = 0xffc2;
const F7: u32 = 0xffc4;
const F9: u32 = 0xffc6;
const F12: u32 = 0xffc9;

/// Schemes of the browser's own pages and of the machine's files.
const SCHEMES: [&str; 8] = [
    "file",
    "about",
    "view-source",
    "chrome",
    "resource",
    "moz-extension",
    "jar",
    "javascript",
];

/// Refuses a browser that runs without an agent's limits: it started before
/// the person allowed an agent's control, on a machine whose image cannot limit
/// it, or on a Direct VPS server (no machine to limit it in).
pub(crate) fn check_limited(id: &ProfileId, limited: bool) -> Result<()> {
    if !limited {
        bail!(
            "The browser of profile '{id}' runs without the limits an agent's control needs. \
             Ask the person to close it in the app; the next start applies them. \
             A Direct VPS server, or a machine on an image from before these limits, cannot apply them."
        );
    }
    Ok(())
}

/// Refuses an agent's input while a dialog window is open on the browser's
/// screen: a file chooser would hand the agent whatever the browser can read
/// (its own cookie and password stores among them). The person finishes it.
pub(crate) fn check_no_dialog(id: &ProfileId, dialog: bool) -> Result<()> {
    if dialog {
        bail!(
            "A dialog window (such as a file chooser) is open in the browser of profile '{id}'. \
             Agent input is refused until the person finishes or cancels it in the app; \
             screenshots and status still work."
        );
    }
    Ok(())
}

/// Refuses a chord that opens the browser's developer tools or a page's source.
pub(crate) fn check_key(chord: &str) -> Result<()> {
    let parsed = parse_chord(chord)?;
    let ctrl = parsed.modifiers.contains(&CONTROL_L);
    let shift = parsed.modifiers.contains(&SHIFT_L);
    let key = match parsed.key {
        k @ 0x41..=0x5a => k + 0x20,
        k => k,
    };
    let letter = char::from_u32(key).unwrap_or('\0');
    let tools = key == F12
        || (ctrl && shift && matches!(letter, 'i' | 'j' | 'k' | 'c' | 'e' | 'm'))
        || (ctrl && !shift && letter == 'u')
        || (shift && !ctrl && matches!(key, F5 | F7 | F9));
    if tools {
        bail!("'{chord}' opens the browser's own tools, which an agent may not use");
    }
    Ok(())
}

/// Refuses text that is a browser page's or the machine's file's address
/// (`file:`, `about:`, `view-source:` …): typed or pasted into the address bar
/// it would open them. Only where an address bar would read one, at the start
/// of the text or of a line, glued to its scheme (`about:config`, not the form
/// text "About: us"); `javascript:` runs with a space after it too. A second
/// wall only: the browser's own limits are the first.
pub(crate) fn check_text(text: &str) -> Result<()> {
    for line in text.lines() {
        let lower = line.trim_start().to_ascii_lowercase();
        for scheme in SCHEMES {
            let Some(rest) = lower.strip_prefix(scheme).and_then(|r| r.strip_prefix(':')) else {
                continue;
            };
            let address = rest.chars().next().is_some_and(|c| !c.is_whitespace());
            if address || scheme == "javascript" {
                bail!("the text is a '{scheme}:' address, which an agent may not open");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browsers_own_tools_are_out_of_an_agents_reach() {
        for refused in [
            "F12",
            "f12",
            "Ctrl+Shift+I",
            "ctrl+shift+i",
            "Control+Shift+J",
            "Ctrl+Shift+K",
            "Ctrl+Shift+C",
            "Ctrl+Shift+E",
            "Ctrl+Shift+M",
            "Ctrl+U",
            "Shift+F7",
            "Shift+F9",
            "Shift+F5",
            "Alt+F12",
        ] {
            assert!(check_key(refused).is_err(), "{refused}");
        }
        for fine in [
            "Enter",
            "Ctrl+L",
            "Ctrl+T",
            "Ctrl+Shift+T",
            "Alt+Left",
            "F5",
            "Ctrl+C",
            "Ctrl+V",
            "Tab",
        ] {
            assert!(check_key(fine).is_ok(), "{fine}");
        }
    }

    #[test]
    fn text_that_opens_the_machines_files_or_the_browsers_pages_is_refused() {
        for refused in [
            "file:///home/u/.claude/.credentials.json",
            "FILE:///etc/passwd",
            "about:logins",
            " about:config",
            "view-source:https://x.example/",
            "chrome://browser/content/browser.xhtml",
            "resource://gre/",
            "go to\nfile:/home",
            "javascript: alert(1)",
            "\tjavascript:void(0)",
        ] {
            assert!(check_text(refused).is_err(), "{refused:?}");
        }
        for fine in [
            "https://example.com/about:us",
            "hello world",
            "profile:",
            "mailto:a@b.c",
            "a.b:c",
            // Ordinary form text is no address.
            "Tell us about: the project",
            "About: our company",
            "Attach the file: invoice.pdf",
            "about:",
        ] {
            assert!(check_text(fine).is_ok(), "{fine:?}");
        }
    }

    #[test]
    fn a_browser_without_the_limits_is_never_driven() {
        let id = ProfileId::try_from("work").unwrap();
        assert!(check_limited(&id, true).is_ok());
        let refused = check_limited(&id, false).unwrap_err().to_string();
        assert!(refused.contains("close it"), "{refused}");
        assert!(check_no_dialog(&id, false).is_ok());
        let refused = check_no_dialog(&id, true).unwrap_err().to_string();
        assert!(refused.contains("file chooser"), "{refused}");
    }
}
