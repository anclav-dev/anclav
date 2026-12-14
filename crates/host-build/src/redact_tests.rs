//! Unit tests for longest-first, case-insensitive, bounded log redaction.

use super::*;

fn test_redactor() -> LogRedactor {
    LogRedactor::new(&RedactConfig {
        project_name: "my-app".to_owned(),
        host_project_dir: PathBuf::from("/Users/Alice/My Code/my-app"),
        snapshot_dir: Some(PathBuf::from("/private/var/folders/xx/yy/T/build-42/work/my-app")),
        scratch_home: Some(PathBuf::from("/private/var/folders/xx/yy/T/build-42/home")),
        scratch_tmp: Some(PathBuf::from("/private/var/folders/xx/yy/T/build-42/tmp")),
        work_root: Some(PathBuf::from("/private/var/folders/xx/yy/T/build-42")),
        scratch_root: Some(PathBuf::from("/private/var/folders/xx/yy/T")),
        host_home: PathBuf::from("/Users/Alice"),
        host_username: "Alice".to_owned(),
        host_hostname: "Alices-MacBook-Pro.LOCAL".to_owned(),
    })
}

#[test]
fn scrubs_case_insensitive_percent_encoded_and_work_root_paths() {
    let r = test_redactor();
    assert_eq!(
        r.redact_line("error: /users/alice/my code/my-app/src/main.rs:12"),
        "error: /work/my-app/src/main.rs:12"
    );
    assert_eq!(
        r.redact_line("file:///Users/Alice/My%20Code/my-app/Cargo.toml"),
        "file:///work/my-app/Cargo.toml"
    );
    assert_eq!(
        r.redact_line("profile at /var/folders/xx/yy/T/build-42/profile.sb"),
        "profile at /tmp/build/profile.sb"
    );
    assert_eq!(
        r.redact_line("cache at /Users/Alice/.cargo/registry"),
        "cache at /home/user/.cargo/registry"
    );
}

#[test]
fn scrubs_case_insensitive_username_and_local_hostname_safely() {
    let r = test_redactor();
    let line = "built by ALICE@Alices-MacBook-Pro.local (host alices-macbook-pro); var malice unused";
    let scrubbed = r.redact_line(line);
    assert_eq!(
        scrubbed,
        "built by user@workstation (host workstation); var malice unused"
    );
}

#[test]
fn short_username_only_scrubs_contextual_forms_and_paths() {
    let r = LogRedactor::new(&RedactConfig {
        project_name: "demo".to_owned(),
        host_project_dir: PathBuf::from("/Users/al/demo"),
        snapshot_dir: None,
        scratch_home: None,
        scratch_tmp: None,
        work_root: None,
        scratch_root: None,
        host_home: PathBuf::from("/Users/al"),
        host_username: "al".to_owned(),
        host_hostname: "mac-studio.local".to_owned(),
    });
    assert_eq!(
        r.redact_line("al@mac-studio.local user=al /Users/al/x let al = 1;"),
        "user@workstation user=user /home/user/x let al = 1;"
    );
}

#[test]
fn drops_truncated_trailing_line_and_streams_non_utf8_safely() {
    let r = test_redactor();
    let captured = b"line1 /Users/Alice/My Code/my-app/a.rs\npartial /Users/Ali";
    let clean = r.redact_captured_output(captured, true);
    assert_eq!(clean, "line1 /work/my-app/a.rs\n");
    assert!(!clean.contains("Ali"));

    let mut out = Vec::new();
    let mixed = b"ok /Users/Alice/file \xff\xfe end\n";
    r.redact_stream(&mixed[..], &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("/home/user/file"));
}
