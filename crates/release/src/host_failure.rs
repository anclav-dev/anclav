//! Why a request this computer makes for the app itself (an update check, a
//! download) failed, told apart the way the person can act on it: an office
//! network's proxy that blocks the address, security software that intercepts
//! secure connections with its own certificate, a computer whose proxy is set by
//! an automatic configuration (PAC, WPAD) the app does not run, and GitHub's own
//! rate limit, which only GitHub's `x-ratelimit-remaining: 0` tells.

use anclav_app::BrowserUpdateError;

use crate::proxy::resolve_host_proxy;

/// What to do when this computer sets its proxy by a PAC file or WPAD: the one way
/// an app started from Finder or the Dock gets a proxy without a Settings field
/// (`launchctl setenv` reaches every app the person opens afterwards). The page
/// shows the same words.
pub const AUTOMATIC_PROXY_ADVICE: &str = "This computer finds its proxy through an automatic configuration, \
     which anclav does not use. In Terminal, run: launchctl setenv ANCLAV_HOST_PROXY \
     http://<proxy>:<port> with the address of your proxy, then quit and reopen anclav.";

/// A failed request, as the person can act on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostFailure {
    /// The address answered 404.
    NotFound,
    /// GitHub's rate limit (429, or 403 with no requests left).
    RateLimited,
    /// Refused on the way (403 without GitHub's rate-limit word, 407, 451): a
    /// proxy or filter of the network.
    Blocked,
    TimedOut,
    Unreachable,
    /// The secure connection's certificate is not one the app trusts: something on
    /// the network or the computer intercepts it.
    UntrustedCertificate,
    /// Going straight out failed while this computer's proxy is set by an
    /// automatic configuration, which the app does not use.
    AutomaticProxy,
    Malformed,
}

impl HostFailure {
    /// The word the page shows for it (`appUpdate`, `browserUpdate` errors).
    pub const fn code(self) -> &'static str {
        match self {
            Self::NotFound => "notFound",
            Self::RateLimited => "rateLimited",
            Self::Blocked => "blockedByNetwork",
            Self::TimedOut => "timedOut",
            Self::Unreachable => "unreachable",
            Self::UntrustedCertificate => "untrustedCertificate",
            Self::AutomaticProxy => "automaticProxy",
            Self::Malformed => "malformed",
        }
    }

    /// The same in the log's English.
    pub const fn words(self) -> &'static str {
        match self {
            Self::NotFound => "nothing is published at this address",
            Self::RateLimited => "GitHub's rate limit is reached",
            Self::Blocked => "a proxy or filter of this network refused the request",
            Self::TimedOut => "the request timed out",
            Self::Unreachable => "the server could not be reached from this computer",
            Self::UntrustedCertificate => {
                "a proxy or security software on this network intercepts secure connections \
                 (its certificate is not trusted)"
            }
            Self::AutomaticProxy => AUTOMATIC_PROXY_ADVICE,
            Self::Malformed => "the answer is unreadable",
        }
    }
}

/// What a status (one not to use) means; `rate_left`: GitHub's
/// `x-ratelimit-remaining`, when it was sent.
pub(crate) fn of_status(status: u16, rate_left: Option<&str>) -> HostFailure {
    match status {
        404 => HostFailure::NotFound,
        429 => HostFailure::RateLimited,
        403 if rate_left.is_some_and(|left| left.trim() == "0") => HostFailure::RateLimited,
        403 | 407 | 451 => HostFailure::Blocked,
        _ => HostFailure::Unreachable,
    }
}

/// What a response that is neither a success nor a redirect means.
pub(crate) fn of_response<B>(resp: &ureq::http::Response<B>) -> HostFailure {
    let left = resp
        .headers()
        .get("x-ratelimit-remaining")
        .and_then(|v| v.to_str().ok());
    of_status(resp.status().as_u16(), left)
}

fn certificate(e: &rustls::Error) -> bool {
    matches!(
        e,
        rustls::Error::InvalidCertificate(_) | rustls::Error::NoCertificatesPresented
    )
}

/// What an error before any usable answer means. `https_only`: the request's
/// kind, to see whether a proxy was in use (the automatic configuration matters
/// only when none was).
pub(crate) fn of_error(err: &ureq::Error, https_only: bool) -> HostFailure {
    let failure = match err {
        ureq::Error::StatusCode(status) => of_status(*status, None),
        ureq::Error::Timeout(_) => HostFailure::TimedOut,
        ureq::Error::Rustls(e) if certificate(e) => HostFailure::UntrustedCertificate,
        ureq::Error::Io(io)
            if io
                .get_ref()
                .and_then(|e| e.downcast_ref::<rustls::Error>())
                .is_some_and(certificate) =>
        {
            HostFailure::UntrustedCertificate
        }
        ureq::Error::Io(io) if io.kind() == std::io::ErrorKind::TimedOut => HostFailure::TimedOut,
        ureq::Error::BadUri(_) | ureq::Error::TooManyRedirects => HostFailure::Malformed,
        _ => HostFailure::Unreachable,
    };
    if matches!(failure, HostFailure::Unreachable | HostFailure::TimedOut)
        && https_only
        && !matches!(resolve_host_proxy(None, true), Ok(Some(_)))
        && crate::system_proxy::automatic()
    {
        return HostFailure::AutomaticProxy;
    }
    failure
}

impl From<HostFailure> for BrowserUpdateError {
    fn from(f: HostFailure) -> Self {
        match f {
            HostFailure::NotFound => Self::NotFound,
            HostFailure::RateLimited => Self::RateLimited,
            HostFailure::Blocked => Self::Blocked,
            HostFailure::TimedOut => Self::TimedOut,
            HostFailure::Unreachable => Self::Unreachable,
            HostFailure::UntrustedCertificate => Self::UntrustedCertificate,
            HostFailure::AutomaticProxy => Self::AutomaticProxy,
            HostFailure::Malformed => Self::Malformed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_automatic_proxy_advice_is_one_text_everywhere() {
        assert_eq!(HostFailure::AutomaticProxy.words(), AUTOMATIC_PROXY_ADVICE);
        assert_eq!(
            crate::AppUpdateError::AutomaticProxy.to_string(),
            AUTOMATIC_PROXY_ADVICE
        );
        assert_eq!(
            BrowserUpdateError::AutomaticProxy.to_string(),
            AUTOMATIC_PROXY_ADVICE
        );
        assert!(AUTOMATIC_PROXY_ADVICE.contains("launchctl setenv ANCLAV_HOST_PROXY"));
    }

    #[test]
    fn githubs_rate_limit_is_told_from_a_networks_filter() {
        assert_eq!(of_status(403, Some("0")), HostFailure::RateLimited);
        assert_eq!(of_status(429, None), HostFailure::RateLimited);
        assert_eq!(of_status(403, None), HostFailure::Blocked);
        assert_eq!(of_status(403, Some("57")), HostFailure::Blocked);
        assert_eq!(of_status(407, None), HostFailure::Blocked);
        assert_eq!(of_status(404, None), HostFailure::NotFound);
        assert_eq!(of_status(502, None), HostFailure::Unreachable);
    }

    #[test]
    fn a_certificate_the_app_does_not_trust_is_named_as_interception() {
        let unknown = || rustls::Error::InvalidCertificate(rustls::CertificateError::UnknownIssuer);
        // As rustls reports it inside the handshake's I/O, and as ureq's own error.
        let io = ureq::Error::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, unknown()));
        assert_eq!(of_error(&io, false), HostFailure::UntrustedCertificate);
        assert_eq!(
            of_error(&ureq::Error::Rustls(unknown()), false),
            HostFailure::UntrustedCertificate
        );
        let refused = ureq::Error::Io(std::io::ErrorKind::ConnectionRefused.into());
        assert_eq!(of_error(&refused, false), HostFailure::Unreachable);
    }
}
