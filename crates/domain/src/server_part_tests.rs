use super::*;

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn only_plain_absolute_folders_reach_a_script() {
    assert_eq!(
        RemoteFolder::try_from("/srv/vault/anclav/").unwrap().as_str(),
        "/srv/vault/anclav"
    );
    assert_eq!(
        RemoteFolder::try_from("/opt/anclav/").unwrap().as_str(),
        "/opt/anclav"
    );
    for bad in [
        "relative", "/", "//", "///", "/a//b", "/a/../b", "/a b", "/a;rm", "/$HOME", "/a/./b", "/a'b",
    ] {
        assert_eq!(RemoteFolder::try_from(bad), Err(PartError::Folder), "{bad}");
    }
}

#[test]
fn versions_and_digests_are_plain_words() {
    assert!(PartVersion::try_from("0.1.0+40249f2").is_ok());
    for bad in ["", "-rf", ".x", "1 2", "a/b", "$(x)"] {
        assert_eq!(PartVersion::try_from(bad), Err(PartError::Version), "{bad}");
    }
    assert!(Sha256Hex::try_from(SHA).is_ok());
    assert_eq!(
        Sha256Hex::try_from(&SHA.to_uppercase()[..]),
        Err(PartError::Sha256)
    );
    assert_eq!(Sha256Hex::try_from("abc"), Err(PartError::Sha256));
}

#[test]
fn scripts_carry_only_checked_values() {
    let v = PartVersion::try_from("1.2.3").unwrap();
    let home = prepare(None, &v);
    assert!(home.starts_with("D=\"$HOME/.local/share/anclav\"\n"), "{home}");
    assert!(home.contains("versions/1.2.3/.sha256"));
    let own = RemoteFolder::try_from("/data/e").unwrap();
    assert!(prepare(Some(&own), &v).starts_with("D=/data/e\n"));
    let sha = Sha256Hex::try_from(SHA).unwrap();
    let un = unpack(&own, &v, &sha);
    assert!(un.contains("tar -xzf 1.2.3.tar.gz -C 1.2.3.new"));
    assert!(un.contains(&format!("echo {SHA} > 1.2.3.new/.sha256")));
    assert_eq!(tarball_path(&own, &v), "/data/e/versions/1.2.3.tar.gz");
    assert_eq!(
        install(&own, &v),
        "exec /data/e/versions/1.2.3/anclav-remote install --data /data/e\n"
    );
    assert!(uninstall(None).contains("exit 0"));
}

#[test]
fn what_prepare_printed_is_read_strictly() {
    let p = Prepared::parse(&format!("folder=/home/u/.local/share/anclav\nunpacked={SHA}\n")).unwrap();
    assert_eq!(p.folder.as_str(), "/home/u/.local/share/anclav");
    assert_eq!(p.unpacked.unwrap().as_str(), SHA);
    let fresh = Prepared::parse("folder=/home/u/x\n").unwrap();
    assert!(fresh.unpacked.is_none());
    assert_eq!(Prepared::parse("nothing"), Err(PartError::Folder));
    assert_eq!(Prepared::parse("folder=/a b\n"), Err(PartError::Folder));
}
