#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use super::*;

#[test]
fn restart_flag_agrees_without_asking() {
    let mut shown = Vec::new();
    assert!(restart_agreed(true, false, &b""[..], &mut shown).unwrap());
    assert!(shown.is_empty());
}

#[test]
fn a_terminal_is_asked_and_only_yes_restarts() {
    for (typed, agreed) in [("y\n", true), ("Yes\n", true), ("n\n", false), ("\n", false)] {
        let mut shown = Vec::new();
        assert_eq!(
            restart_agreed(false, true, typed.as_bytes(), &mut shown).unwrap(),
            agreed,
            "{typed:?}"
        );
        assert_eq!(
            String::from_utf8(shown).unwrap(),
            "Restart the machine now? [y/N] "
        );
    }
    assert!(
        restart_agreed(false, true, &b""[..], Vec::new()).is_err(),
        "no answer changes nothing"
    );
}

#[test]
fn without_a_terminal_it_refuses_and_names_the_flag() {
    let err = restart_agreed(false, false, &b"y\n"[..], Vec::new()).unwrap_err();
    let said = err.to_string();
    assert!(
        said.contains("nothing was changed") && said.contains("--restart"),
        "{said}"
    );
}
