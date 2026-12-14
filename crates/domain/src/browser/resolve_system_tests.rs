//! Windows and macOS personas: what each claims, together, and what a change
//! of system resets (ADR 0013, step 3).

use super::*;

fn os(o: BrowserOs) -> BrowserChange {
    BrowserChange::Os(Setting::Custom(o))
}

fn texts(v: &Value) -> Vec<&str> {
    v.as_array().unwrap().iter().filter_map(Value::as_str).collect()
}

#[test]
fn windows_claims_its_system_together_and_says_what_shows() {
    let r = with(vec![os(BrowserOs::Windows)]).resolve(&device(), &MACHINE, None);
    let c = &r.config;
    let ua = c["navigator.userAgent"].as_str().unwrap();
    assert!(
        ua.starts_with("Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:"),
        "{ua}"
    );
    assert_eq!(c["navigator.userAgent"], c["headers.User-Agent"]);
    assert_eq!(
        (&c["navigator.platform"], &c["navigator.oscpu"]),
        (&json!("Win32"), &json!("Windows NT 10.0; Win64; x64"))
    );
    assert_eq!(c["cpu:arch"], "x86", "Windows is an x86 claim");
    assert!(matches!(pref(&r, "general.cpu_identity"), Some(v) if *v == json!(1) || *v == json!(2)));
    assert_eq!(c["input:windowsKeyboard"], true);
    assert_eq!(pref(&r, "javascript.options.use_ucrt_math"), Some(&json!(true)));
    assert_eq!(
        pref(&r, "widget.non-native-theme.scrollbar.style"),
        Some(&json!(5))
    );
    assert_eq!(pref(&r, "ui.useOverlayScrollbars"), Some(&json!(0)));
    assert_eq!(pref(&r, "widget.non-native-theme.scrollbar.size.override"), None);
    // On Windows' desktop: the task bar below, origin at avail_at, live window size unpinned.
    let free = c["screen.height"].as_u64().unwrap() - 48;
    assert_eq!(c["screen.availHeight"].as_u64(), Some(free), "{c:?}");
    assert_eq!(
        (&c["window.screenX"], &c["window.screenY"]),
        (&json!(0), &json!(0))
    );
    for unpinned in [
        "window.outerWidth",
        "window.outerHeight",
        "window.innerWidth",
        "window.innerHeight",
    ] {
        assert!(!c.contains_key(unpinned), "{unpinned} must stay dynamic");
    }
    let renderer = c["webGl:renderer"].as_str().unwrap();
    assert!(
        c["webGl:vendor"].as_str().unwrap().starts_with("Google Inc.") && renderer.contains("Direct3D11")
    );
    // A German display: the German pack's voices, none of the computer's.
    let voices = c["voices"].as_array().unwrap();
    assert!(
        !voices.is_empty() && voices.iter().all(|v| v["lang"] == "de-DE"),
        "{voices:?}"
    );
    let fonts = texts(&c["fonts"]);
    assert!(fonts.contains(&"Segoe UI") && !fonts.contains(&"DejaVu Sans"));
    let mics = texts(&c["mediaDevices:microphoneLabels"]);
    assert!(mics.iter().all(|l| !l.starts_with("Monitor of")), "{mics:?}");
    assert_eq!(
        codes(&r),
        vec![(
            BrowserSetting::System,
            Level::Warn,
            &Finding::ClaimedSystem {
                os: BrowserOs::Windows
            }
        )]
    );
}

#[test]
fn macos_is_apple_silicon_with_its_ratio_voices_and_fonts() {
    let mac = with(vec![os(BrowserOs::MacOs)]);
    assert_eq!(mac.screen(), (1440, 900), "a size macOS has stays");
    let r = mac.resolve(&device(), &MACHINE, None);
    let c = &r.config;
    assert_eq!(
        (&c["navigator.platform"], &c["cpu:arch"]),
        (&json!("MacIntel"), &json!("arm"))
    );
    assert_eq!(
        (&c["window.devicePixelRatio"], &c["screen.colorDepth"]),
        (&json!(2), &json!(30))
    );
    assert_eq!(c["webGl:vendor"], "Apple");
    let voices = c["voices"].as_array().unwrap();
    assert!(
        voices
            .iter()
            .any(|v| v["name"] == "Samantha" && v["isDefault"] == true)
    );
    assert!(texts(&c["fonts"]).contains(&"Helvetica Neue"));
    assert_eq!(
        pref(&r, "mousewheel.system_scroll_override.enabled"),
        Some(&json!(false))
    );
    assert_eq!(
        pref(&r, "widget.non-native-theme.scrollbar.style"),
        Some(&json!(1))
    );
    assert_eq!(pref(&r, "ui.useOverlayScrollbars"), Some(&json!(1)));
    assert_eq!(
        pref(&r, "widget.non-native-theme.scrollbar.size.override"),
        Some(&json!(8))
    );
    // Linux: an x86_64 desktop, computed as one; the browser's own renderer,
    // nothing of Windows, and nothing to warn of.
    let lin = persona().resolve(&device(), &MACHINE, None);
    assert_eq!(
        pref(&lin, "widget.non-native-theme.scrollbar.style"),
        Some(&json!(2))
    );
    assert_eq!(pref(&lin, "ui.useOverlayScrollbars"), Some(&json!(1)));
    assert_eq!(
        pref(&lin, "widget.non-native-theme.scrollbar.size.override"),
        Some(&json!(8))
    );
    assert_eq!(
        pref(&lin, "widget.non-native-theme.gtk.scrollbar.round-thumb"),
        Some(&json!(true))
    );
    assert_eq!(
        pref(&lin, "widget.non-native-theme.gtk.scrollbar.allow-buttons"),
        Some(&json!(false))
    );
    assert_eq!(
        pref(&lin, "widget.gtk.overlay-scrollbars.enabled"),
        Some(&json!(true))
    );
    let c = &lin.config;
    assert_eq!(
        (&c["navigator.platform"], &c["navigator.oscpu"], &c["cpu:arch"]),
        (&json!("Linux x86_64"), &json!("Linux x86_64"), &json!("x86"))
    );
    assert!(
        c["navigator.userAgent"]
            .as_str()
            .unwrap()
            .contains("(X11; Linux x86_64; rv:")
    );
    assert!(matches!(pref(&lin, "general.cpu_identity"), Some(v) if *v == json!(1) || *v == json!(2)));
    assert!(!c.contains_key("input:windowsKeyboard"));
    assert!(matches!(c["webGl:vendor"].as_str(), Some("Intel" | "AMD")));
    assert!(!c["webGl:renderer"].as_str().unwrap().contains("llvmpipe"));
    assert!(codes(&lin).is_empty());
}

#[test]
fn the_free_area_webgl_limits_and_cpu_are_the_claimed_machines() {
    let keys = |c: &Map<String, Value>, names: [&str; 4]| names.map(|k| c[k].as_u64().unwrap());
    let avail = [
        "screen.availWidth",
        "screen.availHeight",
        "screen.availLeft",
        "screen.availTop",
    ];
    for (system, (w, h), free) in [
        (BrowserOs::Windows, (1536, 864), [1536, 816, 0, 0]),
        (BrowserOs::Windows, (1920, 1080), [1920, 1032, 0, 0]),
        (BrowserOs::MacOs, (1440, 900), [1440, 824, 0, 25]),
        (BrowserOs::Linux, (1366, 768), [1366, 768, 0, 0]),
    ] {
        let r = with(vec![os(system), BrowserChange::Screen((w, h))]).resolve(&device(), &MACHINE, None);
        assert_eq!(keys(&r.config, avail), free, "{system:?} at {w}×{h}");
        let sx = r.config["window.screenX"].as_u64().unwrap();
        let sy = r.config["window.screenY"].as_u64().unwrap();
        assert_eq!((sx, sy), (free[2], free[3]), "origin at avail_at");
        assert!(sx + free[0] <= u64::from(w) && sy + free[1] <= u64::from(h));
    }
    let intel_igpu = WebGlPair::new(
        "Google Inc. (Intel)",
        "ANGLE (Intel, Intel(R) HD Graphics 400 Direct3D11 vs_5_0 ps_5_0), or similar",
    )
    .unwrap();
    let amd_igpu = WebGlPair::new(
        "Google Inc. (AMD)",
        "ANGLE (AMD, Radeon HD 3200 Graphics Direct3D11 vs_5_0 ps_5_0), or similar",
    )
    .unwrap();
    for seed in 0..40 {
        for (pair, maker, identity) in [(&intel_igpu, "intel", 1), (&amd_igpu, "amd", 2)] {
            let r = BrowserPersona::new((1920, 1080), seed)
                .unwrap()
                .changed(os(BrowserOs::Windows))
                .and_then(|p| p.changed(BrowserChange::WebGl(Setting::Custom(pair.clone()))))
                .unwrap()
                .resolve(&device(), &MACHINE, None);
            let c = &r.config;
            assert_eq!(c["cpu:manufacturer"], maker, "an integrated GPU's own CPU");
            assert_eq!(pref(&r, "general.cpu_identity"), Some(&json!(identity)));
            assert_eq!(c["webGl:parameters"]["3379"], 16384, "MAX_TEXTURE_SIZE");
            assert!(texts(&c["webGl2:supportedExtensions"]).contains(&"EXT_texture_norm16"));
            assert_eq!(pref(&r, "webgl.enable-webgl2"), Some(&json!(true)));
        }
    }
    let mac = with(vec![os(BrowserOs::MacOs)]).resolve(&device(), &MACHINE, None);
    assert_eq!(
        mac.config["webGl:parameters"]["3379"], 8192,
        "as recorded on Apple M1"
    );
    let lin = persona().resolve(&device(), &MACHINE, None);
    assert!(!lin.config.contains_key("webGl:parameters"), "the machine's own");
    assert_eq!(pref(&lin, "webgl.enable-webgl2"), None);
}

#[test]
fn another_system_resets_what_it_has_not_and_a_choice_of_another_is_refused() {
    let linux_pair = WebGlPair::new(WEBGL_PAIRS[0].0, WEBGL_PAIRS[0].1).unwrap();
    let p = with(vec![
        BrowserChange::Screen((1366, 768)),
        BrowserChange::WebGl(Setting::Custom(linux_pair.clone())),
        BrowserChange::Voices(Setting::Custom(Voices::SpeechDispatcher)),
        os(BrowserOs::MacOs),
    ]);
    assert_eq!(p.screen(), (1280, 800), "macOS's most common size");
    assert_eq!((p.webgl(), p.voices()), (&Setting::Auto, &Setting::Auto));
    assert!(
        p.changed(BrowserChange::Screen((1366, 768))).is_err(),
        "not a Mac's"
    );
    let other = p
        .changed(BrowserChange::WebGl(Setting::Custom(linux_pair)))
        .unwrap();
    let r = other.resolve(&device(), &MACHINE, None);
    assert!(codes(&r).contains(&(BrowserSetting::WebGl, Level::Block, &Finding::OtherSystem)));
    assert_eq!(r.config["webGl:vendor"], "Apple", "«Auto» in its place");
    let back = other.changed(BrowserChange::Os(Setting::Auto)).unwrap();
    assert_eq!((back.os(), back.webgl()), (BrowserOs::Linux, &Setting::Auto));
    // Stored and read again, the system and its screen stay.
    let json = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<BrowserPersona>(&json).unwrap(), p);
}
