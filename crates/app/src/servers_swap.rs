//! Turning swap off on a server (ADR 0019): the machines' memory, keys
//! included, must not be written to the server's disk. The script runs as the
//! login user, as root or through `sudo -n`; without either nothing changes and
//! the person is told so (they run the command themselves). The server is
//! checked again after it, so its page shows what is true now.

use std::time::Duration;

use anclav_domain::{
    SWAP_OFF_NEEDS_ROOT, SWAP_OFF_NO_ROOM, Server, ServerId, SwapOffSaid, swap_off_command, swap_off_script,
};

use crate::error::{AppError, StepExt};
use crate::ports::{ProfileStore, RemoteHost, ServerStore, ServerVault};
use crate::servers::ServersService;

/// Stopping swap moves what is in it back to memory, and its files are then
/// overwritten, which takes a while on a busy server with a slow disk; one
/// that hangs fails the step instead of holding it (and leaves the files to
/// wipe written down for the next run).
const SWAP_OFF_LIMIT: Duration = Duration::from_secs(15 * 60);
const KIB_PER_MIB: u64 = 1024;

/// Swap turned off: the server checked again, and the swap partitions whose
/// old contents are still on its disk (swap files were wiped and removed).
#[derive(Debug, Clone)]
pub struct SwapOff {
    pub server: Server,
    pub partitions: Vec<String>,
}

impl<P: ProfileStore, S: ServerStore, R: RemoteHost, K: ServerVault> ServersService<'_, P, S, R, K> {
    /// Turns swap off on the server now and after restarts, then checks it.
    /// Refused, changing nothing, when what is in swap would not fit in memory.
    pub fn turn_off_swap(&self, id: &ServerId) -> Result<SwapOff, AppError> {
        let server = self.get(id)?;
        let secrets = self.vault.get(id).step("read the server's secrets")?;
        self.remote
            .connect(&server, &secrets)
            .step("connect to the server")?;
        let ran = self
            .remote
            .exec(
                &server,
                swap_off_command(),
                swap_off_script().as_bytes(),
                SWAP_OFF_LIMIT,
            )
            .step("turn swap off")?;
        let said = SwapOffSaid::read(&String::from_utf8_lossy(&ran.stdout));
        match ran.code {
            Some(0) => Ok(SwapOff {
                server: self.check(id)?,
                partitions: said.partitions,
            }),
            Some(SWAP_OFF_NEEDS_ROOT) => Err(AppError::ServerNeedsRoot {
                server: server.name.to_string(),
            }),
            Some(SWAP_OFF_NO_ROOM) => Err(AppError::ServerSwapNoRoom {
                server: server.name.to_string(),
                in_swap_mib: said.in_swap_kib.unwrap_or_default() / KIB_PER_MIB,
                free_mib: said.free_kib.unwrap_or_default() / KIB_PER_MIB,
            }),
            code => Err(AppError::ServerPartFailed {
                server: server.name.to_string(),
                step: "turning swap off",
                said: match ran.stderr.trim() {
                    "" => format!("it ended with {code:?}"),
                    words => words.to_owned(),
                },
            }),
        }
    }
}

#[cfg(test)]
#[path = "servers_swap_tests.rs"]
mod tests;
