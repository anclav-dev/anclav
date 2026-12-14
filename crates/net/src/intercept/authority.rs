//! The machine's certificate authority for one boot (ADR 0025): made in memory as
//! the network starts, its certificate the only part that leaves (to the guest's
//! trust store), its key never written anywhere. It signs a leaf per watched name
//! on first use, and is constrained to those names, so it can vouch for nothing
//! else even to a client that would trust it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rcgen::{
    BasicConstraints, CertificateParams, CidrSubnet, DistinguishedName, DnType, GeneralSubtree, IsCa, Issuer,
    KeyPair, KeyUsagePurpose, NameConstraints,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::{CertifiedKey, SigningKey};
use zeroize::Zeroizing;

/// Generic on purpose: nothing in the guest may name what made it.
const SUBJECT: &str = "Local Root CA";
/// Valid from a day back (a guest clock a little behind) for the most a public
/// leaf may claim; a machine never runs that long on one boot.
const BACKDATE: Duration = Duration::from_secs(24 * 60 * 60);
const VALID: Duration = Duration::from_secs(398 * 24 * 60 * 60);

#[derive(Debug, thiserror::Error)]
#[error("the machine's authority: {0}")]
pub struct AuthorityError(String);

fn err(e: impl std::fmt::Display) -> AuthorityError {
    AuthorityError(e.to_string())
}

/// The authority, with the leaves it signed this boot.
pub struct Authority {
    pem: String,
    ca: CertificateDer<'static>,
    issuer: Issuer<'static, KeyPair>,
    /// One key for every leaf: what a leaf proves is the authority's signature.
    leaf_key: KeyPair,
    signer: Arc<dyn SigningKey>,
    names: Vec<String>,
    window: (time::OffsetDateTime, time::OffsetDateTime),
    leaves: Mutex<HashMap<String, Arc<CertifiedKey>>>,
}

impl std::fmt::Debug for Authority {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Authority")
            .field("names", &self.names)
            .finish_non_exhaustive()
    }
}

fn offset(t: SystemTime) -> Result<time::OffsetDateTime, AuthorityError> {
    let secs = t.duration_since(UNIX_EPOCH).map_err(err)?.as_secs();
    time::OffsetDateTime::from_unix_timestamp(i64::try_from(secs).map_err(err)?).map_err(err)
}

impl Authority {
    /// A new authority for `names` (and the names under them), valid from now.
    pub fn new(names: &[String], now: SystemTime) -> Result<Self, AuthorityError> {
        let window = (offset(now - BACKDATE)?, offset(now + VALID)?);
        let mut params = CertificateParams::default();
        let mut dn = DistinguishedName::new();
        dn.push(DnType::CommonName, SUBJECT);
        params.distinguished_name = dn;
        params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        params.name_constraints = Some(NameConstraints {
            permitted_subtrees: names.iter().map(|n| GeneralSubtree::DnsName(n.clone())).collect(),
            // No address at all: a name the constraints allow is the only way.
            excluded_subtrees: vec![
                GeneralSubtree::IpAddress(CidrSubnet::from_v4_prefix([0; 4], 0)),
                GeneralSubtree::IpAddress(CidrSubnet::from_v6_prefix([0; 16], 0)),
            ],
        });
        (params.not_before, params.not_after) = window;
        let ca_key = KeyPair::generate().map_err(err)?;
        let cert = params.self_signed(&ca_key).map_err(err)?;
        let leaf_key = KeyPair::generate().map_err(err)?;
        let der = Zeroizing::new(leaf_key.serialize_der());
        let signer =
            crate::locate::ecdsa_key(&PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(der.as_slice())))
                .map_err(err)?;
        Ok(Self {
            pem: cert.pem(),
            ca: cert.der().clone(),
            issuer: Issuer::new(params, ca_key),
            leaf_key,
            signer,
            names: names.to_vec(),
            window,
            leaves: Mutex::new(HashMap::new()),
        })
    }

    /// The certificate the guest trusts, as PEM.
    pub fn certificate_pem(&self) -> &str {
        &self.pem
    }

    /// The certificate, as DER (a test's client trusts it).
    pub fn certificate(&self) -> CertificateDer<'static> {
        self.ca.clone()
    }

    fn covers(&self, name: &str) -> bool {
        self.names
            .iter()
            .any(|n| name == n || name.strip_suffix(n.as_str()).is_some_and(|r| r.ends_with('.')))
    }

    /// The leaf for `name`, signed on first use; none for a name it may not vouch for.
    pub fn leaf(&self, name: &str) -> Option<Arc<CertifiedKey>> {
        let name = name.to_ascii_lowercase();
        if !self.covers(&name) {
            return None;
        }
        let mut leaves = self.leaves.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(l) = leaves.get(&name) {
            return Some(Arc::clone(l));
        }
        let mut params = CertificateParams::new(vec![name.clone()]).ok()?;
        params.distinguished_name = DistinguishedName::new();
        params.distinguished_name.push(DnType::CommonName, name.as_str());
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
        params.use_authority_key_identifier_extension = true;
        (params.not_before, params.not_after) = self.window;
        let cert = params.signed_by(&self.leaf_key, &self.issuer).ok()?;
        let key = Arc::new(CertifiedKey::new(
            vec![cert.der().clone(), self.ca.clone()],
            Arc::clone(&self.signer),
        ));
        leaves.insert(name, Arc::clone(&key));
        Some(key)
    }
}

/// Answers each guest hello with the leaf for the name it asks.
#[derive(Debug)]
pub struct Leaves(pub Arc<Authority>);

impl ResolvesServerCert for Leaves {
    fn resolve(&self, hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        self.0.leaf(hello.server_name()?)
    }
}
