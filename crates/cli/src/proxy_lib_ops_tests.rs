use std::fs;
use std::net::{IpAddr, Ipv4Addr};

use anclav_app::{AdapterError, BootEntry, SaveProxyInput};
use anclav_domain::{Exit, ProxyCheck, ProxyNames};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;

struct FakeChecker {
    ok: bool,
    country: Option<&'static str>,
    why: Option<&'static str>,
}

impl ProxyBatchCheck for FakeChecker {
    fn check_many(
        &self,
        _entry: &BootEntry,
        targets: &[(String, Exit)],
        on_result: &mut dyn FnMut(String, ProxyCheck),
    ) -> std::result::Result<Vec<(String, ProxyCheck)>, AdapterError> {
        let mut out = Vec::with_capacity(targets.len());
        for (id, _) in targets {
            let check = ProxyCheck {
                ip: self.ok.then_some(IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7))),
                country: self.country.map(str::to_owned),
                rtt_ms: 42,
                ok: self.ok,
                why: self.why.map(str::to_owned),
                checked_at: 1_700_000_000,
            };
            on_result(id.clone(), check.clone());
            out.push((id.clone(), check));
        }
        Ok(out)
    }
}

#[test]
fn check_single_and_all_proxies_persists_status_without_leaking_passwords() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let mut r = StdRng::seed_from_u64(19);
    let (saved, _) = ctx
        .proxy_library()
        .save_or_find(
            SaveProxyInput {
                name: Some("DE".into()),
                kind: ProxyKind::Socks5,
                host: "198.51.100.10".into(),
                port: 1080,
                user: Some("alice".into()),
                password: Some("ultra-secret-pw".into()),
                names: ProxyNames::Proxy,
                last_check: None,
            },
            &mut r,
        )
        .unwrap();

    // Missing or malformed id errors cleanly without touching secrets.
    let ok_checker = FakeChecker {
        ok: true,
        country: Some("DE"),
        why: None,
    };
    assert!(check_with(&ctx, Some("not-a-hex-id"), &ok_checker).is_err());
    assert!(check_with(&ctx, Some("0123456789ab"), &ok_checker).is_err());
    assert!(!ctx.secrets_prepared());

    let checked = check_with(&ctx, Some(saved.id.as_str()), &ok_checker).unwrap();
    assert_eq!(checked.len(), 1);
    let row = format_check_row(&checked[0]);
    assert!(row.contains(saved.id.as_str()) && row.contains("socks5") && row.contains("198.51.100.10:1080"));
    assert!(row.contains("DE") && row.contains("42ms"), "{row}");
    assert!(!row.contains("ultra-secret-pw"), "{row}");

    let all = check_with(
        &ctx,
        None,
        &FakeChecker {
            ok: false,
            country: None,
            why: Some("proxyAuth"),
        },
    )
    .unwrap();
    assert_eq!(all.len(), 1);
    let failed = format_check_row(&all[0]);
    assert!(
        failed.contains("failed") && failed.contains("proxyAuth"),
        "{failed}"
    );
    assert!(!failed.contains("ultra-secret-pw"), "{failed}");
}

#[test]
fn import_empty_or_all_invalid_does_not_prepare_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());

    let empty = import_text(&ctx, "# only comments\n\n", ProxyKind::Socks5, false).unwrap();
    assert_eq!(
        empty,
        ImportSummary {
            imported: 0,
            skipped: 0,
            invalid: 0,
            truncated: 0,
        }
    );
    assert!(!ctx.secrets_prepared());

    let invalid = import_text(
        &ctx,
        "https://bad:pw-secret@198.51.100.4:443\nsocks5://onlyuser@198.51.100.5:1080\n",
        ProxyKind::Socks5,
        false,
    )
    .unwrap();
    assert_eq!(
        invalid,
        ImportSummary {
            imported: 0,
            skipped: 0,
            invalid: 2,
            truncated: 0,
        }
    );
    assert!(!ctx.secrets_prepared());
}

#[test]
fn import_counts_valid_duplicates_and_invalid_without_leaking_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let bulk = "\
# comment line
socks5://alice:pw-secret-1@198.51.100.1:1080
socks5://alice:pw-secret-1@198.51.100.1:1080
http://bob:pw-secret-2@198.51.100.2:8080
198.51.100.3:1080:carol:pw-secret-3
https://bad:pw-secret-bad@198.51.100.4:443
socks5://onlyuser@198.51.100.5:1080
";
    let file = dir.path().join("proxies.txt");
    fs::write(&file, bulk).unwrap();
    let loaded = read_import_file(&file).unwrap();
    let first = import_text(&ctx, &loaded, ProxyKind::Socks5, false).unwrap();
    assert_eq!(
        first,
        ImportSummary {
            imported: 3,
            skipped: 1,
            invalid: 2,
            truncated: 0,
        }
    );
    assert!(ctx.secrets_prepared());

    // Second import skips all 3 already-saved proxies plus the 1 in-file duplicate.
    let second = import_text(&ctx, &loaded, ProxyKind::Socks5, false).unwrap();
    assert_eq!(
        second,
        ImportSummary {
            imported: 0,
            skipped: 4,
            invalid: 2,
            truncated: 0,
        }
    );
}

#[test]
fn import_file_refuses_symlinks_fifos_directories_oversize_and_non_utf8() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real.txt");
    fs::write(&real, "socks5://198.51.100.1:1080\n").unwrap();

    #[cfg(unix)]
    {
        let link = dir.path().join("link.txt");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let err = read_import_file(&link).unwrap_err().to_string();
        assert!(err.contains("symlink"), "{err}");

        let fifo = dir.path().join("pipe.txt");
        let status = std::process::Command::new("mkfifo").arg(&fifo).status().unwrap();
        assert!(status.success());
        let err_fifo = read_import_file(&fifo).unwrap_err().to_string();
        assert!(err_fifo.contains("non-regular"), "{err_fifo}");
    }

    let err_dir = read_import_file(dir.path()).unwrap_err().to_string();
    assert!(err_dir.contains("non-regular"), "{err_dir}");

    let huge = dir.path().join("huge.txt");
    fs::write(&huge, vec![b'a'; MAX_IMPORT_BYTES + 1]).unwrap();
    let err_huge = read_import_file(&huge).unwrap_err().to_string();
    assert!(err_huge.contains("1 MiB"), "{err_huge}");

    let bad_utf8 = dir.path().join("bad.bin");
    fs::write(&bad_utf8, b"secret-token-\xff\xfe").unwrap();
    let err_utf8 = read_import_file(&bad_utf8).unwrap_err().to_string();
    assert!(err_utf8.contains("UTF-8"), "{err_utf8}");
    assert!(!err_utf8.contains("secret-token"), "{err_utf8}");
}

#[test]
fn replacing_passwords_updates_only_saved_endpoints() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    import_text(
        &ctx,
        "socks5h://user:old@proxy.example:1080",
        ProxyKind::Socks5,
        false,
    )
    .unwrap();
    let report = import_text(
        &ctx,
        "socks5h://user:correct@proxy.example:1080\nsocks5h://user:other@other.example:1080",
        ProxyKind::Socks5,
        true,
    )
    .unwrap();
    assert_eq!((report.imported, report.skipped), (1, 1));
    let library = ctx.proxy_library();
    let saved = library.list().unwrap();
    assert_eq!(saved.len(), 1);
    let Exit::Socks5(proxy) = library.resolve(&saved[0].id).unwrap() else {
        unreachable!()
    };
    assert_eq!(proxy.auth().unwrap().password, "correct");
}
