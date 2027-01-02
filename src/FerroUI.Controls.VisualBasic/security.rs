//! Whether the macros of a file run: the bar that asks, and the setting.

use crate::desk::{Desk, WindowOptions};
use crate::style::{button, button_row, label, stack};
use ferroui_base::layout::{Orientation, VerticalAlignment};
use ferroui_base::media::FontWeight;
use ferroui_base::{AnyValue, IntoRef, Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Border, Button, Control, Dock, DockPanel, RadioButton, TextBlock};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What happens with the macros of a file that is opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MacroSecurity {
    /// They never run, and nothing says so.
    Disabled,
    /// They do not run until the user enables them for the file.
    #[default]
    Ask,
    /// They run at once. Files from others can do harm then.
    Enabled,
}

impl MacroSecurity {
    const ALL: [(Self, &'static str); 3] = [
        (Self::Disabled, "Disable macros without notification"),
        (Self::Ask, "Disable macros with notification"),
        (Self::Enabled, "Enable macros (not recommended; potentially dangerous code can run)"),
    ];

    /// Lets the user choose one.
    pub fn choose(self, desk: &Ref<Desk>, done: impl Fn(Self) + 'static) {
        let chosen = Rc::new(Cell::new(self));
        let mut rows: Vec<Ref<Control>> = vec![label("Macros in files that are opened:").into_ref()];
        let mut first = None;
        for (value, text) in Self::ALL {
            let choice = RadioButton::new();
            choice.set_content(Some(Rc::new(text.to_owned())));
            choice.set_is_checked(Some(value == self));
            let chosen = chosen.clone();
            choice.click(move |_, _| chosen.set(value));
            if value == self {
                first = Some(choice.clone());
            }
            rows.push(choice.into_ref());
        }
        let window: Rc<RefCell<Option<std::rc::Weak<crate::DeskWindow>>>> = Rc::default();
        let close = {
            let window = window.clone();
            move || {
                if let Some(window) = window.borrow().as_ref().and_then(std::rc::Weak::upgrade) {
                    window.close();
                }
            }
        };
        let done = Rc::new(done);
        let accept = {
            let (chosen, close, done) = (chosen, close.clone(), done);
            move || {
                close();
                done(chosen.get());
            }
        };
        let ok = button("OK", accept.clone());
        rows.push(button_row(vec![ok.clone(), button("Cancel", close)]).into_ref());
        let content = stack(Orientation::Vertical, 10.0, rows);
        let mut options = WindowOptions::new("Macro Settings").accept(accept);
        options = match first {
            Some(first) => options.first(&first),
            None => options.first(&ok),
        };
        *window.borrow_mut() = Some(Rc::downgrade(&desk.open(options, &content)));
    }
}

/// What a button does, which can be changed.
type Action = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// A bar above a document that says something about its macros.
pub struct MacroBar {
    bar: Ref<Border>,
    heading: Ref<TextBlock>,
    text: Ref<TextBlock>,
    action: Ref<Button>,
    run: Action,
}

impl Default for MacroBar {
    fn default() -> Self {
        Self::new()
    }
}

/// The background of the bar, and its edge, in `0xAARRGGBB`.
const WARNING: (u32, u32) = (0xFFFF_F4CE, 0xFFE0_C97F);

impl MacroBar {
    /// A bar that is hidden.
    pub fn new() -> Self {
        let bar = Border::new();
        bar.set_background(Some(crate::style::brush(WARNING.0)));
        bar.set_border_brush(Some(crate::style::brush(WARNING.1)));
        bar.set_border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0));
        bar.set_padding(Thickness::new(10.0, 4.0, 6.0, 4.0));
        bar.set_is_visible(false);
        let (heading, text) = (label("SECURITY WARNING"), label(""));
        heading.set_font_weight(FontWeight::SemiBold);
        // The bar has the same colors in every theme.
        for block in [&heading, &text] {
            block.set_foreground(Some(crate::style::brush(0xFF1B_1B1B)));
            block.set_margin(Thickness::new(0.0, 0.0, 12.0, 0.0));
        }
        let run = Action::default();
        let action = {
            let run = run.clone();
            button("Enable Content", move || {
                let run = run.borrow().clone();
                if let Some(run) = run {
                    run();
                }
            })
        };
        let hidden = bar.downgrade();
        let close = button("✕", move || {
            if let Some(bar) = hidden.upgrade() {
                bar.set_is_visible(false);
            }
        });
        close.set_min_width(28.0);
        AutomationProperties::set_name(&close, Some("Close this message"));
        for own in [&action, &close] {
            own.set_background(Some(crate::style::brush(0xFFFF_FFFF)));
            own.set_foreground(Some(crate::style::brush(0xFF1B_1B1B)));
            own.set_vertical_alignment(VerticalAlignment::Center);
        }
        let row = DockPanel::new();
        row.set_last_child_fill(true);
        for (control, dock) in
            [(heading.clone().into_ref(), Dock::Left), (close.into_ref(), Dock::Right)] as [(Ref<Control>, Dock); 2]
        {
            DockPanel::set_dock(&control, dock);
            row.children().add(control);
        }
        row.children().add(stack(Orientation::Horizontal, 0.0, vec![text.clone().into_ref(), action.clone().into_ref()]));
        bar.set_child(Some(row.into_ref()));
        Self { bar, heading, text, action, run }
    }

    /// The control, for a place above the document.
    pub fn control(&self) -> &Ref<Border> {
        &self.bar
    }

    /// Shows a text with a button. An empty name makes none.
    pub fn show(&self, heading: &str, text: &str, button: &str, run: impl Fn() + 'static) {
        self.heading.set_text(Some(heading));
        self.text.set_text(Some(text));
        self.action.set_content(Some(Rc::new(button.to_owned()) as Rc<dyn AnyValue>));
        self.action.set_is_visible(!button.is_empty());
        *self.run.borrow_mut() = Some(Rc::new(run));
        self.bar.set_is_visible(true);
    }

    pub fn hide(&self) {
        self.bar.set_is_visible(false);
    }

    pub fn is_shown(&self) -> bool {
        self.bar.is_visible()
    }

    /// What the bar says.
    pub fn message(&self) -> String {
        self.text.text().map(|text| text.to_string()).unwrap_or_default()
    }
}
