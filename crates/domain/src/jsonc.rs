//! JSONC: JSON with comments and trailing commas, as `OpenCode`, Copilot and
//! other programs' settings files allow. Read by `jsonc-parser` straight into
//! serde, so a comment is a token boundary like whitespace (`1/*x*/2` is two
//! values and an error, never `12`) and nothing is cut out of the text first.

use jsonc_parser::ParseOptions;
use serde::de::DeserializeOwned;

/// What JSONC adds to JSON and nothing more: no JSON5 (single quotes, bare
/// keys, hex or non-finite numbers, missing commas), so a file is read the way
/// the programs that write it read it.
const JSONC: ParseOptions = ParseOptions {
    allow_comments: true,
    allow_trailing_commas: true,
    allow_loose_object_property_names: false,
    allow_missing_commas: false,
    allow_single_quoted_strings: false,
    allow_hexadecimal_numbers: false,
    allow_unary_plus_numbers: false,
    allow_bare_decimal_point_numbers: false,
    allow_non_finite_numbers: false,
    allow_extended_string_escapes: false,
};

/// Reads JSONC `text` as `T`; `None` when it is not valid JSONC or not a `T`.
pub fn from_jsonc<T: DeserializeOwned>(text: &str) -> Option<T> {
    jsonc_parser::parse_to_serde_value(text, &JSONC).ok()
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, Value, json};

    use super::*;

    #[test]
    fn comments_and_trailing_commas_are_read() {
        let text = "// head\n{\n  \"a\": 1, /* mid */\n  \"b\": [1, 2,],\n} // tail\n";
        assert_eq!(from_jsonc::<Value>(text), Some(json!({"a": 1, "b": [1, 2]})));
    }

    #[test]
    fn a_block_comment_never_joins_the_tokens_around_it() {
        assert_eq!(from_jsonc::<Value>("{\"a\": 1/*x*/2}"), None);
        assert_eq!(from_jsonc::<Value>("[1/*x*/2]"), None);
        assert_eq!(from_jsonc::<Value>("{\"a\": 1/*x*/}"), Some(json!({"a": 1})));
    }

    #[test]
    fn comment_markers_inside_strings_stay_text() {
        let text = r#"{"url": "https://example.com/*not*/", "q": "a \" // b"}"#;
        assert_eq!(
            from_jsonc::<Value>(text),
            Some(json!({"url": "https://example.com/*not*/", "q": "a \" // b"}))
        );
    }

    #[test]
    fn json5_extensions_and_broken_text_are_refused() {
        let refused = [
            "{a: 1}",
            "{'a': 1}",
            "{\"a\": 0x10}",
            "{\"a\": 1 \"b\": 2}",
            "{\"a\": 1",
            "{\"a\": 1} {}",
            "/* open",
        ];
        for text in refused {
            assert_eq!(from_jsonc::<Value>(text), None, "{text}");
        }
    }

    #[test]
    fn reads_into_a_typed_shape() {
        let map: Map<String, Value> = from_jsonc("{\"k\": true, // c\n}").unwrap();
        assert_eq!(map.get("k"), Some(&Value::Bool(true)));
        assert_eq!(from_jsonc::<Map<String, Value>>("[1]"), None);
    }
}
