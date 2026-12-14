use super::{DesignerMcp, ensure_revision, node_id, schema as s, state, text};
use crate::DesignerSession;
use crate::flow_layout::FLOW_LAYOUT_LABEL;
use crate::layout_source::plan_rust_layout_edit;
use ferroui_designer_core::{Edit, NodeId};
use ferroui_designer_rsx::{RsxChildEdit, RsxProjection};
use ferroui_mcp::UiToolProvider;
use serde_json::{Value, json};

#[path = "mcp_flow_review.rs"]
mod review;
pub use review::FLOW_LAYOUT_REVIEW;

pub const FLOW_LAYOUT: &str = "designer_flow_layout";
pub const FLOW_LAYOUT_EDIT: &str = "designer_flow_layout_edit";

pub(super) fn handles(name: &str) -> bool {
    matches!(name, FLOW_LAYOUT | FLOW_LAYOUT_REVIEW | FLOW_LAYOUT_EDIT)
}

pub(super) fn tools() -> [Value; 3] {
    [
        s::tool(
            FLOW_LAYOUT,
            "Inspect Stack, Flex, Wrap, or Dock layout for an authored panel or its direct child, including applicable placement, spacing, and item properties.",
            s::object(json!({"node":s::id()}), &["node"]),
            false,
        ),
        review::tool(),
        s::tool(
            FLOW_LAYOUT_EDIT,
            "Change a field from the selected panel's flow model. For a reviewed Orientation or Direction change pass expected_model from designer_flow_layout_review with the same node, field owner, key and canonical value. Auto resets the local Flex item alignment or sets automatic Wrap item sizing.",
            s::object(
                json!({
                    "node":s::id(),
                    "field_node":s::id(),
                    "key":{"type":"string","maxLength":64},
                    "value":{"type":"string","maxLength":64},
                    "expected_model":{"type":"string","maxLength":64},
                    "expected_revision":s::revision(),
                }),
                &["node", "field_node", "key", "value", "expected_revision"],
            ),
            true,
        ),
    ]
}

struct Request {
    node: NodeId,
    field_node: NodeId,
    key: String,
    value: String,
}

impl Request {
    fn parse(args: &Value) -> Result<Self, String> {
        Ok(Self {
            node: node_id(args, "node")?,
            field_node: node_id(args, "field_node")?,
            key: text(args, "key")?,
            value: text(args, "value")?,
        })
    }
}

pub(super) fn call(
    session: &mut DesignerSession,
    name: &str,
    args: &Value,
) -> Result<Value, String> {
    if name == FLOW_LAYOUT {
        return serde_json::to_value(session.flow_layout_model(node_id(args, "node")?)?)
            .map_err(|error| error.to_string());
    }
    if name == FLOW_LAYOUT_REVIEW {
        return review::query(session, args, None);
    }
    if args.get("expected_model").is_some() {
        let plan = review::checked(session, args, None)?;
        session.commit_flow_layout_review(plan)?;
        return Ok(state(session));
    }
    ensure_revision(session, args)?;
    let edit = Request::parse(args)?;
    session.apply_flow_layout(edit.node, edit.field_node, &edit.key, &edit.value)?;
    Ok(state(session))
}

impl DesignerMcp {
    /// Include the accepted editor's Rust literals and expressions in the flow model.
    pub fn flow_layout_rust_query(
        &self,
        args: &Value,
        source: &str,
        projection: &RsxProjection<'_>,
    ) -> Result<Value, String> {
        self.validate(FLOW_LAYOUT, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        serde_json::to_value(
            session.flow_layout_model_with_source(
                node_id(args, "node")?,
                Some((source, projection)),
            )?,
        )
        .map_err(|error| error.to_string())
    }

    /// Keep XAML source and undo ownership with the editor.
    pub fn flow_layout_source_plan(&self, args: &Value) -> Result<Vec<Edit>, String> {
        self.validate(FLOW_LAYOUT_EDIT, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        ensure_revision(&session, args)?;
        reject_reviewed_args(args)?;
        let edit = Request::parse(args)?;
        session.plan_flow_layout(edit.node, edit.field_node, &edit.key, &edit.value, None)
    }

    /// Translate a native flow edit into an editor-owned Rust patch.
    pub fn flow_layout_rust_plan(
        &self,
        args: &Value,
        source: &str,
        projection: &RsxProjection<'_>,
    ) -> Result<Option<RsxChildEdit>, String> {
        self.validate(FLOW_LAYOUT_EDIT, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        ensure_revision(&session, args)?;
        reject_reviewed_args(args)?;
        let edit = Request::parse(args)?;
        let edits = session.plan_flow_layout(
            edit.node,
            edit.field_node,
            &edit.key,
            &edit.value,
            Some((source, projection)),
        )?;
        Ok(
            plan_rust_layout_edit(session.document(), projection, FLOW_LAYOUT_LABEL, edits)?
                .map(|(plan, _)| plan),
        )
    }
}

fn reject_reviewed_args(args: &Value) -> Result<(), String> {
    if args.get("expected_model").is_some() {
        return Err("Use the checked flow review source plan to apply a reviewed change".into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "mcp_flow_layout_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mcp_flow_layout_dock_tests.rs"]
mod dock_tests;
