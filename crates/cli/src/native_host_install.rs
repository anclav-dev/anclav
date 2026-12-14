//! Thin CLI facade over the shared Native Messaging host installer in
//! [`anclav_store_fs::native_host`].

pub use anclav_store_fs::native_host::{install_in, owned_manifests, uninstall_in};
