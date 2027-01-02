//! Envelopes and labels.

use super::form::{above, column, grid, heading, later, text, wide, Form};
use super::measure::Unit;
use super::DialogButtons;
use crate::mailing;
use crate::session::WordSession;
use ferroui_word_model::edit::{Editor, Envelope, LabelSheet, Selection, ENVELOPES, LABEL_SHEETS};
use ferroui_word_model::merge::{AddressFormat, MergeKind};
use ferroui_word_model::{Document, Position, StoryId};
use std::cell::Cell;
use std::rc::Rc;

/// The selected text, or the address that the letter has.
fn reader(session: &WordSession) -> String {
    session.read(|editor| {
        let range = editor.selection().range();
        let selected = editor.document().text_of(&range);
        match selected.trim() {
            "" => mailing::address_in(editor.document()),
            selected => selected.to_owned(),
        }
    })
}

/// A document with a block for the address in its first paragraph.
fn with_address(document: Document) -> Document {
    let mut editor = Editor::new(document);
    let first = editor.document().body().first();
    editor.select(Selection::at(Position::new(StoryId::BODY, first, 0)));
    editor.insert_named_field(&AddressFormat::default().to_code());
    editor.into_document()
}

/// Opens a document that is merged with the list of the one before it.
fn open_for_merge(form: &Rc<Form>, kind: MergeKind, document: Document) {
    let Some(editor) = form.editor.upgrade() else {
        return;
    };
    let session = form.session.clone();
    later(move || {
        let recipients = session.recipients();
        let path = session.recipients_path();
        editor.leave(move |this| {
            let Some(session) = this.session() else {
                return;
            };
            session.open(document.clone(), None);
            session.set_merge_kind(Some(kind));
            if let Some(recipients) = &recipients {
                let path = path.as_ref().map(|path| path.to_string_lossy());
                session.update_recipients((**recipients).clone(), path.as_deref());
            }
        });
    });
}

/// The dialog for an envelope.
pub(super) fn open_envelope(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let known = session.mailing().borrow().sender.clone();
    let address = form.line(Some(&reader(&session))).tall(96.0);
    let sender = form.line(Some(&known)).tall(76.0);
    let sizes: Vec<(usize, &str)> = ENVELOPES
        .iter()
        .enumerate()
        .map(|(index, size)| (index, size.name))
        .collect();
    let usual = if form.metric { 5 } else { 0 };
    let size = form.choice(&sizes, Some(&usual));
    let is_merge = form.check(
        "Start a mail merge of envelopes, with an address block",
        Some(session.merge_kind() == Some(MergeKind::Envelopes)),
    );
    let view = wide(
        column([
            above("Address of the reader", address.view()),
            above("Return address", sender.view()),
            above("Size of the envelope", size.view()),
            is_merge.view(),
        ]),
        400.0,
    );
    let (own, merges) = (address.clone(), is_merge.clone());
    form.on_change(move || own.enable(!merges.is_on()));
    let envelope = {
        let (session, sender) = (session.clone(), sender.clone());
        move || {
            let sender = sender.get().trim_end().to_owned();
            session.mailing().borrow_mut().sender.clone_from(&sender);
            Envelope {
                size: ENVELOPES[size.get().unwrap_or(0)],
                address: address.get().trim_end().to_owned(),
                sender,
            }
        }
    };
    let (printed, editor) = (envelope.clone(), form.editor.clone());
    form.on_other(move || {
        let (document, editor) = (printed().document(), editor.clone());
        later(move || {
            if let Some(editor) = editor.upgrade() {
                editor.print_merged(document);
            }
        });
        true
    });
    let weak = Rc::downgrade(form);
    let buttons = DialogButtons {
        accept: Some("Add to Document"),
        other: Some("Print"),
        ..DialogButtons::default()
    };
    form.show("Envelopes", view, buttons, move || {
        let mut envelope = envelope();
        if is_merge.is_on() {
            envelope.address.clear();
            if let Some(form) = weak.upgrade() {
                let document = with_address(envelope.document());
                open_for_merge(&form, MergeKind::Envelopes, document);
            }
            return true;
        }
        session.edit(|editor| editor.add_envelope(&envelope))
    })
}

/// The dialog for a sheet of labels.
pub(super) fn open_labels(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let address = form.line(Some(&reader(&session))).tall(96.0);
    let names: Vec<(usize, &str)> = LABEL_SHEETS
        .iter()
        .enumerate()
        .map(|(index, sheet)| (index, sheet.name))
        .collect();
    let metric = LABEL_SHEETS.iter().position(|sheet| sheet.paper.0 < 12_000);
    let first = metric.filter(|_| form.metric).unwrap_or(0);
    let sheet = form.choice(&names, Some(&first));
    let length = |value: i32| form.number(form.twips(0.0, 22.0), Some(f64::from(value)), None);
    let count = |value: usize| form.number(Unit::count(1, 60), Some(value as f64), None);
    let known = &LABEL_SHEETS[first];
    let (top, left) = (length(known.top), length(known.left));
    let (width, height) = (length(known.size.0), length(known.size.1));
    let (across, down) = (length(known.step.0), length(known.step.1));
    let (columns, rows) = (count(known.columns), count(known.rows));
    let lengths = [&top, &left, &width, &height, &across, &down].map(Clone::clone);
    let counts = [columns.clone(), rows.clone()];
    let what = form.radio(
        &[
            (0, "The same text on every label"),
            (1, "The text on the first label only"),
            (2, "A mail merge, with an address block on each label"),
        ],
        Some(&if session.merge_kind() == Some(MergeKind::Labels) {
            2
        } else {
            0
        }),
    );
    let view = wide(
        column([
            grid(
                "*,*",
                [
                    column([
                        above("Text", address.view()),
                        what.view(0),
                        what.view(1),
                        what.view(2),
                    ]),
                    column([
                        above("Sheet", sheet.view()),
                        heading("Size"),
                        grid(
                            "*,*",
                            [
                                above("Width", width.view()),
                                above("Height", height.view()),
                                above("Across", across.view()),
                                above("Down", down.view()),
                                above("Left margin", left.view()),
                                above("Top margin", top.view()),
                                above("Columns", columns.view()),
                                above("Rows", rows.view()),
                            ],
                        ),
                    ]),
                ],
            ),
            text(
                "Across and down are from the start of a label to the start of the next one. \
                 Print the sheet without scaling.",
            ),
        ]),
        620.0,
    );
    let shown = Cell::new(Some(first));
    let (chosen, text_line, kinds, weak) = (
        sheet.clone(),
        address.clone(),
        what.clone(),
        Rc::downgrade(form),
    );
    form.on_change(move || {
        text_line.enable(!kinds.is(&2));
        let now = chosen.get();
        let (Some(form), Some(index)) = (weak.upgrade(), now) else {
            return;
        };
        if shown.replace(now) == now {
            return;
        }
        let sheet = &LABEL_SHEETS[index];
        form.quietly(|| {
            let values = [
                sheet.top,
                sheet.left,
                sheet.size.0,
                sheet.size.1,
                sheet.step.0,
                sheet.step.1,
            ];
            for (field, value) in lengths.iter().zip(values) {
                field.set(Some(f64::from(value)));
            }
            for (field, value) in counts.iter().zip([sheet.columns, sheet.rows]) {
                field.set(Some(value as f64));
            }
        });
    });
    let made = {
        let what = what.clone();
        move || {
            let known = &LABEL_SHEETS[sheet.get().unwrap_or(0)];
            let whole = |field: &super::form::Number, usual: i32| field.whole().unwrap_or(usual);
            let count = |field: &super::form::Number, usual: usize| {
                let value = field.whole().and_then(|value| usize::try_from(value).ok());
                value.unwrap_or(usual).clamp(1, 60)
            };
            let size = (whole(&width, known.size.0), whole(&height, known.size.1));
            let sheet = LabelSheet {
                top: whole(&top, known.top),
                left: whole(&left, known.left),
                // A label begins behind the one before it.
                step: (
                    whole(&across, known.step.0).max(size.0),
                    whole(&down, known.step.1).max(size.1),
                ),
                size: (size.0.max(144), size.1.max(144)),
                columns: count(&columns, known.columns),
                rows: count(&rows, known.rows),
                ..known.clone()
            };
            let text = address.get();
            let text = if what.is(&2) { "" } else { text.trim_end() };
            sheet.document(text, what.is(&0))
        }
    };
    let (printed, editor) = (made.clone(), form.editor.clone());
    form.on_other(move || {
        let (document, editor) = (printed(), editor.clone());
        later(move || {
            if let Some(editor) = editor.upgrade() {
                editor.print_merged(document);
            }
        });
        true
    });
    let weak = Rc::downgrade(form);
    let buttons = DialogButtons {
        accept: Some("New Document"),
        other: Some("Print"),
        ..DialogButtons::default()
    };
    form.show("Labels", view, buttons, move || {
        let Some(form) = weak.upgrade() else {
            return false;
        };
        if what.is(&2) {
            let mut editor = Editor::new(with_address(made()));
            editor.spread_labels();
            open_for_merge(&form, MergeKind::Labels, editor.into_document());
            return true;
        }
        let Some(editor) = form.editor.upgrade() else {
            return false;
        };
        let document = made();
        later(move || {
            editor.show_merged(document);
        });
        true
    })
}
