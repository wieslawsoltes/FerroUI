//! Asian typography: small text over words, enclosed and combined characters, two lines in one,
//! and text that is level in an upright line or as wide as it is told to be.

use super::form::{above, column, grid, heading, nothing, row, scrolled, text, wide, Form, Line};
use super::measure::Unit;
use super::preview::Preview;
use super::DialogButtons;
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::Grid;
use ferroui_word_model::edit::{
    CombinedText, Editor, EnclosedText, Enclosure, PhoneticAlignment, PhoneticGuide, PhoneticWord,
};
use ferroui_word_model::RunProps;
use std::cell::RefCell;
use std::rc::Rc;

/// A document with a large sample of text, all of it selected.
fn sample(form: &Form, preview: &Preview, text: &str) -> Editor {
    let mut editor = preview.editor(&form.session, &[(text, false)]);
    super::preview::select_paragraph(&mut editor, 0);
    editor.format_text(&RunProps {
        size: Some(56),
        ..RunProps::default()
    });
    editor
}

/// The name of a font without what the list adds to those of the theme.
fn plain_name(name: &str) -> String {
    name.split(" (").next().unwrap_or_default().to_owned()
}

// ----- Small text over words -----

/// A word of the text with the field for what is over it.
type WordLine = (PhoneticWord, Option<Line>);

struct Words {
    table: ferroui_base::Ref<Grid>,
    lines: RefCell<Vec<WordLine>>,
}

impl Words {
    /// Shows a field for each word. What has no letters stays as it is.
    fn show(&self, form: &Rc<Form>, words: &[PhoneticWord]) {
        let (mut views, mut lines) = (Vec::new(), Vec::new());
        for word in words {
            if word.base.trim().is_empty() {
                lines.push((word.clone(), None));
                continue;
            }
            let line = form.line(Some(&word.guide));
            let name = format!("Text over {}", word.base);
            AutomationProperties::set_name(line.text_box(), Some(&name));
            views.extend([text(&word.base), line.view()]);
            lines.push((word.clone(), Some(line)));
        }
        self.table.children().clear();
        self.table.children().add(grid("*,2*", views));
        *self.lines.borrow_mut() = lines;
    }

    fn get(&self) -> Vec<PhoneticWord> {
        let lines = self.lines.borrow();
        let word = |(word, line): &WordLine| PhoneticWord {
            base: word.base.clone(),
            guide: line.as_ref().map(Line::get).unwrap_or_default(),
        };
        lines.iter().map(word).collect()
    }
}

pub(super) fn open_phonetic(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let Some(guide) = session.ask(|editor| editor.phonetic_guide()) else {
        let view = wide(
            text("Select some words of a paragraph first. They cannot have pictures in them."),
            360.0,
        );
        let buttons = DialogButtons {
            accept: None,
            cancel: "Close",
            ..DialogButtons::default()
        };
        return form.show("Phonetic Guide", view, buttons, || true);
    };
    let words = Rc::new(Words {
        table: Grid::new(),
        lines: RefCell::default(),
    });
    words.show(form, &guide.words);
    let alignment = form.choice(
        &[
            (PhoneticAlignment::Center, "Centered"),
            (PhoneticAlignment::Letters, "Spread to the edges"),
            (PhoneticAlignment::Spaces, "Spread with room at the edges"),
            (PhoneticAlignment::Left, "Left"),
            (PhoneticAlignment::Right, "Right"),
        ],
        Some(&guide.alignment),
    );
    let offset = form.number(
        Unit::points(1.0, 1.0, -40.0, 100.0),
        Some(f64::from(guide.offset)),
        None,
    );
    let of_text = session.ask(|editor| editor.format()).font;
    let font = form.font(guide.font.as_deref().or(of_text.as_deref()));
    let size = form.font_size(Some(guide.size));
    let change = |name: &str, change: fn(&mut PhoneticGuide)| {
        let (own, weak, guide) = (words.clone(), Rc::downgrade(form), guide.clone());
        form.button(name, move || {
            let Some(form) = weak.upgrade() else { return };
            let mut new = PhoneticGuide {
                words: own.get(),
                ..guide.clone()
            };
            change(&mut new);
            own.show(&form, &new.words);
            form.tell();
        })
    };
    let buttons = [
        change("One for All", PhoneticGuide::group).upcast(),
        change("One for Each Character", PhoneticGuide::split).upcast(),
        change("Clear", |guide| {
            guide.words.iter_mut().for_each(|word| word.guide.clear());
        })
        .upcast(),
    ];
    let preview = Preview::sized(&session, 430.0, 90.0);
    let view = column([
        grid("*,2*", [heading("Text"), heading("Small text over it")]),
        scrolled(words.table.clone().upcast(), 150.0),
        row(buttons),
        grid(
            "*,*",
            [
                above("Alignment", alignment.view()),
                above("Distance", offset.view()),
                above("Font", font.view()),
                above("Size", size.view()),
            ],
        ),
        heading("Preview"),
        preview.clone().upcast(),
    ]);
    let look = {
        let words = words.clone();
        move || PhoneticGuide {
            words: words.get(),
            alignment: alignment.get().unwrap_or_default(),
            offset: offset.whole().unwrap_or(0),
            size: size.changed().unwrap_or(guide.size),
            font: font
                .changed()
                .map(|name| plain_name(&name))
                .or_else(|| guide.font.clone()),
        }
    };
    let (own, weak) = (look.clone(), Rc::downgrade(form));
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        let mut guide = own();
        let all: String = guide.words.iter().map(|word| &*word.base).collect();
        let mut editor = sample(&form, &preview, &all);
        guide.size *= 2;
        guide.offset *= 2;
        editor.set_phonetic_guide(&guide);
        preview.show(editor.document());
    });
    form.show(
        "Phonetic Guide",
        view,
        DialogButtons::default(),
        move || session.edit(|editor| editor.set_phonetic_guide(&look())),
    )
}

// ----- Enclosed and combined characters -----

pub(super) fn open_enclose(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let (known, selected) =
        session.read(|editor| (editor.enclosed_text(), editor.selected_characters()));
    let is_known = known.is_some();
    let start = known.unwrap_or_else(|| EnclosedText {
        text: selected.unwrap_or_default().trim().to_owned(),
        ..EnclosedText::default()
    });
    let style = form.radio(
        &[
            (None, "None"),
            (Some(false), "Smaller text"),
            (Some(true), "Larger sign"),
        ],
        Some(&Some(start.is_enlarged)),
    );
    let names = ["Circle", "Square", "Triangle", "Diamond"];
    let signs: Vec<(Enclosure, &str)> = Enclosure::ALL.into_iter().zip(names).collect();
    let sign = form.radio(&signs, Some(&start.enclosure));
    let numbers: Vec<String> = (1..=20).map(|number| number.to_string()).collect();
    let letters = form.editable(&numbers, &start.text);
    let preview = Preview::sized(&form.session, 300.0, 90.0);
    let view = column([
        heading("Style"),
        row(style.views()),
        heading("Sign"),
        row(sign.views()),
        above("Text", letters.view()),
        heading("Preview"),
        preview.clone().upcast(),
    ]);
    let look = move || {
        let is_enlarged = style.get().flatten()?;
        Some(EnclosedText {
            text: letters.get().trim().to_owned(),
            enclosure: sign.get().unwrap_or_default(),
            is_enlarged,
        })
    };
    let (own, weak) = (look.clone(), Rc::downgrade(form));
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        let look = own();
        let is_empty = look.as_ref().is_some_and(|look| look.text.is_empty());
        form.allow(!is_empty);
        let text = look.as_ref().map_or("", |look| &look.text);
        let mut editor = sample(&form, &preview, text);
        if let Some(look) = look.filter(|_| !is_empty) {
            editor.enclose(Some(&look));
        }
        preview.show(editor.document());
    });
    let buttons = DialogButtons::default();
    form.show("Enclose Characters", view, buttons, move || {
        let look = look();
        if look.is_some() || is_known {
            session.edit(|editor| editor.enclose(look.as_ref()));
        }
        true
    })
}

pub(super) fn open_combine(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let (known, size, selected) = session.ask(|editor| {
        let known = editor.combined_text();
        (known, editor.combined_size(), editor.selected_characters())
    });
    let is_known = known.is_some();
    let start = known.unwrap_or_else(|| CombinedText {
        text: selected.unwrap_or_default().trim().to_owned(),
        font: None,
        size,
    });
    let first: String = start.text.chars().take(CombinedText::LIMIT).collect();
    let letters = form.line(Some(&first));
    letters
        .text_box()
        .set_max_length(CombinedText::LIMIT as i32);
    form.start_with(letters.text_box());
    let of_text = session.ask(|editor| editor.format()).font;
    let font = form.font(start.font.as_deref().or(of_text.as_deref()));
    let size = form.font_size(Some(start.size));
    let preview = Preview::sized(&session, 300.0, 90.0);
    let view = column([
        above("Text (up to six characters)", letters.view()),
        grid(
            "2*,*",
            [above("Font", font.view()), above("Size", size.view())],
        ),
        heading("Preview"),
        preview.clone().upcast(),
    ]);
    let own = start.clone();
    let look = move || CombinedText {
        text: letters.get().trim().to_owned(),
        size: size.changed().unwrap_or(own.size),
        font: font
            .changed()
            .map(|name| plain_name(&name))
            .or_else(|| own.font.clone()),
    };
    let (own, weak) = (look.clone(), Rc::downgrade(form));
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        let mut look = own();
        form.allow(!look.text.is_empty());
        let mut editor = sample(&form, &preview, &look.text);
        // As large in the sample as it is in the text.
        look.size = look.size * 28 / start.size.max(1);
        editor.combine(Some(&look));
        preview.show(editor.document());
    });
    let own = session.clone();
    form.on_other(move || own.edit(|editor| editor.combine(None)));
    let buttons = DialogButtons {
        other: is_known.then_some("Remove"),
        ..DialogButtons::default()
    };
    form.show("Combine Characters", view, buttons, move || {
        session.edit(|editor| editor.combine(Some(&look())))
    })
}

// ----- Two lines in one, level text and the width of text -----

pub(super) fn open_two_lines(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let (known, selected) = session.ask(|editor| {
        let selection = editor.selection();
        let is_empty = selection.is_caret();
        let text = (!is_empty).then(|| editor.selected_line());
        (editor.east_asian_layout(), text.unwrap_or_default())
    });
    let known = known.filter(|known| known.combine);
    let brackets = form.choice(
        &[
            (None, "None"),
            (Some("round"), "( )"),
            (Some("square"), "[ ]"),
            (Some("angle"), "< >"),
            (Some("curly"), "{ }"),
        ],
        Some(
            &known
                .as_ref()
                .and_then(|known| known.combine_brackets.as_deref())
                .and_then(|name| {
                    let names = ["round", "square", "angle", "curly"];
                    names.into_iter().find(|known| *known == name)
                }),
        ),
    );
    let preview = Preview::sized(&session, 300.0, 90.0);
    let note = match selected.is_empty() {
        true => text("Select the text first that is to be in two lines."),
        false => nothing(),
    };
    let view = column([
        note,
        above("Brackets", brackets.view()),
        heading("Preview"),
        preview.clone().upcast(),
    ]);
    form.allow(!selected.is_empty());
    let (own, weak, shown) = (brackets.clone(), Rc::downgrade(form), selected.clone());
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        let words = match shown.is_empty() {
            true => "Two lines in one",
            false => &*shown,
        };
        let mut editor = sample(&form, &preview, words);
        editor.set_two_lines(own.get().flatten());
        preview.show(editor.document());
    });
    let own = session.clone();
    form.on_other(move || own.edit(|editor| editor.set_east_asian_layout(None)));
    let buttons = DialogButtons {
        other: known.is_some().then_some("Remove"),
        ..DialogButtons::default()
    };
    form.show("Two Lines in One", view, buttons, move || {
        session.edit(|editor| editor.set_two_lines(brackets.get().flatten()))
    })
}

pub(super) fn open_level(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let (known, is_empty) = session.ask(|editor| {
        let is_empty = editor.selection().is_caret();
        (editor.east_asian_layout(), is_empty)
    });
    let known = known.filter(|known| known.vertical);
    let fits = known.as_ref().is_none_or(|known| known.vertical_compress);
    let fits = form.check("As wide as the line", Some(fits));
    let about = match is_empty {
        true => "Select the text first that is to be level.",
        false => "In lines that go from top to bottom, the selected text is level.",
    };
    let view = wide(column([text(about), fits.view()]), 360.0);
    form.allow(!is_empty);
    let own = session.clone();
    form.on_other(move || own.edit(|editor| editor.set_east_asian_layout(None)));
    let buttons = DialogButtons {
        other: known.is_some().then_some("Remove"),
        ..DialogButtons::default()
    };
    form.show("Horizontal in Vertical", view, buttons, move || {
        session.edit(|editor| editor.set_level_text(fits.is_on()))
    })
}

pub(super) fn open_fit(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let now = session.selected_width();
    let known = session.read(|editor| editor.fit_width());
    let width = form.number(
        form.twips(0.02, 22.0),
        known.map(f64::from).or(now.map(f64::round)),
        None,
    );
    form.start_with(width.text_box());
    let about = match now {
        Some(now) => {
            let unit = form.twips(0.0, 100.0);
            format!("The text is {} wide now.", unit.format(now))
        }
        None => "Select the text first that is to get another width.".to_owned(),
    };
    let view = wide(
        column([text(&about), above("New width", width.view())]),
        300.0,
    );
    form.allow(now.is_some());
    let own = session.clone();
    form.on_other(move || own.edit(|editor| editor.set_fit_width(None)));
    let buttons = DialogButtons {
        other: known.is_some().then_some("Remove"),
        ..DialogButtons::default()
    };
    form.show("Fit Text", view, buttons, move || {
        let width = width.whole();
        width.is_some() && session.edit(|editor| editor.set_fit_width(width))
    })
}
