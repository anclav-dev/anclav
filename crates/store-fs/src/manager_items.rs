//! A profile's or a server's secrets as a password manager's item (ADR 0021): one
//! item each, titled like the Keychain's (`anclav.exit.<scope>.<vault id>`,
//! `anclav.server.<scope>.<server id>`: the kind of item and nothing of what it
//! opens), one hidden field per part of the secrets (its JSON value as the
//! field's text).

use anclav_domain::VaultId;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use zeroize::Zeroizing;

use crate::vault::KEYCHAIN_SERVICE;

/// A field: its label and its (secret) text.
pub type Field = (String, Zeroizing<String>);

/// The item's title: its kind (`service`), the data directory's scope and its id.
pub fn title(service: &str, scope: &str, id: &str) -> String {
    format!("{service}.{scope}.{id}")
}

/// The vault key a title of this scope names.
pub fn key_of(scope: &str, title: &str) -> Option<VaultId> {
    let rest = title.strip_prefix(KEYCHAIN_SERVICE)?.strip_prefix('.')?;
    let id = rest.strip_prefix(scope)?.strip_prefix('.')?;
    VaultId::try_from(id.to_owned()).ok()
}

/// What a search for this scope's items of a kind may look for.
pub fn scope_prefix(service: &str, scope: &str) -> String {
    format!("{service}.{scope}.")
}

pub fn to_fields(secrets: &impl Serialize) -> Result<Vec<Field>, serde_json::Error> {
    let Value::Object(parts) = serde_json::to_value(secrets)? else {
        return Ok(Vec::new());
    };
    Ok(parts
        .into_iter()
        .map(|(label, value)| (label, Zeroizing::new(value.to_string())))
        .collect())
}

/// The secrets from an item's fields; fields of other labels (the person's own
/// notes) are left out.
pub fn from_fields<'a, T: DeserializeOwned>(
    fields: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Option<T> {
    let mut parts = Map::new();
    for (label, text) in fields {
        if let Ok(value) = serde_json::from_str::<Value>(text) {
            parts.insert(label.to_owned(), value);
        }
    }
    serde_json::from_value(Value::Object(parts)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_domain::{Exit, ProfileSecrets};
    use rand::SeedableRng;

    #[test]
    fn secrets_go_to_fields_and_back_and_titles_name_their_scope() {
        let exit = "socks5://alice:s3cret@127.0.0.1:1080"
            .parse::<Exit>()
            .unwrap()
            .split()
            .1;
        let secrets = ProfileSecrets {
            exit,
            ..ProfileSecrets::default()
        };
        let fields = to_fields(&secrets).unwrap();
        let back: ProfileSecrets = from_fields(fields.iter().map(|(l, v)| (l.as_str(), v.as_str()))).unwrap();
        assert_eq!(back, secrets);
        let key = VaultId::generate(&mut rand::rngs::StdRng::seed_from_u64(1));
        let t = title(KEYCHAIN_SERVICE, "aaaa000011112222", key.as_str());
        assert_eq!(key_of("aaaa000011112222", &t), Some(key));
        assert_eq!(key_of("bbbb000011112222", &t), None);
    }
}
