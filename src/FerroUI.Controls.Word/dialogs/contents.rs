//! Tables of contents, lists of figures and the index.

use super::form::{above, column, grid, heading, nothing, row, Form};
use super::measure::Unit;
use super::preview::Preview;
use super::DialogButtons;
use crate::session::Source;
use ferroui_word_model::edit::{Caption, ContentsOptions, IndexOptions, NoSource, Selection};
use ferroui_word_model::*;
use std::rc::Rc;

const LEADERS: [(TabLeader, &str); 4] = [
    (TabLeader::None, "(none)"),
    (TabLeader::Dot, "\u{2026}\u{2026}\u{2026}"),
    (TabLeader::Hyphen, "- - - - -"),
    (TabLeader::Underscore, "_____"),
];

pub(super) fn open(form: &Rc<Form>, for_captions: bool) -> bool {
    let session = form.session.clone();
    let pages = form.check("Show page numbers", Some(true));
    let links = form.check("Use hyperlinks instead of page numbers", Some(true));
    let leader = form.choice(&LEADERS, Some(&TabLeader::Dot));
    let levels = form.number(Unit::count(1, 9), Some(3.0), None);
    let title = form.line(Some(if for_captions { "" } else { "Contents" }));
    let label = form.editable(&["Figure", "Table", "Equation"], "Figure");
    let preview = Preview::sized(&session, 380.0, 190.0);
    let last = if for_captions {
        above("Caption label", label.view())
    } else {
        above("Show levels", levels.view())
    };
    let view = column([
        heading("Preview"),
        preview.clone().upcast(),
        row([pages.view(), links.view()]),
        grid("*,*", [above("Tab leader", leader.view()), last]),
        above("Heading over it", title.view()),
    ]);
    let options = {
        let (pages, links, leader, levels, title, label) = (
            pages.clone(),
            links.clone(),
            leader.clone(),
            levels.clone(),
            title.clone(),
            label.clone(),
        );
        move || ContentsOptions {
            title: Some(title.get()).filter(|title| !title.trim().is_empty()),
            levels: levels.whole().unwrap_or(3) as u8,
            caption: for_captions.then(|| label.get()),
            page_numbers: pages.is_on(),
            links: links.is_on(),
            leader: leader.get().unwrap_or(TabLeader::Dot),
        }
    };
    let (own, known) = (options.clone(), session.clone());
    let (numbers, field) = (pages.clone(), leader.clone());
    form.on_change(move || {
        field.enable(numbers.is_on());
        let mut editor = preview.editor(&known, &[("", false)]);
        let options = own();
        // A few headings that the table is made of, behind it on the next page.
        editor.insert_break(chars::PAGE_BREAK);
        for level in 1..=options.levels {
            if for_captions {
                break;
            }
            editor.insert_text(&format!("Heading {level}"));
            editor.set_style_by_name(&format!("heading {level}"));
            editor.insert_text("\n");
        }
        if let Some(label) = options.caption.as_deref().filter(|label| !label.is_empty()) {
            for text in [" First one", " Second one", " Third one"] {
                editor.insert_text("\n");
                editor.insert_caption(&Caption {
                    label: label.to_owned(),
                    text: text.to_owned(),
                    ..Caption::default()
                });
            }
        }
        editor.select(Selection::at(editor.document().start_of(StoryId::BODY)));
        editor.insert_contents(&options, &NoSource);
        preview.show(editor.document());
    });
    let title = if for_captions {
        "Table of Figures"
    } else {
        "Table of Contents"
    };
    form.show(title, view, DialogButtons::default(), move || {
        let options = options();
        session.printed(|layout, _| layout.finish());
        session.edit(|editor| {
            let source = Source { session: &session };
            editor.insert_contents(&options, &source)
        })
    })
}

pub(super) fn open_index(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let kind = form.radio(&[(false, "Indented"), (true, "Run-in")], Some(&false));
    let columns = form.number(Unit::count(1, 4), Some(2.0), None);
    let right = form.check("Right align page numbers", Some(false));
    let leader = form.choice(&LEADERS, Some(&TabLeader::Dot));
    let between = form.choice(
        &[
            (None, "None"),
            (Some(" "), "Blank line"),
            (Some("A"), "Letters"),
        ],
        Some(&None),
    );
    let preview = Preview::sized(&session, 360.0, 150.0);
    let view = column([
        heading("Preview"),
        preview.clone().upcast(),
        heading("Type"),
        row(kind.views()),
        grid(
            "*,*",
            [
                above("Columns", columns.view()),
                above("Between groups", between.view()),
            ],
        ),
        right.view(),
        above("Tab leader", leader.view()),
    ]);
    let options = {
        let (kind, right, leader) = (kind.clone(), right.clone(), leader.clone());
        move || IndexOptions {
            columns: columns.whole().unwrap_or(2) as u8,
            run_in: kind.is(&true),
            between: between.get().flatten().map(str::to_owned),
            right_aligned: right.is_on(),
            leader: leader.get().unwrap_or(TabLeader::Dot),
        }
    };
    let (own, known) = (options.clone(), session.clone());
    form.on_change(move || {
        // Entries on one line have no edge to stand at.
        let is_run_in = kind.is(&true);
        right.enable(!is_run_in);
        leader.enable(right.is_on() && !is_run_in);
        let mut editor = preview.editor(&known, &[("", false)]);
        editor.insert_break(chars::PAGE_BREAK);
        let entries = [
            "Lake",
            "Lake:deep",
            "Lake:round",
            "Moss",
            "Otter",
            "Owl",
            "Reed",
            "Reed:dry",
            "Stream",
        ];
        for entry in entries {
            editor.mark_index_entry(Some(entry), None);
        }
        editor.select(Selection::at(editor.document().start_of(StoryId::BODY)));
        editor.insert_index(&own(), &NoSource);
        preview.show(editor.document());
    });
    form.show("Index", view, DialogButtons::default(), move || {
        let options = options();
        session.printed(|layout, _| layout.finish());
        session.edit(|editor| {
            let source = Source { session: &session };
            editor.insert_index(&options, &source)
        })
    })
}

pub(super) fn open_entry(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let text = session.read(|editor| {
        let range = editor.selection().range();
        editor.document().text_of(&range).trim().replace('\n', " ")
    });
    let entry = form.line(Some(&text));
    let sub = form.line(Some(""));
    let what = form.radio(
        &[(false, "Current page"), (true, "Cross-reference")],
        Some(&false),
    );
    let see = form.line(Some("See "));
    let bold = form.check("Bold page number", Some(false));
    let italic = form.check("Italic page number", Some(false));
    let view = super::form::wide(
        column([
            above("Main entry", entry.view()),
            above("Subentry", sub.view()),
            heading("Options"),
            grid("160,*", [what.view(0), nothing(), what.view(1), see.view()]),
            row([bold.view(), italic.view()]),
        ]),
        400.0,
    );
    let (own, field) = (what.clone(), see.clone());
    form.on_change(move || field.enable(own.is(&true)));
    let buttons = DialogButtons {
        accept: Some("Mark"),
        cancel: "Close",
        ..DialogButtons::default()
    };
    form.show("Mark Index Entry", view, buttons, move || {
        let (entry, sub) = (entry.get(), sub.get());
        let entry = entry.trim();
        if entry.is_empty() {
            return false;
        }
        let whole = match sub.trim() {
            "" => entry.to_owned(),
            sub => format!("{entry}:{sub}"),
        };
        let see = see.get();
        let see = what.is(&true).then_some(see.trim());
        session.edit(|editor| {
            editor.mark_index_entry_as(Some(&whole), see, bold.is_on(), italic.is_on())
        })
    })
}
