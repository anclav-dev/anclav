//! Names typed in any script become paths and ids: one way to spell them in ASCII
//! (`Клиент` → `Klient`) and one way to keep the result unique, for profile ids and
//! project folders alike.

/// `text` spelled in ASCII letters, digits and punctuation.
pub(crate) fn ascii(text: &str) -> String {
    deunicode::deunicode(text)
}

/// Runs of characters `keep` refuses become one '-'; no '-' at either end.
pub(crate) fn dashed(ascii: &str, keep: impl Fn(char) -> bool) -> String {
    let mut out = String::new();
    for c in ascii.chars() {
        if keep(c) {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_owned()
}

/// `base`, `base-2`, `base-3`… the first one `taken` does not hold, each at most
/// `max` bytes long: a suffix replaces the end of a long base. `base` is ASCII.
pub(crate) fn first_free(base: &str, max: usize, taken: impl Fn(&str) -> bool) -> String {
    let mut n = 1_u32;
    loop {
        let suffix = if n == 1 { String::new() } else { format!("-{n}") };
        let head = &base[..base.len().min(max.saturating_sub(suffix.len()))];
        let candidate = format!("{}{suffix}", head.trim_end_matches('-'));
        if !taken(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_script_is_spelled_in_ascii() {
        assert_eq!(ascii("Клиент"), "Klient");
        assert_eq!(
            dashed(&ascii("мой проект!"), |c| c.is_ascii_alphanumeric()),
            "moi-proekt"
        );
        assert_eq!(dashed("--a  b--", |c| c.is_ascii_alphanumeric()), "a-b");
    }

    #[test]
    fn a_taken_name_gets_the_next_number() {
        let taken = ["web", "web-2"];
        assert_eq!(first_free("web", 10, |n| taken.contains(&n)), "web-3");
        assert_eq!(first_free("abcdef-gh", 7, |_| false), "abcdef");
        assert_eq!(first_free("abcdefgh", 7, |n| n == "abcdefg"), "abcde-2");
    }
}
