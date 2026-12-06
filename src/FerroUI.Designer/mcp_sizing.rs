use super::{DesignerMcp, decode, ensure_revision, node_id, number, schema as s, state};
use crate::DesignerSession;
use crate::layout_source::plan_rust_layout_edit;
use crate::sizing::{SIZING_LABEL, SizingEdit};
use crate::sizing_context::SizeAxis;
use ferroui_designer_core::Edit;
use ferroui_designer_rsx::{RsxChildEdit, RsxProjection};
use ferroui_mcp::UiToolProvider;
use serde_json::{Value, json};

pub const SIZING: &str = "designer_sizing";
pub const SIZING_EDIT: &str = "designer_sizing_edit";

pub(super) fn handles(name: &str) -> bool {
    matches!(name, SIZING | SIZING_EDIT)
}

pub(super) fn tools() -> [Value; 2] {
    let axis = json!({"enum":["width","height"]});
    let value = json!({"type":"number","minimum":0});
    [
        s::tool(
            SIZING,
            "Inspect authored and measured width and height, native layout ownership, and applicable sizing modes and limits for an authored control.",
            s::object(json!({"node":s::id()}), &["node"]),
            false,
        ),
        s::actions(
            SIZING_EDIT,
            "Set a fixed, content, or fill mode on a single native layout axis or author a min/max limit. Null resets a local limit; expressions and property elements remain source-owned.",
            vec![
                s::action(
                    "set_mode",
                    json!({"node":s::id(),"axis":axis,"mode":{"enum":["fixed","fit_content","fill"]},"value":value}),
                    &["node", "axis", "mode"],
                    true,
                ),
                s::action(
                    "set_limit",
                    json!({"node":s::id(),"axis":axis,"limit":{"enum":["min","max"]},"value":s::nullable(value)}),
                    &["node", "axis", "limit", "value"],
                    true,
                ),
            ],
            true,
        ),
    ]
}

pub(super) fn call(
    session: &mut DesignerSession,
    name: &str,
    args: &Value,
) -> Result<Value, String> {
    let node = node_id(args, "node")?;
    if name == SIZING {
        return serde_json::to_value(session.sizing_model(node)?)
            .map_err(|error| error.to_string());
    }
    ensure_revision(session, args)?;
    let (axis, edit) = edit_args(args)?;
    session.apply_sizing(node, axis, edit)?;
    Ok(state(session))
}

fn edit_args(args: &Value) -> Result<(SizeAxis, SizingEdit), String> {
    let axis = decode(args, "axis")?;
    let value = args
        .get("value")
        .filter(|value| !value.is_null())
        .map(|_| number(args, "value"))
        .transpose()?;
    let edit = match args["action"].as_str() {
        Some("set_mode") => SizingEdit::SetMode {
            mode: decode(args, "mode")?,
            value,
        },
        Some("set_limit") => SizingEdit::SetLimit {
            limit: decode(args, "limit")?,
            value,
        },
        _ => return Err("Choose an axis sizing edit".into()),
    };
    Ok((axis, edit))
}

impl DesignerMcp {
    /// Include the accepted editor's Rust literals and expressions in the sizing model.
    pub fn sizing_rust_query(
        &self,
        args: &Value,
        source: &str,
        projection: &RsxProjection<'_>,
    ) -> Result<Value, String> {
        self.validate(SIZING, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        serde_json::to_value(
            session.sizing_model_with_source(node_id(args, "node")?, Some((source, projection)))?,
        )
        .map_err(|error| error.to_string())
    }

    /// Keep XAML source and undo ownership with the editor.
    pub fn sizing_source_plan(&self, args: &Value) -> Result<Vec<Edit>, String> {
        self.validate(SIZING_EDIT, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        ensure_revision(&session, args)?;
        let (axis, edit) = edit_args(args)?;
        session.plan_sizing(node_id(args, "node")?, axis, edit, None)
    }

    /// Translate the checked native size plan into an editor-owned Rust patch.
    pub fn sizing_rust_plan(
        &self,
        args: &Value,
        source: &str,
        projection: &RsxProjection<'_>,
    ) -> Result<Option<RsxChildEdit>, String> {
        self.validate(SIZING_EDIT, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        ensure_revision(&session, args)?;
        let (axis, edit) = edit_args(args)?;
        let edits = session.plan_sizing(
            node_id(args, "node")?,
            axis,
            edit,
            Some((source, projection)),
        )?;
        Ok(
            plan_rust_layout_edit(session.document(), projection, SIZING_LABEL, edits)?
                .map(|(plan, _)| plan),
        )
    }
}

#[cfg(test)]
#[path = "mcp_sizing_tests.rs"]
mod tests;
