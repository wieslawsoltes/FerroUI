//! Tool contracts shared by transports. Validation happens before any UI operation.
use serde_json::{json, Value};

pub fn tools() -> Vec<Value> {
    let id = json!({"type":"integer","minimum":1});
    let string = json!({"type":"string"});
    let strings = json!({"type":"array","items":{"type":"string"},"maxItems":128});
    let mut out = Vec::new();
    let mut add = |name: &str,
                   description: &str,
                   properties: Value,
                   required: &[&str],
                   write: bool| {
        out.push(json!({"name":name,"description":description,"inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},"annotations":{"readOnlyHint":!write,"destructiveHint":write,"openWorldHint":false}}));
    };
    add(
        "list_windows",
        "List live application windows and their node IDs.",
        json!({}),
        &[],
        false,
    );
    add(
        "get_tree",
        "Snapshot a visual, logical, combined (unified visual+logical with parent/source metadata), or automation tree. Omit node_id for all windows. Depth defaults to 8; at most 10000 nodes.",
        json!({
            "node_id": id,
            "tree": { "enum": ["visual", "logical", "combined", "automation"] },
            "depth": { "type": "integer", "minimum": 0, "maximum": 64 },
            "properties": strings,
            "include_source": { "type": "boolean" },
            "include_bounds": { "type": "boolean" }
        }),
        &[],
        false,
    );
    add("get_element_at", "List native visual hits, front to back, at coordinates relative to the supplied window.", json!({"node_id":id,"x":{"type":"number"},"y":{"type":"number"}}), &["node_id", "x", "y"], false);
    add("get_source", "Read a live element's XAML or RSX location and source fingerprint when available. RSX includes its invocation and a one-based Unicode scalar column. Returns null when the element has no source location.", json!({"node_id":id}), &["node_id"], false);
    add("get_layout_sample", "Read a live element's native logical layout boxes, effective visibility, property origins, and recorded source in one sample relative to the selected window. Use node_id from get_tree and window_id from list_windows.", json!({"node_id":id,"window_id":id}), &["node_id", "window_id"], false);
    add(
        "get_computed_bounds",
        "Read computed local, window-space, and physical-pixel boxes (content/padding/border/margin), DPI scale, margin/padding/border thicknesses, affine transform matrix, and layout validity for any live visual node.",
        json!({"node_id":id,"window_id":id}),
        &["node_id"],
        false,
    );
    add(
        "get_style_origins",
        "Read every applied style, theme, template, and local frame with XAML/RSX source locations, per-property effective origins, contributor precedence cascades, and inherited ancestor styles.",
        json!({
            "node_id": id,
            "properties": strings,
            "include_inactive": { "type": "boolean" },
            "include_inherited": { "type": "boolean" }
        }),
        &["node_id"],
        false,
    );
    add("get_template_sources", "List the selected element's effective control, item and cell templates. An authored location is returned when the app has verified source evidence.", json!({"node_id":id}), &["node_id"], false);
    let search = json!({"node_id":id,"selector":string,"type":string,"name":string,"automation_id":string,"text":string,"limit":{"type":"integer","minimum":1,"maximum":10000}});
    add("find_elements", "Find elements by combined filters. Text is a substring; other fields are exact. Selectors use FerroUI syntax.", search.clone(), &[], false);
    add(
        "get_properties",
        "Read registered properties, types, read-only flags and effective value priorities.",
        json!({"node_id":id,"properties":strings}),
        &["node_id"],
        false,
    );
    add(
        "get_property_trace",
        "Explain the effective value of one live property using its native precedence, current override, animation base, and applied style, theme and inherited contributors.",
        json!({"node_id":id,"property":{"type":"string","minLength":1,"maxLength":256}}),
        &["node_id", "property"],
        false,
    );
    add("set_property", "Set a local property value using the framework converters, or clear it. Requires allow_property_writes.", json!({"node_id":id,"property":string,"value":{"type":["boolean","number","string","null"]},"clear":{"type":"boolean"}}), &["node_id","property"], true);
    add(
        "get_styles",
        "Read applied style/theme/template/local frames, origins, active states, priorities, source locations, and setters.",
        json!({"node_id":id}),
        &["node_id"],
        false,
    );
    add(
        "get_resources",
        "Look up resource keys through the node's resource scope, or list its local dictionary.",
        json!({"node_id":id,"keys":strings}),
        &["node_id"],
        false,
    );
    add(
        "click",
        "Inject pointer move, down and up at the node's center or local x/y. Requires allow_input.",
        json!({"node_id":id,"x":{"type":"number"},"y":{"type":"number"},"button":{"enum":["left","right","middle"]}}),
        &["node_id"],
        true,
    );
    add(
        "type_text",
        "Focus the node and inject text through the input manager. Requires allow_input.",
        json!({"node_id":id,"text":string}),
        &["node_id", "text"],
        true,
    );
    add(
        "press_key",
        "Focus the node and inject a key gesture (e.g. Ctrl+A, Tab, Return). Requires allow_input.",
        json!({"node_id":id,"key":string}),
        &["node_id", "key"],
        true,
    );
    add(
        "window_keyboard",
        "Focus or type in the specified window. Tab and Shift+Tab use its native tab order. Returns the focused control's name and role or null. Requires allow_input.",
        json!({"node_id":id,"input":super::keyboard::keyboard_schema()}),
        &["node_id", "input"],
        true,
    );
    add(
        "scroll",
        "Inject a wheel event at the node center or local x/y. Deltas are wheel units. Requires allow_input.",
        json!({"node_id":id,"x":{"type":"number"},"y":{"type":"number"},"delta_x":{"type":"number"},"delta_y":{"type":"number"}}),
        &["node_id", "delta_y"],
        true,
    );
    add(
        "simulate_input",
        "Inject simulated pointer, pointer_leave, drag, wheel, keyboard, text, touch, frame-pump, or batched multi-step sequence input natively via ferroui-headless (falling back to platform raw input on non-headless windows). Requires allow_input.",
        json!({
            "node_id": id,
            "action": {
                "enum": [
                    "pointer_move", "pointer_leave", "pointer_down", "pointer_up", "click", "double_click",
                    "drag", "wheel", "scroll", "key_down", "key_up", "key_press", "text",
                    "touch_down", "touch_move", "touch_up", "touch_cancel", "pump_frame", "sequence"
                ]
            },
            "x": { "type": "number" },
            "y": { "type": "number" },
            "to_x": { "type": "number" },
            "to_y": { "type": "number" },
            "steps": { "type": "integer", "minimum": 1, "maximum": 64 },
            "sequence": { "type": "array", "items": { "type": "object" }, "maxItems": 64 },
            "button": { "enum": ["left", "right", "middle", "xbutton1", "xbutton2"] },
            "delta_x": { "type": "number" },
            "delta_y": { "type": "number" },
            "key": string,
            "key_symbol": string,
            "text": string,
            "touch_id": { "type": "integer", "minimum": 0 },
            "modifiers": { "type": ["array", "string"], "items": { "type": "string" } },
            "window_coordinates": { "type": "boolean" },
            "pump_frame": { "type": "boolean" },
            "frames": { "type": "integer", "minimum": 1, "maximum": 16 },
            "update_layout": { "type": "boolean" }
        }),
        &["action"],
        true,
    );
    add("invoke_pattern", "Use an automation provider. Requires allow_input; set_value also requires allow_property_writes.", json!({"node_id":id,"pattern":{"enum":["invoke","toggle","expand","collapse","select","add_to_selection","remove_from_selection","set_value"]},"value":string}), &["node_id","pattern"], true);
    add(
        "screenshot",
        "Render a node (or the first window) as PNG at scale 0.1–4, bounded to 16 megapixels.",
        json!({"node_id":id,"scale":{"type":"number","minimum":0.1,"maximum":4}}),
        &[],
        false,
    );
    add(
        "capture_framebuffer",
        "Capture the live ProGPU/compositor or headless framebuffer for a window or cropped child node, returning PNG, JPEG, or raw RGBA8 plus backend, pixel format, scale, frame number, and pixel hash.",
        json!({
            "node_id": id,
            "format": { "enum": ["png", "jpeg", "jpg", "rgba8"] },
            "quality": { "type": "integer", "minimum": 0, "maximum": 100 },
            "scale": { "type": "number", "minimum": 0.1, "maximum": 4 },
            "clip": { "type": "object" },
            "window_coordinates": { "type": "boolean" },
            "prefer_live": { "type": "boolean" },
            "allow_fallback": { "type": "boolean" },
            "pump_frame": { "type": "boolean" },
            "timeout_ms": { "type": "integer", "minimum": 50, "maximum": 10000 }
        }),
        &[],
        false,
    );
    let mut wait = search;
    wait.as_object_mut().unwrap().extend(json!({"condition":{"enum":["exists","absent","visible","enabled","property_equals"]},"property":string,"value":{},"timeout_ms":{"type":"integer","minimum":0,"maximum":60000}}).as_object().unwrap().clone());
    add("wait_for", "Wait without blocking the UI for matching elements and a condition (default exists), up to timeout_ms (default 5000).", wait, &[], false);
    add("get_logs", "Read the bounded diagnostic log, including binding errors and their authored source when available. Use after as a sequence cursor.", json!({"after":{"type":"integer","minimum":0}}), &[], false);
    add(
        "get_runtime_events",
        "Read the bounded stream of sequenced runtime and Designer Studio change notifications since the given cursor.",
        json!({
            "after": { "type": "integer", "minimum": 0 },
            "limit": { "type": "integer", "minimum": 1, "maximum": 1024 }
        }),
        &[],
        false,
    );
    add(
        "get_frame_stats",
        "Read observed rendered scene updates, update intervals and latest layout timing for each window.",
        json!({}),
        &[],
        false,
    );
    let objects_array = json!({"type":"array","items":{"type":"object"},"maxItems":128});
    add(
        "studio_document",
        "Read the active Designer Studio document metadata, revision, language, source, AST summary, and bidirectional runtime_node_id <-> source_id mapping.",
        json!({
            "include_source": { "type": "boolean" },
            "include_ast": { "type": "boolean" },
            "include_bindings": { "type": "boolean" },
            "include_diagnostics": { "type": "boolean" }
        }),
        &[],
        false,
    );
    add(
        "studio_history",
        "Inspect the complete undo/redo history stacks, transaction sequence numbers, labels, and revision of the active Designer Studio document.",
        json!({
            "limit": { "type": "integer", "minimum": 1, "maximum": 256 }
        }),
        &[],
        false,
    );
    add(
        "studio_diff_runtime",
        "Diff live runtime property overrides on mapped preview controls against the active Designer Studio document without mutating it, returning structured edits and a unified diff preview.",
        json!({
            "node_id": id,
            "source_id": id,
            "include_unchanged": { "type": "boolean" }
        }),
        &[],
        false,
    );
    add(
        "studio_apply_diff",
        "Apply (or dry-run preview) transactional diffs into the active Designer Studio document with full undo history. Supports semantic operations (by source_id, runtime_node_id, or name), raw edits, UTF-8 text patches, unified diffs, or harvesting live runtime diffs (from_runtime=true). Requires allow_property_writes unless dry_run is true.",
        json!({
            "label": string,
            "expected_revision": { "type": "integer", "minimum": 0 },
            "dry_run": { "type": "boolean" },
            "operations": objects_array.clone(),
            "edits": objects_array.clone(),
            "patches": objects_array,
            "unified_diff": { "type": "string", "maxLength": 524288 },
            "from_runtime": { "type": "boolean" },
            "node_id": id,
            "source_id": id
        }),
        &[],
        true,
    );
    add(
        "studio_undo",
        "Undo one or more transactions in the active Designer Studio document and refresh its live preview. Requires allow_property_writes.",
        json!({
            "steps": { "type": "integer", "minimum": 1, "maximum": 256 },
            "expected_revision": { "type": "integer", "minimum": 0 }
        }),
        &[],
        true,
    );
    add(
        "studio_redo",
        "Redo one or more transactions in the active Designer Studio document and refresh its live preview. Requires allow_property_writes.",
        json!({
            "steps": { "type": "integer", "minimum": 1, "maximum": 256 },
            "expected_revision": { "type": "integer", "minimum": 0 }
        }),
        &[],
        true,
    );
    if !cfg!(target_arch = "wasm32") {
        let profile = json!({"type":"integer","minimum":1});
        let duration = json!({"type":"integer","minimum":super::ui_profile::MIN_DURATION_MS,"maximum":super::ui_profile::MAX_DURATION_MS});
        add("start_ui_profile", "Record layout and declarative component work in one live window. Use its ID from list_windows. The capture ends after duration_ms and can be stopped early.",
            json!({"window_id":id,"duration_ms":duration}), &["window_id", "duration_ms"], false);
        add("get_ui_profile", "Read the current capture and its slowest controls and components. Pass profile_id to guard a specific capture. Use get_source on a reported live node_id.",
            json!({"profile_id":profile}), &[], false);
        add("stop_ui_profile", "End a specific profile early and read its final rows.",
            json!({"profile_id":profile}), &["profile_id"], false);
    }
    for tool in &mut out {
        if matches!(tool["name"].as_str(), Some("start_ui_profile" | "stop_ui_profile")) {
            tool["annotations"]["readOnlyHint"] = json!(false);
        }
    }
    out
}

pub fn validate(name: &str, args: &Value) -> Result<(), String> {
    let tool = tools()
        .into_iter()
        .find(|tool| tool["name"] == name)
        .ok_or_else(|| format!("Unknown tool: {name}"))?;
    let schema = &tool["inputSchema"];
    let args = args.as_object().ok_or("arguments must be an object")?;
    for required in schema["required"].as_array().unwrap() {
        if !args.contains_key(required.as_str().unwrap()) {
            return Err(format!("Missing argument: {required}"));
        }
    }
    for (key, value) in args {
        let spec = schema["properties"]
            .get(key)
            .ok_or_else(|| format!("Unknown argument: {key}"))?;
        let max_len = spec["maxLength"].as_u64().unwrap_or(65536) as usize;
        let max_items = spec["maxItems"].as_u64().unwrap_or(128) as usize;
        let item_type = spec["items"]["type"].as_str();
        // FerroLean: inspect_union_schema_blocks_object_and_oversize_string — validate scalar and union `"type"` specs.
        let matches_type = |ty: &str, v: &Value| match ty {
            "integer" => v.as_u64().is_some(),
            "number" => v.as_f64().is_some_and(f64::is_finite),
            "string" => v.as_str().is_some_and(|s| s.len() <= max_len),
            "boolean" => v.is_boolean(),
            "null" => v.is_null(),
            "object" => v.is_object(),
            "array" => v.as_array().is_some_and(|a| {
                a.len() <= max_items
                    && a.iter().all(|el| match item_type {
                        Some("object") => el.is_object(),
                        Some("integer") => el.as_u64().is_some(),
                        Some("number") => el.as_f64().is_some_and(f64::is_finite),
                        Some("boolean") => el.is_boolean(),
                        _ => el.as_str().is_some_and(|s| s.len() <= max_len),
                    })
            }),
            _ => true,
        };
        let valid = match &spec["type"] {
            Value::String(ty) => matches_type(ty, value),
            Value::Array(types) => types
                .iter()
                .filter_map(Value::as_str)
                .any(|ty| matches_type(ty, value)),
            _ => true,
        };
        if !valid {
            return Err(format!("Invalid type or size for {key}"));
        }
        if let Some(choices) = spec["enum"].as_array() {
            if !choices.contains(value) {
                return Err(format!("Invalid {key}: {value}"));
            }
        }
        if let Some(n) = value.as_f64() {
            if spec["minimum"].as_f64().is_some_and(|min| n < min)
                || spec["maximum"].as_f64().is_some_and(|max| n > max)
            {
                return Err(format!("{key} out of range"));
            }
        }
    }
    Ok(())
}
