//! The spelling of the texts of a worksheet. The [spell checker](ISpellChecker) of the application
//! looks at cells, notes and shapes one after the other while nothing else happens.

use super::super::SpreadsheetEditor;
use super::Question;
use crate::charts::object_of;
use crate::forms::{button, chosen_text, label, set_items, text_of, Form};
use crate::session::SpreadsheetSession;
use ferroui_base::media::{FontWeight, TextWrapping};
use ferroui_base::platform::{spell_checker, ISpellChecker, SpellingError};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{IntoRef, Ref, WeakRef};
use ferroui_controls::documents::Run;
use ferroui_controls::{ListBox, TextBlock, TextBox};
use ferroui_drawingml::text::{TextPosition, TextRange};
use ferroui_spreadsheet_core::drawing::DrawingContent;
use ferroui_spreadsheet_core::worksheet::RichText;
use ferroui_spreadsheet_core::{CellRef, RangeRef, SheetId, Visibility};
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

/// How many texts are looked at before something else can happen.
const BATCH: usize = 64;
/// How much of a text is shown around a word, in characters.
const CONTEXT: usize = 80;

/// Where a text of the worksheet is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Cell(CellRef),
    Note(CellRef),
    Shape(u32),
}

/// A word that is wrong.
#[derive(Clone, Debug)]
struct Mistake {
    place: Place,
    text: Arc<str>,
    /// In bytes of the text.
    range: Range<usize>,
    /// The word is right, but there are two of them in a row.
    is_repeated: bool,
}

impl Mistake {
    fn word(&self) -> &str {
        &self.text[self.range.clone()]
    }
}

/// The places of the words in a text that are the same as the one before them, in bytes.
fn repeated_words(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut last: Option<Range<usize>> = None;
    let mut at = 0;
    for part in text.split_inclusive(|character: char| !character.is_alphanumeric() && character != '\'') {
        let word = part.trim_end_matches(|character: char| !character.is_alphanumeric() && character != '\'');
        let place = at..at + word.len();
        at += part.len();
        if word.is_empty() {
            // Only spaces are between two words in a row.
            if !part.chars().all(|character| character == ' ') {
                last = None;
            }
            continue;
        }
        let is_word = word.chars().any(char::is_alphabetic);
        if last.as_ref().is_some_and(|last| is_word && text[last.clone()].to_lowercase() == word.to_lowercase()) {
            found.push(place.clone());
        }
        last = part[word.len()..].chars().all(|character| character == ' ').then_some(place);
    }
    found
}

/// A look at all texts of a worksheet.
struct SpellCheck {
    editor: WeakRef<SpreadsheetEditor>,
    checker: Rc<dyn ISpellChecker>,
    sheet: SheetId,
    places: Vec<Place>,
    /// The place that is looked at, and how much of its text is done, in bytes.
    next: Cell<(usize, usize)>,
    /// Texts without a mistake.
    right: RefCell<FxHashSet<Arc<str>>>,
    ignored: RefCell<FxHashSet<String>>,
    /// What takes the place of words wherever they are.
    replaced: RefCell<FxHashMap<String, String>>,
    now: RefCell<Option<Mistake>>,
    view: RefCell<Option<View>>,
}

/// The parts of the dialog.
struct View {
    title: Ref<TextBlock>,
    context: Ref<TextBlock>,
    word: Ref<TextBox>,
    suggestions: Ref<ListBox>,
}

impl SpellCheck {
    fn session(&self) -> Option<Rc<SpreadsheetSession>> {
        self.editor.upgrade()?.session()
    }

    fn text_of(&self, place: Place) -> Option<Arc<str>> {
        self.session()?.read_workbook(|workbook| {
            let sheet = workbook.sheet(self.sheet)?;
            match place {
                Place::Cell(cell) => match sheet.cells.value(cell) {
                    ferroui_spreadsheet_core::CellValue::Text(text) => Some(text),
                    _ => None,
                },
                Place::Note(cell) => sheet.comments.get(&cell).map(|comment| comment.text.text.clone()),
                Place::Shape(id) => {
                    let drawing = sheet.drawings.iter().find(|drawing| drawing.id == id)?;
                    let body = object_of(drawing)?.text()?;
                    Some(body.text_in(body.all()).into())
                }
            }
        })
    }

    /// Goes on to the next mistake. What is found is shown, and the end of the worksheet is told.
    fn go(self: &Rc<Self>) {
        *self.now.borrow_mut() = None;
        for _ in 0..BATCH {
            let (index, done) = self.next.get();
            let Some(place) = self.places.get(index).copied() else {
                self.finish();
                return;
            };
            let text = self.text_of(place).filter(|text| done < text.len() && !self.right.borrow().contains(text));
            let Some(text) = text else {
                self.next.set((index + 1, 0));
                continue;
            };
            let Some(errors) = self.check(&text) else {
                // The checker answers later and goes on then.
                return;
            };
            if self.take(place, &text, done, &errors) {
                return;
            }
        }
        let this = Rc::clone(self);
        Dispatcher::ui_thread().post_local(move || this.go(), DispatcherPriority::BACKGROUND);
    }

    /// The wrong words of a text, when the checker knows them at once.
    fn check(self: &Rc<Self>, text: &Arc<str>) -> Option<Vec<SpellingError>> {
        let units: Rc<[u16]> = text.encode_utf16().collect();
        let (answer, is_late) = (Rc::new(RefCell::new(None)), Rc::new(Cell::new(false)));
        let (known, late, weak) = (Rc::clone(&answer), Rc::clone(&is_late), Rc::downgrade(self));
        let (asked, text) = (self.next.get(), text.clone());
        let completion = move |errors: Vec<SpellingError>| {
            if !late.get() {
                *known.borrow_mut() = Some(errors);
                return;
            }
            let Some(this) = weak.upgrade().filter(|this| this.next.get() == asked) else { return };
            if this.places.get(asked.0).is_some_and(|place| !this.take(*place, &text, asked.1, &errors)) {
                this.go();
            }
        };
        self.checker.check_spelling(units, None, Box::new(completion));
        is_late.set(true);
        answer.take()
    }

    /// Looks for the first mistake of a text that is not known already. Says whether there is one.
    fn take(self: &Rc<Self>, place: Place, text: &Arc<str>, done: usize, errors: &[SpellingError]) -> bool {
        let byte = |unit: usize| {
            let mut count = 0;
            let at = text.char_indices().find(|(_, character)| {
                let is_there = count >= unit;
                count += character.len_utf16();
                is_there
            });
            at.map_or(text.len(), |(at, _)| at)
        };
        let wrong = errors.iter().filter(|error| error.length > 0).map(|error| (byte(error.start)..byte(error.end()), false));
        let mut mistakes: Vec<(Range<usize>, bool)> = wrong.collect();
        for range in repeated_words(text) {
            if mistakes.iter().all(|(known, _)| known.start != range.start) {
                mistakes.push((range, true));
            }
        }
        if mistakes.is_empty() {
            self.right.borrow_mut().insert(text.clone());
        }
        mistakes.sort_by_key(|(range, _)| range.start);
        let first = mistakes.into_iter().find(|(range, is_repeated)| {
            range.start >= done && !range.is_empty() && (*is_repeated || !self.ignored.borrow().contains(&text[range.clone()]))
        });
        let index = self.next.get().0;
        let Some((range, is_repeated)) = first else {
            self.next.set((index + 1, 0));
            return false;
        };
        let mistake = Mistake { place, text: text.clone(), range, is_repeated };
        let replaced = self.replaced.borrow().get(mistake.word()).cloned().filter(|_| !is_repeated);
        if let Some(new) = replaced {
            // All of them are changed without another question. The new word is looked at no more.
            return !self.replace(&mistake, &new);
        }
        self.next.set((index, mistake.range.end));
        *self.now.borrow_mut() = Some(mistake);
        self.show();
        true
    }

    /// Writes another word in the place of a wrong one.
    fn replace(&self, mistake: &Mistake, new: &str) -> bool {
        let Some(session) = self.session() else { return false };
        let (sheet, mut range) = (self.sheet, mistake.range.clone());
        if new.is_empty() {
            // The space before a word that is taken away goes with it.
            range.start = mistake.text[..range.start].trim_end_matches(' ').len();
        }
        let name = "Spelling";
        let is_done = match mistake.place {
            Place::Cell(cell) => session.edit(name, Some(cell.row..=cell.row), |workbook| {
                let runs = workbook.sheet(sheet).and_then(|sheet| sheet.cells.cell(cell).runs);
                let mut text = RichText { text: mistake.text.clone(), runs };
                text.replace(range.clone(), new);
                workbook.enter_rich(sheet, cell, &text)
            }),
            Place::Note(cell) => session.edit(name, None, |workbook| {
                let known = workbook.sheet(sheet).and_then(|sheet| sheet.comments.get(&cell)).cloned();
                let Some(mut comment) = known else { return Ok(()) };
                comment.text.replace(range.clone(), new);
                workbook.set_comment(sheet, cell, Some(comment))
            }),
            Place::Shape(id) => session.edit(name, None, |workbook| {
                workbook.change_drawings(sheet, &[id], |drawing| {
                    let changed = object_of(drawing).and_then(|object| {
                        let mut body = object.text()?;
                        let place = |bytes: usize| {
                            let before = &mistake.text[..bytes];
                            let line = before.rfind('\n').map_or(0, |at| at + 1);
                            TextPosition::new(before.matches('\n').count(), before[line..].encode_utf16().count())
                        };
                        let old = TextRange { start: place(range.start), end: place(range.end) };
                        let look = body.paragraphs.get(old.start.paragraph)?.properties_at(old.start.offset + 1);
                        let at = body.delete(old);
                        body.insert(at, new, Some(look));
                        Some(Arc::new(object.with_text(&body)))
                    });
                    if let Some(changed) = changed {
                        drawing.content = DrawingContent::Other(changed);
                    }
                })
            }),
        };
        if is_done.is_some() {
            self.next.set((self.next.get().0, range.start + new.len()));
        }
        is_done.is_some()
    }

    /// Shows a mistake in the dialog, which is opened for the first one.
    fn show(self: &Rc<Self>) {
        let (Some(editor), Some(mistake)) = (self.editor.upgrade(), self.now.borrow().clone()) else { return };
        if let Some(session) = self.session() {
            match mistake.place {
                Place::Cell(cell) | Place::Note(cell) => {
                    editor.grid().select_drawings(&[]);
                    session.select(&[RangeRef::cell(cell)], cell);
                    editor.grid().show_range(RangeRef::cell(cell));
                }
                Place::Shape(id) => editor.grid().select_drawings(&[id]),
            }
        }
        if self.view.borrow().is_none() {
            self.open(&editor);
        }
        let view = self.view.borrow();
        let Some(view) = &*view else { return };
        let title = if mistake.is_repeated { "Repeated Word:" } else { "Not in Dictionary:" };
        view.title.set_text(Some(title));
        show_context(&view.context, &mistake);
        let suggestions = if mistake.is_repeated { Vec::new() } else { self.checker.suggestions(mistake.word(), None) };
        let usual = if mistake.is_repeated { "" } else { mistake.word() };
        view.word.set_text(Some(suggestions.first().map_or(usual, String::as_str)));
        set_items(&view.suggestions, &suggestions, (!suggestions.is_empty()).then_some(0));
    }

    fn open(self: &Rc<Self>, editor: &SpreadsheetEditor) {
        let form = Form::new();
        let (title, context) = (label(""), label(""));
        context.set_text_wrapping(TextWrapping::Wrap);
        context.set_width(420.0);
        context.set_min_height(36.0);
        form.add(title.clone());
        form.add(context.clone());
        let word = form.text("Change to", "");
        let empty: [&str; 0] = [];
        let suggestions = form.list(&empty, None, 130.0);
        let (weak, list) = (word.downgrade(), suggestions.downgrade());
        suggestions.selection_changed(move |_, _| {
            let Some((word, list)) = weak.upgrade().zip(list.upgrade()) else { return };
            if let Some(text) = chosen_text(&list) {
                word.set_text(Some(&text));
            }
        });
        let command = |name: &str, run: fn(&SpellCheck, &Mistake)| {
            let this = Rc::downgrade(self);
            let press = move || {
                let Some(this) = this.upgrade() else { return };
                let now = this.now.borrow().clone();
                if let Some(now) = now {
                    run(&this, &now);
                    this.go();
                }
            };
            button(name, press).into_ref()
        };
        form.line(vec![
            command("Ignore Once", |_, _| {}),
            command("Ignore All", |this, now| {
                this.checker.ignore_word(now.word());
                this.ignored.borrow_mut().insert(now.word().to_owned());
            }),
            command("Add to Dictionary", |this, now| {
                this.checker.add_to_dictionary(now.word());
                this.ignored.borrow_mut().insert(now.word().to_owned());
            }),
        ]);
        *self.view.borrow_mut() = Some(View { title, context, word: word.clone(), suggestions });
        let change = |changes_all: bool| {
            let this = Rc::clone(self);
            move |_: &SpreadsheetEditor| {
                let (now, new) = (this.now.borrow().clone(), this.view.borrow().as_ref().map(|view| text_of(&view.word)));
                let Some((now, new)) = now.zip(new) else { return false };
                if changes_all && !now.is_repeated {
                    this.replaced.borrow_mut().insert(now.word().to_owned(), new.clone());
                }
                if this.replace(&now, &new) {
                    this.go();
                }
                false
            }
        };
        let question = Question { cancel: "Close", ..Question::new("Spelling", form) };
        editor.ask(question.first(&word).answer("Change", change(false)).answer("Change All", change(true)));
    }

    fn finish(&self) {
        let Some(editor) = self.editor.upgrade() else { return };
        if self.view.take().is_some() {
            editor.close_dialog();
        }
        editor.tell("Spelling", "Spell check complete. You're good to go!");
    }
}

/// Shows a part of a text with the wrong word in it.
fn show_context(block: &TextBlock, mistake: &Mistake) {
    let (before, after) = (&mistake.text[..mistake.range.start], &mistake.text[mistake.range.end..]);
    let start = before.char_indices().rev().take(CONTEXT).last().map_or(before.len(), |(at, _)| at);
    let end = after.char_indices().nth(CONTEXT).map_or(after.len(), |(at, _)| at);
    let before = format!("{}{}", if start > 0 { "…" } else { "" }, &before[start..]);
    let after = format!("{}{}", &after[..end], if end < after.len() { "…" } else { "" });
    let Some(inlines) = block.inlines() else { return };
    inlines.clear();
    for (text, is_wrong) in [(before.as_str(), false), (mistake.word(), true), (after.as_str(), false)] {
        let run = Run::with_text(Some(text));
        if is_wrong {
            run.set_font_weight(FontWeight::Bold);
            run.set_foreground(Some(crate::util::brush(0xFFD1_3438)));
        }
        inlines.add(run);
    }
}

impl SpreadsheetEditor {
    /// Checks the texts of the selected cells, or of the worksheet from the active cell on.
    pub fn show_spelling(&self) -> bool {
        let Some(session) = self.session().filter(|_| !self.is_read_only()) else { return false };
        let Some(checker) = spell_checker() else {
            self.tell("Spelling", "There is no dictionary to check the spelling with.");
            return true;
        };
        self.grid().end_shape_text();
        let (selection, active, drawings) = (session.selection(), session.active_cell(), self.grid().selected_drawings());
        let is_part = selection.iter().map(RangeRef::cell_count).sum::<u64>() > 1;
        let places = session.read_sheet(|_, sheet| {
            if !drawings.is_empty() {
                return drawings.iter().copied().map(Place::Shape).collect();
            }
            let ranges = if is_part { selection } else { vec![RangeRef::ALL] };
            let mut cells = Vec::new();
            for range in &ranges {
                sheet.cells.for_each_text(*range, |cell, _, _, is_formula| {
                    if !is_formula {
                        cells.push((cell, false));
                    }
                });
            }
            let notes = sheet.comments.iter().filter(|(_, comment)| comment.thread.is_empty());
            cells.extend(
                notes.map(|(cell, _)| *cell).filter(|cell| ranges.iter().any(|range| range.contains(*cell))).map(|at| (at, true)),
            );
            cells.sort_unstable_by_key(|(cell, is_note)| (cell.row, cell.column, *is_note));
            cells.dedup();
            if !is_part {
                // The cells before the active one come last.
                let first = cells.partition_point(|(cell, _)| (cell.row, cell.column) < (active.row, active.column));
                cells.rotate_left(first);
            }
            let places = cells.into_iter().map(|(cell, is_note)| if is_note { Place::Note(cell) } else { Place::Cell(cell) });
            let mut places: Vec<Place> = places.collect();
            if !is_part {
                places.extend(sheet.drawings.iter().filter(|drawing| !drawing.is_hidden).map(|drawing| Place::Shape(drawing.id)));
            }
            places
        });
        let check = Rc::new(SpellCheck {
            editor: self.to_ref().downgrade(),
            checker,
            sheet: session.active_sheet(),
            places: places.unwrap_or_default(),
            next: Cell::new((0, 0)),
            right: RefCell::default(),
            ignored: RefCell::default(),
            replaced: RefCell::default(),
            now: RefCell::default(),
            view: RefCell::default(),
        });
        check.go();
        true
    }

    /// Counts what is in the worksheet and in the workbook.
    pub fn show_statistics(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let lines = session.read_workbook(|workbook| {
            let count = |sheets: &[SheetId]| {
                let sheets: Vec<_> = sheets.iter().filter_map(|sheet| workbook.sheet(*sheet)).collect();
                let (mut cells, mut formulas) = (0_u64, 0_u64);
                for sheet in &sheets {
                    sheet.cells.for_each_by_row(RangeRef::ALL, |_, view| {
                        cells += u64::from(!view.value.is_empty() || view.formula.is_some());
                        formulas += u64::from(view.formula.is_some());
                    });
                }
                let charts = sheets.iter().flat_map(|sheet| sheet.drawings.iter()).filter(|own| crate::charts::is_chart(own));
                let sum =
                    |of: fn(&ferroui_spreadsheet_core::Worksheet) -> usize| sheets.iter().map(|sheet| of(sheet) as u64).sum();
                vec![
                    ("Cells with data", cells),
                    ("Tables", sum(|sheet| sheet.tables.len())),
                    ("Pivot tables", sum(|sheet| sheet.pivots.len())),
                    ("Formulas", formulas),
                    ("Charts", charts.count() as u64),
                    ("Drawings", sum(|sheet| sheet.drawings.len())),
                    ("Notes and comments", sum(|sheet| sheet.comments.len())),
                ]
            };
            let all: Vec<SheetId> = workbook.sheets().map(|sheet| sheet.id).collect();
            let end = workbook.active().map(|sheet| sheet.last_cell().to_string()).unwrap_or_default();
            let hidden = workbook.sheets().filter(|sheet| sheet.visibility != Visibility::Visible).count();
            let mut of_workbook = vec![("Sheets", all.len() as u64), ("Hidden sheets", hidden as u64)];
            of_workbook.extend(count(&all));
            of_workbook.push(("Names", workbook.names.iter().filter(|name| !name.is_hidden).count() as u64));
            (end, count(&[workbook.active_sheet]), of_workbook)
        });
        let (end, of_sheet, of_workbook) = lines;
        let form = Form::new();
        let add = |name: &str, value: &str| form.row(name, label(value));
        form.heading("Current Sheet");
        add("End of sheet", &end);
        for (name, value) in of_sheet {
            add(name, &value.to_string());
        }
        form.heading("Workbook");
        for (name, value) in of_workbook {
            add(name, &value.to_string());
        }
        self.ask(Question { cancel: "Close", ..Question::new("Workbook Statistics", form) })
    }
}

#[cfg(test)]
mod tests {
    use super::repeated_words;

    #[test]
    fn words_in_a_row_are_found() {
        let found = |text: &str| repeated_words(text).into_iter().map(|range| text[range].to_owned()).collect::<Vec<_>>();
        assert_eq!(found("The the plum is is  is good"), ["the", "is", "is"]);
        assert!(found("so, so 12 12 a-a\na").is_empty());
        assert_eq!(repeated_words("él él").first(), Some(&(4..7)));
    }
}
