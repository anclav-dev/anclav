//! One-way port bridge framing over vsock (`PORT_FORWARD_PORT`, ADR 0023).
//!
//! Each host-initiated stream carries a 2-byte big-endian target TCP port, and
//! the guest answers with a 1-byte status (`PORT_ACK_OK` or `PORT_ACK_REFUSED`)
//! before both sides splice raw TCP bytes.

use std::io::{self, Read, Write};

pub use anclav_domain::GuestPort;

/// vsock port in the guest that accepts host-initiated port-forward streams.
pub const PORT_FORWARD_PORT: u32 = 7004;
/// Guest connected to the loopback target and is ready to splice raw TCP bytes.
pub const PORT_ACK_OK: u8 = 0;
/// Guest refused or could not reach the target loopback port.
pub const PORT_ACK_REFUSED: u8 = 1;

/// Writes the 2-byte big-endian target TCP port header.
pub fn write_target_port(w: &mut impl Write, port: u16) -> io::Result<()> {
    w.write_all(&port.to_be_bytes())?;
    w.flush()
}

/// Reads the 2-byte big-endian target TCP port header.
pub fn read_target_port(r: &mut impl Read) -> io::Result<u16> {
    let mut buf = [0u8; 2];
    r.read_exact(&mut buf)?;
    Ok(u16::from_be_bytes(buf))
}

/// Writes the 1-byte connect status (`0` = connected, `1` = refused/unreachable).
pub fn write_connect_ack(w: &mut impl Write, ok: bool) -> io::Result<()> {
    let status = if ok { PORT_ACK_OK } else { PORT_ACK_REFUSED };
    w.write_all(&[status])?;
    w.flush()
}

/// Reads the 1-byte connect status (`true` only on [`PORT_ACK_OK`]).
pub fn read_connect_ack(r: &mut impl Read) -> io::Result<bool> {
    let mut buf = [0u8; 1];
    r.read_exact(&mut buf)?;
    Ok(buf[0] == PORT_ACK_OK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_port_and_ack_round_trip() {
        let mut buf = Vec::new();
        write_target_port(&mut buf, 5173).unwrap();
        assert_eq!(buf, [0x14, 0x35]);
        assert_eq!(read_target_port(&mut buf.as_slice()).unwrap(), 5173);

        let mut ack = Vec::new();
        write_connect_ack(&mut ack, true).unwrap();
        write_connect_ack(&mut ack, false).unwrap();
        assert_eq!(ack, [PORT_ACK_OK, PORT_ACK_REFUSED]);
        let mut slice = ack.as_slice();
        assert!(read_connect_ack(&mut slice).unwrap());
        assert!(!read_connect_ack(&mut slice).unwrap());
    }
}
