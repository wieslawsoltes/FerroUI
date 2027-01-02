//! Comparing two versions of a document, and combining the changes of two people.

use super::form::{above, column, grid, heading, later, nothing, wide, Form, Line, View};
use super::DialogButtons;
use crate::panes::WordPane;
use crate::word_editor::WordEditor;
use ferroui_base::layout::HorizontalAlignment;
use ferroui_controls::automation::AutomationProperties;
use ferroui_word_model::edit::CompareSettings;
use ferroui_word_model::Document;
use std::cell::RefCell;
use std::rc::Rc;

/// A version of the document: what its field shows, and the document when one was chosen.
#[derive(Clone)]
struct Edition {
    name: Line,
    document: Rc<RefCell<Option<Document>>>,
}

impl Edition {
    fn new(form: &Rc<Form>, name: &str, document: Option<Document>) -> Self {
        let line = form.line(Some(name)).hint("Choose a file");
        line.text_box().set_is_read_only(true);
        Self {
            name: line,
            document: Rc::new(RefCell::new(document)),
        }
    }

    /// The field with a button that asks for the file.
    fn view(&self, form: &Rc<Form>, title: &str) -> View {
        let (own, editor) = (self.clone(), form.editor.clone());
        let browse = form.button("Browse\u{2026}", move || {
            let Some(editor) = editor.upgrade() else {
                return;
            };
            let version = own.clone();
            editor.choose_document(move |_, name, document| {
                *version.document.borrow_mut() = Some(document);
                version.name.set(&name);
            });
        });
        browse.set_horizontal_alignment(HorizontalAlignment::Stretch);
        AutomationProperties::set_name(&browse, Some(&format!("Browse for {title}")));
        above(title, grid("*,Auto", [self.name.view(), browse.upcast()]))
    }

    fn swap(&self, other: &Self) {
        self.document.swap(&other.document);
        let (one, two) = (self.name.get(), other.name.get());
        self.name.set(&two);
        other.name.set(&one);
    }
}

pub(super) fn open(form: &Rc<Form>, combines: bool) -> bool {
    let session = form.session.clone();
    let name = match session.path().as_ref().and_then(|path| path.file_name()) {
        Some(name) => name.to_string_lossy().into_owned(),
        None => "This document".to_owned(),
    };
    let original = Edition::new(form, "", None);
    let revised = Edition::new(form, &name, Some(session.document()));
    let author = session.read(|editor| editor.author.to_string());
    let label = form.line(Some(&author));
    let (one, two) = (original.clone(), revised.clone());
    let swap = form.button("Swap", move || one.swap(&two));
    let now = CompareSettings::default();
    let check = |name: &str, value: bool| form.check(name, Some(value));
    let moves = check("Moves", now.moves);
    let formatting = check("Formatting", now.formatting);
    let case = check("Case changes", now.case);
    let spaces = check("White space", now.spaces);
    let tables = check("Tables", now.tables);
    let headers = check("Headers and footers", now.headers);
    let notes = check("Footnotes and endnotes", now.notes);
    let boxes = check("Text boxes", now.boxes);
    let fields = check("Fields", now.fields);
    let letters = form.radio(
        &[(false, "Word level"), (true, "Character level")],
        Some(&now.by_characters),
    );
    let titles = if combines {
        ("Original document", "Revised document", "Combine Documents")
    } else {
        ("Original document", "Revised document", "Compare Documents")
    };
    let mut settings = vec![
        formatting.view(),
        headers.view(),
        case.view(),
        notes.view(),
        spaces.view(),
        boxes.view(),
        tables.view(),
        fields.view(),
    ];
    if !combines {
        settings.push(moves.view());
        settings.push(nothing());
    }
    let label_title = if combines {
        "Label unmarked changes with"
    } else {
        "Label changes with"
    };
    let view = column([
        original.view(form, titles.0),
        revised.view(form, titles.1),
        grid(
            "*,Auto",
            [above(label_title, label.view()), above("", swap.upcast())],
        ),
        heading("What is compared"),
        grid("*,*", settings),
        heading("Show changes at"),
        grid("*,*", letters.views()),
    ]);
    let (weak, one, two) = (Rc::downgrade(form), original.clone(), revised.clone());
    form.on_change(move || {
        if let Some(form) = weak.upgrade() {
            form.allow(one.document.borrow().is_some() && two.document.borrow().is_some());
        }
    });
    let editor = form.editor.clone();
    let buttons = DialogButtons::default();
    form.show(titles.2, wide(view, 440.0), buttons, move || {
        let (one, two) = (original.document.borrow(), revised.document.borrow());
        let (Some(one), Some(two)) = (one.clone(), two.clone()) else {
            return false;
        };
        let options = CompareSettings {
            author: session.read(|editor| ferroui_word_model::props::Author {
                name: label.get().trim().into(),
                ..editor.now()
            }),
            by_characters: letters.is(&true),
            moves: moves.is_on(),
            formatting: formatting.is_on(),
            case: case.is_on(),
            spaces: spaces.is_on(),
            tables: tables.is_on(),
            fields: fields.is_on(),
            headers: headers.is_on(),
            notes: notes.is_on(),
            boxes: boxes.is_on(),
        };
        let editor = editor.clone();
        later(move || {
            if let Some(editor) = editor.upgrade() {
                let result = if combines {
                    Document::combine(&one, &two, &options)
                } else {
                    Document::compare(&one, &two, &options)
                };
                editor.show_changes(result);
            }
        });
        true
    })
}

impl WordEditor {
    /// Shows a document that is the result of a comparison as a new one, with the list of its
    /// changes. What was changed in the document before is asked for first.
    pub fn show_changes(&self, result: Document) -> bool {
        self.leave(move |this| {
            if let Some(session) = this.session() {
                session.open(result.clone(), None);
                this.show_pane(WordPane::Changes, true);
            }
        })
    }
}
