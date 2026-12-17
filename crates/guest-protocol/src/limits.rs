//! Limits of the guest's messages by their type, below the line's own: the
//! tabs are told often and are display only, so a line of them past
//! [`TABS_LINE_MAX`] is left out (the channel goes on), never read.

use std::io::{BufRead, Read};

use serde::Deserialize;

use crate::{GuestMessage, MAX_LINE, WireError};

/// Reads one line, at most [`MAX_LINE`] bytes.
pub(crate) fn recv_line(r: &mut (impl BufRead + ?Sized)) -> Result<Vec<u8>, WireError> {
    let mut line = Vec::new();
    let n = Read::take(&mut *r, MAX_LINE as u64 + 1).read_until(b'\n', &mut line)?;
    if n == 0 {
        return Err(WireError::Closed);
    }
    if n > MAX_LINE {
        return Err(WireError::TooLong);
    }
    Ok(line)
}

/// The longest line of tabs the host reads: a hundred tabs with their titles,
/// addresses and pictures fit well within it.
pub const TABS_LINE_MAX: usize = 1 << 20;

/// A message's type alone; every other field is skipped as it is read.
#[derive(Deserialize)]
struct Kind {
    #[serde(rename = "type")]
    kind: String,
}

/// The guest's next message; `None` for one past its type's limit.
pub fn recv_guest(r: &mut (impl BufRead + ?Sized)) -> Result<Option<GuestMessage>, WireError> {
    let line = recv_line(r)?;
    if line.len() > TABS_LINE_MAX && serde_json::from_slice::<Kind>(&line)?.kind == "tabs" {
        return Ok(None);
    }
    Ok(Some(serde_json::from_slice(&line)?))
}

#[cfg(test)]
mod tests {
    use std::io::BufReader;

    use super::*;
    use crate::send;

    #[test]
    fn a_line_of_tabs_past_its_limit_is_left_out_and_the_channel_goes_on() {
        let big = "x".repeat(TABS_LINE_MAX);
        let mut buf =
            format!(r#"{{"type":"tabs","update":{{"tabs":[{{"title":"{big}","url":"u"}}],"total":1}}}}"#)
                .into_bytes();
        buf.push(b'\n');
        send(&mut buf, &GuestMessage::Ready).unwrap();
        let mut r = BufReader::new(buf.as_slice());
        assert_eq!(recv_guest(&mut r).unwrap(), None, "left out");
        assert_eq!(
            recv_guest(&mut r).unwrap(),
            Some(GuestMessage::Ready),
            "the next one is read"
        );
        // Any other message may be as long as a line allows.
        let mut long = format!(r#"{{"type":"failed","error":"{big}"}}"#).into_bytes();
        long.push(b'\n');
        assert!(matches!(
            recv_guest(&mut BufReader::new(long.as_slice())).unwrap(),
            Some(GuestMessage::Failed { .. })
        ));
        // A malformed oversized tabs line errors right away instead of falling through.
        let mut broken = format!(r#"{{"type":"tabs","update":{{"tabs":[{{"title":"{big}"#).into_bytes();
        broken.push(b'\n');
        assert!(matches!(
            recv_guest(&mut BufReader::new(broken.as_slice())),
            Err(WireError::Json(_))
        ));
    }
}
