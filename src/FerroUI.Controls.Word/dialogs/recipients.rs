//! The list of the people who get a document: what is in it, who of them gets the document, and
//! what its columns are for.

use super::form::{
    above, column, grid, later, named, row, scrolled, text, wide, Check, Choice, Form, Line, View,
};
use super::{DialogButtons, WordEditor};
use crate::mailing;
use ferroui_controls::{Border, TextBlock};
use ferroui_word_model::merge::{AddressPart, AddressParts, Merge, MergeData};
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::path::PathBuf;
use std::rc::Rc;

/// What the value of a column is compared with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Test {
    Equal,
    Other,
    Less,
    Greater,
    Contains,
    Lacks,
    Blank,
    Filled,
}

const TESTS: [(Test, &str); 8] = [
    (Test::Equal, "is"),
    (Test::Other, "is not"),
    (Test::Less, "is less than"),
    (Test::Greater, "is greater than"),
    (Test::Contains, "contains"),
    (Test::Lacks, "does not contain"),
    (Test::Blank, "is empty"),
    (Test::Filled, "is not empty"),
];

/// Two values as people order them: numbers by their size, and texts without regard to capitals.
fn order(one: &str, other: &str) -> Ordering {
    let (one, other) = (one.trim(), other.trim());
    match (one.parse::<f64>(), other.parse::<f64>()) {
        (Ok(one), Ok(other)) => one.total_cmp(&other),
        _ => one.to_lowercase().cmp(&other.to_lowercase()),
    }
}

impl Test {
    fn holds(self, value: &str, with: &str) -> bool {
        match self {
            Self::Equal => order(value, with) == Ordering::Equal,
            Self::Other => order(value, with) != Ordering::Equal,
            Self::Less => order(value, with) == Ordering::Less,
            Self::Greater => order(value, with) == Ordering::Greater,
            Self::Contains => value.to_lowercase().contains(&with.to_lowercase()),
            Self::Lacks => !value.to_lowercase().contains(&with.to_lowercase()),
            Self::Blank => value.trim().is_empty(),
            Self::Filled => !value.trim().is_empty(),
        }
    }
}

/// The list while it is changed.
struct EditedList {
    data: MergeData,
    parts: AddressParts,
    /// The rows in the order in which they are shown, and whether each gets the document.
    rows: Vec<(usize, bool)>,
    /// The line that is shown.
    at: Option<usize>,
    names: Vec<String>,
}

impl EditedList {
    fn new(merge: &Merge) -> Self {
        let mut rows: Vec<(usize, bool)> = merge.chosen.iter().map(|row| (*row, true)).collect();
        let mut is_known = vec![false; merge.data.rows.len()];
        for (row, _) in &rows {
            if let Some(known) = is_known.get_mut(*row) {
                *known = true;
            }
        }
        let others = is_known.iter().enumerate().filter(|(_, known)| !**known);
        rows.extend(others.map(|(row, _)| (row, false)));
        let mut list = Self {
            data: merge.data.clone(),
            parts: merge.parts.clone(),
            at: (!rows.is_empty()).then_some(0),
            names: Vec::new(),
            rows,
        };
        list.name_all();
        list
    }

    fn name(&self, line: usize) -> String {
        let (row, is_chosen) = self.rows[line];
        let of = |part: AddressPart| {
            let column = self.parts.column(part);
            column.map_or("", |column| self.data.cell(row, column).trim())
        };
        let mut name = [of(AddressPart::FirstName), of(AddressPart::LastName)].join(" ");
        if name.trim().is_empty() {
            let cells = self.data.rows[row].iter();
            let filled = cells.filter(|cell| !cell.trim().is_empty()).take(3);
            name = filled.cloned().collect::<Vec<_>>().join(", ");
        }
        let name = match name.trim() {
            "" => "(empty)",
            name => name,
        };
        let mark = if is_chosen { "\u{2713} " } else { "    " };
        format!("{mark}{name}").replace('\n', " ")
    }

    fn name_all(&mut self) {
        self.names = (0..self.rows.len()).map(|line| self.name(line)).collect();
    }

    fn sort(&mut self, column: usize, is_down: bool) {
        let at = self.at.map(|at| self.rows[at].0);
        let data = &self.data;
        self.rows.sort_by(|(one, _), (other, _)| {
            let (one, other) = (data.cell(*one, column), data.cell(*other, column));
            // What is empty comes last in both directions.
            let is_empty = one.trim().is_empty().cmp(&other.trim().is_empty());
            let order = order(one, other);
            is_empty.then(if is_down { order.reverse() } else { order })
        });
        self.at = at.and_then(|row| self.rows.iter().position(|(known, _)| *known == row));
        self.name_all();
    }

    fn choose(&mut self, chosen: impl Fn(&MergeData, usize) -> bool) {
        for (row, is_chosen) in &mut self.rows {
            *is_chosen = chosen(&self.data, *row);
        }
        self.name_all();
    }

    fn add(&mut self) {
        self.data
            .rows
            .push(vec![String::new(); self.data.columns.len()]);
        self.rows.push((self.data.rows.len() - 1, true));
        self.at = Some(self.rows.len() - 1);
        self.name_all();
    }

    fn remove(&mut self) {
        let Some(at) = self.at else { return };
        let (row, _) = self.rows.remove(at);
        self.data.rows.remove(row);
        for (other, _) in &mut self.rows {
            *other -= usize::from(*other > row);
        }
        self.at = self.rows.len().checked_sub(1).map(|last| at.min(last));
        self.name_all();
    }

    fn is_empty_row(&self, row: usize) -> bool {
        self.data.rows[row]
            .iter()
            .all(|cell| cell.trim().is_empty())
    }

    fn to_merge(&self, old: &Merge) -> Merge {
        let chosen = self.rows.iter().filter(|(row, is_chosen)| {
            // A line that was begun and never filled is nobody.
            *is_chosen && !self.is_empty_row(*row)
        });
        Merge {
            chosen: chosen.map(|(row, _)| *row).collect(),
            data: self.data.clone(),
            parts: self.parts.clone(),
            ..old.clone()
        }
    }
}

/// The fields of one line of the list.
struct Fields {
    place: ferroui_base::Ref<Border>,
    lines: RefCell<Vec<Line>>,
    included: Check,
}

impl Fields {
    fn show(&self, form: &Rc<Form>, list: &EditedList) {
        let mut lines = Vec::new();
        let mut cells: Vec<View> = Vec::new();
        let row = list.at.map(|at| list.rows[at]);
        if let Some((row, _)) = row {
            for (column, name) in list.data.columns.iter().enumerate() {
                let line = form.line(Some(list.data.cell(row, column)));
                cells.extend(named(name, line.view()));
                lines.push(line);
            }
        }
        self.place.set_child(Some(grid("120,*", cells)));
        *self.lines.borrow_mut() = lines;
        self.included
            .set(row.is_some_and(|(_, is_chosen)| is_chosen));
        self.included.enable(row.is_some());
    }

    /// Writes what is in the fields into the list.
    fn take(&self, list: &mut EditedList) {
        let Some(at) = list.at else { return };
        let (row, was_chosen) = list.rows[at];
        let mut is_changed = was_chosen != self.included.is_on();
        list.rows[at].1 = self.included.is_on();
        let cells = &mut list.data.rows[row];
        cells.resize(list.data.columns.len().max(cells.len()), String::new());
        for (cell, line) in cells.iter_mut().zip(self.lines.borrow().iter()) {
            let text = line.get();
            is_changed |= *cell != text;
            *cell = text;
        }
        if is_changed {
            list.names[at] = list.name(at);
        }
    }

    fn focus_first(&self) {
        let first = self.lines.borrow().first().cloned();
        if let Some(first) = first {
            later(move || {
                first.text_box().focus();
            });
        }
    }
}

fn column_choice(form: &Rc<Form>, data: &MergeData, none: Option<&str>) -> Choice<Option<usize>> {
    let mut choices: Vec<(Option<usize>, &str)> =
        none.map(|none| (None, none)).into_iter().collect();
    let columns = data.columns.iter().enumerate();
    choices.extend(columns.map(|(index, name)| (Some(index), name.as_str())));
    let first = choices.first().map(|(first, _)| *first);
    form.choice(&choices, first.as_ref())
}

/// The dialog with the list, or with a new one.
pub(super) fn open(form: &Rc<Form>, is_new: bool) -> bool {
    let session = form.session.clone();
    let known = session.recipients().filter(|_| !is_new);
    let old = Rc::new(known.map_or_else(
        || Merge::new(mailing::empty_list()),
        |merge| (*merge).clone(),
    ));
    let list = Rc::new(RefCell::new(EditedList::new(&old)));
    let fields = Rc::new(Fields {
        place: Border::new(),
        lines: RefCell::default(),
        included: form.check("Gets the document", Some(true)),
    });
    fields.show(form, &list.borrow());
    fields.focus_first();
    let view = {
        let list = list.borrow();
        form.list(&list.names, list.at, 268.0)
    };

    // Something is done with the list, and everything is shown anew.
    let act = {
        let (list, fields, view, weak) = (
            Rc::clone(&list),
            Rc::clone(&fields),
            view.clone(),
            Rc::downgrade(form),
        );
        Rc::new(move |change: &dyn Fn(&mut EditedList)| {
            let Some(form) = weak.upgrade() else { return };
            {
                let mut list = list.borrow_mut();
                fields.take(&mut list);
                change(&mut list);
            }
            form.quietly(|| {
                let list = list.borrow();
                fields.show(&form, &list);
                view.fill(&list.names, list.at);
            });
        })
    };
    let button = |name: &str, change: fn(&mut EditedList), focuses: bool| {
        let (act, fields) = (Rc::clone(&act), Rc::clone(&fields));
        let button = form.button(name, move || {
            act(&change);
            if focuses {
                fields.focus_first();
            }
        });
        button.upcast()
    };
    let buttons = row([
        button("New", EditedList::add, true),
        button("Delete", EditedList::remove, false),
        button("All", |list| list.choose(|_, _| true), false),
        button("None", |list| list.choose(|_, _| false), false),
    ]);

    let sorted = column_choice(form, &list.borrow().data, Some("(as in the list)"));
    let is_down = form.check("Descending", Some(false));
    let filtered = column_choice(form, &list.borrow().data, Some("(no condition)"));
    let test = form.choice(&TESTS, Some(&Test::Equal));
    let value = form.line(Some(""));
    let new_column = form.line(Some("")).hint("New column");
    let add_column = {
        let (act, name) = (Rc::clone(&act), new_column.clone());
        form.button("Add Column", move || {
            let text = name.get().trim().to_owned();
            act(&move |list: &mut EditedList| {
                if !text.is_empty() && list.data.column(&text).is_none() {
                    list.data.columns.push(text.clone());
                    for row in &mut list.data.rows {
                        row.push(String::new());
                    }
                    list.parts = AddressParts::of(&list.data);
                }
            });
            name.set("");
        })
    };

    let scroll = scrolled(fields.place.clone().upcast(), 268.0);
    scroll.set_height(268.0);
    let save_hint = if is_new {
        text("Save the list as a file, so that the document finds it the next time.")
    } else {
        text("A change of the list here does not change the file that it is from.")
    };
    let content = wide(
        column([
            grid(
                "290,*",
                [
                    column([view.view(), buttons]),
                    column([scroll, fields.included.view()]),
                ],
            ),
            grid(
                "*,*,*,*",
                [
                    above("Sort by", sorted.view()),
                    above("Only those whose", filtered.view()),
                    above("Condition", test.view()),
                    above("Value", value.view()),
                    is_down.view(),
                    super::form::nothing(),
                    new_column.view(),
                    add_column.upcast(),
                ],
            ),
            save_hint,
        ]),
        700.0,
    );

    let (own, all, entries) = (Rc::clone(&list), view.clone(), Rc::clone(&fields));
    let weak = Rc::downgrade(form);
    let shown = RefCell::new(list.borrow().names.clone());
    let last_sort = Cell::new((None, false));
    let last_filter = RefCell::new((None, Test::Equal, String::new()));
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        let sort = (sorted.get().flatten(), is_down.is_on());
        let filter = (
            filtered.get().flatten(),
            test.get().unwrap_or(Test::Equal),
            value.get(),
        );
        if last_sort.replace(sort) != sort {
            act(&|list: &mut EditedList| match sort.0 {
                Some(column) => list.sort(column, sort.1),
                None => {
                    list.rows.sort_by_key(|(row, _)| *row);
                    list.name_all();
                }
            });
        }
        if last_filter.replace(filter.clone()) != filter {
            let (column, test, value) = filter;
            act(&|list: &mut EditedList| {
                list.choose(|data, row| {
                    column.is_none_or(|column| test.holds(data.cell(row, column), &value))
                });
            });
        }
        let mut list = own.borrow_mut();
        entries.take(&mut list);
        let now = all.get();
        if now.is_some() && now != list.at {
            list.at = now;
            entries.show(&form, &list);
        }
        // A list that is filled again loses the focus.
        if *shown.borrow() != list.names {
            all.fill(&list.names, list.at);
            shown.borrow_mut().clone_from(&list.names);
        }
    });
    let editor = form.editor.clone();
    let save = {
        let (session, list, fields, old) = (
            session.clone(),
            Rc::clone(&list),
            Rc::clone(&fields),
            Rc::clone(&old),
        );
        Rc::new(move || {
            let mut list = list.borrow_mut();
            fields.take(&mut list);
            let path = session.recipients_path().filter(|_| !is_new);
            let path = path.as_ref().map(|path| path.to_string_lossy());
            session.update_recipients(list.to_merge(&old), path.as_deref())
        })
    };
    let take = Rc::clone(&save);
    form.on_other(move || {
        if take() {
            if let Some(editor) = editor.upgrade() {
                later(move || {
                    editor.save_recipients();
                });
            }
        }
        true
    });
    let title = if is_new {
        "New Address List"
    } else {
        "Mail Merge Recipients"
    };
    let buttons = DialogButtons {
        other: Some("Save As\u{2026}"),
        ..DialogButtons::default()
    };
    form.show(title, content, buttons, move || save())
}

/// The dialog that says which column has which part of an address.
pub(super) fn open_match(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let Some(merge) = session.recipients() else {
        return false;
    };
    let mut cells: Vec<View> = Vec::new();
    let mut choices: Vec<(AddressPart, Choice<Option<usize>>)> = Vec::new();
    for part in AddressPart::ALL {
        let choice = column_choice(form, &merge.data, Some("(not matched)"));
        choice.set(Some(&merge.parts.column(*part)));
        cells.extend(named(part.title(), choice.view()));
        choices.push((*part, choice));
    }
    let keeps = form.check(
        "Keep lines that are empty because the list has nothing for them",
        Some(merge.keeps_blank_lines),
    );
    let fields = scrolled(grid("190,*", cells), 340.0);
    let view = wide(
        column([
            text(
                "Address blocks and greeting lines are made of these parts. Choose the column of \
                 the list that has each of them.",
            ),
            fields,
            keeps.view(),
        ]),
        480.0,
    );
    form.show("Match Fields", view, DialogButtons::default(), move || {
        let mut merge = (*merge).clone();
        for (part, choice) in &choices {
            merge.parts.set_column(*part, choice.get().flatten());
        }
        merge.keeps_blank_lines = keeps.is_on();
        let path = session.recipients_path();
        let path = path.as_ref().map(|path| path.to_string_lossy());
        session.update_recipients(merge, path.as_deref())
    })
}

/// The dialog that looks for a person and shows the letter.
pub(super) fn open_find(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let Some(merge) = session.recipients() else {
        return false;
    };
    let wanted = form.line(Some(""));
    let column_of = column_choice(form, &merge.data, Some("All columns"));
    let result = TextBlock::new();
    result.set_text(Some(" "));
    let view = wide(
        column([
            above("Find", wanted.view()),
            above("Look in", column_of.view()),
            result.clone().upcast(),
        ]),
        340.0,
    );
    let first = wanted.clone();
    later(move || {
        first.text_box().focus();
    });
    let (own, weak) = (wanted.clone(), Rc::downgrade(form));
    form.on_change(move || {
        if let Some(form) = weak.upgrade() {
            form.allow(!own.get().trim().is_empty());
        }
    });
    let buttons = DialogButtons {
        accept: Some("Find Next"),
        other: None,
        cancel: "Close",
    };
    form.show("Find Recipient", view, buttons, move || {
        let wanted = wanted.get().trim().to_lowercase();
        let column = column_of.get().flatten();
        let (letter, count) = session.letter();
        let has = |letter: usize| {
            let cells = merge.chosen.get(letter).map(|row| &merge.data.rows[*row]);
            let mut cells = cells.into_iter().flatten().enumerate();
            cells.any(|(at, cell)| {
                column.is_none_or(|column| column == at) && cell.to_lowercase().contains(&wanted)
            })
        };
        // From the one behind the one that is shown to that one.
        let found = (1..=count)
            .map(|step| (letter + step) % count)
            .find(|letter| has(*letter));
        match found {
            Some(found) => {
                session.show_letter(Some(found));
                let text = format!("Record {} of {count} is shown.", found + 1);
                result.set_text(Some(&text));
            }
            None => result.set_text(Some("The list does not have this text.")),
        }
        false
    })
}

impl WordEditor {
    /// Asks which of the tables of a file has the list.
    pub(crate) fn choose_list(&self, found: Vec<(String, MergeData)>, path: Option<PathBuf>) {
        let Some(session) = self.session() else {
            return;
        };
        let form = Form::new(&self.to_ref(), &session);
        let names: Vec<String> = found
            .iter()
            .map(|(name, list)| format!("{name} ({} records)", list.rows.len()))
            .collect();
        let list = form.list(&names, Some(0), 160.0);
        let view = wide(
            above(
                "The file has several tables. Which one is the list?",
                list.view(),
            ),
            380.0,
        );
        form.show(
            "Select Table",
            view,
            DialogButtons::default(),
            move || match list.get().and_then(|index| found.get(index)) {
                Some((_, list)) => session.set_recipients(list.clone(), path.as_deref()),
                None => false,
            },
        );
    }
}
