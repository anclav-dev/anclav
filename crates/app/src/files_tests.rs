use std::cell::Cell;
use std::path::Path;

use anclav_domain::{CHUNK_BYTES, EntryName, FileRefusal, GuestPath, ProfileId};

use super::*;
use crate::fakes::{FakeLocal, FakeRuntime};

fn id() -> ProfileId {
    ProfileId::try_from("p".to_owned()).unwrap()
}

fn path(p: &str) -> GuestPath {
    GuestPath::try_from(p).unwrap()
}

fn running() -> FakeRuntime {
    let r = FakeRuntime::default();
    r.set_ready(&id());
    r
}

#[test]
fn a_file_goes_in_and_comes_back_whole_in_chunks() {
    let (runtime, mut host) = (running(), FakeLocal::default());
    let bytes: Vec<u8> = (0..CHUNK_BYTES * 2 + 7)
        .map(|i| u8::try_from(i % 251).unwrap())
        .collect();
    host.sources.insert("/host/a.bin".into(), bytes.clone());
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    let name = EntryName::try_from("a.bin").unwrap();
    let up = files.upload(
        &id(),
        Path::new("/host/a.bin"),
        path("/home/dev"),
        name,
        false,
        &|_| true,
    );
    assert_eq!(up.unwrap(), Some(bytes.len() as u64));

    let seen = Cell::new(0);
    let down = files.download(&id(), path("/home/dev/a.bin"), Path::new("/host/b.bin"), &|p| {
        assert!(p.done <= p.total.unwrap());
        seen.set(seen.get() + 1);
        true
    });
    assert_eq!(down.unwrap(), Some(bytes.len() as u64));
    assert_eq!(host.kept("/host/b.bin").unwrap(), bytes);
    assert!(seen.get() >= 3, "progress before each chunk");
    assert_eq!(runtime.files.borrow().transfers(), 0);
}

#[test]
fn an_existing_name_is_kept_unless_overwrite_is_asked() {
    let (runtime, mut host) = (running(), FakeLocal::default());
    host.sources.insert("/host/x".into(), b"new".to_vec());
    runtime
        .files
        .borrow_mut()
        .files
        .insert("/home/dev/x".into(), b"old".to_vec());
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    let name = EntryName::try_from("x").unwrap();
    let refused = files.upload(
        &id(),
        Path::new("/host/x"),
        path("/home/dev"),
        name.clone(),
        false,
        &|_| true,
    );
    assert!(matches!(refused, Err(AppError::File(FileRefusal::Exists))));
    files
        .upload(
            &id(),
            Path::new("/host/x"),
            path("/home/dev"),
            name,
            true,
            &|_| true,
        )
        .unwrap();
    assert_eq!(runtime.files.borrow().files["/home/dev/x"], b"new");
}

#[test]
fn a_cancelled_download_leaves_nothing_on_either_side() {
    let (runtime, host) = (running(), FakeLocal::default());
    runtime
        .files
        .borrow_mut()
        .files
        .insert("/f".into(), vec![1; CHUNK_BYTES * 3]);
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    let asked = Cell::new(0);
    let down = files.download(&id(), path("/f"), Path::new("/host/f"), &|_| {
        asked.set(asked.get() + 1);
        asked.get() < 2
    });
    assert_eq!(down.unwrap(), None);
    assert_eq!(host.kept("/host/f"), None, "the partial file goes");
    assert_eq!(runtime.files.borrow().cancelled.len(), 1);
    assert_eq!(runtime.files.borrow().transfers(), 0);
}

#[test]
fn a_guest_that_sends_more_than_a_chunk_is_cut_off() {
    let (runtime, host) = (running(), FakeLocal::default());
    {
        let mut f = runtime.files.borrow_mut();
        f.files.insert("/big".into(), vec![0; CHUNK_BYTES * 2]);
        f.chunk = Some(CHUNK_BYTES * 2);
    }
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    let down = files.download(&id(), path("/big"), Path::new("/host/big"), &|_| true);
    assert!(matches!(down, Err(AppError::File(FileRefusal::TooLarge))));
    assert_eq!(host.kept("/host/big"), None);
}

#[test]
fn a_guest_that_answers_with_empty_chunks_ends_the_download() {
    let (runtime, host) = (running(), FakeLocal::default());
    {
        let mut f = runtime.files.borrow_mut();
        f.files.insert("/f".into(), vec![1; 10]);
        f.chunk = Some(0);
    }
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    let asked = Cell::new(0);
    let down = files.download(&id(), path("/f"), Path::new("/host/f"), &|_| {
        asked.set(asked.get() + 1);
        // Without the check the transfer never ends: give up well after one ask.
        asked.get() < 1000
    });
    assert!(down.is_err(), "{down:?}");
    assert_eq!(asked.get(), 1, "the first empty chunk ends it");
    assert_eq!(host.kept("/host/f"), None);
}

#[test]
fn nothing_is_asked_of_a_stopped_machine() {
    let (runtime, host) = (FakeRuntime::default(), FakeLocal::default());
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    assert!(matches!(files.home(&id()), Err(AppError::NotRunning(_))));
    assert!(matches!(
        files.list(&id(), path("/")),
        Err(AppError::NotRunning(_))
    ));
}

#[test]
fn renames_and_deletes_reach_the_machine() {
    let (runtime, host) = (running(), FakeLocal::default());
    runtime
        .files
        .borrow_mut()
        .files
        .insert("/home/dev/a".into(), b"x".to_vec());
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    files
        .rename(&id(), path("/home/dev/a"), EntryName::try_from("b").unwrap(), &[])
        .unwrap();
    let listing = files.list(&id(), path("/home/dev")).unwrap();
    assert_eq!(listing.entries[0].name.as_str(), "b");
    files.delete(&id(), path("/home/dev/b"), &[]).unwrap();
    assert!(files.list(&id(), path("/home/dev")).unwrap().entries.is_empty());
    let (head, size) = files
        .peek(&id(), path("/home/dev/b"), 0)
        .map_or((vec![], 0), |p| p);
    assert_eq!((head.len(), size), (0, 0), "gone");
}

#[test]
fn in_memory_bytes_upload_whole_in_chunks() {
    let (runtime, host) = (running(), FakeLocal::default());
    let payload: Vec<u8> = (0..CHUNK_BYTES + 19)
        .map(|i| u8::try_from(i % 239).unwrap())
        .collect();
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    let name = EntryName::try_from("clean.jpg").unwrap();
    let seen = Cell::new(0);
    let up = files.upload_bytes(&id(), &payload, path("/home/dev"), name, false, &|p| {
        assert_eq!(p.total, Some(payload.len() as u64));
        seen.set(seen.get() + 1);
        true
    });
    assert_eq!(up.unwrap(), Some(payload.len() as u64));
    assert_eq!(runtime.files.borrow().files["/home/dev/clean.jpg"], payload);
    assert!(seen.get() >= 2);
}

#[test]
fn upload_with_strip_scrubs_metadata_in_memory_and_keeps_source_untouched() {
    let (runtime, mut host) = (running(), FakeLocal::default());
    let mut jpg = vec![0xFF, 0xD8];
    let exif = b"Exif\0\0GPS-Home-Address";
    let exif_len = u16::try_from(exif.len() + 2).unwrap();
    jpg.extend_from_slice(&[0xFF, 0xE1]);
    jpg.extend_from_slice(&exif_len.to_be_bytes());
    jpg.extend_from_slice(exif);
    jpg.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x04, 0x01, 0x00, 0xAB, 0xCD, 0xFF, 0xD9]);
    host.sources.insert("/host/photo.jpg".into(), jpg.clone());

    let files = FileService {
        runtime: &runtime,
        host: &host,
    };

    // With strip=false, bytes arrive verbatim including EXIF.
    let raw_name = EntryName::try_from("raw.jpg").unwrap();
    files
        .upload_with_strip(
            &id(),
            Path::new("/host/photo.jpg"),
            path("/home/dev"),
            raw_name,
            false,
            false,
            &|_| true,
        )
        .unwrap();
    assert_eq!(runtime.files.borrow().files["/home/dev/raw.jpg"], jpg);

    // With strip=true (even when renamed without extension), EXIF is scrubbed.
    let clean_name = EntryName::try_from("renamed_upload").unwrap();
    let sent = files
        .upload_with_strip(
            &id(),
            Path::new("/host/photo.jpg"),
            path("/home/dev"),
            clean_name,
            false,
            true,
            &|_| true,
        )
        .unwrap()
        .unwrap();
    let uploaded = &runtime.files.borrow().files["/home/dev/renamed_upload"];
    assert_eq!(sent, uploaded.len() as u64);
    assert!(
        !uploaded.windows(exif.len()).any(|w| w == exif),
        "EXIF must be removed when strip_metadata is enabled"
    );
    assert_eq!(
        host.sources[Path::new("/host/photo.jpg")],
        jpg,
        "host source untouched"
    );
}

#[test]
fn a_guest_that_trickles_a_download_a_byte_at_a_time_is_cut_off() {
    let (runtime, host) = (running(), FakeLocal::default());
    {
        let mut f = runtime.files.borrow_mut();
        f.files.insert("/slow".into(), vec![1; 10 << 20]);
        f.chunk = Some(1);
    }
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    let down = files.download_paced(
        &id(),
        path("/slow"),
        Path::new("/host/slow"),
        &|_| true,
        Duration::from_millis(1),
    );
    assert!(down.is_err(), "{down:?}");
    assert_eq!(host.kept("/host/slow"), None);
}
