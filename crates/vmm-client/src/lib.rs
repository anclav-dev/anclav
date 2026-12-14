//! A running `anclav-vmm` as seen from its run folder: the control socket's
//! client, the VMM's status as the use cases' [`anclav_app::RuntimeStatus`],
//! and a boot plan as its spec. The run folder is the VMM's own on this
//! computer, or one whose sockets are forwarded from a server (ADR 0019):
//! the client cannot tell them apart.

pub mod control;
pub mod machine;
pub mod spec;
pub mod status;
