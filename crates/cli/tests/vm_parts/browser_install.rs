//! The browser as an optional part of a profile (part of the `vm` test binary,
//! ADR 0018): a new profile's machine boots without its layer and says so when
//! the browser is asked for; installed while it runs, it comes with a restart
//! and opens. Needs build/image with the browser layer.

use super::{Anclav, one_vm};

const ID: &str = "install-test";
const DISKS: &str = "ls /sys/block | grep -c '^vd'";

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn a_profile_gets_the_browser_once_installed_and_restarted() {
    let _one = one_vm();
    let e = Anclav::new("Install Test", ID, &[]);
    e.ok(&["start", ID]);
    assert_eq!(
        e.ok(&["ssh", ID, DISKS]).trim(),
        "2",
        "its own disk and the system layer"
    );
    let refused = e.run(&["browser", ID, "--check"]);
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(
        !refused.status.success() && said.contains("not installed"),
        "{said}"
    );

    let told = e.ok(&["browser-set", ID, "--enable"]);
    assert!(told.contains("restart it"), "{told}");
    let waits = e.run(&["browser", ID, "--check"]);
    let said = String::from_utf8_lossy(&waits.stderr);
    assert!(
        !waits.status.success() && said.contains("started without the browser"),
        "{said}"
    );

    e.ok(&["stop", ID]);
    e.ok(&["start", ID]);
    assert_eq!(
        e.ok(&["ssh", ID, DISKS]).trim(),
        "3",
        "the browser's layer as well"
    );
    let started = e.ok(&["browser", ID, "--check"]);
    assert!(started.contains("browser running"), "{started}");
    e.ok(&["browser", ID, "--close"]);
    e.ok(&["stop", ID]);
}
