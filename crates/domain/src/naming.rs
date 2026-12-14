//! Default host and user names for a new profile, drawn from the shapes ordinary cloud
//! VMs have. One fixed pattern for every profile would tie profiles to each other and
//! to this tool. No shape embeds an address (AWS's `ip-10-1-2-3`): the name would
//! contradict the address the guest really has.

use rand::Rng;
use rand::seq::IndexedRandom;

use crate::names::{Hostname, UserName};

/// Words for short role names (`build-03`).
const ROLES: [&str; 10] = [
    "build", "dev", "work", "box", "node", "lab", "app", "test", "ci", "web",
];
/// Users of Debian cloud images (`admin` on AWS, `debian` on `OpenStack` and others) and
/// first names, as cloud consoles create users after the person.
const USERS: [&str; 16] = [
    "admin", "debian", "debian", "admin", "alex", "sam", "max", "chris", "kim", "jordan", "taylor", "robin",
    "lee", "nik", "dana", "eli",
];

fn hex(rng: &mut impl Rng, len: usize) -> String {
    (0..len)
        .map(|_| char::from(b"0123456789abcdef"[rng.random_range(0..16)]))
        .collect()
}

pub fn hostname(rng: &mut impl Rng) -> Hostname {
    let name = match rng.random_range(0..3) {
        0 => format!("debian-{}", hex(rng, 4)),
        1 => format!("vm-{}", hex(rng, 6)),
        _ => format!(
            "{}-{:02}",
            ROLES.choose(rng).copied().unwrap_or("dev"),
            rng.random_range(1..=20)
        ),
    };
    Hostname::try_from(name).unwrap_or_else(|_| unreachable!("every pattern is a valid host name"))
}

pub fn user(rng: &mut impl Rng) -> UserName {
    let name = USERS.choose(rng).copied().unwrap_or("debian");
    UserName::try_from(name).unwrap_or_else(|_| unreachable!("every listed user is valid"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;
    use std::collections::BTreeSet;

    #[test]
    fn names_vary_between_profiles() {
        let mut rng = StdRng::seed_from_u64(11);
        let hosts: BTreeSet<String> = (0..40).map(|_| hostname(&mut rng).as_str().to_owned()).collect();
        let users: BTreeSet<String> = (0..40).map(|_| user(&mut rng).as_str().to_owned()).collect();
        assert!(hosts.len() > 35, "{hosts:?}");
        assert!(users.len() > 5, "{users:?}");
        assert!(hosts.iter().all(|h| !h.starts_with("ip-")), "{hosts:?}");
    }
}
