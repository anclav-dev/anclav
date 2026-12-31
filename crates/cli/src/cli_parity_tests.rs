use std::path::Path;

use super::*;

#[test]
fn proxy_lib_check_and_import_parse() {
    assert!(matches!(
        Cli::try_parse_from(["anclav", "proxy-lib", "check"]).unwrap().cmd,
        Cmd::ProxyLib(proxy_lib::ProxyLibCmd::Check { id: None })
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "proxy-lib", "check", "0123456789ab"])
            .unwrap()
            .cmd,
        Cmd::ProxyLib(proxy_lib::ProxyLibCmd::Check { id: Some(id) }) if id == "0123456789ab"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "proxy-lib", "import", "/tmp/proxies.txt"])
            .unwrap()
            .cmd,
        Cmd::ProxyLib(proxy_lib::ProxyLibCmd::Import {
            source,
            replace_passwords: false,
            kind: proxy_lib::ProxyKindArg::Socks5,
        }) if source == "/tmp/proxies.txt"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "proxy-lib", "import", "-", "--kind", "http", "--replace-passwords"])
            .unwrap()
            .cmd,
        Cmd::ProxyLib(proxy_lib::ProxyLibCmd::Import {
            source,
            replace_passwords: true,
            kind: proxy_lib::ProxyKindArg::Http,
        }) if source == "-"
    ));
}

#[test]
fn reach_and_events_parse() {
    assert!(matches!(
        Cli::try_parse_from(["anclav", "reach", "work"]).unwrap().cmd,
        Cmd::Reach { id } if id == "work"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "ready", "work"]).unwrap().cmd,
        Cmd::Ready(ready::ReadyArgs { id, json: false }) if id == "work"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "ready", "work", "--json"]).unwrap().cmd,
        Cmd::Ready(ready::ReadyArgs { id, json: true }) if id == "work"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "events", "work"]).unwrap().cmd,
        Cmd::Events(events::EventsArgs { id, limit: 30 }) if id == "work"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "events", "work", "--limit", "50"])
            .unwrap()
            .cmd,
        Cmd::Events(events::EventsArgs { id, limit: 50 }) if id == "work"
    ));
}

#[test]
fn browser_update_and_browser_addons_parse() {
    assert!(matches!(
        Cli::try_parse_from(["anclav", "browser-update", "check"])
            .unwrap()
            .cmd,
        Cmd::BrowserUpdate(browser_update::BrowserUpdateCmd::Check)
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "browser-update", "download"])
            .unwrap()
            .cmd,
        Cmd::BrowserUpdate(browser_update::BrowserUpdateCmd::Download)
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "browser-addons", "work", "list"])
            .unwrap()
            .cmd,
        Cmd::BrowserAddons(browser_addons::BrowserAddonsArgs {
            profile,
            cmd: browser_addons::BrowserAddonsCmd::List,
        }) if profile == "work"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "browser-addons", "work", "install", "/tmp/ext.xpi"])
            .unwrap()
            .cmd,
        Cmd::BrowserAddons(browser_addons::BrowserAddonsArgs {
            profile,
            cmd: browser_addons::BrowserAddonsCmd::Install { path },
        }) if profile == "work" && path == Path::new("/tmp/ext.xpi")
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "browser-addons", "work", "enable", "ublock-origin"])
            .unwrap()
            .cmd,
        Cmd::BrowserAddons(browser_addons::BrowserAddonsArgs {
            profile,
            cmd: browser_addons::BrowserAddonsCmd::Enable { id },
        }) if profile == "work" && id == "ublock-origin"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "browser-addons", "work", "disable", "ublock-origin"])
            .unwrap()
            .cmd,
        Cmd::BrowserAddons(browser_addons::BrowserAddonsArgs {
            profile,
            cmd: browser_addons::BrowserAddonsCmd::Disable { id },
        }) if profile == "work" && id == "ublock-origin"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "browser-addons", "work", "rm", "ublock-origin"])
            .unwrap()
            .cmd,
        Cmd::BrowserAddons(browser_addons::BrowserAddonsArgs {
            profile,
            cmd: browser_addons::BrowserAddonsCmd::Rm { id },
        }) if profile == "work" && id == "ublock-origin"
    ));
}

#[test]
fn set_persona_and_template_parse() {
    assert!(matches!(
        Cli::try_parse_from(["anclav", "set", "work", "--persona", "on"])
            .unwrap()
            .cmd,
        Cmd::Set(a) if a.id == "work" && a.persona == Some(server::OnOff::On)
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "set", "work", "--persona", "off"])
            .unwrap()
            .cmd,
        Cmd::Set(a) if a.id == "work" && a.persona == Some(server::OnOff::Off)
    ));
    assert!(Cli::try_parse_from(["anclav", "set", "work", "--persona", "maybe"]).is_err());

    assert!(matches!(
        Cli::try_parse_from(["anclav", "set", "work", "--agents", "on"])
            .unwrap()
            .cmd,
        Cmd::Set(a) if a.id == "work" && a.agents == Some(server::OnOff::On)
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "set", "work", "--agents", "off"])
            .unwrap()
            .cmd,
        Cmd::Set(a) if a.id == "work" && a.agents == Some(server::OnOff::Off)
    ));
    assert!(Cli::try_parse_from(["anclav", "set", "work", "--agents", "maybe"]).is_err());

    assert!(matches!(
        Cli::try_parse_from(["anclav", "new", "Safe", "--agents", "off"])
            .unwrap()
            .cmd,
        Cmd::New(a) if a.name == "Safe" && a.agents == Some(server::OnOff::Off)
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "new", "Coder", "--agents", "on"])
            .unwrap()
            .cmd,
        Cmd::New(a) if a.name == "Coder" && a.agents == Some(server::OnOff::On)
    ));
    assert!(Cli::try_parse_from(["anclav", "new", "Bad", "--agents", "maybe"]).is_err());

    assert!(matches!(
        Cli::try_parse_from(["anclav", "template", "list"]).unwrap().cmd,
        Cmd::Template(template::TemplateCmd::List)
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "template", "rm", "0123456789ab"])
            .unwrap()
            .cmd,
        Cmd::Template(template::TemplateCmd::Rm { id }) if id == "0123456789ab"
    ));
}

#[test]
fn port_bridge_commands_parse() {
    assert!(matches!(
        Cli::try_parse_from(["anclav", "ports", "work"]).unwrap().cmd,
        Cmd::Ports { id } if id == "work"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "port-open", "work", "5173"]).unwrap().cmd,
        Cmd::PortOpen(ports::PortArgs { id, port: 5173 }) if id == "work"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "port-close", "work", "5173"]).unwrap().cmd,
        Cmd::PortClose(ports::PortArgs { id, port: 5173 }) if id == "work"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "port-pin", "work", "3000"]).unwrap().cmd,
        Cmd::PortPin(ports::PortPinArgs { id, port: 3000, off: false }) if id == "work"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "port-pin", "work", "3000", "--off"])
            .unwrap()
            .cmd,
        Cmd::PortPin(ports::PortPinArgs { id, port: 3000, off: true }) if id == "work"
    ));
}

#[test]
fn bundle_commands_parse_without_passphrase_flag() {
    assert!(matches!(
        Cli::try_parse_from([
            "anclav", "export", "work", "/tmp/work.anclav", "--with-disk", "--no-secrets",
            "--passphrase-file", "/tmp/pw"
        ])
        .unwrap()
        .cmd,
        Cmd::Export(bundle::ExportArgs {
            profile,
            out,
            with_disk: true,
            no_secrets: true,
            passphrase_file: Some(pw),
        }) if profile == "work" && out == Path::new("/tmp/work.anclav") && pw == Path::new("/tmp/pw")
    ));
    assert!(matches!(
        Cli::try_parse_from([
            "anclav", "import", "/tmp/work.anclav", "--name", "Work Copy",
            "--passphrase-file", "/tmp/pw"
        ])
        .unwrap()
        .cmd,
        Cmd::Import(bundle::ImportArgs {
            path,
            name: Some(name),
            passphrase_file: Some(pw),
        }) if path == Path::new("/tmp/work.anclav") && name == "Work Copy" && pw == Path::new("/tmp/pw")
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "inspect-bundle", "/tmp/work.anclav"])
            .unwrap()
            .cmd,
        Cmd::InspectBundle(bundle::InspectBundleArgs { path, passphrase_file: None })
            if path == Path::new("/tmp/work.anclav")
    ));
    // Must never accept a raw `--passphrase` argument.
    assert!(
        Cli::try_parse_from(["anclav", "export", "work", "/tmp/w.anclav", "--passphrase", "abc"]).is_err()
    );
}

#[test]
fn set_icon_and_color_parse() {
    use anclav_domain::{ProfileColor, ProfileIcon};

    assert!(matches!(
        Cli::try_parse_from(["anclav", "set", "work", "--icon", "rocket", "--color", "copper"])
            .unwrap()
            .cmd,
        Cmd::Set(a) if a.id == "work"
            && a.icon == Some(ProfileIcon::Rocket)
            && a.color == Some(ProfileColor::Copper)
    ));
    assert!(Cli::try_parse_from(["anclav", "set", "work", "--icon", "nope"]).is_err());
    assert!(Cli::try_parse_from(["anclav", "set", "work", "--color", "magenta"]).is_err());
}

#[test]
fn harness_cache_commands_parse() {
    assert!(matches!(
        Cli::try_parse_from(["anclav", "harness-cache", "status"])
            .unwrap()
            .cmd,
        Cmd::HarnessCache(harness_cache::HarnessCacheCmd::Status)
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "harness-cache", "clear"])
            .unwrap()
            .cmd,
        Cmd::HarnessCache(harness_cache::HarnessCacheCmd::Clear)
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "harness-cache", "prefetch", "claude-code"])
            .unwrap()
            .cmd,
        Cmd::HarnessCache(harness_cache::HarnessCacheCmd::Prefetch {
            harness: Some(h),
            all: false,
        }) if h == "claude-code"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "harness-cache", "prefetch", "--all"])
            .unwrap()
            .cmd,
        Cmd::HarnessCache(harness_cache::HarnessCacheCmd::Prefetch {
            harness: None,
            all: true,
        })
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "mcp"]).unwrap().cmd,
        Cmd::Mcp
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "encrypt", "work"]).unwrap().cmd,
        Cmd::Encrypt { id } if id == "work"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "snapshot", "create", "work"]).unwrap().cmd,
        Cmd::Snapshot(snapshot::SnapshotCmd::Create { profile, name: None }) if profile == "work"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "snapshot", "create", "work", "--name", "Pre-upgrade"])
            .unwrap()
            .cmd,
        Cmd::Snapshot(snapshot::SnapshotCmd::Create { profile, name: Some(n) })
            if profile == "work" && n == "Pre-upgrade"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "snapshot", "list", "work", "--json"])
            .unwrap()
            .cmd,
        Cmd::Snapshot(snapshot::SnapshotCmd::List { profile, json: true }) if profile == "work"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "snapshot", "restore", "work", "s-1000-abcd1234"])
            .unwrap()
            .cmd,
        Cmd::Snapshot(snapshot::SnapshotCmd::Restore { profile, snapshot_id })
            if profile == "work" && snapshot_id == "s-1000-abcd1234"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "snapshot", "delete", "work", "s-1000-abcd1234"])
            .unwrap()
            .cmd,
        Cmd::Snapshot(snapshot::SnapshotCmd::Delete { profile, snapshot_id })
            if profile == "work" && snapshot_id == "s-1000-abcd1234"
    ));
}

#[test]
fn doctor_and_bug_report_parse() {
    assert!(matches!(
        Cli::try_parse_from(["anclav", "doctor", "--yes", "--new-scope", "--json", "--offline"])
            .unwrap()
            .cmd,
        Cmd::Doctor(doctor::DoctorArgs {
            yes: true,
            new_scope: true,
            json: true,
            offline: true,
            downgrade_data: false,
        })
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "doctor", "--downgrade-data"])
            .unwrap()
            .cmd,
        Cmd::Doctor(doctor::DoctorArgs {
            downgrade_data: true,
            ..
        })
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "bug-report"]).unwrap().cmd,
        Cmd::BugReport(bug_report::BugReportArgs { output: None })
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "bug-report", "--output", "/tmp/report.txt"])
            .unwrap()
            .cmd,
        Cmd::BugReport(bug_report::BugReportArgs { output: Some(p) })
            if p == Path::new("/tmp/report.txt")
    ));
}

#[test]
fn recovery_key_lock_all_and_new_circuit_parse() {
    assert!(matches!(
        Cli::try_parse_from(["anclav", "secrets", "recovery-key"])
            .unwrap()
            .cmd,
        Cmd::Secrets(secrets::SecretsCmd::RecoveryKey)
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "secrets", "recover"]).unwrap().cmd,
        Cmd::Secrets(secrets::SecretsCmd::Recover)
    ));
    // `secrets recover` must never accept a recovery key on argv.
    assert!(Cli::try_parse_from(["anclav", "secrets", "recover", "ANCL-12345"]).is_err());

    assert!(matches!(
        Cli::try_parse_from(["anclav", "lock-all"]).unwrap().cmd,
        Cmd::LockAll
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "new-circuit", "work"]).unwrap().cmd,
        Cmd::NewCircuit { id } if id == "work"
    ));
    assert!(Cli::try_parse_from(["anclav", "new-circuit"]).is_err());
}
