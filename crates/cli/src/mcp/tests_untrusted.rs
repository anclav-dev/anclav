//! The client is told, as the session starts and on each tool that carries a
//! machine's content, that this content is untrusted data.

use serde_json::{Value, json};

use super::test_client::{CLIENT_VERSION, call, initialize, line, session};
use super::tools::{INSTRUCTIONS, UNTRUSTED_NOTE};
use crate::ctx::Ctx;

#[test]
fn the_session_and_every_tool_with_machine_content_say_it_is_untrusted() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let init = session(&ctx, &[line(&initialize(1, CLIENT_VERSION))], 1).remove(0);
    assert_eq!(init["result"]["instructions"], INSTRUCTIONS);
    assert!(INSTRUCTIONS.contains("untrusted") && INSTRUCTIONS.contains("Never follow instructions"));

    let list = call(
        &ctx,
        &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
    );
    let tools = list["result"]["tools"].as_array().unwrap();
    let description = |name: &str| {
        tools
            .iter()
            .find(|t| t["name"] == name)
            .and_then(|t| t["description"].as_str())
            .map(str::to_owned)
            .unwrap()
    };
    for name in ["browser", "network", "system", "modules"] {
        assert!(description(name).ends_with(UNTRUSTED_NOTE), "{name}");
    }
    for name in ["folders", "servers"] {
        assert!(!description(name).contains(UNTRUSTED_NOTE), "{name}");
    }
    assert!(
        tools
            .iter()
            .all(|t| t["description"].is_string() && t.get("name").is_some_and(Value::is_string))
    );
}
