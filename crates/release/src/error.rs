//! Why a release could not be had. Each case the page tells apart is its own
//! variant; the rest carry the words of what failed.

#[derive(Debug, thiserror::Error)]
pub enum ReleaseError {
    /// Nothing published at the address yet (no `latest`, or the release it
    /// names is not there).
    #[error("no guest image is published at {0}")]
    NotPublished(String),
    #[error("the published release is not signed by Anclav's key")]
    BadSignature,
    #[error("the published release is not the one this version of Anclav was built with")]
    NotPinned,
    #[error("the published release is malformed: {0}")]
    Malformed(String),
    /// Published for another version of the app (its agent speaks another
    /// guest protocol).
    #[error(
        "the published guest image is for another version of Anclav (protocol {published}, this one {wanted})"
    )]
    OtherVersion { published: u32, wanted: u32 },
    /// A file arrived with another size or checksum than signed; its partial
    /// copy is deleted, so the next try fetches it again.
    #[error("{0} arrived damaged (its size or checksum is not the signed one)")]
    Damaged(String),
    /// The volume has no room for what is left to fetch and unpack (bytes).
    #[error("not enough free disk space for the guest image: {} MB needed, {} MB free", .need / 1_000_000, .free / 1_000_000)]
    NoSpace { need: u64, free: u64 },
    #[error("the download was cancelled")]
    Cancelled,
    #[error("{0}")]
    Network(String),
    /// A request failed in a way the person can act on (a filter, an
    /// intercepting proxy, an automatic proxy configuration).
    #[error("{}", .0.words())]
    Host(crate::HostFailure),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl From<ureq::Error> for ReleaseError {
    fn from(e: ureq::Error) -> Self {
        match crate::host_failure::of_error(&e, true) {
            f @ (crate::HostFailure::Blocked
            | crate::HostFailure::UntrustedCertificate
            | crate::HostFailure::AutomaticProxy) => Self::Host(f),
            _ => match e {
                ureq::Error::Io(io) => Self::Io(io),
                other => Self::Network(other.to_string()),
            },
        }
    }
}
