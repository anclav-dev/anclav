//! A direct host stays a string. Older readers must reject a routed host,
//! otherwise ignoring an unfamiliar optional field would dial the target directly.
use serde::{Deserialize, Serialize, Serializer, ser::SerializeMap};

use super::{PublicSshExit, SshExit};

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum Host<T> {
    Direct(String),
    Via { target: String, jump: Box<T> },
}

impl<T> Host<T> {
    pub(super) fn parts(self) -> (String, Option<Box<T>>) {
        match self {
            Self::Direct(host) => (host, None),
            Self::Via { target, jump } => (target, Some(jump)),
        }
    }
}

#[derive(Serialize)]
struct Via<'a, T> {
    target: &'a str,
    jump: &'a T,
}

fn host<M: SerializeMap, T: Serialize>(map: &mut M, target: &str, jump: Option<&T>) -> Result<(), M::Error> {
    if let Some(jump) = jump {
        map.serialize_entry("host", &Via { target, jump })
    } else {
        map.serialize_entry("host", target)
    }
}

impl Serialize for SshExit {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        host(&mut map, &self.host, self.jump.as_deref())?;
        map.serialize_entry("port", &self.port)?;
        map.serialize_entry("user", &self.user)?;
        map.serialize_entry("host_key", &self.host_key)?;
        map.serialize_entry("names", &self.names)?;
        map.serialize_entry("private_key", &self.private_key)?;
        if let Some(pass) = &self.passphrase {
            map.serialize_entry("passphrase", pass)?;
        }
        if let Some(server) = &self.server {
            map.serialize_entry("server", server)?;
        }
        map.end()
    }
}

impl Serialize for PublicSshExit {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        host(&mut map, &self.host, self.jump.as_deref())?;
        map.serialize_entry("port", &self.port)?;
        map.serialize_entry("user", &self.user)?;
        map.serialize_entry("host_key", &self.host_key)?;
        map.serialize_entry("names", &self.names)?;
        map.serialize_entry("has_passphrase", &self.has_passphrase)?;
        if let Some(server) = &self.server {
            map.serialize_entry("server", server)?;
        }
        map.end()
    }
}
