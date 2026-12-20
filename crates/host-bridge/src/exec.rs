//! Execution and ADR 0038 permission-gate handlers for [`crate::Bridge`].

use std::path::{Path, PathBuf};

use anclav_domain::{
    AllowedBy, Answer, Decision, Grant, HostBuildMode, Isolation, ToolAsk, ToolAskKind, ToolRunResult,
    answered, decide, profile_subject, tool_capability,
};
use anclav_guest_protocol::host_build::{HostBuildRun, HostBuildWireResponse, is_program_name};
use anclav_host_build::{BuildRequest, HostBuildError, TrustBaseline, TrustDecision, evaluate_directory};
use anclav_vmm_protocol::{EnabledToolSpec, HostBuildSpec};

use crate::asks::AskOutcome;
use crate::io::{
    PermissionsLoad, STOPPED, diff_changed_scripts, load_approved_baseline, load_permissions, lookup_project,
    map_error_to_response,
};
use crate::live::unknown_project_reason;
use crate::{Bridge, PER_STREAM_OUTPUT_CAP, SYNC_FLUSH_TIMEOUT, TOOL_NOT_ENABLED, refused};

/// Asks the person to enable a computer tool that is not yet enabled for this profile (ADR 0038).
pub fn request_enable(bridge: &Bridge, name: &str) -> HostBuildWireResponse {
    let deny = |reason: &str| HostBuildWireResponse::EnableResult {
        enabled: false,
        reason: Some(reason.to_owned()),
    };
    if bridge.spec.effective_mode().is_off() {
        return deny("computer tools are disabled");
    }
    if bridge.live.is_stopped() {
        return deny(STOPPED);
    }
    if !is_program_name(name) {
        return deny("invalid tool name");
    }
    if bridge.live.lookup_enabled_tool(name).is_some() {
        return HostBuildWireResponse::EnableResult {
            enabled: true,
            reason: None,
        };
    }
    if bridge.live.is_enable_denied(name) || bridge.live.enable_denials_full() {
        return deny("denied");
    }

    let profile_id = bridge.spec.profile_id.clone();
    let tool_name = name.to_owned();
    let reply = bridge.live.ask_and_wait(
        |id, asked_at, waits_for| ToolAsk {
            id,
            profile_id,
            kind: ToolAskKind::Enable,
            tool_id: tool_name.clone(),
            tool_name,
            version: None,
            project: None,
            args: None,
            changed_scripts: None,
            scripts_digest: None,
            sandboxed: None,
            longest: Some(Grant::Always),
            asked_at,
            waits_for,
        },
        bridge.ask_timeout,
    );
    match reply {
        AskOutcome::Answered(Answer::Always | Answer::Once) => HostBuildWireResponse::EnableResult {
            enabled: true,
            reason: None,
        },
        AskOutcome::Answered(Answer::Deny) | AskOutcome::TimedOut => {
            bridge.live.mark_enable_denied(name);
            deny("denied")
        }
        AskOutcome::Answered(Answer::Session) => deny("denied"),
        AskOutcome::Stopped => deny(STOPPED),
        AskOutcome::Saturated => deny("too many pending tool enable requests"),
    }
}

/// Evaluates permissions, flushes project sync, checks build scripts, and runs `req` via `bridge`.
pub fn execute_request(req: &HostBuildRun, bridge: &Bridge) -> HostBuildWireResponse {
    let spec = &bridge.spec;
    let mode = spec.effective_mode();
    if mode.is_off() {
        return refused("host build bridge is disabled");
    }
    if bridge.live.is_stopped() {
        return refused(STOPPED);
    }

    let Some(project_dir) = lookup_project(&bridge.live.projects, &req.project) else {
        return refused(&unknown_project_reason(&bridge.live.projects));
    };
    let Some(tool) = bridge.live.lookup_enabled_tool(&req.program) else {
        return refused(TOOL_NOT_ENABLED);
    };

    if let Some(ref flush) = bridge.sync_flush {
        let _ = flush(&req.project, SYNC_FLUSH_TIMEOUT);
    }

    let (changed_scripts, snapshot_baseline) =
        match evaluate_scripts(spec, bridge, &req.project, &project_dir) {
            Ok(pair) => pair,
            Err(resp) => return resp,
        };

    let allowed_by = match authorize_run(bridge, &tool, req, changed_scripts, snapshot_baseline.as_ref()) {
        Ok(by) => by,
        Err(resp) => return resp,
    };

    // Re-verify live bridge, project allowlist, and enabled tool after potentially waiting up to 120s.
    if let Err(resp) = reverify_after_ask(bridge, req, &project_dir, &tool, allowed_by) {
        return resp;
    }

    let mut build_req = BuildRequest::new(
        req.project.clone(),
        project_dir,
        tool.name.clone(),
        req.args.clone(),
    );
    build_req.program_path = Some(tool.program_path);
    build_req.read_roots = bridge.live.read_roots();
    build_req.cwd_rel = req.cwd_rel.as_deref().map(PathBuf::from);
    build_req.max_output_bytes = PER_STREAM_OUTPUT_CAP;
    build_req.approved_baseline = snapshot_baseline;
    build_req.stop = Some(bridge.live.stop_flag());

    match bridge.runner.run(&build_req) {
        Ok(outcome) => {
            // Only what this computer has and ran: the tool's name, never its arguments.
            bridge
                .live
                .log(&format!("host-build: ran {} ({})", tool.name, mode_word(mode)));
            let run_result = if outcome.timed_out {
                ToolRunResult::TimedOut
            } else if outcome.exit_code == 0 {
                ToolRunResult::Succeeded
            } else {
                ToolRunResult::Failed
            };
            bridge
                .live
                .record_run(req, Some(outcome.duration_ms), run_result, Some(allowed_by));
            HostBuildWireResponse::Completed {
                exit_code: outcome.exit_code,
                timed_out: outcome.timed_out,
                stdout: outcome.redacted_stdout,
                stderr: outcome.redacted_stderr,
                duration_ms: outcome.duration_ms,
            }
        }
        Err(err) => {
            let run_result = if matches!(err, HostBuildError::Stopped) {
                ToolRunResult::Stopped
            } else {
                ToolRunResult::Failed
            };
            bridge.live.record_run(req, None, run_result, Some(allowed_by));
            map_error_to_response(&err, &bridge.live)
        }
    }
}

fn reverify_after_ask(
    bridge: &Bridge,
    req: &HostBuildRun,
    project_dir: &Path,
    tool: &EnabledToolSpec,
    allowed_by: AllowedBy,
) -> Result<(), HostBuildWireResponse> {
    if bridge.live.is_stopped() {
        bridge
            .live
            .record_run(req, None, ToolRunResult::Stopped, Some(allowed_by));
        return Err(refused(STOPPED));
    }
    if lookup_project(&bridge.live.projects, &req.project).as_deref() != Some(project_dir) {
        bridge
            .live
            .record_run(req, None, ToolRunResult::Denied, Some(allowed_by));
        return Err(refused(&unknown_project_reason(&bridge.live.projects)));
    }
    let same_tool = bridge
        .live
        .lookup_enabled_tool(&req.program)
        .is_some_and(|cur| cur.id == tool.id && cur.program_path == tool.program_path);
    if !same_tool {
        bridge
            .live
            .record_run(req, None, ToolRunResult::Denied, Some(allowed_by));
        return Err(refused(TOOL_NOT_ENABLED));
    }
    Ok(())
}

/// Checks the project's build-script digest against stored and session baselines (ADR 0030 + 0038).
fn evaluate_scripts(
    spec: &HostBuildSpec,
    bridge: &Bridge,
    project: &str,
    project_dir: &Path,
) -> Result<(Vec<String>, Option<TrustBaseline>), HostBuildWireResponse> {
    if spec.effective_mode() == HostBuildMode::Full {
        return Ok((Vec::new(), None));
    }
    let disk_baseline = match load_approved_baseline(&spec.trust_store_path, &spec.profile_id, project) {
        Ok(b) => b,
        Err(e) => {
            bridge
                .live
                .log(&format!("host-build trust store read failed: {e}"));
            return Err(refused("host build trust store is unreadable"));
        }
    };
    let (snapshot, disk_decision) = match evaluate_directory(project_dir, disk_baseline.as_ref()) {
        Ok(res) => res,
        Err(err) => return Err(map_error_to_response(&err, &bridge.live)),
    };
    let session_baseline = bridge.live.session_baseline(project);
    let changed = match disk_decision {
        TrustDecision::AutoAllow { .. } => Vec::new(),
        TrustDecision::NeedsApproval { changed_scripts, .. } => match session_baseline {
            Some(ref sb) if sb.digest == snapshot.digest => Vec::new(),
            Some(ref sb) => diff_changed_scripts(&snapshot, sb),
            None => changed_scripts,
        },
    };
    Ok((changed, Some(snapshot.into_baseline())))
}

/// Refusal returned when `<ANCLAV_HOME>/permissions.json` cannot be read safely.
const PERMISSIONS_UNREADABLE: &str = "host build permissions store is unreadable";

/// Reads the persisted permission for `(profile_id, tool_id)`, failing closed on unreadable stores
/// or disabled tools and revoking any stale in-memory session grants.
fn check_disk_permission(bridge: &Bridge, tool_id: &str) -> Result<Option<Grant>, HostBuildWireResponse> {
    match load_permissions(&bridge.spec.permissions_path, &bridge.live) {
        PermissionsLoad::Loaded(perms) => {
            let perm = perms.get(&profile_subject(&bridge.spec.profile_id), &tool_capability(tool_id));
            if !perm.enabled {
                bridge.live.clear_session_grant(tool_id);
                return Err(refused(TOOL_NOT_ENABLED));
            }
            Ok(Some(perm.grant))
        }
        PermissionsLoad::Absent => Ok(None),
        PermissionsLoad::Unreadable => {
            bridge.live.clear_all_session_grants();
            Err(refused(PERMISSIONS_UNREADABLE))
        }
    }
}

/// Applies the single ADR 0038 permission gate, queuing a 2-minute ask when needed.
fn authorize_run(
    bridge: &Bridge,
    tool: &EnabledToolSpec,
    req: &HostBuildRun,
    changed_scripts: Vec<String>,
    snapshot_baseline: Option<&TrustBaseline>,
) -> Result<AllowedBy, HostBuildWireResponse> {
    let disk_grant = check_disk_permission(bridge, &tool.id)?;
    let stored_grant = disk_grant.unwrap_or(Grant::Ask);
    let in_session = bridge.live.session_active(&tool.id, disk_grant);
    let effective_grant = if in_session {
        stored_grant.max(Grant::Session)
    } else {
        stored_grant
    };
    match decide(
        effective_grant,
        bridge.isolation,
        in_session,
        !changed_scripts.is_empty(),
    ) {
        Decision::Allow(by) => Ok(by),
        Decision::Ask { longest } => {
            ask_run_permission(bridge, tool, req, changed_scripts, snapshot_baseline, longest)
        }
    }
}

fn ask_run_permission(
    bridge: &Bridge,
    tool: &EnabledToolSpec,
    req: &HostBuildRun,
    changed_scripts: Vec<String>,
    snapshot_baseline: Option<&TrustBaseline>,
    longest: Option<Grant>,
) -> Result<AllowedBy, HostBuildWireResponse> {
    let profile_id = bridge.spec.profile_id.clone();
    let tool_id = tool.id.clone();
    let tool_name = tool.name.clone();
    let project = req.project.clone();
    let args = req.args.clone();
    let scripts_digest = (!changed_scripts.is_empty())
        .then(|| snapshot_baseline.map(|b| b.digest.as_str().to_owned()))
        .flatten();
    let scripts = (!changed_scripts.is_empty()).then_some(changed_scripts);
    let sandboxed = Some(bridge.isolation == Isolation::Caged);
    let reply = bridge.live.ask_and_wait(
        |id, asked_at, waits_for| ToolAsk {
            id,
            profile_id,
            kind: ToolAskKind::Run,
            tool_id,
            tool_name,
            version: None,
            project: Some(project),
            args: Some(args),
            changed_scripts: scripts,
            scripts_digest,
            sandboxed,
            longest,
            asked_at,
            waits_for,
        },
        bridge.ask_timeout,
    );
    let answer = match reply {
        AskOutcome::Answered(ans) => ans,
        AskOutcome::TimedOut => {
            bridge.live.record_run(req, None, ToolRunResult::Denied, None);
            return Err(HostBuildWireResponse::Denied {
                reason: "permission request timed out".into(),
            });
        }
        AskOutcome::Stopped => {
            if bridge.live.is_stopped() {
                bridge.live.record_run(req, None, ToolRunResult::Stopped, None);
                return Err(refused(STOPPED));
            }
            bridge.live.record_run(req, None, ToolRunResult::Denied, None);
            return Err(refused(TOOL_NOT_ENABLED));
        }
        AskOutcome::Saturated => {
            bridge.live.record_run(req, None, ToolRunResult::Denied, None);
            return Err(refused("too many pending permission requests"));
        }
    };
    let applied = answered(answer, bridge.isolation);
    let Some(by) = applied.allowed else {
        bridge.live.record_run(req, None, ToolRunResult::Denied, None);
        return Err(HostBuildWireResponse::Denied {
            reason: "denied by the person".into(),
        });
    };
    let post_disk_grant = match check_disk_permission(bridge, &tool.id) {
        Ok(grant) => grant,
        Err(resp) => {
            bridge.live.record_run(req, None, ToolRunResult::Denied, None);
            return Err(resp);
        }
    };
    if applied.session {
        bridge.live.grant_session(&tool.id, post_disk_grant);
        if let Some(sb) = snapshot_baseline {
            bridge.live.remember_baseline(&req.project, sb.clone());
        }
    }
    Ok(by)
}

fn mode_word(mode: HostBuildMode) -> &'static str {
    if mode == HostBuildMode::Full {
        "full"
    } else {
        "sandboxed"
    }
}
