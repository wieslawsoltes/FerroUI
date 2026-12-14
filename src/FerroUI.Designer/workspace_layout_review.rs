//! Show a native comparison without taking ownership of source edit planning.
use super::{DesignerWorkspace, Rc, Ref};
use crate::PreviewStageImage;
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::media::{imaging::Bitmap, IBrush, IImage, TextWrapping};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{
    Border, Button, Control, Expander, Flyout, Image, PlacementMode, ScrollViewer, StackPanel,
    TextBlock,
};
use ferroui_designer_tools::Rect;

pub(super) struct LayoutReview {
    pub title: &'static str,
    pub summary: String,
    pub detail: Option<String>,
    pub images: (PreviewStageImage, PreviewStageImage),
    pub geometry: Vec<ReviewGeometry>,
    pub geometry_label: &'static str,
    pub apply_label: &'static str,
    pub writable: bool,
}

pub(super) struct ReviewGeometry {
    pub label: String,
    pub before: Rect,
    pub after: Rect,
}

impl DesignerWorkspace {
    pub(super) fn show_layout_review(
        self: &Rc<Self>,
        anchor: &Control,
        placement: PlacementMode,
        review: LayoutReview,
        apply: impl Fn(&DesignerWorkspace) -> Result<(), String> + 'static,
    ) -> Result<(), String> {
        if !anchor.is_attached_to_visual_tree() || !anchor.is_effectively_visible() {
            return Err("Open the current layout editor before reviewing its changes".into());
        }
        let popup = Flyout::new();
        popup.set_placement(placement);
        popup.popup().set_should_use_overlay_layer(true);
        popup.flyout_presenter_classes().add("designer-chrome");
        let body = StackPanel::new();
        body.set_spacing(8.0);
        body.set_max_width(580.0);
        AutomationProperties::set_name(&body, Some(review.title));
        body.children()
            .add(label(&review.summary).upcast::<Control>());
        if let Some(detail) = review.detail {
            body.children().add(label(&detail).upcast::<Control>());
        }
        let comparisons = row();
        let backing = self.artboard.background();
        comparisons
            .children()
            .add(comparison("Before", review.images.0, backing.clone())?.upcast::<Control>());
        comparisons
            .children()
            .add(comparison("After", review.images.1, backing)?.upcast::<Control>());
        body.children().add(comparisons.upcast::<Control>());
        if !review.geometry.is_empty() {
            body.children()
                .add(geometry(review.geometry_label, review.geometry).upcast::<Control>());
        }

        let buttons = row();
        let confirm = button(review.apply_label);
        let writable = review.writable;
        confirm.set_is_enabled(writable);
        let cancel = button("Cancel");
        buttons.children().add(cancel.clone().upcast::<Control>());
        buttons.children().add(confirm.clone().upcast::<Control>());
        body.children().add(buttons.upcast::<Control>());
        let status = label("");
        status.set_is_visible(false);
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
        let confirm_button = confirm.downgrade();
        let status = status.downgrade();
        confirm.click(move |_, _| {
            let (Some(workspace), Some(popup)) = (workspace.upgrade(), close.upgrade()) else {
                return;
            };
            if !writable
                || !popup.is_open()
                || workspace.layout_review_flyout.borrow().as_ref() != Some(&popup)
            {
                return;
            }
            if let Err(message) = apply(&workspace) {
                if let Some(button) = confirm_button.upgrade() {
                    button.set_is_enabled(false);
                }
                if let Some(status) = status.upgrade() {
                    status.set_text(Some(&message));
                    status.set_is_visible(true);
                }
                return;
            }
            popup.hide();
            workspace.refresh(true);
        });
        let workspace = Rc::downgrade(self);
        let closed = popup.downgrade();
        popup
            .closed(move || {
                if let (Some(workspace), Some(closed)) = (workspace.upgrade(), closed.upgrade()) {
                    let mut current = workspace.layout_review_flyout.borrow_mut();
                    if current.as_ref() == Some(&closed) {
                        current.take();
                    }
                }
            })
            .detach();

        let previous = self.layout_review_flyout.borrow_mut().take();
        if let Some(previous) = previous {
            previous.hide();
        }
        *self.layout_review_flyout.borrow_mut() = Some(popup.clone());
        popup.show_at(anchor);
        Ok(())
    }
}

fn geometry(title: &str, items: Vec<ReviewGeometry>) -> Ref<Expander> {
    let changes = items
        .into_iter()
        .map(|item| {
            format!(
                "{} · {} → {}",
                item.label,
                dimensions(item.before),
                dimensions(item.after)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let geometry = Expander::new();
    geometry.set_header(Some(Rc::new(title.to_owned())));
    geometry.set_horizontal_alignment(HorizontalAlignment::Stretch);
    geometry.set_horizontal_content_alignment(HorizontalAlignment::Stretch);
    let lines = ScrollViewer::new();
    lines.set_max_height(128.0);
    lines.set_content(Some(Control::boxed(label(&changes))));
    geometry.set_content(Some(Control::boxed(lines)));
    geometry
}

fn comparison(
    name: &str,
    capture: PreviewStageImage,
    backing: Option<Rc<dyn IBrush>>,
) -> Result<Ref<StackPanel>, String> {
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
    let artboard = Border::new();
    artboard.set_background(backing);
    artboard.set_child(Some(image.upcast::<Control>()));
    panel.children().add(artboard.upcast::<Control>());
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
