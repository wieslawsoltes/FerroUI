//! Studio presents the same native conversion as the editor before committing source.
use super::{DesignerWorkspace, Rc, Ref};
use crate::{layout_candidate, selection_unwrap, PreviewStageImage};
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::media::{imaging::Bitmap, IImage, TextWrapping};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{
    Button, Control, Expander, Flyout, Image, PlacementMode, ScrollViewer, StackPanel, TextBlock,
};
use ferroui_designer_tools::Rect;

impl DesignerWorkspace {
    pub(super) fn show_unwrap_review(self: &Rc<Self>) -> Result<(), String> {
        self.ensure_selection_layout_workspace()?;
        let session = self.session.borrow();
        let plan = selection_unwrap::prepare(&session, session.selection(), None)?;
        let preview =
            layout_candidate::compare(&session, &plan.basis, &plan.layout.children, true)?;
        let (before, after) = preview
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
        let writable = !session.is_read_only();
        drop(session);

        let previous = self.unwrap_flyout.borrow_mut().take();
        if let Some(previous) = previous {
            previous.hide();
        }
        let popup = Flyout::new();
        popup.set_placement(PlacementMode::Top);
        popup.popup().set_should_use_overlay_layer(true);
        popup.flyout_presenter_classes().add("designer-chrome");
        let body = StackPanel::new();
        body.set_spacing(8.0);
        body.set_max_width(580.0);
        body.children().add(label(&summary).upcast::<Control>());
        if !properties.is_empty() {
            body.children()
                .add(label(&format!("Removed layout values · {properties}")).upcast::<Control>());
        }
        let comparisons = row();
        comparisons
            .children()
            .add(comparison("Before", before)?.upcast::<Control>());
        comparisons
            .children()
            .add(comparison("After", after)?.upcast::<Control>());
        body.children().add(comparisons.upcast::<Control>());
        let changes = plan
            .before
            .iter()
            .zip(&preview.bounds)
            .map(|(&(node, before), &(_, after))| {
                let name = ast
                    .node(node)
                    .map(|node| node.xaml_name().unwrap_or(node.local_name()))
                    .unwrap_or("Control");
                format!("{name} · {} → {}", dimensions(before), dimensions(after))
            })
            .collect::<Vec<_>>()
            .join("\n");
        let geometry = Expander::new();
        geometry.set_header(Some(Rc::new("Child positions and sizes".to_owned())));
        geometry.set_horizontal_alignment(HorizontalAlignment::Stretch);
        geometry.set_horizontal_content_alignment(HorizontalAlignment::Stretch);
        let lines = ScrollViewer::new();
        lines.set_max_height(128.0);
        lines.set_content(Some(Control::boxed(label(&changes))));
        geometry.set_content(Some(Control::boxed(lines)));
        body.children().add(geometry.upcast::<Control>());
        let buttons = row();
        let apply = button("Apply unwrap");
        apply.set_is_enabled(writable);
        let cancel = button("Cancel");
        buttons.children().add(cancel.clone().upcast::<Control>());
        buttons.children().add(apply.clone().upcast::<Control>());
        body.children().add(buttons.upcast::<Control>());
        let status = label("");
        body.children().add(status.clone().upcast::<Control>());
        popup.set_content(Some(Control::boxed(body)));
        let close = popup.downgrade();
        cancel.click(move |_, _| {
            if let Some(popup) = close.upgrade() {
                popup.hide();
            }
        });
        let workspace = Rc::downgrade(self);
        let close = popup.downgrade();
        let status = status.downgrade();
        apply.click(move |_, _| {
            let Some(workspace) = workspace.upgrade() else {
                return;
            };
            let result = (|| {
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
                if current.before != plan.before
                    || current.change.patches() != plan.change.patches()
                    || native.size != preview.size
                    || native.bounds != preview.bounds
                {
                    return Err(
                        "The native layout changed. Reopen Unwrap container to review it again."
                            .into(),
                    );
                }
                session.commit_unwrap(current)
            })();
            if let Err(message) = result {
                if let Some(status) = status.upgrade() {
                    status.set_text(Some(&message));
                }
                return;
            }
            if let Some(popup) = close.upgrade() {
                popup.hide();
            }
            workspace.refresh(true);
        });
        let workspace = Rc::downgrade(self);
        let closed = popup.downgrade();
        popup
            .closed(move || {
                if let (Some(workspace), Some(closed)) = (workspace.upgrade(), closed.upgrade()) {
                    let mut current = workspace.unwrap_flyout.borrow_mut();
                    if current.as_ref() == Some(&closed) {
                        current.take();
                    }
                }
            })
            .detach();
        *self.unwrap_flyout.borrow_mut() = Some(popup.clone());
        popup.show_at(&self.root.get_control::<Button>("ArrangeSelection"));
        Ok(())
    }
}

fn comparison(name: &str, capture: PreviewStageImage) -> Result<Ref<StackPanel>, String> {
    let panel = StackPanel::new();
    panel.set_width(270.0);
    panel.set_spacing(4.0);
    panel.children().add(label(name).upcast::<Control>());
    let image = Image::new();
    image.set_max_height(224.0);
    let bitmap = Bitmap::from_stream(&mut std::io::Cursor::new(capture.png))
        .map_err(|error| error.to_string())?;
    image.set_source(Some(Rc::new(bitmap) as Rc<dyn IImage>));
    AutomationProperties::set_name(&image, Some(&format!("{name} native layout")));
    panel.children().add(image.upcast::<Control>());
    Ok(panel)
}

fn row() -> Ref<StackPanel> {
    let row = StackPanel::new();
    row.set_orientation(Orientation::Horizontal);
    row.set_spacing(8.0);
    row
}

fn dimensions(bounds: Rect) -> String {
    format!(
        "({:.2}, {:.2}) · {:.2} × {:.2} px",
        bounds.x, bounds.y, bounds.width, bounds.height
    )
}

fn label(text: &str) -> Ref<TextBlock> {
    let label = TextBlock::new();
    label.set_text(Some(text));
    label.set_text_wrapping(TextWrapping::Wrap);
    label
}

fn button(name: &str) -> Ref<Button> {
    let button = Button::new();
    button.set_content(Some(Rc::new(name.to_owned())));
    button
}
