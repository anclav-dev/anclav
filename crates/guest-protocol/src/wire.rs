//! Wire framing and protocol-13 hello capability negotiation for the guest channel.

use std::io::{BufRead, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{GuestMessage, MAX_LINE, limits};

/// Optional protocol-13 guest capabilities advertised alongside [`GuestMessage::Hello`].
/// Older guests omit these fields, so every capability defaults to `false`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestCapabilities {
    #[serde(default)]
    pub computer_tools: bool,
    #[serde(default)]
    pub harness_stage: bool,
    #[serde(default)]
    pub browser_addon: bool,
}

impl GuestCapabilities {
    pub const ALL: Self = Self {
        computer_tools: true,
        harness_stage: true,
        browser_addon: true,
    };
}

/// Sends [`GuestMessage::Hello`] augmented with optional [`GuestCapabilities`] on the
/// same JSON object (silently ignored by older hosts).
pub fn send_hello(
    w: &mut impl Write,
    hello: &GuestMessage,
    caps: GuestCapabilities,
) -> Result<(), WireError> {
    let mut val = serde_json::to_value(hello)?;
    if let (Some(obj), serde_json::Value::Object(extra)) = (val.as_object_mut(), serde_json::to_value(caps)?)
    {
        obj.extend(extra);
    }
    send(w, &val)
}

/// Reads the guest's initial message line along with any optional [`GuestCapabilities`]
/// fields (all `false` for older protocol-13 guests).
pub fn recv_hello(r: &mut (impl BufRead + ?Sized)) -> Result<(GuestMessage, GuestCapabilities), WireError> {
    let line = limits::recv_line(r)?;
    let message: GuestMessage = serde_json::from_slice(&line)?;
    let caps = if matches!(message, GuestMessage::Hello { .. }) {
        serde_json::from_slice(&line).unwrap_or_default()
    } else {
        GuestCapabilities::default()
    };
    Ok((message, caps))
}

#[derive(Debug, Error)]
pub enum WireError {
    #[error("connection closed")]
    Closed,
    #[error("line longer than {MAX_LINE} bytes")]
    TooLong,
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("bad message: {0}")]
    Json(#[from] serde_json::Error),
}

/// Writes one message as a JSON line.
pub fn send<T: Serialize>(w: &mut impl Write, msg: &T) -> Result<(), WireError> {
    let mut line = serde_json::to_vec(msg)?;
    line.push(b'\n');
    w.write_all(&line)?;
    w.flush()?;
    Ok(())
}

/// Reads one JSON line.
pub fn recv<T: DeserializeOwned>(r: &mut (impl BufRead + ?Sized)) -> Result<T, WireError> {
    Ok(serde_json::from_slice(&limits::recv_line(r)?)?)
}
