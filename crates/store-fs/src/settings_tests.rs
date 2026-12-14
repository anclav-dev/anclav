use super::*;

#[test]
fn defaults_until_saved_then_what_was_saved() {
    let home = tempfile::tempdir().unwrap();
    let store = FsSettings::new(Layout::new(home.path()));
    assert_eq!(store.load().unwrap(), Settings::default());
    let s = Settings {
        ssh_config: true,
        language: Some(Language::Ru),
        keybindings: BTreeMap::from([("sidebar.toggle".into(), "mod+shift+b".into())]),
        ..Settings::default()
    };
    store.update(|kept| *kept = s.clone()).unwrap();
    assert_eq!(store.load().unwrap(), s);
    store.update(|kept| kept.update_harnesses = false).unwrap();
    let off = store.load().unwrap();
    assert!(!off.update_harnesses, "kept off");
    assert!(off.ssh_config, "the rest as it was");
}

#[test]
fn missing_fields_read_as_defaults_and_unknown_ones_are_ignored() {
    let s: Settings = serde_json::from_str(r#"{"new_profiles":{"cores":2}}"#).unwrap();
    assert_eq!(s, Settings::default());
    assert_eq!(s.connection_log_days, DEFAULT_LOG_DAYS);
    let policy = s.idle.policy();
    assert_eq!(
        policy.stop_after,
        Some(Duration::from_secs(30 * 60)),
        "on unless turned off"
    );
    assert_eq!(policy.give_back_after, Some(Duration::from_secs(3 * 60)));
    assert!(s.update_harnesses, "on unless turned off");
    assert!(s.menu_bar_icon, "shown unless turned off");
    assert!(!s.strip_upload_metadata, "off unless turned on");
    assert!(!s.mcp_enabled, "off unless turned on");
    let on: Settings = serde_json::from_str(r#"{"strip_upload_metadata":true,"mcp_enabled":true}"#).unwrap();
    assert!(on.strip_upload_metadata);
    assert!(on.mcp_enabled);
    let off: Settings = serde_json::from_str(r#"{"idle":{"stop":false}}"#).unwrap();
    assert_eq!(off.idle.policy().stop_after, None);
    assert!(off.idle.give_back_memory);
}

#[test]
fn language_round_trips_all_six_locales_and_rejects_unknown() {
    let expected = [
        (Language::En, "en"),
        (Language::Ru, "ru"),
        (Language::Zh, "zh"),
        (Language::Ja, "ja"),
        (Language::Ko, "ko"),
        (Language::Es, "es"),
    ];
    assert_eq!(Language::ALL.len(), expected.len());
    let home = tempfile::tempdir().unwrap();
    let store = FsSettings::new(Layout::new(home.path()));

    for (lang, code) in expected {
        assert_eq!(lang.as_str(), code);
        assert_eq!(lang.to_string(), code);
        assert_eq!(code.parse::<Language>().unwrap(), lang);

        let serialized = serde_json::to_string(&lang).unwrap();
        assert_eq!(serialized, format!(r#""{code}""#));
        assert_eq!(serde_json::from_str::<Language>(&serialized).unwrap(), lang);

        store.update(|s| s.language = Some(lang)).unwrap();
        assert_eq!(store.load().unwrap().language, Some(lang));
    }

    for bad in ["", "fr", "de", "EN", "zh-CN", "pt", "unknown"] {
        assert!(bad.parse::<Language>().is_err(), "FromStr must reject {bad:?}");
        let json = serde_json::to_string(bad).unwrap();
        assert!(
            serde_json::from_str::<Language>(&json).is_err(),
            "serde must reject {bad:?}"
        );
    }
}

#[test]
fn settings_cache_observes_external_updates_and_file_removal() {
    let home = tempfile::tempdir().unwrap();
    let app_store = FsSettings::new(Layout::new(home.path()));
    let cli_store = FsSettings::new(Layout::new(home.path()));

    assert!(!app_store.load().unwrap().ssh_config);
    cli_store.update(|s| s.ssh_config = true).unwrap();
    assert!(
        app_store.load().unwrap().ssh_config,
        "external write invalidates cache"
    );
    cli_store.update(|s| s.language = Some(Language::Ja)).unwrap();
    assert_eq!(app_store.load().unwrap().language, Some(Language::Ja));
    std::fs::remove_file(app_store.path()).unwrap();
    assert_eq!(app_store.load().unwrap(), Settings::default());
}

#[test]
fn ui_size_defaults_to_17_round_trips_and_clamps_out_of_range_values() {
    let home = tempfile::tempdir().unwrap();
    let store = FsSettings::new(Layout::new(home.path()));
    assert_eq!(store.load().unwrap().ui_size, DEFAULT_UI_SIZE);
    assert_eq!(DEFAULT_UI_SIZE, 17);

    let legacy: Settings = serde_json::from_str(r#"{"ssh_config":true}"#).unwrap();
    assert_eq!(legacy.ui_size, DEFAULT_UI_SIZE);

    store.update(|s| s.ui_size = 19).unwrap();
    assert_eq!(store.load().unwrap().ui_size, 19);

    std::fs::write(store.path(), r#"{"ui_size":99}"#).unwrap();
    assert_eq!(store.load().unwrap().ui_size, UI_SIZE_MAX);

    std::fs::write(store.path(), r#"{"ui_size":4}"#).unwrap();
    assert_eq!(store.load().unwrap().ui_size, UI_SIZE_MIN);
}
