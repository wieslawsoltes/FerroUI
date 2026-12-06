//! Studio presents the same native conversion as the editor before committing source.
use super::layout_review::{LayoutReview, ReviewGeometry};
use super::{DesignerWorkspace, Rc};
use crate::{layout_candidate, selection_unwrap};
use ferroui_controls::{Button, PlacementMode};

impl DesignerWorkspace {
    pub(super) fn show_unwrap_review(self: &Rc<Self>) -> Result<(), String> {
        self.ensure_selection_layout_workspace()?;
        let session = self.session.borrow();
        let plan = selection_unwrap::prepare(&session, session.selection(), None)?;
        let preview =
            layout_candidate::compare(&session, &plan.basis, &plan.layout.children, true)?;
        let images = preview
            .images
            .ok_or("The native comparison is unavailable")?;
        let generation = session.generation();
        let ast = session.document().ast_snapshot();
        let wrapper = ast
            .node(plan.layout.wrapper)
            .ok_or("The selected container changed")?;
        let parent = ast
            .node(plan.layout.parent)
            .ok_or("The parent layout changed")?;
        let summary = format!(
            "{} children will move from {} into {} and use its layout.",
            plan.layout.children.len(),
            wrapper.local_name(),
            parent.local_name()
        );
        let properties = wrapper
            .attributes
            .iter()
            .map(|attribute| format!("{} = {}", attribute.name, attribute.value))
            .collect::<Vec<_>>()
            .join(", ");
        let geometry = plan
            .before
            .iter()
            .zip(&preview.bounds)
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
            detail: (!properties.is_empty())
                .then(|| format!("Removed layout values · {properties}")),
            images,
            geometry,
            geometry_label: "Child positions and sizes",
            apply_label: "Apply unwrap",
            writable: !session.is_read_only(),
        };
        let removed_patches = plan.change.patches().to_vec();
        let before = plan.before;
        let size = preview.size;
        let after = preview.bounds;
        drop(session);

        let anchor = self.root.get_control::<Button>("ArrangeSelection");
        self.show_layout_review(&anchor, PlacementMode::Top, review, move |workspace| {
            workspace.ensure_selection_layout_workspace()?;
            let mut session = workspace.session.borrow_mut();
            if session.generation() != generation
                || !std::sync::Arc::ptr_eq(&session.document().ast_snapshot(), &ast)
            {
                return Err(
                    "The design changed. Reopen Unwrap container to review it again.".into(),
                );
            }
            session
                .ensure_writable()
                .map_err(|error| error.to_string())?;
            let current = selection_unwrap::prepare(&session, session.selection(), None)?;
            let native = layout_candidate::compare(
                &session,
                &current.basis,
                &current.layout.children,
                false,
            )?;
            if current.before != before
                || current.change.patches() != removed_patches.as_slice()
                || native.size != size
                || native.bounds != after
            {
                return Err(
                    "The native layout changed. Reopen Unwrap container to review it again.".into(),
                );
            }
            session.commit_unwrap(current)
        })
    }
}
