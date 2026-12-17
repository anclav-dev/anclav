use std::io::Cursor;

use super::*;

fn frame(body: &[u8]) -> Vec<u8> {
    let mut bytes = u32::try_from(body.len()).unwrap().to_ne_bytes().to_vec();
    bytes.extend_from_slice(body);
    bytes
}

#[test]
fn messages_are_read_whole_one_at_a_time_and_a_huge_one_ends_the_stream() {
    let mut stream = frame(br#"{"tabs":[]}"#);
    stream.extend(frame(b"{}"));
    let mut reader = Cursor::new(stream);
    assert_eq!(read_frame(&mut reader).unwrap().unwrap(), br#"{"tabs":[]}"#);
    assert_eq!(read_frame(&mut reader).unwrap().unwrap(), b"{}");
    assert!(
        read_frame(&mut reader).unwrap().is_none(),
        "ended between messages"
    );
    let huge = u32::try_from(FRAME_MAX + 1).unwrap().to_ne_bytes();
    assert!(read_frame(&mut Cursor::new(huge.to_vec())).is_err());
    let cut = frame(b"{\"tabs\":[]}");
    assert!(
        read_frame(&mut Cursor::new(cut[..6].to_vec())).is_err(),
        "cut inside a message"
    );
}

#[test]
fn the_tab_list_joins_the_add_ons_once_and_an_odd_config_stays() {
    let config = r#"{"addons":["/home/dev/.local/share/tab-sleeper"],"navigator.language":"en-US"}"#;
    let with = with_tab_list(config, "/home/dev/");
    let val: Value = serde_json::from_str(&with).unwrap();
    assert_eq!(
        val["addons"],
        serde_json::json!([
            "/home/dev/.local/share/tab-sleeper",
            "/home/dev/.local/share/tab-list"
        ])
    );
    assert_eq!(val["navigator.language"], "en-US");
    assert_eq!(with_tab_list(&with, "/home/dev"), with, "added once");
    let bare: Value = serde_json::from_str(&with_tab_list("{}", "/home/dev")).unwrap();
    assert_eq!(
        bare["addons"],
        serde_json::json!(["/home/dev/.local/share/tab-list"])
    );
    for odd in ["not json", "[1]", r#"{"addons":"x"}"#] {
        assert_eq!(with_tab_list(odd, "/home/dev"), odd);
    }
}

#[test]
fn the_host_is_laid_where_its_description_says_and_only_there() {
    assert!(tab_host!().contains(&format!("\"$root{TAB_LIST_HOST_PATH}\"")));
    assert!(tab_host!().contains("remount,ro,bind,nosuid,nodev"));
    assert!(is_host(TAB_LIST_HOST_PATH) && !is_host("/usr/sbin/guest-agent"));
    let described: Value = serde_json::from_str(&tab_list_host_json()).unwrap();
    assert_eq!(described["path"], TAB_LIST_HOST_PATH);
    assert_eq!(
        TABS_SOCKET.rsplit('/').next(),
        TABS_SOCKET_SEEN.rsplit('/').next()
    );
    assert!(TABS_SOCKET.starts_with(crate::browser_plan::VIEW_DIR));
    // Under an agent's control the browser's home is its own: these come in read-only.
    for dir in TAB_LIST_HOST_DIRS.into_iter().chain([TAB_LIST_REL_DIR]) {
        assert!(
            crate::browser_plan::SCRIPT.contains(&format!("\"$home/{dir}\"")),
            "{dir}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn the_extension_and_the_hosts_description_are_written_into_the_home() {
    let home = tempfile::tempdir().unwrap();
    let (uid, gid) = (
        rustix::process::getuid().as_raw(),
        rustix::process::getgid().as_raw(),
    );
    prepare_files(home.path(), uid, gid).unwrap();
    let ext = home.path().join(TAB_LIST_REL_DIR);
    let manifest = std::fs::read_to_string(ext.join("manifest.json")).unwrap();
    assert!(manifest.contains("nativeMessaging"));
    assert!(ext.join("background.js").is_file());
    for dir in TAB_LIST_HOST_DIRS {
        let host = std::fs::read_to_string(home.path().join(dir).join(TAB_LIST_HOST_FILE)).unwrap();
        assert!(host.contains(TAB_LIST_HOST_PATH));
    }
}

#[test]
fn a_lone_surrogate_costs_one_character_not_the_list() {
    use anclav_domain::TabsUpdate;
    let cut = br#"{"tabs":[{"title":"\ud83d cut","url":"u"},{"title":"low \udc00","url":"u"}],"total":2}"#;
    assert!(
        serde_json::from_slice::<TabsUpdate>(cut).is_err(),
        "serde reads no lone surrogate"
    );
    let read: TabsUpdate = serde_json::from_slice(&well_formed(cut)).unwrap();
    assert_eq!(read.tabs[0].title, "\u{fffd} cut");
    assert_eq!(read.tabs[1].title, "low \u{fffd}");
    for kept in [
        br#"{"title":"\ud83d\ude00 smile"}"#.as_slice(),
        br#"{"title":"a \\ud800 written out"}"#.as_slice(),
        br#"{"title":"plain"}"#.as_slice(),
    ] {
        assert!(
            matches!(well_formed(kept), Cow::Borrowed(_)),
            "{}",
            String::from_utf8_lossy(kept)
        );
    }
}
