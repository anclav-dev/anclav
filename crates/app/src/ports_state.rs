//! What the use cases keep of a profile's machine between its runs.

use anclav_domain::{
    BrowserPersona, Components, FontSystem, HarnessPermissions, HostBuildMode, JournalSettings, Presets,
    Resources,
};

/// What is known about a profile's machine between runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MachineState {
    /// Device revision the guest has applied; `None` before the first provisioning.
    pub applied_revision: Option<u32>,
    /// The image the machine last booted (its kernel and layers: the current one
    /// at that start, ADR 0012); `None` before its disk was made.
    pub image: Option<String>,
    /// The presets the machine last started with: it keeps them until it starts
    /// again, whatever the profile says meanwhile.
    pub presets: Option<Presets>,
    /// The persona the running browser started with (a change waits for its next start).
    pub browser: Option<BrowserPersona>,
    /// The cores and memory the machine last started with, likewise.
    pub resources: Option<Resources>,
    /// The components the machine last started with (ADR 0018); `None`: it
    /// started before they existed, with the browser.
    pub components: Option<Components>,
    /// The browser was removed with its data while the machine was stopped:
    /// its data goes at the next start.
    pub forget_browser_data: bool,
    /// The system whose font disk the machine started with (ADR 0013); `None`:
    /// none was attached.
    pub fonts: Option<FontSystem>,
    /// SHA-256 digest of the Camoufox override ISO attached on boot; `None`:
    /// none was attached.
    pub browser_override: Option<String>,
    /// Host build bridge mode the machine booted with (ADR 0030).
    pub host_build_mode: Option<HostBuildMode>,
    /// Whether the optional isolated device-identity module was enabled on boot.
    pub persona_enabled: Option<bool>,
    /// Whether the optional AI agents module was enabled on boot.
    pub agents_enabled: Option<bool>,
    /// Request journal settings the machine booted with (ADR 0025).
    pub journal: Option<JournalSettings>,
    /// Per-harness permission modes currently linked inside the machine's disk.
    pub harness_permissions: Option<HarnessPermissions>,
}
