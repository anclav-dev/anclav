//! User profile templates: thin Tauri commands over `TemplateService`.

use anclav_app::{AppError, SaveTemplateInput};
use anclav_domain::{
    BrowserOs, Location, ProfileTemplate, ProxyId, ServerId, TemplateError, TemplateExit, TemplateId,
};
use rand::rng;
use serde::{Deserialize, Serialize};
use crate::AppHandle;

use crate::error::{Code, CommandError, CommandResult, Field};
use crate::off_main;
use crate::views::ResourcesView;

#[expect(clippy::struct_excessive_bools, reason = "serialized template view fields")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateView {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_id: Option<String>,
    pub encrypted: bool,
    pub exit_kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_proxy_id: Option<String>,
    pub resources: ResourcesView,
    pub browser_enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub browser_os: Option<BrowserOs>,
    pub browser_match_device: bool,
    pub persona_enabled: bool,
    pub agents_enabled: bool,
    pub vault_enabled: bool,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "deserialized template request fields"
)]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveTemplateRequest {
    pub name: String,
    #[serde(default)]
    pub server_id: Option<String>,
    #[serde(default)]
    pub encrypted: bool,
    pub exit_kind: String,
    #[serde(default)]
    pub saved_proxy_id: Option<String>,
    pub resources: ResourcesView,
    #[serde(default)]
    pub browser_enabled: bool,
    #[serde(default)]
    pub browser_os: Option<BrowserOs>,
    #[serde(default)]
    pub browser_match_device: bool,
    #[serde(default)]
    pub persona_enabled: bool,
    #[serde(default = "default_true")]
    pub agents_enabled: bool,
    #[serde(default)]
    pub vault_enabled: bool,
}

const fn default_true() -> bool {
    true
}

fn view(t: &ProfileTemplate) -> TemplateView {
    let (exit_kind, saved_proxy_id) = match &t.exit {
        TemplateExit::None => ("none", None),
        TemplateExit::System => ("system", None),
        TemplateExit::Tor => ("tor", None),
        TemplateExit::Saved { id } => ("saved", Some(id.to_string())),
    };
    TemplateView {
        id: t.id.to_string(),
        name: t.name.to_string(),
        server_id: t.location.server().map(ToString::to_string),
        encrypted: t.encrypted,
        exit_kind,
        saved_proxy_id,
        resources: t.resources.into(),
        browser_enabled: t.browser_enabled,
        browser_os: t.browser_os,
        browser_match_device: t.browser_match_device,
        persona_enabled: t.persona_enabled,
        agents_enabled: t.agents_enabled,
        vault_enabled: t.vault_enabled,
    }
}

fn template_id(id: &str) -> CommandResult<TemplateId> {
    TemplateId::try_from(id).map_err(|_| CommandError::new(Code::TemplateNotFound))
}

fn parse_exit(kind: &str, saved_proxy_id: Option<String>) -> CommandResult<TemplateExit> {
    match kind {
        "none" => Ok(TemplateExit::None),
        "system" => Ok(TemplateExit::System),
        "tor" => Ok(TemplateExit::Tor),
        "saved" => {
            let raw = saved_proxy_id.ok_or_else(|| CommandError::internal("missing savedProxyId"))?;
            let id = ProxyId::try_from(raw.as_str()).map_err(|_| CommandError::new(Code::ProxyNotFound))?;
            Ok(TemplateExit::Saved { id })
        }
        other => Err(CommandError::internal(format!(
            "unknown template exit kind: {other}"
        ))),
    }
}

/// Maps template use-case errors to UI codes (`error_codes.rs` forwards here).
pub fn command_error(e: &AppError) -> CommandError {
    match e {
        AppError::TemplateNotFound(_) | AppError::Template(TemplateError::Id) => {
            CommandError::new(Code::TemplateNotFound)
        }
        AppError::Template(TemplateError::DuplicateName(name)) => CommandError::new(Code::TemplateExists)
            .with("name", name)
            .on(Field::Name),
        AppError::Template(TemplateError::EmptyName) => CommandError::new(Code::TemplateValue)
            .with("why", "empty")
            .on(Field::Name),
        AppError::Template(TemplateError::NameTooLong { max }) => CommandError::new(Code::TemplateValue)
            .with("why", "tooLong")
            .with("max", max)
            .on(Field::Name),
        AppError::Template(TemplateError::ControlName) => CommandError::new(Code::TemplateValue)
            .with("why", "control")
            .on(Field::Name),
        AppError::Template(TemplateError::TooMany { max }) => CommandError::new(Code::TemplateValue)
            .with("why", "tooMany")
            .with("max", max),
        other => CommandError::failed(other),
    }
}

#[tauri::command]
pub async fn list_templates(app: AppHandle) -> CommandResult<Vec<TemplateView>> {
    off_main::run(app, |_, shared| {
        Ok(shared.core.templates().list()?.iter().map(view).collect())
    })
    .await
}

#[tauri::command]
pub async fn save_template(app: AppHandle, template: SaveTemplateRequest) -> CommandResult<TemplateView> {
    off_main::run(app, move |_, shared| {
        let location = match template.server_id {
            None => Location::Local,
            Some(id) => Location::Server(
                ServerId::try_from(id.as_str())
                    .map_err(|_| CommandError::internal(format!("not a server id: {id}")))?,
            ),
        };
        let exit = parse_exit(&template.exit_kind, template.saved_proxy_id)?;
        let saved = shared.core.templates().save(
            SaveTemplateInput {
                name: template.name,
                location,
                encrypted: template.encrypted,
                exit,
                resources: template.resources.into(),
                browser_enabled: template.browser_enabled,
                browser_os: template.browser_os,
                browser_match_device: template.browser_match_device,
                persona_enabled: template.persona_enabled,
                agents_enabled: template.agents_enabled,
                vault_enabled: template.vault_enabled,
            },
            &mut rng(),
        )?;
        Ok(view(&saved))
    })
    .await
}

#[tauri::command]
pub async fn delete_template(app: AppHandle, id: String) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        let tid = template_id(&id)?;
        shared.core.templates().delete(&tid)?;
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;

    #[test]
    fn template_errors_map_to_structured_codes() {
        let dup = command_error(&AppError::Template(TemplateError::DuplicateName("Work".into())));
        assert_eq!(
            (dup.kind, dup.code, dup.field),
            (ErrorKind::Exists, Code::TemplateExists, Some(Field::Name))
        );
        assert_eq!(dup.params.get("name").map(String::as_str), Some("Work"));

        let empty = command_error(&AppError::Template(TemplateError::EmptyName));
        assert_eq!(
            (empty.kind, empty.code, empty.field),
            (ErrorKind::Invalid, Code::TemplateValue, Some(Field::Name))
        );
        assert_eq!(empty.params.get("why").map(String::as_str), Some("empty"));

        let missing = command_error(&AppError::Template(TemplateError::Id));
        assert_eq!(
            (missing.kind, missing.code),
            (ErrorKind::NotFound, Code::TemplateNotFound)
        );
    }
}
