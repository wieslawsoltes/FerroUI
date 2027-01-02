//! What is marked over the pages: the selection, what was looked for, and text with comments.

use super::page::{Marks, Wave};
use super::WordCanvas;
use crate::session::WordSession;
use ferroui_word_layout::{Locator, Patch};
use ferroui_word_model::edit::{Editor, Search};
use ferroui_word_model::{Position, StoryId, TextRange};
use std::rc::Rc;
use std::sync::Arc;

const SELECTED: u32 = 0x5A2B_7CD3;
const FOUND: u32 = 0x66FF_D400;
const COMMENTED: u32 = 0x30E0_6C9F;
const MERGED: u32 = 0x4080_8080;
/// The comment with the caret in its text.
const COMMENTED_HERE: u32 = 0x60E0_6C9F;

/// The ranges of every story that has some.
type InStories = Vec<(StoryId, Vec<TextRange>)>;

/// What is found in the whole document once after an edit.
#[derive(Default)]
pub(super) struct Known {
    version: Option<(usize, u64)>,
    comments: Rc<Vec<(StoryId, u32, TextRange)>>,
    search: Option<Rc<Search>>,
    found: Rc<Vec<(StoryId, Arc<[TextRange]>)>>,
    /// The fields of a merge, when they are highlighted.
    merged: Option<Rc<InStories>>,
}

/// The ranges that can be on a page, of a list in the order of the text.
fn on_page(ranges: &[TextRange], blocks: Option<(usize, usize)>) -> &[TextRange] {
    let Some((first, last)) = blocks else {
        return ranges;
    };
    let from = ranges.partition_point(|range| (range.end.path.block as usize) < first);
    let to = ranges.partition_point(|range| (range.start.path.block as usize) < last);
    &ranges[from.min(to)..to]
}

/// The wrong words on a page.
fn wrong_words(
    session: &WordSession,
    editor: &Editor,
    locator: &Locator<'_>,
    page: usize,
    blocks: Option<(usize, usize)>,
) -> Vec<Wave> {
    let mut waves = Vec::new();
    for story in editor.document().shown_stories() {
        let blocks = match story {
            StoryId::BODY if blocks.is_none() => continue,
            StoryId::BODY => blocks,
            _ => None,
        };
        session.visit_mistakes(editor, story, blocks, &mut |range| {
            waves.extend(locator.text_lines(page, &range));
        });
    }
    waves
}

impl WordCanvas {
    /// Brings the marks of all shown pages up to date.
    pub(super) fn update_marks(&self) {
        let Some(session) = self.session() else {
            return;
        };
        self.find_marks(&session);
        let in_equation = self.equation_marks();
        let known = self.marks.borrow();
        let shows_comments = session.view_options().shows_comments;
        let checks_spelling = session.checks_spelling();
        for view in self.views.borrow().iter() {
            let page = view.page();
            let blocks = session.layout(|layout, _| layout.page_blocks(page));
            let marks = session.locate(|editor, locator| {
                let mut all = Vec::new();
                let mut add = |color: u32, patches: Vec<Patch>| {
                    if !patches.is_empty() {
                        all.push(Marks { color, patches });
                    }
                };
                let blocks_of = |story: StoryId| blocks.filter(|_| story == StoryId::BODY);
                if shows_comments {
                    let focus = &editor.selection().focus;
                    for (story, _, range) in known.comments.iter() {
                        if on_page(std::slice::from_ref(range), blocks_of(*story)).is_empty() {
                            continue;
                        }
                        let is_here = range.start <= *focus && *focus <= range.end;
                        let color = if is_here { COMMENTED_HERE } else { COMMENTED };
                        add(color, locator.selection(page, range));
                    }
                }
                for (story, ranges) in known.merged.iter().flat_map(|all| all.iter()) {
                    let ranges = on_page(ranges, blocks_of(*story));
                    let patches = ranges
                        .iter()
                        .flat_map(|range| locator.selection(page, range));
                    add(MERGED, patches.collect());
                }
                for (story, ranges) in known.found.iter() {
                    let ranges = on_page(ranges, blocks_of(*story));
                    let patches = ranges
                        .iter()
                        .flat_map(|range| locator.selection(page, range));
                    add(FOUND, patches.collect());
                }
                add(SELECTED, self.selected_patches(editor, locator, page));
                let here = in_equation.iter().filter(|(at, _)| *at == page);
                add(SELECTED, here.map(|(_, patch)| *patch).collect());
                let waves = match checks_spelling {
                    true => wrong_words(&session, editor, locator, page, blocks),
                    false => Vec::new(),
                };
                (all, waves)
            });
            view.set_marks(marks.0, marks.1);
        }
    }

    /// Looks for comments and matches again when the document or the search is another one.
    fn find_marks(&self, session: &Rc<WordSession>) {
        let version = (Rc::as_ptr(session) as usize, session.read(Editor::version));
        let search = session.search();
        let mut known = self.marks.borrow_mut();
        let is_same_search = match (&known.search, &search) {
            (Some(one), Some(two)) => Rc::ptr_eq(one, two),
            (None, None) => true,
            _ => false,
        };
        let is_same = known.version == Some(version);
        let highlights = session.highlights_merge_fields();
        if !(is_same && highlights == known.merged.is_some()) {
            known.merged = highlights.then(|| {
                session.read(|editor| {
                    let document = editor.document();
                    let stories = document.shown_stories().into_iter();
                    let ranges = stories.map(|story| (story, document.merge_ranges(story)));
                    Rc::new(ranges.filter(|(_, ranges)| !ranges.is_empty()).collect())
                })
            });
        }
        if is_same && is_same_search {
            return;
        }
        if !is_same {
            known.comments = session.read(|editor| {
                let document = editor.document();
                if document.comments.is_empty() {
                    return Rc::default();
                }
                let stories = document.shown_stories().into_iter();
                let commented = stories.flat_map(|story| {
                    let ranges = document.commented(story).into_iter();
                    ranges.map(move |(id, range)| (story, id, range))
                });
                Rc::new(commented.collect())
            });
        }
        let found = search.as_ref().map(|search| {
            session.ask(|editor| {
                let stories = editor.document().shown_stories().into_iter();
                let found =
                    stories.filter_map(|story| Some((story, editor.matches(search, story).ok()?)));
                found
                    .filter(|(_, ranges)| !ranges.is_empty())
                    .collect::<Vec<_>>()
            })
        });
        known.found = Rc::new(found.unwrap_or_default());
        known.search = search;
        known.version = Some(version);
    }

    fn selected_patches(&self, editor: &Editor, locator: &Locator<'_>, page: usize) -> Vec<Patch> {
        let selection = editor.selection();
        if selection.is_caret() {
            return Vec::new();
        }
        // A header is on many pages, and is edited on one of them.
        if selection.focus.story != StoryId::BODY
            && page != self.focus_page.get()
            && self.is_in_edge()
        {
            return Vec::new();
        }
        if let Some(cells) = selection.cell_range(editor.document()) {
            let table = editor
                .document()
                .story(cells.story)
                .and_then(|story| story.table(&cells.table));
            let selected = table.map(|table| cells.cells(table)).unwrap_or_default();
            let places = locator.cells(page, cells.story, &cells.table).into_iter();
            let inside = places.filter(|place| selected.contains(&(place.row, place.cell)));
            return inside.map(|place| place.place).collect();
        }
        // The frame of an object shows that it is selected.
        if editor
            .selected_object()
            .is_some_and(|at| locator.object(&at, page).is_some())
        {
            return Vec::new();
        }
        let ranges = selection.ranges(editor.document());
        ranges
            .iter()
            .flat_map(|range| covered(editor, locator, page, range))
            .collect()
    }
}

/// What a selected range covers on a page. Cells that are in it with all of their text are
/// covered whole.
fn covered(editor: &Editor, locator: &Locator<'_>, page: usize, range: &TextRange) -> Vec<Patch> {
    let mut patches = locator.selection(page, range);
    let story = range.start.story;
    let Some(content) = editor.document().story(story) else {
        return patches;
    };
    if range.start.path.is_beside(&range.end.path) && range.start.path.block == range.end.path.block
    {
        return patches;
    }
    let mut cells = Vec::new();
    for (table, _) in locator.tables(page, story) {
        // Tables in covered cells are covered with them.
        if !table.steps.is_empty() {
            continue;
        }
        let Some(known) = content.table(&table) else {
            continue;
        };
        for place in locator.cells(page, story, &table) {
            let last = known.rows[place.row].cells[place.cell]
                .blocks
                .len()
                .saturating_sub(1);
            let of = |block: usize| table.inside(place.row, place.cell, block);
            let (first, last) = (content.first_in(&of(0)), content.last_in(&of(last)));
            let (Some(first), Some(last)) = (first, last) else {
                continue;
            };
            let length = content
                .paragraph(&last)
                .map_or(0, |paragraph| paragraph.len());
            let start = Position::new(story, first, 0);
            let end = Position::new(story, last, length);
            if range.start <= start && end <= range.end {
                cells.push(place.place);
            }
        }
    }
    patches.retain(|patch| {
        let middle = patch.bounds().center();
        !cells.iter().any(|cell| cell.contains(middle))
    });
    patches.extend(cells);
    patches
}
