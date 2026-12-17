//! A proxy exit set from the profile page goes through the shared proxy
//! library (the saved proxy with its key, or a new one).

use anclav_app::SaveProxyInput;
use anclav_domain::{Profile, ProfileId, Proxy, ProxyKind};
use rand::rng;

use crate::core::Core;
use crate::error::CommandResult;

/// Makes the proxy the profile's exit through the shared library: the saved
/// proxy with its key (taking this password and site names) or a new one.
/// Whether the profile can take it is checked before the library is written,
/// and a new entry the profile still does not take is removed again, so a
/// failed change leaves the library as it was.
pub(crate) fn set_library_exit(
    core: &Core,
    id: &ProfileId,
    kind: ProxyKind,
    p: &Proxy,
) -> CommandResult<Profile> {
    core.profile_service().can_take_saved_exit(id)?;
    let lib = core.proxy_library();
    let (saved, created) = lib.save_or_find(
        SaveProxyInput {
            name: None,
            kind,
            host: p.host().to_owned(),
            port: p.port(),
            user: p.auth().map(|c| c.user.clone()),
            password: p.auth().map(|c| c.password.clone()),
            names: p.names(),
            last_check: None,
        },
        &mut rng(),
    )?;
    match core
        .profile_service()
        .set_saved_exit(id, &saved.id, &core.proxies)
    {
        Ok(profile) => Ok(profile),
        Err(err) => {
            if created && let Err(undo) = lib.delete(&saved.id, false) {
                eprintln!("anclav: forget the proxy of a failed exit change: {undo}");
            }
            Err(err.into())
        }
    }
}
