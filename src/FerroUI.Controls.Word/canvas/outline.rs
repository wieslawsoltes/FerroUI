//! Folded headings, and what the marks of an outline do.

use super::target::{Target, NEAR, NEAR_FINGER};
use super::WordCanvas;
use crate::session::{WordSession, WordView};
use ferroui_base::Point;
use ferroui_word_layout::{HeadingPlace, Outlining};
use ferroui_word_model::edit::Editor;
use ferroui_word_model::{Path, Position, StoryId};

/// A heading whose text can be hidden, and the page it is on.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Heading {
    pub page: usize,
    pub place: HeadingPlace,
}

/// A part of an outline that is dragged by its mark.
pub(super) struct SectionDrag {
    block: usize,
    start: Point,
    pub is_moving: bool,
    /// The block it is put before, and the line there in the control.
    pub to: Option<(usize, Point, f64)>,
}

/// The block of the body that a place is in.
fn block_of(at: &Position) -> Option<usize> {
    (at.story == StoryId::BODY).then_some(at.path.block as usize)
}

impl WordCanvas {
    /// Whether the document is shown as an outline.
    pub(super) fn is_outline(&self) -> bool {
        self.view() == WordView::Outline
    }

    /// Which blocks of the body are shown: no folded heading hides them, and no outline.
    fn shown_blocks(&self) -> Vec<bool> {
        let Some(session) = self.session() else {
            return Vec::new();
        };
        let count = session.read(|editor| editor.document().body().blocks.len());
        session.layout(|layout, _| (0..count).map(|block| layout.is_shown(block)).collect())
    }

    /// Does something for which it matters which blocks of the body are shown.
    fn edit_shown(&self, edit: impl FnOnce(&mut Editor, &dyn Fn(usize) -> bool) -> bool) -> bool {
        let shown = self.shown_blocks();
        let is_shown = |block: usize| shown.get(block).copied().unwrap_or(true);
        self.edit(|editor| edit(editor, &is_shown)).unwrap_or(false)
    }

    /// Moves the selected paragraphs, and a heading with the text that is hidden under it, over
    /// the one that is seen above or below.
    pub(crate) fn move_paragraphs(&self, down: bool) -> bool {
        self.edit_shown(|editor, is_shown| editor.move_shown_paragraphs(down, is_shown))
    }

    /// Gives the selected headings another level, and those that are hidden under them.
    pub(crate) fn change_outline(&self, deeper: bool) -> bool {
        self.edit_shown(|editor, is_shown| editor.change_shown_outline(deeper, is_shown))
    }

    /// The headings that are selected, or else the one that the caret is under.
    fn folding_headings(&self) -> Vec<usize> {
        let find = |editor: &mut Editor| {
            let range = editor.selection().range();
            let (Some(first), Some(mut last)) = (block_of(&range.start), block_of(&range.end))
            else {
                return Vec::new();
            };
            if range.end.offset == 0 && last > first {
                last -= 1;
            }
            let heading = editor.heading_above(first);
            let mut headings = Vec::from_iter(heading);
            let others = (first + 1..=last)
                .filter(|block| editor.heading_above(*block) == Some(*block))
                .collect::<Vec<_>>();
            headings.extend(others);
            headings
        };
        self.edit(find).unwrap_or_default()
    }

    pub(crate) fn can_fold(&self) -> bool {
        self.read(|editor| block_of(&editor.selection().focus).is_some()) == Some(true)
    }

    /// Hides or shows what is under the selected headings, or the one that the caret is under.
    pub fn fold(&self, is_folded: bool) -> bool {
        let headings = self.folding_headings();
        self.fold_headings(&headings, is_folded)
    }

    pub(super) fn fold_headings(&self, headings: &[usize], is_folded: bool) -> bool {
        self.edit(|editor| {
            let mut is_changed = false;
            for heading in headings {
                is_changed |= editor.fold(*heading, is_folded);
            }
            if is_changed && is_folded {
                leave_hidden(editor, &|editor, block| !editor.is_folded_away(block));
            }
            is_changed
        })
        .unwrap_or(false)
    }

    /// Hides or shows what is under every heading.
    pub fn fold_all(&self, is_folded: bool) -> bool {
        if !is_folded {
            self.set_outlining(|outline| outline.level = None);
        }
        self.edit(|editor| {
            let is_changed = editor.fold_all(is_folded);
            if is_changed && is_folded {
                leave_hidden(editor, &|editor, block| !editor.is_folded_away(block));
            }
            is_changed
        })
        .unwrap_or(false)
    }

    /// Shows the headings down to a level, and nothing else. All text is shown without one.
    pub fn show_level(&self, level: Option<u8>) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        match level {
            Some(_) => session.edit(Editor::forget_folds),
            None => session.edit(|editor| editor.fold_all(false)),
        };
        self.set_outlining(|outline| outline.level = level);
        let shown = self.shown_blocks();
        let is_shown = |_: &mut Editor, block: usize| shown.get(block).copied().unwrap_or(true);
        session.edit(|editor| leave_hidden(editor, &is_shown));
        true
    }

    /// Changes what the outline shows.
    pub fn set_outlining(&self, change: impl FnOnce(&mut Outlining)) {
        if let Some(session) = self.session() {
            let mut options = session.view_options();
            change(&mut options.outlining);
            session.set_view_options(options);
        }
    }

    /// Changes what the outline shows while it is the view.
    pub(crate) fn change_outlining(&self, change: impl FnOnce(&mut Outlining)) -> bool {
        let is_outline = self.is_outline();
        if is_outline {
            self.set_outlining(change);
        }
        is_outline
    }

    /// Unfolds the headings that hide the caret or what was found.
    pub(super) fn show_selection(&self, session: &WordSession) {
        let blocks = session.read(|editor| {
            let selection = editor.selection();
            let ends = [&selection.anchor, &selection.focus];
            ends.map(block_of)
        });
        let [Some(anchor), Some(focus)] = blocks else {
            return;
        };
        let is_hidden = session.layout(|layout, _| {
            let is_hidden = |block: usize| !layout.is_shown(block);
            is_hidden(focus) && is_hidden(anchor)
        });
        if is_hidden {
            session.edit(|editor| editor.unfold_around(focus));
        }
    }

    /// The nearest place that is seen to one that may be hidden under a folded heading.
    pub(super) fn shown_place(&self, at: Position, forward: bool) -> Position {
        let (Some(block), Some(session)) = (block_of(&at), self.session()) else {
            return at;
        };
        if session.layout(|layout, _| layout.is_shown(block)) {
            return at;
        }
        let shown = self.shown_blocks();
        let is_shown = |block: &usize| shown.get(*block) == Some(&true);
        let after = || (block..shown.len()).find(is_shown);
        let before = || (0..block).rev().find(is_shown);
        let (next, is_behind) = match forward {
            true => match after() {
                Some(after) => (Some(after), true),
                None => (before(), false),
            },
            false => match before() {
                Some(before) => (Some(before), false),
                None => (after(), true),
            },
        };
        let place = self.read(|editor| {
            let body = editor.document().body();
            let path = body.nearest(&Path::top(next?));
            let end = body.paragraph(&path)?.len();
            let offset = if is_behind { 0 } else { end };
            Some(Position::new(StoryId::BODY, path, offset))
        });
        place.flatten().unwrap_or(at)
    }

    // ----- Marks -----

    /// The headings with something under them on a page, and in an outline all its paragraphs.
    fn headings_on(&self, page: usize) -> Vec<HeadingPlace> {
        let Some(session) = self.session() else {
            return Vec::new();
        };
        let mut places = session.locate(|_, locator| locator.headings(page));
        if !self.is_outline() {
            places.retain(|place| place.has_text);
        }
        places
    }

    /// The middle of the mark of a heading in the control.
    pub(super) fn mark_of(&self, page: usize, place: &HeadingPlace) -> Point {
        let mark = place.mark();
        self.to_canvas(page, mark.matrix.transform(mark.rect.center()))
    }

    /// The mark of an outline, or the triangle beside a heading, at a point.
    pub(super) fn mark_at(&self, page: usize, at: Point) -> Option<HeadingPlace> {
        let reach = match self.is_touched.get() {
            true => NEAR_FINGER,
            false => NEAR.max(6.0 * self.zoom.get()),
        };
        let places = self.headings_on(page).into_iter();
        places
            .filter(|place| Point::distance(self.mark_of(page, place), at) <= reach)
            .min_by(|one, other| {
                let away = |place| Point::distance(self.mark_of(page, place), at);
                away(one).total_cmp(&away(other))
            })
    }

    /// The heading that the pointer is over or beside, whose triangle is shown.
    fn heading_near(&self, at: Point) -> Option<Heading> {
        if self.is_outline() || self.is_in_edge() {
            return None;
        }
        let page = self.page_at(at)?;
        let point = self.to_page(page, at);
        let mut places = self.headings_on(page).into_iter();
        let place = places.find(|place| {
            let (line, mark) = (place.line.bounds(), place.mark().bounds());
            line.union(mark).inflate(3.0).contains(point)
        })?;
        Some(Heading { page, place })
    }

    /// Finds the heading under the pointer.
    pub(super) fn update_heading(&self, at: Option<Point>) {
        let heading = at.and_then(|at| self.heading_near(at));
        if *self.heading.borrow() != heading {
            *self.heading.borrow_mut() = heading;
            self.overlay.invalidate_visual();
        }
    }

    /// The triangles that are shown: those of folded headings, and the one at the pointer.
    pub(super) fn fold_marks(&self) -> Vec<(Point, bool)> {
        if self.is_outline() {
            return Vec::new();
        }
        let here = self.heading.borrow().clone();
        let views = self.views.borrow();
        let mut marks = Vec::new();
        for view in views.iter() {
            let page = view.page();
            for place in self.headings_on(page) {
                let is_here = here.as_ref().is_some_and(|here| {
                    (here.page, here.place.block) == (page, place.block) && !place.is_folded
                });
                if is_here || place.is_folded {
                    marks.push((self.mark_of(page, &place), place.is_folded));
                }
            }
        }
        marks
    }

    /// A press on a mark. In an outline it selects what belongs to the paragraph and can move it.
    pub(super) fn press_mark(&self, place: &HeadingPlace, at: Point, clicks: i32) {
        if !self.is_outline() {
            self.fold_headings(&[place.block], !place.is_folded);
            return;
        }
        if clicks == 2 {
            if place.has_text {
                self.fold_headings(&[place.block], !place.is_folded);
            }
            return;
        }
        self.edit(|editor| {
            let blocks = editor.section_at(place.block);
            editor.select_blocks(blocks)
        });
        if !self.is_read_only() {
            self.start_drag(super::pointer::Drag::Section(SectionDrag {
                block: place.block,
                start: at,
                is_moving: false,
                to: None,
            }));
        }
    }

    pub(super) fn drag_section(&self, drag: &mut SectionDrag, at: Point) {
        drag.is_moving |= super::pointer::far(drag.start, at);
        if !drag.is_moving {
            return;
        }
        drag.to = None;
        let Some(page) = self.page_at(at) else {
            return;
        };
        let point = self.to_page(page, at);
        let places = self.headings_on(page);
        // Before the first paragraph whose middle is below the pointer.
        let below = places
            .iter()
            .find(|place| place.line.bounds().center().y > point.y);
        let Some(place) = below.or(places.last()) else {
            return;
        };
        let line = place.line.bounds();
        let (block, y) = match below {
            Some(place) => (place.block, line.y),
            None => {
                let count = self.read(|editor| editor.document().body().blocks.len());
                (count.unwrap_or(0), line.bottom())
            }
        };
        let from = self.to_canvas(page, Point::new(place.mark().bounds().x, y));
        let end = self.viewport.get().right() - 24.0;
        drag.to = Some((block, from, end.max(from.x + 24.0)));
    }

    pub(super) fn drop_section(&self, drag: &SectionDrag) {
        if let Some((to, ..)) = drag.to.filter(|_| drag.is_moving) {
            self.edit(|editor| editor.move_section(drag.block, to));
        }
    }

    /// The mark of a heading or a paragraph as what is under the pointer.
    pub(super) fn mark_target(&self, page: usize, at: Point) -> Option<Target> {
        if self.is_in_edge() {
            return None;
        }
        Some(Target::Mark(Box::new(self.mark_at(page, at)?)))
    }
}

/// Puts the caret at the end of the nearest block above that is shown, when it is hidden now.
fn leave_hidden(editor: &mut Editor, is_shown: &dyn Fn(&mut Editor, usize) -> bool) {
    let Some(block) = block_of(&editor.selection().focus) else {
        return;
    };
    if is_shown(editor, block) {
        return;
    }
    let count = editor.document().body().blocks.len();
    let mut near = (0..block).rev().chain(block + 1..count);
    let Some(next) = near.find(|next| is_shown(editor, *next)) else {
        return;
    };
    let body = editor.document().body();
    let path = body.nearest(&Path::top(next));
    let offset = body.paragraph(&path).map_or(0, |paragraph| paragraph.len());
    let offset = if next < block { offset } else { 0 };
    editor.set_caret(Position::new(StoryId::BODY, path, offset));
}
