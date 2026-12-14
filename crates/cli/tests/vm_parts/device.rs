//! A profile's machine in a real VM (part of the `vm` test binary): it boots,
//! shows no value of this computer, and applies changes of its device.

use super::{Anclav, one_vm};

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn a_profile_machine_boots_hides_the_host_and_applies_device_changes() {
    let _one = one_vm();
    let e = Anclav::new("VM Test", "vm-test", &[]);

    let first = e.ok(&["start", "vm-test"]);
    assert!(first.contains("applied the device"), "{first}");
    assert!(e.ok(&["start", "vm-test"]).contains("already running"));

    let probe = e.ok(&["probe", "vm-test"]);
    assert!(probe.contains("No host value found"), "{probe}");
    assert!(probe.contains("Neoverse-N1"), "{probe}");

    e.ok(&["stop", "vm-test"]);
    e.ok(&[
        "set",
        "vm-test",
        "--hostname",
        "renamed-box",
        "--timezone",
        "Europe/Berlin",
        "--locale",
        "de_DE.UTF-8",
    ]);
    assert!(e.ok(&["start", "vm-test"]).contains("applied the device"));
    let inside = e.ok(&[
        "ssh",
        "vm-test",
        // ssh arrives through the relay on loopback, as from a local client.
        "hostname; cat /etc/timezone; . /etc/default/locale; echo $LANG; echo ${SSH_CLIENT%% *}",
    ]);
    assert_eq!(
        inside.split_whitespace().collect::<Vec<_>>(),
        ["renamed-box", "Europe/Berlin", "de_DE.UTF-8", "127.0.0.1"]
    );
    let key_of = || e.ok(&["ssh", "vm-test", "cat /etc/ssh/ssh_host_ed25519_key.pub"]);
    let old_key = key_of();

    // A language the guest does not have is refused before it is saved.
    e.ok(&["stop", "vm-test"]);
    let bad = e.run(&["set", "vm-test", "--locale", "xx_XX.UTF-8"]);
    let err = String::from_utf8_lossy(&bad.stderr);
    assert!(
        !bad.status.success() && err.contains("not a language setting the machine has"),
        "{err}"
    );

    // New ids make a new machine: new host keys, which ssh accepts as a new host.
    e.ok(&["set", "vm-test", "--locale", "en_US.UTF-8", "--new-device"]);
    assert!(e.ok(&["start", "vm-test"]).contains("applied the device"));
    assert_ne!(key_of(), old_key);

    e.ok(&["stop", "vm-test"]);
    assert!(e.ok(&["list"]).contains("stopped"));
    e.ok(&["rm", "vm-test"]);
    assert!(!e.ok(&["list"]).contains("vm-test"));
}
