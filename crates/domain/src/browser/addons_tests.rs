use super::*;

#[test]
fn parses_mv2_and_mv3_manifests_and_locale_messages() {
    let mv2 = br#"{
        "manifest_version": 2,
        "name": "__MSG_extName__",
        "version": "1.60.0",
        "permissions": ["storage", "tabs", "<all_urls>", "https://*.example.com/*"],
        "browser_specific_settings": { "gecko": { "id": "uBlock0@raymondhill.net" } }
    }"#;
    let msgs = br#"{"extName": {"message": "uBlock Origin"}}"#;
    let m = parse_manifest(mv2, Some(msgs), "0123456789abcdef").unwrap();
    assert_eq!(m.id.as_str(), "ublock0-raymondhill.net");
    assert_eq!(m.name, "uBlock Origin");
    assert_eq!(m.version, "1.60.0");
    assert_eq!(m.permissions, ["storage", "tabs"]);
    assert_eq!(m.host_permissions, ["<all_urls>", "https://*.example.com/*"]);

    let mv3 = br#"{
        "manifest_version": 3,
        "name": "Dark Reader",
        "version": "4.9.92",
        "permissions": ["storage"],
        "host_permissions": ["<all_urls>"]
    }"#;
    let m3 = parse_manifest(mv3, None, "abcdef0123456789abcdef").unwrap();
    assert_eq!(m3.id.as_str(), "addon-abcdef0123456789");
    assert_eq!(m3.permissions, ["storage"]);
    assert_eq!(m3.host_permissions, ["<all_urls>"]);
}

#[test]
fn parses_amo_urls_and_rejects_untrusted_hosts() {
    assert_eq!(
        parse_amo_slug("https://addons.mozilla.org/en-US/firefox/addon/ublock-origin/").unwrap(),
        "ublock-origin"
    );
    assert_eq!(
        parse_amo_slug("https://addons.mozilla.org/firefox/addon/bitwarden-password-manager/versions/")
            .unwrap(),
        "bitwarden-password-manager"
    );
    assert_eq!(parse_amo_slug("darkreader").unwrap(), "darkreader");
    for bad in [
        "",
        "http://addons.mozilla.org/firefox/addon/ublock-origin/",
        "https://evil.example/firefox/addon/ublock-origin/",
        "https://addons.mozilla.org/firefox/users/foo",
        "../etc/passwd",
        "bad slug",
    ] {
        assert_eq!(parse_amo_slug(bad), Err(AddonError::BadSource), "{bad}");
    }
}

#[test]
fn rejects_zipslip_and_unsafe_archive_paths() {
    assert_eq!(
        validate_archive_entry_path("manifest.json").unwrap(),
        "manifest.json"
    );
    assert_eq!(
        validate_archive_entry_path("js/background.js").unwrap(),
        "js/background.js"
    );
    for bad in [
        "",
        "/",
        "/etc/passwd",
        "../evil.js",
        "a/../../evil.js",
        "a/./b.js",
        "a\\b.js",
        "C:evil.js",
        "bad\0name",
    ] {
        assert_eq!(
            validate_archive_entry_path(bad),
            Err(AddonError::UnsafeArchive),
            "{bad}"
        );
    }
    let max_len = "a".repeat(ADDON_PATH_MAX);
    assert!(validate_archive_entry_path(&max_len).is_ok());
    let too_long = "a".repeat(ADDON_PATH_MAX + 1);
    assert_eq!(
        validate_archive_entry_path(&too_long),
        Err(AddonError::UnsafeArchive)
    );
    let max_depth = vec!["a"; ADDON_DEPTH_MAX].join("/");
    assert!(validate_archive_entry_path(&max_depth).is_ok());
    let too_deep = vec!["a"; ADDON_DEPTH_MAX + 1].join("/");
    assert_eq!(
        validate_archive_entry_path(&too_deep),
        Err(AddonError::UnsafeArchive)
    );
}

#[test]
fn the_gecko_id_is_read_as_the_browser_knows_it_and_never_as_a_pattern() {
    let id = |json: &str| manifest_gecko_id(json.as_bytes());
    let named = r#"{"browser_specific_settings": {"gecko": {"id": "uBlock0@raymondhill.net"}}}"#;
    assert_eq!(id(named).as_deref(), Some("uBlock0@raymondhill.net"));
    let older = r#"{"applications": {"gecko": {"id": "{d10d0bf8-f5b5-c8b4-a8b2-2b9879e08c5d}"}}}"#;
    assert_eq!(
        id(older).as_deref(),
        Some("{d10d0bf8-f5b5-c8b4-a8b2-2b9879e08c5d}")
    );
    for refused in [
        r#"{"name": "no id"}"#,
        r#"{"browser_specific_settings": {"gecko": {"id": "*"}}}"#,
        r#"{"browser_specific_settings": {"gecko": {"id": "a@b\"c"}}}"#,
        r#"{"browser_specific_settings": {"gecko": {"id": "plain"}}}"#,
        r#"{"browser_specific_settings": {"gecko": {"id": "{not-a-uuid}"}}}"#,
        "not json",
    ] {
        assert_eq!(id(refused), None, "{refused}");
    }
}

#[test]
fn our_own_extensions_ids_are_refused_for_an_add_on() {
    for id in [
        crate::TAB_LIST_ID,
        "Tab-List@localhost",
        "tab-sleeper@localhost",
        "TAB-SLEEPER@LOCALHOST",
    ] {
        let manifest = format!(
            r#"{{"name":"x","version":"1","browser_specific_settings":{{"gecko":{{"id":"{id}"}}}}}}"#
        );
        let parsed = parse_manifest(manifest.as_bytes(), None, &"a".repeat(64));
        assert!(matches!(parsed, Err(AddonError::BadId)), "{id}");
    }
}

#[test]
fn browser_specific_settings_without_id_falls_back_to_applications_and_blocks_reserved_in_both() {
    let sha = "a".repeat(64);
    let empty_bss_reserved_app = br#"{
        "name": "Reserved",
        "version": "1.0",
        "browser_specific_settings": {},
        "applications": { "gecko": { "id": "tab-list@localhost" } }
    }"#;
    assert_eq!(
        parse_manifest(empty_bss_reserved_app, None, &sha),
        Err(AddonError::BadId)
    );

    let legit_bss_reserved_app = br#"{
        "name": "Dual",
        "version": "1.0",
        "browser_specific_settings": { "gecko": { "id": "legit@example.com" } },
        "applications": { "gecko": { "id": "tab-sleeper@localhost" } }
    }"#;
    assert_eq!(
        parse_manifest(legit_bss_reserved_app, None, &sha),
        Err(AddonError::BadId)
    );

    let empty_bss_good_app = br#"{
        "name": "Good",
        "version": "1.0",
        "browser_specific_settings": {},
        "applications": { "gecko": { "id": "good@example.com" } }
    }"#;
    assert_eq!(
        manifest_gecko_id(empty_bss_good_app).as_deref(),
        Some("good@example.com")
    );
    let parsed = parse_manifest(empty_bss_good_app, None, &sha).unwrap();
    assert_eq!(parsed.id.as_str(), "good-example.com");
}
