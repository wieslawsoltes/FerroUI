//! Reviewed panel type conversion for Studio and editor-owned sources.
use super::selection_workflows::{accepted_target_report, require_model};
use super::{ensure_revision, layout_comparison, node_id, schema as s, state, text, DesignerMcp};
use crate::panel_conversion_recipe::PANEL_TYPES;
use crate::{DesignerSession, PreparedPanelConversion};
use ferroui_designer_rsx::RsxProjection;
use ferroui_mcp::UiToolProvider;
use serde_json::{json, Value};

pub const PANEL_CONVERSION: &str = "designer_panel_conversion";
pub const PANEL_CONVERSION_EDIT: &str = "designer_panel_conversion_edit";

pub(super) fn handles(name: &str) -> bool {
    matches!(name, PANEL_CONVERSION | PANEL_CONVERSION_EDIT)
}

pub(super) fn tools() -> [Value; 2] {
    let target = json!({"enum":PANEL_TYPES});
    [
        s::tool(
            PANEL_CONVERSION,
            "List supported destination panel types and compatibility reasons for an authored StackPanel, ReversibleStackPanel, WrapPanel, or FlexPanel. Supply a target to review exact source changes and the native result at the accepted viewport.",
            s::object(json!({"node":s::id(),"target":target,"include_images":{"type":"boolean"}}), &["node"]),
            false,
        ),
        s::tool(
            PANEL_CONVERSION_EDIT,
            "Apply the previously reviewed panel conversion in one Undo step. Supply the same target, model and accepted revision, then inspect the selected replacement panel.",
            s::object(json!({"node":s::id(),"target":target,"expected_model":{"type":"string","maxLength":64},"expected_revision":s::revision()}),
                &["node","target","expected_model","expected_revision"]),
            true,
        ),
    ]
}

pub(super) fn call(
    session: &mut DesignerSession,
    name: &str,
    args: &Value,
) -> Result<Value, String> {
    if name == PANEL_CONVERSION {
        return query(session, args, None);
    }
    let plan = checked(session, args, None)?;
    session.commit_panel_conversion(plan)?;
    Ok(state(session))
}

fn query(
    session: &DesignerSession,
    args: &Value,
    projection: Option<&RsxProjection<'_>>,
) -> Result<Value, String> {
    let panel = node_id(args, "node")?;
    let Some(target) = args["target"].as_str() else {
        return Ok(json!({
            "choices":session.panel_conversion_choices(panel, projection)?,
            "revision":session.document().revision(),
            "panel":panel,
        }));
    };
    let plan = session.review_panel_conversion(
        panel,
        target,
        projection,
        args["include_images"] == true,
    )?;
    let mut result = report(session, &plan);
    layout_comparison::include(&mut result, plan.images);
    Ok(result)
}

fn checked(
    session: &DesignerSession,
    args: &Value,
    projection: Option<&RsxProjection<'_>>,
) -> Result<PreparedPanelConversion, String> {
    ensure_revision(session, args)?;
    session
        .ensure_writable()
        .map_err(|error| error.to_string())?;
    let plan = session.review_panel_conversion(
        node_id(args, "node")?,
        &text(args, "target")?,
        projection,
        false,
    )?;
    require_model(args, &report(session, &plan))?;
    Ok(plan)
}

fn report(session: &DesignerSession, plan: &PreparedPanelConversion) -> Value {
    let viewport = plan.viewport();
    accepted_target_report(
        session,
        "panel_conversion",
        json!({
            "panel":plan.panel,
            "replacement":plan.replacement,
            "sourceType":plan.source_type,
            "target":plan.target,
            "panelLabel":plan.panel_label,
            "changes":plan.changes,
            "items":plan.items,
            "viewport":{"width":viewport.width,"height":viewport.height},
            "layoutScale":plan.layout_scale(),
            "patches":plan.change.patches(),
        }),
    )
}

impl DesignerMcp {
    /// Review the accepted editor panel and its optional authored Rust projection.
    pub fn panel_conversion_query(
        &self,
        args: &Value,
        projection: Option<&RsxProjection<'_>>,
    ) -> Result<Value, String> {
        self.validate(PANEL_CONVERSION, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        query(&session, args, projection)
    }

    /// Revalidate the proposal before returning the user's checked source transaction.
    pub fn prepare_panel_conversion_edit(
        &self,
        args: &Value,
        projection: Option<&RsxProjection<'_>>,
    ) -> Result<PreparedPanelConversion, String> {
        self.validate(PANEL_CONVERSION_EDIT, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        checked(&session, args, projection)
    }
}
