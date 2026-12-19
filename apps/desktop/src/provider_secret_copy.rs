//! Secure ephemeral clipboard copy for saved provider keys, secret variables,
//! and custom endpoint keys (`vault.enc` -> OS clipboard with 30s auto-clear;
//! raw secrets never cross the IPC boundary into the `WebView`).

use anclav_app::{AppError, SecretVault};
use anclav_domain::{EndpointName, ProfileSecrets, Provider, SecretName};
use serde::Deserialize;
use tauri::AppHandle;
use zeroize::Zeroizing;

use crate::clipboard::{self, SECRET_CLIPBOARD_TTL};
use crate::error::{CommandError, CommandResult};
use crate::off_main;
use crate::views;

/// Which saved provider secret to copy to the OS clipboard.
#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProviderSecretTarget {
    Provider { provider: String },
    Variable { name: String },
    Endpoint { name: String },
}

enum ParsedTarget {
    Provider(Provider),
    Variable(SecretName),
    Endpoint(EndpointName),
}

fn parse_target(target: ProviderSecretTarget) -> CommandResult<ParsedTarget> {
    match target {
        ProviderSecretTarget::Provider { provider } => Ok(ParsedTarget::Provider(provider.parse()?)),
        ProviderSecretTarget::Variable { name } => Ok(ParsedTarget::Variable(
            SecretName::try_from(name).map_err(AppError::from)?,
        )),
        ProviderSecretTarget::Endpoint { name } => Ok(ParsedTarget::Endpoint(
            EndpointName::try_from(name).map_err(AppError::from)?,
        )),
    }
}

fn take_secret(secrets: &mut ProfileSecrets, target: &ParsedTarget) -> Option<String> {
    let secret = match target {
        ParsedTarget::Provider(provider) => secrets.providers.remove(provider).map(String::from),
        ParsedTarget::Variable(name) => secrets.variables.remove(name).map(String::from),
        ParsedTarget::Endpoint(name) => secrets.endpoints.remove(name).map(String::from),
    };
    secret.filter(|s| !s.is_empty())
}

/// Copies a saved provider key, secret variable, or custom endpoint key onto
/// the OS clipboard (ephemeral + concealed on macOS) without exposing it to the `WebView`.
#[tauri::command]
pub async fn copy_provider_secret(
    app: AppHandle,
    id: String,
    target: ProviderSecretTarget,
) -> CommandResult<()> {
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let pid = views::profile_id(&id)?;
        let parsed = parse_target(target)?;
        let profile = shared.core.profile_service().get(&pid)?;
        let vault_id = profile
            .vault_id
            .as_ref()
            .ok_or_else(|| CommandError::internal("no saved key found"))?;
        let mut secrets = SecretVault::get(shared.core.vault.as_ref(), vault_id)?;
        let secret =
            take_secret(&mut secrets, &parsed).ok_or_else(|| CommandError::internal("no saved key found"))?;
        clipboard::write_ephemeral(app, Zeroizing::new(secret), SECRET_CLIPBOARD_TTL)
    })
    .await
}

#[cfg(test)]
mod tests {
    use anclav_domain::{ApiKey, SecretValue};

    use super::*;

    #[test]
    fn deserializes_all_target_variants() {
        let cases = [
            (
                r#"{"kind":"provider","provider":"anthropic"}"#,
                ProviderSecretTarget::Provider {
                    provider: "anthropic".to_owned(),
                },
            ),
            (
                r#"{"kind":"variable","name":"NEARAI_API_KEY"}"#,
                ProviderSecretTarget::Variable {
                    name: "NEARAI_API_KEY".to_owned(),
                },
            ),
            (
                r#"{"kind":"endpoint","name":"deepseek"}"#,
                ProviderSecretTarget::Endpoint {
                    name: "deepseek".to_owned(),
                },
            ),
        ];
        for (raw, expected) in cases {
            let parsed: ProviderSecretTarget = serde_json::from_str(raw).expect("valid target");
            assert_eq!(parsed, expected);
        }
        assert!(serde_json::from_str::<ProviderSecretTarget>(r#"{"kind":"other"}"#).is_err());
    }

    #[test]
    fn extracts_provider_variable_and_endpoint_secrets() {
        let mut secrets = ProfileSecrets::default();
        secrets.providers.insert(
            Provider::Anthropic,
            ApiKey::try_from("sk-ant-test-12345".to_owned()).expect("api key"),
        );
        secrets.variables.insert(
            SecretName::try_from("NEARAI_API_KEY".to_owned()).expect("var name"),
            SecretValue::try_from("near-secret-value".to_owned()).expect("var val"),
        );
        secrets.endpoints.insert(
            EndpointName::try_from("deepseek".to_owned()).expect("endpoint name"),
            ApiKey::try_from("sk-deep-12345678".to_owned()).expect("endpoint key"),
        );

        let checks = [
            (
                r#"{"kind":"provider","provider":"anthropic"}"#,
                "sk-ant-test-12345",
            ),
            (
                r#"{"kind":"variable","name":"NEARAI_API_KEY"}"#,
                "near-secret-value",
            ),
            (r#"{"kind":"endpoint","name":"deepseek"}"#, "sk-deep-12345678"),
        ];
        for (raw, expected) in checks {
            let target = parse_target(serde_json::from_str(raw).expect("json")).expect("parse");
            assert_eq!(take_secret(&mut secrets, &target).as_deref(), Some(expected));
            assert_eq!(take_secret(&mut secrets, &target), None);
        }
    }
}
