use std::io::Write as _;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use sha1::Digest as _;

use super::*;

/// A loose object file of `content` as git writes it, and its name in hex.
fn loose(content: &[u8], sha256: bool) -> (Vec<u8>, String) {
    let mut raw = format!("blob {}\0", content.len()).into_bytes();
    raw.extend_from_slice(content);
    let digest: Vec<u8> = if sha256 {
        sha2::Sha256::digest(&raw).to_vec()
    } else {
        sha1::Sha1::digest(&raw).to_vec()
    };
    let name = digest.iter().fold(String::new(), |mut s, b| {
        s.push(char::from_digit(u32::from(b >> 4), 16).unwrap());
        s.push(char::from_digit(u32::from(b & 0xf), 16).unwrap());
        s
    });
    let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
    z.write_all(&raw).unwrap();
    (z.finish().unwrap(), name)
}

fn check(bytes: &[u8], name: &str, chunk: usize) -> bool {
    let mut c = LooseCheck::new(name.to_owned(), u64::MAX);
    for part in bytes.chunks(chunk) {
        c.feed(part);
    }
    c.holds()
}

#[test]
fn a_loose_object_is_taken_only_under_its_own_name_in_both_hashes() {
    for sha256 in [false, true] {
        let (bytes, name) = loose(b"original\n", sha256);
        assert!(check(&bytes, &name, 3), "its own name, fed in pieces");
        let (planted, _) = loose(b"planted\n", sha256);
        assert!(
            !check(&planted, &name, 64),
            "another object's bytes under this name"
        );
        assert!(!check(&bytes[..bytes.len() - 2], &name, 64), "cut short");
        assert!(!check(b"not zlib at all", &name, 64));
    }
}

#[test]
fn object_files_are_known_by_their_path() {
    let sha1 = "0123456789abcdef0123456789abcdef01234567";
    assert_eq!(
        object_file(&format!(".git/objects/{}/{}", &sha1[..2], &sha1[2..])),
        Some(ObjectFile::Loose(sha1.to_owned()))
    );
    assert_eq!(
        object_file(&format!(".GIT/Objects/pack/pack-{sha1}.pack")),
        Some(ObjectFile::Pack { sha256: false })
    );
    let sha256 = format!("{sha1}{}", &sha1[..24]);
    assert_eq!(
        object_file(&format!("tools/r.git/objects/pack/pack-{sha256}.pack")),
        Some(ObjectFile::Pack { sha256: true })
    );
    assert_eq!(object_file(".git/objects/ab/cdef"), None);
    assert_eq!(object_file("src/objects.rs"), None);
    for p in [
        format!(".git/objects/pack/pack-{sha1}.idx"),
        format!(".git/objects/pack/pack-{sha1}.rev"),
        format!(".git/objects/pack/pack-{sha1}.bitmap"),
        format!(".git/objects/pack/pack-{sha1}.keep"),
        ".git/objects/pack/multi-pack-index".to_owned(),
    ] {
        assert!(is_companion_path(&p), "{p}");
    }
    assert!(!is_companion_path(&format!(".git/objects/pack/pack-{sha1}.pack")));
}

#[test]
fn an_object_declaring_more_than_the_file_limit_is_refused_before_it_is_inflated() {
    let mut raw = b"blob 100000000\0".to_vec();
    raw.extend(std::iter::repeat_n(0_u8, 1 << 20));
    let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
    z.write_all(&raw).unwrap();
    let bomb = z.finish().unwrap();
    let mut c = LooseCheck::new("0123456789abcdef0123456789abcdef01234567".to_owned(), 4096);
    c.feed(&bomb[..64]);
    assert!(c.broken, "refused from the header alone");
    assert!(!c.holds());
    // And what declares less than it holds is not taken either.
    let (bytes, name) = loose(b"original\n", false);
    let mut c = LooseCheck::new(name, 4);
    c.feed(&bytes);
    assert!(!c.holds(), "over the limit");
}
