//! Pure validation and secret helpers for [`crate::proxies::ProxyLibraryService`].

use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_domain::{
    Credentials, ExitError, Proxy, ProxyCheck, ProxyId, ProxyNames, ProxySecrets, check_proxy_name,
};
use rand::Rng;

use crate::error::{AppError, StepExt};
use crate::ports::ProxyVault;

pub(crate) fn missing_secret_check() -> ProxyCheck {
    failed_check("proxyWantsLogin")
}

/// A check that could not be made, with the network's reason code.
pub(crate) fn failed_check(why: &str) -> ProxyCheck {
    ProxyCheck {
        ip: None,
        country: None,
        rtt_ms: 0,
        ok: false,
        why: Some(why.to_owned()),
        checked_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    }
}

pub(crate) fn clean_opt(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

pub(crate) fn clean_name(v: Option<String>) -> Result<Option<String>, AppError> {
    clean_opt(v)
        .map(|s| check_proxy_name(&s))
        .transpose()
        .map_err(Into::into)
}

pub(crate) fn resolve_password(
    id: &ProxyId,
    new_user: Option<&str>,
    old_user: Option<&str>,
    given: Option<String>,
    vault: &impl ProxyVault,
) -> Result<Option<String>, AppError> {
    match (new_user, given) {
        (None, _) => Ok(None),
        (Some(_), Some(pw)) => Ok(Some(pw)),
        (Some(u), None) if old_user == Some(u) => ProxyVault::get(vault, id)
            .step("read the proxy's password")?
            .password
            .ok_or_else(|| AppError::ProxyExit {
                id: id.clone(),
                source: ExitError::PasswordMissing,
            })
            .map(Some),
        (Some(_), None) => Err(AppError::ProxyExit {
            id: id.clone(),
            source: ExitError::PasswordMissing,
        }),
    }
}

pub(crate) fn validate_proxy(
    host: &str,
    port: u16,
    user: Option<&str>,
    password: Option<&str>,
    names: ProxyNames,
) -> Result<(), AppError> {
    let auth = match (user, password) {
        (None, _) => None,
        (Some(u), Some(p)) => Some(Credentials {
            user: u.to_owned(),
            password: p.to_owned(),
        }),
        (Some(_), None) => return Err(AppError::InvalidProxy(ExitError::PasswordMissing)),
    };
    Proxy::new(host, port, auth)
        .map(|p| p.with_names(names))
        .map(|_| ())
        .map_err(AppError::InvalidProxy)
}

pub(crate) fn write_secret(
    vault: &impl ProxyVault,
    id: &ProxyId,
    password: Option<String>,
) -> Result<(), AppError> {
    ProxyVault::set(vault, id, &ProxySecrets { password }).step("keep the proxy's password")
}

pub(crate) fn fresh_id(taken: &HashSet<ProxyId>, rng: &mut impl Rng) -> ProxyId {
    loop {
        let id = ProxyId::generate(rng);
        if !taken.contains(&id) {
            return id;
        }
    }
}
