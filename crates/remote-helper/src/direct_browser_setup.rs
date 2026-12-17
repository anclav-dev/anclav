//! What the person runs on a Direct VPS that lacks the browser (ADR 0032): the
//! same Camoufox build the guest image carries, pinned by tag and SHA-256
//! (`image/builder/build-browser.sh`), downloaded into a private folder of the
//! person's own data and checked before it is unpacked. Never an unpinned
//! "latest", never through a shared path such as `/tmp`.

/// The Camoufox release the guest image is built from.
const CAMOUFOX_TAG: &str = "v159.0-beta.43";
/// Its Linux builds and their digests, as GitHub lists them.
const CAMOUFOX_ARM64: (&str, &str) = (
    "camoufox-159.0-beta.43-lin.arm64.zip",
    "4b57cba5ae88388c2440200daf2257be240cf1eac2c2b3adff1e2ecda1900c16",
);
const CAMOUFOX_X86_64: (&str, &str) = (
    "camoufox-159.0-beta.43-lin.x86_64.zip",
    "9315ff337b730b697a17298b37575945036a2607b888759e900bc31f7f910cb2",
);
const APT: &str = "sudo apt-get update && sudo apt-get install -y tigervnc-standalone-server openbox bubblewrap sqlite3 unzip curl";

/// The pinned Camoufox build for this server's CPU: its file name and SHA-256.
fn camoufox_for(arch: &str) -> (&'static str, &'static str) {
    if arch == "aarch64" {
        CAMOUFOX_ARM64
    } else {
        CAMOUFOX_X86_64
    }
}

/// Downloads the pinned build into a fresh private folder, unpacks it only when
/// its digest matches, and removes the download either way.
fn install_camoufox(arch: &str) -> String {
    let (zip, sha256) = camoufox_for(arch);
    format!(
        "mkdir -p ~/.local/share/anclav && chmod 700 ~/.local/share/anclav && \
         d=$(mktemp -d ~/.local/share/anclav/download.XXXXXX) && \
         {{ curl -fsSL -o \"$d/{zip}\" https://github.com/daijro/camoufox/releases/download/{CAMOUFOX_TAG}/{zip} && \
         echo \"{sha256}  $d/{zip}\" | sha256sum -c --quiet && \
         unzip -oq \"$d/{zip}\" -d ~/.local/share/anclav/browser; }}; rm -rf \"$d\""
    )
}

pub(crate) fn missing_setup_hint(has_camoufox: bool, has_xvnc: bool) -> String {
    hint_for(std::env::consts::ARCH, has_camoufox, has_xvnc)
}

fn hint_for(arch: &str, has_camoufox: bool, has_xvnc: bool) -> String {
    let fox = install_camoufox(arch);
    match (has_camoufox, has_xvnc) {
        (false, false) => {
            format!("Camoufox and Xvnc are not installed on this VPS. Run in Terminal:\n{APT} && {fox}")
        }
        (false, true) => format!("Camoufox is not installed on this VPS. Run in Terminal:\n{fox}"),
        (true, false) => format!("Xvnc is not installed on this VPS. Run in Terminal:\n{APT}"),
        (true, true) => "Browser is unavailable on this VPS.".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The guest image's own pins, which this hint must match.
    const IMAGE_BUILD: &str = include_str!("../../../image/builder/build-browser.sh");

    #[test]
    fn the_hint_installs_the_images_pinned_build_only_after_its_digest_matches() {
        assert!(IMAGE_BUILD.contains(&format!("CAMOUFOX_TAG={CAMOUFOX_TAG}\n")));
        for (arch, (zip, sha256)) in [("aarch64", CAMOUFOX_ARM64), ("x86_64", CAMOUFOX_X86_64)] {
            assert!(IMAGE_BUILD.contains(&format!("CAMOUFOX_ZIP={zip}\n")), "{zip}");
            assert!(
                IMAGE_BUILD.contains(&format!("CAMOUFOX_SHA256={sha256}\n")),
                "{zip}"
            );
            let hint = hint_for(arch, false, true);
            assert!(!hint.contains("latest") && !hint.contains("/tmp"), "{hint}");
            let url = format!("releases/download/{CAMOUFOX_TAG}/{zip}");
            let (fetch, check, unpack) = (
                hint.find(&url).unwrap(),
                hint.find(&format!("{sha256}  ")).unwrap(),
                hint.find("unzip").unwrap(),
            );
            assert!(fetch < check && check < unpack, "checked before unpacked: {hint}");
            assert!(hint[check..unpack].contains("sha256sum -c --quiet && "), "{hint}");
        }
    }
}
