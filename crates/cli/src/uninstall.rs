//! `anclav uninstall`: lists everything Anclav wrote on this computer and,
//! once the person types the word (or with `--yes`), removes it: the data
//! directory's own entries, this directory's Keychain items, the desktop app's
//! places in `~/Library`, the `Include` line in `~/.ssh/config`, and (only with
//! `--with-store-items`) its items in the password manager chosen. Running
//! machines are stopped first. Only exact paths and exact item names are
//! touched; the app itself stays for the person to drag to the Trash.
//!
//! A copied (or restored) data directory shares its secret store items with
//! the original: they are listed as kept, never removed, until
//! `anclav doctor --new-scope` gives the copy items of its own. The rest of
//! the copy is its own, so the rest goes. A data directory other than the
//! platform's that holds things not Anclav's (a shared folder) is refused
//! unless `--shared-folder` says to remove Anclav's own around them.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use anclav_app::{
    LocalCrypt, MoveItem, MoveKey, ProxyVault, RuntimeStatus, SecretStore, SecretVault, ServerVault,
    StoreKind, secrets_to_move,
};
use anclav_domain::{ProfileId, ProfileSecrets, ProxySecrets, ServerSecrets};
use anclav_ssh::{HostEntries, IncludeLine};
use anclav_store_fs::{Footprint, FsServers, KeychainItem, Layout, Store, remove_entry, remove_if_empty};
use anyhow::{Result, bail};

use crate::ctx::Ctx;
use crate::native_host_install;

/// What the person types to go ahead.
const CONFIRM_WORD: &str = "remove";

#[derive(clap::Args)]
pub struct UninstallArgs {
    /// Remove without asking.
    #[arg(long)]
    yes: bool,
    /// Also remove this data directory's items in 1Password or Bitwarden (when
    /// one keeps the secrets); without it they are listed and kept.
    #[arg(long)]
    with_store_items: bool,
    /// The data directory (not the default one) also holds things that are not
    /// anclav's: remove anclav's own entries and leave those.
    #[arg(long)]
    shared_folder: bool,
}

/// Everything found, before anything is removed.
struct Found {
    layout: Layout,
    footprint: Footprint,
    ctx: Option<Ctx>,
    running: Vec<ProfileId>,
    on_servers: usize,
    keychain: Vec<KeychainItem>,
    manager: Option<(StoreKind, std::sync::Arc<Store>, Vec<MoveItem>)>,
    include: Option<IncludeLine>,
    /// Native Messaging host manifests (`app.anclav.transfer.json`) in browser dirs.
    native_manifests: Vec<PathBuf>,
    /// The data directory this one was copied from: the secret items are its too.
    shared_from: Option<PathBuf>,
}

pub fn run(args: &UninstallArgs) -> Result<()> {
    let layout = Layout::from_env();
    let user_home = Layout::user_home()?;
    run_in(layout, &user_home, args, confirmed, Ctx::new_readonly)
}

fn is_shared_folder_refused(layout: &Layout, footprint: &Footprint, shared_folder: bool) -> bool {
    !layout.is_platform_default() && !footprint.not_ours.is_empty() && !shared_folder
}

fn run_in(
    layout: Layout,
    user_home: &Path,
    args: &UninstallArgs,
    confirm: impl FnOnce() -> Result<bool>,
    open_ctx: impl FnOnce(Layout) -> Result<Ctx>,
) -> Result<()> {
    let found = find_in(layout, user_home, args.shared_folder, open_ctx)?;
    if !show(&found, args.with_store_items) {
        println!("nothing of anclav's is on this computer");
        return Ok(());
    }
    if is_shared_folder_refused(&found.layout, &found.footprint, args.shared_folder) {
        bail!(
            "{} also holds things that are not anclav's (listed above as kept): nothing removed; \
             `--shared-folder` removes anclav's own entries and leaves those",
            found.layout.home().display()
        );
    }
    if !args.yes && !confirm()? {
        println!("nothing removed");
        return Ok(());
    }
    remove(&found, args.with_store_items)
}

fn find_in(
    layout: Layout,
    user_home: &Path,
    shared_folder: bool,
    open_ctx: impl FnOnce(Layout) -> Result<Ctx>,
) -> Result<Found> {
    let footprint = Footprint::of(&layout)?;
    let include = IncludeLine::new(
        user_home.join(".ssh/config"),
        &HostEntries {
            path: layout.ssh_entries(),
        },
    )
    .map_err(anyhow::Error::from_boxed)?;
    let include = include
        .installed()
        .map_err(anyhow::Error::from_boxed)?
        .then_some(include);
    let native_manifests =
        native_host_install::owned_manifests(user_home, layout.home(), layout.is_platform_default());
    let mut found = Found {
        layout,
        footprint,
        ctx: None,
        running: Vec::new(),
        on_servers: 0,
        keychain: Vec::new(),
        manager: None,
        include,
        native_manifests,
        shared_from: None,
    };
    // Nothing of a data directory is made just to look at it, and a shared
    // folder refused without `--shared-folder` never opens a context at all.
    if found.footprint.data.is_empty()
        || is_shared_folder_refused(&found.layout, &found.footprint, shared_folder)
    {
        return Ok(found);
    }
    let ctx = open_ctx(found.layout.clone())?;
    let profiles = ctx.profile_service().list().unwrap_or_default();
    for p in &profiles {
        if !p.location.is_local() {
            found.on_servers += 1;
        } else if matches!(ctx.machines().status(&p.id), Ok(RuntimeStatus::Running { .. })) {
            found.running.push(p.id.clone());
        }
    }
    let ids: Vec<ProfileId> = profiles.iter().map(|p| p.id.clone()).collect();
    match ctx.vault.keychain_items(&ids) {
        Ok(items) => found.keychain = items,
        Err(e) => println!("warning: the Keychain: its items could not be listed: {e}"),
    }
    found.manager = manager_items(&ctx);
    found.shared_from = ctx.vault.copied_from();
    found.ctx = Some(ctx);
    Ok(found)
}

/// The password manager in use and this data directory's items in it; none
/// when the Keychain keeps the secrets. One that cannot be read is said so.
fn manager_items(ctx: &Ctx) -> Option<(StoreKind, std::sync::Arc<Store>, Vec<MoveItem>)> {
    let store = ctx.vault.current().ok()?;
    let kind = store.kind();
    if kind == StoreKind::Keychain {
        return None;
    }
    let listed = crate::secrets::unlock_in_use(ctx).and_then(|()| {
        secrets_to_move(
            &ctx.profiles,
            &FsServers::new(ctx.layout.clone()),
            &ctx.proxies,
            &*store,
        )
        .map_err(Into::into)
    });
    match listed {
        Ok(items) => Some((kind, store, items)),
        Err(e) => {
            println!("warning: {}: its items could not be listed: {e:#}", kind.title());
            None
        }
    }
}

/// Prints what would go; whether there is anything.
fn show(f: &Found, with_store_items: bool) -> bool {
    let mut any = false;
    let mut section = |title: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            any = true;
            println!("{title}:");
            for l in lines {
                println!("  {l}");
            }
        }
    };
    section(
        "running machines (stopped first)",
        f.running.iter().map(ToString::to_string).collect(),
    );
    section(
        &format!("data directory {}", f.layout.home().display()),
        f.footprint
            .data
            .iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect(),
    );
    let kept = f.shared_from.as_ref().map(|from| {
        format!(
            " (kept: shared with {}, which this data directory was copied from; \
             `anclav doctor --new-scope` first gives it items of its own to remove)",
            from.display()
        )
    });
    section(
        &format!("Keychain items{}", kept.as_deref().unwrap_or_default()),
        f.keychain
            .iter()
            .map(|i| format!("{} {}", i.service, i.account))
            .collect(),
    );
    section("the app's data in ~/Library", paths(&f.footprint.app));
    section("native messaging host", paths(&f.native_manifests));
    section(
        "ssh config",
        f.include
            .iter()
            .map(|i| format!("{}: the line «{}»", i.config.display(), i.line()))
            .collect(),
    );
    if let Some((kind, _, items)) = &f.manager {
        let what = match (&kept, with_store_items) {
            (Some(kept), _) => format!("{}{kept}", kind.title()),
            (None, true) => kind.title().to_owned(),
            (None, false) => format!("{} (kept: --with-store-items removes them)", kind.title()),
        };
        section(&what, items.iter().map(|i| i.key.to_string()).collect());
    }
    if any {
        for p in &f.footprint.not_ours {
            println!("kept (not anclav's): {}", p.display());
        }
        if f.on_servers > 0 {
            println!(
                "kept: what {} profile(s) keep on your servers (remove those profiles first to remove it)",
                f.on_servers
            );
        }
        println!("Quit the anclav app first. The app itself stays: drag anclav.app to the Trash.");
    }
    any
}

fn paths(list: &[PathBuf]) -> Vec<String> {
    list.iter().map(|p| p.display().to_string()).collect()
}

fn confirmed() -> Result<bool> {
    print!("Type «{CONFIRM_WORD}» to remove all of the above: ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    Ok(line.trim() == CONFIRM_WORD)
}

fn remove(f: &Found, with_store_items: bool) -> Result<()> {
    if let Some(ctx) = &f.ctx {
        for id in &f.running {
            ctx.machines().stop(id)?;
            println!("stopped {id}");
        }
        if let Ok(profiles) = ctx.profile_service().list() {
            for p in profiles
                .iter()
                .filter(|p| p.location.is_local() && p.encrypted && ctx.local_crypt.is_mounted(&p.id))
            {
                ctx.local_crypt.detach(&p.id)?;
            }
        }
    }
    let mut failed = 0;
    let mut done = |what: String, r: Result<()>| match r {
        Ok(()) => println!("removed {what}"),
        Err(e) => {
            failed += 1;
            println!("NOT removed {what}: {e:#}");
        }
    };
    if let Some(include) = &f.include {
        let r = include.uninstall().map_err(anyhow::Error::from_boxed);
        done(format!("the line in {}", include.config.display()), r);
    }
    // A copy's items are the original's too: they stay.
    let shared = f.shared_from.is_some();
    if let (false, Some(ctx)) = (shared, &f.ctx) {
        for i in &f.keychain {
            let r = ctx
                .vault
                .forget_keychain_item(i)
                .map_err(anyhow::Error::from_boxed);
            done(format!("Keychain item {} {}", i.service, i.account), r);
        }
    }
    if let (true, false, Some((kind, store, items))) = (with_store_items, shared, &f.manager) {
        for i in items {
            let r = match &i.key {
                MoveKey::Profile(k) => SecretVault::set(&**store, k, &ProfileSecrets::default()),
                MoveKey::Server(id) => ServerVault::set(&**store, id, &ServerSecrets::default()),
                MoveKey::Proxy(id) => ProxyVault::set(&**store, id, &ProxySecrets::default()),
            };
            done(
                format!("{} item {}", kind.title(), i.key),
                r.map_err(anyhow::Error::from_boxed),
            );
        }
    }
    // Refresh Anclav-owned entries after stopping machines / detaching encrypted
    // containers so any lock or run files touched during teardown are also removed.
    let data_entries = if f.footprint.data.is_empty() {
        Vec::new()
    } else {
        match Footprint::of(&f.layout) {
            Ok(fresh) => fresh.data,
            Err(_) => f.footprint.data.clone(),
        }
    };
    for p in f
        .footprint
        .app
        .iter()
        .chain(&f.native_manifests)
        .chain(&data_entries)
    {
        done(p.display().to_string(), remove_entry(p).map_err(Into::into));
    }
    let home = f.layout.home();
    if (!f.footprint.data.is_empty() || !data_entries.is_empty()) && remove_if_empty(home)? {
        println!("removed {}", home.display());
    }
    println!("The app itself stays: drag anclav.app to the Trash.");
    if failed > 0 {
        bail!("{failed} item(s) could not be removed");
    }
    Ok(())
}

#[cfg(test)]
#[path = "uninstall_tests.rs"]
mod tests;
