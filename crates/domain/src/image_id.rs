//! A guest image's id, from when it was built: the same build gets the same id
//! whether it is imported from a folder or downloaded (ADR 0027), and ids sort
//! by build time; and the files an image is made of, named once for the
//! importer, the store and the release writer.

/// The image's own description, written by the builder.
pub const IMAGE_MANIFEST: &str = "manifest.json";
/// What Anclav runs in the machine (its agent, units, the kernel's modules).
pub const IMAGE_SYSTEM_LAYER: &str = "system.img";
/// The browser's shared layer (ADR 0009), there when the build has it.
pub const IMAGE_BROWSER_LAYER: &str = "browser.img";
/// What an image is made of besides its manifest: the root disk new machines
/// start from (first), the kernel and the initrd (second, third) every boot
/// runs, and the system layer (ADR 0012). An import takes them all or nothing.
pub const IMAGE_FILES: [&str; 4] = ["rootfs.raw", "vmlinuz", "initrd.img", IMAGE_SYSTEM_LAYER];

/// The id of the image built at `built_at` (its manifest's RFC 3339 time).
pub fn image_id(built_at: &str) -> String {
    let stamp: String = built_at.chars().filter(char::is_ascii_alphanumeric).collect();
    format!("debian-13-{}", stamp.to_ascii_lowercase())
}

/// Whether `id` can be an image's folder name: letters, digits and dashes,
/// not empty and short; nothing that walks out of a folder.
pub fn is_image_id(id: &str) -> bool {
    const MAX: usize = 64;
    !id.is_empty()
        && id.len() <= MAX
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_is_named_for_its_build_time_and_names_sort_by_it() {
        let a = image_id("2026-12-08T09:41:19Z");
        assert_eq!(a, "debian-13-20261208t094119z");
        assert!(is_image_id(&a));
        assert!(image_id("2026-12-10T07:15:38Z") > a);
        for bad in ["", "../x", "a/b", ".hidden", "-x", "UPPER", "a b"] {
            assert!(!is_image_id(bad), "{bad:?}");
        }
    }
}
