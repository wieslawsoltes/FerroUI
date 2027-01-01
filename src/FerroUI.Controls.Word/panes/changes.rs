//! The pane with the tracked changes.

use super::comments::{author_name, date_text};
use super::rows::Rows;
use super::solid;
use super::{author_color, flat_button, tools, Pane};
use crate::describe::{describe_paragraph, describe_run};
use crate::dialogs::form::{boxed, grid, row, View};
use crate::session::{SessionChange, WordSession};
use crate::WordCommand;
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::media::{FontWeight, TextDecorations, TextTrimming};
use ferroui_base::{Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Border, Dock, DockPanel, StackPanel, TextBlock, ToolTip};
use ferroui_word_layout::Markup;
use ferroui_word_model::edit::{Change, ChangeFilter, ChangeKind, Editor, Selection};
use ferroui_word_model::{StoryKind, Str};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// A change as its row shows it.
#[derive(Clone, PartialEq)]
struct Item {
    change: Change,
    place: Option<&'static str>,
    text: String,
}

struct Revisions {
    pane: Weak<Pane>,
    rows: Rows,
    note: Ref<TextBlock>,
    filter: RefCell<ChangeFilter>,
    items: RefCell<Rc<[Item]>>,
}

pub(super) fn fill(pane: &Rc<Pane>) {
    let form = &pane.form;
    let session = form.session.clone();
    let tools = tools(
        pane,
        &[
            ("\u{25B2}", WordCommand::PreviousChange),
            ("\u{25BC}", WordCommand::NextChange),
            ("\u{2713} Accept", WordCommand::AcceptChange),
            ("\u{2715} Reject", WordCommand::RejectChange),
        ],
    );
    tools.set_margin(Thickness::new(6.0, 0.0, 6.0, 2.0));
    pane.add(Dock::Top, tools);

    let tracks = session.read(|editor| editor.document().settings.track_revisions());
    let tracking = form.check("Track changes", Some(tracks));
    let markup = form.choice(
        &[
            (Markup::All, "All markup"),
            (Markup::Final, "No markup"),
            (Markup::Original, "Original"),
        ],
        Some(&session.markup()),
    );
    let authors: Vec<Str> = session.read(|editor| editor.document().reviewers());
    let mut names: Vec<(Option<Str>, &str)> = vec![(None, "Everybody")];
    names.extend(authors.iter().map(|name| (Some(name.clone()), &**name)));
    let author = form.choice(&names, Some(&None));
    let kind = form.choice(
        &[
            (None, "All changes"),
            (Some(false), "Insertions and deletions"),
            (Some(true), "Formatting"),
        ],
        Some(&None),
    );
    for (view, name) in [
        (markup.view(), "Show"),
        (author.view(), "Author"),
        (kind.view(), "Kind"),
    ] {
        AutomationProperties::set_name(&view, Some(name));
        ToolTip::set_tip(&view, Some(boxed(name)));
    }
    let options = grid(
        "*,*",
        [tracking.view(), markup.view(), author.view(), kind.view()],
    );
    options.set_margin(Thickness::new(10.0, 2.0, 10.0, 4.0));
    pane.add(Dock::Top, options);
    let note = TextBlock::new();
    note.set_margin(Thickness::new(12.0, 2.0, 10.0, 4.0));
    pane.add(Dock::Top, note.clone().upcast());

    let rows = Rows::new();
    AutomationProperties::set_name(&rows.view, Some("Revisions"));
    pane.set_focus(rows.view.clone().upcast());
    let this = Rc::new(Revisions {
        pane: Rc::downgrade(pane),
        rows: rows.clone(),
        note,
        filter: RefCell::default(),
        items: RefCell::new(Rc::new([])),
    });
    let all = [("Accept All", true), ("Reject All", false)].map(|(name, accept)| {
        let tip = format!("{name} Changes That Are Shown");
        let button = flat_button(name, &tip);
        let weak = Rc::downgrade(&this);
        button.click(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            let Some(pane) = this.pane.upgrade() else {
                return;
            };
            let filter = this.filter.borrow().clone();
            pane.form
                .session
                .edit(|editor| editor.settle_all(accept, &filter));
        });
        button.upcast()
    });
    let under = row(all);
    under.set_margin(Thickness::new(6.0, 2.0, 6.0, 6.0));
    pane.add(Dock::Bottom, under);
    pane.fill(rows.view.clone().upcast());

    let weak = Rc::downgrade(&this);
    rows.on_pick(move |index| {
        if let Some(this) = weak.upgrade() {
            this.select(index);
        }
    });
    let weak = Rc::downgrade(pane);
    rows.on_enter(move |_| {
        if let Some(editor) = weak.upgrade().and_then(|pane| pane.editor()) {
            editor.canvas().focus();
        }
    });
    let (weak, own, check) = (Rc::downgrade(&this), session.clone(), tracking.clone());
    form.on_change(move || {
        let Some(this) = weak.upgrade() else { return };
        *this.filter.borrow_mut() = ChangeFilter {
            author: author.get().flatten(),
            formatting: kind.get().flatten(),
        };
        let is_on = check.is_on();
        if own.read(|editor| editor.document().settings.track_revisions()) != is_on {
            own.edit(|editor| editor.set_tracking(is_on));
        }
        if let Some(markup) = markup.changed().or(markup.get()) {
            let mut view = own.view_options();
            view.layout.markup = markup;
            own.set_view_options(view);
        }
        this.find(&own);
    });
    let weak = Rc::downgrade(form);
    pane.on_update(move |change: SessionChange| {
        if change.document {
            let tracks = session.read(|editor| editor.document().settings.track_revisions());
            if let (true, Some(form)) = (tracking.is_on() != tracks, weak.upgrade()) {
                form.quietly(|| tracking.set(tracks));
            }
            this.find(&session);
        }
        this.mark_here(&session);
    });
}

/// What a change did, and what it is about.
fn item_of(editor: &mut Editor, change: Change, metric: bool) -> Item {
    let document = editor.document().clone();
    let start = &change.range.start;
    let kind = document.story(start.story).map(|story| story.kind);
    let place = match kind {
        Some(StoryKind::Header) => Some("header"),
        Some(StoryKind::Footer) => Some("footer"),
        Some(StoryKind::Footnote) => Some("footnote"),
        Some(StoryKind::Endnote) => Some("endnote"),
        Some(StoryKind::Comment) => Some("comment"),
        Some(StoryKind::TextBox) => Some("text box"),
        _ => None,
    };
    let text = match change.kind {
        ChangeKind::Format => {
            let paragraph = document.paragraph(start);
            let run = paragraph.map(|paragraph| {
                let run = paragraph.run_of(start.offset as usize);
                run.map_or(&paragraph.mark, |run| &run.props).clone()
            });
            let words = run.and_then(|run| {
                let old = &run.change.as_ref()?.old;
                let mut new = run.without(old);
                new.change = None;
                Some(describe_run(&new, editor.resolver()))
            });
            words.unwrap_or_default().join(", ")
        }
        ChangeKind::ParagraphFormat => {
            let props = document.paragraph(start).map(|found| found.props.clone());
            let words = props.and_then(|props| {
                let old = &props.change.as_ref()?.old;
                let mut new = props.without(old);
                new.change = None;
                Some(describe_paragraph(&new, metric))
            });
            words.unwrap_or_default().join(", ")
        }
        ChangeKind::SectionFormat | ChangeKind::TableFormat => String::new(),
        _ => {
            let text = document.text_of(&change.range);
            let text: String = text.chars().take(300).collect();
            match text.trim_matches(' ') {
                "" if text.is_empty() => String::new(),
                "\n" => "Paragraph mark".to_owned(),
                _ => text.replace('\n', " \u{B6} ").trim_end().to_owned(),
            }
        }
    };
    Item {
        change,
        place,
        text,
    }
}

fn is_format(kind: ChangeKind) -> bool {
    matches!(
        kind,
        ChangeKind::Format
            | ChangeKind::ParagraphFormat
            | ChangeKind::SectionFormat
            | ChangeKind::TableFormat
    )
}

fn name_of(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Inserted => "Inserted",
        ChangeKind::Deleted => "Deleted",
        ChangeKind::MovedFrom => "Moved from here",
        ChangeKind::MovedTo => "Moved here",
        ChangeKind::Format => "Formatted",
        ChangeKind::ParagraphFormat => "Formatted paragraph",
        ChangeKind::SectionFormat => "Formatted section",
        ChangeKind::TableFormat => "Formatted table",
        ChangeKind::RowInserted => "Inserted row",
        ChangeKind::RowDeleted => "Deleted row",
        ChangeKind::CellInserted => "Inserted cell",
        ChangeKind::CellDeleted => "Deleted cell",
    }
}

impl Revisions {
    fn find(self: &Rc<Self>, session: &Rc<WordSession>) {
        let Some(pane) = self.pane.upgrade() else {
            return;
        };
        let filter = self.filter.borrow().clone();
        let metric = pane.form.metric;
        let items: Rc<[Item]> = session
            .ask(|editor| {
                let document = editor.document().clone();
                let stories = document.shown_stories().into_iter();
                let changes = stories.flat_map(|story| document.changes(story));
                let wanted = changes.filter(|change| {
                    let is_author = filter.author.as_ref();
                    is_author.is_none_or(|name| *name == change.author.name)
                        && filter
                            .formatting
                            .is_none_or(|wanted| wanted == is_format(change.kind))
                });
                let wanted: Vec<Change> = wanted.collect();
                wanted
                    .into_iter()
                    .map(|change| item_of(editor, change, metric))
                    .collect::<Vec<_>>()
            })
            .into();
        self.note.set_text(Some(&match items.len() {
            0 => "No changes".to_owned(),
            1 => "1 change".to_owned(),
            count => format!("{count} changes"),
        }));
        if *self.items.borrow() == items {
            return;
        }
        *self.items.borrow_mut() = Rc::clone(&items);
        let weak = Rc::downgrade(self);
        self.rows.fill(items.len(), None, move |index| {
            Some(weak.upgrade()?.row(items.get(index)?))
        });
    }

    fn mark_here(&self, session: &Rc<WordSession>) {
        let range = session.read(|editor| editor.selection().range());
        let items = self.items.borrow();
        let here = items
            .iter()
            .position(|item| item.change.range == range)
            .or_else(|| {
                items.iter().position(|item| {
                    let change = &item.change.range;
                    change.start.story == range.start.story
                        && change.start <= range.start
                        && range.end <= change.end
                })
            });
        self.rows.choose(here, true);
    }

    fn select(&self, index: usize) {
        let range = self
            .items
            .borrow()
            .get(index)
            .map(|item| item.change.range.clone());
        let Some((pane, range)) = self.pane.upgrade().zip(range) else {
            return;
        };
        let selection = Selection::new(range.start.clone(), range.end.clone());
        pane.form.session.edit(|editor| editor.select(selection));
        if let Some(editor) = pane.editor() {
            editor.canvas().show_range(&range);
        }
    }

    fn settle(&self, range: &ferroui_word_model::TextRange, kind: ChangeKind, accept: bool) {
        let Some(pane) = self.pane.upgrade() else {
            return;
        };
        // An insertion that was formatted too keeps that as a change of its own.
        let filter = ChangeFilter {
            author: None,
            formatting: Some(is_format(kind)),
        };
        pane.form
            .session
            .edit(|editor| editor.settle(accept, Some(range), &filter));
    }

    fn row(self: &Rc<Self>, item: &Item) -> View {
        let change = &item.change;
        let line = DockPanel::new();
        let edge = Border::new();
        edge.set_width(3.0);
        let color = author_color(&change.author.name);
        edge.set_background(Some(solid(color)));
        edge.set_margin(Thickness::new(0.0, 0.0, 8.0, 0.0));
        DockPanel::set_dock(&edge, Dock::Left);
        line.children().add(edge);
        let buttons = [("\u{2713}", "Accept", true), ("\u{2715}", "Reject", false)];
        let buttons = buttons.map(|(sign, name, accept)| {
            let button = flat_button(sign, name);
            let (weak, range, kind) = (Rc::downgrade(self), change.range.clone(), change.kind);
            button.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.settle(&range, kind, accept);
                }
            });
            button.upcast()
        });
        let buttons = row(buttons);
        buttons.set_vertical_alignment(VerticalAlignment::Top);
        DockPanel::set_dock(&buttons, Dock::Right);
        line.children().add(buttons);
        let words = StackPanel::new();
        words.set_spacing(1.0);
        let head = TextBlock::new();
        let mut title = name_of(change.kind).to_owned();
        if let Some(place) = item.place {
            title = format!("{title} in a {place}").replace("a endnote", "an endnote");
        }
        head.set_text(Some(&title));
        head.set_font_weight(FontWeight::SemiBold);
        head.set_font_size(12.0);
        words.children().add(head);
        if !item.text.is_empty() {
            let text = TextBlock::new();
            text.set_text(Some(&item.text));
            text.set_max_lines(3);
            text.set_text_wrapping(ferroui_base::media::TextWrapping::Wrap);
            text.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
            if matches!(change.kind, ChangeKind::Deleted | ChangeKind::MovedFrom) {
                text.set_text_decorations(Some(TextDecorations::strikethrough()));
            }
            words.children().add(text);
        }
        let who = TextBlock::new();
        let name = author_name(&change.author);
        who.set_text(Some(&match date_text(&change.author) {
            Some(date) => format!("{name}, {date}"),
            None => name.to_string(),
        }));
        who.set_font_size(11.0);
        who.set_opacity(0.7);
        words.children().add(who);
        line.children().add(words);
        AutomationProperties::set_name(&line, Some(&format!("{title} by {name}: {}", item.text)));
        line.upcast()
    }
}
