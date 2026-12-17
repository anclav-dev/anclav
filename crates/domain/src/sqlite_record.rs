//! The record format inside a `SQLite3` B-tree cell: varints, the serial
//! types of a record's header, and its column values.

use super::SqlValue;

pub(super) fn read_varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut val = 0u64;
    for i in 0..9 {
        let b = *buf.get(*pos)?;
        *pos += 1;
        if i == 8 {
            val = (val << 8) | u64::from(b);
            return Some(val);
        }
        val = (val << 7) | u64::from(b & 0x7f);
        if b & 0x80 == 0 {
            return Some(val);
        }
    }
    Some(val)
}

pub(super) fn parse_record(payload: &[u8]) -> Option<Vec<SqlValue>> {
    let mut hdr_pos = 0;
    let hdr_len = usize::try_from(read_varint(payload, &mut hdr_pos)?).ok()?;
    if hdr_len > payload.len() || hdr_len < hdr_pos {
        return None;
    }
    let mut serials = Vec::new();
    while hdr_pos < hdr_len {
        serials.push(read_varint(payload, &mut hdr_pos)?);
    }

    let mut body_pos = hdr_len;
    let mut cols = Vec::with_capacity(serials.len());
    for st in serials {
        let val = match st {
            0 => SqlValue::Null,
            1 => SqlValue::Int(read_signed_be(payload, &mut body_pos, 1)?),
            2 => SqlValue::Int(read_signed_be(payload, &mut body_pos, 2)?),
            3 => SqlValue::Int(read_signed_be(payload, &mut body_pos, 3)?),
            4 => SqlValue::Int(read_signed_be(payload, &mut body_pos, 4)?),
            5 => SqlValue::Int(read_signed_be(payload, &mut body_pos, 6)?),
            6 => SqlValue::Int(read_signed_be(payload, &mut body_pos, 8)?),
            7 => {
                body_pos = body_pos.checked_add(8)?;
                if body_pos > payload.len() {
                    return None;
                }
                SqlValue::Other
            }
            8 => SqlValue::Int(0),
            9 => SqlValue::Int(1),
            n if n >= 12 && n % 2 == 0 => {
                let len = usize::try_from((n - 12) / 2).ok()?;
                let slice = payload.get(body_pos..body_pos.checked_add(len)?)?;
                body_pos += len;
                SqlValue::Blob(slice.to_vec())
            }
            n if n >= 13 && n % 2 == 1 => {
                let len = usize::try_from((n - 13) / 2).ok()?;
                let slice = payload.get(body_pos..body_pos.checked_add(len)?)?;
                body_pos += len;
                SqlValue::Text(String::from_utf8_lossy(slice).into_owned())
            }
            _ => return None,
        };
        cols.push(val);
    }
    Some(cols)
}

fn read_signed_be(buf: &[u8], pos: &mut usize, width: usize) -> Option<i64> {
    let slice = buf.get(*pos..pos.checked_add(width)?)?;
    *pos += width;
    let sign_extend = (slice[0] & 0x80) != 0;
    let mut acc: u64 = if sign_extend { u64::MAX } else { 0 };
    for &b in slice {
        acc = (acc << 8) | u64::from(b);
    }
    Some(acc.cast_signed())
}

pub(super) fn be_u16(buf: &[u8], off: usize) -> Option<u16> {
    let s = buf.get(off..off.checked_add(2)?)?;
    Some(u16::from_be_bytes([s[0], s[1]]))
}

pub(super) fn be_u32(buf: &[u8], off: usize) -> Option<u32> {
    let s = buf.get(off..off.checked_add(4)?)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}
