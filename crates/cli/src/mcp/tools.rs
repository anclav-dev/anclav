//! Compact MCP tool schema definitions (7 consolidated tools).
//! Security boundary: never exposes Vault secrets, browser logins/cookies,
//! proxy passwords, private keys, API keys, or destructive deletion commands.

use serde_json::{Value, json};

pub const TOOL_NAMES: &[&str] = &[
    "profiles", "network", "modules", "folders", "servers", "system", "browser",
];

pub(crate) fn is_known_tool(name: &str) -> bool {
    TOOL_NAMES.contains(&name)
}

pub(crate) fn definitions() -> Value {
    Value::Array(vec![
        profiles_tool(),
        network_tool(),
        modules_tool(),
        folders_tool(),
        servers_tool(),
        system_tool(),
        browser_tool(),
    ])
}

fn tool(name: &str, description: &str, required: &[&str], properties: Value) -> Value {
    let mut schema = serde_json::Map::with_capacity(4);
    schema.insert("type".into(), Value::String("object".into()));
    schema.insert("required".into(), json!(required));
    schema.insert("properties".into(), properties);
    schema.insert("additionalProperties".into(), Value::Bool(false));
    let mut out = serde_json::Map::with_capacity(3);
    out.insert("name".into(), Value::String(name.to_owned()));
    out.insert("description".into(), Value::String(description.to_owned()));
    out.insert("inputSchema".into(), Value::Object(schema));
    Value::Object(out)
}

fn profiles_tool() -> Value {
    tool(
        "profiles",
        "Manage isolated Linux VM profiles.",
        &["action"],
        json!({
            "action": { "type": "string", "enum": ["list", "show", "create", "start", "stop", "rename", "set_resources"] },
            "id": { "type": "string" },
            "name": { "type": "string" },
            "server": { "type": "string" },
            "mode": { "type": "string", "enum": ["vm", "direct"] },
            "folder": { "type": "string" },
            "encrypted": { "type": "boolean" },
            "agents": { "type": "boolean" },
            "vault": { "type": "boolean" },
            "cores": { "type": "integer", "minimum": 1 },
            "memory_mib": { "type": "integer", "minimum": 256 },
            "disk_mib": { "type": "integer", "minimum": 1024 },
            "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
        }),
    )
}

fn network_tool() -> Value {
    tool(
        "network",
        "Configure profile exit, port bridges, and inspect network diagnostics.",
        &["action"],
        json!({
            "action": { "type": "string", "enum": ["set_exit", "probe_ssh_host_key", "list_proxies", "check_reach", "ports", "port_open", "port_close", "journal"] },
            "id": { "type": "string" },
            "exit": { "type": "string", "description": "none, system, tor, saved:<id>, ssh, or ssh://user@host[:port]" },
            "ssh_server": { "type": "string" },
            "ssh_host": { "type": "string" },
            "ssh_port": { "type": "integer", "minimum": 1, "maximum": 65535 },
            "ssh_user": { "type": "string" },
            "ssh_host_key": { "type": "string" },
            "ssh_key_file": { "type": "string" },
            "ssh_passphrase_file": { "type": "string" },
            "names": { "type": "string", "enum": ["proxy", "host"] },
            "host": { "type": "string" },
            "port": { "type": "integer", "minimum": 1, "maximum": 65535 },
            "after": { "type": "integer", "minimum": 0 },
            "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
        }),
    )
}

fn modules_tool() -> Value {
    tool(
        "modules",
        "Toggle profile modules, manage coding harnesses, and sync projects.",
        &["action", "id"],
        json!({
            "action": { "type": "string", "enum": ["set_modules", "harnesses", "harness_install", "projects", "project_add"] },
            "id": { "type": "string" },
            "agents": { "type": "boolean" },
            "browser": { "type": "boolean" },
            "persona": { "type": "boolean" },
            "vault": { "type": "boolean" },
            "harness": { "type": "string" },
            "path": { "type": "string" },
            "name": { "type": "string" },
            "ignore": { "type": "array", "items": { "type": "string" } },
            "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
        }),
    )
}

fn folders_tool() -> Value {
    tool(
        "folders",
        "Organize profiles into folders.",
        &["action"],
        json!({
            "action": { "type": "string", "enum": ["list", "create", "assign", "rename"] },
            "id": { "type": "string" },
            "profile_id": { "type": "string" },
            "name": { "type": "string" },
            "color": { "type": "integer", "minimum": 1, "maximum": 8 },
            "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
        }),
    )
}

fn servers_tool() -> Value {
    tool(
        "servers",
        "Inspect configured remote Linux KVM servers.",
        &["action"],
        json!({
            "action": { "type": "string", "enum": ["list"] },
            "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
        }),
    )
}

fn system_tool() -> Value {
    tool(
        "system",
        "Inspect host status, guest image, profile events, and templates.",
        &["action"],
        json!({
            "action": { "type": "string", "enum": ["status", "events", "templates"] },
            "id": { "type": "string" },
            "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
        }),
    )
}

fn browser_tool() -> Value {
    tool(
        "browser",
        "Inspect and control a profile's isolated browser when opt-in is enabled.",
        &["action", "id"],
        json!({
            "action": {
                "type": "string",
                "enum": ["status", "open", "screenshot", "move", "click", "scroll", "type", "key", "clipboard_set", "wait"]
            },
            "id": { "type": "string" },
            "url": { "type": "string" },
            "x": { "type": "integer", "minimum": 0 },
            "y": { "type": "integer", "minimum": 0 },
            "coordinate_space": { "type": "string", "enum": ["image", "screen"] },
            "button": { "type": "string", "enum": ["left", "middle", "right"] },
            "count": { "type": "integer", "minimum": 1, "maximum": 3 },
            "modifiers": { "type": "array", "items": { "type": "string" } },
            "steps": { "type": "integer", "minimum": 0, "maximum": 24 },
            "delta_x": { "type": "integer", "minimum": -20, "maximum": 20 },
            "delta_y": { "type": "integer", "minimum": -20, "maximum": 20 },
            "text": { "type": "string" },
            "via_clipboard": { "type": "boolean" },
            "delay_ms": { "type": "integer", "minimum": 0, "maximum": 100 },
            "key": { "type": "string", "description": "Named key or chord, e.g. Enter, Tab, Escape, Backspace, Ctrl+L" },
            "max_width": { "type": "integer", "minimum": 320, "maximum": 3840 },
            "format": { "type": "string", "enum": ["jpeg", "png"] },
            "quality": { "type": "integer", "minimum": 30, "maximum": 95 },
            "ms": { "type": "integer", "minimum": 100, "maximum": 15000 },
            "screenshot": { "type": "boolean" }
        }),
    )
}
