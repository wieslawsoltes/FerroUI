//! The colors that the windows take from the theme of the application, and small controls.

use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Color, IBrush, TextWrapping};
use ferroui_base::{IntoRef, ObjectType, Ref, StyledElement, Thickness, Upcast};
use ferroui_controls::{Border, Button, Control, StackPanel, TextBlock};
use std::rc::Rc;

/// What a color is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Background,
    /// Bars, headings and what stands out from the background.
    Raised,
    Edge,
    Text,
    Muted,
}

impl Role {
    /// The names of the color in the themes of FerroUI, and the one without a theme.
    const fn keys(self) -> ([&'static str; 3], u32) {
        match self {
            Self::Background => (
                ["SystemControlBackgroundAltHighBrush", "SolidBackgroundFillColorBaseBrush", "ThemeBackgroundBrush"],
                0xFFFF_FFFF,
            ),
            Self::Raised => (
                ["SystemControlBackgroundChromeMediumLowBrush", "SolidBackgroundFillColorSecondaryBrush", "ThemeControlLowBrush"],
                0xFFF0_F0F0,
            ),
            Self::Edge => {
                (["SystemControlForegroundBaseLowBrush", "CardStrokeColorDefaultBrush", "ThemeBorderLowBrush"], 0xFFC0_C0C0)
            }
            Self::Text => {
                (["SystemControlForegroundBaseHighBrush", "TextFillColorPrimaryBrush", "ThemeForegroundBrush"], 0xFF00_0000)
            }
            Self::Muted => (
                ["SystemControlForegroundBaseMediumBrush", "TextFillColorSecondaryBrush", "ThemeForegroundLowBrush"],
                0xFF60_6060,
            ),
        }
    }

    /// The color that an element has for it.
    pub fn of(self, element: &StyledElement) -> Rc<dyn IBrush> {
        let (keys, usual) = self.keys();
        let theme = element.actual_theme_variant();
        let found = keys.iter().find_map(|key| {
            let value = element.try_find_resource(&(*key).into(), theme.as_ref())??;
            ferroui_base::metadata::from_markup_value::<Rc<dyn IBrush>>(&Some(value))
        });
        found.unwrap_or_else(|| brush(usual))
    }
}

/// A brush with a color `0xAARRGGBB`.
pub(crate) fn brush(color: u32) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(Color::from_uint32(color)))
}

/// Sets colors of an element when it comes into a window, and again when the theme changes.
pub(crate) fn themed<T: ObjectType + Upcast<Control>>(element: &Ref<T>, paint: impl Fn(&T) + 'static) {
    let paint = Rc::new(paint);
    let weak = element.downgrade();
    let apply = move || {
        if let Some(element) = weak.upgrade() {
            paint(&element);
        }
    };
    let control: Ref<Control> = element.clone().upcast();
    let changed = apply.clone();
    control.attached_to_visual_tree(move |_| changed()).detach();
    control.actual_theme_variant_changed(apply).detach();
}

pub(crate) fn label(text: &str) -> Ref<TextBlock> {
    let label = TextBlock::new();
    label.set_text(Some(text));
    label.set_vertical_alignment(VerticalAlignment::Center);
    label.set_text_wrapping(TextWrapping::Wrap);
    label
}

pub(crate) fn button(text: &str, run: impl Fn() + 'static) -> Ref<Button> {
    let button = Button::new();
    button.set_content(Some(Rc::new(text.to_owned())));
    button.set_min_width(76.0);
    button.set_horizontal_content_alignment(HorizontalAlignment::Center);
    button.click(move |_, _| run());
    button
}

/// Controls in a row or below each other.
pub(crate) fn stack(orientation: Orientation, spacing: f64, controls: Vec<Ref<Control>>) -> Ref<StackPanel> {
    let stack = StackPanel::new();
    stack.set_orientation(orientation);
    stack.set_spacing(spacing);
    for control in controls {
        stack.children().add(control);
    }
    stack
}

/// The buttons at the end of a window.
pub(crate) fn button_row(buttons: Vec<Ref<Button>>) -> Ref<StackPanel> {
    let row = stack(Orientation::Horizontal, 8.0, buttons.into_iter().map(IntoRef::into_ref).collect());
    row.set_horizontal_alignment(HorizontalAlignment::Right);
    row
}

/// A frame with the colors of the theme.
pub(crate) fn frame(background: Role, edges: Thickness) -> Ref<Border> {
    let border = Border::new();
    border.set_border_thickness(edges);
    themed(&border, move |border| {
        border.set_background(Some(background.of(border)));
        border.set_border_brush(Some(Role::Edge.of(border)));
    });
    border
}
