//! The core's errors as the page's codes (`error.rs`): each one the person can act
//! on gets its own, with the values the words need; the rest are `failed`, with
//! the core's words as the detail.

#[path = "error_codes_domain.rs"]
mod domain;
#[path = "error_codes_store.rs"]
mod store;

pub(crate) use store::store_code;

use anclav_app::{AppError, TransferError};
use anclav_domain::{BrowserFinding, Failure, Fault, Finding, PersonaError, SettingError};

use crate::error::{Code, CommandError, Field};

impl From<AppError> for CommandError {
    fn from(e: AppError) -> Self {
        Self::from(&e)
    }
}

impl From<&AppError> for CommandError {
    #[expect(
        clippy::too_many_lines,
        reason = "exhaustive match over every AppError variant"
    )]
    fn from(e: &AppError) -> Self {
        match e {
            AppError::NotFound(_) => Self::new(Code::ProfileNotFound),
            AppError::Exists(name) => Self::new(Code::ProfileExists).with("name", name).on(Field::Name),
            AppError::Name(e) => e.into(),
            AppError::ProfileMeta(err) => err.into(),
            AppError::Device(e) => e.into(),
            AppError::Resources(e) => e.into(),
            AppError::Project(e) => e.into(),
            AppError::Port(e) => Self::failed(e),
            AppError::Preset(e) => e.into(),
            AppError::Provider(e) => e.into(),
            AppError::Endpoint(e) => Self::new(Code::EndpointValue).with("why", domain::endpoint_why(e)),
            AppError::EndpointInUse(_) => Self::new(Code::EndpointInUse),
            AppError::Variable(e) => Self::new(Code::VariableValue).with("why", domain::variable_why(e)),
            AppError::Persona(PersonaError::Screen(_)) => Self::new(Code::Screen),
            AppError::Persona(PersonaError::Setting(e)) => {
                Self::new(Code::BrowserValue).with("what", setting(e))
            }
            AppError::BrowserBlocked(BrowserFinding {
                finding: Finding::CoresAboveMachine { machine },
                ..
            }) => Self::new(Code::BrowserCores).with("machine", machine),
            AppError::BrowserBlocked(_) => Self::new(Code::BrowserValue).with("what", "setting"),
            AppError::BrowserOpen(_) => Self::new(Code::BrowserOpen),
            AppError::BrowserData(_) => Self::new(Code::BrowserData),
            AppError::Cookies(e) => {
                Self::new(Code::CookieFile).with("why", crate::browser_addons::cookie_error_why(e))
            }
            AppError::Transfer(e) => Self::new(Code::Transfer).with("why", transfer_why(e)),
            AppError::Addon(e) => {
                Self::new(Code::BrowserAddon).with("why", crate::browser_addons::addon_error_why(e))
            }
            AppError::Unsynced(_, projects) => {
                Self::new(Code::Unsynced).with("projects", projects.join(", "))
            }
            AppError::UnsyncedUnknown(id) => Self::new(Code::UnsyncedUnknown).with("id", id),
            AppError::Unreadable(folders) => {
                let names: Vec<&str> = folders.iter().map(|u| u.folder.as_str()).collect();
                Self::new(Code::Unreadable).with("folders", names.join(", "))
            }
            AppError::OnlySignIn(harness) => Self::new(Code::OnlySignIn).with("harness", harness),
            AppError::NotInstalled(harness, _) => Self::new(Code::NotInstalled).with("harness", harness),
            AppError::Accounts(r) => crate::accounts::command_error(r),
            AppError::Exit { source, .. } => source.into(),
            AppError::ExitPin(e) => Self::new(Code::ExitPin).with("why", exit_pin_why(e)),
            AppError::Proxy(_)
            | AppError::InvalidProxy(_)
            | AppError::ProxyExit { .. }
            | AppError::ProxyNotFound(_)
            | AppError::ProxyDuplicate
            | AppError::ProxyInUse { .. } => crate::proxy_views::command_error(e),
            AppError::Entry { source, .. } => crate::entry::entry_error(source),
            AppError::NotRunning(_) => Self::new(Code::NotRunning),
            AppError::File(r) => Self::new(Code::File).with("why", r.code()),
            AppError::NoExit(_) => Self::new(Code::NoExit),
            AppError::ExitDown(_, why) => Self::new(Code::ExitDown).with("why", why),
            AppError::Running(_) => Self::new(Code::Running),
            AppError::DiskShrink { have, want } => {
                Self::new(Code::DiskShrink).with("have", have).with("want", want)
            }
            AppError::MachineOutdated(_) => Self::new(Code::MachineOutdated),
            AppError::RestartNeeded(_) => Self::new(Code::RestartNeeded),
            AppError::NoBrowser(_) => Self::new(Code::NoBrowser),
            AppError::BrowserNotInstalled(_) => Self::new(Code::BrowserNotInstalled),
            AppError::BrowserAfterRestart(_) => Self::new(Code::BrowserAfterRestart),
            AppError::Machine {
                reason, fault: why, ..
            } => fault(
                &Failure::new(why.clone().unwrap_or(Fault::Unknown), reason.clone()),
                Code::MachineFailed,
            ),
            AppError::Late { .. } => Self::new(Code::MachineLate).with("detail", e),
            AppError::OnServer(_)
            | AppError::ServerCpuIdentityUnsupported(_)
            | AppError::ServerPartSkew(_)
            | AppError::ServerNotFound(_)
            | AppError::ServerUnusable(_)
            | AppError::ServerInUse { .. }
            | AppError::ServerIsVia { .. }
            | AppError::ExitKeyStaysHere { .. }
            | AppError::ServerIsEntry { .. }
            | AppError::ServerDirectHostLimit { .. }
            | AppError::DirectHostUnsupported { .. }
            | AppError::NoServerPart { .. }
            | AppError::ServerPartFailed { .. }
            | AppError::ServerKeySetup { .. }
            | AppError::ServerNeedsRoot { .. }
            | AppError::ServerSwapNoRoom { .. }
            | AppError::Server(_)
            | AppError::Route { .. } => crate::servers::command_error(e),
            AppError::Store(e) => crate::secret_store::error(e),
            AppError::NotMoved { cause, unrestored } => {
                let e = Self::from(&**cause);
                if unrestored.is_empty() {
                    e
                } else {
                    // Copies the new store kept although the move was undone.
                    e.with("unrestored", unrestored.len())
                }
            }
            AppError::SamePlace => Self::new(Code::StoreSame),
            AppError::InvalidTrustDigest => Self::new(Code::HostBuildTrustDigest),
            AppError::UnsupportedBuildTool(tool) => Self::new(Code::HostBuildTool).with("tool", tool),
            AppError::NoImage => Self::new(Code::NoImage),
            AppError::ImageOutdated => Self::new(Code::ImageOutdated),
            AppError::Release(r) => crate::image_download::refusal(*r),
            AppError::BrowserUpdate(u) => {
                Self::new(Code::BrowserUpdate).with("why", crate::browser_update::update_error_why(*u))
            }
            AppError::Bundle(b) => crate::bundle::command_error(b),
            AppError::Encryption(why) => encryption_error(why),
            AppError::Snapshot(s) => crate::snapshots::command_error(s),
            AppError::FolderNotFound(_) | AppError::Folder(_) => crate::folders::command_error(e),
            AppError::TemplateNotFound(_) | AppError::Template(_) => crate::templates::command_error(e),
            AppError::Vault(_) => crate::profile_vault::command_error(e),
            AppError::Catalog(_) => Self::internal(e),
            // A persona's resolver is read as part of the profile: it is listed
            // unreadable before this.
            AppError::Persona(PersonaError::Resolver(_))
            | AppError::AgentExitSystem(_)
            | AppError::AgentExitPinned(_)
            | AppError::NotOnServer(_)
            | AppError::ServerAnswers(_) => Self::failed(e),
            AppError::Adapter { source, .. } => store_code(&**source).unwrap_or_else(|| Self::failed(e)),
        }
    }
}

/// Why profile container encryption was refused, for the page's words.
fn encryption_error(why: &anclav_domain::EncryptionError) -> CommandError {
    match why {
        anclav_domain::EncryptionError::LocalUnsupported => {
            CommandError::new(Code::Encryption).with("why", "localUnsupported")
        }
        anclav_domain::EncryptionError::ServerNoGocryptfs(name) => CommandError::new(Code::Encryption)
            .with("why", "serverNoGocryptfs")
            .with("name", name),
        anclav_domain::EncryptionError::MissingKey(_) => {
            CommandError::new(Code::Encryption).with("why", "missingKey")
        }
        anclav_domain::EncryptionError::Container(detail) => CommandError::new(Code::Encryption)
            .with("why", "containerFailed")
            .with("detail", detail),
    }
}

/// Which exit-pin field was refused, for the page's words.
const fn exit_pin_why(e: &anclav_domain::ExitPinError) -> &'static str {
    match e {
        anclav_domain::ExitPinError::InvalidIp => "ip",
        anclav_domain::ExitPinError::InvalidCountry => "country",
    }
}

/// Why a browser session transfer was refused, for the page's words.
const fn transfer_why(e: &TransferError) -> &'static str {
    match e {
        TransferError::InvalidUrl => "invalidUrl",
        TransferError::TooManyCookies => "tooManyCookies",
        TransferError::PayloadTooLarge => "payloadTooLarge",
        TransferError::InvalidCookie => "invalidCookie",
        TransferError::BrowserCloseTimedOut => "browserCloseTimedOut",
    }
}

/// Which browser value was refused, for the page's words.
const fn setting(e: &SettingError) -> &'static str {
    match e {
        SettingError::Language => "language",
        SettingError::Position => "position",
        SettingError::WebGl => "webgl",
        SettingError::Fonts => "fonts",
        SettingError::Media => "media",
        SettingError::Cores => "cores",
        SettingError::StartPages => "startPages",
    }
}

/// Why a machine or a project's sync stopped working, with the log's English as
/// `detail`; `unknown`: the code for a fault an older machine said in words only.
pub fn fault(failure: &Failure, unknown: Code) -> CommandError {
    let e = match &failure.fault {
        Fault::Setup => CommandError::new(Code::MachineSetup),
        Fault::NetworkStopped => CommandError::new(Code::NetworkStopped),
        Fault::Crashed => CommandError::new(Code::MachineCrashed),
        Fault::AgentSilent => CommandError::new(Code::AgentSilent),
        Fault::AgentProtocol => CommandError::new(Code::ImageOutdated),
        Fault::AgentFailed => CommandError::new(Code::AgentFailed),
        Fault::BootStopped => CommandError::new(Code::BootStopped),
        Fault::Unreadable => CommandError::new(Code::StatusUnreadable),
        Fault::TooLarge { limit_gib } => CommandError::new(Code::ProjectTooLarge).with("limit", limit_gib),
        Fault::DiskNearlyFull => CommandError::new(Code::DiskNearlyFull),
        Fault::BothChanged { path } => CommandError::new(Code::BothChanged).with("path", path),
        Fault::SyncUnreachable => CommandError::new(Code::SyncUnreachable),
        Fault::SyncBroke => CommandError::new(Code::SyncBroke),
        Fault::SyncFailed => CommandError::new(Code::SyncFailed),
        Fault::ProjectFolderGone => CommandError::new(Code::ProjectFolderGone),
        Fault::ProjectFolderReplaced => CommandError::new(Code::ProjectFolderReplaced),
        Fault::GitObjectsWaiting { path, on_machine } => CommandError::new(Code::GitObjectsWaiting)
            .with("path", path)
            .with("side", if *on_machine { "machine" } else { "computer" }),
        Fault::MassDeletion { files, on_machine } => CommandError::new(Code::MassDeletion)
            .with("count", files)
            .with("side", if *on_machine { "machine" } else { "computer" }),
        Fault::SyncRefused {
            path,
            why,
            on_machine,
        } => CommandError::new(Code::SyncRefused)
            .with("path", path)
            .with("why", domain::sync_refusal(*why))
            .with("side", if *on_machine { "machine" } else { "computer" }),
        Fault::NoAccount => CommandError::new(Code::NoAccount),
        Fault::Unknown => CommandError::new(unknown),
    };
    if failure.detail.is_empty() {
        e
    } else {
        e.with("detail", &failure.detail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;
    use anclav_domain::{Forbidden, NameError, ProfileId, ProfileNameError, ProjectError};

    fn json(e: impl Into<CommandError>) -> serde_json::Value {
        serde_json::to_value(e.into()).unwrap()
    }

    #[test]
    fn the_core_reaches_the_page_as_codes_with_values() {
        let id = ProfileId::try_from("work").unwrap();
        let running = json(AppError::Running(id));
        assert_eq!(
            (running["kind"].as_str(), running["code"].as_str()),
            (Some("running"), Some("running"))
        );
        let shrink = json(AppError::DiskShrink { have: 64, want: 32 });
        assert_eq!(
            (shrink["code"].as_str(), shrink["params"]["want"].as_str()),
            (Some("diskShrink"), Some("32"))
        );
        let long = json(AppError::Name(ProfileNameError::TooLong { max: 64 }));
        assert_eq!(
            (long["code"].as_str(), long["field"].as_str()),
            (Some("nameTooLong"), Some("name"))
        );
        assert_eq!(long["params"]["max"], "64");
        let reserved = json(NameError::ReservedUser("root".into()));
        assert_eq!(
            (reserved["field"].as_str(), reserved["params"]["name"].as_str()),
            (Some("user"), Some("root"))
        );
    }

    #[test]
    fn no_sentence_of_the_core_is_shown_as_it_is() {
        // Only a failure the person cannot act on carries the core's words.
        let image = CommandError::from(AppError::NoImage);
        assert_eq!((image.kind, image.code), (ErrorKind::NoImage, Code::NoImage));
        assert!(image.params.is_empty());
        // An image for another version is offered an import as a missing one is;
        // a machine on an older VMM, a restart.
        let old = CommandError::from(AppError::ImageOutdated);
        assert_eq!((old.kind, old.code), (ErrorKind::NoImage, Code::ImageOutdated));
        let id = ProfileId::try_from("work").unwrap();
        let running = CommandError::from(AppError::MachineOutdated(id));
        assert_eq!(
            (running.kind, running.code),
            (ErrorKind::Outdated, Code::MachineOutdated)
        );
        let home = CommandError::from(ProjectError::Forbidden("/Users/me".into(), Forbidden::Home));
        assert_eq!(
            (home.code, home.params["folder"].as_str()),
            (Code::ProjectHome, "/Users/me")
        );
        let broken = CommandError::from(AppError::Adapter {
            step: "save profile",
            source: "disk full".into(),
        });
        assert_eq!(
            (broken.code, broken.params["detail"].as_str()),
            (Code::Failed, "save profile: disk full")
        );
        let catalog = CommandError::from(AppError::Catalog(anclav_domain::PlanError::Name("bad".into())));
        assert_eq!((catalog.kind, catalog.code), (ErrorKind::Failed, Code::Internal));
        assert!(catalog.params["detail"].contains("bad"));
        let late = CommandError::from(AppError::Late {
            step: "open the browser",
            reason: "the VMM did not answer".into(),
        });
        assert_eq!(late.kind, ErrorKind::Failed);
        assert_eq!(late.code, Code::MachineLate);
        assert_eq!(late.params["detail"], "open the browser: the VMM did not answer");
        let local_enc = CommandError::from(AppError::Encryption(
            anclav_domain::EncryptionError::LocalUnsupported,
        ));
        assert_eq!(local_enc.code, Code::Encryption);
        assert_eq!(local_enc.params["why"], "localUnsupported");
        let srv_enc = CommandError::from(AppError::Encryption(
            anclav_domain::EncryptionError::ServerNoGocryptfs("box".into()),
        ));
        assert_eq!(srv_enc.code, Code::Encryption);
        assert_eq!(srv_enc.params["why"], "serverNoGocryptfs");
        assert_eq!(srv_enc.params["name"], "box");
        let missing_key = CommandError::from(AppError::Encryption(
            anclav_domain::EncryptionError::MissingKey("work".into()),
        ));
        assert_eq!(missing_key.code, Code::Encryption);
        assert_eq!(missing_key.params["why"], "missingKey");
        let container_err = CommandError::from(AppError::Encryption(
            anclav_domain::EncryptionError::Container("attach failed".into()),
        ));
        assert_eq!(container_err.code, Code::Encryption);
        assert_eq!(container_err.params["why"], "containerFailed");
        assert_eq!(container_err.params["detail"], "attach failed");
    }

    #[test]
    fn transfer_host_build_entry_and_not_a_folder_carry_structured_params() {
        let transfer = CommandError::from(AppError::Transfer(TransferError::BrowserCloseTimedOut));
        assert_eq!(
            (transfer.code, transfer.params["why"].as_str()),
            (Code::Transfer, "browserCloseTimedOut")
        );
        let digest = CommandError::from(AppError::InvalidTrustDigest);
        assert_eq!(digest.code, Code::HostBuildTrustDigest);
        let tool = CommandError::from(AppError::UnsupportedBuildTool("make".into()));
        assert_eq!(
            (tool.code, tool.params["tool"].as_str()),
            (Code::HostBuildTool, "make")
        );
        let entry = CommandError::from(AppError::Entry {
            id: None,
            source: anclav_domain::EntryError::IncompatibleWithWireGuardExit,
        });
        assert_eq!(
            (entry.code, entry.params["why"].as_str()),
            (Code::EntryIncompatible, "wireguardExit")
        );
        let not_dir = CommandError::from(anclav_store_fs::ProjectFolderError::NotAFolder(
            "/tmp/file.txt".into(),
        ));
        assert_eq!(
            (not_dir.code, not_dir.params["path"].as_str()),
            (Code::NotAFolder, "/tmp/file.txt")
        );
    }
}
