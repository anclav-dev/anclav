use super::*;

#[test]
fn read_wslconfig_handles_utf8_bom_and_utf16le() {
    let dir = tempfile::tempdir().expect("tempdir");

    // PowerShell 5.1 `Set-Content -Encoding UTF8` writes UTF-8 BOM.
    let utf8_bom = dir.path().join("utf8_bom.wslconfig");
    std::fs::write(&utf8_bom, "\u{feff}[wsl2]\r\nnestedVirtualization=false\r\n")
        .expect("write utf8 bom");
    assert!(read_wslconfig_nested_disabled(&utf8_bom));

    // PowerShell 5.1 `>` / `Out-File` writes UTF-16LE with BOM.
    let utf16_path = dir.path().join("utf16le.wslconfig");
    let text = "[wsl2]\r\nnestedVirtualization = false\r\n";
    let mut bytes = vec![0xFFu8, 0xFEu8];
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    std::fs::write(&utf16_path, bytes).expect("write utf16le");
    assert!(read_wslconfig_nested_disabled(&utf16_path));

    // UTF-16LE explicitly re-enabling returns false.
    let enabled_path = dir.path().join("enabled.wslconfig");
    let enabled = "[wsl2]\r\nnestedVirtualization=true\r\n";
    let mut enabled_bytes = vec![0xFFu8, 0xFEu8];
    for unit in enabled.encode_utf16() {
        enabled_bytes.extend_from_slice(&unit.to_le_bytes());
    }
    std::fs::write(&enabled_path, enabled_bytes).expect("write enabled");
    assert!(!read_wslconfig_nested_disabled(&enabled_path));

    // Legacy ANSI / CP1251 comment bytes (even length, non-UTF-8, no NUL) must not be
    // misdecoded as UTF-16LE mojibake.
    let ansi_path = dir.path().join("ansi.wslconfig");
    std::fs::write(&ansi_path, b"# \xC0\xC1\r\n[wsl2]\r\nnestedVirtualization=false\r\n")
        .expect("write ansi");
    assert!(read_wslconfig_nested_disabled(&ansi_path));
}

#[test]
fn parse_wsl_conf_interop_scopes_section_and_handles_edge_cases() {
    assert!(parse_wsl_conf_interop_disabled("[interop]\nenabled=false\n"));
    assert!(parse_wsl_conf_interop_disabled(
        "\u{feff}[Interop]\r\n# c1\r\n# c2\r\n# c3\r\n# c4\r\n# c5\r\n  Enabled = False ; ok\r\n"
    ));
    assert!(!parse_wsl_conf_interop_disabled("[interop]\nenabled=true\n[automount]\nenabled=false\n"));
    assert!(!parse_wsl_conf_interop_disabled("[interop]\nenabled=false\nenabled=true\n"));
    assert!(!parse_wsl_conf_interop_disabled("[interop]\nenabled=false trailing\n"));
    let probe = parse_probe_output(
        "ARCH=x86_64\nKERNEL=6.18\nKVM=rw\nFUSE=rw\nINTEROP_ENV=unset\nVERSION=0.3.9\nWSL_CONF_BEGIN\n[interop]\nenabled=false\nWSL_CONF_END\n",
    );
    assert!(probe.interop_blocked);
    let exposed = parse_probe_output(
        "ARCH=x86_64\nINTEROP_ENV=set\nWSL_CONF_BEGIN\n[interop]\nenabled=false\nWSL_CONF_END\n",
    );
    assert!(!exposed.interop_blocked);
}

#[test]
fn parse_probe_output_handles_wsl_conf_without_trailing_newline() {
    let via_extra_echo = parse_probe_output(
        "ARCH=x86_64\nINTEROP_ENV=unset\nWSL_CONF_BEGIN\n[interop]\nenabled=false\n\nWSL_CONF_END\n",
    );
    assert!(via_extra_echo.interop_blocked);

    let no_file_newline = parse_probe_output(
        "ARCH=x86_64\nINTEROP_ENV=unset\nWSL_CONF_BEGIN\n[interop]\nenabled=false\nWSL_CONF_END\n",
    );
    assert!(no_file_newline.interop_blocked);

    let missing_newline_fallback = parse_probe_output(
        "ARCH=x86_64\nINTEROP_ENV=unset\nWSL_CONF_BEGIN\n[interop]\nenabled=falseWSL_CONF_END\nVERSION=0.3.9\n",
    );
    assert!(missing_newline_fallback.interop_blocked);
    assert_eq!(missing_newline_fallback.engine_version, "0.3.9");
}

#[test]
fn parse_probe_output_parses_bundle_sha_and_ignores_none_or_empty() {
    let sha = "abcdef0123456789".repeat(4);
    let with_sha = parse_probe_output(&format!(
        "ARCH=x86_64\nKERNEL=6.6.87\nKVM=rw\nFUSE=rw\nINTEROP_ENV=unset\nVERSION=0.3.9\nBUNDLE_SHA={sha}\nWSL_CONF_BEGIN\n[interop]\nenabled=false\nWSL_CONF_END\n"
    ));
    assert_eq!(with_sha.bundle_sha256.as_deref(), Some(sha.as_str()));

    let with_none = parse_probe_output(
        "ARCH=x86_64\nVERSION=0.3.9\nBUNDLE_SHA=none\n",
    );
    assert_eq!(with_none.bundle_sha256, None);

    let with_empty = parse_probe_output(
        "ARCH=x86_64\nVERSION=0.3.9\nBUNDLE_SHA=\n",
    );
    assert_eq!(with_empty.bundle_sha256, None);

    let omitted = parse_probe_output("ARCH=x86_64\nVERSION=0.3.9\n");
    assert_eq!(omitted.bundle_sha256, None);

    // Serde backwards compatibility: JSON without `bundle_sha256` defaults to `None`.
    let decoded: EngineProbe = serde_json::from_str(
        r#"{"arch":"x86_64","kernel":"6.6.87","cpu_virt":"intel_vmx","kvm":"read_write","fuse_rw":true,"interop_blocked":true,"engine_version":"0.3.9"}"#,
    )
    .expect("deserialize legacy EngineProbe JSON");
    assert_eq!(decoded.bundle_sha256, None);
}
