//! The guest image's releases (ADR 0027): a manifest of the image's files with
//! their sizes and SHA-256, signed with Ed25519 over its exact bytes; the
//! public key (and the release this build was made with) built in; and
//! fetching a release's files from the address the app is given, resumed
//! across tries and checked before anything is imported.
//!
//! Published at an address (`base`):
//!
//! ```text
//! base/latest                     the newest release's image id, one line
//! base/<image>/release.json       the manifest (`Release`)
//! base/<image>/release.json.sig   its signature, base64, one line
//! base/<image>/<file>             each artifact (`Artifact::file`)
//! ```
//!
//! `latest` is only a pointer: whatever it names must still carry a good
//! signature, fit this app and be newer than the image the app has.

mod amo;
mod app_update;
mod app_update_bundle;
mod app_update_http;
mod camoufox;
mod camoufox_download;
mod download;
mod error;
mod fetch;
mod harness;
mod host_failure;
mod manifest;
mod proxy;
mod semver;
mod source;
mod system_proxy;
mod telemetry_http;
mod trust;
mod unpack;

pub use amo::AmoFetcher;
pub use app_update::{
    APP_RELEASES_API_URL, APP_RELEASES_HTML_PREFIX, AppUpdateError, AppUpdateInfo, app_update_proxy_url,
    app_update_proxy_url_for, check_app_update, check_app_update_for_os, validate_release_url,
};
pub use app_update_bundle::{
    APP_UPDATE_DOWNLOAD_PREFIX, APP_UPDATE_LATEST_BASE, APP_UPDATE_MANIFEST_FILE, APP_UPDATE_PROXY_HOST,
    APP_UPDATE_SIGNATURE_FILE, AppUpdateAsset, AppUpdateManifest, MAX_APP_ARCHIVE_BYTES,
    app_update_proxy_base, app_update_proxy_base_for, download_verified_app_archive,
    fetch_signed_app_manifest, fetch_signed_app_manifest_with_fallback, validate_asset_url,
};
pub use camoufox::{
    CAMOUFOX_RELEASES_URL, CamoufoxRelease, CamoufoxReleaseCheck, PINNED_CAMOUFOX_TAG, is_newer_tag,
};
pub use camoufox_download::{CamoufoxDownloader, DownloadedCamoufox, MAX_CAMOUFOX_ZIP_BYTES};
pub use error::ReleaseError;
pub use fetch::Releases;
pub use harness::HttpHarnessDownloader;
pub use host_failure::HostFailure;
pub use manifest::{
    Artifact, FORMAT, Packing, PublicKey, RELEASE_FILE, Release, SIGNATURE_FILE, SigningKey, Unpacked,
    sha256_hex, sha256_of_file,
};
pub use proxy::{HOST_PROXY_ENV, ProxyConfigError, parse_proxy_url};
pub use semver::{SemVer, is_newer_version, parse_semver};
pub use source::ReleaseSource;
pub use telemetry_http::{MAX_TELEMETRY_BODY_BYTES, post_telemetry_json};
pub use trust::{BUILT_IN, BuiltIn, Pin, Trust};

/// A loopback HTTP server for tests here and in the composition roots.
#[cfg(any(test, feature = "test-server"))]
pub mod test_server;
