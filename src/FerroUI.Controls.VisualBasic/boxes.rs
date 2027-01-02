//! Message boxes and boxes for a text, as `MsgBox` and `InputBox` show them.

use crate::desk::{Desk, DeskWindow, WindowOptions};
use crate::style::{brush, button, button_row, label, stack, themed, Role};
use ferroui_base::input::{KeyEventArgs, KeyModifiers};
use ferroui_base::interactivity::Interactive;
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::FontWeight;
use ferroui_base::{CornerRadius, IntoRef, Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Border, Button, Control, ScrollViewer, TextBlock, TextBox};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The widest line of a message.
const WIDEST: f64 = 460.0;

/// A button of a message box, with the number that `MsgBox` gives for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageButton {
    Ok = 1,
    Cancel = 2,
    Abort = 3,
    Retry = 4,
    Ignore = 5,
    Yes = 6,
    No = 7,
}

impl MessageButton {
    pub const fn number(self) -> i32 {
        self as i32
    }

    const fn caption(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Cancel => "Cancel",
            Self::Abort => "Abort",
            Self::Retry => "Retry",
            Self::Ignore => "Ignore",
            Self::Yes => "Yes",
            Self::No => "No",
        }
    }
}

/// The picture of a message box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageIcon {
    Critical,
    Question,
    Exclamation,
    Information,
}

/// What the number for the buttons of `MsgBox` says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageOptions {
    pub buttons: &'static [MessageButton],
    pub icon: Option<MessageIcon>,
    /// The place of the button that Enter presses.
    pub usual: usize,
    /// The text is at the right.
    pub is_right: bool,
}

impl MessageOptions {
    /// Reads the number, such as 36 for Yes and No with a question mark.
    pub fn of(number: i32) -> Self {
        use MessageButton::{Abort, Cancel, Ignore, No, Ok, Retry, Yes};
        let buttons: &[MessageButton] = match number & 0xF {
            1 => &[Ok, Cancel],
            2 => &[Abort, Retry, Ignore],
            3 => &[Yes, No, Cancel],
            4 => &[Yes, No],
            5 => &[Retry, Cancel],
            _ => &[Ok],
        };
        let icon = match number & 0xF0 {
            16 => Some(MessageIcon::Critical),
            32 => Some(MessageIcon::Question),
            48 => Some(MessageIcon::Exclamation),
            64 => Some(MessageIcon::Information),
            _ => None,
        };
        let usual = ((number >> 8 & 3) as usize).min(buttons.len() - 1);
        Self { buttons, icon, usual, is_right: number & 0x8_0000 != 0 }
    }

    /// What closing the box means. Without Cancel it can be closed only when OK is the only button.
    fn closed(&self) -> Option<MessageButton> {
        match self.buttons {
            [only] => Some(*only),
            several => several.iter().copied().find(|button| *button == MessageButton::Cancel),
        }
    }
}

fn icon(icon: MessageIcon) -> Ref<Border> {
    let (color, sign) = match icon {
        MessageIcon::Critical => (0xFFC4_2B1C, "\u{d7}"),
        MessageIcon::Question => (0xFF00_5FB8, "?"),
        MessageIcon::Exclamation => (0xFFB3_6B00, "!"),
        MessageIcon::Information => (0xFF00_5FB8, "i"),
    };
    let text = label(sign);
    text.set_foreground(Some(brush(0xFFFF_FFFF)));
    text.set_font_size(20.0);
    text.set_font_weight(FontWeight::Bold);
    text.set_horizontal_alignment(HorizontalAlignment::Center);
    let circle = Border::new();
    circle.set_background(Some(brush(color)));
    circle.set_corner_radius(CornerRadius::uniform(16.0));
    circle.set_width(32.0);
    circle.set_height(32.0);
    circle.set_vertical_alignment(VerticalAlignment::Top);
    circle.set_child(Some(text.into_ref()));
    circle
}

fn message(text: &str) -> Ref<TextBlock> {
    let text = label(text);
    text.set_max_width(WIDEST);
    themed(&text, |text| text.set_foreground(Some(Role::Text.of(text))));
    text
}

/// Something that happens once, whichever button or key does it.
pub(crate) struct Once<T>(Cell<Option<Work<T>>>);

type Work<T> = Box<dyn FnOnce(T)>;

impl<T: 'static> Once<T> {
    pub fn new(run: impl FnOnce(T) + 'static) -> Rc<Self> {
        Rc::new(Self(Cell::new(Some(Box::new(run)))))
    }

    pub fn run(&self, value: T) {
        if let Some(run) = self.0.take() {
            run(value);
        }
    }
}

/// The window of a question, once it is there, for the handlers of its buttons.
#[derive(Clone, Default)]
pub(crate) struct Own(Rc<RefCell<Weak<DeskWindow>>>);

impl Own {
    pub fn set(&self, window: &Rc<DeskWindow>) {
        *self.0.borrow_mut() = Rc::downgrade(window);
    }

    pub fn close(&self) {
        let window = self.0.borrow().upgrade();
        if let Some(window) = window {
            window.close();
        }
    }
}

impl Desk {
    /// Shows a message with buttons of any names. Gives back the place of the button; closing the box
    /// gives that of `closed`.
    pub(crate) fn choose(
        &self,
        title: &str,
        text: &str,
        picture: Option<MessageIcon>,
        (names, usual, closed): (&[&str], usize, Option<usize>),
        done: impl FnOnce(usize) + 'static,
    ) -> Rc<DeskWindow> {
        let (own, done) = (Own::default(), Once::new(done));
        let pressed = |at: usize| {
            let (own, done) = (own.clone(), done.clone());
            move || {
                own.close();
                done.run(at);
            }
        };
        let text = message(text);
        let scroll = ScrollViewer::new();
        scroll.set_max_height(420.0);
        scroll.set_content(Some(Rc::new((&text).into_ref() as Ref<Control>)));
        let mut line: Vec<Ref<Control>> = Vec::new();
        line.extend(picture.map(|picture| icon(picture).into_ref()));
        line.push(scroll.into_ref());
        let line = stack(Orientation::Horizontal, 16.0, line);
        let buttons: Vec<Ref<Button>> = names.iter().enumerate().map(|(at, name)| button(name, pressed(at))).collect();
        let first = buttons.get(usual).cloned();
        // The first letter of a button presses it, as in the boxes of Windows.
        let letters: Vec<(char, Box<dyn Fn()>)> = names
            .iter()
            .enumerate()
            .filter_map(|(at, name)| Some((name.chars().next()?, Box::new(pressed(at)) as Box<dyn Fn()>)))
            .collect();
        let row = button_row(buttons);
        row.set_margin(Thickness::new(0.0, 20.0, 0.0, 0.0));
        let content = stack(Orientation::Vertical, 0.0, vec![line.into_ref(), row.into_ref()]);
        content.set_min_width(240.0);
        let mut options = WindowOptions { can_close: closed.is_some(), ..WindowOptions::new(title) };
        if let Some(first) = &first {
            options = options.first(first);
        }
        if let Some(closed) = closed {
            let close = pressed(closed);
            options = options.closing(move || {
                close();
                false
            });
        }
        let keys = move |_: &Interactive, e: &KeyEventArgs| {
            if !matches!(e.key_modifiers, KeyModifiers::NONE | KeyModifiers::ALT) {
                return;
            }
            let key = format!("{:?}", e.key);
            if let Some((_, press)) = letters.iter().find(|(letter, _)| key.len() == 1 && key.starts_with(*letter)) {
                e.set_handled(true);
                press();
            }
        };
        let window = self.open(options, &content);
        window.listen_keys(keys);
        own.set(&window);
        window
    }

    /// Shows a message as `MsgBox` does. `done` gets the button.
    pub fn message(
        &self,
        title: &str,
        text: &str,
        options: &MessageOptions,
        done: impl FnOnce(MessageButton) + 'static,
    ) -> Rc<DeskWindow> {
        let names: Vec<&str> = options.buttons.iter().map(|button| button.caption()).collect();
        let closed = options.closed().and_then(|closed| options.buttons.iter().position(|button| *button == closed));
        let buttons = options.buttons;
        let window = self.choose(title, text, options.icon, (&names, options.usual, closed), move |at| done(buttons[at]));
        if options.is_right {
            window.align_right();
        }
        window
    }

    /// Asks for a text as `InputBox` does. `done` gets it, or nothing when the user cancels.
    pub fn input(
        &self,
        title: &str,
        text: &str,
        usual: &str,
        done: impl FnOnce(Option<String>) + 'static,
    ) -> (Rc<DeskWindow>, Ref<TextBox>) {
        let (own, done) = (Own::default(), Once::new(done));
        let input = TextBox::new();
        input.set_text(Some(usual));
        input.select_all();
        input.set_min_width(320.0);
        AutomationProperties::set_name(&input, Some(text));
        let accept = {
            let (own, done, input) = (own.clone(), done.clone(), input.clone());
            move || {
                let text = input.text().unwrap_or_default().to_string();
                own.close();
                done.run(Some(text));
            }
        };
        let cancel = {
            let own = own.clone();
            move || {
                own.close();
                done.run(None);
            }
        };
        let row = button_row(vec![button("OK", accept.clone()), button("Cancel", cancel.clone())]);
        let content = stack(Orientation::Vertical, 14.0, vec![message(text).into_ref(), (&input).into_ref(), row.into_ref()]);
        content.set_max_width(WIDEST);
        let closing = move || {
            cancel();
            false
        };
        let window = self.open(WindowOptions::new(title).first(&input).accept(accept).closing(closing), &content);
        own.set(&window);
        (window, input)
    }
}
