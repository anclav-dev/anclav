//! A child's pipe read or written within a deadline: set not to block, and
//! waited on with `poll`, so a child that stops reading or writing holds up its
//! job until the deadline at most.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::AsFd;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use rustix::event::{PollFd, PollFlags, Timespec, poll};

use crate::work::Deadline;

/// Once a chunk has bytes, how long more it waits to fill before it goes.
const FILL_WAIT: Duration = Duration::from_millis(200);

pub fn nonblocking(fd: impl AsFd) -> io::Result<()> {
    rustix::io::ioctl_fionbio(fd, true).map_err(Into::into)
}

/// Waits until `fd` is ready for `flags` or `wait` passed: false then.
fn ready(fd: impl AsFd, flags: PollFlags, wait: Duration) -> io::Result<bool> {
    let timeout = Timespec::try_from(wait).map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
    let mut fds = [PollFd::new(&fd, flags)];
    loop {
        match poll(&mut fds, Some(&timeout)) {
            Ok(n) => return Ok(n > 0),
            Err(rustix::io::Errno::INTR) => {}
            Err(e) => return Err(e.into()),
        }
    }
}

/// Up to `max` bytes of `pipe`, and whether it ended. With nothing to read it
/// waits up to the deadline; with some, a little more for a full chunk.
pub fn read_chunk(pipe: &mut (impl Read + AsFd), max: usize, deadline: &Deadline) -> Result<(Vec<u8>, bool)> {
    let mut buf = vec![0; max];
    let mut have = 0;
    let mut fill_by: Option<Instant> = None;
    while have < max {
        match pipe.read(&mut buf[have..]) {
            Ok(0) => {
                buf.truncate(have);
                return Ok((buf, true));
            }
            Ok(n) => {
                have += n;
                fill_by.get_or_insert_with(|| Instant::now() + FILL_WAIT);
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                let left = deadline.left();
                let wait = match (fill_by, left) {
                    (Some(by), Ok(left)) => by.saturating_duration_since(Instant::now()).min(left),
                    (Some(_), Err(_)) => Duration::ZERO,
                    (None, left) => left?,
                };
                if !ready(&*pipe, PollFlags::IN, wait)? && have > 0 {
                    break;
                }
            }
            Err(e) => return Err(e.into()),
        }
    }
    buf.truncate(have);
    Ok((buf, false))
}

/// A line of at most `max` bytes, without its newline.
pub fn read_line(pipe: &mut (impl Read + AsFd), max: usize, deadline: &Deadline) -> Result<Vec<u8>> {
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        match pipe.read(&mut byte) {
            Ok(0) => bail!("the child ended before its line"),
            Ok(_) if byte[0] == b'\n' => return Ok(line),
            Ok(_) if line.len() >= max => bail!("the child's line is too long"),
            Ok(_) => line.push(byte[0]),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                ready(&*pipe, PollFlags::IN, deadline.left()?)?;
            }
            Err(e) => return Err(e.into()),
        }
    }
}

/// Writes all of `bytes` by the deadline.
pub fn write_all(pipe: &mut (impl Write + AsFd), mut bytes: &[u8], deadline: &Deadline) -> Result<()> {
    while !bytes.is_empty() {
        match pipe.write(bytes) {
            Ok(0) => bail!("the child stopped reading"),
            Ok(n) => bytes = &bytes[n..],
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                ready(&*pipe, PollFlags::OUT, deadline.left()?)?;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;

    #[test]
    fn a_chunk_goes_with_what_came_and_a_silent_pipe_times_out() {
        let (mut a, mut b) = UnixStream::pair().unwrap();
        nonblocking(&a).unwrap();
        b.write_all(b"some").unwrap();
        let deadline = Deadline::after(Duration::from_secs(5));
        let (bytes, end) = read_chunk(&mut a, 1 << 20, &deadline).unwrap();
        assert_eq!((bytes.as_slice(), end), (&b"some"[..], false));
        let short = Deadline::after(Duration::from_millis(50));
        let late = read_chunk(&mut a, 16, &short).unwrap_err();
        assert!(late.downcast_ref::<crate::work::TimedOut>().is_some());
        b.write_all(b"line\nrest").unwrap();
        assert_eq!(read_line(&mut a, 64, &deadline).unwrap(), b"line");
        drop(b);
        let (rest, end) = read_chunk(&mut a, 16, &deadline).unwrap();
        assert_eq!((rest.as_slice(), end), (&b"rest"[..], true));
    }
}
