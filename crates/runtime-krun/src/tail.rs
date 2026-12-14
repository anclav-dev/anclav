//! A log file read a piece at a time: each read returns the whole lines appended
//! since the one before, so following a growing log costs what it grew by. A
//! file that was replaced (moved aside for a new one) or emptied starts over
//! from its last part, as a first read does.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// What a read found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Piece {
    /// The file is not the one read before (first read, replaced, emptied,
    /// gone, or grown by more than a read takes): what was read from it
    /// before no longer stands.
    pub restarted: bool,
    /// Whole lines, each ending in a newline.
    pub lines: String,
}

#[derive(Debug)]
pub struct Tail {
    /// The most read at once: the end of a long file, or of what it grew by.
    most: u64,
    /// The file read so far (device, inode).
    file: Option<(u64, u64)>,
    /// Where the next read starts.
    offset: u64,
    /// The start of a line not yet finished.
    partial: Vec<u8>,
}

impl Tail {
    pub fn new(most: u64) -> Self {
        Self {
            most,
            file: None,
            offset: 0,
            partial: Vec::new(),
        }
    }

    pub fn read(&mut self, path: &Path) -> io::Result<Piece> {
        let mut file = match File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let restarted = self.file.take().is_some();
                self.offset = 0;
                self.partial.clear();
                return Ok(Piece {
                    restarted,
                    lines: String::new(),
                });
            }
            Err(e) => return Err(e),
        };
        let meta = file.metadata()?;
        let id = (meta.dev(), meta.ino());
        let len = meta.len();
        let restarted = self.file != Some(id) || len < self.offset || len - self.offset > self.most;
        if restarted {
            self.file = Some(id);
            self.offset = len.saturating_sub(self.most);
            self.partial.clear();
        }
        let mut bytes = std::mem::take(&mut self.partial);
        let skip_first = restarted && self.offset > 0;
        if len > self.offset {
            file.seek(SeekFrom::Start(self.offset))?;
            let got = (&mut file).take(len - self.offset).read_to_end(&mut bytes)?;
            self.offset += got as u64;
        }
        let mut start = 0;
        if skip_first {
            // Begun mid-line: from the first whole one.
            match bytes.iter().position(|b| *b == b'\n') {
                Some(nl) => start = nl + 1,
                None => start = bytes.len(),
            }
        }
        let end = bytes[start..]
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(start, |nl| start + nl + 1);
        self.partial = bytes[end..].to_vec();
        Ok(Piece {
            restarted,
            lines: String::from_utf8_lossy(&bytes[start..end]).into_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, OpenOptions};
    use std::io::Write;

    use super::*;

    fn append(path: &Path, text: &str) {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }

    #[test]
    fn each_read_returns_only_the_whole_lines_appended_since_the_last() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("net.log");
        let mut t = Tail::new(1024);
        assert_eq!(t.read(&log).unwrap(), Piece::default(), "no file yet");
        append(&log, "a\nb\nhal");
        assert_eq!(
            t.read(&log).unwrap(),
            Piece {
                restarted: true,
                lines: "a\nb\n".into()
            }
        );
        append(&log, "f\nc\n");
        assert_eq!(t.read(&log).unwrap().lines, "half\nc\n");
        assert_eq!(t.read(&log).unwrap(), Piece::default(), "nothing new");
    }

    #[test]
    fn a_file_moved_aside_or_emptied_starts_over() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("net.log");
        let mut t = Tail::new(1024);
        append(&log, "old\n");
        t.read(&log).unwrap();
        fs::rename(&log, dir.path().join("net.log.1")).unwrap();
        append(&log, "new\n");
        assert_eq!(
            t.read(&log).unwrap(),
            Piece {
                restarted: true,
                lines: "new\n".into()
            }
        );
        // Emptied (logs cleared), then written again: shorter than what was read.
        File::options()
            .write(true)
            .open(&log)
            .unwrap()
            .set_len(0)
            .unwrap();
        append(&log, "x\n");
        assert_eq!(
            t.read(&log).unwrap(),
            Piece {
                restarted: true,
                lines: "x\n".into()
            }
        );
        fs::remove_file(&log).unwrap();
        assert!(t.read(&log).unwrap().restarted, "gone");
    }

    #[test]
    fn a_long_file_is_read_from_its_end_at_a_whole_line() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("net.log");
        let line = format!("{}\n", "a".repeat(99));
        append(&log, &line.repeat(100));
        let mut t = Tail::new(1000);
        let first = t.read(&log).unwrap();
        assert!(first.restarted);
        assert!(first.lines.len() <= 1000);
        assert!(first.lines.lines().all(|l| l.len() == 99));
        // Grown by more than a read takes: the end again, the rest given up.
        append(&log, &line.repeat(20));
        let jump = t.read(&log).unwrap();
        assert!(jump.restarted);
        assert!(jump.lines.lines().all(|l| l.len() == 99));
    }
}
