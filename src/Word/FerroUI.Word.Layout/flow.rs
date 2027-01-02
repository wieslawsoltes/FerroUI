//! Blocks one below the other in a column, a cell or a note, up to the end of the room.

use crate::context::{Arrangement, Context};
use crate::exclusion::{Exclusion, Exclusions, FloatKey};
use crate::lines::{lines, Lines, Room};
use crate::node::{Node, ParagraphNode};
use crate::objects::{self, FloatBox, FloatContent, Place};
use crate::page::Notes;
use crate::shape::{Live, NoteAt, Uses};
use crate::table::{RowsToken, TableBox};
use crate::units::{points, twips};
use ferroui_document_text::{BreakKind, LineEnd};
use ferroui_word_model::*;
use std::rc::Rc;
use std::sync::Arc;

/// Where the content of a story goes on.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Token {
    pub block: usize,
    pub inner: Inner,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Inner {
    #[default]
    Start,
    /// An offset in the shown text of the paragraph.
    Text(usize),
    Rows(Rc<RowsToken>),
}

impl Token {
    pub fn at(block: usize) -> Self {
        Self {
            block,
            inner: Inner::Start,
        }
    }
}

/// Why the content ends where it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    /// All of it is placed.
    End,
    /// The room is full.
    Full,
    /// A page break.
    Page,
    /// A column break.
    Column,
}

/// A paragraph, or some of its lines, at its place.
#[derive(Clone)]
pub(crate) struct ParagraphBox {
    pub node: Rc<ParagraphNode>,
    pub lines: Rc<Lines>,
    /// The lines of `lines` that are here.
    pub first: usize,
    pub last: usize,
    /// The left edge of the column.
    pub left: f64,
    /// Where the top of the paragraph would be, so that the top of a line is added to it.
    pub origin: f64,
    /// The room of the borders and the shading, from top to bottom.
    pub top: f64,
    pub bottom: f64,
    /// The box goes on with the paragraph above and below.
    pub joins_above: bool,
    pub joins_below: bool,
}

impl ParagraphBox {
    /// The start of the paragraph is here.
    pub fn starts(&self) -> bool {
        self.first == 0
            && self
                .lines
                .lines
                .first()
                .is_none_or(|line| line.line.start == 0)
    }

    pub fn boxes(&self) -> &[crate::lines::LineBox] {
        &self.lines.lines[self.first..self.last]
    }
}

#[derive(Clone)]
pub(crate) enum FragmentKind {
    Paragraph(ParagraphBox),
    Table(Rc<TableBox>),
}

/// A block of a story, or a part of it, at its place.
#[derive(Clone)]
pub(crate) struct Fragment {
    /// The index of the block in its story or cell.
    pub block: usize,
    pub kind: FragmentKind,
}

/// Blocks at their places.
#[derive(Clone, Default)]
pub(crate) struct Content {
    pub blocks: Vec<Fragment>,
    pub floats: Vec<FloatBox>,
    /// The bottom of the last block, with the room below it.
    pub height: f64,
    /// The notes the content refers to, where nobody took them.
    pub notes: Vec<NoteAt>,
    /// Objects of a cell that are placed by the page and not by the cell.
    pub loose: Vec<Loose>,
    pub uses: Uses,
}

/// A floating object whose place the text around its table knows.
#[derive(Clone)]
pub(crate) struct Loose {
    key: FloatKey,
    object: Arc<Object>,
    /// The left and the right edge of the column.
    column: (f64, f64),
    /// The top of the paragraph and of the line.
    tops: (f64, f64),
    /// The place of the anchor in its line.
    x: f64,
}

/// A floating object came to lie on what was placed before: the content is laid out once more
/// with the object known from the start.
#[derive(Debug)]
pub(crate) struct Again(pub Exclusion);

pub(crate) struct Flowed {
    pub content: Content,
    pub stop: Stop,
    /// What comes next; the block behind the last one when all is placed.
    pub next: Token,
    /// The blocks that decided where the content ends, as the index behind the last one.
    pub looked: usize,
}

/// The state of the content in front of a block, to go back to.
struct Mark {
    floats: usize,
    exclusions: usize,
    notes: usize,
    own_notes: usize,
}

/// The room for content, and what is placed in it so far.
pub(crate) struct Flow<'a> {
    pub context: &'a Context,
    pub live: &'a Live,
    pub place: &'a Place,
    pub left: f64,
    pub width: f64,
    pub top: f64,
    pub bottom: f64,
    /// The distance of the lines of the grid of the page, or 0.
    pub pitch: f64,
    pub exclusions: &'a mut Exclusions,
    /// The notes at the foot of the page; without them the content collects what it refers to.
    pub notes: Option<&'a mut Notes>,
    /// Floating objects stay where they come to lie.
    pub settled: bool,
    /// The room is empty and as large as it gets: something has to go into it.
    pub forced: bool,
    /// The room starts behind an automatic break, where paragraphs have no space above.
    pub soft: bool,
    /// The room starts at the top of a page.
    pub page_top: bool,
    /// The room is a cell of a table.
    pub in_table: bool,
    /// The room has frames, which cells and text boxes cannot have.
    pub frames: bool,
    /// Where a room without an end is divided.
    pub ends: Option<Ends<'a>>,
    content: Content,
    marks: Vec<Mark>,
}

/// Where a part of an endless page may end: between two blocks.
pub(crate) struct Ends<'a> {
    /// The height from which on the part ends where another one began before, so that the parts
    /// behind it can stay.
    pub least: f64,
    /// The height from which on it ends where no other one began before.
    pub usual: f64,
    /// The height from which on it ends in any case.
    pub most: f64,
    /// Whether a part began with a block before; nothing when none began behind it either.
    pub began: &'a dyn Fn(usize) -> Option<bool>,
}

/// What became of a block.
enum Placed {
    /// All of it has a place, down to this height.
    All(f64),
    /// The block asks for a break behind it.
    Then(Stop),
    /// A part has a place; the rest starts at the token.
    Part(Token, Stop),
    /// Nothing of it fits.
    Nothing,
}

const NEAR: f64 = 0.02;

/// Whether only the text is shown, and nothing that floats beside it.
fn is_plain(context: &Context) -> bool {
    context.options.arrangement == Arrangement::Draft || context.options.outline.is_some()
}

impl<'a> Flow<'a> {
    pub fn new(
        context: &'a Context,
        live: &'a Live,
        place: &'a Place,
        exclusions: &'a mut Exclusions,
        (left, width): (f64, f64),
        (top, bottom): (f64, f64),
    ) -> Self {
        Self {
            context,
            live,
            place,
            left,
            width,
            top,
            bottom,
            pitch: 0.0,
            exclusions,
            notes: None,
            settled: false,
            forced: true,
            soft: false,
            page_top: true,
            in_table: false,
            frames: !is_plain(context),
            ends: None,
            content: Content::default(),
            marks: Vec::new(),
        }
    }

    /// Places blocks from `start` up to `end`.
    pub fn run(mut self, nodes: &[Node], end: usize, start: Token) -> Result<Flowed, Again> {
        let mut y = self.top;
        let mut above: Option<&Rc<ParagraphNode>> = None;
        let Token {
            mut block,
            mut inner,
        } = start;
        let mut result = None;
        // The height up to which a part of an endless page reaches.
        let mut divided = None;
        // What floats beside the next block is placed.
        let mut beside = false;
        while block < end {
            let from = std::mem::take(&mut inner);
            let empty = self.content.blocks.is_empty();
            let mark = self.mark();
            let node = &nodes[block];
            if !std::mem::take(&mut beside) && !empty {
                if let Some(gap) = self.divides(node, block, y, above) {
                    divided = Some(y + gap);
                    result = Some((Stop::Full, Token::at(block)));
                    break;
                }
            }
            let (placed, next_above) = match node {
                Node::Hidden(_) => {
                    block += 1;
                    continue;
                }
                Node::Paragraph(node) if node.hidden => {
                    block += 1;
                    continue;
                }
                Node::Paragraph(node) => {
                    if let Some(frame) = framed(node, self.frames) {
                        let count = nodes[block..end]
                            .iter()
                            .take_while(|other| {
                                other
                                    .paragraph()
                                    .and_then(|node| framed(node, self.frames))
                                    .is_some_and(|other| other == frame)
                            })
                            .count();
                        self.frame(nodes, block..block + count, &frame, y)?;
                        block += count;
                        beside = true;
                        continue;
                    }
                    let breaks = node.props().page_break_before == Some(true)
                        && from == Inner::Start
                        && self.ends.is_none();
                    if breaks && !(empty && self.page_top) {
                        result = Some((Stop::Page, Token::at(block)));
                        break;
                    }
                    let below = nodes
                        .get(block + 1)
                        .filter(|_| block + 1 < end)
                        .and_then(Node::paragraph);
                    let from = match from {
                        Inner::Text(from) => from,
                        _ => 0,
                    };
                    (
                        self.paragraph(node, block, from, y, above, below)?,
                        Some(node),
                    )
                }
                Node::Table(node) => {
                    let position = node.props.position.clone();
                    let position = position.filter(|_| from == Inner::Start);
                    if let Some(position) = position.filter(|_| !is_plain(self.context)) {
                        self.floating_table(nodes, block, &position, y)?;
                        block += 1;
                        beside = true;
                        continue;
                    }
                    let gap = above.map_or(0.0, |above| above.metrics(self.context).space_after());
                    (self.table(node, block, from, y + gap)?, None)
                }
            };
            match placed {
                Placed::All(bottom) => {
                    self.marks.push(mark);
                    y = bottom;
                    above = next_above;
                    block += 1;
                }
                Placed::Then(stop) => {
                    self.marks.push(mark);
                    result = Some((stop, Token::at(block + 1)));
                    break;
                }
                Placed::Part(token, stop) => {
                    self.marks.push(mark);
                    result = Some((stop, token));
                    break;
                }
                Placed::Nothing => {
                    let next = self.keep_with_next(Token::at(block));
                    result = Some((Stop::Full, next));
                    break;
                }
            }
        }
        let after = above
            .filter(|_| result.is_none())
            .map(|above| above.metrics(self.context))
            .filter(|metrics| !(metrics.after_auto && self.in_table))
            .map_or(0.0, |metrics| metrics.space_after());
        self.content.height = y + after;
        let (stop, next) = result.unwrap_or((Stop::End, Token::at(end)));
        if stop != Stop::End {
            self.content.height = divided.unwrap_or_else(|| self.bottom_of_blocks());
        }
        // The last block may join the one behind it.
        Ok(Flowed {
            content: self.content,
            stop,
            next,
            looked: (block + 2).min(nodes.len() + 1),
        })
    }

    /// Whether a part of an endless page ends in front of a block; then the distance to it.
    fn divides(
        &self,
        node: &Node,
        block: usize,
        y: f64,
        above: Option<&Rc<ParagraphNode>>,
    ) -> Option<f64> {
        let ends = self.ends.as_ref()?;
        if y < ends.least {
            return None;
        }
        let is_end = match (ends.began)(block) {
            Some(is_here) => is_here || y >= ends.most,
            None => y >= ends.usual,
        };
        if !is_end {
            return None;
        }
        let hangs = self.content.floats.iter();
        let hangs = hangs
            .map(|float| float.top + float.height)
            .any(|bottom| bottom > y + NEAR);
        let (left, right) = (self.left, self.left + self.width);
        if hangs || self.exclusions.reach_below(y, left, right) {
            return None;
        }
        match node {
            Node::Paragraph(node) if !node.hidden => {
                let joined = above.is_some_and(|above| joins(above, node));
                (!joined).then(|| self.gap(above, node))
            }
            Node::Table(_) => {
                Some(above.map_or(0.0, |above| above.metrics(self.context).space_after()))
            }
            _ => None,
        }
    }

    fn mark(&self) -> Mark {
        Mark {
            floats: self.content.floats.len(),
            exclusions: self.exclusions.0.len(),
            notes: self.notes.as_ref().map_or(0, |notes| notes.count()),
            own_notes: self.content.notes.len(),
        }
    }

    fn go_back(&mut self, mark: &Mark) {
        self.content.floats.truncate(mark.floats);
        self.exclusions.0.truncate(mark.exclusions);
        self.content.notes.truncate(mark.own_notes);
        if let Some(notes) = &mut self.notes {
            notes.truncate(mark.notes);
        }
    }

    fn bottom_of_blocks(&self) -> f64 {
        let bottoms = self
            .content
            .blocks
            .iter()
            .map(|fragment| match &fragment.kind {
                FragmentKind::Paragraph(paragraph) => paragraph.bottom,
                FragmentKind::Table(table) => table.top + table.height,
            });
        bottoms.fold(self.top, f64::max)
    }

    /// Takes the paragraphs away that have to be on one page with the block that did not fit.
    fn keep_with_next(&mut self, next: Token) -> Token {
        let mut count = self.content.blocks.len();
        while let Some(last) = count.checked_sub(1).map(|last| &self.content.blocks[last]) {
            let keeps = match &last.kind {
                FragmentKind::Paragraph(paragraph) => {
                    paragraph.node.props().keep_next == Some(true) && paragraph.starts()
                }
                FragmentKind::Table(table) => table.keeps_with_next(),
            };
            if !keeps {
                break;
            }
            count -= 1;
        }
        // A chain from the top of the room cannot be together anywhere.
        if count == self.content.blocks.len() || count == 0 {
            return next;
        }
        let block = self.content.blocks[count].block;
        self.content.blocks.truncate(count);
        let marks = self.marks.split_off(count);
        if let Some(mark) = marks.first() {
            self.go_back(mark);
        }
        Token::at(block)
    }

    /// The distance between two paragraphs, or above the first one.
    fn gap(&self, above: Option<&Rc<ParagraphNode>>, node: &Rc<ParagraphNode>) -> f64 {
        let metrics = node.metrics(self.context);
        let Some(above) = above else {
            let first = self.content.blocks.is_empty();
            return match first {
                true if self.soft || metrics.before_auto => 0.0,
                _ => metrics.space_before(),
            };
        };
        let other = above.metrics(self.context);
        let resolver = &self.context.resolver;
        let same_style =
            resolver.paragraph_style(above.props()) == resolver.paragraph_style(node.props());
        let contextual =
            |node: &Rc<ParagraphNode>| same_style && node.props().contextual_spacing == Some(true);
        let before = if contextual(node) {
            0.0
        } else {
            metrics.space_before()
        };
        let after = if contextual(above) {
            0.0
        } else {
            other.space_after()
        };
        if (metrics.before_auto || other.after_auto)
            && above.label.is_some()
            && node.label.is_some()
        {
            return 0.0;
        }
        // The larger of the two distances counts, as on a web page, unless the document says so.
        if self.context.adds_spaces {
            before + after
        } else {
            before.max(after)
        }
    }

    fn paragraph(
        &mut self,
        node: &Rc<ParagraphNode>,
        block: usize,
        from: usize,
        y: f64,
        above: Option<&Rc<ParagraphNode>>,
        below: Option<&Rc<ParagraphNode>>,
    ) -> Result<Placed, Again> {
        let gap = if from > 0 { 0.0 } else { self.gap(above, node) };
        let borders = node.props().borders.as_deref();
        let joins_above = from == 0 && above.is_some_and(|above| joins(above, node));
        let joins_below = below.is_some_and(|below| !below.hidden && joins(node, below));
        let inset = |border: Option<&Border>| {
            border
                .filter(|border| border.is_visible())
                .map_or(0.0, |border| {
                    points(f64::from(border.space)) + crate::units::eighths(border.width())
                })
        };
        let top_inset = match borders {
            Some(borders) if !joins_above => inset(borders.top.as_ref()),
            Some(borders) => inset(borders.between.as_ref()) * 2.0,
            None => 0.0,
        };
        let bottom_inset = borders
            .filter(|_| !joins_below)
            .map_or(0.0, |borders| inset(borders.bottom.as_ref()));
        let box_top = y + gap;
        let text_top = box_top + top_inset;

        let extras = node.extras(self.context, self.live);
        for float in extras
            .floats
            .iter()
            .filter(|float| float.at as usize >= from || from == 0)
        {
            self.float(node, block, float, (y, text_top), from)?;
        }
        let room = Room {
            left: self.left,
            width: self.width,
            top: text_top,
            pitch: self.pitch,
            exclusions: self.exclusions,
            live: self.live,
        };
        let (made, first) = self.lines_from(node, from, &room);
        self.content.uses.join(made.uses);
        let boxes = &made.lines;
        let count = boxes.len();
        let Some(first_box) = boxes.get(first) else {
            return Ok(Placed::All(y));
        };
        let origin = text_top - first_box.top;

        // How many lines fit, with their notes.
        let empty = self.content.blocks.is_empty();
        let mut last = first;
        let mut stop = None;
        let mut note_marks: smallvec::SmallVec<[usize; 8]> = smallvec::SmallVec::new();
        while last < count {
            let line = &boxes[last];
            // Lines beside each other go together.
            let pieces = 1 + boxes[last + 1..]
                .iter()
                .take_while(|line| line.beside)
                .count();
            let end = last + pieces;
            let bottom = origin + line.bottom() - line.below;
            let bottom = if end == count {
                bottom + bottom_inset
            } else {
                bottom
            };
            let must = self.forced && empty && last == first;
            let limit = self.bottom - self.notes.as_ref().map_or(0.0, |notes| notes.height());
            if bottom > limit + NEAR && !must {
                break;
            }
            note_marks.push(
                self.notes
                    .as_ref()
                    .map_or(self.content.notes.len(), |notes| notes.count()),
            );
            let range = line.line.start..boxes[end - 1].line.end;
            let refs: smallvec::SmallVec<[NoteAt; 1]> = extras
                .notes
                .iter()
                .filter(|note| range.contains(&note.at))
                .cloned()
                .collect();
            if !refs.is_empty() {
                match &mut self.notes {
                    Some(notes) => {
                        if !notes.add(self.context, &refs, self.bottom - bottom, must) {
                            note_marks.pop();
                            break;
                        }
                    }
                    None => self.content.notes.extend(refs.iter().cloned()),
                }
            }
            last = end;
            stop = match boxes[end - 1].line.ends {
                _ if self.ends.is_some() => None,
                LineEnd::Break(BreakKind::Page) => Some(Stop::Page),
                LineEnd::Break(BreakKind::Column) => Some(Stop::Column),
                _ => None,
            };
            if stop.is_some() {
                break;
            }
        }
        if stop.is_none() && last < count {
            last = self.split(node, boxes, first, last, empty);
            let index = boxes[first..last]
                .iter()
                .filter(|line| !line.beside)
                .count();
            if let Some(&mark) = note_marks.get(index) {
                match &mut self.notes {
                    Some(notes) => notes.truncate(mark),
                    None => self.content.notes.truncate(mark),
                }
            }
            if last == first {
                self.drop_floats(node);
                return Ok(Placed::Nothing);
            }
        }
        let whole = last == count;
        if !whole {
            // Objects go to the page of the line they are anchored in.
            let (key, end) = (Rc::as_ptr(node) as usize, boxes[last].line.start);
            let later = |float: FloatKey| float.0 == key && float.1 >= end;
            self.content.floats.retain(|float| !later(float.key));
            self.content.loose.retain(|float| !later(float.key));
            self.exclusions.0.retain(|object| !later(object.key));
        }
        let text_bottom = origin + boxes[last - 1].bottom();
        let bottom = text_bottom + if whole { bottom_inset } else { 0.0 };
        if let Some(Fragment {
            kind: FragmentKind::Paragraph(other),
            ..
        }) = self.content.blocks.last_mut()
        {
            if joins_above {
                // The ground of joined paragraphs has no gap.
                other.bottom = box_top;
                other.joins_below = true;
            }
        }
        self.content.blocks.push(Fragment {
            block,
            kind: FragmentKind::Paragraph(ParagraphBox {
                node: node.clone(),
                lines: made.clone(),
                first,
                last,
                left: self.left,
                origin,
                top: box_top,
                bottom,
                joins_above,
                joins_below: false,
            }),
        });
        Ok(match stop {
            Some(stop) if whole => Placed::Then(stop),
            Some(stop) => Placed::Part(
                Token {
                    block,
                    inner: Inner::Text(boxes[last].line.start as usize),
                },
                stop,
            ),
            None if whole => Placed::All(bottom),
            None => Placed::Part(
                Token {
                    block,
                    inner: Inner::Text(boxes[last].line.start as usize),
                },
                Stop::Full,
            ),
        })
    }

    /// The lines of a paragraph, and which of them starts at an offset.
    fn lines_from(
        &self,
        node: &Rc<ParagraphNode>,
        from: usize,
        room: &Room<'_>,
    ) -> (Rc<Lines>, usize) {
        if from > 0 {
            // The lines made for the page before serve here too when the width is the same.
            let all = lines(self.context, node, 0, room);
            let free = !room
                .exclusions
                .reach_below(room.top, room.left, room.left + room.width);
            let found = all
                .lines
                .iter()
                .position(|line| line.line.start as usize == from);
            if let Some(found) = found.filter(|_| free) {
                return (all, found);
            }
            return (lines(self.context, node, from, room), 0);
        }
        (lines(self.context, node, 0, room), 0)
    }

    /// How many lines stay when not all fit: one line alone is not left at either side.
    fn split(
        &self,
        node: &ParagraphNode,
        boxes: &[crate::lines::LineBox],
        first: usize,
        last: usize,
        empty: bool,
    ) -> usize {
        let props = node.props();
        if props.keep_lines == Some(true) && !(empty && self.forced) {
            return first;
        }
        let must = |last: usize| {
            if empty && self.forced {
                last.max(first + 1)
            } else {
                last
            }
        };
        if props.widow_control == Some(false) || boxes.iter().any(|line| line.beside) {
            return must(last);
        }
        let mut last = last;
        // The rest is at least two lines, unless a break follows anyway.
        if boxes.len() - last == 1 && last > first {
            last -= 1;
        }
        // And two lines stay here.
        if last == first + 1 && boxes[first].line.start == 0 {
            last = first;
        }
        must(last)
    }

    fn drop_floats(&mut self, node: &Rc<ParagraphNode>) {
        let key = Rc::as_ptr(node) as usize;
        self.content.floats.retain(|float| float.key.0 != key);
        self.content.loose.retain(|float| float.key.0 != key);
        self.exclusions.0.retain(|object| object.key.0 != key);
    }

    /// Notes a floating object, and asks for another try when it lies on what is placed already.
    fn exclude(
        &mut self,
        exclusion: Option<Exclusion>,
        key: FloatKey,
        y: f64,
    ) -> Result<(f64, f64), Again> {
        let known = self.exclusions.0.iter().position(|known| known.key == key);
        let Some(exclusion) = exclusion else {
            return Ok((0.0, 0.0));
        };
        match known {
            Some(known) => {
                let known = &self.exclusions.0[known];
                if !known.is_near(&exclusion) {
                    if !self.settled {
                        return Err(Again(exclusion));
                    }
                    // The text around it would move the object for ever: it goes where the text
                    // left room for it.
                    return Ok((known.left - exclusion.left, known.top - exclusion.top));
                }
            }
            None => {
                let over = exclusion.top < y - NEAR
                    && exclusion.bottom > self.top
                    && self
                        .content
                        .blocks
                        .iter()
                        .any(|fragment| match &fragment.kind {
                            FragmentKind::Paragraph(paragraph) => {
                                paragraph.bottom > exclusion.top
                                    && paragraph.left < exclusion.right
                                    && paragraph.left + self.width > exclusion.left
                            }
                            FragmentKind::Table(table) => table.top + table.height > exclusion.top,
                        });
                if (over || (self.place.above && exclusion.top < self.top)) && !self.settled {
                    return Err(Again(exclusion));
                }
                self.exclusions.0.push(exclusion);
            }
        }
        Ok((0.0, 0.0))
    }

    /// Places a floating object of a paragraph.
    fn float(
        &mut self,
        node: &Rc<ParagraphNode>,
        block: usize,
        float: &crate::shape::FloatAt,
        (top, text_top): (f64, f64),
        from: usize,
    ) -> Result<(), Again> {
        let Object::Drawing(drawing) = &*float.object else {
            return Ok(());
        };
        let Some(anchor) = drawing.anchor.as_deref() else {
            return Ok(());
        };
        if drawing.hidden || is_plain(self.context) {
            return Ok(());
        }
        let key = (Rc::as_ptr(node) as usize, float.at);
        // The line of the anchor matters only to objects that are placed by it.
        let (mut line_top, mut x) = (text_top, self.left);
        if anchor.vertical.0 == VerticalBase::Line
            || anchor.horizontal.0 == HorizontalBase::Character
        {
            let room = Room {
                left: self.left,
                width: self.width,
                top: text_top,
                pitch: self.pitch,
                exclusions: self.exclusions,
                live: self.live,
            };
            let (made, first) = self.lines_from(node, from, &room);
            let shape = node.shape(self.context, self.live);
            let boxes = &made.lines[first..];
            let on = boxes
                .iter()
                .rfind(|line| line.line.start <= float.at)
                .or(boxes.first());
            if let Some(line) = on {
                line_top = text_top + line.top - boxes[0].top;
                x = self.left
                    + line.left
                    + shape.text.position(&line.line, float.at as usize, false);
            }
        }
        let column = (self.left, self.left + self.width);
        if self.place.cell && !anchor.in_cell {
            self.content.loose.push(Loose {
                key,
                object: float.object.clone(),
                column,
                tops: (top, line_top),
                x,
            });
            return Ok(());
        }
        let (place, exclusion) = objects::settle(
            self.context,
            drawing,
            anchor,
            self.place,
            column,
            (top, line_top),
            x,
            key,
        );
        let moved = self.exclude(exclusion, key, text_top)?;
        self.content.floats.push(FloatBox {
            key,
            block,
            left: place.left + moved.0,
            top: place.top + moved.1,
            width: place.width,
            height: place.height,
            behind: anchor.behind_text,
            order: anchor.order,
            turn: self.place.turn,
            content: FloatContent::Drawing(float.object.clone()),
        });
        Ok(())
    }

    /// Places the objects of cells that are placed by the page. `table` is the room of the table
    /// around them, which does not give way to its own objects.
    fn loose(
        &mut self,
        block: usize,
        loose: impl IntoIterator<Item = (Loose, f64, f64)>,
        table: (f64, f64, f64, f64),
        y: f64,
    ) -> Result<(), Again> {
        for (mut float, x, top) in loose {
            float.column = (float.column.0 + x, float.column.1 + x);
            float.tops = (float.tops.0 + top, float.tops.1 + top);
            float.x += x;
            if self.place.cell {
                self.content.loose.push(float);
                continue;
            }
            let Object::Drawing(drawing) = &*float.object else {
                continue;
            };
            let Some(anchor) = drawing.anchor.as_deref() else {
                continue;
            };
            let (place, exclusion) = objects::settle(
                self.context,
                drawing,
                anchor,
                self.place,
                float.column,
                float.tops,
                float.x,
                float.key,
            );
            let exclusion = exclusion.filter(|room| {
                let (left, top, right, bottom) = table;
                room.right <= left || room.left >= right || room.bottom <= top || room.top >= bottom
            });
            let moved = self.exclude(exclusion, float.key, y)?;
            self.content.floats.push(FloatBox {
                key: float.key,
                block,
                left: place.left + moved.0,
                top: place.top + moved.1,
                width: place.width,
                height: place.height,
                behind: anchor.behind_text,
                order: anchor.order,
                turn: self.place.turn,
                content: FloatContent::Drawing(float.object.clone()),
            });
        }
        Ok(())
    }

    /// Places paragraphs in a frame, or a large first letter.
    fn frame(
        &mut self,
        nodes: &[Node],
        range: std::ops::Range<usize>,
        frame: &Arc<Frame>,
        y: f64,
    ) -> Result<(), Again> {
        let Some(first) = nodes[range.start].paragraph() else {
            return Ok(());
        };
        let drop_cap = frame.drop_cap.filter(|kind| *kind != DropCap::None);
        let mut width = frame.width.map(twips);
        if width.is_none() {
            let widest = nodes[range.clone()]
                .iter()
                .filter_map(Node::paragraph)
                .map(|node| crate::lines::widths(self.context, node, self.live).1)
                .fold(0.0, f64::max);
            width = Some((widest + 0.5).min(self.width));
        }
        let width = width.unwrap_or(self.width);
        let content = self.beside(nodes, range.clone(), width)?;
        let mut height = content.height;
        match (frame.height.map(twips), frame.height_rule) {
            (Some(exact), Some(LineRule::Exact)) => height = exact,
            (Some(least), _) => height = height.max(least),
            _ => {}
        }
        let space = twips(frame.horizontal_space.unwrap_or(0));
        let (left, top) = if let Some(kind) = drop_cap {
            let left = if kind == DropCap::Margin {
                self.left - width - space
            } else {
                self.left
            };
            (left, y)
        } else {
            let (anchor_x, anchor_y) = (
                frame.horizontal_anchor.unwrap_or(HorizontalAnchor::Text),
                frame.vertical_anchor.unwrap_or(VerticalAnchor::Text),
            );
            self.place.fixed(
                (anchor_x, frame.x.map(twips), frame.x_align),
                (anchor_y, frame.y.map(twips), frame.y_align),
                (width, height),
                (self.left, self.left + self.width),
                y,
            )
        };
        let key = (Rc::as_ptr(first) as usize, u32::MAX);
        let beside = !matches!(frame.wrap, Some(FrameWrap::NotBeside | FrameWrap::None));
        let vertical_space = twips(frame.vertical_space.unwrap_or(0));
        let exclusion = Exclusion {
            key,
            left: left - space,
            top: top - vertical_space,
            right: left + width + space,
            bottom: top + height + vertical_space - if drop_cap.is_some() { 1.0 } else { 0.0 },
            side: beside.then_some(WrapSide::Both),
            contour: None,
        };
        self.exclude(Some(exclusion), key, y)?;
        let loose: Vec<_> = content
            .loose
            .iter()
            .map(|float| (float.clone(), left, top))
            .collect();
        self.loose(
            range.start,
            loose,
            (left, top, left + width, top + height),
            y,
        )?;
        self.push_blocks(key, range.start, content, (left, top, width, height));
        Ok(())
    }

    fn floating_table(
        &mut self,
        nodes: &[Node],
        block: usize,
        position: &TablePosition,
        y: f64,
    ) -> Result<(), Again> {
        let Node::Table(node) = &nodes[block] else {
            return Ok(());
        };
        let grid = node.grid(self.context, self.width, self.live);
        let width = grid.width();
        let content = self.beside(nodes, block..block + 1, self.width)?;
        let height = content.height;
        let shift = content
            .blocks
            .first()
            .map_or(0.0, |fragment| match &fragment.kind {
                FragmentKind::Table(table) => table.left,
                FragmentKind::Paragraph(_) => 0.0,
            });
        let (left, top) = self.place.fixed(
            (
                position.horizontal_anchor.unwrap_or(HorizontalAnchor::Text),
                position.x.map(twips),
                position.x_align,
            ),
            (
                position.vertical_anchor.unwrap_or(VerticalAnchor::Margin),
                position.y.map(twips),
                position.y_align,
            ),
            (width, height),
            (self.left, self.left + self.width),
            y,
        );
        let key = (Rc::as_ptr(node) as usize, 0);
        let exclusion = Exclusion {
            key,
            left: left - twips(position.left_space),
            top: top - twips(position.top_space),
            right: left + width + twips(position.right_space),
            bottom: top + height + twips(position.bottom_space),
            side: Some(WrapSide::Both),
            contour: None,
        };
        self.exclude(Some(exclusion), key, y)?;
        let loose: Vec<_> = content
            .loose
            .iter()
            .map(|float| (float.clone(), left - shift, top))
            .collect();
        self.loose(block, loose, (left, top, left + width, top + height), y)?;
        self.push_blocks(key, block, content, (left - shift, top, width, height));
        Ok(())
    }

    /// Lays out blocks that leave the column, from the corner of their own room.
    fn beside(
        &mut self,
        nodes: &[Node],
        range: std::ops::Range<usize>,
        width: f64,
    ) -> Result<Content, Again> {
        // The same blocks without their frame: they stand alone in the room.
        let place = Place::cell(width);
        let inner: Vec<Node> = nodes[range.clone()].to_vec();
        let mut exclusions = Exclusions::default();
        let mut flow = Flow::new(
            self.context,
            self.live,
            &place,
            &mut exclusions,
            (0.0, width),
            (0.0, f64::INFINITY),
        );
        flow.settled = true;
        let mut y = 0.0;
        let mut above: Option<&Rc<ParagraphNode>> = None;
        for (index, node) in inner.iter().enumerate() {
            let block = range.start + index;
            match node {
                Node::Paragraph(node) => {
                    let below = inner.get(index + 1).and_then(Node::paragraph);
                    if let Placed::All(bottom) = flow.paragraph(node, block, 0, y, above, below)? {
                        y = bottom;
                    }
                    above = Some(node);
                }
                Node::Table(node) => {
                    if let Placed::All(bottom) = flow.table(node, block, Inner::Start, y)? {
                        y = bottom;
                    }
                }
                Node::Hidden(_) => {}
            }
        }
        flow.content.height = y;
        let content = flow.content;
        self.content.uses.join(content.uses);
        self.content.notes.extend(content.notes.iter().cloned());
        Ok(content)
    }

    fn push_blocks(
        &mut self,
        key: FloatKey,
        block: usize,
        content: Content,
        rect: (f64, f64, f64, f64),
    ) {
        self.content.floats.push(FloatBox {
            key,
            block,
            left: rect.0,
            top: rect.1,
            width: rect.2,
            height: rect.3,
            behind: false,
            order: 0,
            turn: None,
            content: FloatContent::Blocks(Rc::new(content)),
        });
    }

    fn table(
        &mut self,
        node: &Rc<crate::node::TableNode>,
        block: usize,
        from: Inner,
        y: f64,
    ) -> Result<Placed, Again> {
        let from = match from {
            Inner::Rows(token) => Some(token),
            _ => None,
        };
        let grid = node.grid(self.context, self.width, self.live);
        let mut top = y;
        // A table does not run around floating objects: it starts below them.
        let (left, right) = (self.left + grid.left, self.left + grid.left + grid.width());
        while let Some(next) = self.exclusions.0.iter().find_map(|object| {
            let meets = object.top <= top + 1.0
                && object.bottom > top + NEAR
                && object.left < right
                && object.right > left;
            meets.then_some(object.bottom)
        }) {
            top = next;
        }
        let empty = self.content.blocks.is_empty();
        let mut build = crate::table::Build {
            context: self.context,
            live: self.live,
            node,
            grid: &grid,
            left: self.left,
            top,
            bottom: self.bottom,
            notes: self.notes.as_deref_mut(),
            own_notes: &mut self.content.notes,
            uses: &mut self.content.uses,
            forced: self.forced && empty,
        };
        let (table, next) = build.run(from)?;
        let Some(table) = table else {
            return Ok(Placed::Nothing);
        };
        let bottom = table.top + table.height;
        let loose: Vec<_> = table
            .cells
            .iter()
            .filter(|cell| cell.turns == 0)
            .flat_map(|cell| {
                let x = table.left + cell.left + cell.inner_left;
                let top = table.top + cell.top + cell.inner_top;
                cell.content
                    .loose
                    .iter()
                    .map(move |float| (float.clone(), x, top))
            })
            .collect();
        if !loose.is_empty() {
            let room = (table.left, table.top, table.left + table.width, bottom);
            self.loose(block, loose, room, table.top)?;
        }
        self.content.blocks.push(Fragment {
            block,
            kind: FragmentKind::Table(Rc::new(table)),
        });
        Ok(match next {
            None => Placed::All(bottom),
            Some(token) => Placed::Part(
                Token {
                    block,
                    inner: Inner::Rows(Rc::new(token)),
                },
                Stop::Full,
            ),
        })
    }
}

/// The frame of a paragraph that is taken out of the text.
fn framed(node: &Rc<ParagraphNode>, frames: bool) -> Option<Arc<Frame>> {
    let frame = node.props().frame.as_ref()?;
    // A frame can also stand in the text, where it is a paragraph like the others. In a table
    // with text around it the paragraphs repeat the place of the table as their frame.
    let drop_cap = frame.drop_cap.is_some_and(|kind| kind != DropCap::None);
    let stands = frame.y_align == Some(AnchorAlign::Inline) || (!frames && !drop_cap);
    (!stands).then(|| frame.clone())
}

/// Whether two paragraphs share one box of borders and ground.
fn joins(above: &ParagraphNode, below: &ParagraphNode) -> bool {
    let (one, other) = (above.props(), below.props());
    (one.borders.is_some() || one.shading.is_some())
        && one.borders == other.borders
        && one.shading == other.shading
        && one.indent_start == other.indent_start
        && one.indent_end == other.indent_end
        && one.frame == other.frame
}
