//! Reviewed layout conversion for the Studio server and source-owning editor hosts.
use super::selection_workflows::{accepted_target_report, require_model};
use super::{ensure_revision, schema as s, state, DesignerMcp};
use crate::{
    layout_candidate, selection_unwrap, DesignerSession, PreparedUnwrap, PreviewStageImage,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use ferroui_designer_core::NodeId;
use ferroui_designer_rsx::RsxProjection;
use ferroui_mcp::UiToolProvider;
use serde_json::{json, Value};

pub const UNWRAP_SELECTION: &str = "designer_unwrap_selection";
pub const UNWRAP_SELECTION_EDIT: &str = "designer_unwrap_selection_edit";

pub(super) fn handles(name: &str) -> bool {
    matches!(name, UNWRAP_SELECTION | UNWRAP_SELECTION_EDIT)
}

pub(super) fn tools() -> [Value; 2] {
    [
        s::tool(
            UNWRAP_SELECTION,
            "Review removing the selected authored layout wrapper. Its children retain source order and adopt the parent layout. Returns exact source patches, measured native bounds and optionally before and after PNGs.",
            s::object(json!({"include_images":{"type":"boolean"}}), &[]),
            false,
        ),
        s::tool(
            UNWRAP_SELECTION_EDIT,
            "Apply the previously reviewed container removal in one undo step. Pass the model and revision returned by designer_unwrap_selection.",
            s::object(
                json!({"expected_model":s::string(),"expected_revision":s::revision()}),
                &["expected_model", "expected_revision"],
            ),
            true,
        ),
    ]
}

pub(super) fn call(
    session: &mut DesignerSession,
    name: &str,
    args: &Value,
) -> Result<Value, String> {
    if name == UNWRAP_SELECTION {
        return query(session, args, session.selection(), None);
    }
    let plan = checked(session, args, session.selection(), None)?;
    session.commit_unwrap(plan)?;
    Ok(state(session))
}

fn query(
    session: &DesignerSession,
    args: &Value,
    selection: &[NodeId],
    projection: Option<RsxProjection<'_>>,
) -> Result<Value, String> {
    let plan = selection_unwrap::prepare(session, selection, projection)?;
    report(session, &plan, args["include_images"] == true)
}

fn checked(
    session: &DesignerSession,
    args: &Value,
    selection: &[NodeId],
    projection: Option<RsxProjection<'_>>,
) -> Result<PreparedUnwrap, String> {
    ensure_revision(session, args)?;
    session
        .ensure_writable()
        .map_err(|error| error.to_string())?;
    let plan = selection_unwrap::prepare(session, selection, projection)?;
    require_model(args, &report(session, &plan, false)?)?;
    Ok(plan)
}

fn report(session: &DesignerSession, plan: &PreparedUnwrap, images: bool) -> Result<Value, String> {
    let candidate = layout_candidate::compare(session, &plan.basis, &plan.layout.children, images)?;
    let ast = session.document().ast();
    let label = |id| {
        ast.node(id)
            .map(|node| node.xaml_name().unwrap_or(node.local_name()))
            .unwrap_or_default()
    };
    let removed = ast
        .node(plan.layout.wrapper)
        .into_iter()
        .flat_map(|node| &node.attributes)
        .map(|attribute| json!({"name":attribute.name,"value":attribute.value}))
        .collect::<Vec<_>>();
    let items = plan.before.iter().zip(candidate.bounds).map(|(&(node, before), (_, after))| {
        json!({"node":node,"label":label(node),"before":before,"after":after})
    }).collect::<Vec<_>>();
    let mut report = accepted_target_report(
        session,
        "unwrap_selection",
        json!({
            "layout":plan.layout,
            "wrapperLabel":label(plan.layout.wrapper),
            "parentLabel":label(plan.layout.parent),
            "removedProperties":removed,
            "viewport":{"width":candidate.size.width,"height":candidate.size.height},
            "items":items,
            "patches":plan.change.patches(),
        }),
    );
    report["selection"] = json!([plan.layout.wrapper]);
    if let Some((before, after)) = candidate.images {
        report["comparison"] = json!({"before":image(before),"after":image(after)});
    }
    Ok(report)
}

fn image(image: PreviewStageImage) -> Value {
    json!({"png":STANDARD.encode(image.png),"width":image.pixel_width,"height":image.pixel_height})
}

impl DesignerMcp {
    /// Review the accepted native layout using the editor's optional authored Rust projection.
    pub fn unwrap_query(
        &self,
        args: &Value,
        selection: &[NodeId],
        projection: Option<RsxProjection<'_>>,
    ) -> Result<Value, String> {
        self.validate(UNWRAP_SELECTION, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        query(&session, args, selection, projection)
    }

    /// Check the model again before returning source patches to a host-owned undo transaction.
    pub fn prepare_unwrap_edit(
        &self,
        args: &Value,
        selection: &[NodeId],
        projection: Option<RsxProjection<'_>>,
    ) -> Result<PreparedUnwrap, String> {
        self.validate(UNWRAP_SELECTION_EDIT, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        checked(&session, args, selection, projection)
    }
}
