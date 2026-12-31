use super::*;
use crate::browser_wm::{OPENBOX_RC, OPENBOX_RC_XML};

#[test]
fn values_go_as_arguments_and_the_page_last() {
    let fonts = BrowserFonts {
        disk: Some("/dev/vdd".into()),
        conf: Some(FONTS_CONF_SEEN.into()),
    };
    let args = script_args(
        "sam",
        "/home/sam",
        (1440, 900),
        "{\"a\":1}",
        &fonts,
        Laid {
            update: Some("/var/cache/browser/abc"),
            limits: Some(crate::browser_limits::LIMITS_DIR),
            tab_host: Some("/run/guest-agent/system/guest-agent"),
        },
        Some("https://x.example/"),
    );
    assert_eq!(args.len(), 14);
    assert_eq!(
        &args[3..],
        [
            "sam",
            "/home/sam",
            "1440",
            "900",
            "{\"a\":1}",
            "/dev/vdd",
            FONTS_CONF_SEEN,
            "/var/cache/browser/abc",
            "/run/browser/limits",
            "/run/guest-agent/system/guest-agent",
            "https://x.example/"
        ]
    );
    let linux = script_args(
        "sam",
        "/home/sam",
        (1440, 900),
        "{}",
        &BrowserFonts {
            disk: None,
            conf: Some(FONTS_CONF_SEEN.into()),
        },
        Laid::default(),
        None,
    );
    assert_eq!(
        &linux[8..],
        ["", FONTS_CONF_SEEN, "", "", ""],
        "Linux: no disk, its own fontconfig, no override, no agent's limits, no tab list"
    );
    assert!(SCRIPT.contains("limits=${12} tabhost=${13}\nshift 13\n"));
    assert!(
        SCRIPT.contains(crate::browser_tab_host::tab_host!()),
        "the tab list's host is laid in"
    );
    assert!(SCRIPT.contains("for d in sys dev; do"));
    assert!(SCRIPT.contains(
        r#"mount -t proc -o hidepid=invisible,gid=proc proc "$root/proc" 2>/dev/null || mount -t proc proc "$root/proc""#
    ));
    assert!(DATA_SCRIPT.contains(
        r#"mount -t proc -o hidepid=invisible,gid=proc proc "$root/proc" 2>/dev/null || mount -t proc proc "$root/proc""#
    ));
    assert!(
        SCRIPT.contains("if [ -z \"$limits\" ]; then\n  for d in tmp home; do mount --rbind"),
        "the whole /home and /tmp are the browser's unless an agent may drive it"
    );
    assert!(DATA_SCRIPT.contains("for d in tmp home; do mount --rbind \"/$d\" \"$root/$d\"; done"));
    assert_eq!(
        SCRIPT.matches("$1").count(),
        1,
        "the values are read once, as arguments"
    );
}

#[test]
fn nothing_listens_on_a_network_and_nothing_is_named_after_us() {
    for must in [
        "-rfbport -1",
        "-nolisten tcp",
        "-rfbunixpath",
        "-SendPrimary=0",
        "-SendCutText=1",
        "-AcceptCutText=1",
        "-AcceptSetDesktopSize=1",
    ] {
        assert!(SCRIPT.contains(must), "{must}");
    }
    for text in [
        SCRIPT,
        OPENBOX_RC,
        OPENBOX_RC_XML,
        PREFS,
        KEPT_PREFS,
        KEPT_MARK,
        XDG_USER_DIRS,
        XDG_USER_DIRS_CONF,
        LAYER_DIR,
        VIEW_SOCKET,
        OPEN_SOCKET,
        BROWSER_BIN,
        PROFILE_SUBDIR,
        OVERRIDE_VOLUME_ID,
        OVERRIDE_CACHE_DIR,
        OVERRIDE_MOUNT_DIR,
    ] {
        let lower = text.to_lowercase();
        assert!(!lower.contains("anclav") && !lower.contains("enclave"));
    }
    assert!(PREFS.contains("ice.obfuscate_host_addresses\", true"));
    assert!(PREFS.contains("network.trr.mode\", 5"));
    assert!(!PREFS.contains("ice.no_host\", true"));
    assert!(
        PREFS.contains("gmp-manager.updateEnabled\", false"),
        "no plugin downloads"
    );
    // The machine has no window manager and the app shows the browser's own
    // window: a page's `window.open` opens a tab there, never a window
    // placed outside the shown rectangle (ADR 0009).
    assert!(PREFS.contains("browser.link.open_newwindow\", 3"));
    assert!(PREFS.contains("browser.link.open_newwindow.restriction\", 0"));
    assert!(PREFS.contains("browser.link.open_newwindow.override.external\", 3"));
    assert!(SCRIPT.contains(&format!("echo {READY_LINE}")));
    assert!(SCRIPT.contains("command -v openbox"));
    assert!(SCRIPT.contains("openbox --config-file /run/view/openbox-rc.xml"));
    assert!(
        OPENBOX_RC_XML.contains(
            r#"<application type="normal"><decor>no</decor><maximized>yes</maximized></application>"#
        )
    );
    assert!(OPENBOX_RC_XML.contains(r#"<keybind key="A-Tab">"#));
    assert!(OPENBOX_RC_XML.contains(r#"<action name="NextWindow">"#));
    assert!(OPENBOX_RC_XML.contains(r#"<keybind key="A-S-Tab">"#));
    assert!(OPENBOX_RC_XML.contains(r#"<action name="PreviousWindow">"#));
    assert!(OPENBOX_RC_XML.contains("<theme><keepBorder>no</keepBorder></theme>"));
    assert!(
        OPENBOX_RC_XML
            .contains("<margins><top>0</top><bottom>0</bottom><left>0</left><right>0</right></margins>")
    );
    assert_eq!(
        http3_pref(false),
        "user_pref(\"network.http.http3.enable\", false);\n"
    );
    assert_eq!(
        http3_pref(true),
        "user_pref(\"network.http.http3.enable\", true);\n"
    );
}

#[test]
fn a_systems_fontconfig_reads_only_its_groups_and_the_persons_fonts() {
    let groups = r#"{"groups":["L","LM"],"readBy":{"lin":["L","LM","LMW","LW"],"win":["LMW","LW","MW","W"],"mac":["LM","LMW","M","MW"]}}"#;
    assert_eq!(
        font_groups(groups, BrowserOs::Windows).unwrap(),
        ["LMW", "LW", "MW", "W"]
    );
    assert_eq!(
        font_groups(groups, BrowserOs::Linux).unwrap(),
        ["L", "LM", "LMW", "LW"]
    );
    assert_eq!(font_groups("{}", BrowserOs::MacOs), None);
    let template = "<fontconfig>\n\t<dir prefix=\"cwd\">fonts</dir>\n</fontconfig>";
    let conf = fonts_conf(template, &["/opt/browser/fonts/LM".into(), FONTS_DIR.into()]).unwrap();
    assert_eq!(
        conf,
        "<fontconfig>\n\t<dir>/opt/browser/fonts/LM</dir>\n\t<dir>/usr/share/fonts</dir>\n</fontconfig>"
    );
    assert_eq!(fonts_conf("<fontconfig/>", &[]), None);
    assert!(SCRIPT.contains("mount -t iso9660 -o ro,nodev,nosuid,noexec"));
}

/// Extracts the value literal of a `user_pref("key", <value>);` line.
fn pref_value<'a>(prefs: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("user_pref(\"{key}\", ");
    prefs.lines().find_map(|line| {
        let rest = line.trim().strip_prefix(&prefix)?;
        rest.strip_suffix(");")
    })
}

#[test]
fn memory_caps_and_env_limits_are_enforced_on_every_launch() {
    assert!(
        SCRIPT.contains("MALLOC_ARENA_MAX=2 Xvnc"),
        "Xvnc must cap glibc malloc arenas"
    );
    assert!(
        SCRIPT.contains("GTK_OVERLAY_SCROLLING=1"),
        "camoufox environment must enable GTK floating overlay scrollbars"
    );
    assert!(
        SCRIPT.contains("-FrameRate 60 -CompareFB 1"),
        "Xvnc must run at 60 fps with framebuffer diffing enabled"
    );
    assert!(
        SCRIPT.contains(
            "LP_NUM_THREADS=\"$lp_threads\" MALLOC_ARENA_MAX=2 MESA_SHADER_CACHE_MAX_SIZE=64M \\\n      /opt/browser/camoufox"
        ),
        "camoufox must cap llvmpipe threads dynamically, malloc arenas, and shader cache"
    );

    let expected = [
        ("browser.tabs.unloadOnLowMemory", "true"),
        ("browser.low_commit_space_threshold_mb", "768"),
        ("browser.low_commit_space_threshold_percent", "20"),
        ("browser.tabs.min_inactive_duration_before_unload", "300000"),
        ("browser.sessionstore.restore_on_demand", "true"),
        ("browser.sessionstore.restore_tabs_lazily", "true"),
        ("image.mem.surfacecache.max_size_kb", "65536"),
        ("image.mem.surfacecache.min_expiration_ms", "30000"),
        ("browser.cache.memory.capacity", "32768"),
        ("browser.cache.memory.max_entry_size", "4096"),
        ("media.memory_cache_max_size", "8192"),
        ("media.memory_caches_combined_limit_kb", "32768"),
        ("media.memory_caches_combined_limit_pc_sysmem", "2"),
        ("browser.sessionhistory.max_total_viewers", "1"),
        ("dom.ipc.processCount", "2"),
        ("dom.ipc.processCount.webIsolated", "1"),
        ("dom.ipc.processPrelaunch.fission.number", "1"),
        ("javascript.options.mem.nursery.max_kb", "16384"),
        ("javascript.options.mem.high_water_mark", "128"),
        ("javascript.options.mem.gc_min_empty_chunk_count", "1"),
        ("javascript.options.mem.gc_max_empty_chunk_count", "2"),
        ("javascript.options.mem.gc_balanced_heap_limits", "true"),
        ("widget.gtk.overlay-scrollbars.enabled", "true"),
        ("general.smoothScroll.msdPhysics.enabled", "true"),
    ];
    for (key, value) in expected {
        assert_eq!(pref_value(PREFS, key), Some(value), "missing or wrong pref {key}");
    }
    assert_eq!(
        pref_value(PREFS, "memory.free_dirty_pages"),
        None,
        "legacy no-op pref must not be set"
    );
    for per_os_pref in [
        "ui.useOverlayScrollbars",
        "widget.non-native-theme.scrollbar.style",
        "widget.non-native-theme.scrollbar.size.override",
    ] {
        assert_eq!(
            pref_value(PREFS, per_os_pref),
            None,
            "{per_os_pref} must not be forced unconditionally across all OS personas"
        );
    }
}

#[test]
fn fingerprint_safety_invariants_are_never_violated() {
    for prefs in [PREFS, KEPT_PREFS] {
        assert_eq!(
            pref_value(prefs, "webgl.disabled"),
            None,
            "WebGL must never be disabled"
        );
        assert_ne!(
            pref_value(prefs, "fission.autostart"),
            Some("false"),
            "Fission must never be disabled"
        );
        assert_ne!(
            pref_value(prefs, "browser.cache.memory.enable"),
            Some("false"),
            "memory cache must stay enabled (no timing tell)"
        );
        assert_ne!(
            pref_value(prefs, "browser.sessionhistory.max_entries"),
            Some("0"),
            "session history entries must never be zeroed"
        );
    }

    let viewers: i32 = pref_value(PREFS, "browser.sessionhistory.max_total_viewers")
        .expect("max_total_viewers must be set")
        .parse()
        .expect("max_total_viewers must be an integer");
    assert!(
        viewers >= 1,
        "BFCache must stay enabled (max_total_viewers >= 1 so pageshow.persisted stays true)"
    );

    // Persona hardwareConcurrency comes purely from CAMOU_CONFIG, never altered by SCRIPT or prefs.
    assert!(SCRIPT.contains("CAMOU_CONFIG=\"$config\""));
    assert!(!SCRIPT.contains("hardwareConcurrency"));
    assert!(!PREFS.contains("hardwareConcurrency"));
    assert!(!KEPT_PREFS.contains("hardwareConcurrency"));
}

#[test]
fn download_prefs_and_xdg_dirs_force_english_downloads_folder() {
    let prefs = download_dir_prefs(Path::new("/home/sam"));
    assert_eq!(pref_value(&prefs, "browser.download.folderList"), Some("2"));
    assert_eq!(
        pref_value(&prefs, "browser.download.dir"),
        Some("\"/home/sam/Downloads\"")
    );
    assert_eq!(
        pref_value(KEPT_PREFS, "browser.download.folderList"),
        None,
        "KEPT_PREFS must not set XDG localized folderList=1"
    );
    assert!(XDG_USER_DIRS.contains("XDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\n"));
    assert!(XDG_USER_DIRS.contains("XDG_DESKTOP_DIR=\"$HOME/Desktop\"\n"));
    assert_eq!(XDG_USER_DIRS_CONF, "enabled=False\n");
    let escaped = download_dir_prefs(Path::new(r#"/home/o"brien\test"#));
    assert_eq!(pref_value(&escaped, "browser.download.folderList"), Some("2"));
    assert_eq!(
        pref_value(&escaped, "browser.download.dir"),
        Some(r#""/home/o\"brien\\test/Downloads""#)
    );
    let lower = prefs.to_lowercase();
    assert!(!lower.contains("anclav") && !lower.contains("enclave"));
}
