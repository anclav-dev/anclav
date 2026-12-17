//! Minimal `CREATE TABLE` parser for `SQLite3` `sqlite_master` DDL: column
//! names and which one, if any, is the rowid.
//!
//! Strips `-- ...` and `/* ... */` SQL comments and respects quoted identifiers
//! and string literals so schemas with inline comments (such as Firefox's
//! `loginsL`/`loginsM`) yield exact column positions.

/// What a `CREATE TABLE` statement says that reading its rows needs.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct TableDdl {
    /// Column names, in record order.
    pub columns: Vec<String>,
    /// The column that is an alias for the rowid (`INTEGER PRIMARY KEY`): its
    /// value is the cell's rowid, and the record holds NULL in its place.
    pub rowid_alias: Option<usize>,
}

/// Reads the top-level column definitions of `CREATE TABLE ... (col1 ..., ...)`.
pub(crate) fn parse_create_table(sql: &str) -> TableDdl {
    let clean = strip_sql_comments(sql);
    let (Some(open), Some(close)) = (clean.find('('), clean.rfind(')')) else {
        return TableDdl::default();
    };
    if close <= open {
        return TableDdl::default();
    }
    let without_rowid = words(&clean[close + 1..])
        .windows(2)
        .any(|w| w == ["WITHOUT", "ROWID"]);
    let mut ddl = TableDdl::default();
    let mut integer_columns = Vec::new();
    let mut table_key: Option<Vec<String>> = None;
    for segment in top_level_segments(&clean[open + 1..close]) {
        let segment_words = words(segment);
        if let Some(name) = extract_col_name(segment) {
            // `INTEGER PRIMARY KEY` (declared type exactly INTEGER) aliases the
            // rowid; `INTEGER PRIMARY KEY DESC` is SQLite's documented exception.
            let integer = segment_words.get(1).is_some_and(|t| t == "INTEGER")
                && segment_words.get(2).is_none_or(|t| !is_type_word(t));
            if integer {
                integer_columns.push(ddl.columns.len());
                if let Some(key) = segment_words.windows(2).position(|w| w == ["PRIMARY", "KEY"])
                    && segment_words.get(key + 2).is_none_or(|t| t != "DESC")
                {
                    ddl.rowid_alias = Some(ddl.columns.len());
                }
            }
            ddl.columns.push(name);
        } else if segment_words.windows(2).any(|w| w == ["PRIMARY", "KEY"]) {
            table_key = Some(key_columns(segment));
        }
    }
    if let Some(key) = table_key.filter(|k| k.len() == 1) {
        ddl.rowid_alias = ddl
            .columns
            .iter()
            .position(|c| c.eq_ignore_ascii_case(&key[0]))
            .filter(|i| integer_columns.contains(i));
    }
    if without_rowid {
        ddl.rowid_alias = None;
    }
    ddl
}

/// The comma-separated pieces of a column list, outside parentheses and quotes.
fn top_level_segments(body: &str) -> Vec<&str> {
    let mut segments = Vec::new();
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
            '\'' | '"' | '`' => quote = Some(ch),
            '[' => quote = Some(']'),
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                segments.push(&body[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    segments.push(&body[start..]);
    segments
}

/// Upper-cased words, parentheses and commas taken as separators.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ','))
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_uppercase)
        .collect()
}

/// Whether `word` continues a type name (`INTEGER UNSIGNED`) rather than
/// starting a column constraint.
fn is_type_word(word: &str) -> bool {
    !matches!(
        word,
        "PRIMARY"
            | "NOT"
            | "NULL"
            | "UNIQUE"
            | "CHECK"
            | "DEFAULT"
            | "COLLATE"
            | "REFERENCES"
            | "GENERATED"
            | "AS"
            | "CONSTRAINT"
    )
}

/// The column names of a `PRIMARY KEY (a, b)` table constraint.
fn key_columns(segment: &str) -> Vec<String> {
    let inner = match (segment.find('('), segment.rfind(')')) {
        (Some(open), Some(close)) if open < close => &segment[open + 1..close],
        _ => "",
    };
    top_level_segments(inner)
        .into_iter()
        .filter_map(extract_col_name)
        .collect()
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
