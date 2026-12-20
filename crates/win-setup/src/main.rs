//! Custom dark Windows installer and uninstaller (`anclav-win-setup`).

#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod gui;
mod i18n;
mod ops;
mod paths;
mod payload;
mod state;
mod ui;
mod win32;

use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::state::{InstallOptions, UninstallOptions};

#[derive(Debug, Default)]
#[allow(clippy::struct_excessive_bools)]
struct CliOpts {
    pack: Option<(PathBuf, PathBuf, PathBuf)>,
    uninstall_worker: Option<PathBuf>,
    parent_pid: Option<u32>,
    uninstall: bool,
    silent: bool,
    remove_data: bool,
    dir: Option<PathBuf>,
    start_menu: bool,
    desktop_shortcut: bool,
    add_to_path: bool,
    autostart_override: Option<bool>,
    launch_after: bool,
    show_version: bool,
    show_help: bool,
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let opts = match parse_args(&args) {
        Ok(o) => o,
        Err(msg) => {
            win32::attach_parent_console();
            eprintln!("anclav-win-setup: {msg}");
            return ExitCode::FAILURE;
        }
    };

    if opts.show_version || opts.show_help || opts.pack.is_some() || opts.silent {
        win32::attach_parent_console();
    }

    if opts.show_version {
        print_version();
        return ExitCode::SUCCESS;
    }
    if opts.show_help {
        print_help();
        return ExitCode::SUCCESS;
    }
    if let Some((stub, staging, out)) = opts.pack {
        return match payload::pack_installer(&stub, &staging, &out) {
            Ok(_) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("pack failed: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = opts.uninstall_worker {
        ops::run_uninstall_worker(&dir, opts.parent_pid);
        return ExitCode::SUCCESS;
    }

    let force_uninstall = opts.uninstall || invoked_as_uninstaller();
    if opts.silent {
        let res = if force_uninstall {
            ops::run_uninstall(&UninstallOptions { remove_data: opts.remove_data }, &mut |_| {})
        } else {
            let ctx = state::build_context(false, opts.dir.as_deref());
            let target_dir = opts
                .dir
                .as_deref()
                .map_or_else(|| ctx.default_dir.clone(), |p| p.to_string_lossy().into_owned());
            let install_opts = InstallOptions {
                target_dir,
                start_menu: opts.start_menu,
                desktop_shortcut: opts.desktop_shortcut,
                add_to_path: opts.add_to_path,
                autostart: opts.autostart_override.unwrap_or(ctx.autostart_enabled),
                launch_after: opts.launch_after,
            };
            ops::run_install(&install_opts, &mut |_| {}).map(|_| ())
        };
        return match res {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("setup failed: {e}");
                ExitCode::FAILURE
            }
        };
    }

    let ctx = state::build_context(force_uninstall, opts.dir.as_deref());
    match gui::run_gui(ctx) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("gui error: {e}");
            win32::show_error_dialog("anclav", &e);
            ExitCode::FAILURE
        }
    }
}

fn parse_args(args: &[String]) -> Result<CliOpts, String> {
    let mut opts = CliOpts {
        start_menu: true,
        add_to_path: true,
        ..CliOpts::default()
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--version" | "-V" => opts.show_version = true,
            "--help" | "-h" => opts.show_help = true,
            "--pack" => {
                let Some(stub) = args.get(i + 1) else {
                    return Err("--pack requires <stub-exe> <staging-dir> <out-exe>".into());
                };
                let Some(staging) = args.get(i + 2) else {
                    return Err("--pack requires <stub-exe> <staging-dir> <out-exe>".into());
                };
                let Some(out) = args.get(i + 3) else {
                    return Err("--pack requires <stub-exe> <staging-dir> <out-exe>".into());
                };
                opts.pack = Some((PathBuf::from(stub), PathBuf::from(staging), PathBuf::from(out)));
                i += 3;
            }
            "--uninstall-worker" => {
                let Some(dir) = args.get(i + 1) else {
                    return Err("--uninstall-worker requires <dir>".into());
                };
                opts.uninstall_worker = Some(PathBuf::from(dir));
                i += 1;
            }
            "--parent-pid" => {
                let Some(raw_pid) = args.get(i + 1) else {
                    return Err("--parent-pid requires <pid>".into());
                };
                let pid = raw_pid
                    .parse::<u32>()
                    .map_err(|_| format!("invalid --parent-pid value: {raw_pid}"))?;
                opts.parent_pid = Some(pid);
                i += 1;
            }
            "--uninstall" => opts.uninstall = true,
            "--silent" | "/S" | "/s" => opts.silent = true,
            "--remove-data" => opts.remove_data = true,
            "--dir" => {
                let Some(dir) = args.get(i + 1) else {
                    return Err("--dir requires <path>".into());
                };
                opts.dir = Some(PathBuf::from(dir));
                i += 1;
            }
            "--no-start-menu" => opts.start_menu = false,
            "--desktop-shortcut" => opts.desktop_shortcut = true,
            "--no-path" => opts.add_to_path = false,
            "--autostart" => opts.autostart_override = Some(true),
            "--no-autostart" => opts.autostart_override = Some(false),
            "--launch" => opts.launch_after = true,
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }
    Ok(opts)
}

fn invoked_as_uninstaller() -> bool {
    env::current_exe()
        .ok()
        .as_deref()
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("anclav-uninstall.exe"))
}

#[allow(clippy::print_stdout)]
fn print_version() {
    println!("anclav-win-setup {}", env!("CARGO_PKG_VERSION"));
}

#[allow(clippy::print_stdout)]
fn print_help() {
    println!(
        "Usage: anclav-win-setup [OPTIONS]\n\
         \n\
         Options:\n\
           --pack <stub> <staging> <out>  Build self-extracting installer\n\
           --uninstall                    Launch uninstaller mode\n\
           --silent                       Run headless install/uninstall\n\
           --dir <path>                   Override install directory\n\
           --remove-data                  Also remove WSL2 engine and local app data\n\
           --desktop-shortcut             Create Desktop shortcut (silent mode)\n\
           --no-start-menu                Skip Start Menu shortcut (silent mode)\n\
           --no-path                      Skip PATH registration (silent mode)\n\
           --autostart / --no-autostart   Override launch-at-login (silent mode)\n\
           --launch                       Launch anclav after silent install\n\
           --version, -V                  Print version\n\
           --help, -h                     Show this help"
    );
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn parses_pack_silent_and_uninstall_flags() {
        let pack = parse_args(&[
            "--pack".into(),
            "stub.exe".into(),
            "stage".into(),
            "out.exe".into(),
        ])
        .expect("pack");
        assert_eq!(
            pack.pack,
            Some((PathBuf::from("stub.exe"), PathBuf::from("stage"), PathBuf::from("out.exe")))
        );

        let silent = parse_args(&[
            "--silent".into(),
            "--dir".into(),
            r"D:\Apps\anclav".into(),
            "--desktop-shortcut".into(),
            "--launch".into(),
        ])
        .expect("silent");
        assert!(silent.silent && silent.desktop_shortcut && silent.launch_after);
        assert_eq!(silent.dir, Some(PathBuf::from(r"D:\Apps\anclav")));

        let uninst = parse_args(&["--uninstall".into(), "--silent".into(), "--remove-data".into()])
            .expect("uninstall");
        assert!(uninst.uninstall && uninst.silent && uninst.remove_data);

        let worker = parse_args(&[
            "--uninstall-worker".into(),
            r"C:\Users\dev\AppData\Local\Programs\anclav".into(),
            "--parent-pid".into(),
            "4242".into(),
        ])
        .expect("worker");
        assert_eq!(
            worker.uninstall_worker,
            Some(PathBuf::from(r"C:\Users\dev\AppData\Local\Programs\anclav"))
        );
        assert_eq!(worker.parent_pid, Some(4242));

        assert!(parse_args(&["--parent-pid".into(), "not-a-pid".into()]).is_err());
        assert!(parse_args(&["--parent-pid".into()]).is_err());
        assert!(parse_args(&["--unknown".into()]).is_err());
        assert!(parse_args(&["--dir".into()]).is_err());
    }
}
