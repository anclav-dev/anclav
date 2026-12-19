use super::*;

const GOOD: &str = "os=Linux\nmachine=aarch64\nkernel=6.15.2-arm64\nkvm=usable\n\
                    free_kib=104857600\nsystemd_user=yes\ngocryptfs=no\nlinger=yes\nswap=off\n";

#[test]
fn a_linux_server_with_kvm_and_room_can_run_machines() {
    let facts = ServerFacts::parse(GOOD);
    assert_eq!(facts.arch(), Some(Arch::Arm64));
    assert_eq!(facts.kernel, "6.15.2-arm64");
    assert_eq!(facts.kernel_version().as_deref(), Some("6.15.2-arm64"));
    assert_eq!(facts.parsed_kernel_version(), Some((6, 15)));
    assert!(facts.supports_cpu_identity());
    assert!(facts.problems().is_empty(), "{:?}", facts.problems());
    assert!(!facts.gocryptfs);
    assert!(!facts.swap);
    assert_eq!(facts.part, None);
    let health = ServerHealth::Checked { facts };
    assert!(health.usable());
    assert!(health.supports_cpu_identity());
    assert_eq!(health.kernel_version().as_deref(), Some("6.15.2-arm64"));
    let installed = ServerFacts::parse(&format!("{GOOD}part=0.1.0+abc\n"));
    assert_eq!(installed.part.unwrap().as_str(), "0.1.0+abc");
}

#[test]
fn a_vps_without_kvm_uses_direct_host_mode_and_reports_kvm_gap() {
    let facts = ServerFacts::parse(
        &GOOD
            .replace("kvm=usable", "kvm=missing")
            .replace("aarch64", "x86_64"),
    );
    assert_eq!(facts.problems(), vec![ServerProblem::NoKvm]);
    assert!(facts.direct_problems().is_empty());
    assert_eq!(facts.default_mode(), Some(ServerMode::DirectHost));
    assert!(!facts.supports(ServerMode::MicroVm));
    assert!(facts.supports(ServerMode::DirectHost));
    assert!(facts.installable());
    assert!(!facts.supports_cpu_identity());
    let health = ServerHealth::Checked { facts };
    assert!(health.usable());
    assert_eq!(health.default_mode(), Some(ServerMode::DirectHost));

    let denied = ServerFacts::parse(&GOOD.replace("kvm=usable", "kvm=denied"));
    assert_eq!(denied.problems(), vec![ServerProblem::KvmDenied]);
    assert_eq!(denied.default_mode(), Some(ServerMode::DirectHost));
    assert!(!denied.supports_cpu_identity());
}

#[test]
fn an_odd_answer_is_refused_not_taken_for_good() {
    let facts = ServerFacts::parse("os=Darwin\nmachine=arm64\nfree_kib=1048576\n");
    assert_eq!(
        facts.problems(),
        vec![
            ServerProblem::NotLinux,
            ServerProblem::NoKvm,
            ServerProblem::NoSystemdUser,
            ServerProblem::LowDisk { free_gib: 1 },
            ServerProblem::NoLinger,
        ]
    );
    assert!(!ServerHealth::Checked { facts }.usable());
    assert!(!ServerHealth::Unchecked.usable());
    assert_eq!(ServerHealth::Unchecked.kernel_version(), None);
    assert!(!ServerHealth::Unchecked.supports_cpu_identity());
    let away = ServerHealth::Unreachable {
        hop: ServerHop::Server,
        reason: "timeout".into(),
    };
    assert!(!away.usable());
    assert_eq!(away.kernel_version(), None);
    assert!(!away.supports_cpu_identity());
    assert_eq!(ServerFacts::parse("").problems().len(), 6);
}

#[test]
fn lingering_off_blocks_machines_but_not_the_install_that_turns_it_on() {
    let facts = ServerFacts::parse(&GOOD.replace("linger=yes", "linger=no"));
    assert_eq!(facts.problems(), vec![ServerProblem::NoLinger]);
    assert!(facts.installable());
    let no_kvm_no_linger = ServerFacts::parse(
        &GOOD
            .replace("kvm=usable", "kvm=missing")
            .replace("linger=yes", "linger=no"),
    );
    assert!(no_kvm_no_linger.installable());
    assert_eq!(no_kvm_no_linger.default_mode(), None);
    let no_systemd = ServerFacts::parse(&GOOD.replace("systemd_user=yes", "systemd_user=no"));
    assert!(!no_systemd.installable());
}

#[test]
fn the_check_looks_in_the_chosen_folder() {
    assert!(probe(None).starts_with("D=\"$HOME/.local/share/anclav\"\n"));
    let own = RemoteFolder::try_from("/vault/e").unwrap();
    assert!(probe(Some(&own)).starts_with("D=/vault/e\n\necho \"os="));
    assert!(PROBE.contains("[ -r /dev/fuse ] && [ -w /dev/fuse ]"));
    assert!(PROBE.contains("command -v fusermount3"));
    assert!(PROBE.contains("command -v fusermount"));
    assert!(PROBE.contains("/proc/sys/kernel/random/boot_id"));
}

#[test]
fn boot_id_is_validated_and_backwards_compatible() {
    let uuid = "550e8400-e29b-41d4-a716-446655440000";
    let with_boot = ServerFacts::parse(&format!("{GOOD}boot_id={uuid}\n"));
    assert_eq!(with_boot.boot_id.as_deref(), Some(uuid));

    let missing = ServerFacts::parse(GOOD);
    assert_eq!(missing.boot_id, None);
    let serialized = serde_json::to_string(&missing).unwrap();
    assert!(!serialized.contains("boot_id"));
    let deserialized: ServerFacts = serde_json::from_str(&serialized).unwrap();
    assert_eq!(deserialized.boot_id, None);

    let too_long = "a".repeat(65);
    for bad in ["", "   ", "-leading", "bad value", "a;rm", "a/b", &too_long] {
        assert_eq!(parse_boot_id(bad), None, "must reject {bad:?}");
        let parsed = ServerFacts::parse(&format!("{GOOD}boot_id={bad}\n"));
        assert_eq!(parsed.boot_id, None, "must reject {bad:?}");
    }
    assert_eq!(parse_boot_id(&format!("  {uuid}\n")), Some(uuid.to_owned()));
    let max_len = "a".repeat(64);
    assert_eq!(parse_boot_id(&max_len), Some(max_len));
}

#[test]
fn kernel_version_parser_covers_debian_ubuntu_alpine_and_malformed_releases() {
    for (raw, expected) in [
        ("6.1.0-28-arm64", Some((6, 1))),
        ("6.6.72-0-virt", Some((6, 6))),
        ("6.8.0-49-generic", Some((6, 8))),
        ("6.12.117+deb13-cloud-arm64", Some((6, 12))),
        ("6.15.0", Some((6, 15))),
        ("6.15", Some((6, 15))),
        ("6.16.1-rc1", Some((6, 16))),
        ("7.0.0-cloud-arm64", Some((7, 0))),
        ("  6.15.0-rc2  ", Some((6, 15))),
    ] {
        assert_eq!(parse_kernel_version(raw), expected, "raw={raw:?}");
    }

    for bad in [
        "",
        "   ",
        "Linux",
        "6",
        "6.",
        "6.abc",
        "+6.15",
        "-6.15",
        "6.+15",
        "6.15abc",
        "6.15.0 extra",
        "6.15.0\ninjected",
        "99999999999999999999.0",
    ] {
        assert_eq!(parse_kernel_version(bad), None, "must reject {bad:?}");
    }
}

#[test]
fn lts_kernels_stay_usable_while_honestly_reporting_cpu_identity_support() {
    for (kernel, arch, expected_identity) in [
        ("6.1.0-28-arm64", "aarch64", false),
        ("6.6.72-0-virt", "aarch64", false),
        ("6.12.117+deb13-cloud-arm64", "aarch64", false),
        ("6.15.0", "aarch64", true),
        ("6.16.1-rc1", "aarch64", true),
        ("7.0.0", "aarch64", true),
        ("6.15.0", "x86_64", false),
        ("malformed", "aarch64", false),
    ] {
        let probe_out = GOOD.replace("6.15.2-arm64", kernel).replace("aarch64", arch);
        let facts = ServerFacts::parse(&probe_out);
        assert!(
            facts.problems().is_empty(),
            "kernel {kernel} on {arch} must remain usable for neutral KVM"
        );
        assert_eq!(
            facts.supports_cpu_identity(),
            expected_identity,
            "kernel={kernel} arch={arch}"
        );
        let health = ServerHealth::Checked { facts };
        assert!(health.usable());
        assert_eq!(health.supports_cpu_identity(), expected_identity);
        assert_eq!(health.kernel_version().as_deref(), Some(kernel));
    }
}

#[test]
fn a_server_short_of_room_for_machines_still_takes_an_update_that_fits() {
    let probe = |free_kib: u64, part: &str| {
        ServerFacts::parse(&format!(
            "os=Linux\nmachine=x86_64\nkernel=6.1.0\nkvm=usable\nfree_kib={free_kib}\n\
             systemd_user=yes\nlinger=yes\n{part}"
        ))
    };
    let tight = probe(1024 * 1024, "part=0.3.7+abc\n");
    assert!(!tight.installable(), "1 GiB is too little for machines");
    assert!(tight.updatable(50 * 1024 * 1024), "a 50 MiB part fits");
    assert!(
        !tight.updatable(400 * 1024 * 1024),
        "a part that does not fit is refused"
    );
    assert!(
        !probe(1024 * 1024, "").updatable(1024),
        "a first install still needs the room machines need"
    );
}

#[test]
fn a_swap_off_cut_short_before_its_files_were_wiped_is_told() {
    let cut = ServerFacts::parse(&GOOD.replace("swap=off", "swap=wipe"));
    assert!(!cut.swap && cut.swap_wipe);
    assert!(!ServerFacts::parse(GOOD).swap_wipe);
    // The check looks for a non-empty list where the swap-off script writes it down.
    assert!(PROBE.contains(&format!("elif [ -s {} ]", crate::server_swap::WIPE_LIST)));
    // An empty wipe list file must report swap=off; a non-empty one reports swap=wipe.
    let dir = tempfile::tempdir().unwrap();
    let list = dir.path().join("swap-off.wipe");
    std::fs::write(&list, b"").unwrap();
    let check = "if [ -s \"$1\" ]; then echo swap=wipe; else echo swap=off; fi";
    let empty_out = std::process::Command::new("sh")
        .args(["-c", check, "sh", &list.to_string_lossy()])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&empty_out.stdout).trim(), "swap=off");
    std::fs::write(&list, b"/swapfile\n").unwrap();
    let filled_out = std::process::Command::new("sh")
        .args(["-c", check, "sh", &list.to_string_lossy()])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&filled_out.stdout).trim(), "swap=wipe");
}

#[test]
fn disk_used_and_total_bytes_are_parsed_and_backwards_compatible() {
    let with_disk = ServerFacts::parse(&format!("{GOOD}total_kib=83886080\nused_kib=20971520\n"));
    assert_eq!(with_disk.total_bytes, Some(83_886_080 * 1024));
    assert_eq!(with_disk.used_bytes, Some(20_971_520 * 1024));
    assert_eq!(with_disk.free_bytes, Some(104_857_600 * 1024));

    // Legacy probes and saved JSON without used_bytes/total_bytes deserialize cleanly.
    let legacy = ServerFacts::parse(GOOD);
    assert_eq!(legacy.used_bytes, None);
    assert_eq!(legacy.total_bytes, None);
    let json = serde_json::to_string(&legacy).unwrap();
    assert!(!json.contains("used_bytes"));
    assert!(!json.contains("total_bytes"));
    let roundtrip: ServerFacts = serde_json::from_str(&json).unwrap();
    assert_eq!(roundtrip.used_bytes, None);
    assert_eq!(roundtrip.total_bytes, None);
    assert!(PROBE.contains("total_kib="));
    assert!(PROBE.contains("used_kib="));
    assert!(PROBE.contains("free_kib="));
}
