use super::*;

#[test]
fn doctor_completes_all_checks_and_returns_false_on_failures_even_when_vault_unreadable() {
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = Ctx::for_tests(dir.path());
    // Corrupt settings.json so vault.current() / orphan_secrets fails.
    std::fs::write(ctx.settings.path(), "{not valid json").unwrap();
    let ok = run(
        &mut ctx,
        &DoctorArgs {
            yes: false,
            new_scope: false,
            json: true,
            offline: true,
            downgrade_data: false,
        },
    )
    .unwrap();
    assert!(
        !ok,
        "missing vmm/image and broken vault must report non-zero status"
    );
}

#[test]
fn json_ok_field_matches_exit_status_even_with_advisory_warnings() {
    use anclav_store_fs::diagnostics::{CheckStatus, DoctorCheck};

    let warn_report = DoctorReport {
        checks: vec![DoctorCheck {
            id: "ssh",
            label: "SSH config",
            status: CheckStatus::Warn,
            summary: "advisory".into(),
            detail: None,
        }],
    };
    let git_warnings = vec!["WARNING: git is older than 2.45.1".to_owned()];
    let payload = json_payload(&warn_report, &git_warnings, &[], Some(0), false, None, None);
    assert_eq!(payload["ok"], json!(!warn_report.has_failures()));
    assert_eq!(payload["ok"], json!(true));
    assert_eq!(payload["gitWarnings"], json!(git_warnings));
    assert_eq!(payload["downgradedFrom"], json!(null));

    let fail_report = DoctorReport {
        checks: vec![DoctorCheck {
            id: "runtime",
            label: "Runtime",
            status: CheckStatus::Fail,
            summary: "missing".into(),
            detail: None,
        }],
    };
    let fail_payload = json_payload(&fail_report, &[], &[], Some(0), false, None, Some(99));
    assert_eq!(fail_payload["ok"], json!(!fail_report.has_failures()));
    assert_eq!(fail_payload["ok"], json!(false));
    assert_eq!(fail_payload["downgradedFrom"], json!(99));
}

#[test]
fn a_deliberate_downgrade_lets_this_copy_change_data_a_newer_format_marked() {
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = Ctx::for_tests(dir.path());
    let mark = ctx.layout.home().join("data-format.json");
    std::fs::write(
        &mark,
        format!(r#"{{"format":{}}}"#, anclav_store_fs::DATA_FORMAT + 1),
    )
    .unwrap();
    let refused = ctx.settings.update(|s| s.ssh_config = true).unwrap_err();
    assert!(refused.to_string().contains("--downgrade-data"), "{refused}");
    let args = DoctorArgs {
        yes: false,
        new_scope: false,
        json: true,
        offline: true,
        downgrade_data: true,
    };
    let mut out = Vec::new();
    run_with_writer(&mut ctx, &args, &mut out).unwrap();
    let stdout = String::from_utf8(out).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&stdout)
        .expect("--downgrade-data --json stdout must be strictly valid JSON without plain-text preamble");
    assert_eq!(parsed["downgradedFrom"], json!(anclav_store_fs::DATA_FORMAT + 1));
    assert!(!stdout.contains("WARNING:"), "unexpected plain-text preamble: {stdout}");
    ctx.settings.update(|s| s.ssh_config = true).unwrap();

    // A second `--downgrade-data --json` when already at the current format emits `downgradedFrom: null`
    // and still prints no plain-text preamble to stdout.
    let mut out2 = Vec::new();
    run_with_writer(&mut ctx, &args, &mut out2).unwrap();
    let stdout2 = String::from_utf8(out2).unwrap();
    let parsed2: serde_json::Value = serde_json::from_str(&stdout2)
        .expect("no-op --downgrade-data --json stdout must still be valid JSON");
    assert!(parsed2["downgradedFrom"].is_null(), "{parsed2}");
    assert!(!stdout2.contains("nothing changed"), "{stdout2}");
}

#[test]
fn downgrade_data_human_mode_prints_warning_to_stdout() {
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = Ctx::for_tests(dir.path());
    let mark = ctx.layout.home().join("data-format.json");
    std::fs::write(
        &mark,
        format!(r#"{{"format":{}}}"#, anclav_store_fs::DATA_FORMAT + 1),
    )
    .unwrap();
    let args = DoctorArgs {
        yes: false,
        new_scope: false,
        json: false,
        offline: true,
        downgrade_data: true,
    };
    let mut out = Vec::new();
    run_with_writer(&mut ctx, &args, &mut out).unwrap();
    let stdout = String::from_utf8(out).unwrap();
    assert!(
        stdout.contains("WARNING: this data was written by a newer anclav"),
        "{stdout}"
    );
}
