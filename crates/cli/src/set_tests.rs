//! Unit tests for `anclav set` and `anclav clone`.

use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;

fn empty_args(id: String) -> SetArgs {
    SetArgs {
        id,
        hostname: None,
        user: None,
        cpu: None,
        midr: None,
        cores: None,
        memory: None,
        disk: None,
        timezone: None,
        locale: None,
        mac: None,
        machine_id: None,
        disk_serial: None,
        new_device: false,
        exit: ExitArgs::default(),
        exit_pin: None,
        persona: None,
        agents: None,
        vault: None,
        icon: None,
        color: None,
        notes: None,
        clear_notes: false,
        tags: None,
        clear_tags: false,
        presets: PresetArgs::default(),
    }
}

#[test]
fn set_exit_pin_persists_country_ip_and_off() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let p = ctx
        .profile_service()
        .create("PinBox", &mut StdRng::seed_from_u64(99))
        .unwrap();

    let mut args = empty_args(p.id.as_str().to_owned());
    args.exit = ExitArgs {
        exit: Some("system".into()),
        ..ExitArgs::default()
    };
    args.exit_pin = Some(ExitPinMode::Country);
    run(&ctx, args).unwrap();
    assert_eq!(
        ctx.profile_service().get(&p.id).unwrap().exit_pin,
        ExitPin::Country { expected: None }
    );

    let mut args = empty_args(p.id.as_str().to_owned());
    args.exit_pin = Some(ExitPinMode::Ip);
    run(&ctx, args).unwrap();
    assert_eq!(
        ctx.profile_service().get(&p.id).unwrap().exit_pin,
        ExitPin::Ip { expected: None }
    );

    let mut args = empty_args(p.id.as_str().to_owned());
    args.exit_pin = Some(ExitPinMode::Off);
    run(&ctx, args).unwrap();
    assert_eq!(ctx.profile_service().get(&p.id).unwrap().exit_pin, ExitPin::Off);
}

#[test]
fn set_persona_toggles_on_and_off() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let p = ctx
        .profile_service()
        .create("PersonaBox", &mut StdRng::seed_from_u64(101))
        .unwrap();
    assert!(!p.persona_enabled);

    let mut on = empty_args(p.id.as_str().to_owned());
    on.persona = Some(OnOff::On);
    run(&ctx, on).unwrap();
    assert!(ctx.profile_service().get(&p.id).unwrap().persona_enabled);

    let mut off = empty_args(p.id.as_str().to_owned());
    off.persona = Some(OnOff::Off);
    run(&ctx, off).unwrap();
    assert!(!ctx.profile_service().get(&p.id).unwrap().persona_enabled);
}

#[test]
fn set_agents_toggles_off_and_back_on() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let p = ctx
        .profile_service()
        .create("AgentsBox", &mut StdRng::seed_from_u64(102))
        .unwrap();
    assert!(p.agents_enabled);

    let mut off = empty_args(p.id.as_str().to_owned());
    off.agents = Some(OnOff::Off);
    run(&ctx, off).unwrap();
    assert!(!ctx.profile_service().get(&p.id).unwrap().agents_enabled);

    let mut on = empty_args(p.id.as_str().to_owned());
    on.agents = Some(OnOff::On);
    run(&ctx, on).unwrap();
    assert!(ctx.profile_service().get(&p.id).unwrap().agents_enabled);

    assert!(!ctx.profile_service().get(&p.id).unwrap().vault_enabled);
    let mut vault_on = empty_args(p.id.as_str().to_owned());
    vault_on.vault = Some(OnOff::On);
    run(&ctx, vault_on).unwrap();
    assert!(ctx.profile_service().get(&p.id).unwrap().vault_enabled);

    let mut vault_off = empty_args(p.id.as_str().to_owned());
    vault_off.vault = Some(OnOff::Off);
    run(&ctx, vault_off).unwrap();
    assert!(!ctx.profile_service().get(&p.id).unwrap().vault_enabled);
}

#[test]
fn set_icon_and_color_persists_independently_and_resets() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let p = ctx
        .profile_service()
        .create("StyleBox", &mut StdRng::seed_from_u64(103))
        .unwrap();

    let mut args = empty_args(p.id.as_str().to_owned());
    args.icon = Some(ProfileIcon::Terminal);
    run(&ctx, args).unwrap();
    let after_icon = ctx.profile_service().get(&p.id).unwrap();
    assert_eq!(
        (after_icon.icon, after_icon.color),
        (Some(ProfileIcon::Terminal), None)
    );

    let mut args = empty_args(p.id.as_str().to_owned());
    args.color = Some(ProfileColor::Copper);
    run(&ctx, args).unwrap();
    let after_color = ctx.profile_service().get(&p.id).unwrap();
    assert_eq!(
        (after_color.icon, after_color.color),
        (Some(ProfileIcon::Terminal), Some(ProfileColor::Copper))
    );

    let mut args = empty_args(p.id.as_str().to_owned());
    args.icon = Some(ProfileIcon::Box);
    args.color = Some(ProfileColor::Default);
    run(&ctx, args).unwrap();
    let reset = ctx.profile_service().get(&p.id).unwrap();
    assert_eq!((reset.icon, reset.color), (None, None));
}

#[test]
fn set_notes_and_tags_persists_independently_and_clears() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let p = ctx
        .profile_service()
        .create("MetaBox", &mut StdRng::seed_from_u64(104))
        .unwrap();

    let mut args = empty_args(p.id.as_str().to_owned());
    args.notes = Some("Staging runner".into());
    args.tags = Some("Work, rust, WORK".into());
    run(&ctx, args).unwrap();
    let saved = ctx.profile_service().get(&p.id).unwrap();
    assert_eq!(saved.notes.as_deref(), Some("Staging runner"));
    assert_eq!(saved.tags, vec!["work", "rust"]);

    // Updating only notes preserves tags.
    let mut only_clear_notes = empty_args(p.id.as_str().to_owned());
    only_clear_notes.clear_notes = true;
    run(&ctx, only_clear_notes).unwrap();
    let after_clear_notes = ctx.profile_service().get(&p.id).unwrap();
    assert_eq!(after_clear_notes.notes, None);
    assert_eq!(after_clear_notes.tags, vec!["work", "rust"]);

    // Clearing tags clears tags cleanly.
    let mut clear_tags = empty_args(p.id.as_str().to_owned());
    clear_tags.clear_tags = true;
    run(&ctx, clear_tags).unwrap();
    let after_clear_tags = ctx.profile_service().get(&p.id).unwrap();
    assert!(after_clear_tags.tags.is_empty());
}

#[test]
fn clone_profile_duplicates_local_profile_with_notes_tags_and_disk() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let src = ctx
        .profile_service()
        .create("Original", &mut StdRng::seed_from_u64(105))
        .unwrap();
    ctx.profile_service()
        .set_notes_and_tags(&src.id, Some("Keep me"), &["work".into()])
        .unwrap();
    let src_disk = ctx.layout.profile(&src.id).join("disk.raw");
    std::fs::write(&src_disk, b"fake-raw-disk").unwrap();

    let cloned = ctx.clone_profile(&src.id, None).unwrap();
    assert_eq!(cloned.name, "Original copy");
    assert_ne!(cloned.id, src.id);
    assert_ne!(cloned.device.mac, src.device.mac);
    assert_eq!(cloned.notes.as_deref(), Some("Keep me"));
    assert_eq!(cloned.tags, vec!["work"]);
    let dst_disk = ctx.layout.profile(&cloned.id).join("disk.raw");
    assert_eq!(std::fs::read(&dst_disk).unwrap(), b"fake-raw-disk");
}

#[test]
fn set_notes_tags_and_clone_parse() {
    use clap::Parser;

    assert!(matches!(
        crate::Cli::try_parse_from([
            "anclav", "set", "work", "--notes", "Staging env", "--tags", "work,rust"
        ])
        .unwrap()
        .cmd,
        crate::Cmd::Set(a) if a.id == "work"
            && a.notes.as_deref() == Some("Staging env")
            && a.tags.as_deref() == Some("work,rust")
            && !a.clear_notes
            && !a.clear_tags
    ));
    assert!(matches!(
        crate::Cli::try_parse_from(["anclav", "set", "work", "--clear-notes", "--clear-tags"])
            .unwrap()
            .cmd,
        crate::Cmd::Set(a) if a.id == "work" && a.clear_notes && a.clear_tags
    ));
    assert!(crate::Cli::try_parse_from(["anclav", "set", "work", "--notes", "x", "--clear-notes"]).is_err());
    assert!(crate::Cli::try_parse_from(["anclav", "set", "work", "--tags", "a", "--clear-tags"]).is_err());
    assert!(matches!(
        crate::Cli::try_parse_from(["anclav", "clone", "work"]).unwrap().cmd,
        crate::Cmd::Clone { id, name: None } if id == "work"
    ));
    assert!(matches!(
        crate::Cli::try_parse_from(["anclav", "clone", "work", "Work Staging"])
            .unwrap()
            .cmd,
        crate::Cmd::Clone { id, name: Some(n) } if id == "work" && n == "Work Staging"
    ));
}
