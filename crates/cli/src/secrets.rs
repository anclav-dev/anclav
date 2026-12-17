//! `anclav secrets`: which store keeps the profiles' secrets (ADR 0021), how
//! each stands, and moving them all to another one.

use std::sync::Arc;

use anclav_app::{
    MoveItem, MoveKey, MoveStep, SecretStore, StoreKind, StoreState, move_secrets, secrets_to_move,
};
use anclav_store_fs::{FsServers, MasterKeyBackend, SecretStoreSettings, Store};
use anyhow::{Result, bail};

use crate::ctx::Ctx;
use crate::secret_input::read_secret;

#[derive(clap::Subcommand)]
pub enum SecretsCmd {
    /// Show the store in use and how each stands; with a store, use it (only
    /// when nothing is kept yet: else `anclav secrets move`).
    Store {
        /// keychain, 1password or bitwarden.
        store: Option<StoreKind>,
        #[command(flatten)]
        place: PlaceArgs,
    },
    /// Move every profile's secrets to another store, then use it. Nothing is
    /// lost: a failure puts everything back.
    Move {
        /// keychain, 1password or bitwarden.
        store: StoreKind,
        #[command(flatten)]
        place: PlaceArgs,
        /// Move them (without it, only list what would move).
        #[arg(long)]
        yes: bool,
    },
    /// Unlock the store in use (Bitwarden asks for its master password).
    Unlock,
    /// Print the recovery key for `vault.enc`'s master key (local encrypted vault only).
    #[command(name = "recovery-key")]
    RecoveryKey,
    /// Restore `vault.enc`'s master key from a recovery key
    /// (read without echo from the terminal or stdin; never an argument).
    Recover,
    /// Show or switch where `vault.enc`'s master key is stored (`keyfile` or `keychain`).
    #[command(name = "key-storage")]
    KeyStorage {
        /// Target backend (`keyfile` or `keychain`). Omit to show the active backend.
        backend: Option<MasterKeyBackend>,
    },
}

#[derive(clap::Args)]
pub struct PlaceArgs {
    /// 1Password: the vault (default: anclav, made on first use).
    #[arg(long)]
    vault: Option<String>,
    /// Bitwarden: the folder (default: anclav, made on first use).
    #[arg(long)]
    folder: Option<String>,
    /// Bitwarden: an organisation's collection, by id, in place of a folder.
    #[arg(long)]
    collection: Option<String>,
}

pub fn run(ctx: &Ctx, cmd: SecretsCmd) -> Result<()> {
    match cmd {
        SecretsCmd::Store { store: None, .. } => show(ctx),
        SecretsCmd::Store {
            store: Some(kind),
            place,
        } => {
            let chosen = ctx
                .vault
                .pinned(chosen(ctx, kind, place)?)
                .map_err(anyhow::Error::from_boxed)?;
            let store = Arc::new(ctx.vault.open(&chosen));
            // A prompt is answered before the lock: every process's secret writes wait on it.
            unlock(&*store)?;
            let _held = ctx.vault.hold_writes()?;
            let from = in_use(ctx)?;
            let items = secrets_to_move(&ctx.profiles, &servers(ctx), &ctx.proxies, &*from)?;
            if !items.is_empty() {
                bail!(
                    "{} profile(s) or server(s) keep secrets in {}: `anclav secrets move {kind}` moves them and \
                     switches",
                    items.len(),
                    from.kind().title()
                );
            }
            ctx.vault
                .switch(&chosen, store)
                .map_err(anyhow::Error::from_boxed)?;
            let _ = from.finish_move_out();
            println!("secrets are kept in {} from now on", kind.title());
            Ok(())
        }
        SecretsCmd::Move { store, place, yes } => move_to(ctx, store, place, yes),
        SecretsCmd::Unlock => unlock(&*in_use(ctx)?),
        SecretsCmd::RecoveryKey => export_recovery_key(ctx),
        SecretsCmd::Recover => recover_vault(ctx),
        SecretsCmd::KeyStorage { backend } => key_storage(ctx, backend),
    }
}

fn key_storage(ctx: &Ctx, backend: Option<MasterKeyBackend>) -> Result<()> {
    if let Some(target) = backend {
        ctx.vault
            .set_master_key_backend(target)
            .map_err(anyhow::Error::from_boxed)?;
        println!(
            "Master key storage switched to {} ({}).",
            ctx.vault.active_master_key_backend(),
            ctx.vault.local_backend_label()
        );
        return Ok(());
    }
    let configured = ctx
        .settings
        .load()
        .map_err(anyhow::Error::from_boxed)?
        .secrets
        .master_key_backend;
    let active = ctx.vault.active_master_key_backend();
    let label = ctx.vault.local_backend_label();
    if configured.is_auto() {
        println!("{active} ({label}, configured: auto)");
    } else {
        println!("{active} ({label})");
    }
    Ok(())
}

fn export_recovery_key(ctx: &Ctx) -> Result<()> {
    ctx.prepare_secrets();
    let key = ctx
        .vault
        .export_recovery_key()
        .map_err(anyhow::Error::from_boxed)?;
    eprintln!("WARNING: Store this key offline. Anyone with it and vault.enc can read your saved secrets.");
    println!("{}", key.as_str());
    Ok(())
}

fn recover_vault(ctx: &Ctx) -> Result<()> {
    let input = zeroize::Zeroizing::new(read_secret("Recovery key: ")?);
    ctx.vault
        .restore_from_recovery_key(input.as_str())
        .map_err(anyhow::Error::from_boxed)?;
    println!(
        "Recovery key verified and saved to {}.",
        ctx.vault.local_backend_label()
    );
    Ok(())
}

fn servers(ctx: &Ctx) -> FsServers {
    FsServers::new(ctx.layout.clone())
}

fn chosen(ctx: &Ctx, kind: StoreKind, place: PlaceArgs) -> Result<SecretStoreSettings> {
    let mut s = ctx.settings.load().map_err(anyhow::Error::from_boxed)?.secrets;
    s.kind = kind;
    if let Some(v) = place.vault {
        s.onepassword_vault = v;
    }
    if let Some(f) = place.folder {
        s.bitwarden_folder = f;
        s.bitwarden_collection = None;
    }
    if place.collection.is_some() {
        s.bitwarden_collection = place.collection;
    }
    let s = s.checked()?;
    let now = ctx.settings.load().map_err(anyhow::Error::from_boxed)?.secrets;
    if !s.elsewhere_than(&now) {
        bail!("the secrets are kept there already");
    }
    Ok(s)
}

fn show(ctx: &Ctx) -> Result<()> {
    let in_use = in_use(ctx)?.kind();
    let all = ctx.settings.load().map_err(anyhow::Error::from_boxed)?.secrets;
    for kind in StoreKind::ALL {
        let status = ctx
            .vault
            .open(&SecretStoreSettings { kind, ..all.clone() })
            .status();
        let state = match status.state {
            StoreState::Ready => "ready",
            StoreState::Locked => "locked (`anclav secrets unlock`)",
            StoreState::SignedOut => "not signed in",
            StoreState::NoProgram => install_hint(kind),
        };
        let detail = if kind == StoreKind::Keychain && kind == in_use {
            format!(" ({})", local_backend_short_label(ctx))
        } else {
            String::new()
        };
        let version = status.version.map(|v| format!(" {v}")).unwrap_or_default();
        let mark = if kind == in_use { "*" } else { " " };
        println!("{mark} {:<10}{version}  {state}{detail}", kind.as_str());
    }
    Ok(())
}

fn local_backend_short_label(ctx: &Ctx) -> &'static str {
    if ctx.vault.local_backend_label() == "file vault (test)" {
        return "file vault (test)";
    }
    match ctx.vault.active_master_key_backend() {
        MasterKeyBackend::Keyfile => "local keyfile",
        MasterKeyBackend::Keychain | MasterKeyBackend::Auto => {
            #[cfg(target_os = "macos")]
            {
                "macOS Keychain"
            }
            #[cfg(not(target_os = "macos"))]
            {
                "Linux Secret Service"
            }
        }
    }
}

fn install_hint(kind: StoreKind) -> &'static str {
    match kind {
        StoreKind::Keychain => "",
        StoreKind::OnePassword => "not installed: `brew install 1password-cli`",
        StoreKind::Bitwarden => "not installed: `brew install bitwarden-cli`",
    }
}

/// Opens a store that is locked; Bitwarden's master password is read without echo.
fn unlock(store: &dyn SecretStore) -> Result<()> {
    match store.status().state {
        StoreState::Ready => return Ok(()),
        StoreState::NoProgram => bail!("{}: {}", store.kind().title(), install_hint(store.kind())),
        StoreState::SignedOut if store.kind() == StoreKind::Bitwarden => {
            bail!("Bitwarden is not signed in: run `bw login` once in a terminal")
        }
        StoreState::SignedOut => {
            bail!(
                "1Password is not signed in: turn on Settings → Developer → Integrate with 1Password CLI in its app"
            )
        }
        StoreState::Locked => {}
    }
    let password = match store.kind() {
        StoreKind::Bitwarden => Some(zeroize::Zeroizing::new(read_secret(
            "Bitwarden master password: ",
        )?)),
        _ => None,
    };
    store
        .unlock(password.as_deref().map(String::as_str))
        .map_err(anyhow::Error::from_boxed)
}

/// Unlocks the store in use when it is locked, before a command that needs secrets.
pub fn unlock_in_use(ctx: &Ctx) -> Result<()> {
    unlock(&*in_use(ctx)?)
}

/// Non-interactive check for `ProxyCommand`: never prompts or reads `stdin`.
/// Fails cleanly if the active secret store is locked or unavailable.
pub fn check_unlocked_noninteractive(ctx: &Ctx) -> Result<()> {
    let store = in_use(ctx)?;
    match store.status().state {
        StoreState::Ready => Ok(()),
        StoreState::NoProgram => bail!("{}: {}", store.kind().title(), install_hint(store.kind())),
        StoreState::SignedOut if store.kind() == StoreKind::Bitwarden => {
            bail!("Bitwarden is not signed in: run `bw login` once in a terminal")
        }
        StoreState::SignedOut => {
            bail!(
                "1Password is not signed in: turn on Settings → Developer → Integrate with 1Password CLI in its app"
            )
        }
        StoreState::Locked => {
            bail!(
                "{} is locked: run `anclav secrets unlock` in a terminal",
                store.kind().title()
            )
        }
    }
}

/// Under the move's lock: the store in use and what it keeps are still what was
/// listed (and unlocked) before it was taken; else nothing moves.
fn unchanged_since_listed(ctx: &Ctx, from: &Arc<Store>, listed: &[MoveItem], kind: StoreKind) -> Result<()> {
    let now = in_use(ctx)?;
    let items = secrets_to_move(&ctx.profiles, &servers(ctx), &ctx.proxies, &*now)?;
    let keys = |items: &[MoveItem]| items.iter().map(|i| i.key.clone()).collect::<Vec<_>>();
    if !Arc::ptr_eq(&now, from) || keys(&items) != keys(listed) {
        bail!(
            "the secrets changed meanwhile; nothing was moved: run `anclav secrets move {kind} --yes` again"
        );
    }
    Ok(())
}

/// The store in use now.
fn in_use(ctx: &Ctx) -> Result<Arc<Store>> {
    ctx.vault.current().map_err(anyhow::Error::from_boxed)
}

fn move_to(ctx: &Ctx, kind: StoreKind, place: PlaceArgs, yes: bool) -> Result<()> {
    let chosen = chosen(ctx, kind, place)?;
    let from = in_use(ctx)?;
    let items = secrets_to_move(&ctx.profiles, &servers(ctx), &ctx.proxies, &*from)?;
    let name = |key: &MoveKey| {
        let named = items.iter().find(|i| &i.key == key).and_then(|i| i.name.clone());
        match (named, key) {
            (Some(name), MoveKey::Server(_)) => format!("server {name}"),
            (Some(name), MoveKey::Proxy(_)) => format!("proxy {name}"),
            (Some(name), MoveKey::Profile(_)) => name,
            (None, _) => format!("(no profile) {key}"),
        }
    };
    println!(
        "{} profile(s) and server(s) keep secrets in {}; they move to {}:",
        items.len(),
        from.kind().title(),
        kind.title()
    );
    for i in &items {
        println!("  {}", name(&i.key));
    }
    if !yes {
        println!("`anclav secrets move {kind} --yes` moves them");
        return Ok(());
    }
    // Everything that may wait on the person (a password, an app's approval)
    // happens before the lock: every process's secret writes wait while it is held.
    unlock(&*from)?;
    let to = Arc::new(ctx.vault.open(&chosen));
    unlock(&*to)?;
    let chosen = ctx.vault.pinned(chosen).map_err(anyhow::Error::from_boxed)?;
    let to = Arc::new(ctx.vault.open(&chosen));
    let held = ctx.vault.hold_writes()?;
    unchanged_since_listed(ctx, &from, &items, kind)?;
    let done = move_secrets(
        &*from,
        &*to,
        &items,
        || ctx.vault.switch(&chosen, Arc::clone(&to)),
        |key, step| {
            let word = match step {
                MoveStep::Copying => return,
                MoveStep::Copied => "moved",
                MoveStep::Failed => "FAILED",
                MoveStep::Undone => "put back",
            };
            println!("  {word:<9} {}", name(key));
        },
    )?;
    println!(
        "{} moved; secrets are kept in {} from now on",
        done.moved,
        kind.title()
    );
    drop(held);
    if done.shared_items {
        println!(
            "WARNING: the old and the new store are one place under two names: nothing more was \
             removed, and what was removed was written again"
        );
    }
    if !done.lost.is_empty() {
        println!(
            "WARNING: {} secret item(s) could not be written again and are lost: {}",
            done.lost.len(),
            done.lost.iter().map(&name).collect::<Vec<_>>().join(", ")
        );
    }
    if !done.left_in_old.is_empty() && !done.shared_items {
        println!(
            "WARNING: {} could not remove {} of them; they are still there too",
            from.kind().title(),
            done.left_in_old.len()
        );
    }
    Ok(())
}

#[cfg(test)]
#[path = "secrets_tests.rs"]
mod tests;
