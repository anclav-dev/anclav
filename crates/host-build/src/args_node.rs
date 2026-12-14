//! `npm` and `pnpm` CLI argument allowlist and path validation for Restricted mode.

use crate::args::{matches_flag, reject, split_path_flag, validate_snapshot_relative_path};
use crate::error::HostBuildError;
use crate::port::BuildTool;

const NODE_ALLOWED_SUBCOMMANDS: &[&str] = &["run", "test", "ci"];
const NPM_PRE_SUBCOMMAND_BOOL_FLAGS: &[&str] = &["--workspaces", "-s", "--silent", "--if-present"];
const PNPM_PRE_SUBCOMMAND_BOOL_FLAGS: &[&str] = &[
    "-w",
    "--workspace-root",
    "-r",
    "--recursive",
    "-s",
    "--silent",
    "--if-present",
];
const NODE_DENIED_FLAGS: &[&str] = &[
    "--script-shell",
    "--userconfig",
    "--globalconfig",
    "--prefix",
    "-C",
    "--dir",
    "--store-dir",
    "--cache",
    "--registry",
    "--config",
    "--shell-emulator",
    "--node-options",
    "--pnpmfile",
    "--onload-script",
    "--rc-file",
];

pub(crate) fn validate_node_args(tool: BuildTool, args: &[String]) -> Result<(), HostBuildError> {
    let mut subcommand: Option<&str> = None;
    let mut i = 0;

    while i < args.len() {
        let arg = &args[i];
        if arg == "--" {
            break;
        }
        if is_forbidden_node_flag(arg) {
            return Err(reject(arg, "forbidden npm/pnpm shell or config flag"));
        }
        if let Some(advance) = validate_node_workspace_flag(tool, args, i, subcommand.is_none())? {
            i += advance;
            continue;
        }
        if !arg.starts_with('-') {
            if subcommand.is_none() {
                if !NODE_ALLOWED_SUBCOMMANDS.contains(&arg.as_str()) {
                    return Err(reject(arg, "npm/pnpm subcommand is not on the allowlist"));
                }
                subcommand = Some(arg.as_str());
            }
            i += 1;
            continue;
        }
        if subcommand.is_none() && !is_allowed_pre_subcommand_bool(tool, arg) {
            return Err(reject(arg, "flag is not allowed before npm/pnpm subcommand"));
        }
        i += 1;
    }

    if subcommand.is_none() {
        return Err(reject("", "npm/pnpm requires an allowlisted subcommand"));
    }
    Ok(())
}

fn is_forbidden_node_flag(arg: &str) -> bool {
    NODE_DENIED_FLAGS.iter().any(|f| matches_flag(arg, f))
        || arg.starts_with("-C")
        || arg.to_ascii_lowercase().starts_with("--config.")
        || (arg.starts_with('-') && !arg.starts_with("--") && arg[1..].contains('C'))
}

fn is_allowed_pre_subcommand_bool(tool: BuildTool, arg: &str) -> bool {
    match tool {
        BuildTool::Npm => NPM_PRE_SUBCOMMAND_BOOL_FLAGS.contains(&arg),
        BuildTool::Pnpm => PNPM_PRE_SUBCOMMAND_BOOL_FLAGS.contains(&arg),
        _ => false,
    }
}

fn validate_node_workspace_flag(
    tool: BuildTool,
    args: &[String],
    idx: usize,
    before_subcommand: bool,
) -> Result<Option<usize>, HostBuildError> {
    let arg = &args[idx];
    if tool == BuildTool::Pnpm {
        if arg == "-w" {
            return Ok(Some(1));
        }
        if arg.starts_with("-w=") {
            return Err(reject(arg, "pnpm -w does not accept a value"));
        }
    } else if tool == BuildTool::Npm {
        if let Some(val) = arg.strip_prefix("-w=") {
            validate_snapshot_relative_path(val, "-w")?;
            return Ok(Some(1));
        }
        if arg == "-w" {
            let val = args
                .get(idx + 1)
                .map(String::as_str)
                .filter(|v| !v.is_empty() && !v.starts_with('-'))
                .ok_or_else(|| reject(arg, "-w requires a workspace path"))?;
            validate_snapshot_relative_path(val, "-w")?;
            return Ok(Some(2));
        }
    }

    let path_flags: &[&'static str] = if before_subcommand && tool == BuildTool::Pnpm {
        &[]
    } else if before_subcommand && tool == BuildTool::Npm {
        &["--workspace"]
    } else {
        &["--workspace", "--workspace-dir"]
    };
    if let Some((flag, val)) = split_path_flag(args, idx, path_flags)? {
        validate_snapshot_relative_path(val, flag)?;
        return Ok(Some(if arg.contains('=') { 1 } else { 2 }));
    }
    Ok(None)
}
