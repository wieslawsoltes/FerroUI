//! The toolbox with the controls that can be drawn on a form.

use crate::editor::icons::VisualBasicIcon;
use crate::editor::VisualBasicEditor;
use crate::style::{brush, themed, Role};
use ferroui_base::input::{InputElement, PointerPressedEventArgs};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::{AnyValue, IntoRef, Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{Control, ToolTip, WrapPanel};
use ferroui_visualbasic_forms::{ItemClass, Schema};
use std::cell::Cell;
use std::rc::{Rc, Weak};

/// The controls in their order in Visual Basic 6.
const CLASSIC: [&str; 18] = [
    "PictureBox",
    "Label",
    "TextBox",
    "Frame",
    "CommandButton",
    "CheckBox",
    "OptionButton",
    "ComboBox",
    "ListBox",
    "HScrollBar",
    "VScrollBar",
    "Timer",
    "DriveListBox",
    "DirListBox",
    "FileListBox",
    "Shape",
    "Line",
    "Image",
];

/// The controls in their order in Office.
const TOOLS: [&str; 14] = [
    "Label",
    "TextBox",
    "ComboBox",
    "ListBox",
    "CheckBox",
    "OptionButton",
    "ToggleButton",
    "Frame",
    "CommandButton",
    "TabStrip",
    "MultiPage",
    "ScrollBar",
    "SpinButton",
    "Image",
];

/// The toolbox.
pub(in crate::editor) struct Toolbox {
    view: Ref<WrapPanel>,
    /// The first one is the arrow that selects.
    buttons: Vec<(Option<&'static ItemClass>, Ref<ToggleButton>)>,
    tool: Cell<Option<&'static ItemClass>>,
    /// The tool stays after a control was drawn.
    is_kept: Cell<bool>,
}

fn tool_button(name: &str) -> Ref<ToggleButton> {
    let button = ToggleButton::new();
    if let Some(icon) = VisualBasicIcon::of(name) {
        button.set_content(Some(Rc::new(icon.into_ref() as Ref<Control>)));
    }
    button.set_width(30.0);
    button.set_height(28.0);
    button.set_min_width(0.0);
    button.set_min_height(0.0);
    button.set_padding(Thickness::uniform(0.0));
    button.set_margin(Thickness::uniform(1.0));
    button.set_horizontal_content_alignment(HorizontalAlignment::Center);
    button.set_vertical_content_alignment(VerticalAlignment::Center);
    button.set_background(Some(brush(0)));
    button.set_border_thickness(Thickness::uniform(0.0));
    button.set_focusable(false);
    themed(&button, |button| button.set_foreground(Some(Role::Text.of(button))));
    button
}

impl Toolbox {
    pub fn new(owner: &Rc<VisualBasicEditor>) -> Rc<Self> {
        let view = WrapPanel::new();
        view.set_margin(Thickness::uniform(4.0));
        view.set_vertical_alignment(VerticalAlignment::Top);
        let office = TOOLS.iter().filter_map(|name| Schema::office().class(name));
        let classes = office.chain(CLASSIC.iter().filter_map(|name| Schema::classic().class(name))).map(Some);
        let mut buttons = Vec::new();
        for class in std::iter::once(None).chain(classes) {
            let (icon, name) =
                class.map_or(("SelectObjects".to_owned(), "Select Objects"), |own| (format!("Tool{}", own.name), own.name));
            let button = tool_button(&icon);
            ToolTip::set_tip(&button, Some(Rc::new(name.to_owned()) as Rc<dyn AnyValue>));
            AutomationProperties::set_name(&button, Some(name));
            let own: Weak<VisualBasicEditor> = Rc::downgrade(owner);
            // The second click of two keeps the tool.
            button.add_handler_with(
                InputElement::pointer_pressed_event(),
                move |_, e: &PointerPressedEventArgs| {
                    if let Some(editor) = own.upgrade() {
                        editor.choose_tool(class, e.click_count() == 2);
                        e.set_handled(true);
                    }
                },
                RoutingStrategies::TUNNEL,
                false,
            );
            let own = Rc::downgrade(owner);
            // For programs that press buttons for the user.
            button.click(move |_, _| {
                if let Some(editor) = own.upgrade() {
                    editor.choose_tool(class, false);
                }
            });
            view.children().add(button.clone());
            buttons.push((class, button));
        }
        let this = Rc::new(Self { view, buttons, tool: Cell::new(None), is_kept: Cell::new(false) });
        this.show();
        this.offer(false);
        this
    }

    /// Shows the controls for forms of Visual Basic 6, or those for forms of Office.
    pub fn offer(&self, is_classic: bool) {
        for (class, button) in &self.buttons {
            button.set_is_visible(class.is_none_or(|own| own.is_classic() == is_classic));
        }
        if self.tool.get().is_some_and(|own| own.is_classic() != is_classic) {
            self.tool.set(None);
            self.show();
        }
    }

    pub fn control(&self) -> Ref<Control> {
        (&self.view).into_ref()
    }

    fn show(&self) {
        let chosen = self.tool.get();
        for (class, button) in &self.buttons {
            button.set_is_checked(Some(match (class, chosen) {
                (Some(own), Some(chosen)) => std::ptr::eq(*own, chosen),
                (None, None) => true,
                _ => false,
            }));
        }
    }
}

impl VisualBasicEditor {
    /// Chooses what the pointer draws on the forms, or that it selects.
    pub(in crate::editor) fn choose_tool(&self, class: Option<&'static ItemClass>, is_kept: bool) {
        if let Some(toolbox) = &*self.toolbox.borrow() {
            toolbox.tool.set(class);
            toolbox.is_kept.set(is_kept && class.is_some());
            toolbox.show();
        }
        if let Some(window) = self.form_window() {
            window.surface.set_tool(class);
        }
    }

    /// The tool that the forms have.
    pub(in crate::editor) fn tool(&self) -> Option<&'static ItemClass> {
        self.toolbox.borrow().as_ref().and_then(|toolbox| toolbox.tool.get())
    }

    /// A control was drawn.
    pub(in crate::editor) fn tool_used(&self) {
        let is_kept = self.toolbox.borrow().as_ref().is_some_and(|toolbox| toolbox.is_kept.get());
        if !is_kept {
            self.choose_tool(None, false);
        }
    }
}
