use std::time::Duration;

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

#[test]
fn idle_settings_defaults_power_policy_tab_discard_and_legacy_json() {
    let d = IdleSettings::default();
    assert!(d.stop);
    assert_eq!(d.stop_after_s, 30 * 60);
    assert!(d.give_back_memory);
    assert_eq!(d.give_back_after_s, 3 * 60);
    assert!(d.browser_sleep);
    assert_eq!(d.browser_sleep_after_s, 10 * 60);
    assert!(d.tab_discard);
    assert_eq!(d.tab_discard_after_s, 15 * 60);
    assert!(d.battery_shorter_idle);
    assert_eq!(d.battery_stop_after_s, 10 * 60);
    assert_eq!(d.low_battery_stop_percent, 0);

    let ac = d.policy_for(false);
    assert_eq!(ac, d.policy());
    assert_eq!(ac.stop_after, Some(Duration::from_secs(30 * 60)));
    assert_eq!(ac.give_back_after, Some(Duration::from_secs(3 * 60)));
    assert_eq!(ac.browser_sleep_after, Some(Duration::from_secs(10 * 60)));
    assert!(!ac.keep_awake);

    // On battery with shorter idle enabled, stop_after clamps to min(stop_after_s, battery_stop_after_s).
    let batt = d.policy_for(true);
    assert_eq!(batt.stop_after, Some(Duration::from_secs(10 * 60)));
    assert_eq!(batt.browser_sleep_after, Some(Duration::from_secs(10 * 60)));

    // When stop_after_s is already shorter than battery_stop_after_s, min keeps stop_after_s.
    let short = IdleSettings {
        stop_after_s: 5 * 60,
        battery_stop_after_s: 10 * 60,
        ..d
    };
    assert_eq!(
        short.policy_for(true).stop_after,
        Some(Duration::from_secs(5 * 60))
    );

    // Disabling battery_shorter_idle keeps AC stop_after_s on battery.
    let no_batt_short = IdleSettings {
        battery_shorter_idle: false,
        ..d
    };
    assert_eq!(
        no_batt_short.policy_for(true).stop_after,
        Some(Duration::from_secs(30 * 60))
    );

    // Disabling browser_sleep yields browser_sleep_after = None.
    let no_bsleep = IdleSettings {
        browser_sleep: false,
        ..d
    };
    assert_eq!(no_bsleep.policy().browser_sleep_after, None);

    // tab_discard_minutes: normal, sub-minute floor to 1, and off -> 0.
    assert_eq!(d.tab_discard_minutes(), 15);
    let sub_min = IdleSettings {
        tab_discard: true,
        tab_discard_after_s: 30,
        ..d
    };
    assert_eq!(sub_min.tab_discard_minutes(), 1);
    let discard_off = IdleSettings {
        tab_discard: false,
        ..d
    };
    assert_eq!(discard_off.tab_discard_minutes(), 0);

    // Backward-compatible deserialization of pre-Stage-2 settings.json missing all new fields.
    let legacy: Settings = serde_json::from_str(
        r#"{"idle":{"stop":true,"stop_after_s":2400,"give_back_memory":false,"give_back_after_s":120}}"#,
    )
    .unwrap();
    assert_eq!(legacy.idle.stop_after_s, 2400);
    assert!(!legacy.idle.give_back_memory);
    assert_eq!(legacy.idle.give_back_after_s, 120);
    assert!(legacy.idle.browser_sleep);
    assert_eq!(legacy.idle.browser_sleep_after_s, 10 * 60);
    assert!(legacy.idle.tab_discard);
    assert_eq!(legacy.idle.tab_discard_after_s, 15 * 60);
    assert!(legacy.idle.battery_shorter_idle);
    assert_eq!(legacy.idle.battery_stop_after_s, 10 * 60);
    assert_eq!(legacy.idle.low_battery_stop_percent, 0);
}

#[test]
fn a_settings_file_that_cannot_be_parsed_is_an_error_kept_as_it_is_never_the_defaults() {
    let home = tempfile::tempdir().unwrap();
    let store = FsSettings::new(Layout::new(home.path()));
    let path = store.path();
    for damaged in [
        &br#"{"default_entry":{"kind":"future_kind"}}"#[..],
        b"",
        br#"{"default_entry":{"kind":"wireguard","#,
    ] {
        std::fs::write(&path, damaged).unwrap();
        let err = store.load().unwrap_err();
        let unreadable = err.downcast_ref::<SettingsUnreadable>().expect("typed error");
        assert_eq!(unreadable.path, path);
        let kept = unreadable.kept.clone().expect("a copy is kept");
        assert_eq!(
            std::fs::read(&kept).unwrap(),
            damaged,
            "the copy holds the damaged bytes"
        );
        assert!(err.to_string().contains("refused"), "{err}");
        assert!(
            store.update(|s| s.ssh_config = true).is_err(),
            "never overwritten"
        );
        assert_eq!(std::fs::read(&path).unwrap(), damaged, "left as it was");
    }
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        store.load().unwrap(),
        Settings::default(),
        "a missing file is a fresh install"
    );
}

#[test]
fn settings_a_newer_format_wrote_are_newer_data_never_damaged() {
    let home = tempfile::tempdir().unwrap();
    let store = FsSettings::new(Layout::new(home.path()));
    let bytes = br#"{"language":"de","default_entry":{"kind":"wireguard_v2"}}"#;
    std::fs::write(store.path(), bytes).unwrap();
    // No newer format marked: damaged, and the message says what removing costs.
    let damaged = store.load().unwrap_err();
    assert!(damaged.is::<SettingsUnreadable>(), "{damaged}");
    let said = damaged.to_string();
    assert!(
        said.contains("removing it instead turns the global entry hop"),
        "{said}"
    );
    // A newer format marked: newer data, update this copy.
    crate::data_format::tests::mark_as_written_by(home.path(), crate::data_format::DATA_FORMAT + 1);
    let newer = store.load().unwrap_err();
    let newer = newer
        .downcast_ref::<crate::data_format::DataFormatError>()
        .expect("newer data");
    assert!(newer.to_string().contains("update"), "{newer}");
    assert!(!newer.to_string().contains("remov"), "{newer}");
    assert_eq!(std::fs::read(store.path()).unwrap(), bytes, "left as it was");
}

#[test]
fn tool_ask_alert_defaults_to_notify_and_round_trips_all_modes() {
    let home = tempfile::tempdir().unwrap();
    let store = FsSettings::new(Layout::new(home.path()));
    assert_eq!(store.load().unwrap().tool_ask_alert, ToolAskAlert::Notify);

    let legacy: Settings = serde_json::from_str(r#"{"ssh_config":true}"#).unwrap();
    assert_eq!(legacy.tool_ask_alert, ToolAskAlert::Notify);

    for (mode, wire) in [
        (ToolAskAlert::Notify, "notify"),
        (ToolAskAlert::Focus, "focus"),
        (ToolAskAlert::Both, "both"),
    ] {
        let json = serde_json::to_string(&mode).unwrap();
        assert_eq!(json, format!(r#""{wire}""#));
        assert_eq!(serde_json::from_str::<ToolAskAlert>(&json).unwrap(), mode);
        store.update(|s| s.tool_ask_alert = mode).unwrap();
        assert_eq!(store.load().unwrap().tool_ask_alert, mode);
    }

    assert!(serde_json::from_str::<ToolAskAlert>(r#""silent""#).is_err());
}

#[test]
fn ssh_no_autostart_defaults_false_for_legacy_json_and_round_trips_true() {
    let home = tempfile::tempdir().unwrap();
    let store = FsSettings::new(Layout::new(home.path()));
    assert!(!store.load().unwrap().ssh_no_autostart);

    let legacy: Settings = serde_json::from_str(r#"{"ssh_config":true}"#).unwrap();
    assert!(!legacy.ssh_no_autostart);

    store.update(|s| s.ssh_no_autostart = true).unwrap();
    assert!(store.load().unwrap().ssh_no_autostart);

    let json = serde_json::to_string(&store.load().unwrap()).unwrap();
    let decoded: Settings = serde_json::from_str(&json).unwrap();
    assert!(decoded.ssh_no_autostart);
}
