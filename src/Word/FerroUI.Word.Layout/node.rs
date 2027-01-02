//! The blocks of a story with what was found out about them: effective formatting, numbers of
//! lists and notes, glyphs, lines. A node lives as long as its block, its formatting and its
//! numbers stay the same, so an edit computes only what it changed.

use crate::context::{Context, Markup, Options};
use crate::lines::{Lines, Metrics};
use crate::math::has_wide_equation;
use crate::shape::{FloatAt, Live, NoteAt, Shape};
use crate::table::Grid;
use ferroui_word_model::resolve::{label, CellFormat, CellPlace, ListCounters, ParagraphFormat};
use ferroui_word_model::*;
use smallvec::SmallVec;
use std::cell::{Cell as StdCell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

pub(crate) enum Node {
    Paragraph(Rc<ParagraphNode>),
    Table(Rc<TableNode>),
    /// A block that is not shown.
    Hidden(Arc<Block>),
}

impl Node {
    pub fn paragraph(&self) -> Option<&Rc<ParagraphNode>> {
        match self {
            Self::Paragraph(node) => Some(node),
            _ => None,
        }
    }

    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Paragraph(one), Self::Paragraph(other)) => Rc::ptr_eq(one, other),
            (Self::Table(one), Self::Table(other)) => Rc::ptr_eq(one, other),
            (Self::Hidden(one), Self::Hidden(other)) => Arc::ptr_eq(one, other),
            _ => false,
        }
    }
}

impl Clone for Node {
    fn clone(&self) -> Self {
        match self {
            Self::Paragraph(node) => Self::Paragraph(node.clone()),
            Self::Table(node) => Self::Table(node.clone()),
            Self::Hidden(block) => Self::Hidden(block.clone()),
        }
    }
}

/// The number in front of a paragraph of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Label {
    pub text: Rc<str>,
    pub list: i32,
    pub level: u8,
}

/// A field whose end has not come yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct OpenField {
    /// The result has begun.
    pub result: bool,
    /// The code so far.
    pub code: String,
}

pub(crate) struct ParagraphNode {
    pub block: Arc<Block>,
    pub format: Arc<ParagraphFormat>,
    pub label: Option<Label>,
    /// The fields the paragraph begins in.
    pub fields: Rc<[OpenField]>,
    /// The numbers of the notes the paragraph refers to, and of the note it is in. Those that begin
    /// again on every page are known when the page is filled.
    pub notes: RefCell<SmallVec<[Str; 1]>>,
    /// Nothing of the paragraph is shown.
    pub hidden: bool,
    /// How deep the paragraph is indented in an outline.
    depth: Option<u8>,
    /// The lines go from top to bottom, with upright East Asian text.
    pub upright: bool,
    pub metrics: OnceCell<Metrics>,
    pub shape: RefCell<Option<Rc<Shape>>>,
    pub lines: RefCell<SmallVec<[Rc<Lines>; 1]>>,
    /// The widths of the widest word and of the whole text on one line.
    pub widths: StdCell<Option<(f32, f32)>>,
    pub extras: RefCell<Option<Rc<Extras>>>,
    /// The text as it is read aloud.
    pub reading: RefCell<Option<Rc<crate::reading::Reading>>>,
    /// When the glyphs were used last.
    pub touched: StdCell<u64>,
    /// A shape in a line can have the height of its text.
    fitted: bool,
    /// The paragraph has equations on lines of their own.
    wide: bool,
    /// The width they have at the moment, or 0 for what they need.
    room: StdCell<f64>,
}

/// What a paragraph brings to its page beside text.
#[derive(Default)]
pub(crate) struct Extras {
    pub notes: SmallVec<[NoteAt; 1]>,
    pub floats: SmallVec<[FloatAt; 1]>,
}

impl ParagraphNode {
    pub fn paragraph(&self) -> &Paragraph {
        match &*self.block {
            Block::Paragraph(paragraph) => paragraph,
            _ => unreachable!("a paragraph node has a paragraph"),
        }
    }

    pub fn props(&self) -> &ParagraphProps {
        &self.format.props
    }

    /// Whether the outline shows only the first line of the paragraph.
    pub fn has_one_line(&self, context: &Context) -> bool {
        let outline = context.options.outline;
        self.depth.is_some()
            && outline.is_some_and(|outline| outline.first_lines)
            && heading_level(&self.format).is_none()
    }

    /// Drops the glyphs. The lines stay.
    pub fn forget(&self) {
        *self.shape.borrow_mut() = None;
    }

    /// Gives footnotes other numbers, which are those of `number` by their stories. Returns whether
    /// any is another one now.
    fn renumber(&self, number: &dyn Fn(StoryId) -> Option<Str>) -> bool {
        let mut notes = self.notes.borrow_mut();
        if notes.is_empty() {
            return false;
        }
        let mut is_changed = false;
        let marks = self.paragraph().runs.iter().filter_map(|run| {
            let object = run.content.object()?;
            matches!(**object, Object::Note { .. } | Object::NoteNumber { .. }).then_some(object)
        });
        for (mark, known) in marks.zip(notes.iter_mut()) {
            let Object::Note {
                endnote: false,
                custom_mark: false,
                story,
                ..
            } = **mark
            else {
                continue;
            };
            // A note that was removed has no number.
            let new = number(story).filter(|new| !known.is_empty() && new != known);
            if let Some(new) = new {
                *known = new;
                is_changed = true;
            }
        }
        if is_changed {
            self.forget();
            self.lines.borrow_mut().clear();
            self.widths.set(None);
            *self.extras.borrow_mut() = None;
            *self.reading.borrow_mut() = None;
        }
        is_changed
    }
}

pub(crate) struct TableNode {
    pub block: Arc<Block>,
    pub props: TableProps,
    pub rows: Vec<Rc<RowNode>>,
    pub columns: usize,
    /// The widths of the columns for a width of the page.
    pub grid: RefCell<Option<(f64, Rc<Grid>)>>,
}

impl TableNode {
    pub fn table(&self) -> &Table {
        match &*self.block {
            Block::Table(table) => table,
            _ => unreachable!("a table node has a table"),
        }
    }
}

pub(crate) struct RowNode {
    pub row: Arc<Row>,
    /// The properties with those of the table style.
    pub props: RowProps,
    pub cells: Vec<Rc<CellNode>>,
    /// The place of the row as far as the table style looks at it.
    class: (bool, bool, usize),
    /// The row has numbers, so it can change without an edit.
    numbered: bool,
}

impl RowNode {
    /// The mark of the row is hidden and so is all text in it: the row takes no room.
    pub fn is_hidden(&self) -> bool {
        self.props.hidden == Some(true)
            && self
                .cells
                .iter()
                .flat_map(|cell| &cell.nodes)
                .all(|node| match node {
                    Node::Paragraph(node) => node.hidden,
                    Node::Table(table) => table.rows.iter().all(|row| row.is_hidden()),
                    Node::Hidden(_) => true,
                })
    }
}

pub(crate) struct CellNode {
    pub cell: Arc<Cell>,
    pub format: Arc<CellFormat>,
    /// The properties with those of the table style.
    pub props: CellProps,
    /// The columns of the grid the cell covers.
    pub column: usize,
    pub span: usize,
    pub nodes: Vec<Node>,
    /// The content in a width.
    pub content: RefCell<Option<(f64, Rc<crate::flow::Content>)>>,
    pub widths: StdCell<Option<(f32, f32)>>,
}

/// Gives the footnotes in some nodes other numbers, by their stories.
pub(crate) fn renumber(nodes: &[Node], number: &dyn Fn(StoryId) -> Option<Str>) -> bool {
    let mut is_changed = false;
    for node in nodes {
        match node {
            Node::Paragraph(node) => is_changed |= node.renumber(number),
            Node::Table(table) => {
                let mut is_other = false;
                for cell in table.rows.iter().flat_map(|row| &row.cells) {
                    if renumber(&cell.nodes, number) {
                        *cell.content.borrow_mut() = None;
                        cell.widths.set(None);
                        is_other = true;
                    }
                }
                if is_other {
                    *table.grid.borrow_mut() = None;
                }
                is_changed |= is_other;
            }
            Node::Hidden(_) => {}
        }
    }
    is_changed
}

/// A section with what it takes from those before it.
#[derive(Clone, Debug)]
pub(crate) struct Section {
    pub props: Arc<SectionProps>,
    /// The nodes of the section.
    pub nodes: std::ops::Range<usize>,
    /// The headers and the footers by the kind of the page.
    pub headers: [[Option<StoryId>; 3]; 2],
    /// Where its notes stand and how they are numbered: footnotes, endnotes.
    pub notes: [NoteProps; 2],
}

impl Section {
    pub fn header(&self, footer: bool, kind: PageKind) -> Option<StoryId> {
        self.headers[usize::from(footer)][kind as usize]
    }
}

/// What the numbers of a block depend on: everything before it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct State {
    counters: ListCounters,
    notes: [i32; 2],
    fields: Vec<OpenField>,
    /// The level of a folded heading, whose text is hidden.
    fold: Option<u8>,
    /// The level of the last heading, for an outline.
    heading: u8,
    /// A bit for the level of each heading that the next paragraph is under.
    above: u16,
    /// Those of them that are unfolded where the outline shows only some levels.
    open: u16,
}

/// A story with its nodes.
#[derive(Default)]
pub(crate) struct Outline {
    source: Option<Arc<Story>>,
    pub nodes: Vec<Node>,
    /// What came before each node, and before the end.
    states: Vec<Rc<State>>,
    pub sections: Vec<Section>,
}

/// What of an outline is as it was: this many nodes at the start, and all from `after` on, which
/// were at `after - moved` before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Kept {
    pub before: usize,
    pub after: usize,
    pub moved: isize,
}

impl Kept {
    const NOTHING: Self = Self {
        before: 0,
        after: usize::MAX,
        moved: 0,
    };
}

impl Outline {
    pub fn is_of(&self, story: &Arc<Story>) -> bool {
        self.source
            .as_ref()
            .is_some_and(|source| Arc::ptr_eq(source, story))
    }

    /// Brings the nodes up to date with a story. `fresh` says that nothing of them can stay:
    /// the styles or the lists changed.
    pub fn update(
        &mut self,
        context: &Context,
        story: &Arc<Story>,
        note: Option<&Str>,
        fresh: bool,
    ) -> Kept {
        if fresh {
            *self = Self::default();
        }
        if self.is_of(story) {
            let end = self.nodes.len();
            return Kept {
                before: end,
                after: end,
                moved: 0,
            };
        }
        let body = story.kind == StoryKind::Body;
        let sections = if body {
            sections(&context.document)
        } else {
            Vec::new()
        };
        let direction = |section: &Section| section.props.text_direction;
        if !self
            .sections
            .iter()
            .map(direction)
            .eq(sections.iter().map(direction))
        {
            // The glyphs of a text from top to bottom are others.
            *self = Self::default();
        }
        let new = &story.blocks;
        let old = self
            .source
            .take()
            .map(|story| story.blocks.clone())
            .unwrap_or_default();
        let same_sections = self.sections.len() == sections.len()
            && self
                .sections
                .iter()
                .zip(&sections)
                .all(|(one, other)| one.notes == other.notes);
        let limit = if same_sections {
            new.len().min(old.len())
        } else {
            0
        };
        let before = new
            .iter()
            .zip(&old)
            .take(limit)
            .take_while(|(new, old)| Arc::ptr_eq(new, old))
            .count();
        let most = limit - before;
        let behind = new
            .iter()
            .rev()
            .zip(old.iter().rev())
            .take(most)
            .take_while(|(new, old)| Arc::ptr_eq(new, old))
            .count();
        let mut old_nodes = std::mem::take(&mut self.nodes);
        let mut old_states = std::mem::take(&mut self.states);
        let tail = old.len() - behind;
        let tail_nodes = old_nodes.split_off(tail);
        let changed = old_nodes.split_off(before);
        if old_states.is_empty() {
            old_states.push(Rc::default());
        }
        let tail_states = old_states.split_off(tail);
        let state = old_states.get(before).unwrap_or(&tail_states[0]).clone();
        old_states.truncate(before);

        let mut builder = Builder {
            context,
            note,
            sections: &sections,
            section: sections.partition_point(|section| section.nodes.end <= before),
            state,
            cell_upright: None,
        };
        let mut nodes = old_nodes;
        let mut states = old_states;
        for (index, block) in new[before..new.len() - behind].iter().enumerate() {
            builder.enter(before + index);
            states.push(builder.state.clone());
            nodes.push(builder.node(block, changed.get(index), None));
        }
        let mut after = nodes.len();
        for (index, node) in tail_nodes.iter().enumerate() {
            let at = nodes.len();
            builder.enter(at);
            if builder.state == tail_states[index] {
                nodes.extend_from_slice(&tail_nodes[index..]);
                states.extend_from_slice(&tail_states[index..tail_nodes.len()]);
                builder.state = tail_states[tail_nodes.len()].clone();
                break;
            }
            // The numbers before the block changed, and so can those in it.
            states.push(builder.state.clone());
            let renewed = builder.node(&new[at], Some(node), None);
            if !renewed.same(node) {
                after = at + 1;
            }
            nodes.push(renewed);
        }
        states.push(builder.state);
        self.nodes = nodes;
        self.states = states;
        self.sections = sections;
        self.source = Some(story.clone());
        if before == 0 && old.is_empty() {
            return Kept::NOTHING;
        }
        Kept {
            before,
            after,
            moved: new.len() as isize - old.len() as isize,
        }
    }
}

impl Section {
    /// Whether the footnotes have numbers that begin again on every page.
    pub fn numbers_by_page(&self) -> bool {
        self.notes[0].restart == Some(NoteRestart::EachPage)
    }

    /// The number of a footnote, counted from 0.
    pub fn note_number(&self, endnote: bool, index: i32) -> Str {
        let props = self.notes[usize::from(endnote)];
        let usual = if endnote {
            NumberFormat::LowerRoman
        } else {
            NumberFormat::Decimal
        };
        let number = props.start.unwrap_or(1) + index;
        numbers::format(number, props.format.unwrap_or(usual), None, None).into()
    }
}

/// The sections of the body.
fn sections(document: &Document) -> Vec<Section> {
    let settings = &document.settings;
    let usual = [settings.notes(false), settings.notes(true)];
    let mut start = 0;
    let mut headers = [[None; 3]; 2];
    let mut sections: Vec<Section> = Vec::new();
    for (last, props) in document.sections() {
        for footer in [false, true] {
            for kind in [PageKind::Default, PageKind::First, PageKind::Even] {
                if let Some(story) = props.header(footer, kind) {
                    headers[usize::from(footer)][kind as usize] = Some(story);
                }
            }
        }
        let end = (last + 1).max(start);
        let note = |own: Option<NoteProps>, usual: NoteProps| {
            let own = own.unwrap_or_default();
            NoteProps {
                position: own.position.or(usual.position),
                format: own.format.or(usual.format),
                start: own.start.or(usual.start),
                restart: own.restart.or(usual.restart),
            }
        };
        sections.push(Section {
            notes: [
                note(props.footnotes, usual[0]),
                note(props.endnotes, usual[1]),
            ],
            props,
            nodes: start..end,
            headers,
        });
        start = end;
    }
    sections
}

struct Builder<'c> {
    context: &'c Context,
    /// The number of the note the story is.
    note: Option<&'c Str>,
    sections: &'c [Section],
    section: usize,
    state: Rc<State>,
    /// The lines go from top to bottom in the cell that is made.
    cell_upright: Option<bool>,
}

/// Whether what is in these elements is not shown.
pub(crate) fn is_removed(options: &Options, wrap: Option<&Arc<Wrap>>) -> bool {
    let mut revisions = Wrap::revisions(wrap);
    match options.markup {
        Markup::All => false,
        Markup::Final => revisions.any(|revision| revision.kind.removes()),
        Markup::Original => revisions.any(|revision| !revision.kind.removes()),
    }
}

impl Builder<'_> {
    /// Notes the start of a top-level block, which can be in the next section.
    fn enter(&mut self, index: usize) {
        while self
            .sections
            .get(self.section)
            .is_some_and(|section| section.nodes.end <= index)
        {
            self.section += 1;
            let Some(section) = self.sections.get(self.section) else {
                return;
            };
            for (kind, notes) in section.notes.iter().enumerate() {
                if notes.restart == Some(NoteRestart::EachSection) && self.state.notes[kind] != 0 {
                    Rc::make_mut(&mut self.state).notes[kind] = 0;
                }
            }
        }
    }

    fn node(
        &mut self,
        block: &Arc<Block>,
        old: Option<&Node>,
        cell: Option<&Arc<CellFormat>>,
    ) -> Node {
        let is_folded = cell.is_none() && self.state.fold.is_some();
        match &**block {
            Block::Paragraph(paragraph) => {
                let old = old.and_then(Node::paragraph);
                Node::Paragraph(self.paragraph(block, paragraph, old, cell))
            }
            Block::Table(table) if is_folded || cell.is_none() && self.hides_text() => {
                // The numbers in it count.
                self.table(block, table, None);
                Node::Hidden(block.clone())
            }
            Block::Table(table) if table.rows.is_empty() => Node::Hidden(block.clone()),
            Block::Table(table) => {
                let old = match old {
                    Some(Node::Table(old)) => Some(old),
                    _ => None,
                };
                Node::Table(self.table(block, table, old))
            }
            Block::Other(_) => Node::Hidden(block.clone()),
        }
    }

    fn nodes(&mut self, blocks: &[Arc<Block>], old: &[Node], cell: &Arc<CellFormat>) -> Vec<Node> {
        // The blocks at the end keep their nodes when one was added before them.
        let moved = old.len() as isize - blocks.len() as isize;
        let found = |index: usize, block: &Arc<Block>| {
            let is_of = |node: &&Node| match node {
                Node::Paragraph(node) => Arc::ptr_eq(&node.block, block),
                Node::Table(node) => Arc::ptr_eq(&node.block, block),
                Node::Hidden(known) => Arc::ptr_eq(known, block),
            };
            let same = old.get(index);
            let other = index
                .checked_add_signed(moved)
                .and_then(|index| old.get(index));
            same.filter(is_of).or(other.filter(is_of)).or(same)
        };
        blocks
            .iter()
            .enumerate()
            .map(|(index, block)| self.node(block, found(index, block), Some(cell)))
            .collect()
    }

    /// Whether text at this place is hidden, because only headings are shown.
    fn hides_text(&self) -> bool {
        let outline = self.context.options.outline;
        !self.sections.is_empty()
            && outline.is_some_and(|outline| outline.level.is_some())
            && !self.is_under_open(u16::MAX)
    }

    /// Whether the nearest heading above, of those with these levels, is unfolded.
    fn is_under_open(&self, levels: u16) -> bool {
        let above = self.state.above & levels;
        above != 0 && self.state.open & (1 << above.ilog2()) != 0
    }

    /// Notes a block of the body among the headings before it. Returns whether it is hidden, and
    /// how deep it is in an outline.
    fn fold(&mut self, paragraph: &Paragraph, format: &ParagraphFormat) -> (bool, Option<u8>) {
        let outline = self.context.options.outline;
        let level = heading_level(format);
        let Some(level) = level else {
            let is_hidden = self.state.fold.is_some() || self.hides_text();
            return (is_hidden, outline.map(|_| self.state.heading));
        };
        let most = outline.and_then(|outline| outline.level);
        let (bit, higher) = (1 << level, (1 << level) - 1);
        let is_deep = most.is_some_and(|most| level > most) && !self.is_under_open(higher);
        let is_folded = match most {
            Some(_) => paragraph.folded == Some(true),
            None => paragraph.is_folded(),
        };
        let is_open = most.is_some() && !is_deep && paragraph.folded == Some(false);
        let fold = self.state.fold.filter(|fold| *fold < level);
        let state = State {
            fold: fold.or(is_folded.then_some(level)),
            heading: outline.map_or(0, |_| level),
            above: self.state.above & higher | bit,
            open: self.state.open & higher | if is_open { bit } else { 0 },
            ..(*self.state).clone()
        };
        if state != *self.state {
            self.state = Rc::new(state);
        }
        (fold.is_some() || is_deep, outline.map(|_| level - 1))
    }

    fn paragraph(
        &mut self,
        block: &Arc<Block>,
        paragraph: &Paragraph,
        old: Option<&Rc<ParagraphNode>>,
        cell: Option<&Arc<CellFormat>>,
    ) -> Rc<ParagraphNode> {
        let context = self.context;
        let mut format = match old {
            // The format keeps the one of the cell, so an equal format was made for the same cell.
            Some(old)
                if Arc::ptr_eq(&old.block, block)
                    && format_is_for(&old.format, cell)
                    && old.depth.is_none() =>
            {
                old.format.clone()
            }
            _ => context.resolver.paragraph(&paragraph.props, cell),
        };
        let is_top = cell.is_none() && !self.sections.is_empty();
        let (folded, depth) = match is_top {
            true => self.fold(paragraph, &format),
            false => (false, None),
        };
        if let (Some(depth), Some(outline)) = (depth, context.options.outline) {
            format = context.resolver.outlined(&format, depth, outline.plain);
        }
        let options = &context.options;
        let fields: Rc<[OpenField]> = match old {
            Some(old) if *old.fields == *self.state.fields => old.fields.clone(),
            _ => self.state.fields.as_slice().into(),
        };
        let removed = is_removed(options, paragraph.wrap.as_ref());
        let label = format.list.filter(|_| !removed).and_then(|(list, level)| {
            let state = Rc::make_mut(&mut self.state);
            let numbers = state.counters.count(&context.resolver, list, level)?;
            let text = label(&context.resolver, list, level, &numbers);
            (!text.is_empty()).then(|| Label {
                text: text.into(),
                list,
                level,
            })
        });
        let mut notes: SmallVec<[Str; 1]> = SmallVec::new();
        let mut visible = false;
        for (start, run) in paragraph.spans() {
            match &run.content {
                Content::Object(object) => match &**object {
                    Object::Note {
                        endnote,
                        custom_mark,
                        ..
                    } => {
                        if is_removed(options, run.wrap.as_ref()) {
                            notes.push(Str::default());
                        } else {
                            notes.push(self.next_note(*endnote, *custom_mark));
                        }
                        visible = true;
                    }
                    Object::NoteNumber { .. } => {
                        notes.push(self.note.cloned().unwrap_or_default());
                        visible = true;
                    }
                    Object::FieldBegin(_) => {
                        Rc::make_mut(&mut self.state)
                            .fields
                            .push(OpenField::default());
                    }
                    Object::FieldSeparator => {
                        if let Some(field) = Rc::make_mut(&mut self.state).fields.last_mut() {
                            field.result = true;
                        }
                    }
                    Object::FieldEnd => {
                        Rc::make_mut(&mut self.state).fields.pop();
                    }
                    Object::Comment { .. } | Object::CommentNumber | Object::Other(_) => {}
                    _ => visible = true,
                },
                Content::Code => {
                    if let Some(field) = Rc::make_mut(&mut self.state).fields.last_mut() {
                        let text = &paragraph.text[start..start + run.length as usize];
                        field.code.push_str(&String::from_utf16_lossy(text));
                    }
                }
                Content::Text => {
                    visible |= options.hidden_text || run.props.vanish != Some(true);
                }
            }
        }
        // A paragraph goes with its mark when nothing is left in it.
        let mark_hidden = !options.hidden_text && paragraph.mark.vanish == Some(true);
        let hidden = folded || removed || (!visible && mark_hidden && paragraph.section.is_none());
        let upright = self.cell_upright.unwrap_or_else(|| {
            let section = self.sections.get(self.section);
            section.is_some_and(|section| is_upright(section.props.text_direction, true))
        });
        if let Some(old) = old {
            let known = old.notes.borrow();
            if self.numbers_by_page() && known.len() == notes.len() {
                // Most often they stay on their pages.
                let pairs = notes.iter_mut().zip(known.iter());
                for (new, known) in pairs.filter(|(new, _)| !new.is_empty()) {
                    *new = known.clone();
                }
            }
            drop(known);
            let same = Arc::ptr_eq(&old.block, block)
                && Arc::ptr_eq(&old.format, &format)
                && old.label == label
                && old.fields == fields
                && *old.notes.borrow() == notes
                && old.hidden == hidden
                && old.upright == upright;
            if same {
                return old.clone();
            }
        }
        Rc::new(ParagraphNode {
            block: block.clone(),
            format,
            label,
            fields,
            notes: RefCell::new(notes),
            hidden,
            depth,
            upright,
            metrics: OnceCell::new(),
            shape: RefCell::default(),
            lines: RefCell::default(),
            widths: StdCell::new(None),
            extras: RefCell::default(),
            reading: RefCell::default(),
            touched: StdCell::new(0),
            fitted: has_fitted(paragraph),
            wide: has_wide_equation(paragraph),
            room: StdCell::new(0.0),
        })
    }

    fn next_note(&mut self, endnote: bool, custom_mark: bool) -> Str {
        if custom_mark {
            return Str::default();
        }
        let kind = usize::from(endnote);
        let state = Rc::make_mut(&mut self.state);
        state.notes[kind] += 1;
        let index = state.notes[kind] - 1;
        let Some(section) = self.sections.get(self.section) else {
            return Str::default();
        };
        let begins_again = !endnote && self.numbers_by_page();
        section.note_number(endnote, if begins_again { 0 } else { index })
    }

    /// Whether the numbers of footnotes here are those of their pages.
    fn numbers_by_page(&self) -> bool {
        let section = self.sections.get(self.section);
        section.is_some_and(Section::numbers_by_page)
            && !self.context.options.arrangement.is_endless()
    }

    fn table(
        &mut self,
        block: &Arc<Block>,
        table: &Table,
        old: Option<&Rc<TableNode>>,
    ) -> Rc<TableNode> {
        let context = self.context;
        let props = match old {
            Some(old) if Arc::ptr_eq(&old.table().props, &table.props) => old.props.clone(),
            _ => context.resolver.table(&table.props),
        };
        let same_style = old.is_some_and(|old| Arc::ptr_eq(&old.table().props, &table.props));
        let columns = table.column_count();
        let same_columns = same_style && old.is_some_and(|old| old.columns == columns);
        let band = usize::from(props.row_band_size.unwrap_or(1).max(1));
        let moved = old.map_or(0, |old| old.rows.len() as isize - table.rows.len() as isize);
        let count = table.rows.len();
        let mut rows = Vec::with_capacity(count);
        for (index, row) in table.rows.iter().enumerate() {
            let class = (index == 0, index + 1 == count, index % (band * 2));
            let old_row = old.and_then(|old| {
                let is_of = |known: &&Rc<RowNode>| Arc::ptr_eq(&known.row, row);
                let same = old.rows.get(index);
                let other = index
                    .checked_add_signed(moved)
                    .and_then(|index| old.rows.get(index));
                same.filter(is_of).or(other.filter(is_of)).or(same)
            });
            if let Some(old_row) = old_row {
                let same = same_columns && Arc::ptr_eq(&old_row.row, row) && old_row.class == class;
                if same && !old_row.numbered && self.state.fields.is_empty() {
                    rows.push(old_row.clone());
                    continue;
                }
            }
            rows.push(self.row(
                table,
                &props,
                index,
                class,
                columns,
                old_row.filter(|_| same_columns),
            ));
        }
        if let Some(old) = old {
            let same_rows = old.rows.len() == rows.len()
                && old
                    .rows
                    .iter()
                    .zip(&rows)
                    .all(|(old, new)| Rc::ptr_eq(old, new));
            if same_rows && Arc::ptr_eq(&old.block, block) {
                return old.clone();
            }
        }
        Rc::new(TableNode {
            block: block.clone(),
            props,
            rows,
            columns,
            grid: RefCell::default(),
        })
    }

    fn row(
        &mut self,
        table: &Table,
        props: &TableProps,
        index: usize,
        class: (bool, bool, usize),
        columns: usize,
        old: Option<&Rc<RowNode>>,
    ) -> Rc<RowNode> {
        let row = &table.rows[index];
        let before = self.state.clone();
        let mut column = usize::from(row.props.grid_before.unwrap_or(0));
        let mut cells = Vec::with_capacity(row.cells.len());
        let mut row_props = RowProps::default();
        for (at, cell) in row.cells.iter().enumerate() {
            let span = cell.props.span();
            let place = CellPlace {
                row: index,
                rows: table.rows.len(),
                column,
                last_column: column + span - 1,
                columns,
            };
            let format = self.context.resolver.cell(props, place);
            if at == 0 {
                row_props.apply(&format.row);
            }
            let old_cell = old.and_then(|old| {
                let same = |known: &&Rc<CellNode>| Arc::ptr_eq(&known.cell, cell);
                let moved = old.cells.len() as isize - row.cells.len() as isize;
                let other = at
                    .checked_add_signed(moved)
                    .and_then(|at| old.cells.get(at));
                old.cells
                    .get(at)
                    .filter(same)
                    .or(other.filter(same))
                    .or(old.cells.get(at))
            });
            let old_nodes = old_cell.filter(|old| Arc::ptr_eq(&old.format, &format));
            let direction = cell.props.text_direction.or(format.cell.text_direction);
            let outer = self.cell_upright;
            let turns = direction.map_or(0, TextDirection::turns);
            let section = self.sections.get(self.section);
            let section = section.and_then(|section| section.props.text_direction);
            let is_turned = turns != 0 && turns == section.map_or(0, TextDirection::turns);
            if turns != 0 && !is_turned {
                self.cell_upright = Some(is_upright(direction, false));
            }
            let nodes = self.nodes(
                &cell.blocks,
                old_nodes.map_or(&[], |old| &old.nodes),
                &format,
            );
            self.cell_upright = outer;
            let node = match old_nodes {
                Some(old)
                    if Arc::ptr_eq(&old.cell, cell)
                        && old.column == column
                        && old.nodes.len() == nodes.len()
                        && old.nodes.iter().zip(&nodes).all(|(old, new)| old.same(new)) =>
                {
                    old.clone()
                }
                _ => {
                    let mut props = format.cell.clone();
                    props.apply_over(&cell.props);
                    // The text of a turned section is in no need of another turn.
                    if is_turned {
                        props.text_direction = None;
                    }
                    Rc::new(CellNode {
                        cell: cell.clone(),
                        props,
                        format,
                        column,
                        span,
                        nodes,
                        content: RefCell::default(),
                        widths: StdCell::new(None),
                    })
                }
            };
            cells.push(node);
            column += span;
        }
        row_props.apply(&row.props);
        let numbered =
            !Rc::ptr_eq(&before, &self.state) || cells.iter().any(|cell| has_notes(&cell.nodes));
        Rc::new(RowNode {
            row: row.clone(),
            props: row_props,
            cells,
            class,
            numbered,
        })
    }
}

/// Whether East Asian text stands upright in lines from top to bottom. That is so in a section, but
/// a cell has a direction of its own for it.
pub(crate) fn is_upright(direction: Option<TextDirection>, section: bool) -> bool {
    match direction {
        Some(TextDirection::TbRlV | TextDirection::TbLrV) => true,
        Some(TextDirection::TbRl) => section,
        _ => false,
    }
}

fn has_notes(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| match node {
        Node::Paragraph(node) => {
            !node.notes.borrow().is_empty() || node.label.is_some() || !node.fields.is_empty()
        }
        Node::Table(table) => table.rows.iter().any(|row| row.numbered),
        Node::Hidden(_) => false,
    })
}

/// The level of a heading, 1 for the highest one.
pub(crate) fn heading_level(format: &ParagraphFormat) -> Option<u8> {
    let level = format.props.outline_level.filter(|level| *level < 9);
    level.map(|level| level + 1)
}

fn format_is_for(format: &ParagraphFormat, cell: Option<&Arc<CellFormat>>) -> bool {
    match (format.cell(), cell) {
        (None, None) => true,
        (Some(one), Some(other)) => Arc::ptr_eq(one, other),
        _ => false,
    }
}

fn has_fitted(paragraph: &Paragraph) -> bool {
    let is_box = |run: &Run| match run.content.object().map(|object| &**object) {
        Some(Object::Drawing(drawing)) => drawing.anchor.is_none() && drawing.stories.len() == 1,
        _ => false,
    };
    paragraph.runs.iter().any(is_box)
}

impl ParagraphNode {
    /// The heights of the shapes in the lines that have the height of their text.
    pub fn fitted_height(&self, context: &Context) -> f64 {
        if !self.fitted {
            return 0.0;
        }
        let height = |run: &Run| match run.content.object().map(|object| &**object) {
            Some(Object::Drawing(drawing)) if drawing.stories.len() == 1 => {
                context.drawing_height(drawing, crate::units::emu(drawing.width))
            }
            _ => 0.0,
        };
        self.paragraph().runs.iter().map(height).sum()
    }

    /// The notes and the floating objects of the paragraph.
    pub fn extras(self: &Rc<Self>, context: &Context, live: &Live) -> Rc<Extras> {
        if self.extras.borrow().is_none() {
            self.shape(context, live);
        }
        self.extras.borrow_mut().get_or_insert_default().clone()
    }

    /// The width of the equations on lines of their own.
    pub fn equation_width(&self) -> f64 {
        self.room.get()
    }

    /// Makes the paragraph fit into a column. That is different only for one with equations on
    /// lines of their own.
    pub fn set_column(&self, context: &Context, column: Option<f64>) {
        if self.wide {
            let metrics = self.metrics(context);
            let sides = metrics.start + metrics.end;
            let width = column.map_or(0.0, |width| (width - sides).max(1.0));
            self.room.set(width);
        }
    }

    /// The glyphs of the paragraph on a page.
    pub fn shape(self: &Rc<Self>, context: &Context, live: &Live) -> Rc<Shape> {
        self.touched.set(context.tick());
        if let Some(shape) = &*self.shape.borrow() {
            let is_as_wide = shape.room.is_none_or(|room| room == self.room.get());
            if is_as_wide && shape.is_for(live) && shape.fitted == self.fitted_height(context) {
                return shape.clone();
            }
        }
        let shape = Rc::new(Shape::new(context, self, live));
        self.extras.borrow_mut().get_or_insert_with(|| {
            Rc::new(Extras {
                notes: shape.notes.clone(),
                floats: shape.floats.clone(),
            })
        });
        *self.shape.borrow_mut() = Some(shape.clone());
        context.keep(self, shape.text.len() + 16);
        shape
    }
}
