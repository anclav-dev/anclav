#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use super::*;

#[test]
fn host_tools_dir_is_appended_last_when_present_and_omitted_when_absent() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let local_bin = home.join(".local/bin");
    let host_tools = tmp.path().join("host-tools/bin");
    fs::create_dir_all(&local_bin).unwrap();
    let base = OsStr::new("/usr/bin:/bin");

    let without = augmented_path_with(Some(&home), Some(base), Some(&host_tools)).unwrap();
    assert_eq!(
        std::env::split_paths(&without).collect::<Vec<_>>(),
        vec![
            local_bin.clone(),
            PathBuf::from("/usr/bin"),
            PathBuf::from("/bin")
        ]
    );
    assert!(augmented_path_with(None, Some(base), Some(&host_tools)).is_none());

    fs::create_dir_all(&host_tools).unwrap();
    let with = augmented_path_with(Some(&home), Some(base), Some(&host_tools)).unwrap();
    assert_eq!(
        std::env::split_paths(&with).collect::<Vec<_>>(),
        vec![
            local_bin,
            PathBuf::from("/usr/bin"),
            PathBuf::from("/bin"),
            host_tools.clone()
        ]
    );

    let already = std::env::join_paths([Path::new("/usr/bin"), host_tools.as_path()]).unwrap();
    assert!(augmented_path_with(None, Some(&already), Some(&host_tools)).is_none());
}

#[test]
fn force_command_interactive_login_execs_login_bash_with_env() {
    let plan = plan_shell_exec(Some(OsStr::new(SHELL)), &[], None, &[]);
    assert_eq!(
        plan,
        ShellPlan {
            program: PathBuf::from(BASH),
            arg0: Some(OsString::from("-bash")),
            args: Vec::new(),
        }
    );
    let cmd = command_for_plan(
        &plan,
        true,
        Some(OsStr::new("xterm-ghostty")),
        Some(OsStr::new("/home/u/.local/bin:/usr/bin")),
        vec![("API_KEY".into(), "secret".into())],
    );
    assert_eq!(cmd.get_program(), OsStr::new(BASH));
    assert!(cmd.get_args().next().is_none());
    let envs: Vec<(&OsStr, Option<&OsStr>)> = cmd.get_envs().collect();
    assert!(envs.contains(&(OsStr::new("SHELL"), Some(OsStr::new(BASH)))));
    assert!(envs.contains(&(OsStr::new("TERM"), Some(OsStr::new(GUEST_TERM)))));
    assert!(envs.contains(&(
        OsStr::new("PATH"),
        Some(OsStr::new("/home/u/.local/bin:/usr/bin"))
    )));
    assert!(envs.contains(&(OsStr::new("API_KEY"), Some(OsStr::new("secret")))));
    assert!(envs.contains(&(OsStr::new("SSH_ORIGINAL_COMMAND"), None)));
    assert!(envs.contains(&(OsStr::new("SHLVL"), None)));
}

#[test]
fn force_command_empty_original_command_runs_non_interactive_bash_dash_c() {
    let plan = plan_shell_exec(Some(OsStr::new(SHELL)), &[], Some(OsStr::new("")), &[]);
    assert_eq!(
        plan,
        ShellPlan {
            program: PathBuf::from(BASH),
            arg0: Some(OsString::from("bash")),
            args: vec![OsString::from("-c"), OsString::from("")],
        }
    );
}

#[test]
fn force_command_non_interactive_execs_bash_dash_c() {
    let plan = plan_shell_exec(
        Some(OsStr::new(SHELL)),
        &[],
        Some(OsStr::new("echo hi && uname -s")),
        &[],
    );
    assert_eq!(
        plan,
        ShellPlan {
            program: PathBuf::from(BASH),
            arg0: Some(OsString::from("bash")),
            args: vec![OsString::from("-c"), OsString::from("echo hi && uname -s")],
        }
    );
    let cmd = command_for_plan(
        &plan,
        false,
        None,
        None,
        vec![("OPENAI_API_KEY".into(), "sk-test".into())],
    );
    assert_eq!(cmd.get_program(), OsStr::new(BASH));
    let args: Vec<&OsStr> = cmd.get_args().collect();
    assert_eq!(args, vec![OsStr::new("-c"), OsStr::new("echo hi && uname -s")]);
    let envs: Vec<(&OsStr, Option<&OsStr>)> = cmd.get_envs().collect();
    assert!(envs.contains(&(OsStr::new("SHELL"), Some(OsStr::new(BASH)))));
    assert!(envs.contains(&(OsStr::new("OPENAI_API_KEY"), Some(OsStr::new("sk-test")))));
    assert!(!envs.iter().any(|(k, _)| *k == OsStr::new("TERM")));
}

#[test]
fn force_command_sftp_execs_sftp_server_and_rejects_shell_metachars() {
    let tmp = tempfile::tempdir().unwrap();
    let sftp_bin = tmp.path().join("sftp-server");
    fs::write(&sftp_bin, b"#!/bin/sh\n").unwrap();
    fs::set_permissions(&sftp_bin, fs::Permissions::from_mode(0o755)).unwrap();
    let sftp_str = sftp_bin.to_str().unwrap();

    let internal = plan_shell_exec(
        Some(OsStr::new(SHELL)),
        &[],
        Some(OsStr::new("internal-sftp -u 0022")),
        &[sftp_str],
    );
    assert_eq!(
        internal,
        ShellPlan {
            program: sftp_bin.clone(),
            arg0: None,
            args: vec![OsString::from("-u"), OsString::from("0022")],
        }
    );

    let direct = plan_shell_exec(
        Some(OsStr::new(SHELL)),
        &[],
        Some(OsStr::new(&format!("{sftp_str} -l INFO"))),
        &[],
    );
    assert_eq!(
        direct,
        ShellPlan {
            program: sftp_bin.clone(),
            arg0: None,
            args: vec![OsString::from("-l"), OsString::from("INFO")],
        }
    );

    // Metacharacters must fall back to bash -c rather than sftp-server.
    for raw in [
        "internal-sftp; id",
        "internal-sftp 'foo'",
        "internal-sftp $(id)",
        "internal-sftp -d /tmp/*",
        "internal-sftp -d /tmp/?",
        "internal-sftp -d /tmp/[a]",
        "internal-sftp -d ~",
        "internal-sftp # comment",
    ] {
        let injected = plan_shell_exec(Some(OsStr::new(SHELL)), &[], Some(OsStr::new(raw)), &[sftp_str]);
        assert_eq!(injected.program, PathBuf::from(BASH), "{raw}");
        assert_eq!(injected.args, vec![OsString::from("-c"), OsString::from(raw)], "{raw}");
    }
}

#[test]
fn legacy_direct_login_shell_invocation_preserves_args_and_login_flag() {
    let rest = vec![OsString::from("-c"), OsString::from("id")];
    let login = plan_shell_exec(Some(OsStr::new("-session-shell")), &rest, None, &[]);
    assert_eq!(
        login,
        ShellPlan {
            program: PathBuf::from(BASH),
            arg0: Some(OsString::from("-bash")),
            args: rest.clone(),
        }
    );
    let non_login = plan_shell_exec(Some(OsStr::new("session-shell")), &rest, None, &[]);
    assert_eq!(
        non_login,
        ShellPlan {
            program: PathBuf::from(BASH),
            arg0: Some(OsString::from("bash")),
            args: rest,
        }
    );
    assert_eq!(
        remove_shell_entry("/bin/sh\n/usr/lib/guest-agent/session-shell\n/bin/bash\n", SHELL),
        Some("/bin/sh\n/bin/bash\n".to_owned())
    );
    assert_eq!(remove_shell_entry("/bin/sh\n/bin/bash\n", SHELL), None);
}
