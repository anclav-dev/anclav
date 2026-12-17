//! What «Auto» resolves to stays what it was for a persona's resolver: an
//! update that changes it must take a new [`PERSONA_RESOLVER`] and keep these.

use std::fmt::Write as _;
use std::net::{IpAddr, Ipv4Addr};

use rand::SeedableRng;
use rand::rngs::StdRng;
use sha2::{Digest, Sha256};

use super::*;
use crate::device::Device;
use crate::exit_address::ExitAddress;
use crate::resources::Resources;

/// Resolver 1's `CAMOU_CONFIG` and `user.js` for a Linux, a Windows and a
/// macOS persona, all «Auto», on one machine and exit (SHA-256).
const RESOLVER_1: [&str; 3] = [
    "2df5a30a35645e2e646e70b5f8a9586bc8c2ecb98615ac8724c22c8c1bb554a1",
    "e7ac6c8376529db9b60e6cf60e2cb18abda9406a07d1360ba8bced40b3a9a706",
    "598c21e2410611b8c77215eff10677c6338f00f66399e444bae9d46252b49197",
];

fn resolved(os: Setting<BrowserOs>) -> String {
    let device = Device::generate(&mut StdRng::seed_from_u64(1), "");
    let machine = Resources {
        cores: 6,
        memory_mib: 4096,
        disk_mib: 65536,
    };
    let exit = ExitAddress::Found {
        ip: IpAddr::V4(Ipv4Addr::new(198, 51, 100, 42)),
        country: Some("DE".into()),
        city: None,
        timezone: None,
        coords: None,
    };
    let persona = BrowserPersona::new((1920, 1080), 7)
        .unwrap()
        .changed(BrowserChange::Os(os))
        .unwrap();
    let r = persona.resolve(&device, &machine, Some(&exit));
    let sum = Sha256::digest(format!("{}\n{}", r.config_json(), r.user_js()));
    sum.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

#[test]
fn resolver_1_resolves_auto_as_it_always_did() {
    let got = [
        resolved(Setting::Auto),
        resolved(Setting::Custom(BrowserOs::Windows)),
        resolved(Setting::Custom(BrowserOs::MacOs)),
    ];
    assert_eq!(
        got,
        RESOLVER_1.map(str::to_owned),
        "what «Auto» resolves to changed: keep resolver 1's results for personas made with it \
         and give the change a new PERSONA_RESOLVER"
    );
}

#[test]
fn a_persona_keeps_its_resolver_and_a_new_fingerprint_takes_the_current_one() {
    let made = BrowserPersona::new((1920, 1080), 7).unwrap();
    assert_eq!(made.resolver(), PERSONA_RESOLVER);
    let json = serde_json::to_value(&made).unwrap();
    assert_eq!(json["resolver"], PERSONA_RESOLVER);

    let mut stored = json.clone();
    stored.as_object_mut().unwrap().remove("resolver");
    let before: BrowserPersona = serde_json::from_value(stored).unwrap();
    assert_eq!(
        before.resolver(),
        1,
        "stored before numbers: the results it has shown since"
    );

    let mut newer = json;
    newer["resolver"] = serde_json::json!(PERSONA_RESOLVER + 1);
    let refused = serde_json::from_value::<BrowserPersona>(newer.clone()).unwrap_err();
    assert!(refused.to_string().contains("newer anclav"), "{refused}");
    newer["resolver"] = serde_json::json!(0);
    assert!(serde_json::from_value::<BrowserPersona>(newer).is_err());

    let renewed = before.renewed_for(6, &mut StdRng::seed_from_u64(2));
    assert_eq!(renewed.resolver(), PERSONA_RESOLVER);
}
