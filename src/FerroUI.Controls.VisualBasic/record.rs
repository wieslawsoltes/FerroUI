//! The dialog that asks what a macro is called before it is recorded.

use crate::boxes::{Once, Own};
use crate::desk::{Desk, DeskWindow, WindowOptions};
use crate::list::is_name;
use crate::style::{button, button_row, label, stack, themed, Role};
use crate::{MessageButton, MessageOptions};
use ferroui_base::layout::Orientation;
use ferroui_base::media::TextWrapping;
use ferroui_base::{AnyValue, IntoRef, Ref};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{ComboBox, Control, TextBlock, TextBox};
use std::rc::Rc;

/// A macro that somebody is about to record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewMacro {
    pub name: String,
    pub description: String,
    /// The key that runs it: `m` for Ctrl+m and `M` for Ctrl+Shift+M.
    pub key: Option<char>,
    /// Which one of [`RecordOptions::places`] gets it.
    pub place: usize,
}

/// Whether a macro can have its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameCheck {
    Free,
    /// There is one with this name, which the new one can replace.
    Taken,
    /// Why it cannot be recorded.
    Refused(String),
}

/// What the dialog shows.
pub struct RecordOptions {
    /// The name that is offered.
    pub name: String,
    /// Where the macro can be stored, such as "This Workbook".
    pub places: Vec<String>,
    /// Whether the macro can have a key with Ctrl.
    pub has_key: bool,
    pub check: Rc<dyn Fn(&NewMacro) -> NameCheck>,
}

const TITLE: &str = "Record Macro";
const WIDTH: f64 = 340.0;

impl RecordOptions {
    /// Shows the dialog. `done` gets what the user gave, unless they cancel.
    pub fn ask(self, desk: &Ref<Desk>, done: impl FnOnce(NewMacro) + 'static) -> Rc<DeskWindow> {
        let text = |words: &str| -> Ref<TextBlock> {
            let text = label(words);
            themed(&text, |text| text.set_foreground(Some(Role::Text.of(text))));
            text
        };
        let input = |name: &str, value: &str| {
            let input = TextBox::new();
            input.set_text(Some(value));
            AutomationProperties::set_name(&input, Some(name));
            input
        };
        let name = input("Macro name", &self.name);
        name.set_width(WIDTH);
        name.select_all();
        let key = input("Shortcut key", "");
        key.set_max_length(1);
        key.set_width(56.0);
        let place = ComboBox::new();
        for name in &self.places {
            place.items().add(Some(Rc::new(name.clone()) as Rc<dyn AnyValue>));
        }
        place.set_selected_index(0);
        place.set_width(WIDTH);
        AutomationProperties::set_name(&place, Some("Store macro in"));
        let description = input("Description", "");
        description.set_accepts_return(true);
        description.set_text_wrapping(TextWrapping::Wrap);
        description.set_height(70.0);
        description.set_width(WIDTH);

        let (own, done, check) = (Own::default(), Once::new(done), self.check);
        let accept = {
            let (own, name, key, place, description) =
                (own.clone(), name.clone(), key.clone(), place.clone(), description.clone());
            let desk = desk.downgrade();
            move || {
                let Some(desk) = desk.upgrade() else { return };
                let made = NewMacro {
                    name: name.text().unwrap_or_default().trim().to_owned(),
                    description: description.text().unwrap_or_default().trim().to_owned(),
                    key: key.text().unwrap_or_default().chars().next().filter(|key| key.is_alphabetic()),
                    place: usize::try_from(place.selected_index()).unwrap_or(0),
                };
                let found = if is_name(&made.name) {
                    check(&made)
                } else {
                    NameCheck::Refused(
                        "The name that you entered is not valid. It has to begin with a letter, and can have letters, \
                         digits and underscores, but must not be a word of Visual Basic."
                            .to_owned(),
                    )
                };
                let (own, done) = (own.clone(), done.clone());
                match found {
                    NameCheck::Free => {
                        own.close();
                        done.run(made);
                    }
                    NameCheck::Refused(why) => {
                        desk.message(TITLE, &why, &MessageOptions::of(48), |_| {});
                    }
                    NameCheck::Taken => {
                        let text =
                            format!("A macro named '{}' already exists. Do you want to replace the existing macro?", made.name);
                        desk.message(TITLE, &text, &MessageOptions::of(4 + 48), move |button| {
                            if button == MessageButton::Yes {
                                own.close();
                                done.run(made);
                            }
                        });
                    }
                }
            }
        };
        let cancel = {
            let own = own.clone();
            move || own.close()
        };
        let mut rows: Vec<Ref<Control>> = vec![text("Macro name:").into_ref(), (&name).into_ref()];
        if self.has_key {
            rows.push(text("Shortcut key (a capital letter is pressed with Shift):").into_ref());
            rows.push(stack(Orientation::Horizontal, 8.0, vec![text("Ctrl+").into_ref(), key.into_ref()]).into_ref());
        }
        if self.places.len() > 1 {
            rows.push(text("Store macro in:").into_ref());
            rows.push(place.into_ref());
        }
        rows.push(text("Description:").into_ref());
        rows.push(description.into_ref());
        rows.push(button_row(vec![button("OK", accept.clone()), button("Cancel", cancel)]).into_ref());
        let content = stack(Orientation::Vertical, 8.0, rows);
        let window = desk.open(WindowOptions::new(TITLE).first(&name).accept(accept), &content);
        own.set(&window);
        window
    }
}
