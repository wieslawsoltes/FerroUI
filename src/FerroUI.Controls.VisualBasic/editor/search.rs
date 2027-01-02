//! Finding and replacing texts in the code.

use super::code::CodeWindow;
use super::files::{CodeFile, OpenProject};
use super::watches::is_checked;
use super::VisualBasicEditor;
use crate::desk::{DeskWindow, WindowOptions};
use crate::style::{button, label, stack};
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::{AnyValue, IntoRef, Point, Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{CheckBox, ComboBox, Control, Dock, DockPanel, RadioButton, TextBox};
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::{Rc, Weak};

/// Where a text is looked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SearchScope {
    Procedure,
    #[default]
    Module,
    Project,
    Selection,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Direction {
    #[default]
    All,
    Down,
    Up,
}

/// What is looked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct SearchOptions {
    pub text: String,
    pub new: String,
    pub scope: SearchScope,
    pub direction: Direction,
    pub whole_word: bool,
    pub match_case: bool,
    /// `?`, `*`, `#` and `[a-z]` stand for characters, as with `Like`.
    pub has_patterns: bool,
}

/// The dialog and what it was used for last.
#[derive(Default)]
pub(super) struct Search {
    options: RefCell<SearchOptions>,
    window: RefCell<Weak<DeskWindow>>,
    /// What is selected when the dialog is for the selected text.
    within: RefCell<Option<Range<usize>>>,
    changed: Cell<bool>,
}

impl Search {
    pub fn has_text(&self) -> bool {
        !self.options.borrow().text.is_empty()
    }
}

/// A part of a pattern.
enum Piece {
    Sign(char),
    Any,
    Digit,
    Several,
    /// Ranges of signs, or all others.
    Set(Vec<(char, char)>, bool),
}

fn pieces_of(pattern: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut signs = pattern.chars().peekable();
    while let Some(sign) = signs.next() {
        pieces.push(match sign {
            '?' => Piece::Any,
            '*' => Piece::Several,
            '#' => Piece::Digit,
            '[' => {
                let inner: String = signs.by_ref().take_while(|sign| *sign != ']').collect();
                let (inner, is_not) = inner.strip_prefix('!').map_or((&*inner, false), |rest| (rest, true));
                let list: Vec<char> = inner.chars().collect();
                let mut ranges = Vec::new();
                let mut at = 0;
                while at < list.len() {
                    if at + 2 < list.len() && list[at + 1] == '-' {
                        ranges.push((list[at], list[at + 2]));
                        at += 3;
                    } else {
                        ranges.push((list[at], list[at]));
                        at += 1;
                    }
                }
                Piece::Set(ranges, is_not)
            }
            other => Piece::Sign(other),
        });
    }
    pieces
}

fn same(one: char, other: char, match_case: bool) -> bool {
    one == other || !match_case && one.to_lowercase().eq(other.to_lowercase())
}

/// The length of the shortest text that fits the pattern at the begin of a line.
fn fit(pieces: &[Piece], line: &str, match_case: bool) -> Option<usize> {
    let Some((first, rest)) = pieces.split_first() else { return Some(0) };
    if let Piece::Several = first {
        let ends = line.char_indices().map(|(at, _)| at).chain(std::iter::once(line.len()));
        return ends.into_iter().find_map(|at| Some(at + fit(rest, &line[at..], match_case)?));
    }
    let sign = line.chars().next()?;
    let fits = match first {
        Piece::Sign(own) => same(*own, sign, match_case),
        Piece::Any => true,
        Piece::Digit => sign.is_ascii_digit(),
        Piece::Set(ranges, is_not) => ranges.iter().any(|(low, high)| (*low..=*high).contains(&sign)) != *is_not,
        Piece::Several => false,
    };
    if !fits {
        return None;
    }
    Some(sign.len_utf8() + fit(rest, &line[sign.len_utf8()..], match_case)?)
}

/// All places of a text, in bytes. A text does not go over the end of a line.
pub(super) fn places_of(options: &SearchOptions, text: &str) -> Vec<Range<usize>> {
    if options.text.is_empty() {
        return Vec::new();
    }
    let pieces = if options.has_patterns { pieces_of(&options.text) } else { options.text.chars().map(Piece::Sign).collect() };
    let is_word = |sign: Option<char>| sign.is_some_and(|sign| sign.is_alphanumeric() || sign == '_');
    let mut places = Vec::new();
    let mut start = 0;
    for line in text.split('\n') {
        let mut at = 0;
        while at <= line.len() {
            let found = fit(&pieces, &line[at..], options.match_case).filter(|length| {
                *length > 0
                    && (!options.whole_word
                        || !is_word(line[..at].chars().next_back()) && !is_word(line[at + length..].chars().next()))
            });
            match (found, line[at..].chars().next()) {
                (Some(length), _) => {
                    places.push(start + at..start + at + length);
                    at += length;
                }
                (None, Some(sign)) => at += sign.len_utf8(),
                (None, None) => break,
            }
        }
        start += line.len() + 1;
    }
    places
}

impl VisualBasicEditor {
    /// Opens the dialog, with what is selected as the text.
    pub(super) fn show_search(self: &Rc<Self>, is_replace: bool) {
        let Some(window) = self.code() else { return };
        let selected = window.editor.selected_text().unwrap_or_default();
        let has_lines = selected.contains('\n');
        let word = {
            let text = window.file.text();
            let place = text.expression_at(window.caret().1 as usize);
            text.text[place].rsplit('.').next().unwrap_or_default().to_owned()
        };
        {
            let mut options = self.search.options.borrow_mut();
            if has_lines {
                options.scope = SearchScope::Selection;
            } else {
                if options.scope == SearchScope::Selection {
                    options.scope = SearchScope::Module;
                }
                if !selected.is_empty() {
                    options.text = selected;
                } else if !word.is_empty() {
                    options.text = word;
                }
            }
        }
        let primary = window.editor.selection().primary();
        *self.search.within.borrow_mut() = has_lines.then(|| primary.start_offset()..primary.end_offset());
        if let Some(open) = self.search.window.borrow().upgrade() {
            open.close();
        }
        self.open_search(is_replace);
    }

    fn open_search(self: &Rc<Self>, is_replace: bool) {
        let options = self.search.options.borrow().clone();
        let input = |name: &str, value: &str, set: fn(&mut SearchOptions, String)| {
            let input = TextBox::new();
            input.set_text(Some(value));
            input.set_min_width(300.0);
            AutomationProperties::set_name(&input, Some(name));
            let (own, weak) = (self.own.clone(), input.downgrade());
            input.text_changed(move |_, _| {
                let (Some(this), Some(input)) = (own.upgrade(), weak.upgrade()) else { return };
                set(&mut this.search.options.borrow_mut(), input.text().map(|own| own.to_string()).unwrap_or_default());
                this.commands_changed();
            });
            input
        };
        let find = input("Find What", &options.text, |own, text| own.text = text);
        let new = input("Replace With", &options.new, |own, text| own.new = text);
        let check = |name: &str, is_set: bool, set: fn(&mut SearchOptions, bool)| -> Ref<Control> {
            let check = CheckBox::new();
            check.set_content(Some(Rc::new(name.to_owned())));
            check.set_is_checked(Some(is_set));
            let own = self.own.clone();
            check.is_checked_changed(move |sender, _| {
                if let Some(this) = own.upgrade() {
                    set(&mut this.search.options.borrow_mut(), is_checked(sender) == Some(true));
                }
            });
            check.into_ref()
        };
        let scope = |name: &str, scope: SearchScope| -> Ref<Control> {
            let choice = RadioButton::new();
            choice.set_content(Some(Rc::new(name.to_owned())));
            choice.set_group_name(Some("Search".to_owned()));
            choice.set_is_checked(Some(options.scope == scope));
            choice.set_is_enabled(scope != SearchScope::Selection || self.search.within.borrow().is_some());
            let own = self.own.clone();
            choice.is_checked_changed(move |sender, _| {
                if let Some(this) = own.upgrade().filter(|_| is_checked(sender) == Some(true)) {
                    this.search.options.borrow_mut().scope = scope;
                }
            });
            choice.into_ref()
        };
        let direction = ComboBox::new();
        for name in ["All", "Down", "Up"] {
            direction.items().add(Some(Rc::new(name.to_owned()) as Rc<dyn AnyValue>));
        }
        direction.set_selected_index(options.direction as i32);
        AutomationProperties::set_name(&direction, Some("Direction"));
        {
            let (own, weak) = (self.own.clone(), direction.downgrade());
            direction.selection_changed(move |_, _| {
                let (Some(this), Some(list)) = (own.upgrade(), weak.upgrade()) else { return };
                this.search.options.borrow_mut().direction = match list.selected_index() {
                    1 => Direction::Down,
                    2 => Direction::Up,
                    _ => Direction::All,
                };
            });
        }
        let on = |run: fn(&Rc<Self>)| {
            let own = self.own.clone();
            move || {
                if let Some(this) = own.upgrade() {
                    run(&this);
                }
            }
        };
        let next: fn(&Rc<Self>) = |this| {
            let is_up = this.search.options.borrow().direction == Direction::Up;
            this.find_next(is_up);
        };
        let side = stack(Orientation::Vertical, 6.0, vec![button("Find Next", on(next)).into_ref()]);
        side.set_margin(Thickness::new(12.0, 0.0, 0.0, 0.0));
        side.children().add(button("Cancel", {
            let own = self.own.clone();
            move || {
                let window = own.upgrade().and_then(|this| this.search.window.borrow().upgrade());
                if let Some(window) = window {
                    window.close();
                }
            }
        }));
        if is_replace {
            side.children().add(button("Replace", on(Self::replace_next)));
            side.children().add(button("Replace All", on(Self::replace_everywhere)));
        } else {
            side.children().add(button(
                "Replace…",
                on(|this| {
                    if let Some(window) = this.search.window.borrow().upgrade() {
                        window.close();
                    }
                    this.open_search(true);
                }),
            ));
        }
        for at in 0..side.children().count() {
            side.children().get(at).set_horizontal_alignment(HorizontalAlignment::Stretch);
        }
        let scopes = stack(
            Orientation::Vertical,
            0.0,
            vec![
                label("Search").into_ref(),
                scope("Current Procedure", SearchScope::Procedure),
                scope("Current Module", SearchScope::Module),
                scope("Current Project", SearchScope::Project),
                scope("Selected Text", SearchScope::Selection),
            ],
        );
        let checks = stack(
            Orientation::Vertical,
            0.0,
            vec![
                stack(Orientation::Horizontal, 8.0, vec![label("Direction:").into_ref(), direction.into_ref()]).into_ref(),
                check("Find Whole Word Only", options.whole_word, |own, is| own.whole_word = is),
                check("Match Case", options.match_case, |own, is| own.match_case = is),
                check("Use Pattern Matching", options.has_patterns, |own, is| own.has_patterns = is),
            ],
        );
        let mut rows: Vec<Ref<Control>> = vec![label("Find What:").into_ref(), (&find).into_ref()];
        if is_replace {
            rows.extend([label("Replace With:").into_ref() as Ref<Control>, new.into_ref()]);
        }
        rows.push(stack(Orientation::Horizontal, 24.0, vec![scopes.into_ref(), checks.into_ref()]).into_ref());
        let content = DockPanel::new();
        side.set_vertical_alignment(VerticalAlignment::Top);
        DockPanel::set_dock(&side, Dock::Right);
        content.children().add(side);
        content.children().add(stack(Orientation::Vertical, 6.0, rows));
        let bounds = self.desk.bounds();
        let options = WindowOptions {
            title: if is_replace { "Replace" } else { "Find" }.to_owned(),
            is_modal: false,
            position: Some(Point::new((bounds.width - 560.0).max(0.0) / 2.0, 90.0)),
            ..WindowOptions::default()
        };
        let window = self.desk.open(options.first(&find).accept(on(next)), &content);
        *self.search.window.borrow_mut() = Rc::downgrade(&window);
        find.select_all();
    }

    /// The files that are searched, each with the piece in units of the editor.
    fn searched(&self, window: &Rc<CodeWindow>, scope: SearchScope) -> Vec<(Rc<OpenProject>, Rc<CodeFile>, Range<usize>)> {
        let Some(project) = window.project.upgrade() else { return Vec::new() };
        let whole = |file: &Rc<CodeFile>| 0..file.document.text_length();
        let file = window.file.clone();
        let range = match scope {
            SearchScope::Procedure => window.procedure().and_then(|name| window.place_of(&name)),
            SearchScope::Selection => self.search.within.borrow().clone(),
            _ => None,
        };
        if scope != SearchScope::Project {
            let range = range.unwrap_or_else(|| whole(&file));
            return vec![(project, file, range)];
        }
        let names: Vec<String> = {
            let own = project.macros.project();
            own.as_ref().map(|own| own.modules.iter().map(|module| module.name.clone()).collect()).unwrap_or_default()
        };
        let files = names.iter().filter_map(|name| project.file(name));
        files.map(|file| (project.clone(), file.clone(), whole(&file))).collect()
    }

    /// Selects the next place of the text. Says whether there is one.
    fn select_next(self: &Rc<Self>, is_back: bool) -> bool {
        let Some(window) = self.code() else { return false };
        let options = self.search.options.borrow().clone();
        let searched = self.searched(&window, options.scope);
        let mut all: Vec<(usize, Range<usize>)> = Vec::new();
        for (at, (_, file, range)) in searched.iter().enumerate() {
            let text = file.text();
            let places = places_of(&options, &text.text).into_iter();
            let places = places.map(|own| text.offset_of(own.start)..text.offset_of(own.end));
            all.extend(places.filter(|own| own.start >= range.start && own.end <= range.end).map(|own| (at, own)));
        }
        let here = searched.iter().position(|(_, file, _)| Rc::ptr_eq(file, &window.file)).unwrap_or(0);
        let selection = window.editor.selection().primary();
        let found = if is_back {
            let before = |(at, own): &&(usize, Range<usize>)| (*at, own.start) < (here, selection.start_offset());
            all.iter().rev().find(before).or_else(|| all.last())
        } else {
            let behind = |(at, own): &&(usize, Range<usize>)| (*at, own.start) >= (here, selection.end_offset());
            all.iter().find(behind).or_else(|| all.first())
        };
        let Some((at, place)) = found else { return false };
        let (project, file, _) = &searched[*at];
        if let Some(window) = self.open_code(project, &file.name()) {
            window.select(place.clone());
        }
        true
    }

    /// Goes to the next place of the text, or to the one before.
    pub(super) fn find_next(self: &Rc<Self>, is_back: bool) {
        if !self.search.has_text() {
            return self.show_search(false);
        }
        if !self.select_next(is_back) {
            self.tell("The specified region has been searched. The search item was not found.");
        }
    }

    /// Replaces the selected place and goes to the next one.
    fn replace_next(self: &Rc<Self>) {
        let Some(window) = self.code().filter(|own| !own.editor.is_read_only()) else { return };
        let options = self.search.options.borrow().clone();
        let selected = window.editor.selected_text().unwrap_or_default();
        let is_place = places_of(&options, &selected) == std::iter::once(0..selected.len()).collect::<Vec<_>>();
        if is_place {
            window.insert(&options.new);
            self.search.changed.set(true);
        }
        self.find_next(false);
    }

    fn replace_everywhere(self: &Rc<Self>) {
        let Some(window) = self.code().filter(|own| !own.editor.is_read_only()) else { return };
        let options = self.search.options.borrow().clone();
        let mut count = 0;
        for (_, file, range) in self.searched(&window, options.scope) {
            let text = file.text();
            let places: Vec<Range<usize>> = places_of(&options, &text.text)
                .into_iter()
                .map(|own| text.offset_of(own.start)..text.offset_of(own.end))
                .filter(|own| own.start >= range.start && own.end <= range.end)
                .collect();
            if places.is_empty() {
                continue;
            }
            count += places.len();
            // One step to undo for each module.
            let update = file.document.begin_update();
            for place in places.iter().rev() {
                _ = file.document.replace(place.start, place.len(), &options.new);
            }
            drop(update);
        }
        self.tell(&match count {
            0 => "The specified region has been searched. The search item was not found.".to_owned(),
            1 => "The specified region has been searched. 1 replacement was made.".to_owned(),
            _ => format!("The specified region has been searched. {count} replacements were made."),
        });
    }

    /// Shows where the name at the caret is declared.
    pub(super) fn show_definition(self: &Rc<Self>) {
        use ferroui_visualbasic_compiler::Definition;
        let Some(window) = self.code() else { return };
        let (Some(project), Some(index)) = (window.project.upgrade(), window.file.index()) else { return };
        let compilation = project.compilation();
        match compilation.definition(index, &window.file.text().text, window.caret().1) {
            Some(Definition::Source { module, span }) => {
                let name = project.macros.project().as_ref().and_then(|own| own.modules.get(module)).map(|own| own.name.clone());
                self.keep_place();
                if let Some(window) = name.and_then(|name| self.open_code(&project, &name)) {
                    window.show_span(span);
                    window.focus();
                }
            }
            Some(Definition::Library { library, group, member }) => {
                self.show_browser(Some((library, group.to_string(), member.map(|own| own.to_string()))));
            }
            None => self.tell("Identifier under cursor is not recognized."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_and_patterns_are_found() {
        let of = |text: &str| SearchOptions { text: text.to_owned(), ..SearchOptions::default() };
        assert_eq!(places_of(&of("ab"), "abab\nAB"), [0..2, 2..4, 5..7]);
        assert_eq!(places_of(&SearchOptions { match_case: true, ..of("ab") }, "ab AB"), vec![0..2]);
        assert_eq!(places_of(&SearchOptions { whole_word: true, ..of("i") }, "i = ii + i"), [0..1, 9..10]);
        let pattern = |text: &str| SearchOptions { has_patterns: true, ..of(text) };
        assert_eq!(places_of(&pattern("x#"), "x1 xa x2"), [0..2, 6..8]);
        assert_eq!(places_of(&pattern("a*c"), "abc\nab"), vec![0..3]);
        assert_eq!(places_of(&pattern("[!a-c]z"), "az dz"), vec![3..5]);
        assert_eq!(places_of(&of("ż"), "aż"), vec![1..3]);
    }
}
