use anclav_app::SecretVault;
use anclav_domain::{ProfileSecrets, VaultId};
use rand::SeedableRng;

use super::*;

#[test]
fn a_move_refuses_secrets_written_while_its_prompts_waited() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let from = in_use(&ctx).unwrap();
    let listed = secrets_to_move(&ctx.profiles, &servers(&ctx), &ctx.proxies, &*from).unwrap();
    unchanged_since_listed(&ctx, &from, &listed, StoreKind::Bitwarden).unwrap();

    // Another process saved a secret while the password prompt waited, before
    // the move took its lock: what was listed is not what would move.
    let key = VaultId::generate(&mut rand::rngs::StdRng::seed_from_u64(5));
    let secrets = ProfileSecrets {
        exit: "socks5://alice:pw@127.0.0.1:1080"
            .parse::<anclav_domain::Exit>()
            .unwrap()
            .split()
            .1,
        ..ProfileSecrets::default()
    };
    SecretVault::set(&*ctx.vault, &key, &secrets).unwrap();
    let err = unchanged_since_listed(&ctx, &from, &listed, StoreKind::Bitwarden).unwrap_err();
    assert!(err.to_string().contains("nothing was moved"), "{err}");
}
