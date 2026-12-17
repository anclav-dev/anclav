//! What an agent over MCP can learn of, or reach on, this computer: one answer
//! for every folder `project_add` does not take, and no probe of any host from
//! this computer's own address.

use std::path::Path;

use rand::SeedableRng;
use rand::rngs::StdRng;
use serde_json::json;

use super::handlers_system::PROJECT_PATH_REFUSED;
use super::tests::{call_tool, enable_mcp};
use crate::ctx::Ctx;

#[test]
fn project_add_answers_missing_file_and_refused_paths_with_one_text() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("note.txt");
    std::fs::write(&file, b"x").unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    let p = ctx
        .profile_service()
        .create("Oracle Box", &mut StdRng::seed_from_u64(23))
        .unwrap();
    let missing = dir.path().join("missing");
    // Missing, a file, an existing folder outside the home, a system folder.
    for path in [missing.as_path(), file.as_path(), dir.path(), Path::new("/etc")] {
        let (msg, is_err) = call_tool(
            &ctx,
            1,
            "modules",
            &json!({ "action": "project_add", "id": p.id.as_str(), "path": path.to_str().unwrap() }),
        );
        assert!(is_err, "{path:?}");
        assert_eq!(msg.as_str(), Some(PROJECT_PATH_REFUSED), "{path:?}");
    }
    assert!(ctx.profile_service().get(&p.id).unwrap().projects.is_empty());
}

#[test]
fn no_tool_probes_a_host_from_this_computer() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    let tools = serde_json::to_string(&super::tools::definitions()).unwrap();
    assert!(!tools.contains("probe_ssh_host_key"), "{tools}");
    let (msg, is_err) = call_tool(
        &ctx,
        1,
        "network",
        &json!({ "action": "probe_ssh_host_key", "host": "198.51.100.55", "port": 22 }),
    );
    assert!(is_err, "{msg}");
    assert!(msg.as_str().unwrap().contains("unknown network action"), "{msg}");
}
