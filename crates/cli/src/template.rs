//! `anclav template list|rm <id>`: manage saved profile templates via `TemplateService`.

use anclav_domain::{Location, ProfileTemplate, TemplateExit, TemplateId};
use anyhow::Result;
use clap::Subcommand;

use crate::ctx::Ctx;

#[derive(Subcommand, Debug)]
pub enum TemplateCmd {
    /// List saved profile templates.
    List,
    /// Delete a saved profile template.
    Rm { id: String },
}

pub fn run(ctx: &Ctx, cmd: TemplateCmd) -> Result<()> {
    let svc = ctx.templates();
    match cmd {
        TemplateCmd::List => {
            let templates = svc.list()?;
            if templates.is_empty() {
                println!("no templates saved");
                return Ok(());
            }
            for tpl in &templates {
                println!("{}", format_row(tpl));
            }
        }
        TemplateCmd::Rm { id } => {
            let tid = TemplateId::try_from(id.as_str())?;
            svc.delete(&tid)?;
            println!("removed template {tid}");
        }
    }
    Ok(())
}

pub(crate) fn format_row(t: &ProfileTemplate) -> String {
    let location = match &t.location {
        Location::Local if t.encrypted => "local (encrypted)".to_owned(),
        Location::Local => "local".to_owned(),
        Location::Server(sid) if t.encrypted => format!("server:{sid} (encrypted)"),
        Location::Server(sid) => format!("server:{sid}"),
    };
    let exit = match &t.exit {
        TemplateExit::None => "none".to_owned(),
        TemplateExit::System => "system".to_owned(),
        TemplateExit::Tor => "tor".to_owned(),
        TemplateExit::Saved { id } => format!("saved:{id}"),
    };
    let mut modules = Vec::new();
    if t.agents_enabled {
        modules.push("agents".to_owned());
    }
    if t.browser_enabled {
        let browser = match t.browser_os {
            Some(os) => format!("browser({})", os.name()),
            None => "browser".to_owned(),
        };
        modules.push(browser);
    }
    if t.persona_enabled {
        modules.push("persona".to_owned());
    }
    if t.vault_enabled {
        modules.push("vault".to_owned());
    }
    let mods = if modules.is_empty() {
        "-".to_owned()
    } else {
        modules.join(",")
    };
    let r = &t.resources;
    format!(
        "{:<14} {:<22} {:<16} exit:{:<18} {}c/{}M/{}M  {mods}",
        t.id.as_str(),
        t.name.as_str(),
        location,
        exit,
        r.cores,
        r.memory_mib,
        r.disk_mib,
    )
}

#[cfg(test)]
mod tests {
    use anclav_app::SaveTemplateInput;
    use anclav_domain::{BrowserOs, Resources};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn template_list_and_rm_end_to_end() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_tests(dir.path());
        let mut r = StdRng::seed_from_u64(71);

        run(&ctx, TemplateCmd::List).unwrap();

        let saved = ctx
            .templates()
            .save(
                SaveTemplateInput {
                    name: "Research EU".into(),
                    location: Location::Local,
                    encrypted: false,
                    exit: TemplateExit::System,
                    resources: Resources::default(),
                    browser_enabled: true,
                    browser_os: Some(BrowserOs::Linux),
                    browser_match_device: true,
                    persona_enabled: true,
                    agents_enabled: true,
                    vault_enabled: true,
                },
                &mut r,
            )
            .unwrap();
        let row = format_row(&saved);
        assert!(
            row.contains(saved.id.as_str()) && row.contains("Research EU"),
            "{row}"
        );
        assert!(
            row.contains("exit:system")
                && row.contains("agents")
                && row.contains("browser(linux)")
                && row.contains("persona"),
            "{row}"
        );

        // Invalid id and missing id fail cleanly.
        assert!(run(&ctx, TemplateCmd::Rm { id: "bad".into() }).is_err());
        assert!(
            run(
                &ctx,
                TemplateCmd::Rm {
                    id: "0123456789ab".into()
                }
            )
            .is_err()
        );

        run(
            &ctx,
            TemplateCmd::Rm {
                id: saved.id.as_str().into(),
            },
        )
        .unwrap();
        assert!(ctx.templates().list().unwrap().is_empty());

        let encrypted_local = ctx
            .templates()
            .save(
                SaveTemplateInput {
                    name: "Vault Local".into(),
                    location: Location::Local,
                    encrypted: true,
                    exit: TemplateExit::None,
                    resources: Resources::default(),
                    browser_enabled: false,
                    browser_os: None,
                    browser_match_device: false,
                    persona_enabled: false,
                    agents_enabled: true,
                    vault_enabled: false,
                },
                &mut r,
            )
            .unwrap();
        let enc_row = format_row(&encrypted_local);
        assert!(enc_row.contains("local (encrypted)"), "{enc_row}");
    }
}
