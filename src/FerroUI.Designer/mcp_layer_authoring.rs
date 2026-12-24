//! Revision-checked source-backed layers in Designer Studio and editor MCP.
use super::selection_workflows::{accepted_target_report, require_model};
use super::{decode, ensure_revision, schema as s, state, DesignerMcp};
use crate::layer_authoring::{self, Action, Model};
use crate::DesignerSession;
use ferroui_designer_core::{Edit, NodeId};
use ferroui_designer_rsx::{RsxChildEdit, RsxProjection};
use ferroui_mcp::UiToolProvider;
use serde_json::{json, Value};

pub const LAYER_AUTHORING: &str = "designer_layer_authoring";
pub const LAYER_AUTHORING_EDIT: &str = "designer_layer_authoring_edit";

#[cfg(test)]
#[path = "mcp_layer_authoring_tests.rs"]
mod tests;

pub(super) fn handles(name: &str) -> bool {
    matches!(name, LAYER_AUTHORING | LAYER_AUTHORING_EDIT)
}

pub(super) fn tools() -> [Value; 2] {
    [
        s::tool(
            LAYER_AUTHORING,
            "Read authored and native visibility, preview-only layer state, measured clipping and hit-test coverage. Returns the exact source changes for available visibility and stacking actions on the selected authored controls.",
            s::object(json!({}), &[]),
            false,
        ),
        s::tool(
            LAYER_AUTHORING_EDIT,
            "Apply a reviewed authored visibility or ZIndex action to the same selection in one Undo step. Copy expected_model and expected_revision from designer_layer_authoring.",
            s::object(json!({
                "action":{"enum":["show","hide","raise","lower","front","back"]},
                "expected_model":s::string(), "expected_revision":s::revision(),
            }), &["action", "expected_model", "expected_revision"]),
            true,
        ),
    ]
}

pub(super) fn call(
    session: &mut DesignerSession,
    name: &str,
    args: &Value,
) -> Result<Value, String> {
    let selection = session.selection();
    if name == LAYER_AUTHORING {
        let model = layer_authoring::inspect(session, selection, None)?;
        return report(session, selection, &model);
    }
    let (action, edits) = checked(session, args, selection, None)?;
    session.apply_layout_source(action.label(), edits)?;
    Ok(state(session))
}

fn report(session: &DesignerSession, selection: &[NodeId], model: &Model) -> Result<Value, String> {
    let mut result = serde_json::to_value(model).map_err(|error| error.to_string())?;
    // Include explicit targets in the hash and preserve their order without changing session selection.
    result["targets"] = json!(selection);
    result["preview_generation"] = json!(session.generation());
    let mut report = accepted_target_report(session, "layer_authoring", result);
    report["selection"] = json!(selection);
    Ok(report)
}

fn checked(
    session: &DesignerSession,
    args: &Value,
    selection: &[NodeId],
    projection: Option<&RsxProjection<'_>>,
) -> Result<(Action, Vec<Edit>), String> {
    ensure_revision(session, args)?;
    session
        .ensure_writable()
        .map_err(|error| error.to_string())?;
    let model = layer_authoring::inspect(session, selection, projection)?;
    require_model(args, &report(session, selection, &model)?)?;
    let action = decode(args, "action")?;
    Ok((action, model.edits(action)?))
}

impl DesignerMcp {
    /// Read native layer information without reselecting Studio or mutating the editor frame.
    pub fn layer_authoring_query(
        &self,
        args: &Value,
        selection: &[NodeId],
        projection: Option<&RsxProjection<'_>>,
    ) -> Result<Value, String> {
        self.validate(LAYER_AUTHORING, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        let model = layer_authoring::inspect(&session, selection, projection)?;
        report(&session, selection, &model)
    }

    /// Return checked XAML edits to the source-owning editor.
    pub fn layer_authoring_xaml_plan(
        &self,
        args: &Value,
        selection: &[NodeId],
    ) -> Result<Vec<Edit>, String> {
        self.validate(LAYER_AUTHORING_EDIT, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        checked(&session, args, selection, None).map(|(_, edits)| edits)
    }

    /// Return checked source patches for the current uncompiled Rust invocation.
    pub fn layer_authoring_rust_plan(
        &self,
        args: &Value,
        selection: &[NodeId],
        projection: &RsxProjection<'_>,
    ) -> Result<Option<RsxChildEdit>, String> {
        self.validate(LAYER_AUTHORING_EDIT, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        let (action, edits) = checked(&session, args, selection, Some(projection))?;
        crate::layout_source::plan_rust_layout_edit(
            session.document(),
            projection,
            action.label(),
            edits,
        )
        .map(|plan| plan.map(|(edit, _)| edit))
    }
}
