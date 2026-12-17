//! `anclav rm`: deletes a profile, its machine and what it keeps here; with
//! `--forget-here`, a server profile whose server is gone for good is removed
//! from this computer only.

use anclav_app::ServerAutoStartStore;
use anclav_domain::ProfileId;
use anyhow::Result;

use crate::ctx::Ctx;
use crate::host_build;

pub(crate) fn run(ctx: &Ctx, raw_id: &str, force: bool, forget_here: bool) -> Result<()> {
    let pid = ProfileId::try_from(raw_id)?;
    if forget_here {
        ctx.prepare_secrets();
        let left = ctx.profile_service().forget_here(&pid, &ctx.runtime, &ctx.keys)?;
        let server = ctx
            .servers_service()
            .get(&left.server)
            .map_or_else(|_| left.server.to_string(), |s| s.name.to_string());
        println!("forgot {pid} on this computer");
        println!(
            "what it kept on server {server} stays there: its folder profiles/{pid}{}; \
             remove it on the server if the server comes back",
            if left.direct {
                ", and what it made in the server user's home"
            } else {
                " and its disk"
            }
        );
    } else {
        ctx.delete_profile(&pid, force)?;
    }
    let _ = ctx.server_autostart.forget_profile(&pid);
    let res = host_build::revoke_profile(ctx, &pid);
    ctx.refresh_ssh_config_if_enabled();
    res
}

#[cfg(test)]
mod tests {
    use clap::Parser as _;

    use crate::server::ServerCmd;
    use crate::{Cli, Cmd};

    #[test]
    fn forgetting_here_and_taking_over_are_asked_for_by_name() {
        let parsed = Cli::try_parse_from(["anclav", "rm", "work", "--forget-here"]).unwrap();
        assert!(matches!(
            parsed.cmd,
            Cmd::Rm { id, force: false, forget_here: true } if id == "work"
        ));
        assert!(
            Cli::try_parse_from(["anclav", "rm", "work", "--forget-here", "--force"]).is_err(),
            "forgetting here never also forces"
        );
        let adopt = Cli::try_parse_from(["anclav", "server", "adopt", "work"]).unwrap();
        assert!(matches!(
            adopt.cmd,
            Cmd::Server(ServerCmd::Adopt { profile, yes: false }) if profile == "work"
        ));
    }
}
