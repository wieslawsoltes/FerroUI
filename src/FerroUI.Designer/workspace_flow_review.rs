//! Open reviewed direction changes after the current Panel Flow control event completes.
use super::super::layout_review::{LayoutReview, ReviewGeometry};
use super::{Context, DesignerWorkspace, Dispatcher, DispatcherPriority, Rc};
use crate::flow_layout_review::FlowLayoutReviewRequest;
use ferroui_controls::{ContentControl, PlacementMode};

pub(super) fn schedule(
    workspace: &Rc<DesignerWorkspace>,
    current: Context,
    generation: u64,
    request: FlowLayoutReviewRequest<'_>,
) {
    let workspace = Rc::downgrade(workspace);
    let value = request.value.to_owned();
    let key = request.key.to_owned();
    let node = request.node;
    let field_node = request.field_node;
    Dispatcher::ui_thread().post_local(
        move || {
            if let Some(workspace) = workspace.upgrade() {
                let result = show(
                    &workspace,
                    current,
                    generation,
                    FlowLayoutReviewRequest {
                        node,
                        field_node,
                        key: &key,
                        value: &value,
                    },
                );
                workspace.report(result);
            }
        },
        DispatcherPriority::NORMAL,
    );
}

fn show(
    workspace: &Rc<DesignerWorkspace>,
    current: Context,
    generation: u64,
    request: FlowLayoutReviewRequest<'_>,
) -> Result<(), String> {
    let session = workspace.session.borrow();
    current.check_selection(workspace, &session)?;
    if session.generation() != generation {
        return Err(
            "The layout changed. Reopen Panel Flow to review the current direction.".into(),
        );
    }
    let node = request.node;
    let mut plan = session.review_flow_layout(request, None, true)?;
    if plan.change.is_none() {
        workspace
            .status
            .set_text(Some("The panel already uses this layout."));
        return Ok(());
    }
    let review = LayoutReview {
        title: "Preview panel flow",
        summary: format!(
            "{} · {} {} → {}",
            plan.panel_label, plan.field_label, plan.from, plan.to
        ),
        detail: None,
        images: plan
            .images
            .take()
            .ok_or("The native comparison is unavailable")?,
        geometry: plan
            .items
            .iter()
            .map(|item| ReviewGeometry {
                label: item.label.clone(),
                before: item.before,
                after: item.after,
            })
            .collect(),
        geometry_label: "Positions and sizes",
        apply_label: "Apply flow change",
        writable: !session.is_read_only(),
    };
    drop(session);

    let anchor = workspace.root.get_control::<ContentControl>("LayoutHost");
    workspace.show_layout_review(
        &anchor,
        PlacementMode::LeftEdgeAlignedTop,
        review,
        move |workspace| {
            current.check(workspace)?;
            let mut session = workspace.session.borrow_mut();
            let native = session.review_flow_layout(
                FlowLayoutReviewRequest {
                    node,
                    field_node: plan.panel,
                    key: &plan.key,
                    value: &plan.to,
                },
                None,
                false,
            )?;
            if !plan.matches_review(&native) {
                return Err(
                    "The measured Flow layout changed. Reopen Panel Flow to review it again."
                        .into(),
                );
            }
            session.commit_flow_layout_review(native)
        },
    )
}
