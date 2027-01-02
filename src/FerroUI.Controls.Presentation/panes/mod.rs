//! The panes at the side of the editor.

mod accessibility;
mod animation;
mod comments;
mod compare;
mod diagram;
pub(crate) mod form;
mod format;
mod quiet;
mod reuse;
mod rows;
mod selection;
mod spelling;
mod text;

use crate::editor::{EditorPane, PresentationEditor};
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::media::{Color, FontWeight};
use ferroui_base::{Ref, Thickness, WeakRef};
use ferroui_controls::{Button, Control, Dock, DockPanel, ScrollViewer};
use form::label;
use std::rc::Rc;

/// A pane that shows something of an editor while it is open.
pub(crate) trait Pane {
    fn control(&self) -> Ref<Control>;

    /// Shows an editor, or nothing any more.
    fn set_editor(&self, editor: Option<&PresentationEditor>);

    /// Opens a part of the pane by its heading. Returns whether it is there.
    fn show_section(&self, _title: &str) -> bool {
        false
    }
}

pub(crate) fn create(kind: EditorPane) -> Rc<dyn Pane> {
    match kind {
        EditorPane::Format => format::FormatPane::create(),
        EditorPane::Animation => animation::AnimationPane::create(),
        EditorPane::Comments => comments::CommentsPane::create(),
        EditorPane::Selection => selection::SelectionPane::create(),
        EditorPane::Reuse => reuse::ReusePane::create(),
        EditorPane::Spelling => spelling::SpellingPane::create(),
        EditorPane::Accessibility => accessibility::AccessibilityPane::create(),
        EditorPane::Compare => compare::ComparePane::create(),
        EditorPane::DiagramText => diagram::DiagramPane::create(),
    }
}

/// A button without an edge, as in the heading of a pane.
pub(crate) fn flat_button(text: &str, name: &str) -> Ref<Button> {
    let button = Button::new();
    button.set_content(Some(Rc::new(text.to_owned())));
    button.classes().add("flat");
    button.set_background(Some(crate::util::solid(Color::from_argb(0, 0, 0, 0))));
    button.set_border_thickness(Thickness::uniform(0.0));
    button.set_padding(Thickness::new(6.0, 2.0, 6.0, 2.0));
    ferroui_controls::ToolTip::set_tip(&button, Some(Rc::new(name.to_owned())));
    ferroui_controls::automation::AutomationProperties::set_name(&button, Some(name));
    button
}

/// The heading and the button to close a pane around its content, which scrolls.
pub(crate) fn frame(
    title: &str,
    editor: &Rc<std::cell::RefCell<Option<WeakRef<PresentationEditor>>>>,
    top: Option<Ref<Control>>,
    content: Ref<Control>,
) -> Ref<DockPanel> {
    let frame = DockPanel::new();
    let heading = DockPanel::new();
    heading.set_margin(Thickness::new(12.0, 8.0, 6.0, 6.0));
    let close = flat_button("✕", "Close");
    let weak = Rc::clone(editor);
    close.click(move |_, _| {
        let editor = weak.borrow().as_ref().and_then(WeakRef::upgrade);
        if let Some(editor) = editor {
            editor.show_pane(None);
        }
    });
    DockPanel::set_dock(&close, Dock::Right);
    heading.children().add(close);
    let text = label(title);
    text.set_font_size(15.0);
    text.set_font_weight(FontWeight::SemiBold);
    text.set_vertical_alignment(VerticalAlignment::Center);
    heading.children().add(text);
    DockPanel::set_dock(&heading, Dock::Top);
    frame.children().add(heading);
    if let Some(top) = top {
        top.set_margin(Thickness::new(12.0, 0.0, 12.0, 8.0));
        DockPanel::set_dock(&top, Dock::Top);
        frame.children().add(top);
    }
    let viewer = ScrollViewer::new();
    content.set_margin(Thickness::new(12.0, 0.0, 12.0, 12.0));
    viewer.set_content(Some(Rc::new(content)));
    frame.children().add(viewer);
    frame
}
