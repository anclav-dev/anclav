//! Putting the remote part on a server and taking it off (ADR 0019, Phase 2):
//! the tarball for the server's architecture goes up checked by its sha256,
//! is unpacked beside the versions already there, and its own helper puts it
//! in place. Each step is idempotent: a version already unpacked is not sent
//! again, and installing it again only puts it in place again.

use anclav_domain::{Arch, Prepared, Server, ServerHealth, ServerId, part_scripts, tarball_path};

use crate::error::{AppError, StepExt};
use crate::ports::{ProfileStore, RemoteHost, ServerParts, ServerStore, ServerVault};
use crate::servers::ServersService;

/// Unpacking a version and putting it in place (or taking the part off): a
/// minute or so; a server that hangs on it fails the step instead of holding it.
const PART_SCRIPT_LIMIT: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// Where an install is, for the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallStep {
    Checking,
    Uploading { sent: u64, total: u64 },
    Unpacking,
    Installing,
}

const fn arch_word(arch: Arch) -> &'static str {
    match arch {
        Arch::X86_64 => "x86_64",
        Arch::Arm64 => "arm64",
    }
}

impl<P: ProfileStore, S: ServerStore, R: RemoteHost, K: ServerVault> ServersService<'_, P, S, R, K> {
    /// Installs (or updates to) this app's remote part on server `id`, after a
    /// check that finds nothing missing but what the install fixes itself.
    /// Returns the server as the check after it found it.
    pub fn install(
        &self,
        id: &ServerId,
        parts: &impl ServerParts,
        step: &mut dyn FnMut(InstallStep),
    ) -> Result<Server, AppError> {
        step(InstallStep::Checking);
        let server = self.check(id)?;
        let unusable = || AppError::ServerUnusable(server.name.to_string());
        let ServerHealth::Checked { facts } = &server.health else {
            return Err(unusable());
        };
        let arch = facts.arch().ok_or_else(unusable)?;
        let part = parts
            .part(arch)
            .step("find the server part")?
            .ok_or(AppError::NoServerPart {
                arch: arch_word(arch),
            })?;
        if !facts.installable() && !facts.updatable(part.size) {
            return Err(unusable());
        }
        let folder = server.folder.as_ref();
        let said = self.run(
            &server,
            "preparing the folder",
            &part_scripts::prepare(folder, &part.version),
        )?;
        let prepared = Prepared::parse(&String::from_utf8_lossy(&said))
            .map_err(|e| failed(&server, "preparing the folder", e.to_string()))?;
        if prepared.unpacked.as_ref() != Some(&part.sha256) {
            let total = part.size;
            step(InstallStep::Uploading { sent: 0, total });
            let to = tarball_path(&prepared.folder, &part.version);
            self.remote
                .upload(&server, &part.path, &to, part.sha256.as_str(), &mut |sent| {
                    step(InstallStep::Uploading { sent, total });
                })
                .step("upload the server part")?;
            step(InstallStep::Unpacking);
            self.run(
                &server,
                "unpacking",
                &part_scripts::unpack(&prepared.folder, &part.version, &part.sha256),
            )?;
        }
        step(InstallStep::Installing);
        self.run(
            &server,
            "installing",
            &part_scripts::install(&prepared.folder, &part.version),
        )?;
        self.check(id)
    }

    /// Takes the remote part off server `id` (refused while profiles live
    /// there, or by the helper while machines run); the profiles' folders stay.
    pub fn uninstall(&self, id: &ServerId) -> Result<Server, AppError> {
        let server = self.get(id)?;
        self.refuse_in_use(&server)?;
        let secrets = self.vault.get(id).step("read the server's secrets")?;
        self.remote
            .connect(&server, &secrets)
            .step("connect to the server")?;
        self.run(
            &server,
            "removing the server part",
            &part_scripts::uninstall(server.folder.as_ref()),
        )?;
        self.check(id)
    }

    /// Runs a script with `sh -s`; anything but success is the server's words.
    fn run(&self, server: &Server, step: &'static str, script: &str) -> Result<Vec<u8>, AppError> {
        let ran = self
            .remote
            .exec(server, "sh -s", script.as_bytes(), PART_SCRIPT_LIMIT)
            .step(step)?;
        if ran.code == Some(0) {
            return Ok(ran.stdout);
        }
        let said = match ran.stderr.trim() {
            "" => match ran.code {
                Some(code) => format!("it ended with code {code}"),
                None => "it was stopped by a signal".to_owned(),
            },
            words => words.to_owned(),
        };
        Err(failed(server, step, said))
    }
}

fn failed(server: &Server, step: &'static str, said: String) -> AppError {
    AppError::ServerPartFailed {
        server: server.name.to_string(),
        step,
        said,
    }
}

#[cfg(test)]
#[path = "servers_install_tests.rs"]
mod tests;
