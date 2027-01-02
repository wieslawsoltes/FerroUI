//! The sources of a document, the citations of them, and the table of authorities.

use super::form::{
    above, column, grid, heading, later, nothing, row, scrolled, text, wide, Check, Choice, Form,
    Line, View,
};
use super::DialogButtons;
use crate::session::Source;
use ferroui_controls::{Border, TextBlock};
use ferroui_word_model::cite::CitationStyle;
use ferroui_word_model::edit::{AuthorityOptions, AUTHORITIES};
use ferroui_word_model::{
    source_field_title, CitedSource, Contributors, SourceKind, Sources, TabLeader,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What a line of the fields is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    /// The people with a role.
    Role(&'static str),
    Text(&'static str),
}

/// The fields of one source. Which there are depends on its kind.
struct SourceFields {
    kind: Choice<SourceKind>,
    organization: Check,
    all: Check,
    place: ferroui_base::Ref<Border>,
    lines: RefCell<Vec<(Field, Line)>>,
    source: RefCell<Option<CitedSource>>,
    shown: Cell<Option<(SourceKind, bool)>>,
}

impl SourceFields {
    fn new(form: &Rc<Form>) -> Rc<Self> {
        let kinds: Vec<(SourceKind, &str)> = SourceKind::ALL
            .iter()
            .map(|kind| (*kind, kind.title()))
            .collect();
        Rc::new(Self {
            kind: form.choice(&kinds, Some(&SourceKind::Book)),
            organization: form.check("The author is an organization", Some(false)),
            all: form.check("Show all fields", Some(false)),
            place: Border::new(),
            lines: RefCell::default(),
            source: RefCell::default(),
            shown: Cell::new(None),
        })
    }

    fn view(&self, height: f64) -> View {
        let fields = scrolled(self.place.clone().upcast(), height);
        fields.set_height(height);
        column([
            above("Type of source", self.kind.view()),
            fields,
            row([self.organization.view(), self.all.view()]),
        ])
    }

    /// Shows a source, or nothing.
    fn show(&self, form: &Rc<Form>, source: Option<CitedSource>) {
        self.kind
            .set(source.as_ref().map(CitedSource::kind).as_ref());
        let is_organization = source.as_ref().is_some_and(|source| {
            let names = source.contributors(source.kind().author_role());
            matches!(names, Contributors::Organisation(_))
        });
        self.organization.set(is_organization);
        let is_some = source.is_some();
        self.kind.enable(is_some);
        self.organization.enable(is_some);
        *self.source.borrow_mut() = source;
        self.shown.set(None);
        self.lines.borrow_mut().clear();
        self.follow(form);
    }

    /// Makes the lines again when there are others for the kind.
    fn follow(&self, form: &Rc<Form>) {
        self.take();
        let Some(source) = self.source.borrow().clone() else {
            self.place.set_child(None);
            return;
        };
        let wanted = (source.kind(), self.all.is_on());
        if self.shown.replace(Some(wanted)) == Some(wanted) {
            return;
        }
        let (kind, all) = wanted;
        let mut fields = vec![Field::Role(kind.author_role())];
        let (main, more) = (kind.fields(), kind.more_fields());
        if all {
            fields.extend(kind.other_roles().iter().map(|role| Field::Role(role)));
        }
        fields.extend(main.iter().map(|name| Field::Text(name)));
        if all {
            fields.extend(more.iter().map(|name| Field::Text(name)));
        }
        let mut lines = Vec::new();
        let mut cells: Vec<View> = Vec::new();
        for field in fields {
            let (name, value) = match field {
                Field::Role(role) => (role, source.contributors(role).to_text()),
                Field::Text(name) => (name, source.get(name).unwrap_or_default().to_owned()),
            };
            let mut line = form.line(Some(&value));
            if matches!(field, Field::Role(_)) {
                line = line.hint("Last, First Middle; Last, First");
            }
            cells.extend(super::form::named(&source_field_title(name), line.view()));
            lines.push((field, line));
        }
        self.place.set_child(Some(grid("130,*", cells)));
        *self.lines.borrow_mut() = lines;
    }

    /// Writes what is in the lines into the source.
    fn take(&self) {
        let mut source = self.source.borrow_mut();
        let Some(source) = source.as_mut() else {
            return;
        };
        let main = source.kind().author_role();
        for (field, line) in self.lines.borrow().iter() {
            let value = line.get();
            match field {
                Field::Role(role) if *role == main && self.organization.is_on() => {
                    source.set_contributors(role, &Contributors::Organisation(value));
                }
                Field::Role(role) => {
                    source.set_contributors(role, &Contributors::parse(&value));
                }
                Field::Text(name) => source.set(name, &value),
            }
        }
        if let Some(kind) = self.kind.get() {
            // Who made it stays the same for another kind.
            let (old, new) = (main, kind.author_role());
            source.set_kind(kind);
            if old != new {
                let names = source.contributors(old);
                source.set_contributors(old, &Contributors::default());
                source.set_contributors(new, &names);
            }
        }
    }

    fn get(&self) -> Option<CitedSource> {
        self.take();
        self.source.borrow().clone()
    }
}

/// The dialog for a new source, which is cited at the caret.
pub(super) fn open_new(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let fields = SourceFields::new(form);
    fields.show(form, Some(CitedSource::new(SourceKind::Book, "")));
    let view = wide(fields.view(300.0), 480.0);
    let first = fields.lines.borrow().first().map(|(_, line)| line.clone());
    if let Some(first) = first {
        later(move || {
            first.text_box().focus();
        });
    }
    let (own, weak) = (Rc::clone(&fields), Rc::downgrade(form));
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        own.follow(&form);
        let is_named = own
            .get()
            .is_some_and(|source| source.title().is_some() || !source.creators().is_empty());
        form.allow(is_named);
    });
    form.show("Create Source", view, DialogButtons::default(), move || {
        let Some(mut source) = fields.get() else {
            return false;
        };
        session.edit(|editor| {
            let mut sources = editor.document().sources();
            let tag = sources.free_tag(&source);
            source.set("Tag", &tag);
            sources.put(source.clone());
            editor.change(ferroui_word_model::edit::Action::Citation, |editor| {
                editor.set_sources(&sources);
                editor.insert_citation(&tag)
            })
        })
    })
}

/// The dialog with all sources.
pub(super) fn open_all(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let (sources, cited) = session.read(|editor| {
        let document = editor.document();
        (document.sources(), document.cited_tags())
    });
    let sources = Rc::new(RefCell::new(sources));
    let names = {
        let sources = Rc::clone(&sources);
        move || -> Vec<String> {
            let sources = sources.borrow();
            let list = sources.list.iter();
            list.map(|source| {
                let mark = if cited.iter().any(|tag| tag == source.tag()) {
                    "\u{2713} "
                } else {
                    "    "
                };
                format!("{mark}{}", source.summary())
            })
            .collect()
        }
    };
    let first = (!sources.borrow().list.is_empty()).then_some(0);
    let list = form.list(&names(), first, 250.0);
    let styles: Vec<(Option<CitationStyle>, &str)> = CitationStyle::ALL
        .iter()
        .map(|style| (Some(*style), style.name()))
        .collect();
    let style = form.choice(&styles, Some(&sources.borrow().style));
    let fields = SourceFields::new(form);
    let entry = TextBlock::new();
    entry.set_text_wrapping(ferroui_base::media::TextWrapping::Wrap);
    entry.set_height(60.0);
    let at = Rc::new(Cell::new(first));
    fields.show(
        form,
        first.map(|first| sources.borrow().list[first].clone()),
    );

    let names = Rc::new(names);
    // The fields belong to the source that was chosen before.
    let keep = {
        let (sources, fields, at) = (Rc::clone(&sources), Rc::clone(&fields), Rc::clone(&at));
        Rc::new(move || {
            if let (Some(index), Some(source)) = (at.get(), fields.get()) {
                if let Some(slot) = sources.borrow_mut().list.get_mut(index) {
                    *slot = source;
                }
            }
        })
    };
    let go_to = {
        let (sources, fields, at) = (Rc::clone(&sources), Rc::clone(&fields), Rc::clone(&at));
        let (list, names, weak) = (list.clone(), Rc::clone(&names), Rc::downgrade(form));
        Rc::new(move |index: Option<usize>| {
            let Some(form) = weak.upgrade() else { return };
            at.set(index);
            let source = index.and_then(|index| sources.borrow().list.get(index).cloned());
            form.quietly(|| {
                fields.show(&form, source);
                list.fill(&names(), index);
            });
        })
    };
    let (own, kept, go) = (Rc::clone(&sources), Rc::clone(&keep), Rc::clone(&go_to));
    let new = form.button("New", move || {
        kept();
        let index = {
            let mut sources = own.borrow_mut();
            let tag = sources.free_tag(&CitedSource::new(SourceKind::Book, ""));
            let mut source = CitedSource::new(SourceKind::Book, &tag);
            source.set("Title", "New Source");
            sources.list.push(source);
            sources.list.len() - 1
        };
        go(Some(index));
    });
    let (own, place) = (Rc::clone(&sources), Rc::clone(&at));
    let delete = form.button("Delete", move || {
        let Some(index) = place.get() else { return };
        let count = {
            let mut sources = own.borrow_mut();
            sources.list.remove(index);
            sources.list.len()
        };
        go_to(count.checked_sub(1).map(|last| index.min(last)));
    });
    let view = wide(
        grid(
            "260,*",
            [
                column([
                    above("Sources in the document (\u{2713} is cited)", list.view()),
                    row([new.upcast(), delete.clone().upcast()]),
                    above("Style of the citations", style.view()),
                ]),
                fields.view(270.0),
            ],
        ),
        700.0,
    );
    let view = column([
        view,
        heading("In the bibliography"),
        wide(entry.clone().upcast(), 700.0),
    ]);
    let (kept, own, weak) = (Rc::clone(&keep), Rc::clone(&sources), Rc::downgrade(form));
    let (chosen, all) = (style.clone(), list.clone());
    let shown = RefCell::new(names());
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        kept();
        let now = all.get();
        if now.is_some() && now != at.get() {
            at.set(now);
            let source = now.and_then(|index| own.borrow().list.get(index).cloned());
            fields.show(&form, source);
        } else {
            fields.follow(&form);
            // A list that is filled again loses the focus.
            let now = names();
            if *shown.borrow() != now {
                all.fill(&now, at.get());
                *shown.borrow_mut() = now;
            }
        }
        own.borrow_mut().style = chosen.get().flatten();
        let sources = own.borrow();
        let source = at.get().and_then(|index| sources.list.get(index));
        let line = source.map(|source| sources.entry(source).text());
        entry.set_text(Some(line.as_deref().unwrap_or_default()));
        delete.set_is_enabled(source.is_some());
    });
    form.show(
        "Source Manager",
        view,
        DialogButtons::default(),
        move || {
            keep();
            let mut sources: Sources = sources.borrow().clone();
            // A source with another name or year keeps its tag, which the citations use.
            for index in 0..sources.list.len() {
                if sources.list[index].tag().is_empty() {
                    let tag = sources.free_tag(&sources.list[index]);
                    sources.list[index].set("Tag", &tag);
                }
            }
            session.edit(|editor| editor.set_sources(&sources));
            true
        },
    )
}

/// The dialog for a citation of a source that is not known yet.
pub(super) fn open_placeholder(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let sources = session.read(|editor| editor.document().sources());
    let free = (1..)
        .map(|number| format!("Placeholder{number}"))
        .find(|name| sources.get(name).is_none());
    let name = form.line(free.as_deref());
    let first = name.clone();
    later(move || {
        first.text_box().focus();
        first.text_box().select_all();
    });
    let view = wide(
        column([
            text("The name stands for a source that is filled in later."),
            above("Name of the placeholder", name.view()),
        ]),
        340.0,
    );
    form.show(
        "Placeholder Name",
        view,
        DialogButtons::default(),
        move || {
            let name: String = name.get().chars().filter(|c| c.is_alphanumeric()).collect();
            if name.is_empty() {
                return false;
            }
            session.edit(|editor| {
                let mut sources = editor.document().sources();
                editor.change(ferroui_word_model::edit::Action::Citation, |editor| {
                    if sources.get(&name).is_none() {
                        sources.put(CitedSource::new(SourceKind::Other, &name));
                        editor.set_sources(&sources);
                    }
                    editor.insert_citation(&name)
                })
            })
        },
    )
}

/// The dialog for the citation with the caret.
pub(super) fn open_citation(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let found = session.read(|editor| {
        let document = editor.document();
        let place = &editor.selection().range().start;
        let (field, citation) = document.citation_at(place)?;
        Some((field, citation, document.sources(), document.cited_tags()))
    });
    let Some((field, citation, sources, cited)) = found else {
        return false;
    };
    let names: Vec<String> = citation
        .items
        .iter()
        .map(|item| {
            let source = sources.get(&item.tag);
            source.map_or_else(|| item.tag.clone(), CitedSource::summary)
        })
        .collect();
    let choices: Vec<(usize, &str)> = names
        .iter()
        .enumerate()
        .map(|(index, name)| (index, &**name))
        .collect();
    let which = form.choice(&choices, Some(&0));
    let pages = form.line(Some(""));
    let volume = form.line(Some(""));
    let prefix = form.line(Some(""));
    let suffix = form.line(Some(""));
    let author = form.check("Author", Some(false));
    let year = form.check("Year", Some(false));
    let title = form.check("Title", Some(false));
    let remove = form.check("Take this source out", Some(false));
    let shown = TextBlock::new();
    shown.set_text_wrapping(ferroui_base::media::TextWrapping::Wrap);
    let view = wide(
        column([
            above("Source", which.view()),
            grid(
                "*,*",
                [
                    above("Pages", pages.view()),
                    above("Volume", volume.view()),
                    above("Text before it", prefix.view()),
                    above("Text behind it", suffix.view()),
                ],
            ),
            heading("Leave out"),
            row([author.view(), year.view(), title.view()]),
            remove.view(),
            heading("Preview"),
            shown.clone().upcast(),
        ]),
        420.0,
    );
    let citation = Rc::new(RefCell::new(citation));
    let gone: Rc<RefCell<Vec<usize>>> = Rc::default();
    let last = Cell::new(None);
    let result = {
        let (citation, gone) = (Rc::clone(&citation), Rc::clone(&gone));
        move || {
            let mut left = citation.borrow().clone();
            let gone = gone.borrow();
            let mut index = 0;
            left.items.retain(|_| {
                index += 1;
                !gone.contains(&(index - 1))
            });
            left
        }
    };
    let preview = result.clone();
    form.on_change(move || {
        let now = which.get().unwrap_or(0);
        let mut known = citation.borrow_mut();
        let Some(item) = known.items.get_mut(now) else {
            return;
        };
        if last.replace(Some(now)) == Some(now) {
            let some = |line: &Line| Some(line.get()).filter(|text| !text.trim().is_empty());
            item.pages = some(&pages);
            item.volume = some(&volume);
            item.prefix = some(&prefix);
            item.suffix = some(&suffix);
            item.no_author = author.is_on();
            item.no_year = year.is_on();
            item.no_title = title.is_on();
            let mut gone = gone.borrow_mut();
            gone.retain(|index| *index != now);
            if remove.is_on() {
                gone.push(now);
            }
        } else {
            let set = |line: &Line, text: &Option<String>| {
                line.set(text.as_deref().unwrap_or_default());
            };
            set(&pages, &item.pages);
            set(&volume, &item.volume);
            set(&prefix, &item.prefix);
            set(&suffix, &item.suffix);
            author.set(item.no_author);
            year.set(item.no_year);
            title.set(item.no_title);
            remove.set(gone.borrow().contains(&now));
        }
        drop(known);
        let left = preview();
        let text = if left.items.is_empty() {
            String::new()
        } else {
            sources.citation(&left, &cited)
        };
        shown.set_text(Some(&text));
    });
    form.show("Edit Citation", view, DialogButtons::default(), move || {
        session.edit(|editor| editor.set_citation(&field, &result()))
    })
}

/// The dialog that marks the selected text for the table of authorities.
pub(super) fn open_authority(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let selected = session.read(|editor| {
        let range = editor.selection().range();
        editor.document().text_of(&range).trim().replace('\n', " ")
    });
    let long = form.line(Some(&selected));
    let short = form.line(Some(&selected));
    let kinds: Vec<(u8, &str)> = (1..).zip(AUTHORITIES).collect();
    let kind = form.choice(&kinds, Some(&1));
    let view = wide(
        column([
            above("Long citation, for the table", long.view()),
            above("Short citation, which the text uses later", short.view()),
            above("Category", kind.view()),
        ]),
        420.0,
    );
    let mark = move |all: bool| {
        let (long, short) = (long.get().replace('\n', " "), short.get());
        let kind = kind.get().unwrap_or(1);
        session.edit(|editor| editor.mark_authority(&long, &short, kind, all)) > 0
    };
    let mark = Rc::new(mark);
    let all = Rc::clone(&mark);
    form.on_other(move || all(true));
    let buttons = DialogButtons {
        accept: Some("Mark"),
        other: Some("Mark All"),
        cancel: "Close",
    };
    form.show("Mark Citation", view, buttons, move || mark(false))
}

/// The dialog for a table of authorities.
pub(super) fn open_authorities(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let marked = session.read(|editor| editor.marked_authorities());
    let mut kinds: Vec<(u8, &str)> = vec![(0, "All")];
    kinds.extend((1..).zip(AUTHORITIES));
    let kind = form.choice(&kinds, Some(&0));
    let passim = form.check(
        "Use \u{201C}passim\u{201D} for five and more pages",
        Some(true),
    );
    let looks = form.check("Keep the formatting of the text", Some(true));
    let leader = form.choice(
        &[
            (TabLeader::None, "(none)"),
            (TabLeader::Dot, "\u{2026}\u{2026}\u{2026}"),
            (TabLeader::Hyphen, "- - - - -"),
            (TabLeader::Underscore, "_____"),
        ],
        Some(&TabLeader::Dot),
    );
    let hint = if marked.is_empty() {
        text("No text is marked yet. Select a citation and choose Mark Citation first.")
    } else {
        nothing()
    };
    let view = wide(
        column([
            grid(
                "*,*",
                [
                    above("Category", kind.view()),
                    above("Tab leader", leader.view()),
                ],
            ),
            passim.view(),
            looks.view(),
            hint,
        ]),
        400.0,
    );
    form.show(
        "Table of Authorities",
        view,
        DialogButtons::default(),
        move || {
            let categories = match kind.get() {
                Some(kind) if kind > 0 => vec![kind],
                _ if marked.is_empty() => vec![1],
                _ => marked.clone(),
            };
            let options = AuthorityOptions {
                categories,
                passim: passim.is_on(),
                keep_looks: looks.is_on(),
                leader: leader.get().unwrap_or(TabLeader::Dot),
            };
            session.printed(|layout, _| layout.finish());
            session.edit(|editor| {
                let source = Source { session: &session };
                editor.insert_authorities(&options, &source)
            })
        },
    )
}
