//! What a merge puts into a document, and the dialogs that end it.

use super::form::{above, column, grid, heading, later, row, text, wide, Form, Line, View};
use super::DialogButtons;
use crate::commands::WordCommand;
use crate::dialogs::measure::Unit;
use ferroui_base::media::TextWrapping;
use ferroui_controls::{Border, TextBlock};
use ferroui_word_model::merge::{AddressFormat, CountryLine, GreetingFormat, Merge, NameForm};
use std::rc::Rc;

/// An example of what a field shows.
fn sample() -> ferroui_base::Ref<TextBlock> {
    let sample = TextBlock::new();
    sample.set_text_wrapping(TextWrapping::Wrap);
    sample
}

fn framed(sample: &ferroui_base::Ref<TextBlock>, height: f64) -> View {
    let frame = Border::new();
    frame.set_min_height(height);
    frame.set_padding(ferroui_base::Thickness::uniform(8.0));
    frame.set_border_thickness(ferroui_base::Thickness::uniform(1.0));
    frame.set_border_brush(Some(ferroui_base::media::Brushes::gray()));
    frame.set_child(Some(sample.clone().upcast()));
    frame.upcast()
}

/// The list with the letter that is shown, or an example of a list.
fn example(form: &Rc<Form>) -> (Rc<Merge>, usize) {
    let (letter, count) = form.session.letter();
    match form.session.recipients() {
        Some(merge) if count > 0 => (merge, letter),
        _ => {
            let mut merge = Merge::new(crate::mailing::empty_list());
            let cells = [
                "Mr.",
                "Joshua",
                "Randall",
                "Blue Sky Airlines",
                "1 Airport Way",
                "",
                "Kitty Hawk",
                "NC",
                "27700",
                "",
            ];
            for (cell, text) in merge.data.rows[0].iter_mut().zip(cells) {
                *cell = text.to_owned();
            }
            (Rc::new(merge), 0)
        }
    }
}

fn name_forms() -> Vec<(NameForm, &'static str)> {
    let forms = NameForm::ALL.iter();
    forms.map(|form| (*form, form.example())).collect()
}

/// The dialog for a block with the address of the reader.
pub(super) fn open_address(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let usual = AddressFormat::default();
    let has_name = form.check("Name of the reader, as", Some(true));
    let name = form.choice(&name_forms(), usual.name.as_ref());
    let company = form.check("Name of the company", Some(true));
    let address = form.check("Postal address", Some(true));
    let country = form.radio(
        &[
            (0, "Never write the country"),
            (1, "Always write the country"),
            (2, "Only when it is another one than"),
        ],
        Some(&2),
    );
    let own = form.line(Some(""));
    let sample = sample();
    let (merge, letter) = example(form);
    let view = wide(
        column([
            row([has_name.view(), name.view()]),
            company.view(),
            address.view(),
            heading("Country or region"),
            country.view(0),
            country.view(1),
            grid("Auto,*", [country.view(2), own.view()]),
            heading("Preview"),
            framed(&sample, 110.0),
            text("Choose Match Fields when a part is missing or is the wrong one."),
        ]),
        440.0,
    );
    let format = {
        let (has_name, name, country, own) =
            (has_name.clone(), name.clone(), country.clone(), own.clone());
        move || AddressFormat {
            name: name.get().filter(|_| has_name.is_on()),
            company: company.is_on(),
            address: address.is_on(),
            country: match country.get() {
                Some(0) => CountryLine::Never,
                Some(1) => CountryLine::Always,
                _ => CountryLine::Unless(own.get().trim().to_owned()),
            },
        }
    };
    let shown = format.clone();
    form.on_change(move || {
        name.enable(has_name.is_on());
        own.enable(country.is(&2));
        sample.set_text(Some(&merge.address(letter, &shown())));
    });
    form.show(
        "Insert Address Block",
        view,
        DialogButtons::default(),
        move || {
            let code = format().to_code();
            session.edit_merge(|editor| editor.insert_named_field(&code))
        },
    )
}

/// The dialog for the line that greets the reader.
pub(super) fn open_greeting(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let usual = GreetingFormat::default();
    let word = form.editable(&["Dear", "To", "Hello"], &usual.word);
    let name = form.choice(&name_forms(), Some(&usual.name));
    let sign = form.editable(&[",", ":", "!"], &usual.sign);
    let otherwise = form.editable(
        &[
            "Dear Sir or Madam,",
            "To Whom It May Concern:",
            "Ladies and Gentlemen:",
        ],
        &usual.otherwise,
    );
    let sample = sample();
    let (merge, letter) = example(form);
    let view = wide(
        column([
            text("The greeting"),
            grid("110,*,96", [word.view(), name.view(), sign.view()]),
            above("When the list has no name", otherwise.view()),
            heading("Preview"),
            framed(&sample, 24.0),
        ]),
        440.0,
    );
    let format = move || GreetingFormat {
        word: word.get(),
        name: name.get().unwrap_or_default(),
        sign: sign.get(),
        otherwise: otherwise.get(),
    };
    let shown = format.clone();
    form.on_change(move || sample.set_text(Some(&merge.greeting(letter, &shown()))));
    form.show(
        "Insert Greeting Line",
        view,
        DialogButtons::default(),
        move || {
            let code = format().to_code();
            session.edit_merge(|editor| editor.insert_named_field(&code))
        },
    )
}

/// The comparisons of fields. The last two are made of the first ones.
const SIGNS: [(&str, &str); 8] = [
    ("=", "is"),
    ("<>", "is not"),
    ("<", "is less than"),
    (">", "is greater than"),
    ("<=", "is at most"),
    (">=", "is at least"),
    ("blank", "is empty"),
    ("filled", "is not empty"),
];

/// The dialog for a rule that compares a column with a text.
pub(super) fn open_rule(form: &Rc<Form>, command: WordCommand) -> bool {
    let session = form.session.clone();
    // Without a list the names are those that the document uses.
    let columns = session.recipients().map_or_else(
        || session.read(|editor| editor.document().merge_columns()),
        |merge| merge.data.columns.clone(),
    );
    let names: Vec<&str> = columns.iter().map(String::as_str).collect();
    let first = names.first().copied().unwrap_or_default();
    let name = form.editable(&names, first);
    let sign = form.choice(&SIGNS, Some(&"="));
    let value = form.line(Some(""));
    let is_choice = command == WordCommand::IfRuleDialog;
    let one = form.line(Some("")).tall(64.0);
    let other = form.line(Some("")).tall(64.0);
    let mut parts = vec![grid(
        "*,140,*",
        [
            above("Field", name.view()),
            above("Comparison", sign.view()),
            above("Text", value.view()),
        ],
    )];
    if is_choice {
        parts.push(above("Write this text", one.view()));
        parts.push(above("Otherwise this text", other.view()));
    }
    let view = wide(column(parts), 460.0);
    let (own, weak) = (name.clone(), Rc::downgrade(form));
    let (compared, with) = (sign.clone(), value.clone());
    form.on_change(move || {
        if let Some(form) = weak.upgrade() {
            form.allow(!own.get().trim().is_empty());
        }
        with.enable(!matches!(compared.get(), Some("blank" | "filled")));
    });
    let (title, field) = match command {
        WordCommand::NextRecordIfDialog => ("Next Record If", "NEXTIF"),
        WordCommand::SkipRecordIfDialog => ("Skip Record If", "SKIPIF"),
        _ => ("If\u{2026}Then\u{2026}Else", "IF"),
    };
    form.show(title, view, DialogButtons::default(), move || {
        let (sign, value) = match sign.get().unwrap_or("=") {
            "blank" => ("=", String::new()),
            "filled" => ("<>", String::new()),
            sign => (sign, value.get()),
        };
        let texts = [one.get(), other.get()];
        let texts = is_choice.then(|| [texts[0].as_str(), texts[1].as_str()]);
        let name = name.get();
        session
            .edit_merge(|editor| editor.insert_merge_rule(field, name.trim(), sign, &value, texts))
    })
}

/// The dialog for a field that asks for a text, or that gives one a name.
pub(super) fn open_question(form: &Rc<Form>, command: WordCommand) -> bool {
    let session = form.session.clone();
    let has_name = command != WordCommand::FillInDialog;
    let asks = command != WordCommand::SetBookmarkDialog;
    let name = form.line(Some("")).hint("Letters and digits");
    let question = form.line(Some(""));
    let usual = form.line(Some(""));
    let mut parts = Vec::new();
    if has_name {
        parts.push(above("Bookmark", name.view()));
    }
    if asks {
        parts.push(above("Question", question.view()));
        parts.push(above("Text that is offered", usual.view()));
        parts.push(text(
            "The question is asked once, before the documents are made.",
        ));
    } else {
        parts.push(above("Text", usual.view()));
        parts.push(text("A cross-reference to the bookmark shows the text."));
    }
    let first = if has_name {
        name.clone()
    } else {
        question.clone()
    };
    later(move || {
        first.text_box().focus();
    });
    let view = wide(column(parts), 400.0);
    let (title, field) = match command {
        WordCommand::AskDialog => ("Ask", "ASK"),
        WordCommand::FillInDialog => ("Fill-in", "FILLIN"),
        _ => ("Set Bookmark", "SET"),
    };
    form.show(title, view, DialogButtons::default(), move || {
        let plain = |line: &Line| line.get().replace('\\', "\\\\").replace('"', "\\\"");
        let is_sign = |char: &char| char.is_alphanumeric() || *char == '_';
        let name: String = name.get().chars().filter(is_sign).collect();
        if (has_name && name.is_empty()) || (asks && question.get().trim().is_empty()) {
            return false;
        }
        let mut code = field.to_owned();
        if has_name {
            code.push_str(&format!(" {name}"));
        }
        if asks {
            code.push_str(&format!(" \"{}\"", plain(&question)));
            if !usual.get().is_empty() {
                code.push_str(&format!(" \\d \"{}\"", plain(&usual)));
            }
        } else {
            code.push_str(&format!(" \"{}\"", plain(&usual)));
        }
        let shown = if has_name { String::new() } else { usual.get() };
        session.edit_merge(|editor| editor.insert_field(&code, &shown))
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Letters {
    All,
    Shown,
    Some,
}

/// The dialog that makes the documents.
pub(super) fn open_finish(form: &Rc<Form>, command: WordCommand) -> bool {
    let session = form.session.clone();
    let (letter, count) = session.letter();
    if count == 0 {
        return false;
    }
    let all = format!("All {count} records");
    let shown = format!("Record {}, which is shown", letter + 1);
    let which = form.radio(
        &[
            (Letters::All, &*all),
            (Letters::Shown, &*shown),
            (Letters::Some, "From"),
        ],
        Some(&Letters::All),
    );
    let unit = || Unit::count(1, count as i32);
    let from = form.number(unit(), Some(1.0), None);
    let to = form.number(unit(), Some(count as f64), None);
    let mut parts = vec![
        which.view(0),
        which.view(1),
        row([which.view(2), from.view(), text("to"), to.view()]),
    ];
    let questions = session.read(|editor| editor.document().merge_questions());
    let mut answers: Vec<(String, Line)> = Vec::new();
    if !questions.is_empty() {
        parts.push(heading("The document asks"));
        for question in questions {
            let line = form.line(Some(&question.usual));
            parts.push(above(&question.text, line.view()));
            answers.push((question.text, line));
        }
        let first = answers.first().map(|(_, line)| line.clone());
        later(move || {
            if let Some(first) = first {
                first.text_box().focus();
            }
        });
    }
    let errors = session.merge_errors();
    if !errors.is_empty() {
        parts.push(heading("Attention"));
        parts.push(text(&errors.join("\n")));
    }
    let view = wide(column(parts), 400.0);
    let (own, numbers) = (which.clone(), [from.clone(), to.clone()]);
    form.on_change(move || {
        for number in &numbers {
            number.enable(own.is(&Letters::Some));
        }
    });
    let (title, accept) = match command {
        WordCommand::MergeToPrinterDialog => ("Merge to Printer", "Print"),
        WordCommand::MergeToPdfDialog => ("Merge to PDF", "Export"),
        _ => ("Merge to New Document", "OK"),
    };
    let buttons = DialogButtons {
        accept: Some(accept),
        ..DialogButtons::default()
    };
    let editor = form.editor.clone();
    form.show(title, view, buttons, move || {
        let letters = match which.get() {
            Some(Letters::Shown) => letter..letter + 1,
            Some(Letters::Some) => {
                let number = |value: Option<i32>, usual: usize| {
                    let value = value.and_then(|value| usize::try_from(value).ok());
                    value.unwrap_or(usual).clamp(1, count)
                };
                let (from, to) = (number(from.whole(), 1), number(to.whole(), count));
                from.min(to) - 1..from.max(to)
            }
            _ => 0..count,
        };
        let answers = answers.iter();
        let answers: Vec<(String, String)> = answers
            .map(|(question, line)| (question.clone(), line.get()))
            .collect();
        let (Some(result), Some(editor)) =
            (session.merged_with(letters, &answers), editor.upgrade())
        else {
            return false;
        };
        // The dialog is closed before another one opens.
        later(move || {
            match command {
                WordCommand::MergeToPrinterDialog => editor.print_merged(result),
                WordCommand::MergeToPdfDialog => editor.export_merged(result),
                _ => editor.show_merged(result),
            };
        });
        true
    })
}
