use super::*;

#[test]
fn names_that_walk_or_split_are_refused_and_odd_ones_kept() {
    for bad in ["", ".", "..", "a/b", "a\0b", &"x".repeat(NAME_MAX + 1)] {
        assert!(EntryName::try_from(bad).is_err(), "{bad:?}");
    }
    for odd in ["a\nb", "gpj\u{202e}exe", "-rf", " lead", "..x"] {
        assert!(EntryName::try_from(odd).is_ok(), "{odd:?}");
    }
}

#[test]
fn paths_are_absolute_and_plain() {
    for bad in ["", "a", "//", "/a/", "/a//b", "/a/../b", "/./a", "/a\0"] {
        assert!(GuestPath::try_from(bad).is_err(), "{bad:?}");
    }
    let p = GuestPath::try_from("/home/dev/a b").unwrap();
    assert_eq!(p.name().unwrap().as_str(), "a b");
    assert_eq!(p.parent().unwrap().as_str(), "/home/dev");
    assert_eq!(
        GuestPath::try_from("/home").unwrap().parent(),
        Some(GuestPath::root())
    );
    assert_eq!(GuestPath::root().parent(), None);
    let name = EntryName::try_from("x").unwrap();
    assert_eq!(GuestPath::root().join(&name).unwrap().as_str(), "/x");
    assert_eq!(p.join(&name).unwrap().as_str(), "/home/dev/a b/x");
    let decoded: Result<GuestPath, _> = serde_json::from_str(r#""/a/../etc""#);
    assert!(decoded.is_err(), "checked while decoding");
}

#[test]
fn hidden_characters_show_by_their_codes() {
    assert_eq!(shown("a\nb\u{202e}c\\"), "a\\u{a}b\\u{202e}c\\\\");
    assert_eq!(shown("plain\ttab"), "plain\ttab");
    assert_eq!(shown_lines("a\r\n\u{1b}[2Kb\n"), "a\\u{d}\n\\u{1b}[2Kb\n");
    // A diff reads as the file: backslashes kept, Windows line ends plain,
    // a lone carriage return and escapes still shown by their codes.
    assert_eq!(
        shown_text("\"bash -c \\\"x\\\"\"\r\n+\u{1b}[2K\rx\u{202e}\n"),
        "\"bash -c \\\"x\\\"\"\n+⟨U+1B⟩[2K⟨U+D⟩x⟨U+202E⟩\n"
    );
    assert_eq!(suggested_name(".evil\u{202e}gpj.exe"), "evil_gpj.exe");
    assert_eq!(suggested_name("a/b:c\n"), "a_b_c_");
    assert_eq!(suggested_name("..."), "file");
}

#[test]
fn previews_go_by_content_not_by_name() {
    assert_eq!(sniff(b"\x89PNG\r\n\x1a\n...."), Preview::Image(ImageType::Png));
    assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), Preview::Image(ImageType::Webp));
    assert_eq!(sniff(b"GIF89a"), Preview::Image(ImageType::Gif));
    assert_eq!(sniff(b"\xff\xd8\xff\xe0"), Preview::Image(ImageType::Jpeg));
    assert_eq!(sniff("plain text, \u{444}".as_bytes()), Preview::Text);
    assert_eq!(
        sniff(b"<svg onload=x>"),
        Preview::Text,
        "an SVG is text, never an image"
    );
    assert_eq!(sniff(b"bin\0ary"), Preview::None);
    assert_eq!(sniff(b"\xc3\x28"), Preview::None);
    let cut = &"\u{444}\u{444}".as_bytes()[..3];
    assert_eq!(
        text_prefix(cut),
        Some("\u{444}"),
        "a cut character waits for the next part"
    );
}

#[test]
fn bytes_go_as_base64_and_never_show_in_a_log() {
    let b = Bytes(b"secret".to_vec());
    assert_eq!(serde_json::to_string(&b).unwrap(), r#""c2VjcmV0""#);
    assert_eq!(format!("{b:?}"), "Bytes(6)");
    let ask = FileAsk::Write {
        transfer: 1,
        bytes: b,
    };
    let back: FileAsk = serde_json::from_str(&serde_json::to_string(&ask).unwrap()).unwrap();
    assert_eq!(back, ask);
    let big = format!("\"{}\"", "A".repeat(CHUNK_BYTES * 2));
    assert!(serde_json::from_str::<Bytes>(&big).is_err(), "more than a chunk");
}

#[test]
fn file_roots_resolve_and_confine_paths_strictly() {
    let home = GuestPath::try_from("/home/dev").unwrap();
    let tmp = FileRoot::Tmp.resolve(&home);
    let root = FileRoot::Root.resolve(&home);
    assert_eq!(FileRoot::Home.resolve(&home), home);
    assert_eq!(tmp.as_str(), TMP_PATH);
    assert_eq!(root.as_str(), "/");

    // Relative and absolute paths inside the chosen root resolve cleanly.
    assert_eq!(GuestPath::resolve_under(&home, "").unwrap(), home);
    assert_eq!(
        GuestPath::resolve_under(&home, "work/foo.rs").unwrap().as_str(),
        "/home/dev/work/foo.rs"
    );
    assert_eq!(
        GuestPath::resolve_under(&home, "/home/dev/work/foo.rs")
            .unwrap()
            .as_str(),
        "/home/dev/work/foo.rs"
    );
    assert_eq!(
        GuestPath::resolve_under(&tmp, "cf-origin.pem").unwrap().as_str(),
        "/tmp/cf-origin.pem"
    );
    assert_eq!(
        GuestPath::resolve_under(&tmp, "/tmp/cf-origin.pem")
            .unwrap()
            .as_str(),
        "/tmp/cf-origin.pem"
    );
    assert_eq!(
        GuestPath::resolve_under(&root, "/etc/hosts").unwrap().as_str(),
        "/etc/hosts"
    );
    assert_eq!(
        GuestPath::resolve_under(&root, "var/log/syslog")
            .unwrap()
            .as_str(),
        "/var/log/syslog"
    );

    // Traversal, NUL bytes, empty segments, and escapes above/beside the root are rejected.
    for bad in [
        ".",
        "..",
        "../etc/passwd",
        "sub/../../etc/passwd",
        "a/./b",
        "a//b",
        "a/",
        "a\0b",
        "/tmp/../etc/passwd",
        "/tmp/a\0b",
        "/etc/passwd",
        "/tmp2/evil",
        "/",
    ] {
        assert!(
            GuestPath::resolve_under(&tmp, bad).is_err(),
            "{bad:?} must be rejected under /tmp"
        );
    }
    assert!(
        GuestPath::resolve_under(&home, "/home/dev2/secret").is_err(),
        "prefix boundary must not allow sibling directory"
    );
    assert!(
        GuestPath::resolve_under(&home, "/tmp/cf-origin.pem").is_err(),
        "/tmp path must not resolve under home root"
    );

    // FileRoot JSON decoding only accepts the three explicit roots.
    assert_eq!(
        serde_json::from_str::<FileRoot>(r#""home""#).unwrap(),
        FileRoot::Home
    );
    assert_eq!(
        serde_json::from_str::<FileRoot>(r#""tmp""#).unwrap(),
        FileRoot::Tmp
    );
    assert_eq!(
        serde_json::from_str::<FileRoot>(r#""root""#).unwrap(),
        FileRoot::Root
    );
    for bad_root in [r#""""#, r#""/tmp""#, r#""..""#, r#""tmp\u0000""#, r#""etc""#] {
        assert!(
            serde_json::from_str::<FileRoot>(bad_root).is_err(),
            "{bad_root} must be rejected as FileRoot"
        );
    }
}
