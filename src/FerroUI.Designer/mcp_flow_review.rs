//! Reviewed flow plans share the same source transaction as the native workspace.
use super::{Request, FLOW_LAYOUT_EDIT};
use crate::flow_layout_review::{FlowLayoutReviewRequest, PreparedFlowLayoutReview};
use crate::layout_property::RustSource;
use crate::mcp::selection_workflows::{accepted_target_report, require_model};
use crate::mcp::{ensure_revision, layout_comparison, schema as s, DesignerMcp};
use crate::DesignerSession;
use ferroui_designer_rsx::RsxProjection;
use ferroui_mcp::UiToolProvider;
use serde_json::{json, Value};

pub const FLOW_LAYOUT_REVIEW: &str = "designer_flow_layout_review";

pub(super) fn tool() -> Value {
    s::tool(
        FLOW_LAYOUT_REVIEW,
        "Review an authored StackPanel, ReversibleStackPanel, or WrapPanel Orientation change or a FlexPanel Direction change before changing source. Returns the exact patches and measured native geometry at the current viewport. Optionally request Before and After images.",
        s::object(json!({
            "node":s::id(),
            "field_node":s::id(),
            "key":{"enum":["Orientation","Direction"]},
            "value":{"type":"string","maxLength":64},
            "include_images":{"type":"boolean"},
        }), &["node", "field_node", "key", "value"]),
        false,
    )
}

pub(super) fn query(
    session: &DesignerSession,
    args: &Value,
    rust: Option<RustSource<'_>>,
) -> Result<Value, String> {
    let plan = prepare(session, args, rust, args["include_images"] == true)?;
    let mut result = report(session, args, &plan);
    layout_comparison::include(&mut result, plan.images);
    Ok(result)
}

pub(super) fn checked(
    session: &DesignerSession,
    args: &Value,
    rust: Option<RustSource<'_>>,
) -> Result<PreparedFlowLayoutReview, String> {
    ensure_revision(session, args)?;
    session
        .ensure_writable()
        .map_err(|error| error.to_string())?;
    let plan = prepare(session, args, rust, false)?;
    require_model(args, &report(session, args, &plan))?;
    Ok(plan)
}

fn prepare(
    session: &DesignerSession,
    args: &Value,
    rust: Option<RustSource<'_>>,
    include_images: bool,
) -> Result<PreparedFlowLayoutReview, String> {
    let request = Request::parse(args)?;
    let review = FlowLayoutReviewRequest {
        node: request.node,
        field_node: request.field_node,
        key: &request.key,
        value: &request.value,
    };
    session.review_flow_layout(review, rust, include_images)
}

fn report(session: &DesignerSession, args: &Value, plan: &PreparedFlowLayoutReview) -> Value {
    let patches = plan
        .change
        .as_ref()
        .map(|change| change.patches())
        .unwrap_or_default();
    accepted_target_report(
        session,
        "flow_layout_review",
        json!({
            "node":args["node"],
            "panel":plan.panel,
            "panelType":plan.panel_type,
            "panelLabel":plan.panel_label,
            "field":{
                "node":plan.panel,"key":plan.key,"label":plan.field_label,
                "before":plan.from,"after":plan.to
            },
            "viewport":{"width":plan.viewport.width,"height":plan.viewport.height},
            "layoutScale":plan.layout_scale(),
            "items":plan.items,
            "patches":patches,
        }),
    )
}

impl DesignerMcp {
    /// Review a native direction change using the editor-owned XAML or Rust document.
    pub fn flow_layout_review_query(
        &self,
        args: &Value,
        rust: Option<(&str, &RsxProjection<'_>)>,
    ) -> Result<Value, String> {
        self.validate(FLOW_LAYOUT_REVIEW, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        query(&session, args, rust)
    }

    /// Validate the requested model before transferring source ownership to the editor.
    pub fn prepare_flow_layout_review_edit(
        &self,
        args: &Value,
        rust: Option<(&str, &RsxProjection<'_>)>,
    ) -> Result<PreparedFlowLayoutReview, String> {
        self.validate(FLOW_LAYOUT_EDIT, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        checked(&session, args, rust)
    }
}
