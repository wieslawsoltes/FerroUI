//! The properties of a content control.

use super::form::{above, column, grid, heading, nothing, row, text, wide, Form};
use super::DialogButtons;
use crate::dates::pictures;
use ferroui_base::Thickness;
use ferroui_word_model::edit::Action;
use ferroui_word_model::*;
use std::cell::RefCell;
use std::rc::Rc;

pub(super) fn open(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let Some(placed) = session.read(|editor| editor.control()) else {
        return false;
    };
    let known = placed.control.clone();
    let text_of = |value: &Option<Str>| value.as_deref().unwrap_or_default().to_owned();
    let title = form.line(Some(&text_of(&known.title)));
    let tag = form.line(Some(&text_of(&known.tag)));
    let look = form.choice(
        &[
            (ControlAppearance::Box, "Bounding box"),
            (ControlAppearance::Tags, "Start/End tags"),
            (ControlAppearance::Hidden, "None"),
        ],
        Some(&known.appearance.unwrap_or(ControlAppearance::Box)),
    );
    let color = form.color(
        Some(known.color.unwrap_or(Color::Auto)),
        Some([0x80; 3]),
        None,
    );
    let temporary = form.check(
        "Remove content control when contents are edited",
        Some(known.temporary),
    );
    let lock = known.lock.unwrap_or(ControlLock::Unlocked);
    let keeps = form.check(
        "Content control cannot be deleted",
        Some(matches!(lock, ControlLock::Control | ControlLock::Both)),
    );
    let fixed = form.check(
        "Contents cannot be edited",
        Some(matches!(lock, ControlLock::Content | ControlLock::Both)),
    );
    let mut parts = vec![
        heading("General"),
        grid(
            "*,*",
            [
                above("Title", title.view()),
                above("Tag", tag.view()),
                above("Show as", look.view()),
                above("Color", color.view()),
            ],
        ),
        temporary.view(),
        heading("Locking"),
        keeps.view(),
        fixed.view(),
    ];
    let binding = known.binding();
    let path = binding.as_ref().map_or("", |binding| &*binding.path);
    let mapped = form.check("Show the data of the document", Some(binding.is_some()));
    if !path.is_empty() {
        let place = text(path);
        place.set_opacity(0.65);
        place.set_margin(Thickness::new(28.0, 0.0, 0.0, 0.0));
        parts.extend([heading("XML mapping"), mapped.view(), place.upcast()]);
    }

    // ----- What only controls of this kind have -----
    let multi = form.check(
        "Allow carriage returns (multiple paragraphs)",
        Some(matches!(known.kind, ControlKind::Text { multi_line: true })),
    );
    let date = match &known.kind {
        ControlKind::Date(date) => date.clone(),
        _ => ControlDate::default(),
    };
    let text_language = || session.ask(|editor| editor.format()).run.language;
    let language = date.language.clone().or_else(text_language);
    let picture = form.editable(
        &pictures(language.as_deref(), false),
        &text_of(&date.format),
    );
    let language = form.language(language.as_deref());
    let items = match &known.kind {
        ControlKind::ComboBox(list) | ControlKind::DropDown(list) => list.items.clone(),
        _ => Vec::new(),
    };
    let items: Rc<RefCell<Vec<(Str, Str)>>> = Rc::new(RefCell::new(items));
    let symbols = match &known.kind {
        ControlKind::CheckBox(check) => {
            [check.checked_symbol.clone(), check.unchecked_symbol.clone()]
        }
        _ => Default::default(),
    };
    let code = |symbol: &(Str, u16)| format!("{:04X}", symbol.1);
    let checked = form.line(Some(&code(&symbols[0])));
    let unchecked = form.line(Some(&code(&symbols[1])));
    let symbol_font = form.line(Some(&symbols[0].0));
    match &known.kind {
        ControlKind::Text { .. } => parts.extend([heading("Plain text"), multi.view()]),
        ControlKind::Date(_) => parts.extend([
            heading("Date picker"),
            above("Display the date like this", picture.view()),
            above("Language", language.view()),
        ]),
        ControlKind::CheckBox(_) => parts.extend([
            heading("Check box"),
            grid(
                "*,*",
                [
                    above("Checked symbol (code)", checked.view()),
                    above("Unchecked symbol (code)", unchecked.view()),
                    above("Font of the symbols", symbol_font.view()),
                    nothing(),
                ],
            ),
        ]),
        ControlKind::ComboBox(_) | ControlKind::DropDown(_) => {
            let names = |items: &[(Str, Str)]| -> Vec<String> {
                items
                    .iter()
                    .map(|(shown, stored)| match shown == stored {
                        true => shown.to_string(),
                        false => format!("{shown} ({stored})"),
                    })
                    .collect()
            };
            let list = form.list(&names(&items.borrow()), None, 120.0);
            let shown = form.line(Some(""));
            let stored = form.line(Some(""));
            let (own, view) = (items.clone(), list.clone());
            let (name, value) = (shown.clone(), stored.clone());
            let add = form.button("Add", move || {
                let name = name.get().trim().to_owned();
                if name.is_empty() {
                    return;
                }
                let value = Some(value.get().trim().to_owned()).filter(|value| !value.is_empty());
                let value = value.unwrap_or_else(|| name.clone());
                let mut items = own.borrow_mut();
                // Two items with one value could not be told apart.
                items.retain(|(_, stored)| **stored != *value);
                items.push((name.into(), value.into()));
                view.fill(&names(&items), Some(items.len() - 1));
            });
            let (own, view) = (items.clone(), list.clone());
            let remove = form.button("Remove", move || {
                let mut items = own.borrow_mut();
                if let Some(index) = view.get().filter(|index| *index < items.len()) {
                    items.remove(index);
                    view.fill(&names(&items), None);
                }
            });
            let shift = |name: &str, down: bool| {
                let (own, view) = (items.clone(), list.clone());
                form.button(name, move || {
                    let mut items = own.borrow_mut();
                    let Some(index) = view.get() else { return };
                    let other = if down {
                        index + 1
                    } else {
                        index.wrapping_sub(1)
                    };
                    if index < items.len() && other < items.len() {
                        items.swap(index, other);
                        view.fill(&names(&items), Some(other));
                    }
                })
            };
            let (up, down) = (shift("Move Up", false), shift("Move Down", true));
            parts.extend([
                heading("Items of the list"),
                grid(
                    "*,*",
                    [
                        above("Display name", shown.view()),
                        above("Value", stored.view()),
                    ],
                ),
                row([add.upcast(), remove.upcast(), up.upcast(), down.upcast()]),
                list.view(),
            ]);
        }
        _ => {}
    }
    let view = wide(column(parts), 440.0);
    let (tongue, own) = (language.clone(), picture.clone());
    let last = RefCell::new(language.get());
    form.on_change(move || {
        let (new, old) = (tongue.get(), last.borrow().clone());
        if new == old {
            return;
        }
        // The form that is chosen goes along with the language.
        let (from, to) = (
            pictures(old.as_deref(), false),
            pictures(new.as_deref(), false),
        );
        let index = from.iter().position(|picture| *picture == own.get());
        own.fill(&to);
        if let Some(same) = index.and_then(|index| to.get(index)) {
            own.set(same);
        }
        *last.borrow_mut() = new;
    });
    form.show(
        "Content Control Properties",
        view,
        DialogButtons::default(),
        move || {
            let some = |text: String| {
                Some(text.trim())
                    .filter(|text| !text.is_empty())
                    .map(Str::from)
            };
            let mut new = known.clone();
            (new.title, new.tag) = (some(title.get()), some(tag.get()));
            if let Some(look) = look.changed() {
                new.appearance = Some(look);
            }
            if let Some(color) = color.changed() {
                new.color = match color {
                    super::form::Picked::Color(Color::Auto) | super::form::Picked::None => None,
                    super::form::Picked::Color(color) => Some(color),
                };
            }
            new.temporary = temporary.is_on();
            if !mapped.is_on() && new.binding().is_some() {
                new.set_binding(None);
            }
            new.lock = match (keeps.is_on(), fixed.is_on()) {
                (true, true) => Some(ControlLock::Both),
                (true, false) => Some(ControlLock::Control),
                (false, true) => Some(ControlLock::Content),
                (false, false) => known.lock.and(Some(ControlLock::Unlocked)),
            };
            match &mut new.kind {
                ControlKind::Text { multi_line } => *multi_line = multi.is_on(),
                ControlKind::Date(date) => {
                    date.format = some(picture.get());
                    if let Some(language) = language.changed() {
                        date.language = Some(language);
                    }
                }
                ControlKind::ComboBox(list) | ControlKind::DropDown(list) => {
                    list.items.clone_from(&items.borrow());
                }
                ControlKind::CheckBox(check) => {
                    let font: Option<Str> = some(symbol_font.get());
                    for (symbol, field) in [
                        (&mut check.checked_symbol, &checked),
                        (&mut check.unchecked_symbol, &unchecked),
                    ] {
                        if let Some(font) = &font {
                            symbol.0 = font.clone();
                        }
                        if let Ok(code) = u16::from_str_radix(field.get().trim(), 16) {
                            symbol.1 = code;
                        }
                    }
                }
                _ => {}
            }
            session.edit(|editor| {
                editor.change(Action::Control, |editor| {
                    // A date is shown in its new form.
                    let date = match &new.kind {
                        ControlKind::Date(date) if new.kind != known.kind => date.value.clone(),
                        _ => None,
                    };
                    let is_changed = editor.change_control(&placed, |control| *control = new);
                    let date = date.as_deref().and_then(DateTime::parse);
                    if let Some((date, placed)) = date.zip(editor.control()) {
                        if !placed.control.shows_placeholder {
                            editor.set_control_date(&placed, date);
                        }
                    }
                    is_changed
                })
            });
            true
        },
    )
}
