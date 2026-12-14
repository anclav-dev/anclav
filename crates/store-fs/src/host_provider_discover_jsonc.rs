//! JSONC comment and trailing-comma stripper for `OpenCode` configuration files.

/// Strips `//` line comments, `/* */` block comments, and trailing commas before
/// `}` / `]` while preserving string literals and UTF-8 sequences.
pub(super) fn strip_jsonc(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut no_comments = String::with_capacity(input.len());
    let mut i = 0;
    let mut in_string = false;
    while i < bytes.len() {
        let ch = bytes[i];
        if in_string {
            let next = input[i..].chars().next().unwrap_or(' ');
            no_comments.push(next);
            if ch == b'\\' && i + 1 < bytes.len() {
                i += 1;
                let esc = input[i..].chars().next().unwrap_or(' ');
                no_comments.push(esc);
                i += esc.len_utf8();
                continue;
            }
            if ch == b'"' {
                in_string = false;
            }
            i += next.len_utf8();
            continue;
        }
        if ch == b'"' {
            in_string = true;
            no_comments.push('"');
            i += 1;
        } else if ch == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if ch == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
        } else {
            let next = input[i..].chars().next().unwrap_or(' ');
            no_comments.push(next);
            i += next.len_utf8();
        }
    }
    strip_trailing_commas(&no_comments)
}

fn strip_trailing_commas(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut in_string = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            out.push(c);
            if c == '\\' && i + 1 < chars.len() {
                i += 1;
                out.push(chars[i]);
            } else if c == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_string = true;
            out.push(c);
        } else if c == ',' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() && matches!(chars[j], '}' | ']') {
                i += 1;
                continue;
            }
            out.push(c);
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}
