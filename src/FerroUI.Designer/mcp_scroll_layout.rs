use super::{node_id, schema as s};
use crate::DesignerSession;
use serde_json::{Value, json};

pub const SCROLL_LAYOUT: &str = "designer_scroll_layout";

pub(super) fn tool() -> Value {
    s::tool(
        SCROLL_LAYOUT,
        "Inspect the native ScrollViewer owning an authored control, including its measured viewport, content extent, offset, overflow, and scrollbar policies.",
        s::object(json!({"node":s::id()}), &["node"]),
        false,
    )
}

pub(super) fn call(session: &DesignerSession, args: &Value) -> Result<Value, String> {
    serde_json::to_value(session.scroll_layout_model(node_id(args, "node")?)?)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "mcp_scroll_layout_tests.rs"]
mod tests;
