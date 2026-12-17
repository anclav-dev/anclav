//! Two-way sync of a project between a host folder and the guest (ADR 0005).
//!
//! Both sides scan their folder into a [`tree::Tree`] (content hashes, with a cache so
//! unchanged files are not read again). The host's [`engine`] merges the two trees
//! against the base (what both had after the last cycle, [`merge`]) and carries the
//! plan out over one stream to the guest's [`server`], which runs as the guest's
//! user. Paths from the other side are checked before use ([`fsops`]).

pub mod autorun;
pub mod classify;
pub mod client;
pub mod engine;
pub mod exec;
pub mod fsops;
mod gitconfig;
pub mod gitobject;
pub mod gitpack;
pub mod gitpolicy;
pub mod hostgit;
pub mod ignore;
mod landing;
pub mod mass;
pub mod merge;
pub mod names;
pub mod objects_hold;
mod reading;
pub mod recovery;
pub mod retry;
pub mod review;
pub mod rules;
pub mod runner;
pub mod scan;
pub mod server;
pub mod state;
pub mod status;
pub mod transfer;
pub mod tree;
pub mod watch;
pub mod wire;

pub use classify::Limits;
pub use engine::{Changes, Engine, Project, Status, Stop};
pub use rules::PRIVATE_KEY_MARKER;
pub use runner::{Wake, run};
pub use server::{WORK_DIR, serve, serve_with_ready, valid_project_name};
pub use wire::SYNC_PORT;
