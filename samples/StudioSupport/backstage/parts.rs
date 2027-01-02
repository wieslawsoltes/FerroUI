//! How the pages look.

use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::{FontWeight, TextWrapping};
use ferroui_base::{IntoRef, Ref, Thickness};
use ferroui_controls::{Button, ComboBox, Control, StackPanel, TextBlock, TextBox, ToolTip};
use ferroui_controls_office::OfficeIcon;
use std::rc::Rc;

pub fn text(value: &str) -> Ref<TextBlock> {
    let text = TextBlock::new();
    text.set_text(Some(value));
    text.set_text_wrapping(TextWrapping::Wrap);
    text
}

pub fn heading(value: &str) -> Ref<TextBlock> {
    let text = text(value);
    text.set_font_size(18.0);
    text.set_font_weight(FontWeight::SemiBold);
    text.set_margin(Thickness::new(0.0, 12.0, 0.0, 2.0));
    text
}

pub fn stack(orientation: Orientation, spacing: f64) -> Ref<StackPanel> {
    let stack = StackPanel::new();
    stack.set_orientation(orientation);
    stack.set_spacing(spacing);
    stack
}

/// A name with something to edit beside it.
pub fn row(name: &str, control: impl IntoRef<Control>) -> Ref<StackPanel> {
    let row = stack(Orientation::Horizontal, 12.0);
    let label = text(name);
    label.set_width(110.0);
    label.set_vertical_alignment(VerticalAlignment::Center);
    row.children().add(label);
    row.children().add(control.into_ref());
    row
}

pub fn input(name: &str) -> Ref<TextBox> {
    let input = TextBox::new();
    input.set_width(340.0);
    input.set_placeholder_text(Some(&format!("Add {}", name.to_lowercase())));
    input
}

/// A list of names, of which the first is chosen.
pub fn choice(names: &[&str]) -> Ref<ComboBox> {
    let choice = ComboBox::new();
    for name in names {
        choice.items().add(Some(Rc::new((*name).to_owned())));
    }
    choice.set_selected_index(0);
    choice.set_width(210.0);
    choice
}

/// A button with an icon and a line that says what it does.
pub fn action(icon: &str, label: &str, about: &str, run: impl Fn() + 'static) -> Ref<Button> {
    let content = stack(Orientation::Horizontal, 14.0);
    if let Some(icon) = OfficeIcon::of(icon) {
        icon.set_width(28.0);
        icon.set_height(28.0);
        icon.set_vertical_alignment(VerticalAlignment::Center);
        content.children().add(icon);
    }
    let lines = stack(Orientation::Vertical, 2.0);
    let name = text(label);
    name.set_font_weight(FontWeight::SemiBold);
    lines.children().add(name);
    if !about.is_empty() {
        let about = text(about);
        about.set_font_size(12.0);
        about.set_max_width(360.0);
        lines.children().add(about);
    }
    content.children().add(lines);
    let button = Button::new();
    button.set_content(Some(Control::boxed(&content)));
    button.set_min_width(440.0);
    button.set_padding(Thickness::new(14.0, 10.0, 14.0, 10.0));
    button.set_horizontal_content_alignment(HorizontalAlignment::Left);
    ToolTip::set_tip(&button, Some(Rc::new(label.to_owned())));
    button.click(move |_, _| run());
    button
}
