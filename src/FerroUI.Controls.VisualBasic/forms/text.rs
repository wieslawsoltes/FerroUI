//! The box that the user writes in: one that looks the same in all themes, without an edge and a
//! background of its own.

use super::look::HIGHLIGHT;
use crate::style::brush;
use ferroui_base::controls::NameScopeRef;
use ferroui_base::data::{BindingMode, TemplateBinding};
use ferroui_base::layout::Layoutable;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::presenters::TextPresenter;
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::templates::{FuncControlTemplate, FuncTemplateNameScopeExtensions, IControlTemplate};
use ferroui_controls::{Border, Control, Decorator, ScrollViewer, TextBox};
use std::rc::Rc;

fn template(_: &Ref<TextBox>, scope: &NameScopeRef) -> Ref<Control> {
    let presenter = TextPresenter::new();
    presenter.set_name(Some("PART_TextPresenter".to_owned()));
    presenter.bind_binding(
        TextPresenter::text_property().as_property(),
        &TemplateBinding::new(TextBox::text_property().as_property()).with_mode(BindingMode::TwoWay),
    );
    for (target, source) in [
        (TextPresenter::caret_index_property().as_property(), TextBox::caret_index_property().as_property()),
        (TextPresenter::caret_brush_property().as_property(), TextBox::caret_brush_property().as_property()),
        (TextPresenter::selection_start_property().as_property(), TextBox::selection_start_property().as_property()),
        (TextPresenter::selection_end_property().as_property(), TextBox::selection_end_property().as_property()),
        (TextPresenter::selection_brush_property().as_property(), TextBox::selection_brush_property().as_property()),
        (
            TextPresenter::selection_foreground_brush_property().as_property(),
            TextBox::selection_foreground_brush_property().as_property(),
        ),
        (TextPresenter::password_char_property().as_property(), TextBox::password_char_property().as_property()),
        (TextPresenter::text_alignment_property().as_property(), TextBox::text_alignment_property().as_property()),
        (TextPresenter::text_wrapping_property().as_property(), TextBox::text_wrapping_property().as_property()),
        (Layoutable::vertical_alignment_property().as_property(), TextBox::vertical_content_alignment_property().as_property()),
    ] {
        presenter.bind_binding(target, &TemplateBinding::new(source));
    }
    let viewer = ScrollViewer::new();
    viewer.set_name(Some("PART_ScrollViewer".to_owned()));
    for (target, source) in [
        (
            ScrollViewer::horizontal_scroll_bar_visibility_property().as_property(),
            ScrollViewer::horizontal_scroll_bar_visibility_property().as_property(),
        ),
        (
            ScrollViewer::vertical_scroll_bar_visibility_property().as_property(),
            ScrollViewer::vertical_scroll_bar_visibility_property().as_property(),
        ),
    ] {
        viewer.bind_binding(target, &TemplateBinding::new(source));
    }
    viewer.set_content(Some(Control::boxed(presenter.register_in_name_scope(&**scope))));
    let border = Border::new();
    // Clicks beside the text belong to it, too.
    border.set_background(Some(brush(0x0100_0000)));
    border.bind_binding(
        Decorator::padding_property().as_property(),
        &TemplateBinding::new(TemplatedControl::padding_property().as_property()),
    );
    border.set_child(Some(viewer.register_in_name_scope(&**scope).upcast::<Control>()));
    border.upcast()
}

/// A box for a text that is drawn by the control around it.
pub(super) fn text_box() -> Ref<TextBox> {
    let input = TextBox::new();
    let template: Rc<dyn IControlTemplate> = FuncControlTemplate::for_type::<TextBox>(template);
    input.set_template(Some(template));
    input.set_min_height(0.0);
    input.set_min_width(0.0);
    input.set_background(None);
    input.set_border_thickness(Thickness::default());
    input.set_selection_brush(Some(brush(HIGHLIGHT)));
    input.set_selection_foreground_brush(Some(brush(0xFFFF_FFFF)));
    input.set_focus_adorner(None);
    input.set_is_tab_stop(false);
    input
}
