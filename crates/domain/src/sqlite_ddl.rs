//! Minimal `CREATE TABLE` column-name parser for `SQLite3` `sqlite_master` DDL.
//!
//! Strips `-- ...` and `/* ... */` SQL comments and respects quoted identifiers
//! and string literals so schemas with inline comments (such as Firefox's
//! `loginsL`/`loginsM`) yield exact column positions.

/// Extracts top-level column names from a `CREATE TABLE ... (col1 ..., col2 ...)` statement.
pub(crate) fn parse_create_table_columns(sql: &str) -> Vec<String> {
    let clean = strip_sql_comments(sql);
    let Some(open) = clean.find('(') else {
        return Vec::new();
    };
    let Some(close) = clean.rfind(')') else {
        return Vec::new();
    };
    if close <= open {
        return Vec::new();
    }
    let body = &clean[open + 1..close];
    let mut cols = Vec::new();
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut start = 0usize;
    for (idx, ch) in body.char_indices() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                if let Some(name) = extract_col_name(&body[start..idx]) {
                    cols.push(name);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    if let Some(name) = extract_col_name(&body[start..]) {
        cols.push(name);
    }
    cols
}

/// Strips SQL `-- ...` and `/* ... */` comments outside quoted strings/identifiers.
fn strip_sql_comments(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    let bytes = sql.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
            let ch_len = sql[i..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&sql[i..i + ch_len]);
            i += ch_len;
        } else if b == b'\'' || b == b'"' {
            quote = Some(b);
            out.push(char::from(b));
            i += 1;
        } else if bytes.get(i..i + 2) == Some(b"--") {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            out.push(' ');
        } else if bytes.get(i..i + 2) == Some(b"/*") {
            i += 2;
            while i + 1 < bytes.len() && bytes.get(i..i + 2) != Some(b"*/") {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            out.push(' ');
        } else {
            let ch_len = sql[i..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&sql[i..i + ch_len]);
            i += ch_len;
        }
    }
    out
}

fn extract_col_name(segment: &str) -> Option<String> {
    let trimmed = segment.trim();
    if trimmed.is_empty() {
        return None;
    }
    let first = trimmed.split(|c: char| c.is_whitespace() || c == '(').next()?;
    let upper = first.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "PRIMARY" | "FOREIGN" | "UNIQUE" | "CHECK" | "CONSTRAINT"
    ) {
        return None;
    }
    let unquoted = first.trim_matches(|c| matches!(c, '"' | '`' | '[' | ']' | '\''));
    (!unquoted.is_empty()).then(|| unquoted.to_owned())
}
