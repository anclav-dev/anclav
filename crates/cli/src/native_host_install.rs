//! `anclav native-host install` / `uninstall`: a thin CLI facade over the
//! shared Native Messaging host installer in [`anclav_store_fs::native_host`].

use anclav_store_fs::Layout;
use anclav_store_fs::native_host::firefox_addon_id;
pub use anclav_store_fs::native_host::{install_in, owned_manifests, uninstall_in};
use anyhow::{Context, Result, bail};

use crate::native_host::NativeHostCmd;

/// Runs `install` or `uninstall` without opening the profile vault.
pub fn run_manage(cmd: &NativeHostCmd) -> Result<()> {
    let user_home = Layout::user_home().context("find user home directory")?;
    let layout = Layout::from_env();
    match cmd {
        NativeHostCmd::Install {
            chrome_id,
            firefox_id,
        } => {
            let exe = crate::ctx::canonical_exe(std::env::current_exe().context("locate anclav binary")?);
            let cli = anclav_store_fs::stable_cli(&layout, &exe, &anclav_store_fs::AppImageRun::from_env());
            if cli.temporary().is_some() {
                bail!(
                    "this anclav runs from a temporary place that browsers could not start later; \
                     keep the AppImage in a folder only you can change and install again"
                );
            }
            let report = install_in(
                &user_home,
                layout.home(),
                cli.path(),
                chrome_id.as_deref(),
                firefox_id.as_deref(),
            )?;
            println!("installed wrapper: {}", report.wrapper.display());
            for m in &report.manifests {
                println!("installed manifest: {}", m.display());
            }
            if firefox_id.is_none() {
                let own = firefox_addon_id(layout.home())?;
                println!(
                    "Firefox add-on id for this computer: {own} (set it as browser_specific_settings.gecko.id \
                     in the Firefox manifest you load, or load the copy the anclav app prepares)"
                );
            }
            if chrome_id.is_none() {
                println!("note: pass --chrome-id <32-char-id> to also register Chrome, Brave and Chromium");
            }
        }
        NativeHostCmd::Uninstall => {
            let report = uninstall_in(&user_home, layout.home())?;
            if report.removed.is_empty() {
                println!("no native messaging host manifests installed");
            } else {
                for p in &report.removed {
                    println!("removed {}", p.display());
                }
            }
        }
    }
    Ok(())
}
