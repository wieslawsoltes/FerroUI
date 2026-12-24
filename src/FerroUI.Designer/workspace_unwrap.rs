//! Studio presents the same native conversion as the editor before committing source.
use super::layout_review::{LayoutReview, ReviewGeometry};
use super::{DesignerWorkspace, Rc};
use crate::selection_unwrap::{self, UnwrapPolicy};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_controls::{Button, PlacementMode};

impl DesignerWorkspace {
    pub(super) fn schedule_unwrap_review(self: &Rc<Self>, policy: UnwrapPolicy) {
        let generation = self.session.borrow().generation();
        let weak = Rc::downgrade(self);
        Dispatcher::ui_thread().post_local(move || {
            if let Some(workspace) = weak.upgrade() {
                workspace.report(workspace.show_unwrap_review(generation, policy));
            }
        }, DispatcherPriority::NORMAL);
    }

    fn show_unwrap_review(self: &Rc<Self>, generation: u64, policy: UnwrapPolicy) -> Result<(), String> {
        self.ensure_selection_layout_workspace()?;
        let session = self.session.borrow();
        if session.generation() != generation {
            return Err("The selection or design changed. Reopen Unwrap container.".into());
        }
        let mut plan = selection_unwrap::prepare(&session, session.selection(), None, policy, true)?;
        let images = plan.candidate
            .images
            .take()
            .ok_or("The native comparison is unavailable")?;
        let ast = session.document().ast_snapshot();
        let wrapper = ast
            .node(plan.layout.wrapper)
            .ok_or("The selected container changed")?;
        let parent = ast
            .node(plan.layout.parent)
            .ok_or("The parent layout changed")?;
        let summary = format!(
            "{} · Move {} children from {} into {}.",
            policy.label(),
            plan.layout.children.len(),
            wrapper.local_name(),
            parent.local_name()
        );
        let removed = wrapper
            .attributes
            .iter()
            .map(|attribute| format!("{} = {}", attribute.name, attribute.value))
            .collect::<Vec<_>>()
            .join(", ");
        let mut changes = Vec::new();
        if !removed.is_empty() {
            changes.push(format!("Removed wrapper values · {removed}"));
        }
        changes.extend(plan.anchors.iter().map(|anchor| format!(
            "{} · {} → {}", anchor.label, anchor.property, anchor.value.as_deref().unwrap_or("Unset")
        )));
        let geometry = plan
            .before
            .iter()
            .zip(&plan.candidate.bounds)
            .map(|(&(node, before), &(_, after))| {
                let label = ast
                    .node(node)
                    .map(|node| node.xaml_name().unwrap_or(node.local_name()))
                    .unwrap_or("Control")
                    .to_owned();
                ReviewGeometry {
                    label,
                    before,
                    after,
                }
            })
            .collect();
        let review = LayoutReview {
            title: "Review unwrap container",
            summary,
            detail: (!changes.is_empty()).then(|| changes.join("\n")),
            images,
            geometry,
            geometry_label: "Child positions and sizes",
            apply_label: "Apply unwrap",
            writable: !session.is_read_only(),
        };
        drop(session);

        let anchor = self.root.get_control::<Button>("ArrangeSelection");
        self.show_layout_review(&anchor, PlacementMode::Top, review, move |workspace| {
            workspace.ensure_selection_layout_workspace()?;
            let mut session = workspace.session.borrow_mut();
            session
                .ensure_writable()
                .map_err(|error| error.to_string())?;
            let current = selection_unwrap::prepare(&session, session.selection(), None, policy, false)?;
            if !plan.matches_review(&current) {
                return Err(
                    "The native layout changed. Reopen Unwrap container to review it again.".into(),
                );
            }
            session.commit_unwrap(current)
        })
    }
}
