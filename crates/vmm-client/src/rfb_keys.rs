//! X11 keysym mapping and key-chord parser for RFB `KeyEvent` (ADR 0031).
//!
//! Pure functions with zero I/O so every chord, modifier, and Unicode codepoint
//! is unit-tested independently of a live Xvnc server.

use anyhow::{Result, bail};

pub const SHIFT_L: u32 = 0xffe1;
pub const CONTROL_L: u32 = 0xffe3;
pub const ALT_L: u32 = 0xffe9;
pub const SUPER_L: u32 = 0xffeb;

pub const KEY_BACKSPACE: u32 = 0xff08;
pub const KEY_TAB: u32 = 0xff09;
pub const KEY_RETURN: u32 = 0xff0d;
pub const KEY_ESCAPE: u32 = 0xff1b;
pub const KEY_DELETE: u32 = 0xffff;
pub const KEY_HOME: u32 = 0xff50;
pub const KEY_LEFT: u32 = 0xff51;
pub const KEY_UP: u32 = 0xff52;
pub const KEY_RIGHT: u32 = 0xff53;
pub const KEY_DOWN: u32 = 0xff54;
pub const KEY_PAGE_UP: u32 = 0xff55;
pub const KEY_PAGE_DOWN: u32 = 0xff56;
pub const KEY_END: u32 = 0xff57;
pub const KEY_INSERT: u32 = 0xff63;
pub const KEY_SPACE: u32 = 0x0020;

/// Parsed key chord: modifier keysyms pressed before the primary key and released after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyChord {
    pub modifiers: Vec<u32>,
    pub key: u32,
}

/// Resolves a modifier name (`ctrl`, `shift`, `alt`, `meta`/`cmd`/`super`) to its X11 keysym.
pub fn modifier_keysym(name: &str) -> Option<u32> {
    match name.trim().to_ascii_lowercase().as_str() {
        "ctrl" | "control" => Some(CONTROL_L),
        "shift" => Some(SHIFT_L),
        "alt" | "option" => Some(ALT_L),
        "meta" | "cmd" | "command" | "super" | "win" => Some(SUPER_L),
        _ => None,
    }
}

/// Resolves a list of modifier names to deduplicated X11 modifier keysyms.
pub(crate) fn resolve_modifiers(modifiers: &[String]) -> Result<Vec<u32>> {
    let mut out = Vec::with_capacity(modifiers.len());
    for m in modifiers {
        let Some(sym) = modifier_keysym(m) else {
            bail!("unknown modifier '{m}'");
        };
        if !out.contains(&sym) {
            out.push(sym);
        }
    }
    Ok(out)
}

/// Resolves a named key or single character to its X11 keysym.
pub fn named_keysym(token: &str) -> Result<u32> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        bail!("empty key name");
    }
    let lower = trimmed.to_ascii_lowercase();
    if let Some(sym) = special_keysym(&lower) {
        return Ok(sym);
    }
    if let Some(sym) = function_keysym(&lower) {
        return Ok(sym);
    }
    let mut chars = trimmed.chars();
    if let (Some(ch), None) = (chars.next(), chars.next()) {
        return char_keysym(ch);
    }
    bail!("unknown key '{trimmed}'")
}

/// Parses a key chord like `"Enter"`, `"Ctrl+L"`, `"Ctrl+Shift+T"`, or `"Alt+Left"`.
pub fn parse_chord(chord: &str) -> Result<KeyChord> {
    let raw = chord.trim();
    if raw.is_empty() {
        bail!("key must not be empty");
    }
    if raw == "+" {
        return Ok(KeyChord {
            modifiers: Vec::new(),
            key: u32::from(b'+'),
        });
    }
    let (mod_parts, last): (Vec<&str>, Option<&str>) = if let Some(prefix) = raw.strip_suffix("++") {
        (prefix.split('+').collect(), None)
    } else {
        let mut parts: Vec<&str> = raw.split('+').collect();
        if parts.len() == 1 {
            let single = parts[0];
            if let Some(mod_sym) = modifier_keysym(single) {
                return Ok(KeyChord {
                    modifiers: Vec::new(),
                    key: mod_sym,
                });
            }
            return Ok(KeyChord {
                modifiers: Vec::new(),
                key: named_keysym(single)?,
            });
        }
        let last = parts.pop();
        (parts, last)
    };
    let mut modifiers = Vec::with_capacity(mod_parts.len());
    for part in mod_parts {
        let Some(m) = modifier_keysym(part) else {
            bail!("unknown modifier '{part}' in key chord '{chord}'");
        };
        if !modifiers.contains(&m) {
            modifiers.push(m);
        }
    }
    let key = match last {
        None => u32::from(b'+'),
        // For single ASCII letter with modifiers (e.g. `Ctrl+L` or `Ctrl+Shift+T`),
        // send lowercase keysym so X11 matches shortcuts predictably.
        Some(k) if k.len() == 1 && k.as_bytes()[0].is_ascii_uppercase() => {
            u32::from(k.as_bytes()[0].to_ascii_lowercase())
        }
        Some(k) => named_keysym(k)?,
    };
    Ok(KeyChord { modifiers, key })
}

/// Maps a single character to an X11 keysym (ASCII directly; Unicode via `0x0100_0000 | cp`).
pub fn char_keysym(ch: char) -> Result<u32> {
    match ch {
        '\n' | '\r' => Ok(KEY_RETURN),
        '\t' => Ok(KEY_TAB),
        '\u{0008}' => Ok(KEY_BACKSPACE),
        '\u{0020}'..='\u{007e}' => Ok(ch as u32),
        c if (c as u32) >= 0x00a0 && (c as u32) <= 0x00ff => Ok(c as u32),
        c if !c.is_control() => Ok(0x0100_0000 | (c as u32)),
        c => bail!("unsupported control character U+{:04X}", c as u32),
    }
}

/// Whether typing `ch` on an US X11 keymap benefits from holding Shift.
pub fn needs_shift(ch: char) -> bool {
    ch.is_ascii_uppercase()
        || matches!(
            ch,
            '~' | '!'
                | '@'
                | '#'
                | '$'
                | '%'
                | '^'
                | '&'
                | '*'
                | '('
                | ')'
                | '_'
                | '+'
                | '{'
                | '}'
                | '|'
                | ':'
                | '"'
                | '<'
                | '>'
                | '?'
        )
}

fn special_keysym(lower: &str) -> Option<u32> {
    match lower {
        "enter" | "return" => Some(KEY_RETURN),
        "tab" => Some(KEY_TAB),
        "esc" | "escape" => Some(KEY_ESCAPE),
        "backspace" | "bs" => Some(KEY_BACKSPACE),
        "del" | "delete" => Some(KEY_DELETE),
        "space" => Some(KEY_SPACE),
        "home" => Some(KEY_HOME),
        "end" => Some(KEY_END),
        "pageup" | "page_up" | "pgup" => Some(KEY_PAGE_UP),
        "pagedown" | "page_down" | "pgdn" => Some(KEY_PAGE_DOWN),
        "insert" | "ins" => Some(KEY_INSERT),
        "left" | "arrowleft" => Some(KEY_LEFT),
        "up" | "arrowup" => Some(KEY_UP),
        "right" | "arrowright" => Some(KEY_RIGHT),
        "down" | "arrowdown" => Some(KEY_DOWN),
        "plus" => Some(u32::from(b'+')),
        "minus" => Some(u32::from(b'-')),
        _ => None,
    }
}

fn function_keysym(lower: &str) -> Option<u32> {
    let rest = lower.strip_prefix('f')?;
    let n: u32 = rest.parse().ok()?;
    (1..=12).contains(&n).then_some(0xffbd + n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chords_and_special_keys() {
        assert_eq!(
            parse_chord("Enter").unwrap(),
            KeyChord {
                modifiers: vec![],
                key: KEY_RETURN,
            }
        );
        assert_eq!(
            parse_chord("Ctrl+L").unwrap(),
            KeyChord {
                modifiers: vec![CONTROL_L],
                key: u32::from(b'l'),
            }
        );
        assert_eq!(
            parse_chord("Ctrl+Shift+T").unwrap(),
            KeyChord {
                modifiers: vec![CONTROL_L, SHIFT_L],
                key: u32::from(b't'),
            }
        );
        assert_eq!(
            parse_chord("Alt+Left").unwrap(),
            KeyChord {
                modifiers: vec![ALT_L],
                key: KEY_LEFT,
            }
        );
        assert_eq!(parse_chord("F5").unwrap().key, 0xffc2);
        assert_eq!(parse_chord("F12").unwrap().key, 0xffc9);
    }

    #[test]
    fn maps_ascii_and_unicode_chars() {
        assert_eq!(char_keysym('a').unwrap(), u32::from(b'a'));
        assert_eq!(char_keysym('Ж').unwrap(), 0x0100_0416);
        assert!(needs_shift('A'));
        assert!(needs_shift('@'));
        assert!(!needs_shift('a'));
    }

    #[test]
    fn parses_plus_key_and_plus_chords() {
        assert_eq!(
            parse_chord("+").unwrap(),
            KeyChord {
                modifiers: vec![],
                key: u32::from(b'+'),
            }
        );
        assert_eq!(
            parse_chord("Ctrl++").unwrap(),
            KeyChord {
                modifiers: vec![CONTROL_L],
                key: u32::from(b'+'),
            }
        );
        assert_eq!(
            parse_chord("Ctrl+Shift++").unwrap(),
            KeyChord {
                modifiers: vec![CONTROL_L, SHIFT_L],
                key: u32::from(b'+'),
            }
        );
        assert_eq!(
            parse_chord("Alt++").unwrap(),
            KeyChord {
                modifiers: vec![ALT_L],
                key: u32::from(b'+'),
            }
        );
    }

    #[test]
    fn rejects_unknown_keys_and_modifiers() {
        assert!(parse_chord("").is_err());
        assert!(parse_chord("Bogus+A").is_err());
        assert!(parse_chord("NotAKey").is_err());
        assert!(parse_chord("++").is_err());
        assert!(parse_chord("Ctrl+++").is_err());
        assert!(parse_chord("Ctrl+").is_err());
    }
}
