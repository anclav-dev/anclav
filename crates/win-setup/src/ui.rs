#![cfg_attr(not(windows), allow(dead_code))]
//! Embeds and hydrates the Carbon dark HTML/CSS/JS installer UI.

use serde::Serialize;

use crate::i18n;
use crate::state::SetupContext;

const TEMPLATE: &str = include_str!("ui.html");
const PLACEHOLDER: &str = "/*__INITIAL_STATE__*/{}";

#[derive(Serialize)]
struct InitialPayload<'a> {
    ctx: &'a SetupContext,
    strings: serde_json::Value,
    langs: &'static [&'static str],
}

/// Safely serializes a value for embedding inside an inline `<script>` tag or `evaluate_script`.
pub(crate) fn safe_inline_json<T: Serialize>(value: &T) -> String {
    let raw = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_owned());
    raw.replace("</", "<\\/")
        .replace("<!--", "\\u003c!--")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// Renders the complete single-page HTML document with initial context and translations.
pub fn render_html(ctx: &SetupContext) -> String {
    let payload = InitialPayload {
        ctx,
        strings: i18n::strings_value(&ctx.lang),
        langs: i18n::supported_langs(),
    };
    TEMPLATE.replace(PLACEHOLDER, &safe_inline_json(&payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_json_escapes_script_close_and_line_separators() {
        let s = safe_inline_json(&"<!--</script>\u{2028}\u{2029}");
        assert!(!s.contains("</script>") && !s.contains("<!--"));
        assert!(s.contains("<\\/script>"));
        assert!(s.contains("\\u003c!--"));
        assert!(s.contains("\\u2028"));
        assert!(s.contains("\\u2029"));
    }
}
