use super::*;

#[test]
fn cmdline_looks_like_a_debian_install() {
    assert_eq!(
        kernel_cmdline(
            "6.12.117+deb13-cloud-arm64",
            "5b1d2e3f-4a5b-4c6d-8e7f-9a0b1c2d3e4f"
        ),
        "BOOT_IMAGE=/boot/vmlinuz-6.12.117+deb13-cloud-arm64 \
         root=UUID=5b1d2e3f-4a5b-4c6d-8e7f-9a0b1c2d3e4f ro console=hvc0 quiet"
    );
}
