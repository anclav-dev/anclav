//! Bounded 64 KiB length-prefixed sub-frames carried inside an authenticated bundle entry.

use std::io::{self, Read, Write};

use anclav_domain::BundleError;

use crate::bundle_crypto::io_to_bundle_err;
use crate::bundle_stream::StreamError;

const MAX_FRAME_BYTES: usize = 64 * 1024;

pub(crate) struct FrameWriter<'a, W: Write>(pub(crate) &'a mut W);

impl<W: Write> FrameWriter<'_, W> {
    pub(crate) fn finish(self) -> io::Result<()> {
        self.0.write_all(&0u32.to_le_bytes())
    }
}

impl<W: Write> Write for FrameWriter<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut offset = 0;
        while offset < buf.len() {
            let take = MAX_FRAME_BYTES.min(buf.len() - offset);
            let len = u32::try_from(take).map_err(|_| io::Error::other("frame length overflow"))?;
            self.0.write_all(&len.to_le_bytes())?;
            self.0.write_all(&buf[offset..offset + take])?;
            offset += take;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

pub(crate) struct FrameReader<'a, R: Read> {
    inner: &'a mut R,
    remaining_in_frame: usize,
    compressed_read: u64,
    max_compressed: u64,
    limit_exceeded: bool,
    done: bool,
}

impl<'a, R: Read> FrameReader<'a, R> {
    pub(crate) fn new(inner: &'a mut R, max_compressed: u64) -> Self {
        Self {
            inner,
            remaining_in_frame: 0,
            compressed_read: 0,
            max_compressed,
            limit_exceeded: false,
            done: false,
        }
    }

    pub(crate) fn finish(mut self, res: Result<(), StreamError>) -> Result<(), StreamError> {
        if self.limit_exceeded {
            return Err(BundleError::TooLarge.into());
        }
        res?;
        let mut sink = [0u8; 64];
        while !self.done {
            let n = self.read(&mut sink).map_err(|e| {
                if self.limit_exceeded {
                    BundleError::TooLarge
                } else {
                    io_to_bundle_err(e)
                }
            })?;
            if n > 0 {
                return Err(BundleError::InvalidPassphraseOrCorrupt.into());
            }
        }
        Ok(())
    }
}

fn bundle_io(err: BundleError) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, err)
}

impl<R: Read> Read for FrameReader<'_, R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.done {
            return Ok(0);
        }
        if self.remaining_in_frame == 0 {
            let mut hdr = [0u8; 4];
            self.inner.read_exact(&mut hdr)?;
            let len = u32::from_le_bytes(hdr) as usize;
            if len == 0 {
                self.done = true;
                return Ok(0);
            }
            if len > MAX_FRAME_BYTES {
                return Err(bundle_io(BundleError::InvalidPassphraseOrCorrupt));
            }
            match self.compressed_read.checked_add(len as u64) {
                Some(next) if next <= self.max_compressed => self.compressed_read = next,
                _ => {
                    self.limit_exceeded = true;
                    return Err(bundle_io(BundleError::TooLarge));
                }
            }
            self.remaining_in_frame = len;
        }
        let want = out.len().min(self.remaining_in_frame);
        let n = self.inner.read(&mut out[..want])?;
        if n == 0 {
            return Err(bundle_io(BundleError::InvalidPassphraseOrCorrupt));
        }
        self.remaining_in_frame -= n;
        Ok(n)
    }
}
