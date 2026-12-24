//! Reviewed layout conversion for the Studio server and source-owning editor hosts.
use super::selection_workflows::{accepted_target_report, require_model};
use super::{ensure_revision, schema as s, state, DesignerMcp};
use crate::selection_unwrap::{self, UnwrapPolicy};
use crate::{DesignerSession, PreparedUnwrap};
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
    let policy = json!({"enum":["adopt_parent","keep_canvas_positions"]});
    [
        s::tool(
            UNWRAP_SELECTION,
            "Review removal of the selected authored wrapper using the parent layout or keeping measured Canvas positions. Use list_policies to read options, then choose a policy. Returns exact patches, measured native bounds, and optional Before and After images.",
            s::object(json!({"include_images":{"type":"boolean"},"policy":policy,"list_policies":{"type":"boolean"}}), &[]),
            false,
        ),
        s::tool(
            UNWRAP_SELECTION_EDIT,
            "Apply the previously reviewed container removal in one Undo step. Pass the same policy, model and revision returned by designer_unwrap_selection.",
            s::object(
                json!({"expected_model":s::string(),"expected_revision":s::revision(),"policy":policy}),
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
    if args["list_policies"] == true {
        let (panel, keep) = selection_unwrap::policy_choices(session, selection)?;
        return Ok(json!({
            "panel":panel,
            "revision":session.document().revision(),
            "choices":[
                {"policy":UnwrapPolicy::AdoptParent,"label":UnwrapPolicy::AdoptParent.label()},
                {"policy":UnwrapPolicy::KeepCanvasPositions,"label":UnwrapPolicy::KeepCanvasPositions.label(),
                    "reason":(!keep).then_some("Keep Canvas Positions requires an authored Canvas parent")},
            ],
        }));
    }
    let plan = selection_unwrap::prepare(session, selection, projection, policy(args)?, args["include_images"] == true)?;
    let mut result = report(session, &plan);
    super::layout_comparison::include(&mut result, plan.candidate.images);
    Ok(result)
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
    let plan = selection_unwrap::prepare(session, selection, projection, policy(args)?, false)?;
    require_model(args, &report(session, &plan))?;
    Ok(plan)
}

fn policy(args: &Value) -> Result<UnwrapPolicy, String> {
    args.get("policy").map(|value| {
        serde_json::from_value(value.clone()).map_err(|error| error.to_string())
    }).transpose().map(Option::unwrap_or_default)
}

fn report(session: &DesignerSession, plan: &PreparedUnwrap) -> Value {
    let candidate = &plan.candidate;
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
    let items = plan.before.iter().zip(&candidate.bounds).map(|(&(node, before), (_, after))| {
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
            "policy":plan.policy,
            "anchors":plan.anchors,
            "viewport":{"width":candidate.size.width,"height":candidate.size.height},
            "layoutScale":plan.layout_scale(),
            "items":items,
            "patches":plan.change.patches(),
        }),
    );
    report["selection"] = json!([plan.layout.wrapper]);
    report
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
