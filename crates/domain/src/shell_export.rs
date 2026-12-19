//! `export NAME=value` lines of a shell startup file (`.profile`, `.bashrc`),
//! read without running a shell: running one would run whatever else the file
//! holds. Only a value known without running or looking anything up counts.

/// The last `export NAME=value` of `text` with a value known without running
/// anything: quotes taken off, `~` and `$HOME` put in as `home`.
pub fn shell_exported(text: &str, name: &str, home: &str) -> Option<String> {
    text.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("export")?;
            let rest = rest.strip_prefix(char::is_whitespace)?.trim_start();
            let value = rest.strip_prefix(name)?.strip_prefix('=')?;
            word(value, home)
        })
        .next_back()
}

/// A shell word that needs nothing run or looked up; `None` otherwise.
fn word(raw: &str, home: &str) -> Option<String> {
    let raw = raw.trim();
    let (text, expand) = if let Some(inner) = raw.strip_prefix('\'') {
        (inner.strip_suffix('\'')?, false)
    } else if let Some(inner) = raw.strip_prefix('"') {
        (inner.strip_suffix('"')?, true)
    } else {
        // A comment after it goes; a space left inside means more than one word.
        let bare = raw.split_once(" #").map_or(raw, |(v, _)| v).trim_end();
        (bare, true)
    };
    let quoted = raw.starts_with(['\'', '"']);
    if text.is_empty() || (!quoted && text.contains(char::is_whitespace)) {
        return None;
    }
    let text = if expand {
        let tilde = match text.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{home}{rest}"),
            _ => text.to_owned(),
        };
        let out = tilde.replace("${HOME}", home).replace("$HOME", home);
        if out.contains(['$', '`', '\\']) {
            return None;
        }
        out
    } else {
        text.to_owned()
    };
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_words_count() {
        let w = |s: &str| word(s, "/home/u");
        assert_eq!(w("~"), Some("/home/u".to_owned()));
        assert_eq!(w("~/a"), Some("/home/u/a".to_owned()));
        assert_eq!(w("~other/a"), Some("~other/a".to_owned()), "not ours to look up");
        assert_eq!(
            w("'$HOME/a'"),
            Some("$HOME/a".to_owned()),
            "single quotes keep it"
        );
        assert_eq!(w("\"${HOME}/a\""), Some("/home/u/a".to_owned()));
        assert_eq!(w("${XDG:-/x}"), None);
        assert_eq!(w("/a b"), None, "two words");
        assert_eq!(w("\"/a\\\"b\""), None);
        assert_eq!(w(""), None);
    }

    #[test]
    fn the_last_plain_export_of_the_name_wins() {
        let text = "export A=/one\nexport AB=/no\nexport\tA=\"$HOME/two\" \nexportA=/x\nexport A=$(pwd)\n";
        assert_eq!(shell_exported(text, "A", "/h"), Some("/h/two".to_owned()));
        assert_eq!(shell_exported(text, "B", "/h"), None);
    }
}
