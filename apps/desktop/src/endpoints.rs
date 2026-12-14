//! The person's own model endpoints and secret variables of a profile (ADR 0016),
//! on the «Providers» section: the same use cases as `anclav provider endpoint`
//! and `anclav provider var`. A key or a value comes in a command's argument from
//! the page's field and goes straight to the Keychain.

use anclav_app::EndpointsView;
use anclav_domain::{
    ApiKey, BlockedBy, Endpoint, EndpointHeader, EndpointName, EndpointUrl, Harness, ModelId, ProfileId,
    SecretName, SecretValue,
};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::Shared;
use crate::error::CommandResult;
use crate::harnesses::{HarnessesView, view};
use crate::off_main;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EndpointHeaderRow {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EndpointRow {
    pub name: String,
    pub kind: &'static str,
    pub url: String,
    pub models: Vec<String>,
    pub headers: Vec<EndpointHeaderRow>,
    pub has_key: bool,
    /// The one address and port of this computer or its network it opens.
    pub opens: Option<String>,
    /// What refuses its host: a preset's harness, or `list`.
    pub blocked: Option<&'static str>,
}

pub fn rows(v: EndpointsView) -> (Vec<EndpointRow>, Option<String>) {
    let rows = v
        .endpoints
        .into_iter()
        .map(|e| EndpointRow {
            opens: e.endpoint.local_route().map(|r| r.to.to_string()),
            blocked: e.blocked.map(|b| match b {
                BlockedBy::Preset { harness, .. } => harness.id(),
                BlockedBy::Default | BlockedBy::List => "list",
            }),
            has_key: e.has_key,
            name: e.endpoint.name.to_string(),
            kind: e.endpoint.kind.id(),
            url: e.endpoint.url.as_str().to_owned(),
            models: e.endpoint.models.into_iter().map(String::from).collect(),
            headers: e
                .endpoint
                .headers
                .into_iter()
                .map(|h| EndpointHeaderRow {
                    name: h.name,
                    value: h.value,
                })
                .collect(),
        })
        .collect();
    (rows, v.claude_code.map(|n| n.to_string()))
}

fn endpoint(
    name: String,
    kind: &str,
    url: String,
    models: Vec<String>,
    headers: Vec<EndpointHeaderRow>,
) -> CommandResult<Endpoint> {
    let models = models
        .into_iter()
        .map(ModelId::try_from)
        .collect::<Result<_, _>>()
        .map_err(anclav_app::AppError::from)?;
    let headers = headers
        .into_iter()
        .map(|h| EndpointHeader::new(&h.name, &h.value))
        .collect::<Result<Vec<_>, _>>()
        .map_err(anclav_app::AppError::from)?;
    let made = (|| {
        Endpoint::new(
            EndpointName::try_from(name)?,
            kind.parse()?,
            EndpointUrl::try_from(url)?,
            models,
        )?
        .with_headers(headers)
    })();
    Ok(made.map_err(anclav_app::AppError::from)?)
}

fn name(s: String) -> CommandResult<EndpointName> {
    Ok(EndpointName::try_from(s).map_err(anclav_app::AppError::from)?)
}

fn key(k: Option<String>) -> CommandResult<Option<ApiKey>> {
    Ok(k.map(|k| ApiKey::try_from(k.trim().to_owned()))
        .transpose()
        .map_err(anclav_app::AppError::from)?)
}

fn change(
    app: AppHandle,
    id: String,
    work: impl FnOnce(&Shared, &ProfileId) -> CommandResult<()> + Send + 'static,
) -> impl Future<Output = CommandResult<HarnessesView>> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        work(shared, &profile.id)?;
        view(shared, &profile.id)
    })
}

#[tauri::command]
#[allow(
    clippy::too_many_arguments,
    reason = "a Tauri command takes the page's fields"
)]
pub async fn add_endpoint(
    app: AppHandle,
    id: String,
    name: String,
    kind: String,
    url: String,
    models: Vec<String>,
    key: Option<String>,
    headers: Option<Vec<EndpointHeaderRow>>,
) -> CommandResult<HarnessesView> {
    change(app, id, move |shared, id| {
        let e = endpoint(name, &kind, url, models, headers.unwrap_or_default())?;
        shared.core.endpoints().add(id, e, self::key(key)?)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn remove_endpoint(app: AppHandle, id: String, name: String) -> CommandResult<HarnessesView> {
    change(app, id, move |shared, id| {
        shared.core.endpoints().remove(id, &self::name(name)?)?;
        Ok(())
    })
    .await
}

/// Keeps the endpoint's key (`key` given) or forgets it (`None`).
#[tauri::command]
pub async fn set_endpoint_key(
    app: AppHandle,
    id: String,
    name: String,
    key: Option<String>,
) -> CommandResult<HarnessesView> {
    change(app, id, move |shared, id| {
        shared
            .core
            .endpoints()
            .set_key(id, &self::name(name)?, self::key(key)?)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn set_endpoint_models(
    app: AppHandle,
    id: String,
    name: String,
    models: Vec<String>,
) -> CommandResult<HarnessesView> {
    change(app, id, move |shared, id| {
        let models: Vec<ModelId> = models
            .into_iter()
            .map(ModelId::try_from)
            .collect::<Result<_, _>>()
            .map_err(anclav_app::AppError::from)?;
        shared
            .core
            .endpoints()
            .set_models(id, &self::name(name)?, &models)?;
        Ok(())
    })
    .await
}

/// What an endpoint offers, asked by the machine (started first, as «Browser»
/// does): a kept one by its name (`kept`), or the dialog's fields with its key.
#[tauri::command]
#[allow(
    clippy::too_many_arguments,
    reason = "a Tauri command takes the page's fields"
)]
pub async fn fetch_models(
    app: AppHandle,
    id: String,
    name: String,
    kind: String,
    url: String,
    key: Option<String>,
    headers: Option<Vec<EndpointHeaderRow>>,
    kept: bool,
) -> CommandResult<Vec<String>> {
    off_main::run(app, move |app, shared| {
        let profile = shared.core.profile(&id)?;
        crate::machines::ensure_running(app, shared, &id)?;
        let svc = shared.core.endpoints();
        let ids = if kept {
            svc.fetch_kept(&profile.id, &self::name(name)?)?
        } else {
            svc.fetch(
                &profile.id,
                endpoint(name, &kind, url, Vec::new(), headers.unwrap_or_default())?,
                self::key(key)?,
            )?
        };
        Ok(ids.into_iter().map(String::from).collect())
    })
    .await
}

/// What Claude Code uses: Anthropic (`None`) or an endpoint. An installed one is
/// relinked, so a stopped machine is started first.
#[tauri::command]
pub async fn set_claude_code_endpoint(
    app: AppHandle,
    id: String,
    name: Option<String>,
) -> CommandResult<HarnessesView> {
    off_main::run(app, move |app, shared| {
        let profile = shared.core.profile(&id)?;
        if profile.harnesses.contains_key(&Harness::ClaudeCode) {
            crate::machines::ensure_running(app, shared, &id)?;
        }
        let via = name.map(self::name).transpose()?;
        shared
            .core
            .harnesses()
            .set_claude_code_endpoint(&profile.id, via)?;
        view(shared, &profile.id)
    })
    .await
}

/// Keeps the person's own variable (`value` given) or forgets it.
#[tauri::command]
pub async fn set_variable(
    app: AppHandle,
    id: String,
    name: String,
    value: Option<String>,
) -> CommandResult<HarnessesView> {
    change(app, id, move |shared, id| {
        let name = SecretName::try_from(name).map_err(anclav_app::AppError::from)?;
        let svc = shared.core.providers();
        match value {
            Some(v) => {
                let value = SecretValue::try_from(v.trim().to_owned()).map_err(anclav_app::AppError::from)?;
                svc.set_variable(id, name, value)?
            }
            None => svc.remove_variable(id, &name)?,
        };
        Ok(())
    })
    .await
}
