//! A harness's several accounts in a bundle (ADR 0037): with the disk, which
//! holds their folders, always; without it, never.

use super::*;

#[test]
fn accounts_go_with_the_disk_and_never_without_it() {
    let mut p = sample_profile();
    let name = |s: &str| crate::SlotName::try_from(s.to_owned()).unwrap();
    let (set, _) = AccountSet::begin(name("A"), name("B")).unwrap();
    p.accounts.insert(Harness::Codex, set);
    p.forget_other_accounts = true;
    let portable = PortableProfile::from_profile(&p, p.exit.clone(), false, true);
    let json = serde_json::to_string(&portable.with_accounts(&p)).unwrap();
    let wire: PortableProfile = serde_json::from_str(&json).unwrap();
    let import = |portable: PortableProfile, disk: Option<u64>| {
        let id = ProfileId::try_from("copy").unwrap();
        let (profile, _) = portable
            .into_profile(None, id, "Copy".into(), None, sample_limits(), disk)
            .unwrap();
        profile
    };
    let with = import(wire.clone(), Some(1 << 30));
    assert_eq!(with.accounts, p.accounts);
    assert!(with.forget_other_accounts, "a copy's pending cleanup goes along");
    let without = import(wire, None);
    assert!(
        without.accounts.is_empty() && !without.forget_other_accounts,
        "no disk, no folders"
    );
}
