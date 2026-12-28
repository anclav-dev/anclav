//! What adapters report that the use cases tell apart: each becomes its own
//! [`AppError`] at the step that met it ([`AppError::at`]).

use anclav_domain::{AddonError, BundleError, ProfileId};
use thiserror::Error;

use super::{AdapterError, AppError};

/// What an adapter reports when the machine (its VMM, or the agent in it) did
/// not answer within the request's deadline; the use case's step makes it
/// [`AppError::Late`]. `0`: the log's English.
#[derive(Debug, Error)]
#[error("{0}")]
pub struct NoAnswer(pub String);

/// What an adapter reports when a machine's VMM is running but closed a request
/// without an answer: a VMM built before the request existed (a machine started
/// by an older version of the app). The step makes it [`AppError::MachineOutdated`].
#[derive(Debug, Error)]
#[error("machine {0} runs a VMM that does not know this request")]
pub struct VmmTooOld(pub ProfileId);

/// What the stand-in for local-only operations answers for server profiles;
/// the use case's step makes it [`AppError::OnServer`].
#[derive(Debug, Error)]
#[error("this action is only available for local profiles (profile {0} runs on a server)")]
pub struct NotYetOnServer(pub ProfileId);

/// What a runtime reports when the projects' sync state is in an encrypted
/// container that is closed: whether the last sync finished cannot be read.
#[derive(Debug, Error)]
#[error("the projects' sync state is in the profile's encrypted container, which is closed")]
pub struct SyncStateSealed;

/// Reported by the remote runtime when a profile with custom device identity enabled
/// tries to start on a Linux server that cannot set ARM64 `MIDR_EL1` (`arm64` Linux `>= 6.15`).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("server {server:?} does not support custom CPU identity (requires an arm64 Linux >= 6.15 server)")]
pub struct CpuIdentityUnsupported {
    pub server: String,
}

/// Reported by the remote runtime when a server's remote part is not the one
/// this app carries: a machine there would run another release's VMM. `newer`:
/// the server's part is from a newer release (this app is the one to update).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerPartSkew {
    pub server: String,
    pub installed: String,
    pub app: String,
    pub newer: bool,
}

impl std::fmt::Display for ServerPartSkew {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let fix = if self.newer {
            "update this app"
        } else {
            "update the server part, then start the machine"
        };
        write!(
            f,
            "server {:?} has the server part {}, this app carries {}: {fix}",
            self.server, self.installed, self.app
        )
    }
}

impl std::error::Error for ServerPartSkew {}

/// Reported by the remote runtime when a profile's exit signs in as server
/// `server`'s login user: its key would leave this computer for another server
/// (see [`AppError::ExitKeyStaysHere`]).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("the exit signs in as the login user of server {server:?}; its key stays on this computer")]
pub struct ExitOnLoginUser {
    pub server: String,
}

impl AppError {
    /// An adapter's error at `step`, typed: a machine late, a machine on a
    /// server, a secret store's failure, or the adapter's own words.
    pub fn at(step: &'static str, source: AdapterError) -> Self {
        let source = match source.downcast::<anclav_domain::SnapshotError>() {
            Ok(error) => return Self::Snapshot(*error),
            Err(source) => source,
        };
        let source = match source.downcast::<VmmTooOld>() {
            Ok(old) => return Self::MachineOutdated(old.0),
            Err(source) => source,
        };
        match source.downcast::<NoAnswer>() {
            Ok(late) => Self::Late { step, reason: late.0 },
            Err(source) => match source.downcast::<NotYetOnServer>() {
                Ok(there) => Self::OnServer(there.0),
                Err(source) => match source.downcast::<crate::secret_store::StoreError>() {
                    Ok(store) => Self::Store(*store),
                    Err(source) => match source.downcast::<crate::image_ports::ReleaseRefusal>() {
                        Ok(refusal) => Self::Release(*refusal),
                        Err(source) => match source.downcast::<AddonError>() {
                            Ok(addon) => Self::Addon(*addon),
                            Err(source) => {
                                match source.downcast::<crate::browser_update::BrowserUpdateError>() {
                                    Ok(update) => Self::BrowserUpdate(*update),
                                    Err(source) => match source.downcast::<BundleError>() {
                                        Ok(bundle) => Self::Bundle(*bundle),
                                        Err(source) => match source.downcast::<CpuIdentityUnsupported>() {
                                            Ok(unsupported) => {
                                                Self::ServerCpuIdentityUnsupported(*unsupported)
                                            }
                                            Err(source) => match source.downcast::<ServerPartSkew>() {
                                                Ok(skew) => Self::ServerPartSkew(*skew),
                                                Err(source) => login_exit(step, source),
                                            },
                                        },
                                    },
                                }
                            }
                        },
                    },
                },
            },
        }
    }
}

/// [`ExitOnLoginUser`] as its [`AppError`], or the adapter's own words.
fn login_exit(step: &'static str, source: AdapterError) -> AppError {
    match source.downcast::<ExitOnLoginUser>() {
        Ok(on_login) => AppError::ExitKeyStaysHere {
            server: on_login.server,
        },
        Err(source) => AppError::Adapter { step, source },
    }
}
