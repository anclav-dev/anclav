//! A shell's recent output, kept for a window that takes the shell over: the
//! last [`PAST_BYTES`] at most, from a clean start where one is near.
//!
//! Full-screen programs and progress bars write for hours without a line end.
//! Cutting the buffer by each chunk's size and looking for a line end after
//! the cut read most of the megabyte on every chunk; it is cut by [`TRIM`] at
//! once instead, and a clean start is looked for only within [`CUT_SEARCH`].

use std::collections::VecDeque;

/// Recent output kept for window handoff.
pub const PAST_BYTES: usize = 1024 * 1024;
/// A full buffer is cut this far below [`PAST_BYTES`], so the next cut comes
/// only after this much more output.
pub const TRIM: usize = 64 * 1024;
/// How far past the cut a line's or an escape sequence's start is looked for.
const CUT_SEARCH: usize = 16 * 1024;
const ESC: u8 = 0x1b;

/// Keeps `past` within [`PAST_BYTES`].
pub fn trim(past: &mut VecDeque<u8>) {
    if past.len() <= PAST_BYTES {
        return;
    }
    let over = past.len() - (PAST_BYTES - TRIM);
    let cut = over + clean_start(past.range(over..).copied());
    past.drain(..cut.min(past.len()));
}

/// How many of `bytes` to drop so what is kept starts cleanly: through the
/// first line end, else up to the first escape sequence (a cut sequence would
/// show as garbage), else none. Looks at [`CUT_SEARCH`] bytes at most.
fn clean_start(bytes: impl IntoIterator<Item = u8>) -> usize {
    let mut escape = None;
    for (at, b) in bytes.into_iter().take(CUT_SEARCH).enumerate() {
        match b {
            b'\n' => return at + 1,
            ESC if escape.is_none() => escape = Some(at),
            _ => {}
        }
    }
    escape.unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clean_start_is_a_line_then_an_escape_and_is_looked_for_nearby_only() {
        assert_eq!(clean_start(*b"ab\x1b[0mcd\nef"), 9);
        assert_eq!(clean_start(*b"ab\x1b[0mcd"), 2);
        assert_eq!(clean_start(*b"abcd"), 0);
        let mut looked = 0;
        let far = std::iter::repeat_n(b'x', PAST_BYTES).inspect(|_| looked += 1);
        assert_eq!(clean_start(far.chain([b'\n'])), 0);
        assert_eq!(looked, CUT_SEARCH);
    }

    #[test]
    fn a_full_past_is_cut_by_a_trim_from_a_clean_start() {
        let mut past: VecDeque<u8> = std::iter::repeat_n(b'x', PAST_BYTES).collect();
        trim(&mut past);
        assert_eq!(past.len(), PAST_BYTES, "not over yet");
        past[TRIM + 10] = b'\n';
        past[TRIM + 11] = b'y';
        past.extend(*b"zzzzz");
        trim(&mut past);
        assert_eq!(past.front(), Some(&b'y'));
        assert_eq!(past.len(), PAST_BYTES + 5 - (TRIM + 11));
        past.clear();
        past.extend(std::iter::repeat_n(b'x', PAST_BYTES + 1));
        trim(&mut past);
        assert_eq!(
            past.len(),
            PAST_BYTES - TRIM,
            "no clean start nearby: cut where it falls"
        );
    }
}
