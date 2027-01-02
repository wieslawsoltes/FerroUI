//! What a field of a form is: the dialog for text fields, check boxes and lists, and the one for
//! formulas.

use super::form::{above, column, grid, heading, row, wide, Form};
use super::DialogButtons;
use ferroui_word_model::edit::is_bookmark_name;
use ferroui_word_model::{
    FieldCode, FormCheck, FormData, FormKind, FormList, FormText, FormTextKind,
};
use std::cell::RefCell;
use std::rc::Rc;

/// Pictures for numbers.
const NUMBERS: [&str; 8] = [
    "#,##0",
    "#,##0.00",
    "$#,##0.00;($#,##0.00)",
    "0",
    "0%",
    "0.00",
    "0.00%",
    "0.0",
];
const CAPITALS: [&str; 4] = ["UPPERCASE", "LOWERCASE", "FIRST CAPITAL", "TITLE CASE"];

/// The formats that fit a kind of text.
fn formats(kind: FormTextKind) -> Vec<String> {
    let texts = |texts: &[&str]| texts.iter().map(|text| (*text).to_owned()).collect();
    match kind {
        FormTextKind::Regular => texts(&CAPITALS),
        FormTextKind::Number | FormTextKind::Calculated => texts(&NUMBERS),
        _ => crate::dates::pictures(None, kind == FormTextKind::CurrentTime),
    }
}

pub(super) fn open(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let Some(placed) = session.read(|editor| editor.form()) else {
        return false;
    };
    let known = placed.data.clone();
    let name = form.line(Some(&known.name));
    let enabled = form.check("Fill-in enabled", Some(known.is_enabled));
    let calculates = form.check("Calculate on exit", Some(known.calculates));
    let status = form.line(Some(&known.status));
    let help = form.line(Some(&known.help));
    let (own, read): (_, Rc<dyn Fn() -> FormKind>) = match known.kind.clone() {
        FormKind::Text(text) => text_field(form, text),
        FormKind::Check(check) => check_field(form, check),
        FormKind::List(list) => list_field(form, list),
    };
    let view = column([
        own,
        heading("Field settings"),
        above("Bookmark", name.view()),
        enabled.view(),
        calculates.view(),
        heading("Help text"),
        above("Status bar", status.view()),
        above("Help key (F1)", help.view()),
    ]);
    let title = match known.kind {
        FormKind::Text(_) => "Text Form Field Options",
        FormKind::Check(_) => "Check Box Form Field Options",
        FormKind::List(_) => "Drop-Down Form Field Options",
    };
    form.show(
        title,
        wide(view, 420.0),
        DialogButtons::default(),
        move || {
            let name = name.get().trim().to_owned();
            if !name.is_empty() && !is_bookmark_name(&name) {
                return false;
            }
            let data = FormData {
                name,
                is_enabled: enabled.is_on(),
                calculates: calculates.is_on(),
                status: status.get(),
                help: help.get(),
                kind: read(),
            };
            session.edit(|editor| editor.set_form(&placed, &data));
            true
        },
    )
}

type Part = (super::form::View, Rc<dyn Fn() -> FormKind>);

fn text_field(form: &Rc<Form>, known: FormText) -> Part {
    let kind = form.choice(
        &[
            (FormTextKind::Regular, "Regular text"),
            (FormTextKind::Number, "Number"),
            (FormTextKind::Date, "Date"),
            (FormTextKind::CurrentDate, "Current date"),
            (FormTextKind::CurrentTime, "Current time"),
            (FormTextKind::Calculated, "Calculation"),
        ],
        Some(&known.kind),
    );
    let default = form.line(Some(&known.default));
    let length = known.length.map(|length| length.to_string());
    let length = form
        .line(Some(length.as_deref().unwrap_or_default()))
        .hint("Unlimited");
    let format = form.editable(&formats(known.kind), &known.format);
    let view = grid(
        "*,*",
        [
            above("Type", kind.view()),
            above("Default text or expression", default.view()),
            above("Maximum length", length.view()),
            above("Text format", format.view()),
        ],
    );
    let (chosen, shown) = (kind.clone(), format.clone());
    let last = RefCell::new(known.kind);
    form.on_change(move || {
        let Some(new) = chosen.get() else { return };
        if last.replace(new) != new {
            shown.fill(&formats(new));
            shown.set("");
        }
    });
    let read = move || {
        FormKind::Text(FormText {
            kind: kind.get().unwrap_or(FormTextKind::Regular),
            default: default.get(),
            length: length.get().trim().parse().ok().filter(|most| *most > 0),
            format: format.get(),
        })
    };
    (view, Rc::new(read))
}

fn check_field(form: &Rc<Form>, known: FormCheck) -> Part {
    let size = form.choice(
        &[(false, "Like the text"), (true, "Exactly")],
        Some(&known.size.is_some()),
    );
    let points = crate::dialogs::measure::Unit::points(2.0, 1.0, 2.0, 3276.0);
    let exact = form.number(points, Some(f64::from(known.size.unwrap_or(20))), None);
    let default = form.check("Checked by default", Some(known.default));
    let view = column([
        grid(
            "*,*",
            [
                above("Check box size", size.view()),
                above("Exactly", exact.view()),
            ],
        ),
        default.view(),
    ]);
    let (chosen, own) = (size.clone(), exact.clone());
    form.on_change(move || own.enable(chosen.get() == Some(true)));
    let read = move || {
        FormKind::Check(FormCheck {
            size: exact.whole().filter(|_| size.get() == Some(true)),
            default: default.is_on(),
            // A new default is shown at once.
            checked: known.checked.filter(|_| default.is_on() == known.default),
        })
    };
    (view, Rc::new(read))
}

fn list_field(form: &Rc<Form>, known: FormList) -> Part {
    let items = Rc::new(RefCell::new(known.items.clone()));
    let list = form.list(&known.items, None, 120.0);
    let new = form.line(Some(""));
    let (own, view, name) = (items.clone(), list.clone(), new.clone());
    let add = form.button("Add", move || {
        let text = name.get().trim().to_owned();
        let mut items = own.borrow_mut();
        if text.is_empty() || items.contains(&text) || items.len() >= FormList::MOST {
            return;
        }
        items.push(text);
        view.fill(&items, Some(items.len() - 1));
        name.set("");
    });
    let (own, view) = (items.clone(), list.clone());
    let remove = form.button("Remove", move || {
        let mut items = own.borrow_mut();
        if let Some(index) = view.get().filter(|index| *index < items.len()) {
            items.remove(index);
            view.fill(&items, None);
        }
    });
    let shift = |name: &str, down: bool| {
        let (own, view) = (items.clone(), list.clone());
        form.button(name, move || {
            let mut items = own.borrow_mut();
            let Some(index) = view.get() else { return };
            let other = match down {
                true => index + 1,
                false => index.wrapping_sub(1),
            };
            if index < items.len() && other < items.len() {
                items.swap(index, other);
                view.fill(&items, Some(other));
            }
        })
    };
    let (up, down) = (shift("Move Up", false), shift("Move Down", true));
    let buttons = [add, remove, up, down].map(ferroui_base::Ref::upcast);
    let view = column([
        above("Drop-down item", new.view()),
        row(buttons),
        above("Items in drop-down list", list.view()),
    ]);
    let read = move || {
        let mut items = items.borrow().clone();
        // One that is typed and not added yet is meant too.
        let typed = new.get().trim().to_owned();
        if !typed.is_empty() && !items.contains(&typed) && items.len() < FormList::MOST {
            items.push(typed);
        }
        // The item that is shown stays shown where it is still there.
        let place = |index: Option<usize>| {
            let text = known.items.get(index?)?;
            items.iter().position(|item| item == text)
        };
        let (default, chosen) = (place(known.default), place(known.chosen));
        FormKind::List(FormList {
            items,
            default,
            chosen,
        })
    };
    (view, Rc::new(read))
}

/// The functions of formulas with what stands behind them when they are chosen.
const FUNCTIONS: [&str; 18] = [
    "ABS()",
    "AND(,)",
    "AVERAGE(ABOVE)",
    "COUNT(ABOVE)",
    "DEFINED()",
    "FALSE",
    "IF(,,)",
    "INT()",
    "MAX(ABOVE)",
    "MIN(ABOVE)",
    "MOD(,)",
    "NOT()",
    "OR(,)",
    "PRODUCT(ABOVE)",
    "ROUND(,2)",
    "SIGN()",
    "SUM(ABOVE)",
    "TRUE",
];

/// The dialog for the formula in a cell of a table.
pub(super) fn open_formula(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let (known, bookmarks, guess) = session.read(|editor| {
        let names = editor.document().bookmarks().into_iter();
        let names = names.map(|bookmark| bookmark.name.to_string());
        let names = names.filter(|name| !name.starts_with('_'));
        (
            editor.formula(),
            names.collect::<Vec<_>>(),
            editor.guessed_formula(),
        )
    });
    let code = known.as_ref().map(|(_, code)| code.clone());
    let text = match &code {
        Some(code) => code.argument(0).unwrap_or_default().to_owned(),
        None => guess,
    };
    let formula = form.line(Some(&format!("={text}")));
    let picture = code.as_ref().and_then(|code| code.switch("#"));
    let format = form.editable(&NUMBERS, picture.unwrap_or_default());
    let named = |names: &[String]| {
        let names = names.iter().map(|name| (name.clone(), name.as_str()));
        let mut all = vec![(String::new(), "")];
        all.extend(names);
        form.choice(&all, Some(&String::new()))
    };
    let functions = named(&FUNCTIONS.map(str::to_owned));
    let marks = named(&bookmarks);
    let view = column([
        above("Formula", formula.view()),
        above("Number format", format.view()),
        grid(
            "*,*",
            [
                above("Paste function", functions.view()),
                above("Paste bookmark", marks.view()),
            ],
        ),
    ]);
    let (line, pasted) = (formula.clone(), [functions, marks]);
    form.on_change(move || {
        for choice in &pasted {
            let Some(text) = choice.get().filter(|text| !text.is_empty()) else {
                continue;
            };
            choice.set(Some(&String::new()));
            line.set(&format!("{}{text}", line.get()));
        }
    });
    let view = wide(view, 380.0);
    form.show("Formula", view, DialogButtons::default(), move || {
        let text = formula.get();
        let text = text.trim().trim_start_matches('=').trim();
        if text.is_empty() {
            return false;
        }
        let mut code = format!("={text}");
        let picture = format.get();
        if !picture.trim().is_empty() {
            code += &format!(" \\# \"{}\"", picture.trim());
        }
        let parsed = FieldCode::parse(&code);
        if parsed.argument(0).is_none() {
            return false;
        }
        let range = session.edit(|editor| editor.set_formula(&code));
        if let Some(range) = range {
            session.update_fields(Some(&range));
        }
        true
    })
}
