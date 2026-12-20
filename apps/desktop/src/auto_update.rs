//! Automatic updates for local guest images (setting) and remote server parts
//! (setting + best-effort background sweep).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anclav_app::ServerParts;
use anclav_domain::{Arch, PartVersion, Server, ServerHealth};
use tauri::Manager;
use crate::AppHandle;

use crate::Shared;
use crate::error::CommandResult;
use crate::off_main;
use crate::settings::AppSettingsView;

/// Startup delay before checking ready servers for automatic server-part updates.
const STARTUP_DELAY: Duration = Duration::from_secs(20);

static SWEEPING: AtomicBool = AtomicBool::new(false);

struct SweepGuard;

impl Drop for SweepGuard {
    fn drop(&mut self) {
        SWEEPING.store(false, Ordering::Release);
    }
}

/// Updates the `auto_update_images` and/or `auto_update_server_parts` settings
/// and returns the refreshed `AppSettingsView`.
#[tauri::command]
pub async fn set_auto_update_components(
    app: AppHandle,
    images: Option<bool>,
    server_parts: Option<bool>,
) -> CommandResult<AppSettingsView> {
    off_main::run(app, move |app, shared| {
        let core = &shared.core;
        let updated = core.settings.update(|s| {
            if let Some(on) = images {
                s.auto_update_images = on;
            }
            if let Some(on) = server_parts {
                s.auto_update_server_parts = on;
            }
        })?;
        if updated.auto_update_server_parts && server_parts == Some(true) {
            sweep_servers_soon(app.clone());
        }
        crate::settings::view(core)
    })
    .await
}

/// Starts a best-effort background sweep after a short startup delay: when
/// `auto_update_server_parts` is enabled, updates any checked server whose
/// installed server part is older than the part bundled with this app.
pub fn start_sweep(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("auto-update-servers".into())
        .spawn(move || {
            std::thread::sleep(STARTUP_DELAY);
            sweep_servers(&app);
        });
}

fn sweep_servers_soon(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("auto-update-servers".into())
        .spawn(move || sweep_servers(&app));
}

fn needs_part_auto_update(server: &Server, carried: impl FnOnce(Arch) -> Option<PartVersion>) -> bool {
    matches!(&server.health, ServerHealth::Checked { facts } if facts.part.is_some())
        && crate::servers::part_update(server, carried).is_some()
}

fn sweep_servers(app: &AppHandle) {
    if SWEEPING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    let _guard = SweepGuard;
    let shared = app.state::<Shared>();
    if !shared.core.settings().is_ok_and(|s| s.auto_update_server_parts) {
        return;
    }
    shared.core.prepare_secrets();
    let Ok(servers) = shared.core.servers().list() else {
        return;
    };
    for server in servers {
        if !needs_part_auto_update(&server, |arch| shared.core.parts.version(arch).ok().flatten()) {
            continue;
        }
        let Some(_install_lock) = crate::servers::try_lock_install(&server.id) else {
            continue;
        };
        match shared
            .core
            .servers()
            .install(&server.id, &shared.core.parts, &mut |_| {})
        {
            Ok(installed) => {
                crate::servers_autostart::observe_server(app, &installed);
            }
            Err(e) => {
                let _ = crate::app_log::append(
                    &shared.core.layout.app_log(),
                    "auto-update-server-part",
                    &format!("{}: {e}", server.id),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_domain::{
        KeyName, SSH_PORT, ServerFacts, ServerHost, ServerId, ServerKey, ServerName, ServerUser,
    };

    fn sample_server(part: Option<&str>) -> Server {
        let mut s = Server::new(
            ServerId::try_from("0123456789abcdef").unwrap(),
            ServerName::try_from("box").unwrap(),
            ServerHost::try_from("203.0.113.10").unwrap(),
            SSH_PORT,
            ServerUser::try_from("anclav").unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        );
        let mut probe = "os=Linux\nmachine=x86_64\nkernel=6.12.0\nkvm=usable\n\
                         free_kib=104857600\nsystemd_user=yes\nlinger=yes\n"
            .to_owned();
        if let Some(p) = part {
            probe.push_str("part=");
            probe.push_str(p);
            probe.push('\n');
        }
        s.health = ServerHealth::Checked {
            facts: ServerFacts::parse(&probe),
        };
        s
    }

    #[test]
    fn only_checked_servers_with_older_installed_part_qualify_for_auto_update() {
        let carried = |_: Arch| Some(PartVersion::try_from("0.3.9+def").unwrap());
        assert!(needs_part_auto_update(&sample_server(Some("0.3.8+abc")), carried));
        assert!(!needs_part_auto_update(
            &sample_server(Some("0.3.9+def")),
            carried
        ));
        assert!(!needs_part_auto_update(&sample_server(None), carried));
    }

    #[test]
    fn install_lock_blocks_concurrent_install_and_releases_on_drop() {
        let sid = ServerId::try_from("fedcba9876543210").unwrap();
        let first = crate::servers::try_lock_install(&sid);
        assert!(first.is_some(), "first lock acquisition must succeed");
        assert!(
            crate::servers::try_lock_install(&sid).is_none(),
            "duplicate lock on same server must be refused while held"
        );
        drop(first);
        assert!(
            crate::servers::try_lock_install(&sid).is_some(),
            "lock must be acquirable again after guard drops"
        );
    }
}
