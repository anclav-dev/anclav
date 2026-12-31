//! Reaching a machine from the host over ssh, with nothing of the host's environment
//! or ssh configuration sent along: the command line (for the CLI, the app's
//! terminal and a command to copy), the `ProxyCommand` pipe to the machine's vsock
//! socket, scripts run in the guest, and `Host` entries for agent apps.

mod config;
mod login;
mod proxy;
mod shell;
mod user_data;

pub use config::{HostEntries, IncludeLine, ssh_alias};
pub use login::{GUEST_TERM, Login, Ssh, shell_quote};
pub use proxy::{connect_if_ready_or_run, connect_or_run, proxy};
pub use shell::SshShell;
pub use user_data::SshUserData;

type Result<T> = std::result::Result<T, anclav_app::AdapterError>;
