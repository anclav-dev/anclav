//! JSON serialization and metadata extraction for structured cookie bundles
//! and browser/device fingerprint snapshots.

use serde_json::{Map, Value, json};

use super::super::cookies::{Cookie, CookieFormat, cookie_file, cookie_json_value};
use super::{BrowserDeviceSnapshot, CookieExportFormat, ImportedFingerprint, SESSION_BUNDLE_VERSION};

const FINGERPRINT_TEXT_MAX: usize = 256;

/// Formats cookies for export as JSON, Netscape `cookies.txt`, or a structured
/// session bundle (optionally including browser + device fingerprint metadata).
pub fn format_cookie_export(
    cookies: &[Cookie],
    format: CookieExportFormat,
    snapshot: Option<&BrowserDeviceSnapshot>,
) -> String {
    match format {
        CookieExportFormat::Json => cookie_file(cookies, CookieFormat::Json),
        CookieExportFormat::Netscape => cookie_file(cookies, CookieFormat::Netscape),
        CookieExportFormat::Bundle => {
            let list: Vec<Value> = cookies.iter().map(cookie_json_value).collect();
            let mut root = Map::new();
            root.insert("version".into(), json!(SESSION_BUNDLE_VERSION));
            root.insert("cookies".into(), Value::Array(list));
            if let Some(snap) = snapshot {
                root.insert("browser".into(), browser_json(snap));
                root.insert("device".into(), device_json(snap));
            }
            let mut text = serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_default();
            text.push('\n');
            text
        }
    }
}

/// Formats a secret-free browser & device snapshot as pretty JSON for clipboard copy.
pub fn format_device_snapshot_json(snapshot: &BrowserDeviceSnapshot) -> String {
    let obj = json!({
        "browser": browser_json(snapshot),
        "device": device_json(snapshot),
    });
    let mut text = serde_json::to_string_pretty(&obj).unwrap_or_default();
    text.push('\n');
    text
}

pub(super) fn extract_fingerprint(root: &Value) -> Option<ImportedFingerprint> {
    let browser = root
        .get("browser")
        .or_else(|| root.get("fingerprint"))
        .or_else(|| root.get("hints"));
    let device = root.get("device");
    if browser.is_none() && device.is_none() {
        return None;
    }
    let b = browser.unwrap_or(&Value::Null);
    let d = device.unwrap_or(&Value::Null);
    let fp = ImportedFingerprint {
        os: clean_str(b.get("os").or_else(|| d.get("os"))),
        user_agent: clean_str(b.get("userAgent").or_else(|| b.get("user_agent"))),
        screen: b.get("screen").and_then(parse_screen),
        timezone: clean_str(b.get("timezone").or_else(|| d.get("timezone"))),
        locale: clean_str(
            b.get("locale")
                .or_else(|| b.get("language"))
                .or_else(|| d.get("locale")),
        ),
        cores: b
            .get("cores")
            .or_else(|| b.get("hardwareConcurrency"))
            .and_then(Value::as_u64)
            .and_then(|n| u8::try_from(n).ok())
            .filter(|&n| n > 0),
        webgl_vendor: clean_str(b.get("webglVendor").or_else(|| b.get("webgl_vendor"))),
        webgl_renderer: clean_str(b.get("webglRenderer").or_else(|| b.get("webgl_renderer"))),
        exit_country: clean_str(d.get("exitCountry").or_else(|| b.get("exitCountry"))),
    };
    (!fp.is_empty()).then_some(fp)
}

fn browser_json(s: &BrowserDeviceSnapshot) -> Value {
    json!({
        "os": s.os,
        "userAgent": s.user_agent,
        "screen": [s.screen.0, s.screen.1],
        "availScreen": [s.avail_screen.0, s.avail_screen.1],
        "timezone": s.timezone,
        "locale": s.locale,
        "languages": s.languages,
        "cores": s.cores,
        "webglVendor": s.webgl_vendor,
        "webglRenderer": s.webgl_renderer,
    })
}

fn device_json(s: &BrowserDeviceSnapshot) -> Value {
    json!({
        "hostname": s.hostname,
        "arch": s.arch,
        "exitCountry": s.exit_country,
    })
}

fn clean_str(v: Option<&Value>) -> Option<String> {
    let raw = v?.as_str()?.trim();
    if raw.is_empty() || raw.chars().any(char::is_control) {
        return None;
    }
    Some(raw.chars().take(FINGERPRINT_TEXT_MAX).collect())
}

fn parse_screen(v: &Value) -> Option<(u16, u16)> {
    if let Some(arr) = v.as_array()
        && arr.len() == 2
    {
        let w = arr[0].as_u64().and_then(|n| u16::try_from(n).ok())?;
        let h = arr[1].as_u64().and_then(|n| u16::try_from(n).ok())?;
        return (w > 0 && h > 0).then_some((w, h));
    }
    let w = v.get("width")?.as_u64().and_then(|n| u16::try_from(n).ok())?;
    let h = v.get("height")?.as_u64().and_then(|n| u16::try_from(n).ok())?;
    (w > 0 && h > 0).then_some((w, h))
}
