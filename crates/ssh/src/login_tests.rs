use super::*;
use anclav_app::{AdapterError, BootPlan, MachineReach};
use anclav_domain::{Device, Identity, Location, PublicExit, ServerId};
use rand::SeedableRng;
use std::time::Duration;

/// Stopped, or running as it booted.
struct Machines(Option<Identity>);
impl MachineRuntime for Machines {
    fn guest_protocol(&self) -> u32 {
        1
    }
    fn status(&self, _: &ProfileId) -> Result<RuntimeStatus> {
        Ok(match &self.0 {
            None => RuntimeStatus::Stopped {
                last: None,
                applied_revision: None,
                error: None,
                idle: false,
            },
            Some(booted) => RuntimeStatus::Running {
                phase: MachinePhase::Ready,
                applied_revision: Some(1),
                error: None,
                exit: None,
                identity: Some(booted.clone()),
                network: None,
                projects: vec![],
                browser: None,
                install: None,
                outdated: false,
                memory_given_back: 0,
                reach: MachineReach::Local,
                ports: vec![],
                idle: None,
            },
        })
    }
    fn booted_kernel(&self, _: &ProfileId) -> Result<Option<PathBuf>> {
        Ok(None)
    }
    fn set_idle(&self, _: &ProfileId, _: anclav_app::IdlePolicy) -> Result<bool> {
        Ok(false)
    }
    fn start(&self, _: &ProfileId, _: &BootPlan) -> Result<()> {
        Err("not in this test".into())
    }
    fn wait_settled(&self, _: &ProfileId, _: Duration) -> Result<RuntimeStatus> {
        Err("not in this test".into())
    }
    fn wait_stopped(&self, _: &ProfileId, _: Duration) -> Result<RuntimeStatus> {
        Err("not in this test".into())
    }
    fn stop(&self, _: &ProfileId, _: Duration) -> Result<()> {
        Err("not in this test".into())
    }
    fn ssh_socket(&self, id: &ProfileId) -> PathBuf {
        PathBuf::from(format!("/data dir/run/{id}/ssh.sock"))
    }
    fn set_projects(&self, _: &ProfileId, _: &[anclav_app::ProjectPlan]) -> Result<()> {
        Err("not in this test".into())
    }
    fn guest_version(&self, _: &ProfileId, _: &str, _: &str) -> Result<anclav_domain::GuestVersion> {
        Err("not in this test".into())
    }
    fn accept_file(&self, _: &ProfileId, _: &str, _: &str, _: &str) -> Result<()> {
        Err("not in this test".into())
    }
    fn install(
        &self,
        _: &ProfileId,
        _: &[anclav_domain::Install],
        _: &[anclav_domain::EnvVar],
    ) -> Result<u64> {
        Err("not in this test".into())
    }
    fn uninstall(
        &self,
        _: &ProfileId,
        _: &[anclav_domain::PlainName],
        _: &[anclav_domain::EnvVar],
    ) -> Result<()> {
        Err("not in this test".into())
    }
    fn set_session_secrets(&self, _: &ProfileId, _: &[anclav_domain::SecretVar]) -> Result<bool> {
        Err("not in this test".into())
    }
    fn set_endpoints(&self, _: &ProfileId, _: &[anclav_domain::Endpoint]) -> Result<bool> {
        Err("not in this test".into())
    }
    fn list_models(
        &self,
        _: &ProfileId,
        _: &anclav_domain::ModelsAsk,
    ) -> Result<Vec<anclav_domain::ModelId>> {
        Err("not in this test".into())
    }
    fn unsynced_projects(&self, _: &ProfileId) -> Result<Vec<String>> {
        Err("not in this test".into())
    }
    fn browser(&self, _: &ProfileId, _: &anclav_app::BrowserRequest) -> Result<()> {
        Err("not in this test".into())
    }
    fn browser_data(
        &self,
        _: &ProfileId,
        _: anclav_domain::DataAsk,
    ) -> Result<std::result::Result<anclav_domain::DataAnswer, anclav_domain::DataRefusal>> {
        Err("not in this test".into())
    }
    fn files(
        &self,
        _: &ProfileId,
        _: anclav_domain::FileAsk,
    ) -> Result<std::result::Result<anclav_domain::FileAnswer, anclav_domain::FileRefusal>> {
        Err("not in this test".into())
    }
    fn view_socket(&self, id: &ProfileId) -> PathBuf {
        PathBuf::from(format!("/data dir/run/{id}/view.sock"))
    }
    fn remove(&self, _: &ProfileId) -> Result<()> {
        Err("not in this test".into())
    }
}

struct Keys;
impl SshKeys for Keys {
    fn ensure(&self, _: &ProfileId) -> std::result::Result<String, AdapterError> {
        Ok(String::new())
    }
    fn private_key(&self, id: &ProfileId) -> PathBuf {
        PathBuf::from(format!("/data dir/profiles/{id}/id_ed25519"))
    }
    fn delete(&self, _: &ProfileId) -> std::result::Result<(), AdapterError> {
        Ok(())
    }
    fn forget_host_keys(&self, _: &ProfileId) -> std::result::Result<(), AdapterError> {
        Ok(())
    }
}

pub(crate) fn login() -> Login {
    login_to(&Machines(None))
}

fn login_to(machines: &Machines) -> Login {
    let profile = Profile {
        id: ProfileId::try_from("work").unwrap(),
        name: "Work".into(),
        device: Device::generate(&mut rand::rngs::StdRng::seed_from_u64(1)),
        resources: anclav_domain::Resources::default(),
        device_revision: 1,
        exit: PublicExit::None,
        entry: anclav_domain::EntryOverride::Inherit,
        exit_pin: anclav_domain::ExitPin::Off,
        projects: vec![],
        presets: anclav_domain::Presets::default(),
        browser: None,
        components: anclav_domain::Components::default(),
        vault_id: None,
        harnesses: std::collections::BTreeMap::new(),
        providers: std::collections::BTreeSet::new(),
        signs_in: std::collections::BTreeSet::new(),
        endpoints: Vec::new(),
        claude_code_endpoint: None,
        endpoint_keys: std::collections::BTreeSet::new(),
        variables: std::collections::BTreeSet::new(),
        location: Location::Local,
        runtime_mode: anclav_domain::ServerMode::MicroVm,
        encrypted: false,
        journal: anclav_domain::JournalSettings::default(),
        folder: None,
        icon: None,
        color: None,
        host_build_mode: anclav_domain::HostBuildMode::Off,
        persona_enabled: false,
        agents_enabled: true,
        vault_enabled: false,
        pinned_ports: vec![],
        ephemeral: false,
        ephemeral_expires_at: None,
        notes: None,
        tags: vec![],
        keep_awake: false,
    };
    let ssh = Ssh::new(PathBuf::from("/Apps/anclav.app/Contents/MacOS/anclav"), |id| {
        PathBuf::from(format!("/data dir/profiles/{id}/known_hosts"))
    });
    ssh.login(&profile, machines, &Keys).unwrap()
}

#[test]
fn a_running_machine_is_reached_as_it_booted() {
    let booted = Identity {
        hostname: "old-host".try_into().unwrap(),
        user: "olduser".try_into().unwrap(),
        machine_id: "0123456789abcdef0123456789abcdef".to_owned().try_into().unwrap(),
    };
    let args = login_to(&Machines(Some(booted))).args(&[]).unwrap();
    assert_eq!(args.last().unwrap(), "olduser@old-host");
    assert!(args.contains(&"HostKeyAlias=machine-0123456789abcdef0123456789abcdef".to_owned()));
    // Stopped: the profile's own, which the next start applies.
    assert_ne!(login().args(&[]).unwrap().last().unwrap(), "olduser@old-host");
}

#[test]
fn the_login_reads_no_host_config_and_proxies_through_the_socket() {
    let l = login();
    let args = l.args(&["true".into()]).unwrap();
    assert_eq!(&args[..2], ["-F", "/dev/null"]);
    assert!(args.contains(&"SendEnv=-*".to_owned()));
    let obscure = args.iter().position(|a| a == "ObscureKeystrokeTiming=no");
    let ignore = args
        .iter()
        .position(|a| a == "IgnoreUnknown=ObscureKeystrokeTiming");
    assert!(
        ignore.is_some() && ignore < obscure,
        "keys leave at once, and an older ssh skips the option: {args:?}"
    );
    assert!(args.contains(
        &"ProxyCommand=/Apps/anclav.app/Contents/MacOS/anclav proxy '/data dir/run/work/ssh.sock' --profile work"
            .to_owned()
    ));
    assert_eq!(args.last().unwrap(), "true");
    let line = l.shell_line().unwrap();
    assert!(
        line.starts_with("TERM=xterm-256color ssh -F /dev/null -o "),
        "{line}"
    );
    assert!(
        line.contains("'UserKnownHostsFile=\"/data dir/profiles/work/known_hosts\"'"),
        "{line}"
    );
}

#[test]
fn a_host_block_carries_the_same_options() {
    let block = login().host_block("anclav-work").unwrap();
    assert!(block.starts_with("Host anclav-work\n  HostName "), "{block}");
    assert!(block.contains("  IdentityFile \"/data dir/profiles/work/id_ed25519\"\n"));
    assert!(block.contains("  SendEnv -*\n"));
    assert!(block.contains("  ControlMaster auto\n"));
}

#[test]
fn paths_with_spaces_quotes_and_percent_survive_ssh() {
    let p = Path::new("/Users/a/Library/Application Support/Anclav/run/x%h/mux");
    assert_eq!(
        config_path(p).unwrap(),
        "\"/Users/a/Library/Application Support/Anclav/run/x%%h/mux\""
    );
    assert!(config_path(Path::new("/a\"b")).is_err());
    for bad in ["/a\nb", "/a\rb", "/a\tb", "/a\x1bb"] {
        assert!(config_path(Path::new(bad)).is_err(), "{bad:?}");
        assert!(shell_word(Path::new(bad)).is_err(), "{bad:?}");
    }
    assert_eq!(
        shell_word(Path::new("/opt/it's here/anclav")).unwrap(),
        "'/opt/it'\\''s here/anclav'"
    );
    assert_eq!(shell_quote("-o"), "-o");
    assert_eq!(shell_quote("a b"), "'a b'");
}

#[test]
fn a_long_data_directory_gives_up_the_shared_connection() {
    let long = format!("/{}/run/abc/ssh.sock", "d".repeat(90));
    assert_eq!(mux_options(Path::new(&long)).unwrap(), ["ControlMaster=no"]);
    let short = mux_options(Path::new("/h/run/abc/ssh.sock")).unwrap();
    assert_eq!(short[2], "ControlPath=\"/h/run/abc/mux\"");
}

#[test]
fn a_host_key_is_recorded_only_from_a_ready_machine() {
    let status = |phase| RuntimeStatus::Running {
        phase,
        applied_revision: None,
        error: None,
        exit: None,
        identity: None,
        network: None,
        projects: vec![],
        browser: None,
        install: None,
        outdated: false,
        memory_given_back: 0,
        reach: MachineReach::Local,
        ports: vec![],
        idle: None,
    };
    assert_eq!(host_key_checking(&status(MachinePhase::Ready)), "accept-new");
    for mid_boot in [
        MachinePhase::Booting,
        MachinePhase::Applied,
        MachinePhase::Stopping,
    ] {
        assert_eq!(host_key_checking(&status(mid_boot)), "yes");
    }
    let args = login().args(&[]).unwrap();
    assert!(args.contains(&"StrictHostKeyChecking=accept-new".to_owned()));
}

#[test]
fn local_and_server_proxy_commands_both_include_profile_flag() {
    let local_login = login();
    let local_args = local_login.args(&[]).unwrap();
    let expected_opt = "ProxyCommand=/Apps/anclav.app/Contents/MacOS/anclav proxy '/data dir/run/work/ssh.sock' --profile work";
    assert!(local_args.contains(&expected_opt.to_owned()), "{local_args:?}");
    let local_block = local_login.host_block("anclav-work").unwrap();
    assert!(
        local_block.contains(
            "  ProxyCommand /Apps/anclav.app/Contents/MacOS/anclav proxy '/data dir/run/work/ssh.sock' --profile work\n"
        ),
        "{local_block}"
    );

    let mut server_profile = Profile {
        id: ProfileId::try_from("work").unwrap(),
        name: "Work".into(),
        device: Device::generate(&mut rand::rngs::StdRng::seed_from_u64(2)),
        resources: anclav_domain::Resources::default(),
        device_revision: 1,
        exit: PublicExit::None,
        entry: anclav_domain::EntryOverride::Inherit,
        exit_pin: anclav_domain::ExitPin::Off,
        projects: vec![],
        presets: anclav_domain::Presets::default(),
        browser: None,
        components: anclav_domain::Components::default(),
        vault_id: None,
        harnesses: std::collections::BTreeMap::new(),
        providers: std::collections::BTreeSet::new(),
        signs_in: std::collections::BTreeSet::new(),
        endpoints: Vec::new(),
        claude_code_endpoint: None,
        endpoint_keys: std::collections::BTreeSet::new(),
        variables: std::collections::BTreeSet::new(),
        location: Location::Server(ServerId::try_from("0123456789abcdef").unwrap()),
        runtime_mode: anclav_domain::ServerMode::MicroVm,
        encrypted: false,
        journal: anclav_domain::JournalSettings::default(),
        folder: None,
        icon: None,
        color: None,
        host_build_mode: anclav_domain::HostBuildMode::Off,
        persona_enabled: false,
        agents_enabled: true,
        vault_enabled: false,
        pinned_ports: vec![],
        ephemeral: false,
        ephemeral_expires_at: None,
        notes: None,
        tags: vec![],
        keep_awake: false,
    };
    let ssh = Ssh::new(PathBuf::from("/Apps/anclav.app/Contents/MacOS/anclav"), |id| {
        PathBuf::from(format!("/data dir/profiles/{id}/known_hosts"))
    });
    let server_login = ssh.login(&server_profile, &Machines(None), &Keys).unwrap();
    let server_args = server_login.args(&[]).unwrap();
    assert!(server_args.contains(&expected_opt.to_owned()), "{server_args:?}");
    let block = server_login.host_block("anclav-work").unwrap();
    assert!(
        block.contains(
            "  ProxyCommand /Apps/anclav.app/Contents/MacOS/anclav proxy '/data dir/run/work/ssh.sock' --profile work\n"
        ),
        "{block}"
    );
    server_profile.location = Location::Local;
    let back_to_local = ssh.login(&server_profile, &Machines(None), &Keys).unwrap();
    assert!(
        back_to_local
            .host_block("anclav-work")
            .unwrap()
            .contains("--profile work\n")
    );
}
