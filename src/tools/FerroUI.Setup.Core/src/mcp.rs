//! MCP (Model Context Protocol) JSON-RPC 2.0 tool schemas and handlers.
//!
//! Used by both:
//! - `ferroui mcp` (standalone zero-GUI stdio JSON-RPC 2.0 server in `ferroui-cli`)
//! - `ferroui-mcp`'s `SetupToolsServiceProvider` (optional `setup-tools` feature)
//!
//! Exposes:
//! - `ferroui_doctor` (`readOnlyHint: true`) — structured JSON environment diagnostics
//! - `ferroui_config_get` (`readOnlyHint: true`) — secret-free global CLI configuration lookup
//! - `ferroui_setup_plan` (`readOnlyHint: true`) — dry-run remediation plan preview
//! - `ferroui_init` (`readOnlyHint: false`, requires write permission) — deterministic project scaffolding

use crate::config::GlobalConfig;
use crate::env::ProbeEnv;
use crate::probes::{run_doctor, DoctorOptions, RendererKind, TargetFilter};
use crate::remediation::collect_plans;
use crate::scaffold::{scaffold_project, DependencyMode, InitOptions, TemplateKind, ThemeKind};
use serde_json::{json, Value};
use std::path::PathBuf;

/// Canonical MCP tool definitions with strict JSON schemas (`additionalProperties: false`)
/// and read-only annotations.
pub fn mcp_tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "ferroui_doctor",
            "description": "Diagnose local FerroUI development environment (Rust toolchain, desktop/mobile/WASM targets, renderers, cross-compile, signing). Read-only; never mutates system state.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "targets": {
                        "type": "array",
                        "items": {
                            "type": "string",
                            "enum": ["all", "desktop", "macos", "windows", "linux", "ios", "android", "browser", "headless"]
                        },
                        "description": "Target platforms to inspect (defaults to host desktop + workspace-detected targets)."
                    },
                    "renderer": {
                        "type": "string",
                        "enum": ["skia", "vello", "vello-hybrid", "vello-gpu", "progpu", "progpu-rust", "quartz", "d2d"],
                        "description": "Optional renderer backend to check."
                    },
                    "interop": { "type": "boolean", "description": "Check C ABI / .NET / Go / Python interop toolchains." },
                    "cross": { "type": "boolean", "description": "Check Docker/Podman/Zig cross-compilation tools." },
                    "signing": { "type": "boolean", "description": "Check configured OS code-signing tools and identities." },
                    "strict": { "type": "boolean", "description": "Treat warnings as failures in summary.ok." }
                }
            },
            "annotations": {
                "readOnlyHint": true,
                "destructiveHint": false,
                "idempotentHint": true
            }
        }),
        json!({
            "name": "ferroui_setup_plan",
            "description": "Compute a dry-run remediation plan for failing FerroUI environment checks without executing any commands.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "targets": {
                        "type": "array",
                        "items": {
                            "type": "string",
                            "enum": ["all", "desktop", "macos", "windows", "linux", "ios", "android", "browser", "headless"]
                        }
                    },
                    "include_warnings": { "type": "boolean" }
                }
            },
            "annotations": {
                "readOnlyHint": true,
                "destructiveHint": false,
                "idempotentHint": true
            }
        }),
        json!({
            "name": "ferroui_config_get",
            "description": "Read global FerroUI CLI configuration defaults (never returns secrets).",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "key": {
                        "type": "string",
                        "description": "Optional dotted key (e.g. `defaults.theme`). Omit to list all keys."
                    }
                }
            },
            "annotations": {
                "readOnlyHint": true,
                "destructiveHint": false,
                "idempotentHint": true
            }
        }),
        json!({
            "name": "ferroui_init",
            "description": "Scaffold a new FerroUI project deterministically using official templates and global defaults. Requires write permission.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["name", "destination"],
                "properties": {
                    "name": { "type": "string", "description": "Project/crate name (ASCII letters, digits, `-`, `_`)." },
                    "destination": { "type": "string", "description": "Target directory path for the new project (must not be non-empty)." },
                    "template": {
                        "type": "string",
                        "enum": ["rsx", "builders", "declarative", "xaml-mvvm", "app", "xaml-codebehind", "app-codebehind", "cross-platform", "control-lib", "control-library"]
                    },
                    "theme": {
                        "type": "string",
                        "enum": ["fluent", "winui3", "material3", "macos26", "simple"]
                    },
                    "renderer": {
                        "type": "string",
                        "enum": ["skia", "vello", "vello-hybrid", "vello-gpu", "progpu", "progpu-rust", "quartz", "d2d"]
                    },
                    "mode": {
                        "type": "string",
                        "enum": ["crates", "submodule"]
                    },
                    "no_git": { "type": "boolean" }
                }
            },
            "annotations": {
                "readOnlyHint": false,
                "destructiveHint": false,
                "idempotentHint": false
            }
        }),
    ]
}

/// Validate arguments strictly against the MCP tool definition schema.
pub fn validate_mcp_tool_args(name: &str, args: &Value) -> Result<(), String> {
    let tools = mcp_tool_definitions();
    let def = tools
        .iter()
        .find(|t| t["name"] == name)
        .ok_or_else(|| format!("unknown MCP tool: `{name}`"))?;
    let obj = args
        .as_object()
        .ok_or_else(|| "tool arguments must be a JSON object".to_string())?;
    let schema = &def["inputSchema"];

    if let Some(req) = schema["required"].as_array() {
        for r in req.iter().filter_map(Value::as_str) {
            if !obj.contains_key(r) {
                return Err(format!("missing required argument `{r}`"));
            }
        }
    }
    if schema["additionalProperties"] == false {
        for k in obj.keys() {
            if schema["properties"].get(k).is_none() {
                return Err(format!("unknown argument `{k}` for tool `{name}`"));
            }
        }
    }

    if name == "ferroui_init" {
        let proj = obj
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| "`name` must be a string".to_string())?;
        crate::scaffold::validate_project_name(proj)?;
        let dest = obj
            .get("destination")
            .and_then(Value::as_str)
            .ok_or_else(|| "`destination` must be a string".to_string())?;
        if dest.trim().is_empty() {
            return Err("`destination` must not be empty".into());
        }
    }
    Ok(())
}

/// Execute an MCP tool call with explicit read-only / write safeguard.
pub fn execute_mcp_tool(
    name: &str,
    args: &Value,
    env: &dyn ProbeEnv,
    config: &GlobalConfig,
    allow_writes: bool,
) -> Result<Value, String> {
    validate_mcp_tool_args(name, args)?;
    let obj = args.as_object().expect("validated object");

    match name {
        "ferroui_doctor" => {
            let mut targets = Vec::new();
            if let Some(arr) = obj.get("targets").and_then(Value::as_array) {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        targets.push(TargetFilter::parse(s)?);
                    }
                }
            }
            let mut renderers = Vec::new();
            if let Some(r) = obj.get("renderer").and_then(Value::as_str) {
                renderers.push(RendererKind::parse(r)?);
            }
            let opts = DoctorOptions {
                targets,
                renderers,
                check_interop: obj.get("interop").and_then(Value::as_bool).unwrap_or(false),
                check_cross: obj.get("cross").and_then(Value::as_bool).unwrap_or(false),
                check_signing: obj.get("signing").and_then(Value::as_bool).unwrap_or(false),
                strict: obj.get("strict").and_then(Value::as_bool).unwrap_or(false),
                ..DoctorOptions::default()
            };
            let report = run_doctor(env, config, &opts);
            serde_json::to_value(report).map_err(|e| format!("serialization error: {e}"))
        }
        "ferroui_setup_plan" => {
            let mut targets = Vec::new();
            if let Some(arr) = obj.get("targets").and_then(Value::as_array) {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        targets.push(TargetFilter::parse(s)?);
                    }
                }
            }
            let include_warnings = obj
                .get("include_warnings")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let report = run_doctor(
                env,
                config,
                &DoctorOptions { targets, ..DoctorOptions::default() },
            );
            let plans = collect_plans(&report, include_warnings);
            serde_json::to_value(json!({
                "summary": report.summary,
                "plans": plans,
            }))
            .map_err(|e| format!("serialization error: {e}"))
        }
        "ferroui_config_get" => {
            if let Some(key) = obj.get("key").and_then(Value::as_str) {
                Ok(json!({
                    "key": key,
                    "value": config.get_key(key),
                }))
            } else {
                let mut map = serde_json::Map::new();
                for (k, v) in config.list_entries() {
                    map.insert(k, Value::String(v));
                }
                Ok(Value::Object(map))
            }
        }
        "ferroui_init" => {
            if !allow_writes {
                return Err(
                    "ferroui_init requires write permission (`--allow-write` on `ferroui mcp` or `allow_property_writes` in `ferroui-mcp`)"
                        .into(),
                );
            }
            let proj_name = obj["name"].as_str().unwrap().to_string();
            let dest = PathBuf::from(obj["destination"].as_str().unwrap());
            let template = match obj.get("template").and_then(Value::as_str) {
                Some(t) => TemplateKind::parse(t)?,
                None => TemplateKind::parse(&config.defaults.template).unwrap_or(TemplateKind::Rsx),
            };
            let theme = match obj.get("theme").and_then(Value::as_str) {
                Some(t) => ThemeKind::parse(t)?,
                None => ThemeKind::parse(&config.defaults.theme).unwrap_or(ThemeKind::Fluent),
            };
            let renderer = match obj.get("renderer").and_then(Value::as_str) {
                Some(r) => RendererKind::parse(r)?,
                None => RendererKind::parse(&config.defaults.renderer).unwrap_or(RendererKind::Skia),
            };
            let mode = match obj.get("mode").and_then(Value::as_str) {
                Some(m) => DependencyMode::parse(m)?,
                None => DependencyMode::parse(&config.defaults.dependency_mode)
                    .unwrap_or(DependencyMode::Crates),
            };
            let no_git = obj.get("no_git").and_then(Value::as_bool).unwrap_or(true);

            let res = scaffold_project(
                &InitOptions {
                    name: proj_name,
                    destination: dest,
                    template,
                    theme,
                    renderer,
                    mode,
                    no_git,
                    ferroui_source_dir: None,
                    ferroui_version: None,
                },
                config,
            )?;
            serde_json::to_value(res).map_err(|e| format!("serialization error: {e}"))
        }
        other => Err(format!("unknown MCP tool: `{other}`")),
    }
}

/// Handle a single MCP JSON-RPC 2.0 request message (used by `ferroui mcp` stdio transport).
pub fn handle_jsonrpc_message(
    msg: &Value,
    env: &dyn ProbeEnv,
    config: &GlobalConfig,
    allow_writes: bool,
) -> Option<Value> {
    let method = msg.get("method").and_then(Value::as_str)?;
    let id = msg.get("id").cloned();

    // JSON-RPC notifications have no `id` and expect no response.
    if id.is_none() {
        return None;
    }
    let id = id.unwrap();

    match method {
        "initialize" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2025-03-26",
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "ferroui-cli-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }
        })),
        "ping" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        })),
        "tools/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "tools": mcp_tool_definitions()
            }
        })),
        "tools/call" => {
            let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
            let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match execute_mcp_tool(tool_name, &args, env, config, allow_writes) {
                Ok(result_val) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{
                            "type": "text",
                            "text": serde_json::to_string_pretty(&result_val).unwrap_or_default()
                        }],
                        "structuredContent": result_val,
                        "isError": false
                    }
                })),
                Err(err) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{
                            "type": "text",
                            "text": err
                        }],
                        "isError": true
                    }
                })),
            }
        }
        other => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {
                "code": -32601,
                "message": format!("Method not found: {other}")
            }
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::MockProbeEnv;

    #[test]
    fn mcp_enforces_read_only_safeguards_and_strict_schemas() {
        let env = MockProbeEnv::new("macos", "aarch64")
            .with_cmd("rustc", &["--version"], 0, "rustc 1.101.0", "")
            .with_cmd("cargo", &["--version"], 0, "cargo 1.101.0", "");
        let cfg = GlobalConfig::default();

        // Unknown extra property rejected
        assert!(validate_mcp_tool_args("ferroui_doctor", &json!({"bogus": true})).is_err());

        // Read-only ferroui_doctor succeeds without write permission
        let doc = execute_mcp_tool("ferroui_doctor", &json!({}), &env, &cfg, false).unwrap();
        assert_eq!(doc["schema_version"], 1);

        // Mutating ferroui_init rejected when allow_writes == false
        let tmp = std::env::temp_dir().join(format!("ferroui-mcp-init-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let init_args = json!({
            "name": "mcp-app",
            "destination": tmp.display().to_string(),
            "template": "rsx",
            "no_git": true
        });
        assert!(execute_mcp_tool("ferroui_init", &init_args, &env, &cfg, false).is_err());
        assert!(!tmp.exists());

        // Allowed when allow_writes == true
        let ok = execute_mcp_tool("ferroui_init", &init_args, &env, &cfg, true).unwrap();
        assert_eq!(ok["project_name"], "mcp-app");
        assert!(tmp.join("Cargo.toml").is_file());
        let _ = std::fs::remove_dir_all(&tmp);

        // JSON-RPC initialize & tools/list smoke
        let list = handle_jsonrpc_message(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}),
            &env,
            &cfg,
            false,
        )
        .unwrap();
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 4);
    }
}
