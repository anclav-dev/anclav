//! A running `anclav-vmm` as seen from its run folder: the control socket's
//! client, the VMM's status as the use cases' [`anclav_app::RuntimeStatus`],
//! a boot plan as its spec, and shared RFB browser control (ADR 0031). The run
//! folder is the VMM's own on this computer, or one whose sockets are forwarded
//! from a server (ADR 0019): the client cannot tell them apart.

pub mod agent_browser;
pub mod control;
#[cfg(feature = "fuzzing")]
pub mod fuzzing;
pub mod machine;
pub mod rfb;
mod rfb_clipboard;
pub mod rfb_image;
pub mod rfb_keys;
mod rfb_wire;
pub mod spec;
pub mod status;

#[cfg(test)]
mod agent_browser_tests;
#[cfg(test)]
mod rfb_clipboard_tests;
#[cfg(test)]
mod rfb_tests;
