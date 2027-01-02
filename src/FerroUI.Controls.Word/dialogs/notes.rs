//! Where footnotes and endnotes are, and how they are numbered.

use super::form::{above, column, grid, heading, nothing, row, Form};
use super::measure::Unit;
use super::page::FORMATS;
use super::DialogButtons;
use ferroui_word_model::edit::SectionScope;
use ferroui_word_model::*;
use std::rc::Rc;

pub(super) fn open(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let in_endnote = session.read(|editor| {
        let story = editor.selection().focus.story;
        let document = editor.document();
        document
            .story(story)
            .is_some_and(|story| story.kind == StoryKind::Endnote)
    });
    let known = |endnotes: bool| {
        session.read(|editor| {
            let section = editor.section_format();
            let own = if endnotes {
                section.endnotes
            } else {
                section.footnotes
            };
            let all = editor.document().settings.notes(endnotes);
            let own = own.unwrap_or_default();
            NoteProps {
                position: own.position.or(all.position),
                format: own.format.or(all.format),
                start: own.start.or(all.start),
                restart: own.restart.or(all.restart),
            }
        })
    };
    let (foot, end) = (known(false), known(true));
    let kind = form.radio(
        &[(false, "Footnotes"), (true, "Endnotes")],
        Some(&in_endnote),
    );
    let foot_place = form.choice(
        &[
            (NotePosition::PageBottom, "Bottom of page"),
            (NotePosition::BeneathText, "Below text"),
        ],
        Some(&foot.position.unwrap_or(NotePosition::PageBottom)),
    );
    let end_place = form.choice(
        &[
            (NotePosition::DocumentEnd, "End of document"),
            (NotePosition::SectionEnd, "End of section"),
        ],
        Some(&end.position.unwrap_or(NotePosition::DocumentEnd)),
    );
    let now = if in_endnote { &end } else { &foot };
    let usual = |endnotes: bool| {
        if endnotes {
            NumberFormat::LowerRoman
        } else {
            NumberFormat::Decimal
        }
    };
    let format = form.choice(&FORMATS, Some(&now.format.unwrap_or(usual(in_endnote))));
    let mark = form.line(Some(""));
    let start = form.number(
        Unit::count(1, 32_767),
        Some(f64::from(now.start.unwrap_or(1))),
        None,
    );
    let restart = form.choice(
        &[
            (NoteRestart::Continuous, "Continuous"),
            (NoteRestart::EachSection, "Restart each section"),
            (NoteRestart::EachPage, "Restart each page"),
        ],
        Some(&now.restart.unwrap_or(NoteRestart::Continuous)),
    );
    let sections = session.read(|editor| editor.document().sections().len());
    let whole = form.choice(
        &[(true, "Whole document"), (false, "This section")],
        Some(&true),
    );
    whole.enable(sections > 1);
    let weak = Rc::downgrade(form);
    let (own, chosen) = (session.clone(), kind.clone());
    let convert = form.button("Convert All\u{2026}", move || {
        let to_endnotes = !chosen.is(&true);
        own.edit(|editor| editor.convert_notes(to_endnotes, true));
        if let Some(form) = weak.upgrade() {
            form.close();
        }
    });
    let places = grid("*", [foot_place.view(), end_place.view()]);
    let view = super::form::wide(
        column([
            heading("Location"),
            grid("*,*", [row(kind.views()), places]),
            heading("Format"),
            grid(
                "*,*",
                [
                    above("Number format", format.view()),
                    above("Custom mark", mark.view()),
                    above("Start at", start.view()),
                    above("Numbering", restart.view()),
                    above("Apply changes to", whole.view()),
                    nothing(),
                ],
            ),
            row([convert.upcast()]),
        ]),
        430.0,
    );
    let (own, one, two) = (kind.clone(), foot_place.clone(), end_place.clone());
    let (formats, starts, restarts) = (format.clone(), start.clone(), restart.clone());
    let last = std::cell::Cell::new(in_endnote);
    form.on_change(move || {
        let in_end = own.is(&true);
        one.view().set_is_visible(!in_end);
        two.view().set_is_visible(in_end);
        if last.replace(in_end) != in_end {
            let now = if in_end { &end } else { &foot };
            formats.set(Some(&now.format.unwrap_or(usual(in_end))));
            starts.set(Some(f64::from(now.start.unwrap_or(1))));
            restarts.set(Some(&now.restart.unwrap_or(NoteRestart::Continuous)));
        }
    });
    let buttons = DialogButtons {
        accept: Some("Insert"),
        other: Some("Apply"),
        cancel: "Cancel",
    };
    let apply = {
        let (session, kind) = (session.clone(), kind.clone());
        Rc::new(move || {
            let endnotes = kind.is(&true);
            let props = NoteProps {
                position: if endnotes {
                    end_place
                        .get()
                        .filter(|place| *place != NotePosition::DocumentEnd)
                } else {
                    foot_place
                        .get()
                        .filter(|place| *place != NotePosition::PageBottom)
                },
                format: format.get().filter(|format| *format != usual(endnotes)),
                start: start.whole().filter(|start| *start != 1),
                restart: restart
                    .get()
                    .filter(|restart| *restart != NoteRestart::Continuous),
            };
            let scope = if whole.get() == Some(false) {
                SectionScope::Selected
            } else {
                SectionScope::Document
            };
            let props = (props != NoteProps::default()).then_some(props);
            session.edit(|editor| {
                editor.change_page(scope, &mut |section| {
                    if endnotes {
                        section.endnotes = props;
                    } else {
                        section.footnotes = props;
                    }
                })
            });
        })
    };
    let only = apply.clone();
    form.on_other(move || {
        only();
        true
    });
    form.show("Footnote and Endnote", view, buttons, move || {
        apply();
        let mark = mark.get();
        let mark = Some(mark.trim()).filter(|mark| !mark.is_empty());
        let endnote = kind.is(&true);
        session.edit(|editor| editor.insert_note(endnote, mark).is_some())
    })
}
