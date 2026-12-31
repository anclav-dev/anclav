#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::io::Cursor;
use std::os::unix::fs::symlink;

use super::*;

fn framed(chunks: &[&[u8]], finish: bool) -> Vec<u8> {
    let mut bytes = Vec::new();
    for chunk in chunks {
        let len = u32::try_from(chunk.len()).unwrap();
        bytes.extend_from_slice(&len.to_le_bytes());
        bytes.extend_from_slice(chunk);
    }
    if finish {
        bytes.extend_from_slice(&0u32.to_le_bytes());
    }
    bytes
}

fn parse_outcomes(buf: &[u8]) -> Vec<Result<FileAnswer, FileRefusal>> {
    String::from_utf8(buf.to_vec())
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn hidden_uploads(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with(".upload-"))
        .collect()
}

#[test]
fn upload_writes_file_atomically_and_leaves_no_temp_files() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().to_str().unwrap();
    let mut input = Cursor::new(framed(&[b"hello ", b"world"], true));
    let mut out = Vec::new();

    serve_in_io(folder, "note.txt", "0", &mut input, &mut out).unwrap();

    assert_eq!(
        parse_outcomes(&out),
        vec![Ok(FileAnswer::Done), Ok(FileAnswer::Done)]
    );
    assert_eq!(fs::read(dir.path().join("note.txt")).unwrap(), b"hello world");
    assert!(hidden_uploads(dir.path()).is_empty());
}

#[test]
fn upload_refuses_existing_target_when_not_overwriting_including_races() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().to_str().unwrap();
    fs::write(dir.path().join("taken.txt"), b"keep").unwrap();

    // Early refusal in `start` when file already exists.
    let mut input = Cursor::new(framed(&[b"new"], true));
    let mut out = Vec::new();
    serve_in_io(folder, "taken.txt", "0", &mut input, &mut out).unwrap();
    assert_eq!(parse_outcomes(&out), vec![Err(FileRefusal::Exists)]);
    assert_eq!(fs::read(dir.path().join("taken.txt")).unwrap(), b"keep");
    assert!(hidden_uploads(dir.path()).is_empty());

    // Race between `start` and `finish`: `NOREPLACE` refuses and drop unlinks temp.
    let g_folder = GuestPath::try_from(folder).unwrap();
    let target = EntryName::try_from("raced.txt").unwrap();
    let to = g_folder.join(&target).unwrap();
    let mut upload = start(&g_folder, &to, false).unwrap();
    upload.file.write_all(b"incoming").unwrap();
    fs::write(dir.path().join("raced.txt"), b"winner").unwrap();

    assert_eq!(upload.finish(&to, &target, false), Err(FileRefusal::Exists));
    assert_eq!(fs::read(dir.path().join("raced.txt")).unwrap(), b"winner");
    assert!(hidden_uploads(dir.path()).is_empty());
}

#[test]
fn upload_overwrite_replaces_file_and_symlink_never_directory() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let folder = dir.path().to_str().unwrap();

    // Overwrite regular file.
    fs::write(dir.path().join("a.txt"), b"old").unwrap();
    let mut out = Vec::new();
    serve_in_io(folder, "a.txt", "1", &mut Cursor::new(framed(&[b"fresh"], true)), &mut out).unwrap();
    assert_eq!(
        parse_outcomes(&out),
        vec![Ok(FileAnswer::Done), Ok(FileAnswer::Done)]
    );
    assert_eq!(fs::read(dir.path().join("a.txt")).unwrap(), b"fresh");

    // Overwrite symlink replaces the link itself, leaving symlink target untouched.
    let secret = outside.path().join("secret.txt");
    fs::write(&secret, b"untouched").unwrap();
    symlink(&secret, dir.path().join("link.txt")).unwrap();
    let mut out = Vec::new();
    serve_in_io(
        folder,
        "link.txt",
        "1",
        &mut Cursor::new(framed(&[b"replaced"], true)),
        &mut out,
    )
    .unwrap();
    assert_eq!(
        parse_outcomes(&out),
        vec![Ok(FileAnswer::Done), Ok(FileAnswer::Done)]
    );
    assert!(!fs::symlink_metadata(dir.path().join("link.txt")).unwrap().is_symlink());
    assert_eq!(fs::read(dir.path().join("link.txt")).unwrap(), b"replaced");
    assert_eq!(fs::read(&secret).unwrap(), b"untouched");

    // Overwrite directory is refused with NotAFile and cleans up temp file.
    fs::create_dir(dir.path().join("sub")).unwrap();
    let mut out = Vec::new();
    serve_in_io(folder, "sub", "1", &mut Cursor::new(framed(&[b"x"], true)), &mut out).unwrap();
    assert_eq!(
        parse_outcomes(&out),
        vec![Ok(FileAnswer::Done), Err(FileRefusal::NotAFile)]
    );
    assert!(dir.path().join("sub").is_dir());
    assert!(hidden_uploads(dir.path()).is_empty());
}

#[test]
fn truncated_or_oversized_stream_and_temp_collisions_clean_up_safely() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let folder = dir.path().to_str().unwrap();

    // Truncated stream (missing empty terminator frame): target absent, temp unlinked.
    let mut out = Vec::new();
    serve_in_io(
        folder,
        "aborted.txt",
        "0",
        &mut Cursor::new(framed(&[b"partial"], false)),
        &mut out,
    )
    .unwrap();
    assert_eq!(parse_outcomes(&out), vec![Ok(FileAnswer::Done)]);
    assert!(!dir.path().join("aborted.txt").exists());
    assert!(hidden_uploads(dir.path()).is_empty());

    // Pre-existing symlink at the colliding temp name is skipped via O_EXCL | O_NOFOLLOW.
    let bait = outside.path().join("bait.txt");
    fs::write(&bait, b"safe").unwrap();
    let colliding = format!(".upload-{}-0", std::process::id());
    symlink(&bait, dir.path().join(&colliding)).unwrap();

    let g_folder = GuestPath::try_from(folder).unwrap();
    let target = EntryName::try_from("ok.txt").unwrap();
    let to = g_folder.join(&target).unwrap();
    let seq = AtomicU64::new(0);
    let mut upload = start_with_seq(&g_folder, &to, false, &seq).unwrap();
    assert_eq!(upload.name, format!(".upload-{}-1", std::process::id()));
    upload.file.write_all(b"data").unwrap();
    upload.finish(&to, &target, false).unwrap();

    assert_eq!(fs::read(dir.path().join("ok.txt")).unwrap(), b"data");
    assert_eq!(fs::read(&bait).unwrap(), b"safe");
    assert_eq!(hidden_uploads(dir.path()), vec![colliding]);
}
