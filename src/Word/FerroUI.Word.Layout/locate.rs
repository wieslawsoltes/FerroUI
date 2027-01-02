//! Between places in the document and places on the pages: the caret, the selection, clicks and
//! the way of the caret over the lines.

use crate::flow::{Content, Fragment, FragmentKind, ParagraphBox};
use crate::lines::LineBox;
use crate::node::{Node, ParagraphNode};
use crate::objects::{self, FloatBox, FloatContent, Inline};
use crate::page::{Layout, Part, StoryNodes};
use crate::paint::PagePainter;
use crate::shape::Shape;
use crate::table::TableBox;
use crate::units::emu;
use ferroui_document_text::ItemKind;
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_openxml::ink::{Ink, EMU_PER_INK_UNIT};
use ferroui_openxml_math::MathLayout;
use ferroui_rendering_contracts::media::text_formatting::unicode::{
    SentenceBreakEnumerator, WordBreakEnumerator,
};
use ferroui_word_model::*;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

/// A rectangle of the text at its place on a page. In turned text the matrix turns it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    pub rect: Rect,
    /// To the coordinates of the page.
    pub matrix: Matrix,
}

impl Patch {
    /// The rectangle around it on the page.
    pub fn bounds(&self) -> Rect {
        self.rect.transform_to_aabb(self.matrix)
    }

    pub fn contains(&self, point: Point) -> bool {
        self.matrix
            .try_invert()
            .is_some_and(|inverse| self.rect.contains(inverse.transform(point)))
    }

    /// The quarter turns of the text, clockwise: 1 for lines from top to bottom, 3 for lines from
    /// bottom to top.
    pub fn turns(&self) -> i32 {
        let (across, down) = (self.matrix.m11, self.matrix.m12);
        match down {
            _ if across.abs() >= down.abs() => 0,
            _ if down > 0.0 => 1,
            _ => 3,
        }
    }

    fn moved(mut self, matrix: Matrix) -> Self {
        self.matrix *= matrix;
        self
    }
}

/// Where a caret stands. Its left edge is the place between the characters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret {
    pub page: usize,
    pub place: Patch,
    /// The paragraph runs from right to left.
    pub right_to_left: bool,
}

impl Caret {
    /// Where the caret is along its line, as [`Locator::beside_line`] wants it: from the left side
    /// of the page, or from its top for turned text.
    pub fn along(&self) -> f64 {
        let bounds = self.place.bounds();
        if self.place.turns() == 0 {
            bounds.x
        } else {
            bounds.y
        }
    }
}

/// An object on a page.
#[derive(Clone, Debug)]
pub struct ObjectPlace {
    pub page: usize,
    /// In front of the character that stands for the object.
    pub position: Position,
    pub object: Arc<Object>,
    pub place: Patch,
    /// The object does not stand in a line.
    pub floating: bool,
}

/// What is at a point of a page.
#[derive(Clone, Debug)]
pub struct TextHit {
    /// The nearest place for the caret.
    pub position: Position,
    /// The caret belongs to the character in front of it: it is at the end of a line that goes on.
    pub trailing: bool,
    /// In front of the character or the object that the point is on.
    pub character: Option<Position>,
    /// The object at the point. A point on the text of a shape has the shape and a position in
    /// its text.
    pub object: Option<ObjectPlace>,
    /// The place in the equation at the point.
    pub equation: Option<EquationHit>,
}

/// A place in an equation.
#[derive(Clone, Debug, PartialEq)]
pub struct EquationHit {
    /// In front of the character that stands for the equation.
    pub position: Position,
    pub at: ferroui_openxml_math::Position,
}

/// An equation on the pages.
#[derive(Clone)]
pub struct EquationPlace {
    /// In front of the character that stands for the equation.
    pub position: Position,
    /// The pieces of it that a line can be broken between.
    pub parts: Vec<EquationPart>,
}

#[derive(Clone)]
pub struct EquationPart {
    pub page: usize,
    pub layout: Rc<MathLayout>,
    /// Takes places of the layout to those of the page.
    pub matrix: Matrix,
}

impl EquationPlace {
    /// Where the caret stands for a place in the equation.
    pub fn caret(&self, at: &ferroui_openxml_math::Position) -> Option<Caret> {
        self.parts.iter().find_map(|part| {
            let caret = part.layout.caret(at)?;
            let rect = Rect::new(caret.x, caret.top, 0.0, caret.bottom - caret.top);
            Some(Caret {
                page: part.page,
                place: Patch {
                    rect,
                    matrix: part.matrix,
                },
                right_to_left: false,
            })
        })
    }

    /// The areas of a selection in it.
    pub fn selection(&self, selection: &ferroui_openxml_math::Selection) -> Vec<(usize, Patch)> {
        let of_part = |part: &EquationPart| {
            let (page, matrix) = (part.page, part.matrix);
            let areas = part.layout.selection(selection);
            areas
                .into_iter()
                .map(move |rect| (page, Patch { rect, matrix }))
                .collect::<Vec<_>>()
        };
        self.parts.iter().flat_map(of_part).collect()
    }

    /// The place in the equation nearest to a point of a page.
    pub fn hit(&self, page: usize, point: Point) -> Option<ferroui_openxml_math::Position> {
        let inward = |part: &EquationPart| {
            let inverse = part.matrix.try_invert()?;
            Some(inverse.transform(point))
        };
        let distance = |part: &&EquationPart| {
            let Some(point) = inward(part) else {
                return f64::MAX;
            };
            let area = part.layout.bounds();
            away(point.x, area.left(), area.right())
                + away(point.y, area.top(), area.bottom()) * 4.0
        };
        let part = self
            .parts
            .iter()
            .filter(|part| part.page == page)
            .min_by(|one, other| distance(one).total_cmp(&distance(other)))?;
        Some(part.layout.hit(inward(part)?))
    }

    /// The place above or below another one in the equation, or nothing when that is outside.
    pub fn beside(
        &self,
        at: &ferroui_openxml_math::Position,
        x: f64,
        up: bool,
    ) -> Option<ferroui_openxml_math::Position> {
        let part = self
            .parts
            .iter()
            .find(|part| part.layout.caret(at).is_some())?;
        if up {
            part.layout.above(at, x)
        } else {
            part.layout.below(at, x)
        }
    }

    /// The areas of the whole equation.
    pub fn areas(&self) -> Vec<(usize, Patch)> {
        let area = |part: &EquationPart| {
            let rect = part.layout.bounds();
            let matrix = part.matrix;
            (part.page, Patch { rect, matrix })
        };
        self.parts.iter().map(area).collect()
    }
}

/// Which parts of the pages a click can reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// The text with its notes.
    Body,
    /// The headers and the footers.
    Edges,
    All,
}

/// An edge of a table that can be moved with the mouse.
#[derive(Clone, Debug, PartialEq)]
pub struct TableEdge {
    pub story: StoryId,
    pub table: Path,
    /// The line of the grid, from 0; for the bottom of a row its index.
    pub index: usize,
    pub is_row: bool,
    /// The place of the edge, and the table around it.
    pub at: f64,
    pub bounds: Rect,
    /// The row and the cell in front of the edge.
    pub row: usize,
    pub cell: usize,
}

/// The place of a row, for the handles of the table and the selection of cells.
#[derive(Clone, Debug)]
pub struct CellPlace {
    pub row: usize,
    pub cell: usize,
    pub place: Patch,
}

/// What the indices of blocks in a content count from.
#[derive(Clone, Debug)]
pub(crate) enum Base {
    Story(isize),
    Cell(Path, usize, usize),
}

impl Base {
    pub fn path(&self, block: usize) -> Path {
        match self {
            Self::Story(moved) => Path::top(block.saturating_add_signed(*moved)),
            Self::Cell(table, row, cell) => table.inside(*row, *cell, block),
        }
    }
}

/// A content at its place on a page.
#[derive(Clone)]
pub(crate) struct Spot {
    pub story: StoryId,
    pub base: Base,
    pub content: Rc<Content>,
    pub matrix: Matrix,
}

impl Spot {
    /// The content of a cell of a table in this one.
    pub fn cell(&self, block: usize, table: &TableBox, index: usize) -> Self {
        let cell = &table.cells[index];
        let at = (
            table.left + cell.left + cell.inner_left,
            table.top + cell.top + cell.inner_top,
        );
        let turn = match cell.turns {
            0 => Matrix::create_translation(at.0, at.1),
            1 => Matrix::new(0.0, 1.0, -1.0, 0.0, at.0, at.1),
            _ => Matrix::new(0.0, -1.0, 1.0, 0.0, at.0, at.1),
        };
        Self {
            story: self.story,
            base: Base::Cell(self.base.path(block), cell.row, cell.cell),
            content: cell.content.clone(),
            matrix: turn * self.matrix,
        }
    }

    /// The content of a frame or a table with text around it.
    pub fn float(&self, float: &FloatBox, content: &Rc<Content>) -> Self {
        Self {
            content: content.clone(),
            matrix: float.matrix() * self.matrix,
            ..self.clone()
        }
    }

    /// The place of a drawing beside the text, which stands upright in turned text too.
    pub fn beside(&self, float: &FloatBox) -> (Self, Rect) {
        let mut spot = self.clone();
        if float.turn.is_none() {
            let rect = Rect::new(float.left, float.top, float.width, float.height);
            return (spot, rect);
        }
        spot.matrix = float.matrix() * self.matrix;
        (spot, Rect::new(0.0, 0.0, float.width, float.height))
    }

    fn inward(&self, point: Point) -> Point {
        self.matrix
            .try_invert()
            .map_or(point, |inverse| inverse.transform(point))
    }
}

/// A place in a content and everything around it, from the outside to the inside.
struct Trace {
    /// Each content with the index of the fragment in it, and of the cell when it is a table.
    levels: Vec<(Spot, usize, usize)>,
    line: usize,
    shape: Rc<Shape>,
    /// The offset in the shown text.
    shown: usize,
    /// The content is a part of the page with this index.
    part: Option<usize>,
}

impl Trace {
    fn inner(&self) -> (&Spot, &ParagraphBox) {
        let (spot, fragment, _) = &self.levels[self.levels.len() - 1];
        match &spot.content.blocks[*fragment].kind {
            FragmentKind::Paragraph(paragraph) => (spot, paragraph),
            FragmentKind::Table(_) => unreachable!("a trace ends in a paragraph"),
        }
    }
}

/// A line found for the caret.
struct Found {
    spot: Spot,
    fragment: usize,
    line: usize,
}

/// A drawing with strokes of a pen, and a place in its frame in thousandths of a centimeter.
pub type InkTouch = (Position, (f64, f64));

/// How far from a stroke a click can be, in thousandths of a centimeter.
const NEAR_INK: f64 = 100.0;

/// Where a point is from the corner of a rectangle, in thousandths of a centimeter.
fn to_ink(point: Point, rect: Rect) -> (f64, f64) {
    let unit = emu(EMU_PER_INK_UNIT);
    ((point.x - rect.x) / unit, (point.y - rect.y) / unit)
}

/// Finds places on the pages of a [`Layout`]. Pages that are not made yet are not searched.
#[derive(Clone, Copy)]
pub struct Locator<'a> {
    pub(crate) layout: &'a Layout,
    painter: &'a PagePainter,
}

fn away(at: f64, from: f64, to: f64) -> f64 {
    (from - at).max(at - to).max(0.0)
}

/// From the top of the first line to the bottom of the last one.
fn extent(fragment: &Fragment) -> (f64, f64) {
    match &fragment.kind {
        FragmentKind::Paragraph(paragraph) => {
            let lines = paragraph.boxes();
            let (Some(first), Some(last)) = (lines.first(), lines.last()) else {
                return (paragraph.top, paragraph.bottom);
            };
            (
                paragraph.origin + first.top,
                paragraph.origin + last.bottom(),
            )
        }
        FragmentKind::Table(table) => (table.top, table.top + table.height),
    }
}

impl Layout {
    /// The places on the pages. The painter knows where the text of shapes is.
    pub fn locator<'a>(&'a self, painter: &'a PagePainter) -> Locator<'a> {
        Locator {
            layout: self,
            painter,
        }
    }
}

impl Locator<'_> {
    pub(crate) fn spot(&self, page: usize, part: &Part) -> Spot {
        let moved = match part.kind {
            StoryKind::Body => self.layout.pages[page].moved,
            _ => 0,
        };
        Spot {
            story: part.story,
            base: Base::Story(moved),
            content: part.content.clone(),
            matrix: part.matrix(),
        }
    }

    pub(crate) fn shape(&self, page: usize, node: &Rc<ParagraphNode>) -> Rc<Shape> {
        let live = &self.layout.pages[page].page.live;
        node.shape(&self.layout.context, live)
    }

    /// The text boxes of a drawing at its place.
    pub(crate) fn boxes(
        &self,
        page: usize,
        object: &Arc<Object>,
        size: (f64, f64),
        matrix: Matrix,
    ) -> Vec<(Spot, Patch)> {
        let Object::Drawing(drawing) = &**object else {
            return Vec::new();
        };
        if drawing.stories.is_empty() {
            return Vec::new();
        }
        let context = &self.layout.context;
        let boxes = self.layout.boxes(page, self.painter, object, size);
        let place = |text: &crate::paint::BoxAt| {
            let content = context.story(text.story, None).content(context, text.width);
            let spot = Spot {
                story: text.story,
                base: Base::Story(0),
                content,
                matrix: text.matrix * matrix,
            };
            let patch = Patch {
                rect: text.area,
                matrix: text.shape * matrix,
            };
            (spot, patch)
        };
        boxes.iter().map(place).collect()
    }

    /// The drawings in the lines of a paragraph with their places in the content.
    pub(crate) fn inline_drawings(
        &self,
        page: usize,
        paragraph: &ParagraphBox,
        visit: &mut dyn FnMut(usize, &Arc<Object>, Rect),
    ) {
        if !paragraph
            .node
            .paragraph()
            .runs
            .iter()
            .any(|run| matches!(run.content.object().map(|object| &**object), Some(Object::Drawing(drawing)) if drawing.anchor.is_none()))
        {
            return;
        }
        let shape = self.shape(page, &paragraph.node);
        for line in paragraph.boxes() {
            for run in shape.text.visual_runs(&line.line) {
                let ItemKind::Object(size) = run.kind else {
                    continue;
                };
                let object = shape
                    .runs
                    .get(run.run)
                    .and_then(|run| run.object.as_ref())
                    .map(|(object, _)| object);
                let Some(object) = object else { continue };
                let corner = (
                    paragraph.left + line.left,
                    paragraph.origin + line.top + line.baseline,
                );
                if let Some(rect) =
                    objects::inline_rect(&self.layout.context, object, size, run.x, corner)
                {
                    visit(shape.offset(run.start), object, rect);
                }
            }
        }
    }

    /// The pages that can show a story, those near to a page first.
    fn pages_of(&self, position: &Position, near: usize) -> Vec<usize> {
        let pages = &self.layout.pages;
        if position.story == StoryId::BODY {
            let block = position.path.block as usize;
            let first = pages.partition_point(|at| {
                at.page
                    .next
                    .as_ref()
                    .is_some_and(|next| next.token.block.saturating_add_signed(at.moved) < block)
            });
            let start = |index: usize| {
                let at = &pages[index];
                at.page.start.token.block.saturating_add_signed(at.moved)
            };
            return (first..pages.len())
                .take_while(|index| *index == first || start(*index) <= block)
                .collect();
        }
        let has = |index: &usize| {
            pages.get(*index).is_some_and(|at| {
                at.page
                    .parts
                    .iter()
                    .any(|part| part.story == position.story)
                    || at.page.stories.contains(&position.story)
            })
        };
        let mut found: Vec<usize> = (0..pages.len()).filter(has).collect();
        if found.is_empty() {
            // Perhaps a shape in the text of a shape.
            found = (0..pages.len())
                .filter(|index| !pages[*index].page.stories.is_empty())
                .collect();
        }
        found.sort_by_key(|index| index.abs_diff(near));
        found
    }

    /// Searches a position on a page.
    fn trace(&self, page: usize, position: &Position, trailing: bool) -> Option<Trace> {
        let parts = &self.layout.pages.get(page)?.page.parts;
        for (index, part) in parts.iter().enumerate() {
            let spot = self.spot(page, part);
            let mut levels = Vec::new();
            if let Some(mut trace) = self.search(page, &spot, position, trailing, &mut levels) {
                trace.part = Some(index);
                return Some(trace);
            }
        }
        None
    }

    fn search(
        &self,
        page: usize,
        spot: &Spot,
        position: &Position,
        trailing: bool,
        levels: &mut Vec<(Spot, usize, usize)>,
    ) -> Option<Trace> {
        let is_story = spot.story == position.story;
        for (index, fragment) in spot.content.blocks.iter().enumerate() {
            match &fragment.kind {
                FragmentKind::Paragraph(paragraph) => {
                    if is_story && spot.base.path(fragment.block) == position.path {
                        let shape = self.shape(page, &paragraph.node);
                        let shown = shape.shown(position.offset as usize);
                        if let Some(line) = line_of(paragraph, shown, trailing) {
                            // An outline can show the first line only.
                            let shown = shown.min(paragraph.lines.lines[line].line.range().end);
                            levels.push((spot.clone(), index, 0));
                            return Some(Trace {
                                levels: std::mem::take(levels),
                                line,
                                shape,
                                shown,
                                part: None,
                            });
                        }
                    }
                    if !is_story {
                        let mut found = None;
                        self.inline_drawings(page, paragraph, &mut |_, object, rect| {
                            if found.is_none() {
                                found =
                                    self.search_boxes(page, spot, object, rect, position, trailing);
                            }
                        });
                        if found.is_some() {
                            return found;
                        }
                    }
                }
                FragmentKind::Table(table) => {
                    let path = spot.base.path(fragment.block);
                    let step = is_story.then(|| {
                        let depth = path.steps.len();
                        position
                            .path
                            .is_in(&path)
                            .then(|| position.path.steps.get(depth))
                            .flatten()
                    });
                    if step == Some(None) {
                        continue;
                    }
                    for (cell_index, cell) in table.cells.iter().enumerate() {
                        let fits = step.flatten().is_none_or(|step| {
                            (step.row as usize, step.cell as usize) == (cell.row, cell.cell)
                        });
                        if !fits {
                            continue;
                        }
                        levels.push((spot.clone(), index, cell_index));
                        let inner = spot.cell(fragment.block, table, cell_index);
                        let found = self.search(page, &inner, position, trailing, levels);
                        if found.is_some() {
                            return found;
                        }
                        levels.pop();
                    }
                }
            }
        }
        for float in &spot.content.floats {
            let found = match &float.content {
                FloatContent::Blocks(content) => {
                    let inner = spot.float(float, content);
                    self.search(page, &inner, position, trailing, &mut Vec::new())
                }
                FloatContent::Drawing(object) => {
                    let (spot, rect) = spot.beside(float);
                    (!is_story)
                        .then(|| self.search_boxes(page, &spot, object, rect, position, trailing))
                        .flatten()
                }
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }

    fn search_boxes(
        &self,
        page: usize,
        spot: &Spot,
        object: &Arc<Object>,
        rect: Rect,
        position: &Position,
        trailing: bool,
    ) -> Option<Trace> {
        let matrix = Matrix::create_translation(rect.x, rect.y) * spot.matrix;
        self.boxes(page, object, (rect.width, rect.height), matrix)
            .iter()
            .find_map(|(text, _)| self.search(page, text, position, trailing, &mut Vec::new()))
    }

    fn find(&self, position: &Position, trailing: bool, near: usize) -> Option<(usize, Trace)> {
        self.pages_of(position, near)
            .into_iter()
            .find_map(|page| Some((page, self.trace(page, position, trailing)?)))
    }

    /// Whether a page shows a position.
    pub(crate) fn has(&self, page: usize, position: &Position) -> bool {
        self.trace(page, position, false).is_some()
    }

    /// The page a position is on. Stories that are on several pages are searched from `near` on.
    pub fn page_of(&self, position: &Position, near: usize) -> Option<usize> {
        self.find(position, false, near).map(|(page, _)| page)
    }

    /// Where the caret stands. With `trailing` it is at the end of a line that goes on.
    pub fn caret(&self, position: &Position, trailing: bool, near: usize) -> Option<Caret> {
        let (page, trace) = self.find(position, trailing, near)?;
        let (spot, paragraph) = trace.inner();
        let line = &paragraph.lines.lines[trace.line];
        let text = &trace.shape.text;
        let x = text.position(&line.line, trace.shown, trailing);
        // As high as the character in front of it, and at the start of a line as the one behind.
        let range = line.line.range();
        let is_shown = |at: &usize| !text.is_hidden(*at);
        let before = (range.start..trace.shown).rev().find(is_shown);
        let after = || (trace.shown..range.end).find(is_shown);
        let run = before.or_else(after).and_then(|at| {
            text.visual_runs(&line.line)
                .find(|run| run.start <= at && at < run.end)
        });
        let baseline = line.baseline;
        let (top, bottom) = match &run {
            Some(run) => match run.object() {
                Some(object) => (baseline - object.ascent, baseline + object.descent),
                None => {
                    let baseline = baseline - f64::from(run.style.style().rise);
                    (
                        baseline - run.face.ascent * run.size,
                        baseline + run.face.descent * run.size,
                    )
                }
            },
            None => {
                let size = trace.shape.mark.size;
                let (ascent, descent, _) = self.layout.context.text.line_metrics(
                    &trace.shape.mark.style,
                    ferroui_document_text::FontSlot::Ascii,
                );
                let high = (ascent + descent).max(size * 0.5);
                (baseline - ascent, baseline - ascent + high)
            }
        };
        let (top, bottom) = (
            top.max(0.0),
            bottom.min(line.height.max(1.0)).max(top + 2.0),
        );
        let rect = Rect::new(
            paragraph.left + line.left + x,
            paragraph.origin + line.top + top,
            0.0,
            bottom - top,
        );
        Some(Caret {
            page,
            place: Patch {
                rect,
                matrix: spot.matrix,
            },
            right_to_left: text.is_right_to_left(),
        })
    }

    /// The column of the paragraph of a position: its left and right edge, and as much of its
    /// height as is on the page.
    pub fn column(&self, position: &Position, near: usize) -> Option<(usize, Patch)> {
        let (page, trace) = self.find(position, false, near)?;
        let (spot, paragraph) = trace.inner();
        let rect = Rect::new(
            paragraph.left,
            paragraph.top,
            paragraph.lines.width(),
            paragraph.bottom - paragraph.top,
        );
        let matrix = spot.matrix;
        Some((page, Patch { rect, matrix }))
    }

    /// The paragraph of a story that an object at a point of a page belongs to best: the one
    /// beside its top. Returns its start and what offsets from its column and its top count from.
    pub fn anchor_near(
        &self,
        page: usize,
        story: StoryId,
        point: (f64, f64),
    ) -> Option<(Position, Point)> {
        let parts = &self.layout.pages.get(page)?.page.parts;
        let mut best: Option<((f64, f64), Position, Point)> = None;
        for part in parts.iter().filter(|part| part.story == story) {
            let spot = self.spot(page, part);
            let at = spot.inward(Point::new(point.0, point.1));
            for fragment in &spot.content.blocks {
                let FragmentKind::Paragraph(paragraph) = &fragment.kind else {
                    continue;
                };
                if !paragraph.starts() {
                    continue;
                }
                let (left, top) = (paragraph.left, paragraph.origin);
                let beside = away(at.x, left, left + paragraph.lines.width());
                // One below the point is taken only when there is none above it.
                let down = if top <= at.y {
                    at.y - top
                } else {
                    1e6 + top - at.y
                };
                let score = (beside, down);
                let is_better = best.as_ref().is_none_or(|(known, ..)| {
                    (score.0.total_cmp(&known.0))
                        .then(score.1.total_cmp(&known.1))
                        .is_lt()
                });
                if is_better {
                    let position = Position::new(spot.story, spot.base.path(fragment.block), 0);
                    let origin = spot.matrix.transform(Point::new(left, top));
                    best = Some((score, position, origin));
                }
            }
        }
        best.map(|(_, position, origin)| (position, origin))
    }

    /// What is at a point of a page.
    pub fn hit(&self, page: usize, point: (f64, f64), reach: Reach) -> Option<TextHit> {
        let parts = &self.layout.pages.get(page)?.page.parts;
        let point = Point::new(point.0, point.1);
        let is_edge = |part: &Part| matches!(part.kind, StoryKind::Header | StoryKind::Footer);
        let parts: Vec<&Part> = parts
            .iter()
            .filter(|part| match reach {
                Reach::Body => !is_edge(part) && part.kind != StoryKind::NoteSeparator,
                Reach::Edges => is_edge(part),
                Reach::All => part.kind != StoryKind::NoteSeparator,
            })
            .collect();
        for part in &parts {
            let spot = self.spot(page, part);
            if let Some(hit) = self.hit_floats(page, &spot, point, false) {
                return Some(hit);
            }
        }
        let distance = |part: &&&Part| {
            let area = &part.area;
            let (x, y) = part
                .turn
                .map_or((point.x, point.y), |turn| turn.inward((point.x, point.y)));
            // The notes and the columns: first the one at the same height.
            (
                away(y, area.top, area.bottom.max(part.top + part.content.height)),
                away(x, area.left, area.right),
            )
        };
        let order = |one: (f64, f64), other: (f64, f64)| {
            one.0.total_cmp(&other.0).then(one.1.total_cmp(&other.1))
        };
        let nearest = parts
            .iter()
            .filter(|part| !part.content.blocks.is_empty())
            .min_by(|one, other| order(distance(one), distance(other)))?;
        let hit = self.hit_blocks(page, &self.spot(page, nearest), point);
        if hit.as_ref().is_none_or(|hit| hit.character.is_none()) {
            for part in &parts {
                let spot = self.spot(page, part);
                if let Some(hit) = self.hit_floats(page, &spot, point, true) {
                    return Some(hit);
                }
            }
        }
        hit
    }

    fn hit_content(&self, page: usize, spot: &Spot, point: Point) -> Option<TextHit> {
        if let Some(hit) = self.hit_floats(page, spot, point, false) {
            return Some(hit);
        }
        let hit = self.hit_blocks(page, spot, point);
        if hit.as_ref().is_none_or(|hit| hit.character.is_none()) {
            if let Some(behind) = self.hit_floats(page, spot, point, true) {
                return Some(behind);
            }
        }
        hit
    }

    fn hit_floats(&self, page: usize, spot: &Spot, point: Point, behind: bool) -> Option<TextHit> {
        let mut floats: Vec<&FloatBox> = spot
            .content
            .floats
            .iter()
            .filter(|float| float.behind == behind)
            .collect();
        floats.sort_by_key(|float| std::cmp::Reverse(float.order));
        floats.into_iter().find_map(|float| match &float.content {
            FloatContent::Blocks(content) => {
                let rect = Rect::new(float.left, float.top, float.width, float.height);
                let inside = rect.contains(spot.inward(point));
                inside
                    .then(|| self.hit_content(page, &spot.float(float, content), point))
                    .flatten()
            }
            FloatContent::Drawing(object) => {
                let position = self.anchor(spot, float.block, object)?;
                let (spot, rect) = spot.beside(float);
                self.hit_drawing(page, &spot, object, rect, position, true, point)
            }
        })
    }

    /// The position of an object in a block of a content.
    fn anchor(&self, spot: &Spot, block: usize, object: &Arc<Object>) -> Option<Position> {
        let story = self.layout.context.document.story(spot.story)?;
        let path = spot.base.path(block);
        let last = story.last_in(&path)?;
        let found = story
            .paragraphs(&path, &last)
            .find_map(|(path, paragraph)| {
                let offset = paragraph.spans().find_map(|(start, run)| {
                    let same = run
                        .content
                        .object()
                        .is_some_and(|other| Arc::ptr_eq(other, object));
                    same.then_some(start)
                })?;
                Some(Position::new(spot.story, path, offset))
            });
        found
    }

    #[allow(clippy::too_many_arguments)] // The object and its place.
    fn hit_drawing(
        &self,
        page: usize,
        spot: &Spot,
        object: &Arc<Object>,
        rect: Rect,
        position: Position,
        floating: bool,
        point: Point,
    ) -> Option<TextHit> {
        let matrix = Matrix::create_translation(rect.x, rect.y) * spot.matrix;
        let place = self.object_patch(object, rect).moved(spot.matrix);
        let found = ObjectPlace {
            page,
            position: position.clone(),
            object: object.clone(),
            place,
            floating,
        };
        for (text, area) in self
            .boxes(page, object, (rect.width, rect.height), matrix)
            .iter()
            .rev()
        {
            if area.contains(point) {
                let mut hit = self.hit_content(page, text, point)?;
                hit.object = hit.object.or(Some(found));
                return Some(hit);
            }
        }
        // The text between the strokes of a pen can be clicked.
        let is_there = match floating.then(|| self.ink(object)).flatten() {
            Some(ink) => {
                let at = to_ink(spot.inward(point), rect);
                let strokes = &mut ink.strokes.iter();
                strokes.any(|stroke| stroke.is_near(at, NEAR_INK))
            }
            None => place.contains(point),
        };
        is_there.then(|| TextHit {
            character: Some(position.clone()),
            position,
            trailing: false,
            object: Some(found),
            equation: None,
        })
    }

    /// The box of a drawing, turned as the drawing is.
    fn object_patch(&self, object: &Arc<Object>, rect: Rect) -> Patch {
        let turned = match &**object {
            Object::Drawing(drawing) => objects::rotation(drawing),
            _ => 0.0,
        };
        let middle = rect.center();
        let matrix = if turned == 0.0 {
            Matrix::IDENTITY
        } else {
            Matrix::create_translation(-middle.x, -middle.y)
                * Matrix::create_rotation(turned.to_radians())
                * Matrix::create_translation(middle.x, middle.y)
        };
        Patch { rect, matrix }
    }

    fn hit_blocks(&self, page: usize, spot: &Spot, point: Point) -> Option<TextHit> {
        let local = spot.inward(point);
        let blocks = &spot.content.blocks;
        let distance = |fragment: &Fragment| {
            let (top, bottom) = extent(fragment);
            away(local.y, top, bottom)
        };
        let fragment = blocks
            .iter()
            .filter(|fragment| match &fragment.kind {
                FragmentKind::Paragraph(paragraph) => !paragraph.boxes().is_empty(),
                FragmentKind::Table(table) => !table.cells.is_empty(),
            })
            .min_by(|one, other| distance(one).total_cmp(&distance(other)))?;
        match &fragment.kind {
            FragmentKind::Paragraph(paragraph) => {
                let lines = paragraph.boxes();
                let top = paragraph.origin;
                let (index, line) = lines.iter().enumerate().min_by(|(_, one), (_, other)| {
                    let down = |line: &crate::lines::LineBox| {
                        away(local.y, top + line.top, top + line.bottom())
                    };
                    let beside = |line: &crate::lines::LineBox| {
                        let left = paragraph.left + line.left;
                        away(local.x, left, left + line.line.available)
                    };
                    down(one)
                        .total_cmp(&down(other))
                        .then(beside(one).total_cmp(&beside(other)))
                })?;
                let shape = self.shape(page, &paragraph.node);
                let hit = shape
                    .text
                    .hit(&line.line, local.x - paragraph.left - line.left);
                let path = spot.base.path(fragment.block);
                let on_line = away(local.y, top + line.top, top + line.bottom()) == 0.0;
                let mut object = None;
                if on_line {
                    self.inline_drawings(page, paragraph, &mut |offset, drawing, rect| {
                        let position = Position::new(spot.story, path.clone(), offset);
                        object = object.take().or_else(|| {
                            self.hit_drawing(page, spot, drawing, rect, position, false, point)
                        });
                    });
                }
                if let Some(object) = object {
                    return Some(object);
                }
                let in_line = (
                    local.x - paragraph.left - line.left,
                    local.y - top - line.top,
                );
                let equation = on_line
                    .then(|| self.hit_equation(spot, fragment.block, &shape, line, in_line))
                    .flatten();
                let is_last = paragraph.first + index + 1 == paragraph.lines.lines.len();
                let offset = shape.offset(hit.offset);
                let character = shape.character(hit.character);
                Some(TextHit {
                    character: (hit.inside && on_line)
                        .then(|| Position::new(spot.story, path.clone(), character)),
                    position: Position::new(spot.story, path, offset),
                    trailing: hit.trailing
                        || hit.offset == line.line.range().end
                            && !is_last
                            && hit.offset > line.line.range().start,
                    object: None,
                    equation,
                })
            }
            FragmentKind::Table(table) => {
                let (x, y) = (local.x - table.left, local.y - table.top);
                let distance = |index: usize| {
                    let cell = &table.cells[index];
                    (
                        away(y, cell.top, cell.top + cell.height),
                        away(x, cell.left, cell.left + cell.width),
                    )
                };
                let index = (0..table.cells.len()).min_by(|one, other| {
                    let (one, other) = (distance(*one), distance(*other));
                    one.0.total_cmp(&other.0).then(one.1.total_cmp(&other.1))
                })?;
                let inner = spot.cell(fragment.block, table, index);
                self.hit_content(page, &inner, point)
            }
        }
    }

    /// The parts of a page that the text of a range covers.
    pub fn selection(&self, page: usize, range: &TextRange) -> Vec<Patch> {
        let mut patches = Vec::new();
        self.visit_lines(page, range, &mut |spot, paragraph, line, from, to, mark| {
            let index = line;
            let line = &paragraph.lines.lines[index];
            let shape = self.shape(page, &paragraph.node);
            let (left, top) = (paragraph.left + line.left, paragraph.origin + line.top);
            let mut spans = shape.text.selection(&line.line, from, to);
            let is_last = index + 1 == paragraph.last;
            if mark && is_last && index + 1 == paragraph.lines.lines.len() {
                // The mark is as wide as a part of its letter height.
                let width = shape.mark.size * 0.3;
                let x = shape.text.position(&line.line, line.line.range().end, true);
                let x = if shape.text.is_right_to_left() {
                    x - width
                } else {
                    x
                };
                match spans.last_mut() {
                    Some(last) if (last.0 + last.1 - x).abs() < 0.5 => last.1 += width,
                    _ => spans.push((x, width)),
                }
            }
            let bottom = match is_last && mark {
                true => below(&spot.content, paragraph).max(top + line.height),
                false => top + line.height,
            };
            for (x, width) in spans {
                patches.push(Patch {
                    rect: Rect::new(left + x, top, width, bottom - top),
                    matrix: spot.matrix,
                });
            }
        });
        patches
    }

    /// The text of a range on a page as boxes around its letters, for lines under misspelt words
    /// and the like: with the height of the baseline.
    pub fn text_lines(&self, page: usize, range: &TextRange) -> Vec<(Patch, f64)> {
        let mut lines = Vec::new();
        self.visit_lines(page, range, &mut |spot, paragraph, index, from, to, _| {
            let line = &paragraph.lines.lines[index];
            let shape = self.shape(page, &paragraph.node);
            let (left, top) = (paragraph.left + line.left, paragraph.origin + line.top);
            for (x, width) in shape.text.selection(&line.line, from, to) {
                let rect = Rect::new(left + x, top, width, line.height);
                let patch = Patch {
                    rect,
                    matrix: spot.matrix,
                };
                lines.push((patch, top + line.baseline));
            }
        });
        lines
    }

    /// Calls `visit` with each line on a page that has text of the range, with the part of the
    /// shown text and whether the paragraph mark is in the range.
    #[allow(clippy::type_complexity)]
    fn visit_lines(
        &self,
        page: usize,
        range: &TextRange,
        visit: &mut dyn FnMut(&Spot, &ParagraphBox, usize, usize, usize, bool),
    ) {
        let Some(at) = self.layout.pages.get(page) else {
            return;
        };
        let story = range.start.story;
        if story == StoryId::BODY {
            let first = at.page.start.token.block.saturating_add_signed(at.moved);
            let last = at.page.next.as_ref().map_or(usize::MAX, |next| {
                next.token.block.saturating_add_signed(at.moved)
            });
            if (range.end.path.block as usize) < first || (range.start.path.block as usize) > last {
                return;
            }
        }
        let mut paragraphs = |spot: &Spot| {
            if spot.story != story {
                return;
            }
            for fragment in &spot.content.blocks {
                let FragmentKind::Paragraph(paragraph) = &fragment.kind else {
                    continue;
                };
                let path = spot.base.path(fragment.block);
                let length = paragraph.node.paragraph().len();
                let Some((start, end, mark)) = range.in_paragraph(&path, length) else {
                    continue;
                };
                if start == end && !mark {
                    continue;
                }
                let shape = self.shape(page, &paragraph.node);
                let (from, to) = (shape.shown(start), shape.shown(end));
                for (index, line) in paragraph.boxes().iter().enumerate() {
                    let range = line.line.range();
                    let (from, to) = (from.max(range.start), to.min(range.end));
                    let index = paragraph.first + index;
                    let is_last = index + 1 == paragraph.lines.lines.len();
                    if from < to || (mark && is_last && from <= range.end) {
                        visit(spot, paragraph, index, from, to.max(from), mark);
                    }
                }
            }
        };
        for part in &at.page.parts {
            let spot = self.spot(page, part);
            self.visit_contents(page, &spot, story, &mut paragraphs);
        }
    }

    /// Calls `visit` with the content and all in it that can have text of a story.
    fn visit_contents(
        &self,
        page: usize,
        spot: &Spot,
        story: StoryId,
        visit: &mut dyn FnMut(&Spot),
    ) {
        visit(spot);
        let in_boxes =
            |spot: &Spot, object: &Arc<Object>, rect: Rect, visit: &mut dyn FnMut(&Spot)| {
                let matrix = Matrix::create_translation(rect.x, rect.y) * spot.matrix;
                for (text, _) in self.boxes(page, object, (rect.width, rect.height), matrix) {
                    self.visit_contents(page, &text, story, visit);
                }
            };
        for fragment in &spot.content.blocks {
            match &fragment.kind {
                FragmentKind::Table(table) => {
                    for index in 0..table.cells.len() {
                        let inner = spot.cell(fragment.block, table, index);
                        self.visit_contents(page, &inner, story, visit);
                    }
                }
                FragmentKind::Paragraph(paragraph) if spot.story != story => {
                    self.inline_drawings(page, paragraph, &mut |_, object, rect| {
                        in_boxes(spot, object, rect, visit);
                    });
                }
                FragmentKind::Paragraph(_) => {}
            }
        }
        for float in &spot.content.floats {
            match &float.content {
                FloatContent::Blocks(content) => {
                    self.visit_contents(page, &spot.float(float, content), story, visit);
                }
                FloatContent::Drawing(object) if spot.story != story => {
                    let (spot, rect) = spot.beside(float);
                    in_boxes(&spot, object, rect, visit);
                }
                FloatContent::Drawing(_) => {}
            }
        }
    }

    /// The first and the last place of the caret on the line of a position. The last one is
    /// trailing when the line goes on.
    pub fn line(&self, position: &Position, trailing: bool) -> Option<(Position, Position)> {
        let (_, trace) = self.find(position, trailing, 0)?;
        let (_, paragraph) = trace.inner();
        let line = &paragraph.lines.lines[trace.line].line;
        let range = line.range();
        let end = match line.ends {
            ferroui_document_text::LineEnd::Break(_) => range.end - 1,
            _ => range.end,
        };
        Some((
            position.with_offset(trace.shape.offset(range.start)),
            position.with_offset(trace.shape.offset(end)),
        ))
    }

    /// The place on the next line, or with `up` on the one before, nearest to `x` on the page.
    pub fn beside_line(
        &self,
        position: &Position,
        trailing: bool,
        x: f64,
        up: bool,
        near: usize,
    ) -> Option<TextHit> {
        let (page, trace) = self.find(position, trailing, near)?;
        let caret = self.caret(position, trailing, page)?;
        let middle = caret.place.bounds().center();
        let goal = if caret.place.turns() == 0 {
            Point::new(x, middle.y)
        } else {
            Point::new(middle.x, x)
        };
        let (spot, paragraph) = trace.inner();
        let local = spot.inward(goal).x;
        // A line of the same paragraph; lines beside each other count as one.
        let lines = &paragraph.lines.lines;
        let top = lines[trace.line].top;
        let range = paragraph.first..paragraph.last;
        let other = if up {
            range.take_while(|index| lines[*index].top < top).last()
        } else {
            range.clone().find(|index| lines[*index].top > top + 0.01)
        };
        if let Some(line) = other {
            let found = Found {
                spot: spot.clone(),
                fragment: trace.levels[trace.levels.len() - 1].1,
                line,
            };
            return self.on_line(page, found, local);
        }
        for (spot, index, cell) in trace.levels.iter().rev() {
            let blocks = &spot.content.blocks;
            if let FragmentKind::Table(table) = &blocks[*index].kind {
                let from = &table.cells[*cell];
                let x = spot.inward(goal).x - table.left;
                let next = nearest_row(table, x, up, Some(from));
                if let Some(next) = next {
                    let inner = spot.cell(blocks[*index].block, table, next);
                    if let Some(found) = self.edge_line(&inner, goal, up) {
                        let x = found.spot.inward(goal).x;
                        return self.on_line(page, found, x);
                    }
                }
            }
            let rest: Vec<usize> = if up {
                (0..*index).rev().collect()
            } else {
                (*index + 1..blocks.len()).collect()
            };
            for index in rest {
                if let Some(found) = self.enter(spot, index, goal, up) {
                    let x = found.spot.inward(goal).x;
                    return self.on_line(page, found, x);
                }
            }
        }
        // On to the next column and the next page.
        let parts = &self.layout.pages[page].page.parts;
        let index = trace.part?;
        let is_same = |part: &Part| part.story == parts[index].story;
        let beside = if up {
            parts[..index].iter().rev().find(|part| is_same(part))
        } else {
            parts[index + 1..].iter().find(|part| is_same(part))
        };
        if let Some(part) = beside {
            let spot = self.spot(page, part);
            if let Some(found) = self.edge_line(&spot, goal, up) {
                let x = found.spot.inward(goal).x;
                return self.on_line(page, found, x);
            }
        }
        if !matches!(
            parts[index].kind,
            StoryKind::Body | StoryKind::Footnote | StoryKind::Endnote
        ) {
            return None;
        }
        let pages: Vec<usize> = if up {
            (0..page).rev().collect()
        } else {
            (page + 1..self.layout.pages.len()).collect()
        };
        for page in pages {
            let others = &self.layout.pages[page].page.parts;
            let found = if up {
                others.iter().rev().find(|part| is_same(part))
            } else {
                others.iter().find(|part| is_same(part))
            };
            if let Some(part) = found {
                let spot = self.spot(page, part);
                if let Some(found) = self.edge_line(&spot, goal, up) {
                    let x = found.spot.inward(goal).x;
                    return self.on_line(page, found, x);
                }
            }
            if parts[index].kind != StoryKind::Body {
                break;
            }
        }
        None
    }

    /// The first line of a content, or with `up` the last one.
    fn edge_line(&self, spot: &Spot, goal: Point, up: bool) -> Option<Found> {
        let count = spot.content.blocks.len();
        let mut order: Box<dyn Iterator<Item = usize>> = if up {
            Box::new((0..count).rev())
        } else {
            Box::new(0..count)
        };
        order.find_map(|index| self.enter(spot, index, goal, up))
    }

    fn enter(&self, spot: &Spot, index: usize, goal: Point, up: bool) -> Option<Found> {
        let fragment = &spot.content.blocks[index];
        match &fragment.kind {
            FragmentKind::Paragraph(paragraph) => {
                if paragraph.first == paragraph.last {
                    return None;
                }
                let line = if up {
                    paragraph.last - 1
                } else {
                    paragraph.first
                };
                Some(Found {
                    spot: spot.clone(),
                    fragment: index,
                    line,
                })
            }
            FragmentKind::Table(table) => {
                let x = spot.inward(goal).x - table.left;
                let cell = nearest_row(table, x, up, None)?;
                self.edge_line(&spot.cell(fragment.block, table, cell), goal, up)
            }
        }
    }

    fn on_line(&self, page: usize, found: Found, x: f64) -> Option<TextHit> {
        let fragment = &found.spot.content.blocks[found.fragment];
        let FragmentKind::Paragraph(paragraph) = &fragment.kind else {
            return None;
        };
        let lines = &paragraph.lines.lines;
        // Of lines beside each other the nearest one.
        let top = lines[found.line].top;
        let index = (paragraph.first..paragraph.last)
            .filter(|index| lines[*index].top == top)
            .min_by(|one, other| {
                let beside = |index: usize| {
                    let left = paragraph.left + lines[index].left;
                    away(x, left, left + lines[index].line.available)
                };
                beside(*one).total_cmp(&beside(*other))
            })
            .unwrap_or(found.line);
        let line = &lines[index];
        let shape = self.shape(page, &paragraph.node);
        let hit = shape.text.hit(&line.line, x - paragraph.left - line.left);
        let range = line.line.range();
        let goes_on = index + 1 < lines.len();
        let path = found.spot.base.path(fragment.block);
        let character = shape.character(hit.character);
        Some(TextHit {
            character: hit
                .inside
                .then(|| Position::new(found.spot.story, path.clone(), character)),
            position: Position::new(found.spot.story, path, shape.offset(hit.offset)),
            trailing: hit.trailing || goes_on && hit.offset == range.end && !range.is_empty(),
            object: None,
            equation: self.hit_equation(
                &found.spot,
                fragment.block,
                &shape,
                line,
                (x - paragraph.left - line.left, line.baseline),
            ),
        })
    }

    /// The place in an equation at a point of a line.
    fn hit_equation(
        &self,
        spot: &Spot,
        block: usize,
        shape: &Shape,
        line: &LineBox,
        (x, y): (f64, f64),
    ) -> Option<EquationHit> {
        let (run, equation, piece) = shape.text.visual_runs(&line.line).find_map(|run| {
            if x < run.x || x > run.x + run.width {
                return None;
            }
            match &shape.runs.get(run.run)?.object.as_ref()?.1 {
                Inline::Equation(equation, piece) => Some((run, equation.clone(), *piece)),
                _ => None,
            }
        })?;
        let layout = equation.pieces.get(piece)?;
        let first = run.start - piece;
        Some(EquationHit {
            position: Position::new(spot.story, spot.base.path(block), shape.offset(first)),
            at: layout.hit(Point::new(x - run.x, y - line.baseline)),
        })
    }

    /// The equation behind a position with its places on the pages.
    pub fn equation(&self, position: &Position, near: usize) -> Option<EquationPlace> {
        let pages = self.pages_of(position, near);
        let mut parts: Vec<EquationPart> = Vec::new();
        for page in pages {
            let mut search = |spot: &Spot| {
                if spot.story != position.story {
                    return;
                }
                for fragment in &spot.content.blocks {
                    let FragmentKind::Paragraph(paragraph) = &fragment.kind else {
                        continue;
                    };
                    if spot.base.path(fragment.block) != position.path {
                        continue;
                    }
                    let shape = self.shape(page, &paragraph.node);
                    for line in paragraph.boxes() {
                        for run in shape.text.visual_runs(&line.line) {
                            let object =
                                shape.runs.get(run.run).and_then(|run| run.object.as_ref());
                            let Some((_, Inline::Equation(equation, piece))) = object else {
                                continue;
                            };
                            let is_meant =
                                shape.offset(run.start - piece) == position.offset as usize;
                            let Some(layout) = equation.pieces.get(*piece).filter(|_| is_meant)
                            else {
                                continue;
                            };
                            let origin = Matrix::create_translation(
                                paragraph.left + line.left + run.x,
                                paragraph.origin + line.top + line.baseline,
                            );
                            parts.push(EquationPart {
                                page,
                                layout: layout.clone(),
                                matrix: origin * spot.matrix,
                            });
                        }
                    }
                }
            };
            for part in &self.layout.pages[page].page.parts {
                let spot = self.spot(page, part);
                self.visit_contents(page, &spot, position.story, &mut search);
            }
            if position.story != StoryId::BODY && !parts.is_empty() {
                break;
            }
        }
        (!parts.is_empty()).then(|| EquationPlace {
            position: position.clone(),
            parts,
        })
    }

    /// The place of the object behind a position.
    pub fn object(&self, position: &Position, near: usize) -> Option<ObjectPlace> {
        let object = self
            .layout
            .context
            .document
            .paragraph(position)?
            .object_at(position.offset as usize)?
            .clone();
        let pages = self.pages_of(position, near);
        pages.into_iter().find_map(|page| {
            let mut found = None;
            let mut search = |spot: &Spot| {
                if spot.story != position.story || found.is_some() {
                    return;
                }
                let place = |matrix: Matrix, rect: Rect, floating: bool| ObjectPlace {
                    page,
                    position: position.clone(),
                    object: object.clone(),
                    place: self.object_patch(&object, rect).moved(matrix),
                    floating,
                };
                for float in &spot.content.floats {
                    if let FloatContent::Drawing(other) = &float.content {
                        if Arc::ptr_eq(other, &object) {
                            let (spot, rect) = spot.beside(float);
                            found = Some(place(spot.matrix, rect, true));
                        }
                    }
                }
                for fragment in &spot.content.blocks {
                    if let FragmentKind::Paragraph(paragraph) = &fragment.kind {
                        if spot.base.path(fragment.block) != position.path {
                            continue;
                        }
                        self.inline_drawings(page, paragraph, &mut |_, other, rect| {
                            if Arc::ptr_eq(other, &object) {
                                found = Some(place(spot.matrix, rect, false));
                            }
                        });
                    }
                }
            };
            for part in &self.layout.pages[page].page.parts {
                let spot = self.spot(page, part);
                self.visit_contents(page, &spot, position.story, &mut search);
            }
            found
        })
    }

    fn ink(&self, object: &Arc<Object>) -> Option<Rc<Ink>> {
        self.painter.ink(&self.layout.context.document, object)
    }

    /// The drawings with strokes of a pen that a circle on a page touches, and where its middle is
    /// from the corner of the frame of each, in thousandths of a centimeter like the radius.
    pub fn inks_at(&self, page: usize, point: (f64, f64), radius: f64) -> Vec<InkTouch> {
        let point = Point::new(point.0, point.1);
        let mut found = Vec::new();
        let mut touch = |spot: &Spot, rect: Rect, block: usize, object: &Arc<Object>| {
            let Some(ink) = self.ink(object) else { return };
            let at = to_ink(spot.inward(point), rect);
            if ink.strokes.iter().any(|stroke| stroke.is_near(at, radius)) {
                let position = self.anchor(spot, block, object);
                found.extend(position.map(|position| (position, at)));
            }
        };
        for part in self
            .layout
            .pages
            .get(page)
            .iter()
            .flat_map(|one| &one.page.parts)
        {
            let spot = self.spot(page, part);
            self.visit_contents(page, &spot, part.story, &mut |spot| {
                for float in &spot.content.floats {
                    if let FloatContent::Drawing(object) = &float.content {
                        let (spot, rect) = spot.beside(float);
                        touch(&spot, rect, float.block, object);
                    }
                }
                for fragment in &spot.content.blocks {
                    if let FragmentKind::Paragraph(paragraph) = &fragment.kind {
                        self.inline_drawings(page, paragraph, &mut |_, object, rect| {
                            touch(spot, rect, fragment.block, object);
                        });
                    }
                }
            });
        }
        found
    }

    /// The area a story has on a page, as the one of a header, a note or the text of a shape.
    pub fn story_area(&self, page: usize, story: StoryId) -> Option<Patch> {
        let parts = &self.layout.pages.get(page)?.page.parts;
        if let Some(part) = parts.iter().find(|part| part.story == story) {
            let area = &part.area;
            let rect = Rect::new(
                area.left,
                area.top,
                area.right - area.left,
                area.bottom - area.top,
            );
            return Some(Patch {
                rect,
                matrix: Matrix::IDENTITY,
            });
        }
        None
    }

    /// The story of the header or the footer on a page, if there is one.
    pub fn header(&self, page: usize, footer: bool) -> Option<StoryId> {
        let kind = if footer {
            StoryKind::Footer
        } else {
            StoryKind::Header
        };
        let parts = &self.layout.pages.get(page)?.page.parts;
        Some(parts.iter().find(|part| part.kind == kind)?.story)
    }

    /// The cells of a table on a page.
    pub fn cells(&self, page: usize, story: StoryId, table: &Path) -> Vec<CellPlace> {
        let mut cells = Vec::new();
        self.visit_tables(page, story, &mut |spot, path, found| {
            if path != *table {
                return;
            }
            for cell in &found.cells {
                let rect = Rect::new(
                    found.left + cell.left,
                    found.top + cell.top,
                    cell.width,
                    cell.height,
                );
                cells.push(CellPlace {
                    row: cell.row,
                    cell: cell.cell,
                    place: Patch {
                        rect,
                        matrix: spot.matrix,
                    },
                });
            }
        });
        cells
    }

    /// The rows of a table on a page. Those that only repeat the first ones are left out.
    pub fn rows(&self, page: usize, story: StoryId, table: &Path) -> Vec<(usize, Patch)> {
        let mut rows = Vec::new();
        self.visit_tables(page, story, &mut |spot, path, found| {
            if path != *table {
                return;
            }
            for row in found.rows.iter().filter(|row| !row.repeated) {
                let rect = Rect::new(found.left, found.top + row.top, found.width, row.height);
                let matrix = spot.matrix;
                rows.push((row.row, Patch { rect, matrix }));
            }
        });
        rows
    }

    fn visit_tables(
        &self,
        page: usize,
        story: StoryId,
        visit: &mut dyn FnMut(&Spot, Path, &TableBox),
    ) {
        let Some(at) = self.layout.pages.get(page) else {
            return;
        };
        for part in &at.page.parts {
            let spot = self.spot(page, part);
            self.visit_contents(page, &spot, story, &mut |spot| {
                if spot.story != story {
                    return;
                }
                for fragment in &spot.content.blocks {
                    if let FragmentKind::Table(table) = &fragment.kind {
                        visit(spot, spot.base.path(fragment.block), table);
                    }
                }
            });
        }
    }

    /// The edge of a table near to a point that the mouse can move.
    pub fn table_edge(&self, page: usize, point: (f64, f64), reach: f64) -> Option<TableEdge> {
        let parts = &self.layout.pages.get(page)?.page.parts;
        let mut best: Option<(f64, TableEdge)> = None;
        let mut stories: Vec<StoryId> = parts.iter().map(|part| part.story).collect();
        stories.dedup();
        for story in stories {
            self.visit_tables(page, story, &mut |spot, path, table| {
                let local = spot.inward(Point::new(point.0, point.1));
                let (x, y) = (local.x - table.left, local.y - table.top);
                if away(x, 0.0, table.width) > reach || away(y, 0.0, table.height) > reach {
                    return;
                }
                let bounds = Patch {
                    rect: Rect::new(table.left, table.top, table.width, table.height),
                    matrix: spot.matrix,
                }
                .bounds();
                let on_page = |x: f64, y: f64| spot.matrix.transform(Point::new(x, y));
                let node = &table.node;
                let mut offer = |distance: f64, edge: TableEdge| {
                    if distance <= reach && best.as_ref().is_none_or(|(known, _)| distance < *known)
                    {
                        best = Some((distance, edge));
                    }
                };
                for cell in &table.cells {
                    let on_row = away(y, cell.top, cell.top + cell.height) == 0.0;
                    let on_column = away(x, cell.left, cell.left + cell.width) == 0.0;
                    let edge = |index, is_row, at| TableEdge {
                        story,
                        table: path.clone(),
                        index,
                        is_row,
                        at,
                        bounds,
                        row: cell.row,
                        cell: cell.cell,
                    };
                    let (column, span) = (cell.node.column, cell.node.span);
                    if on_row {
                        let (left, right) = (cell.left, cell.left + cell.width);
                        let ends = if node.props.right_to_left == Some(true) {
                            [(right, column), (left, column + span)]
                        } else {
                            [(left, column), (right, column + span)]
                        };
                        for (at, index) in ends {
                            let place = on_page(table.left + at, table.top).x;
                            offer((x - at).abs(), edge(index, false, place));
                        }
                    }
                    if on_column {
                        let bottom = cell.top + cell.height;
                        offer(
                            (y - bottom).abs() + 0.01,
                            edge(cell.row, true, on_page(table.left, table.top + bottom).y),
                        );
                    }
                }
            });
        }
        best.map(|(_, edge)| edge)
    }

    /// The widths of the columns of the grid in twips as they were laid out. Absent when the rows
    /// on the page do not show all of them.
    pub fn grid(&self, page: usize, story: StoryId, table: &Path) -> Option<Vec<i32>> {
        let mut edges: BTreeMap<usize, f64> = BTreeMap::new();
        self.visit_tables(page, story, &mut |_, path, found| {
            if path != *table {
                return;
            }
            let is_mirrored = found.node.props.right_to_left == Some(true);
            for cell in &found.cells {
                let (left, right) = (cell.left, cell.left + cell.width);
                let ends = if is_mirrored {
                    (found.width - right, found.width - left)
                } else {
                    (left, right)
                };
                edges.insert(cell.node.column, ends.0);
                edges.insert(cell.node.column + cell.node.span, ends.1);
            }
        });
        let last = *edges.keys().next_back()?;
        if edges.len() != last + 1 {
            return None;
        }
        let edges: Vec<f64> = edges.into_values().collect();
        let width = |pair: &[f64]| ((pair[1] - pair[0]) * 15.0).round() as i32;
        Some(edges.windows(2).map(width).collect())
    }

    /// The first place of the body that is on a page.
    pub fn page_start(&self, page: usize) -> Option<Position> {
        let at = self.layout.pages.get(page)?;
        let body = at
            .page
            .parts
            .iter()
            .find(|part| part.kind == StoryKind::Body)?;
        let mut spot = self.spot(page, body);
        loop {
            let fragment = spot.content.blocks.first()?;
            match &fragment.kind {
                FragmentKind::Paragraph(paragraph) => {
                    let shape = self.shape(page, &paragraph.node);
                    let line = paragraph.boxes().first()?.line.range().start;
                    let path = spot.base.path(fragment.block);
                    return Some(Position::new(StoryId::BODY, path, shape.offset(line)));
                }
                FragmentKind::Table(table) if !table.cells.is_empty() => {
                    spot = spot.cell(fragment.block, table, 0);
                }
                FragmentKind::Table(_) => return None,
            }
        }
    }

    /// The corner of each table on a page, for the handle that selects or moves it.
    pub fn tables(&self, page: usize, story: StoryId) -> Vec<(Path, Patch)> {
        let mut tables = Vec::new();
        self.visit_tables(page, story, &mut |spot, path, table| {
            let rect = Rect::new(table.left, table.top, table.width, table.height);
            tables.push((
                path,
                Patch {
                    rect,
                    matrix: spot.matrix,
                },
            ));
        });
        tables
    }

    /// The nodes of a header, a note or a text box.
    pub(crate) fn story_nodes(&self, story: StoryId) -> Rc<StoryNodes> {
        let context = &self.layout.context;
        let known = context.stories.borrow().get(&story).cloned();
        known.unwrap_or_else(|| context.story(story, None))
    }

    pub(crate) fn node(&self, position: &Position) -> Option<Rc<ParagraphNode>> {
        fn within(nodes: &[Node], path: &Path) -> Option<Rc<ParagraphNode>> {
            let mut node = nodes.get(path.block as usize)?;
            for step in &path.steps {
                let Node::Table(table) = node else {
                    return None;
                };
                let cells = &table.rows.get(step.row as usize)?.cells;
                node = cells
                    .get(step.cell as usize)?
                    .nodes
                    .get(step.block as usize)?;
            }
            node.paragraph().cloned()
        }
        if position.story == StoryId::BODY {
            return within(&self.layout.outline.nodes, &position.path);
        }
        let story = self.story_nodes(position.story);
        let outline = story.outline.borrow();
        within(&outline.nodes, &position.path)
    }

    /// The shape of the paragraph of a position, on whatever page it is.
    fn shape_at(&self, position: &Position) -> Option<Rc<Shape>> {
        let node = self.node(position)?;
        if let Some(shape) = &*node.shape.borrow() {
            return Some(shape.clone());
        }
        Some(node.shape(&self.layout.context, &Default::default()))
    }

    /// The paragraph beside one that is shown.
    fn shown_beside(&self, position: &Position, back: bool) -> Option<Position> {
        let story = self.layout.context.document.story(position.story)?;
        let mut path = position.path.clone();
        loop {
            path = if back {
                story.previous(&path)?
            } else {
                story.next(&path)?
            };
            let found = Position::new(position.story, path.clone(), 0);
            if self.node(&found).is_some_and(|node| !node.hidden) {
                let length = story.paragraph(&path)?.len();
                return Some(found.with_offset(if back { length } else { 0 }));
            }
        }
    }

    /// The place behind the next letter.
    pub fn next(&self, position: &Position) -> Option<Position> {
        let Some(shape) = self.shape_at(position) else {
            return self.shown_beside(position, false);
        };
        let offset = position.offset as usize;
        let mut shown = shape.shown(offset);
        while let Some(next) = shape.text.next_caret(shown) {
            let found = shape.offset(next);
            if found > offset {
                return Some(position.with_offset(found));
            }
            shown = next;
        }
        self.shown_beside(position, false)
    }

    /// The place in front of the letter before.
    pub fn previous(&self, position: &Position) -> Option<Position> {
        let Some(shape) = self.shape_at(position) else {
            return self.shown_beside(position, true);
        };
        let offset = position.offset as usize;
        let mut shown = shape.shown(offset);
        while let Some(before) = shape.text.previous_caret(shown) {
            let found = shape.offset(before);
            if found < offset {
                return Some(position.with_offset(found));
            }
            shown = before;
        }
        self.shown_beside(position, true)
    }

    /// The words of a paragraph in the shown text, with the room between them.
    fn words(&self, shape: &Shape) -> Vec<(usize, usize, bool)> {
        let text = shape.text.text();
        let mut words = Vec::new();
        let mut enumerator = WordBreakEnumerator::new(text);
        while let Some(word) = enumerator.move_next() {
            let (start, end) = (word.offset(), word.offset() + word.length());
            let is_space = word.text().iter().all(|unit| is_space(*unit))
                || (start..end).all(|at| shape.text.is_hidden(at));
            words.push((start, end, is_space));
        }
        words
    }

    /// The start of the next word.
    pub fn next_word(&self, position: &Position) -> Option<Position> {
        let Some(shape) = self.shape_at(position) else {
            return self.shown_beside(position, false);
        };
        let offset = position.offset as usize;
        let shown = shape.shown(offset);
        let length = shape.text.text().len();
        if shown >= length {
            return self.shown_beside(position, false);
        }
        let next = self
            .words(&shape)
            .into_iter()
            .find(|(start, _, is_space)| *start > shown && !is_space)
            .map_or(length, |(start, ..)| start);
        let found = shape.offset(next);
        if found <= offset {
            return self.next(position);
        }
        Some(position.with_offset(found))
    }

    /// The start of the word, or of the one before when the position is there.
    pub fn previous_word(&self, position: &Position) -> Option<Position> {
        let Some(shape) = self.shape_at(position) else {
            return self.shown_beside(position, true);
        };
        let offset = position.offset as usize;
        let shown = shape.shown(offset);
        let found = self
            .words(&shape)
            .into_iter()
            .take_while(|(start, ..)| *start < shown)
            .filter(|(.., is_space)| !is_space)
            .last()
            .map_or(0, |(start, ..)| start);
        let found = shape.offset(found);
        if found >= offset {
            return self.previous(position);
        }
        Some(position.with_offset(found))
    }

    /// The word at a position with the spaces behind it, and the end without them.
    pub fn word(&self, position: &Position) -> Option<(TextRange, Position)> {
        let shape = self.shape_at(position)?;
        let shown = shape.shown(position.offset as usize);
        let words = self.words(&shape);
        let index = words
            .iter()
            .position(|(start, end, _)| *start <= shown && shown < *end)
            .or_else(|| words.len().checked_sub(1))?;
        let (start, end, is_space) = words[index];
        let mut last = end;
        if !is_space {
            for (_, end, is_space) in &words[index + 1..] {
                if !is_space {
                    break;
                }
                last = *end;
            }
        }
        let at = |shown: usize| position.with_offset(shape.offset(shown));
        Some((
            TextRange {
                start: at(start),
                end: at(last),
            },
            at(end),
        ))
    }

    /// The sentence at a position.
    pub fn sentence(&self, position: &Position) -> Option<TextRange> {
        let shape = self.shape_at(position)?;
        let shown = shape.shown(position.offset as usize);
        let mut sentences = SentenceBreakEnumerator::new(shape.text.text());
        let mut found = (0, 0);
        while let Some(sentence) = sentences.move_next() {
            found = (sentence.offset(), sentence.offset() + sentence.text().len());
            if shown < found.1 {
                break;
            }
        }
        let at = |shown: usize| position.with_offset(shape.offset(shown));
        Some(TextRange {
            start: at(found.0),
            end: at(found.1),
        })
    }

    /// The number of the line on its page, from 1, counted in the part the position is in.
    pub fn line_number(&self, position: &Position, near: usize) -> Option<usize> {
        let (page, trace) = self.find(position, false, near)?;
        let caret = self.caret(position, false, page)?;
        let at = caret.place.bounds().center();
        let mut count = 0;
        for part in &self.layout.pages[page].page.parts {
            let in_part = trace
                .part
                .is_some_and(|index| self.layout.pages[page].page.parts[index].story == part.story);
            if !in_part {
                continue;
            }
            let y = self.spot(page, part).inward(at).y;
            for fragment in &part.content.blocks {
                if let FragmentKind::Paragraph(paragraph) = &fragment.kind {
                    let lines = paragraph.boxes().iter().filter(|line| !line.beside);
                    count += lines
                        .filter(|line| paragraph.origin + line.top <= y)
                        .count();
                }
            }
        }
        Some(count.max(1))
    }
}

fn is_space(unit: u16) -> bool {
    matches!(unit, 0x09 | 0x20 | 0xA0 | 0x3000 | 0x2000..=0x200B)
}

/// The line of a paragraph that shows an offset, when it is on this page.
fn line_of(paragraph: &ParagraphBox, shown: usize, trailing: bool) -> Option<usize> {
    let lines = &paragraph.lines.lines;
    let (first, last) = (paragraph.first, paragraph.last);
    if first == last {
        return None;
    }
    let find = (first..last).find(|index| {
        let range = lines[*index].line.range();
        if trailing && shown == range.end && !range.is_empty() {
            return true;
        }
        let behind = shown.cmp(&range.start);
        behind != Ordering::Less && shown < range.end && !(trailing && behind == Ordering::Equal)
    });
    find.or_else(|| {
        let is_start = trailing && shown == lines[first].line.range().start;
        if is_start {
            return Some(first);
        }
        let ends = last == lines.len() && shown >= lines[last - 1].line.range().end;
        ends.then_some(last - 1)
    })
}

/// Where the next block begins, or the content ends.
fn below(content: &Content, paragraph: &ParagraphBox) -> f64 {
    let end = paragraph.origin
        + paragraph
            .boxes()
            .last()
            .map_or(0.0, |line| line.top + line.height);
    content
        .blocks
        .iter()
        .map(|fragment| extent(fragment).0)
        .filter(|top| *top >= end - 0.01)
        .min_by(f64::total_cmp)
        .map_or(end, |next| if next - end > 200.0 { end } else { next })
}

/// The cell of the next row, or of the one before, that is nearest to `x`. Without a cell to go
/// on from it is one of the first or the last row.
fn nearest_row(
    table: &TableBox,
    x: f64,
    up: bool,
    from: Option<&crate::table::CellBox>,
) -> Option<usize> {
    let cells = &table.cells;
    // The rows of the head are one place, whatever pages repeat them.
    let repeats = |row: usize| table.rows.iter().any(|at| at.row == row && at.repeated);
    let middle = |index: usize| cells[index].top + cells[index].height / 2.0;
    let candidates = (0..cells.len()).filter(|index| {
        let cell = &cells[*index];
        !repeats(cell.row)
            && from.is_none_or(|from| {
                if up {
                    cell.top + cell.height <= from.top + 0.1
                } else {
                    cell.top >= from.top + from.height - 0.1
                }
            })
    });
    candidates.min_by(|one, other| {
        let beside = |index: usize| {
            let cell = &cells[index];
            // Edges belong to one cell only.
            away(x, cell.left, cell.left + cell.width - 0.01)
        };
        let down = |index: usize| if up { -middle(index) } else { middle(index) };
        beside(*one)
            .total_cmp(&beside(*other))
            .then(down(*one).total_cmp(&down(*other)))
    })
}
