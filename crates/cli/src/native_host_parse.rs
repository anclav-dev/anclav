//! JSON request parsers for `anclav native-host` (`transfer` and `stage_transfer`).

use anclav_app::{DeviceHints, SessionTransferRequest, TransferCookie};
use anclav_domain::{ProfileId, SameSite};
use anyhow::{Context, Result, bail};
use serde_json::Value;

/// Latest valid cookie expiry timestamp (end of year 9999), matching `anclav_domain`.
#[allow(clippy::cast_precision_loss, reason = "exact: below 2^53")]
const EXPIRY_MAX_F64: f64 = 253_402_300_799.0;

/// Parsed payload for `op: "stage_transfer"`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StageTransferRequest {
    pub url: Option<String>,
    pub cookies: Vec<TransferCookie>,
    pub hints: Option<DeviceHints>,
    pub preferred_profile_id: Option<String>,
}

pub(crate) fn parse_transfer_request(msg: &Value) -> Result<SessionTransferRequest> {
    let raw_id = msg
        .get("profileId")
        .and_then(Value::as_str)
        .context("missing \"profileId\"")?;
    let profile_id = ProfileId::try_from(raw_id)?;
    let (url, cookies, hints) = parse_common_payload(msg)?;
    let align_fingerprint = msg
        .get("alignFingerprint")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(SessionTransferRequest {
        profile_id,
        url,
        cookies,
        hints,
        align_fingerprint,
    })
}

pub(crate) fn parse_stage_request(msg: &Value) -> Result<StageTransferRequest> {
    let (url, cookies, hints) = parse_common_payload(msg)?;
    let preferred_profile_id = match msg.get("profileId") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.trim().is_empty() => None,
        Some(Value::String(s)) => Some(ProfileId::try_from(s.as_str())?.as_str().to_owned()),
        Some(_) => bail!("invalid \"profileId\" field"),
    };
    Ok(StageTransferRequest {
        url,
        cookies,
        hints,
        preferred_profile_id,
    })
}

fn parse_common_payload(msg: &Value) -> Result<(Option<String>, Vec<TransferCookie>, Option<DeviceHints>)> {
    let url = match msg.get("url") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => bail!("invalid \"url\" field"),
    };
    let cookies = match msg.get("cookies") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items.iter().map(parse_cookie).collect::<Result<Vec<_>>>()?,
        Some(_) => bail!("invalid \"cookies\" field"),
    };
    let hints = match msg.get("hints") {
        None | Some(Value::Null) => None,
        Some(v) => Some(parse_hints(v)?),
    };
    Ok((url, cookies, hints))
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "checked within 0..=EXPIRY_MAX_F64"
)]
fn parse_cookie(v: &Value) -> Result<TransferCookie> {
    let str_field = |k: &str| v.get(k).and_then(Value::as_str);
    let bool_field = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);

    let domain = str_field("domain").context("cookie missing \"domain\"")?;
    let name = str_field("name").context("cookie missing \"name\"")?;
    let value = str_field("value").context("cookie missing \"value\"")?;
    let path = str_field("path").unwrap_or("/");
    let host_only = v
        .get("hostOnly")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| !domain.starts_with('.'));
    let session = bool_field("session");
    let expiry = if session {
        None
    } else {
        v.get("expirationDate")
            .or_else(|| v.get("expires"))
            .and_then(Value::as_f64)
            .filter(|e| *e > 0.0 && *e <= EXPIRY_MAX_F64)
            .map(|e| e as i64)
    };
    let same_site = match str_field("sameSite").map(str::to_ascii_lowercase).as_deref() {
        Some("no_restriction" | "none") => SameSite::None,
        Some("lax") => SameSite::Lax,
        Some("strict") => SameSite::Strict,
        _ => SameSite::Unset,
    };

    Ok(TransferCookie {
        domain: domain.to_owned(),
        host_only,
        path: path.to_owned(),
        name: name.to_owned(),
        value: value.to_owned(),
        expiry,
        session,
        secure: bool_field("secure"),
        http_only: bool_field("httpOnly"),
        same_site,
    })
}

fn parse_hints(v: &Value) -> Result<DeviceHints> {
    if !v.is_object() {
        bail!("invalid \"hints\" object");
    }
    let language = v.get("language").and_then(Value::as_str).map(str::to_owned);
    let timezone = v.get("timezone").and_then(Value::as_str).map(str::to_owned);
    let screen = v.get("screen").and_then(parse_screen_hint);
    let cores = v
        .get("cores")
        .or_else(|| v.get("hardwareConcurrency"))
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok());
    let os = v.get("os").and_then(Value::as_str).map(str::to_owned);
    let user_agent = v.get("userAgent").and_then(Value::as_str).map(str::to_owned);
    Ok(DeviceHints {
        language,
        timezone,
        screen,
        cores,
        os,
        user_agent,
    })
}

fn parse_screen_hint(v: &Value) -> Option<(u16, u16)> {
    if let Some(arr) = v.as_array()
        && arr.len() == 2
    {
        let w = arr[0].as_u64().and_then(|n| u16::try_from(n).ok())?;
        let h = arr[1].as_u64().and_then(|n| u16::try_from(n).ok())?;
        return Some((w, h));
    }
    let w = v.get("width")?.as_u64().and_then(|n| u16::try_from(n).ok())?;
    let h = v.get("height")?.as_u64().and_then(|n| u16::try_from(n).ok())?;
    Some((w, h))
}
