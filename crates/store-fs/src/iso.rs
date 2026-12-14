//! A read-only disk of files as ISO 9660 (level 1, one folder), which the
//! machine's kernel mounts as it is (ADR 0013, the fonts of a Windows or macOS
//! persona). Written here, with no tool of the computer's, so it is the same
//! on every computer. Names are 8.3 (`F0001.TTF`): what reads the files (the
//! fonts' own names inside them) does not need theirs. Every date is the one
//! the disk was made at: what caches the folder by its time (fontconfig) sees
//! a new disk as changed, and the same files at the same time make the same
//! disk.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const SECTOR: u64 = 2048;
const SECTOR_LEN: usize = 2048;
/// The system area: sectors 0–15, empty.
const FIRST_DESCRIPTOR: u64 = 16;
/// The primary descriptor, the set's end, the two path tables, then the folder.
const PATH_TABLE_L: u32 = 18;
const PATH_TABLE_M: u32 = 19;
const ROOT: u32 = 20;
pub(crate) const FONTS_VOLUME_ID: &str = "FONTS";
const VOLUME_ID_MAX: usize = 32;
/// A directory record's date: years since 1900, month, day, hour, minute,
/// second, and the zone (0: UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsoDate([u8; 7]);

impl IsoDate {
    /// `secs` since 1970-01-01 UTC (to 2155, as the format's year allows).
    #[allow(clippy::cast_possible_truncation, reason = "each part is checked to fit")]
    pub fn at(secs: u64) -> Self {
        let (days, day_secs) = (secs / 86_400, secs % 86_400);
        // Days to a civil date (Howard Hinnant's algorithm, from 0000-03-01).
        let z = days + 719_468;
        let era = z / 146_097;
        let day_of_era = z - era * 146_097;
        let yoe = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + u64::from(month <= 2);
        let since_1900 = year.saturating_sub(1900).min(255);
        Self([
            since_1900 as u8,
            month as u8,
            day as u8,
            (day_secs / 3600) as u8,
            (day_secs / 60 % 60) as u8,
            (day_secs % 60) as u8,
            0,
        ])
    }
}
/// A file's record at most: 33 bytes, its name of 8.3 and `;1`, one of padding.
const FILE_RECORD: usize = 48;
const DOT_RECORD: usize = 34;

/// One file of the disk: its 8.3 name (`F0001.TTF`) and where it is now.
#[derive(Debug, Clone)]
pub struct IsoFile {
    pub name: String,
    pub from: PathBuf,
    pub len: u64,
}

impl IsoFile {
    /// The `n`th file (from 1), named by it and the extension of `from`.
    pub fn numbered(n: usize, from: PathBuf, len: u64) -> Self {
        let ext = from
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| e.len() <= 3 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
            .map_or_else(|| "BIN".to_owned(), str::to_ascii_uppercase);
        Self {
            name: format!("F{n:04}.{ext}"),
            from,
            len,
        }
    }
}

/// Writes the disk to `out` with the default `"FONTS"` volume identifier: every
/// file of `files` in its root folder, in the order given (their names must sort
/// in it, as ISO 9660 wants). Returns its size.
pub fn write(out: &Path, files: &[IsoFile], made: IsoDate) -> io::Result<u64> {
    write_with_volume_id(out, files, made, FONTS_VOLUME_ID)
}

/// Writes the disk to `out` with `volume_id` in the Primary Volume Descriptor
/// (at sector 16, offset 40). Returns its size.
pub fn write_with_volume_id(
    out: &Path,
    files: &[IsoFile],
    made: IsoDate,
    volume_id: &str,
) -> io::Result<u64> {
    if volume_id.is_empty()
        || volume_id.len() > VOLUME_ID_MAX
        || !volume_id
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "ISO 9660 volume id must be 1..=32 uppercase ASCII d-characters",
        ));
    }
    if files.windows(2).any(|w| w[0].name >= w[1].name)
        || files
            .iter()
            .any(|f| f.name.len() > 12 || u32::try_from(f.len).is_err())
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "files must be 8.3 names, sorted, under 4 GiB",
        ));
    }
    let root = root_sectors(files.len());
    let mut at = u64::from(ROOT) + root;
    let mut extents = Vec::with_capacity(files.len());
    for f in files {
        extents.push(u32::try_from(at).map_err(|_| too_large())?);
        at += f.len.div_ceil(SECTOR);
    }
    let total = u32::try_from(at).map_err(|_| too_large())?;
    let root_len = u32::try_from(root * SECTOR).map_err(|_| too_large())?;

    let mut w = io::BufWriter::new(File::create(out)?);
    w.write_all(&vec![
        0;
        usize::try_from(FIRST_DESCRIPTOR * SECTOR)
            .map_err(|_| too_large())?
    ])?;
    w.write_all(&primary(total, root_len, made, volume_id))?;
    let mut end = [0u8; SECTOR_LEN];
    end[..7].copy_from_slice(b"\xffCD001\x01");
    w.write_all(&end)?;
    w.write_all(&path_table(u32::to_le_bytes(ROOT), u16::to_le_bytes(1)))?;
    w.write_all(&path_table(u32::to_be_bytes(ROOT), u16::to_be_bytes(1)))?;
    w.write_all(&folder(files, &extents, root_len, made))?;
    let mut buf = vec![0u8; 1 << 20];
    for f in files {
        let mut from = File::open(&f.from)?.take(f.len);
        let mut left = f.len;
        while left > 0 {
            let n = from.read(&mut buf)?;
            if n == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "a file got shorter while it was read",
                ));
            }
            w.write_all(&buf[..n])?;
            left -= n as u64;
        }
        let pad = (SECTOR - f.len % SECTOR) % SECTOR;
        w.write_all(&vec![0; usize::try_from(pad).map_err(|_| too_large())?])?;
    }
    w.flush()?;
    Ok(u64::from(total) * SECTOR)
}

fn too_large() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "too large for one disk")
}

/// The root folder's sectors: a record never crosses one.
fn root_sectors(files: usize) -> u64 {
    let first = (SECTOR_LEN - 2 * DOT_RECORD) / FILE_RECORD;
    let rest = SECTOR_LEN / FILE_RECORD;
    if files <= first {
        1
    } else {
        1 + (files - first).div_ceil(rest) as u64
    }
}

fn both16(v: u16) -> [u8; 4] {
    let (l, b) = (v.to_le_bytes(), v.to_be_bytes());
    [l[0], l[1], b[0], b[1]]
}

fn both32(v: u32) -> [u8; 8] {
    let (l, b) = (v.to_le_bytes(), v.to_be_bytes());
    [l[0], l[1], l[2], l[3], b[0], b[1], b[2], b[3]]
}

/// A directory record: `name` at `extent`, `len` bytes long.
fn record(name: &[u8], extent: u32, len: u32, folder: bool, made: IsoDate) -> Vec<u8> {
    let size = 33 + name.len() + (1 - name.len() % 2);
    let mut r = vec![0u8; size];
    r[0] = u8::try_from(size).unwrap_or(u8::MAX);
    r[2..10].copy_from_slice(&both32(extent));
    r[10..18].copy_from_slice(&both32(len));
    r[18..25].copy_from_slice(&made.0);
    r[25] = if folder { 2 } else { 0 };
    r[28..32].copy_from_slice(&both16(1));
    r[32] = u8::try_from(name.len()).unwrap_or(u8::MAX);
    r[33..33 + name.len()].copy_from_slice(name);
    r
}

fn primary(total: u32, root_len: u32, made: IsoDate, volume_id: &str) -> [u8; SECTOR_LEN] {
    let mut d = [0u8; SECTOR_LEN];
    d[..7].copy_from_slice(b"\x01CD001\x01");
    d[8..40].fill(b' ');
    d[40..72].fill(b' ');
    d[40..40 + volume_id.len()].copy_from_slice(volume_id.as_bytes());
    d[80..88].copy_from_slice(&both32(total));
    d[120..124].copy_from_slice(&both16(1));
    d[124..128].copy_from_slice(&both16(1));
    d[128..132].copy_from_slice(&both16(u16::try_from(SECTOR).unwrap_or(u16::MAX)));
    d[132..140].copy_from_slice(&both32(10));
    d[140..144].copy_from_slice(&PATH_TABLE_L.to_le_bytes());
    d[148..152].copy_from_slice(&PATH_TABLE_M.to_be_bytes());
    d[156..190].copy_from_slice(&record(&[0], ROOT, root_len, true, made));
    // Volume set, publisher, preparer, application and three file names: blank.
    d[190..813].fill(b' ');
    // Four dates «not given»: sixteen '0' digits and a zone of 0.
    for at in [813, 830, 847, 864] {
        d[at..at + 16].fill(b'0');
    }
    d[881] = 1;
    d
}

/// A path table of the root alone (its sector is `extent`, its parent itself).
fn path_table(extent: [u8; 4], parent: [u8; 2]) -> [u8; SECTOR_LEN] {
    let mut t = [0u8; SECTOR_LEN];
    t[0] = 1;
    t[2..6].copy_from_slice(&extent);
    t[6..8].copy_from_slice(&parent);
    t
}

fn folder(files: &[IsoFile], extents: &[u32], root_len: u32, made: IsoDate) -> Vec<u8> {
    let mut out = Vec::new();
    let mut sector = Vec::with_capacity(SECTOR_LEN);
    sector.extend(record(&[0], ROOT, root_len, true, made));
    sector.extend(record(&[1], ROOT, root_len, true, made));
    for (f, extent) in files.iter().zip(extents) {
        let name = format!("{};1", f.name);
        #[allow(clippy::cast_possible_truncation, reason = "checked to be under 4 GiB")]
        let r = record(name.as_bytes(), *extent, f.len as u32, false, made);
        if sector.len() + r.len() > SECTOR_LEN {
            sector.resize(SECTOR_LEN, 0);
            out.append(&mut sector);
        }
        sector.extend(r);
    }
    sector.resize(SECTOR_LEN, 0);
    out.append(&mut sector);
    out.resize(usize::try_from(root_len).unwrap_or(usize::MAX), 0);
    out
}

/// Reads the trimmed ISO 9660 Primary Volume Descriptor volume id: for tests.
#[cfg(test)]
pub(crate) fn read_volume_id(disk: &Path) -> io::Result<String> {
    use std::io::{Seek, SeekFrom};
    let mut f = File::open(disk)?;
    let mut d = [0u8; SECTOR_LEN];
    f.seek(SeekFrom::Start(FIRST_DESCRIPTOR * SECTOR))?;
    f.read_exact(&mut d)?;
    assert_eq!(&d[..7], b"\x01CD001\x01");
    Ok(String::from_utf8_lossy(&d[40..72]).trim_end().to_owned())
}

/// The files of a disk `write` made, as (name, its bytes): for tests.
#[cfg(test)]
pub(crate) fn read_back(disk: &Path) -> io::Result<Vec<(String, Vec<u8>)>> {
    use std::io::{Seek, SeekFrom};
    let mut f = File::open(disk)?;
    let mut d = [0u8; SECTOR_LEN];
    f.seek(SeekFrom::Start(FIRST_DESCRIPTOR * SECTOR))?;
    f.read_exact(&mut d)?;
    assert_eq!(&d[..6], b"\x01CD001");
    let root = &d[156..190];
    let extent = u32::from_le_bytes(root[2..6].try_into().unwrap_or_default());
    let len = u32::from_le_bytes(root[10..14].try_into().unwrap_or_default());
    let mut dir = vec![0u8; len as usize];
    f.seek(SeekFrom::Start(u64::from(extent) * SECTOR))?;
    f.read_exact(&mut dir)?;
    let mut out = Vec::new();
    for sector in dir.chunks(SECTOR_LEN) {
        let mut at = 0;
        while at < SECTOR_LEN && sector[at] != 0 {
            let r = &sector[at..at + sector[at] as usize];
            let name = &r[33..33 + r[32] as usize];
            if name != [0] && name != [1] {
                let extent = u32::from_le_bytes(r[2..6].try_into().unwrap_or_default());
                let len = u32::from_le_bytes(r[10..14].try_into().unwrap_or_default());
                let mut bytes = vec![0u8; len as usize];
                f.seek(SeekFrom::Start(u64::from(extent) * SECTOR))?;
                f.read_exact(&mut bytes)?;
                out.push((String::from_utf8_lossy(name).into_owned(), bytes));
            }
            at += r[0] as usize;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_come_back_whole_across_several_folder_sectors() {
        let dir = tempfile::tempdir().unwrap();
        let files: Vec<IsoFile> = (1..=120)
            .map(|n| {
                let from = dir.path().join(format!("font-{n}.ttf"));
                let bytes = vec![u8::try_from(n).unwrap(); n * 37 + 2048 * (n % 3)];
                std::fs::write(&from, &bytes).unwrap();
                IsoFile::numbered(n, from, bytes.len() as u64)
            })
            .collect();
        let disk = dir.path().join("fonts.iso");
        let made = IsoDate::at(1_765_324_800);
        let size = write(&disk, &files, made).unwrap();
        assert_eq!(std::fs::metadata(&disk).unwrap().len(), size);
        assert_eq!(size % SECTOR, 0);
        let back = read_back(&disk).unwrap();
        assert_eq!(back.len(), 120);
        assert_eq!(back[0].0, "F0001.TTF;1");
        for (n, (_, bytes)) in back.iter().enumerate() {
            assert_eq!(
                bytes,
                &std::fs::read(dir.path().join(format!("font-{}.ttf", n + 1))).unwrap()
            );
        }
        // The same files make the same disk.
        let again = dir.path().join("again.iso");
        write(&again, &files, made).unwrap();
        assert_eq!(std::fs::read(&disk).unwrap(), std::fs::read(&again).unwrap());
    }

    #[test]
    fn names_must_be_sorted_8_3() {
        let dir = tempfile::tempdir().unwrap();
        let a = IsoFile::numbered(2, "a.ttf".into(), 1);
        let b = IsoFile::numbered(1, "b.ttf".into(), 1);
        assert!(write(&dir.path().join("x.iso"), &[a, b], IsoDate::at(0)).is_err());
        assert_eq!(IsoDate::at(0).0, [70, 1, 1, 0, 0, 0, 0]);
        assert_eq!(
            IsoDate::at(1_765_324_800 + 3_723).0,
            [125, 12, 10, 1, 2, 3, 0],
            "2025-12-10 01:02:03"
        );
        assert_eq!(IsoFile::numbered(7, "x.woff2".into(), 0).name, "F0007.BIN");
    }
}
