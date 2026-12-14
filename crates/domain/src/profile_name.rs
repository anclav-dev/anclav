//! A profile's name, as the person typed it (any language, emoji, spaces), and the
//! id made from it: plain ASCII, short and unique, since it names the profile's
//! folder, its machine and its ssh entry.

use rand::Rng;
use thiserror::Error;

use crate::profile::ProfileId;
use crate::spelling;

/// Characters a name may have: enough for a client and a project, short enough for
/// a row in the sidebar.
pub const PROFILE_NAME_MAX: usize = 64;
/// An id made from a name is at most this long, suffix included.
const ID_FROM_NAME_MAX: usize = 32;
/// Random hex digits of an id for a name with nothing to spell it in ASCII.
const RANDOM_ID_DIGITS: usize = 6;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProfileNameError {
    #[error("a profile needs a name")]
    Empty,
    #[error("a profile name is at most {max} characters")]
    TooLong { max: usize },
    #[error("a profile name cannot hold control characters")]
    Control,
}

/// The name as kept: trimmed, checked.
pub fn profile_name(typed: &str) -> Result<String, ProfileNameError> {
    let name = typed.trim();
    if name.is_empty() {
        return Err(ProfileNameError::Empty);
    }
    if name.chars().count() > PROFILE_NAME_MAX {
        return Err(ProfileNameError::TooLong {
            max: PROFILE_NAME_MAX,
        });
    }
    if name.chars().any(char::is_control) {
        return Err(ProfileNameError::Control);
    }
    Ok(name.to_owned())
}

impl ProfileId {
    /// An id for `name`: its words spelled in ASCII (`Клиент` → `klient`), lower
    /// case, joined by '-'; `-2`, `-3`… while `taken`; a short random one when
    /// nothing is left of the name (`🚀` alone, `../`).
    pub fn from_name(name: &str, taken: impl Fn(&ProfileId) -> bool, rng: &mut impl Rng) -> ProfileId {
        let base = spelling::dashed(&spelling::ascii(name).to_ascii_lowercase(), |c| {
            c.is_ascii_alphanumeric()
        });
        let base = if base.is_empty() { random_id(rng) } else { base };
        let id = spelling::first_free(&base, ID_FROM_NAME_MAX, |id| taken(&valid(id)));
        valid(&id)
    }
}

fn random_id(rng: &mut impl Rng) -> String {
    let digits: String = (0..RANDOM_ID_DIGITS)
        .map(|_| char::from(b"0123456789abcdef"[rng.random_range(0..16)]))
        .collect();
    format!("profile-{digits}")
}

fn valid(id: &str) -> ProfileId {
    ProfileId::try_from(id.to_owned())
        .unwrap_or_else(|_| unreachable!("a slug with a short suffix is a valid id"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    fn id(name: &str) -> String {
        ProfileId::from_name(name, |_| false, &mut StdRng::seed_from_u64(1))
            .as_str()
            .to_owned()
    }

    #[test]
    fn any_language_gives_a_readable_ascii_id() {
        assert_eq!(id("Client A / Work"), "client-a-work");
        assert_eq!(id("Клиент"), "klient");
        assert_eq!(id("проект 1"), "proekt-1");
        assert_eq!(id("../etc"), "etc");
        assert_eq!(id(&"x".repeat(50)).len(), ID_FROM_NAME_MAX);
    }

    #[test]
    fn a_name_without_letters_gets_a_short_random_id() {
        for name in ["---", "…", "  "] {
            let made = id(name);
            assert!(made.starts_with("profile-") && made.len() == 14, "{name}: {made}");
        }
    }

    #[test]
    fn a_taken_id_gets_the_next_number() {
        let taken = ["klient", "klient-2"];
        let made = ProfileId::from_name(
            "Клиент",
            |id| taken.contains(&id.as_str()),
            &mut StdRng::seed_from_u64(1),
        );
        assert_eq!(made.as_str(), "klient-3");
        let long = ProfileId::from_name(
            &"y".repeat(60),
            |id| id.as_str() == "y".repeat(32),
            &mut StdRng::seed_from_u64(1),
        );
        assert_eq!(long.as_str(), format!("{}-2", "y".repeat(30)));
    }

    #[test]
    fn names_are_kept_as_typed_within_bounds() {
        assert_eq!(profile_name("  Клиент 🚀 "), Ok("Клиент 🚀".to_owned()));
        assert_eq!(profile_name(" "), Err(ProfileNameError::Empty));
        assert_eq!(
            profile_name(&"я".repeat(PROFILE_NAME_MAX)).map(|n| n.chars().count()),
            Ok(64)
        );
        assert_eq!(
            profile_name(&"я".repeat(PROFILE_NAME_MAX + 1)),
            Err(ProfileNameError::TooLong {
                max: PROFILE_NAME_MAX
            })
        );
        assert_eq!(profile_name("a\nb"), Err(ProfileNameError::Control));
    }
}
