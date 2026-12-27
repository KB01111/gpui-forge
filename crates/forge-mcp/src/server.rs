//! Stdio MCP server for GPUI Forge projects.
//!
//! External coding agents (Claude Code, Codex, Cursor, Gemini CLI, …) can run
//! `gpui-forge --mcp --project <path>` (or `forge-mcp <path>`) and call the
//! tools over newline-delimited JSON-RPC 2.0 on stdin/stdout. All tools operate
//! directly on the project folder, so changes are picked up by the studio's
//! file watcher and repainted live.

use forge_codegen::{generate_generated_files, write_generated_files};
use forge_core::patch::{apply_ops, PatchOp};
use forge_core::project::Project;
use forge_core::validate::{error_count, validate_project, warning_count};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub const PROTOCOL_VERSION: &str = "2024-11-05";
pub const SERVER_NAME: &str = "gpui-forge";

#[derive(Debug, Clone, Deserialize)]
pub struct JsonRpcRequest {
    #[serde(default)]
    pub jsonrpc: Option<String>,
    #[serde(default)]
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

impl JsonRpcResponse {
    fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            result: Some(result),
            error: None,
        }
    }

    fn err(id: Value, code: i32, message: impl Into<String>, data: Option<Value>) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            result: None,
            error: Some(JsonRpcError {
                code,
                message: message.into(),
                data,
            }),
        }
    }
}

/// An MCP server bound to one GPUI Forge project folder.
#[derive(Debug, Clone)]
pub struct McpServer {
    project_root: PathBuf,
}

impl McpServer {
    pub fn new(project_root: impl Into<PathBuf>) -> Self {
        Self {
            project_root: project_root.into(),
        }
    }

    pub fn project_root(&self) -> &Path {
        &self.project_root
    }

    /// MCP tool list payload for `tools/list`.
    pub fn tool_list() -> Value {
        json!({
            "tools": [
                {
                    "name": "list_components",
                    "description": "List reusable components in the GPUI Forge project with ids, descriptions and node counts.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {},
                        "additionalProperties": false
                    }
                },
                {
                    "name": "get_component",
                    "description": "Return the full ComponentDoc JSON IR for one component, looked up by name or uuid.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "name": { "type": "string", "description": "Component name or uuid" }
                        },
                        "required": ["name"],
                        "additionalProperties": false
                    }
                },
                {
                    "name": "get_tokens",
                    "description": "Return the project's light/dark semantic design tokens, spacing, radii and typography scales.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {},
                        "additionalProperties": false
                    }
                },
                {
                    "name": "apply_patch",
                    "description": "Validate and apply typed PatchOps to one component's JSON IR. Writes changed files plus a pre-change history snapshot. Invalid patches fail loudly and write nothing.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "component": { "type": "string", "description": "Component name or uuid" },
                            "ops": {
                                "type": "array",
                                "description": "PatchOp objects: insert_node, update_props, update_layout, update_style, replace_subtree, move_node, remove_node, update_token, add_state_var, remove_state_var, update_node_meta, set_state_override, set_state_bindings, set_events",
                                "items": { "type": "object" }
                            },
                            "summary": { "type": "string", "description": "Short human-readable label for the history snapshot" }
                        },
                        "required": ["component", "ops"],
                        "additionalProperties": false
                    }
                },
                {
                    "name": "export_rust",
                    "description": "Generate deterministic gpui-kit Rust modules for every component plus theme.rs and mod.rs (writes to src/generated by default).",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "write": { "type": "boolean", "description": "Write files to src/generated (default true). When false, returns generated source in the response." }
                        },
                        "additionalProperties": false
                    }
                },
                {
                    "name": "validate_project",
                    "description": "Validate every component IR and the design tokens. Returns errors, warnings and accessibility findings.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {},
                        "additionalProperties": false
                    }
                }
            ]
        })
    }

    pub fn call_tool(&self, name: &str, args: &Value) -> Result<Value, String> {
        match name {
            "list_components" => self.tool_list_components(),
            "get_component" => self.tool_get_component(args),
            "get_tokens" => self.tool_get_tokens(),
            "apply_patch" => self.tool_apply_patch(args),
            "export_rust" => self.tool_export_rust(args),
            "validate_project" => self.tool_validate_project(),
            other => Err(format!(
                "Unknown tool `{other}`. Available tools: list_components, get_component, get_tokens, apply_patch, export_rust, validate_project."
            )),
        }
    }

    fn open_project(&self) -> Result<Project, String> {
        Project::open(&self.project_root).map_err(|err| format!("{err:#}"))
    }

    fn find_component_index(project: &Project, reference: &str) -> Result<usize, String> {
        let needle = reference.trim();
        if needle.is_empty() {
            return Err("Component name is empty.".to_string());
        }
        if let Ok(id) = needle.parse::<Uuid>() {
            if let Some(index) = project.components.iter().position(|c| c.id == id) {
                return Ok(index);
            }
        }
        if let Some(index) = project
            .components
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(needle))
        {
            return Ok(index);
        }
        let available: Vec<String> = project.components.iter().map(|c| c.name.clone()).collect();
        Err(format!(
            "Component `{needle}` was not found in the project. Available components: {}",
            if available.is_empty() {
                "(none)".to_string()
            } else {
                available.join(", ")
            }
        ))
    }

    fn tool_list_components(&self) -> Result<Value, String> {
        let project = self.open_project()?;
        let components: Vec<Value> = project
            .components
            .iter()
            .map(|doc| {
                json!({
                    "name": doc.name,
                    "id": doc.id.to_string(),
                    "description": doc.description,
                    "node_count": doc.node_count(),
                    "state_vars": doc.state_vars.iter().map(|v| v.name.clone()).collect::<Vec<_>>(),
                })
            })
            .collect();
        Ok(json!({
            "project": project.manifest.name,
            "root": project.root.to_string_lossy(),
            "components": components,
        }))
    }

    fn tool_get_component(&self, args: &Value) -> Result<Value, String> {
        let reference = required_str(args, "name")?;
        let project = self.open_project()?;
        let index = Self::find_component_index(&project, &reference)?;
        let doc = &project.components[index];
        let entry_file = project
            .manifest
            .components
            .iter()
            .find(|entry| entry.name == doc.name)
            .map(|entry| entry.file.clone());
        Ok(json!({
            "name": doc.name,
            "id": doc.id.to_string(),
            "file": entry_file,
            "node_count": doc.node_count(),
            "component": doc,
        }))
    }

    fn tool_get_tokens(&self) -> Result<Value, String> {
        let project = self.open_project()?;
        Ok(json!({
            "preset": project.tokens.preset,
            "schema_version": project.tokens.schema_version,
            "tokens": project.tokens,
        }))
    }

    fn tool_apply_patch(&self, args: &Value) -> Result<Value, String> {
        let component_ref = required_str(args, "component")?;
        let ops_value = args
            .get("ops")
            .cloned()
            .ok_or_else(|| "Missing required argument `ops` (array of PatchOp objects).".to_string())?;
        let ops: Vec<PatchOp> = serde_json::from_value(ops_value)
            .map_err(|err| format!("Invalid `ops` array: {err}"))?;
        let summary = args
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or("MCP patch")
            .to_string();

        let mut project = self.open_project()?;
        let index = Self::find_component_index(&project, &component_ref)?;
        let original_doc = project.components[index].clone();
        let mut doc = original_doc.clone();
        let mut tokens = project.tokens.clone();

        // Validate first on scratch copies; if the patch is rejected nothing is written.
        let inverse = apply_ops(&mut doc, &mut tokens, &ops).map_err(|err| {
            format!("Patch rejected (no files were modified): {err}")
        })?;
        let tokens_changed = tokens != project.tokens;

        let label = format!("mcp-{}", sanitize_label(&summary));
        let snapshot = project
            .save_history_snapshot(&original_doc, &label)
            .map_err(|err| format!("Could not write history snapshot: {err:#}"))?;

        project.components[index] = doc.clone();
        project.tokens = tokens;
        let relative_snapshot = snapshot
            .strip_prefix(&project.root)
            .unwrap_or(&snapshot)
            .to_string_lossy()
            .replace('\\', "/");

        project
            .save_component(&doc)
            .map_err(|err| format!("Could not save component file: {err:#}"))?;
        if tokens_changed {
            project
                .save_tokens()
                .map_err(|err| format!("Could not save tokens file: {err:#}"))?;
        }

        Ok(json!({
            "component": doc.name,
            "id": doc.id.to_string(),
            "applied_ops": ops.len(),
            "inverse_ops": inverse.len(),
            "summary": summary,
            "tokens_updated": tokens_changed,
            "snapshot": relative_snapshot,
            "node_count": doc.node_count(),
            "hint": "The GPUI Forge studio updates its live canvas when the project files change.",
        }))
    }

    fn tool_export_rust(&self, args: &Value) -> Result<Value, String> {
        let write = args.get("write").and_then(Value::as_bool).unwrap_or(true);
        let project = self.open_project()?;
        let files = generate_generated_files(&project.components, &project.tokens);
        if write {
            let dir = project.root.join("src").join("generated");
            write_generated_files(&dir, &files)
                .map_err(|err| format!("Could not write generated Rust files: {err}"))?;
            let names: Vec<String> = files
                .iter()
                .map(|file| format!("src/generated/{}", file.path))
                .collect();
            Ok(json!({
                "written": true,
                "directory": dir.to_string_lossy(),
                "files": names,
                "component_count": project.components.len(),
            }))
        } else {
            let sources: Vec<Value> = files
                .iter()
                .map(|file| {
                    json!({
                        "path": format!("src/generated/{}", file.path),
                        "contents": file.contents,
                    })
                })
                .collect();
            Ok(json!({
                "written": false,
                "files": sources,
                "component_count": project.components.len(),
            }))
        }
    }

    fn tool_validate_project(&self) -> Result<Value, String> {
        let project = self.open_project()?;
        let issues = validate_project(&project.components, &project.tokens);
        let errors = error_count(&issues);
        let warnings = warning_count(&issues);
        Ok(json!({
            "ok": errors == 0,
            "errors": errors,
            "warnings": warnings,
            "issues": issues,
            "component_count": project.components.len(),
        }))
    }

    /// Handle a parsed JSON-RPC request. Returns `None` for notifications.
    pub fn handle_request(&self, request: JsonRpcRequest) -> Option<JsonRpcResponse> {
        let id = request.id.clone();
        if id.is_none() && request.method.starts_with("notifications/") {
            return None;
        }
        let outcome: Result<Value, (i32, String, Option<Value>)> = match request.method.as_str() {
            "initialize" => Ok(json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
                "instructions": "GPUI Forge project tools. Use list_components/get_component/get_tokens to inspect the design, apply_patch for typed IR edits, export_rust to emit gpui-kit Rust, and validate_project to check schema and accessibility."
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(Self::tool_list()),
            "tools/call" => {
                let tool_name = request
                    .params
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if tool_name.is_empty() {
                    Err(((-32602), "Invalid params: missing tool `name`.".to_string(), None))
                } else {
                    let arguments = request
                        .params
                        .get("arguments")
                        .cloned()
                        .unwrap_or_else(|| json!({}));
                    tracing::debug!(tool = tool_name, "MCP tools/call");
                    match self.call_tool(tool_name, &arguments) {
                        Ok(value) => {
                            let text = match &value {
                                Value::String(text) => text.clone(),
                                other => serde_json::to_string_pretty(other)
                                    .unwrap_or_else(|_| other.to_string()),
                            };
                            Ok(json!({
                                "content": [{ "type": "text", "text": text }],
                                "isError": false,
                                "structuredContent": value,
                            }))
                        }
                        Err(message) => Ok(json!({
                            "content": [{ "type": "text", "text": message }],
                            "isError": true,
                        })),
                    }
                }
            }
            other => Err((-32601, format!("Method not found: {other}"), None)),
        };
        let id = id?;
        Some(match outcome {
            Ok(result) => JsonRpcResponse::ok(id, result),
            Err((code, message, data)) => JsonRpcResponse::err(id, code, message, data),
        })
    }

    /// Handle one newline-delimited JSON-RPC line and return the response line.
    pub fn handle_line(&self, line: &str) -> Option<String> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }
        let request: JsonRpcRequest = match serde_json::from_str(trimmed) {
            Ok(request) => request,
            Err(err) => {
                let response =
                    JsonRpcResponse::err(Value::Null, -32700, format!("Parse error: {err}"), None);
                return Some(serde_json::to_string(&response).unwrap_or_default());
            }
        };
        let response = self.handle_request(request)?;
        Some(serde_json::to_string(&response).unwrap_or_else(|_| {
            "{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{\"code\":-32603,\"message\":\"failed to serialize response\"}}".to_string()
        }))
    }

    /// Run the blocking stdio loop (newline-delimited JSON-RPC 2.0).
    pub fn serve_stdio(&self) -> std::io::Result<()> {
        let stdin = std::io::stdin();
        let stdout = std::io::stdout();
        let mut out = stdout.lock();
        for line in stdin.lock().lines() {
            let line = line?;
            if let Some(response) = self.handle_line(&line) {
                writeln!(out, "{response}")?;
                out.flush()?;
            }
        }
        Ok(())
    }
}

fn required_str(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("Missing required argument `{key}`."))
}

fn sanitize_label(input: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch == ' ' || ch == '-' || ch == '_' {
            out.push('-');
        }
        if out.len() >= 40 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "patch".to_string()
    } else {
        trimmed
    }
}

/// Convenience helper to run a server on stdin/stdout for a project folder.
pub fn serve_stdio(project_root: impl Into<PathBuf>) -> std::io::Result<()> {
    McpServer::new(project_root).serve_stdio()
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::patch::PatchOp;
    use forge_core::templates;
    use forge_core::NodeKind;

    fn temp_project(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gpui-forge-mcp-{label}-{}",
            Uuid::new_v4().simple()
        ));
        let template = templates::default_project();
        Project::create(
            &dir,
            &template.name,
            &template.description,
            template.tokens.clone(),
            template.viewport,
            template.components.clone(),
        )
        .expect("create temp project");
        dir
    }

    fn call_tool(server: &McpServer, name: &str, args: Value) -> Value {
        let request: JsonRpcRequest = serde_json::from_value(json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": { "name": name, "arguments": args }
        }))
        .unwrap();
        let response = server.handle_request(request).expect("response");
        assert!(response.error.is_none(), "unexpected error: {:?}", response.error);
        response.result.unwrap()
    }

    fn tool_text(result: &Value) -> String {
        result["content"][0]["text"].as_str().unwrap().to_string()
    }

    #[test]
    fn initialize_and_tools_list() {
        let root = temp_project("init");
        let server = McpServer::new(&root);

        let init = server
            .handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#)
            .unwrap();
        let init: Value = serde_json::from_str(&init).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "gpui-forge");
        assert_eq!(init["result"]["protocolVersion"], PROTOCOL_VERSION);
        assert!(init["result"]["capabilities"]["tools"].is_object());

        // Notifications produce no response line.
        assert!(
            server
                .handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
                .is_none()
        );

        let list = server
            .handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#)
            .unwrap();
        let list: Value = serde_json::from_str(&list).unwrap();
        let names: Vec<&str> = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        for expected in [
            "list_components",
            "get_component",
            "get_tokens",
            "apply_patch",
            "export_rust",
            "validate_project",
        ] {
            assert!(names.contains(&expected), "missing tool {expected}: {names:?}");
        }

        let ping = server
            .handle_line(r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#)
            .unwrap();
        let ping: Value = serde_json::from_str(&ping).unwrap();
        assert_eq!(ping["result"], json!({}));

        let unknown = server
            .handle_line(r#"{"jsonrpc":"2.0","id":4,"method":"does/not/exist"}"#)
            .unwrap();
        let unknown: Value = serde_json::from_str(&unknown).unwrap();
        assert_eq!(unknown["error"]["code"], -32601);

        let parse_error = server.handle_line("not json").unwrap();
        let parse_error: Value = serde_json::from_str(&parse_error).unwrap();
        assert_eq!(parse_error["error"]["code"], -32700);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn list_and_get_component_and_tokens() {
        let root = temp_project("read");
        let server = McpServer::new(&root);

        let listed = call_tool(&server, "list_components", json!({}));
        assert_eq!(listed["isError"], false);
        let payload: Value = serde_json::from_str(&tool_text(&listed)).unwrap();
        let names: Vec<&str> = payload["components"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["name"].as_str().unwrap())
            .collect();
        assert!(names.contains(&"Dashboard"));
        assert!(names.contains(&"StatusBadge"));

        let fetched = call_tool(&server, "get_component", json!({ "name": "Dashboard" }));
        assert_eq!(fetched["isError"], false);
        let payload: Value = serde_json::from_str(&tool_text(&fetched)).unwrap();
        assert_eq!(payload["component"]["name"], "Dashboard");
        assert!(payload["component"]["root"]["children"].is_array());

        let missing = call_tool(&server, "get_component", json!({ "name": "Nope" }));
        assert_eq!(missing["isError"], true);
        assert!(tool_text(&missing).contains("was not found"));

        let tokens = call_tool(&server, "get_tokens", json!({}));
        assert_eq!(tokens["isError"], false);
        let payload: Value = serde_json::from_str(&tool_text(&tokens)).unwrap();
        assert!(payload["tokens"]["light"]["bg.surface"].is_string());
        assert!(payload["tokens"]["spacing"].is_object());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn apply_patch_updates_files_and_rolls_back_on_error() {
        let root = temp_project("patch");
        let server = McpServer::new(&root);

        // Find the refresh button in Dashboard.
        let fetched = call_tool(&server, "get_component", json!({ "name": "Dashboard" }));
        let payload: Value = serde_json::from_str(&tool_text(&fetched)).unwrap();
        let doc: forge_core::ComponentDoc =
            serde_json::from_value(payload["component"].clone()).unwrap();
        let mut button_id = None;
        doc.root.walk(&mut |node: &forge_core::Node, _depth: usize| {
            if node.name == "refresh_button" {
                button_id = Some(node.id);
            }
        });
        let button_id = button_id.expect("refresh button");

        let result = call_tool(
            &server,
            "apply_patch",
            json!({
                "component": "Dashboard",
                "summary": "Rename refresh button",
                "ops": [ { "op": "update_props", "node_id": button_id, "props": { "label": "Sync now" } } ]
            }),
        );
        assert_eq!(result["isError"], false, "{}", tool_text(&result));
        let applied: Value = serde_json::from_str(&tool_text(&result)).unwrap();
        assert_eq!(applied["applied_ops"], 1);
        assert_eq!(applied["tokens_updated"], false);
        assert!(applied["snapshot"].as_str().unwrap().contains(".gpui-forge/history"));

        // Persisted on disk and visible through a fresh Project::open.
        let project = Project::open(&root).unwrap();
        let dashboard = project
            .components
            .iter()
            .find(|c| c.name == "Dashboard")
            .unwrap();
        let refresh = dashboard
            .find_node(button_id)
            .expect("button still present");
        assert_eq!(refresh.props.label, "Sync now");

        // Invalid patch must fail loudly and leave disk untouched.
        let bad = call_tool(
            &server,
            "apply_patch",
            json!({
                "component": "Dashboard",
                "ops": [ { "op": "update_props", "node_id": button_id, "props": { "not_a_prop": 1 } } ]
            }),
        );
        assert_eq!(bad["isError"], true);
        assert!(tool_text(&bad).contains("rejected"));
        let project = Project::open(&root).unwrap();
        let dashboard = project
            .components
            .iter()
            .find(|c| c.name == "Dashboard")
            .unwrap();
        assert_eq!(dashboard.find_node(button_id).unwrap().props.label, "Sync now");

        // Token patch persists tokens/default.tokens.json.
        let tokens = call_tool(
            &server,
            "apply_patch",
            json!({
                "component": "Dashboard",
                "summary": "Tweak accent",
                "ops": [ { "op": "update_token", "patch": { "light": { "accent.default": "#2563eb" } } } ]
            }),
        );
        assert_eq!(tokens["isError"], false, "{}", tool_text(&tokens));
        let payload: Value = serde_json::from_str(&tool_text(&tokens)).unwrap();
        assert_eq!(payload["tokens_updated"], true);
        let project = Project::open(&root).unwrap();
        assert_eq!(project.tokens.light.get("accent.default"), Some("#2563eb"));

        // Typed ops deserialize consistently with the core PatchOp enum.
        let _: PatchOp =
            serde_json::from_value(json!({ "op": "update_node_meta", "node_id": button_id, "visible": true }))
                .unwrap();
        let _ = NodeKind::Button;

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn export_rust_writes_modules_and_validates_project() {
        let root = temp_project("export");
        let server = McpServer::new(&root);

        let validation = call_tool(&server, "validate_project", json!({}));
        assert_eq!(validation["isError"], false);
        let payload: Value = serde_json::from_str(&tool_text(&validation)).unwrap();
        assert_eq!(payload["ok"], true, "validation payload: {payload}");

        let exported = call_tool(&server, "export_rust", json!({ "write": true }));
        assert_eq!(exported["isError"], false, "{}", tool_text(&exported));
        let payload: Value = serde_json::from_str(&tool_text(&exported)).unwrap();
        assert_eq!(payload["written"], true);
        let files: Vec<&str> = payload["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f.as_str().unwrap())
            .collect();
        assert!(files.contains(&"src/generated/theme.rs"));
        assert!(files.contains(&"src/generated/dashboard.rs"));
        assert!(files.contains(&"src/generated/status_badge.rs"));
        assert!(files.contains(&"src/generated/mod.rs"));

        let dashboard = std::fs::read_to_string(root.join("src/generated/dashboard.rs")).unwrap();
        assert!(dashboard.contains("impl Render for Dashboard"));
        assert!(!dashboard.contains("todo!("));
        let theme = std::fs::read_to_string(root.join("src/generated/theme.rs")).unwrap();
        assert!(theme.contains("pub fn apply(cx: &mut App)"));

        // Read-only export returns source contents.
        let preview = call_tool(&server, "export_rust", json!({ "write": false }));
        let payload: Value = serde_json::from_str(&tool_text(&preview)).unwrap();
        assert_eq!(payload["written"], false);
        assert!(payload["files"].as_array().unwrap().len() >= 4);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sanitize_label_and_missing_args() {
        assert_eq!(sanitize_label("Rename Refresh Button!"), "rename-refresh-button");
        assert_eq!(sanitize_label("///"), "patch");

        let root = temp_project("args");
        let server = McpServer::new(&root);
        let bad = call_tool(&server, "apply_patch", json!({ "component": "Dashboard" }));
        assert_eq!(bad["isError"], true);
        assert!(tool_text(&bad).contains("ops"));
        let unknown = call_tool(&server, "teleport", json!({}));
        assert_eq!(unknown["isError"], true);
        assert!(tool_text(&unknown).contains("Unknown tool"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
