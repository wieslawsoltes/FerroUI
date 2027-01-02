//! Pages: sections with their columns, headers, notes, and what of them can stay after an edit.

use crate::context::{Arrangement, Context, Options};
use crate::exclusion::{Exclusion, Exclusions};
use crate::flow::{Again, Content, Ends, Flow, Flowed, Fragment, FragmentKind, Inner, Stop, Token};
use crate::node::{renumber, Kept, Node, Outline, Section};
use crate::objects::{Area, FloatContent, Place};
use crate::paint::PagePainter;
use crate::shape::{styleref, Live, NoteAt, Uses};
use crate::turn::Turn;
use crate::units::twips;
use ferroui_document_text::TextContext;
use ferroui_geometry::{Matrix, Rect};
use ferroui_word_model::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The notes at the foot of a page while it is filled.
pub(crate) struct Notes {
    width: f64,
    separator: f64,
    items: Vec<NoteBox>,
}

/// A note, or the part of it on this page.
#[derive(Clone)]
pub(crate) struct NoteBox {
    pub note: NoteAt,
    /// The note began on a page before.
    pub goes_on: bool,
    pub content: Rc<Content>,
    pub height: f64,
    pub rest: Option<Token>,
}

impl Notes {
    fn new(context: &Context, width: f64) -> Self {
        let separator =
            separator(context, false, false, width).map_or(14.0, |(_, content)| content.height);
        Self {
            width,
            separator,
            items: Vec::new(),
        }
    }

    pub fn count(&self) -> usize {
        self.items.len()
    }

    pub fn truncate(&mut self, count: usize) {
        self.items.truncate(count);
    }

    /// The room the notes take, with the line over them.
    pub fn height(&self) -> f64 {
        if self.items.is_empty() {
            return 0.0;
        }
        self.separator + self.items.iter().map(|item| item.height).sum::<f64>()
    }

    /// Adds notes when they fit in the room below their line. A note that does not fit as a whole
    /// goes on on the next page.
    pub fn add(&mut self, context: &Context, notes: &[NoteAt], free: f64, must: bool) -> bool {
        let count = self.items.len();
        for note in notes.iter().filter(|note| !note.endnote) {
            let separator = if self.items.is_empty() {
                self.separator
            } else {
                0.0
            };
            let room = free - self.height() - separator;
            let broken = self.items.last().is_some_and(|last| last.rest.is_some());
            if broken || !self.place(context, note, Token::default(), room, must) {
                self.items.truncate(count);
                return false;
            }
        }
        true
    }

    fn place(
        &mut self,
        context: &Context,
        note: &NoteAt,
        from: Token,
        room: f64,
        must: bool,
    ) -> bool {
        let story = context.story(note.story, Some(&note.number));
        let goes_on = from != Token::default();
        let whole = if goes_on {
            None
        } else {
            Some(story.content(context, self.width))
        };
        if let Some(content) = whole.filter(|content| content.height <= room + 0.02) {
            let height = content.height;
            self.items.push(NoteBox {
                note: note.clone(),
                goes_on,
                content,
                height,
                rest: None,
            });
            return true;
        }
        let nodes = &story.outline.borrow().nodes;
        let place = Place::cell(self.width);
        let mut exclusions = Exclusions::default();
        let live = Live::default();
        let mut flow = Flow::new(
            context,
            &live,
            &place,
            &mut exclusions,
            (0.0, self.width),
            (0.0, room),
        );
        flow.settled = true;
        flow.forced = must;
        flow.soft = goes_on;
        let Ok(Flowed {
            content,
            stop,
            next,
            ..
        }) = flow.run(nodes, nodes.len(), from)
        else {
            return must;
        };
        if content.blocks.is_empty() {
            return must;
        }
        let rest = (stop != Stop::End).then_some(next);
        let height = content.height;
        self.items.push(NoteBox {
            note: note.clone(),
            goes_on,
            content: Rc::new(content),
            height,
            rest,
        });
        true
    }
}

/// The separator of the notes: its story and its content in a width.
fn separator(
    context: &Context,
    endnotes: bool,
    goes_on: bool,
    width: f64,
) -> Option<(StoryId, Rc<Content>)> {
    let kind = if goes_on {
        "continuationSeparator"
    } else {
        "separator"
    };
    let note = context
        .document
        .notes(endnotes)
        .iter()
        .find(|note| note.separator.as_deref() == Some(kind))?;
    let story = context.story(note.story, None);
    Some((note.story, story.content(context, width)))
}

/// A story beside the body: a header, a note, a text box.
pub(crate) struct StoryNodes {
    pub outline: RefCell<Outline>,
    note: Option<Str>,
    content: RefCell<Option<(f64, Rc<Content>)>>,
}

impl StoryNodes {
    /// The whole content in a width, from its own corner.
    pub fn content(&self, context: &Context, width: f64) -> Rc<Content> {
        if let Some((known, content)) = &*self.content.borrow() {
            if *known == width {
                return content.clone();
            }
        }
        let outline = self.outline.borrow();
        let place = Place::cell(width);
        let live = Live::default();
        let content = Rc::new(stand_alone(
            context,
            &outline.nodes,
            &live,
            &place,
            (0.0, width),
            0.0,
        ));
        *self.content.borrow_mut() = Some((width, content.clone()));
        content
    }

    /// The codes of the running titles in the story.
    fn titles(&self) -> Vec<String> {
        let mut titles = Vec::new();
        let outline = self.outline.borrow();
        for node in outline.nodes.iter().filter_map(Node::paragraph) {
            for (start, run) in node
                .paragraph()
                .spans()
                .filter(|(_, run)| matches!(run.content, ferroui_word_model::Content::Code))
            {
                let code = &node.paragraph().text[start..start + run.length as usize];
                titles.extend(styleref(&String::from_utf16_lossy(code)));
            }
        }
        titles
    }
}

/// Lays out all blocks in a room without an end.
pub(crate) fn stand_alone(
    context: &Context,
    nodes: &[Node],
    live: &Live,
    place: &Place,
    column: (f64, f64),
    top: f64,
) -> Content {
    let mut known: Vec<Exclusion> = Vec::new();
    for attempt in 0.. {
        let mut exclusions = Exclusions(known.clone());
        let mut flow = Flow::new(
            context,
            live,
            place,
            &mut exclusions,
            column,
            (top, f64::INFINITY),
        );
        flow.settled = attempt > 4;
        match flow.run(nodes, nodes.len(), Token::default()) {
            Ok(flowed) => return flowed.content,
            Err(Again(exclusion)) => {
                known.retain(|other| other.key != exclusion.key);
                known.push(exclusion);
            }
        }
    }
    unreachable!("the last attempt settles")
}

impl Context {
    /// The nodes of a story. A note has the number of its reference.
    pub fn story(&self, id: StoryId, note: Option<&Str>) -> Rc<StoryNodes> {
        let source = self.document.story(id);
        let known = self.stories.borrow().get(&id).cloned();
        if let Some(known) = &known {
            let same = source.is_none_or(|source| known.outline.borrow().is_of(source));
            if same && known.note.as_ref() == note {
                return known.clone();
            }
        }
        // The old nodes serve where the blocks are the same.
        let mut outline = known
            .filter(|known| known.note.as_ref() == note)
            .map(|known| std::mem::take(&mut *known.outline.borrow_mut()))
            .unwrap_or_default();
        if let Some(source) = source {
            outline.update(self, source, note, false);
        }
        let nodes = Rc::new(StoryNodes {
            outline: RefCell::new(outline),
            note: note.cloned(),
            content: RefCell::default(),
        });
        self.stories.borrow_mut().insert(id, nodes.clone());
        nodes
    }
}

/// The place of a header or a footer.
#[derive(Clone, Debug, PartialEq)]
pub struct PageEdge {
    pub section: usize,
    /// Which of the headers of the section the page has.
    pub kind: PageKind,
    /// Absent when there is no text there.
    pub story: Option<StoryId>,
    /// The part of the page above or below the text.
    pub area: Rect,
}

/// Everything a page depends on that the pages before it decide.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PageStart {
    pub section: usize,
    /// The first page of the section.
    pub first: bool,
    pub token: Token,
    /// The number the page shows.
    pub number: i32,
    /// An empty page that keeps left and right pages in turn.
    pub blank: bool,
    /// The page begins behind an automatic break.
    pub soft: bool,
    /// The notes that go on from the page before.
    notes: Vec<(NoteAt, Token)>,
    /// The endnotes have begun: the next one and where it goes on.
    endnotes: Option<(usize, Token)>,
    /// The number of the last numbered line.
    pub line: i32,
}

impl PageStart {
    /// The same start when the blocks have moved.
    fn moved(&self, by: isize) -> Self {
        let mut start = self.clone();
        start.token.block = start.token.block.checked_add_signed(by).unwrap_or(0);
        start
    }
}

/// A part of a page with text of one story.
#[derive(Clone)]
pub(crate) struct Part {
    pub kind: StoryKind,
    pub story: StoryId,
    /// What is added to the places in the content.
    pub left: f64,
    pub top: f64,
    /// Where the story is edited on the page.
    pub area: Area,
    pub content: Rc<Content>,
    /// How the text lies on the page. What is above is as the text sees it.
    pub turn: Option<Turn>,
    /// For the body the section and the number of the line before the first one.
    pub section: usize,
    pub line: i32,
}

impl Part {
    /// Leads from the content to the page.
    pub fn matrix(&self) -> Matrix {
        let moved = Matrix::create_translation(self.left, self.top);
        self.turn.map_or(moved, |turn| moved * turn.matrix())
    }
}

/// A page with everything on it.
pub(crate) struct Page {
    /// No other page has it, so it says whether a page was made again.
    stamp: u64,
    pub start: PageStart,
    pub next: Option<PageStart>,
    /// How many blocks of the body were looked at.
    reach: usize,
    pub width: f64,
    pub height: f64,
    pub place: Place,
    /// How the body lies on the page; the headers and footers are level.
    pub turn: Option<Turn>,
    pub parts: Vec<Part>,
    /// The lines between columns and over notes: from, to.
    pub rules: Vec<((f64, f64), (f64, f64))>,
    /// The ends of pages and sections where the pages are not seen: how high they are, and what
    /// they are called.
    pub breaks: Vec<(f64, &'static str)>,
    uses: Uses,
    pub live: Live,
    pub stories: Vec<StoryId>,
}

fn stamp() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// A page in the document. Its blocks may have moved since it was made.
#[derive(Clone)]
pub(crate) struct PageAt {
    pub page: Rc<Page>,
    pub moved: isize,
}

/// The room beside the text where the pages have no margins.
pub(crate) const EDGE: f64 = 24.0;

/// The room around a line between two pages in the draft.
const BREAK: f64 = 9.0;

/// How high the parts of an endless page are at least, and as a rule.
const PARTS: (f64, f64) = (300.0, 1200.0);

impl PageAt {
    fn start(&self) -> PageStart {
        self.page.start.moved(self.moved)
    }

    fn next(&self) -> Option<PageStart> {
        self.page.next.as_ref().map(|next| next.moved(self.moved))
    }
}

/// The room of a page without its header and footer.
struct Geometry {
    page: Area,
    margins: Area,
    header: f64,
    footer: f64,
    /// The header may push the text down, and the footer up.
    fixed_top: bool,
    fixed_bottom: bool,
}

/// What [`Layout::update`] kept of the pages before, to take them over when the text comes to the
/// same place.
struct Old {
    pages: Vec<PageAt>,
    kept: Kept,
    /// The pages from here on have nothing that changed.
    clean: usize,
}

impl Old {
    /// Whether a page began with a block that did not change; nothing when none began behind it
    /// either.
    fn began(&self, block: usize) -> Option<bool> {
        let first = |page: &PageAt| {
            let first = page.page.start.token.block;
            first.saturating_add_signed(page.moved + self.kept.moved)
        };
        let at = self.pages.partition_point(|page| first(page) < block);
        let is_here = |page: &&PageAt| first(page) == block;
        let mut here = self.pages[at..].iter().take_while(is_here);
        (at < self.pages.len()).then(|| {
            block >= self.kept.after && here.any(|page| page.page.start.token.inner == Inner::Start)
        })
    }
}

/// The pages of a document. They are made one after the other when they are needed; after an
/// edit only those are made again that it changed.
pub struct Layout {
    pub(crate) context: Context,
    pub(crate) outline: Outline,
    pub(crate) pages: Vec<PageAt>,
    next: Option<PageStart>,
    old: Option<Old>,
    /// The count of pages, as far as it is known.
    total: usize,
    headers: RefCell<Vec<HeaderBox>>,
    version: u64,
}

/// A header or a footer as it was laid out last.
struct HeaderBox {
    story: StoryId,
    source: Option<Arc<Story>>,
    page: Area,
    margins: Area,
    distance: f64,
    footer: bool,
    live: Live,
    content: Rc<Content>,
    height: f64,
}

/// The state while a page is filled.
struct Fill<'p> {
    live: &'p Live,
    place: &'p Place,
    body: Area,
    settled: bool,
    exclusions: Exclusions,
    notes: Notes,
    parts: Vec<Part>,
    rules: Vec<((f64, f64), (f64, f64))>,
    breaks: Vec<(f64, &'static str)>,
    reach: usize,
    uses: Uses,
    line: i32,
}

impl Layout {
    pub fn new(text: Rc<TextContext>, document: &Document, options: Options) -> Self {
        let context = Context::new(text, document, options);
        let mut layout = Self {
            context,
            outline: Outline::default(),
            pages: Vec::new(),
            next: None,
            old: None,
            total: 1,
            headers: RefCell::default(),
            version: 0,
        };
        layout.start_over();
        layout
    }

    fn start_over(&mut self) {
        let body = self.context.document.body().clone();
        self.outline.update(&self.context, &body, None, true);
        self.start_pages();
    }

    /// Makes all pages anew from what is known of the text.
    fn start_pages(&mut self) {
        self.pages.clear();
        self.old = None;
        self.headers.borrow_mut().clear();
        let number = self
            .outline
            .sections
            .first()
            .and_then(|section| section.props.page_numbers.as_ref()?.start);
        self.next = Some(PageStart {
            section: 0,
            first: true,
            token: Token::default(),
            number: number.unwrap_or(1),
            blank: false,
            soft: false,
            notes: Vec::new(),
            endnotes: None,
            line: 0,
        });
    }

    pub fn options(&self) -> Options {
        self.context.options
    }

    /// A number that changes with every change of the pages.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Brings the layout up to date with a document. The pages that changed are made when they
    /// are asked for.
    pub fn update(&mut self, document: &Document, options: Options) {
        self.version += 1;
        let is_other_ground = self.context.document.background != document.background;
        // Another width of the pages changes nothing else. In the draft the cells are others too.
        let arrangement = self.context.options.arrangement;
        let is_rearranged = arrangement != options.arrangement
            && ![arrangement, options.arrangement].contains(&Arrangement::Draft)
            && !self.outline.sections.iter().any(Section::numbers_by_page);
        if is_rearranged {
            self.context.options.arrangement = options.arrangement;
        }
        if is_other_ground
            || options != self.context.options
            || !self.context.resolver.is_for(document)
        {
            self.context = Context::new(self.context.text.clone(), document, options);
            self.start_over();
            return;
        }
        let before = std::mem::replace(&mut self.context.document, document.clone());
        let mut changed: FxHashSet<StoryId> = FxHashSet::default();
        for (id, story) in document.stories().filter(|(id, _)| *id != StoryId::BODY) {
            if before.story(id).is_none_or(|old| !Arc::ptr_eq(old, story)) {
                changed.insert(id);
            }
        }
        let old_sections = self.outline.sections.clone();
        let mut kept = self
            .outline
            .update(&self.context, document.body(), None, false);
        if is_rearranged {
            self.start_pages();
            return;
        }
        let sections = &self.outline.sections;
        let same = |one: &Section, other: &Section| {
            (Arc::ptr_eq(&one.props, &other.props) || one.props == other.props)
                && one.headers == other.headers
        };
        let same_count = old_sections.len() == sections.len();
        let other = sections
            .iter()
            .zip(&old_sections)
            .position(|(one, other)| !same(one, other));
        let other = other.or((!same_count).then(|| sections.len().min(old_sections.len()) - 1));
        if let Some(other) = other {
            kept.before = kept.before.min(sections[other].nodes.start);
            kept.after = usize::MAX;
        }
        if before.section != document.section && sections.len() == 1 {
            kept.before = 0;
        }
        let is_dirty = |page: &PageAt| {
            page.page
                .stories
                .iter()
                .any(|story| changed.contains(story))
        };
        let moved_reach = |page: &PageAt| page.page.reach.saturating_add_signed(page.moved);
        let first = self
            .pages
            .iter()
            .position(|page| moved_reach(page) > kept.before || is_dirty(page));
        let untouched =
            kept.before == self.outline.nodes.len() && kept.moved == 0 && changed.is_empty();
        if untouched {
            return;
        }
        let Some(first) = first else { return };
        let start = self.pages[first].start();
        let mut pages = self.pages.split_off(first);
        if let Some(old) = self.old.take() {
            // The pages from two edits ago are worth keeping only when nothing else moved.
            if pages.is_empty() {
                pages = old.pages;
            }
        }
        let clean = pages.iter().rposition(is_dirty).map_or(0, |last| last + 1);
        self.old = Some(Old { pages, kept, clean });
        self.next = Some(start);
    }

    /// Whether all pages are made.
    pub fn is_complete(&self) -> bool {
        self.next.is_none()
    }

    /// The fonts that equations are laid out with, for those beside the document.
    pub fn math_fonts(&self) -> Rc<ferroui_openxml_math::MathContext> {
        crate::math::math_context(&self.context.text)
    }

    /// The count of pages; while not all are made, as many as there were before.
    pub fn page_count(&self) -> usize {
        if self.is_complete() {
            self.pages.len()
        } else {
            self.total.max(self.pages.len() + 1)
        }
    }

    /// The count of lines of the body on the pages that are made.
    pub fn line_count(&self) -> usize {
        fn count(fragments: &[Fragment]) -> usize {
            let lines = |fragment: &Fragment| match &fragment.kind {
                FragmentKind::Paragraph(paragraph) => {
                    let lines = paragraph.boxes().iter();
                    lines.filter(|line| !line.beside).count()
                }
                FragmentKind::Table(table) => {
                    let cells = table.cells.iter();
                    cells.map(|cell| count(&cell.content.blocks)).sum()
                }
            };
            fragments.iter().map(lines).sum()
        }
        let parts = self.pages.iter().flat_map(|at| &at.page.parts);
        parts
            .filter(|part| part.kind == StoryKind::Body)
            .map(|part| count(&part.content.blocks))
            .sum()
    }

    /// Makes pages until all are there or the time is over. Returns whether all are there.
    pub fn advance(&mut self, time: Duration) -> bool {
        let end = Instant::now() + time;
        while self.make_page() {
            if Instant::now() >= end {
                return self.is_complete();
            }
        }
        true
    }

    /// Makes all pages.
    pub fn finish(&mut self) {
        while self.make_page() {}
    }

    /// Makes pages until one has a position. Stories that are on several pages are searched from
    /// `near` on.
    pub fn find_page(
        &mut self,
        painter: &PagePainter,
        position: &Position,
        near: usize,
    ) -> Option<usize> {
        if let Some(page) = self.locator(painter).page_of(position, near) {
            return Some(page);
        }
        loop {
            let known = self.pages.len();
            if !self.make_page() {
                return None;
            }
            let locator = self.locator(painter);
            let found = if position.story == StoryId::BODY {
                locator.page_of(position, near)
            } else {
                (known..self.pages.len()).find(|page| locator.has(*page, position))
            };
            if found.is_some() {
                return found;
            }
        }
    }

    /// The pages that are made, from the first one on.
    pub fn made_pages(&self) -> usize {
        self.pages.len()
    }

    /// The blocks of the body a page has parts of: the first one, and the one behind the last.
    pub fn page_blocks(&self, index: usize) -> Option<(usize, usize)> {
        let at = self.pages.get(index)?;
        let first = at.start().token.block;
        let last = at
            .next()
            .map_or(self.context.document.body().blocks.len(), |next| {
                next.token.block + usize::from(next.token.inner != Inner::Start)
            });
        Some((first, last.max(first)))
    }

    /// A number that is another one when the page was made again. A page that has the same one
    /// looks the same.
    pub fn page_stamp(&self, index: usize) -> Option<u64> {
        self.pages.get(index).map(|at| at.page.stamp)
    }

    /// The number that a page shows, with the format its section has for it.
    pub fn page_number(&self, index: usize) -> Option<(i32, NumberFormat)> {
        let live = &self.pages.get(index)?.page.live;
        Some((live.page, live.page_format.unwrap_or(NumberFormat::Decimal)))
    }

    /// The page without its margins.
    pub fn page_margins(&self, index: usize) -> Option<Rect> {
        let area = &self.pages.get(index)?.page.place.margins;
        Some(Rect::new(
            area.left,
            area.top,
            area.right - area.left,
            area.bottom - area.top,
        ))
    }

    /// The header or the footer of a page, which can be one that is not there yet.
    pub fn page_edge(&self, index: usize, footer: bool) -> Option<PageEdge> {
        let page = &self.pages.get(index)?.page;
        if !self.arrangement().has_edges() {
            return None;
        }
        let kind = if footer {
            StoryKind::Footer
        } else {
            StoryKind::Header
        };
        let part = page.parts.iter().find(|part| part.kind == kind);
        let margins = &page.place.margins;
        let (top, bottom) = if footer {
            let top = part.map_or(margins.bottom, |part| part.area.top.min(margins.bottom));
            (top, page.height)
        } else {
            let bottom = part.map_or(margins.top, |part| part.area.bottom.max(margins.top));
            (0.0, bottom)
        };
        Some(PageEdge {
            section: page.start.section,
            kind: self.header_kind(&page.start),
            story: part.map(|part| part.story),
            area: Rect::new(0.0, top, page.width, (bottom - top).max(0.0)),
        })
    }

    /// Makes pages up to one until the time is over; returns whether it is there.
    pub fn ensure_page_within(&mut self, index: usize, time: Duration) -> bool {
        let end = Instant::now() + time;
        while self.pages.len() <= index {
            if Instant::now() >= end || !self.make_page() {
                return false;
            }
        }
        self.refresh(index);
        true
    }

    /// Makes the pages up to one; returns whether it exists.
    pub fn ensure_page(&mut self, index: usize) -> bool {
        while self.pages.len() <= index {
            if !self.make_page() {
                return false;
            }
        }
        self.refresh(index);
        true
    }

    #[cfg(test)]
    pub(crate) fn parts(&self, index: usize) -> &[Part] {
        &self.pages[index].page.parts
    }

    /// The addresses of the pages, to see which ones were made again.
    #[cfg(test)]
    pub(crate) fn places(&self) -> Vec<usize> {
        let address = |at: &PageAt| Rc::as_ptr(&at.page) as usize;
        self.pages.iter().map(address).collect()
    }

    #[cfg(test)]
    pub(crate) fn context(&self) -> &Context {
        &self.context
    }

    /// The width and the height of a page.
    pub fn page_size(&self, index: usize) -> (f64, f64) {
        if let Some(page) = self.pages.get(index) {
            return (page.page.width, page.page.height);
        }
        match (self.arrangement(), self.pages.last()) {
            (Arrangement::Read { width, height }, _) => return (width, height),
            (Arrangement::Web { width }, None) => return (width, PARTS.1),
            (Arrangement::Web { .. } | Arrangement::Draft, Some(last)) => {
                // As high as those before are.
                let heights = self.pages.iter().map(|at| at.page.height).sum::<f64>();
                return (last.page.width, heights / self.pages.len() as f64);
            }
            (Arrangement::Print | Arrangement::Draft, _) => {}
        }
        let section = self
            .next
            .as_ref()
            .map_or(self.outline.sections.len() - 1, |next| next.section);
        let size = self.outline.sections[section].props.size();
        (twips(size.width), twips(size.height))
    }

    /// The widest text of the printed pages.
    pub fn text_width(&self) -> f64 {
        let widths = self.outline.sections.iter().map(|section| {
            let (size, margins) = (section.props.size(), section.props.page_margins());
            twips(size.width - margins.left - margins.right - margins.gutter)
        });
        widths.fold(96.0, f64::max)
    }

    /// Makes a page again that shows the count of pages, when the count changed.
    fn refresh(&mut self, index: usize) {
        let Some(known) = self.pages.get(index) else {
            return;
        };
        let uses = known.page.uses;
        if !(uses.pages || uses.section_pages) || !self.is_complete() {
            return;
        }
        let start = known.start();
        let live = self.live(&start, index);
        if uses.same(&known.page.live, &live) {
            return;
        }
        let page = self.build(&start, index);
        self.pages[index] = PageAt {
            page: Rc::new(page),
            moved: 0,
        };
    }

    /// Makes the next page; returns whether there was one to make.
    fn make_page(&mut self) -> bool {
        let Some(start) = self.next.take() else {
            return false;
        };
        if self.take_over(&start) {
            self.total = self.pages.len();
            return true;
        }
        let page = self.build(&start, self.pages.len());
        self.next.clone_from(&page.next);
        // A page that gets nothing would be followed by pages without end.
        if page.next.as_ref() == Some(&start) {
            self.next = None;
        }
        self.pages.push(PageAt {
            page: Rc::new(page),
            moved: 0,
        });
        if self.next.is_none() {
            self.total = self.pages.len();
            self.old = None;
        }
        true
    }

    /// Takes the old pages over from here on when the text comes to the place where it was.
    fn take_over(&mut self, start: &PageStart) -> bool {
        let Some(old) = &mut self.old else {
            return false;
        };
        if start.token.block < old.kept.after
            || (start.token.block == old.kept.after
                && start.token.inner != Inner::Start
                && old.kept.after > 0)
        {
            return false;
        }
        let position = |start: &PageStart| {
            (
                start.section,
                start.endnotes.as_ref().map_or(0, |(note, _)| note + 1),
                start.token.block,
            )
        };
        let moved = old.kept.moved;
        let wanted = position(start);
        let from = old.pages[old.clean.min(old.pages.len())..]
            .iter()
            .position(|page| position(&page.page.start.moved(page.moved + moved)) >= wanted);
        let Some(from) = from.map(|from| from + old.clean) else {
            return false;
        };
        let same = old.pages[from..]
            .iter()
            .take_while(|page| position(&page.page.start.moved(page.moved + moved)) == wanted)
            .position(|page| page.page.start.moved(page.moved + moved) == *start);
        let Some(same) = same else { return false };
        let mut pages = old.pages.split_off(from + same);
        for page in &mut pages {
            page.moved += moved;
        }
        self.next = pages.last().and_then(PageAt::next);
        self.pages.extend(pages);
        self.old = None;
        true
    }

    fn arrangement(&self) -> Arrangement {
        self.context.options.arrangement
    }

    fn live(&self, start: &PageStart, index: usize) -> Live {
        let section = &self.outline.sections[start.section];
        if self.arrangement().is_endless() {
            return Live {
                page: 1,
                pages: 1,
                section: start.section as i32 + 1,
                section_pages: 1,
                ..Live::default()
            };
        }
        let first = self
            .pages
            .iter()
            .take(index + 1)
            .position(|page| page.page.start.section == start.section);
        let section_pages = if self.is_complete() {
            self.pages
                .iter()
                .filter(|page| page.page.start.section == start.section)
                .count()
        } else {
            index + 1 - first.unwrap_or(index)
        };
        Live {
            page: start.number,
            page_format: section
                .props
                .page_numbers
                .as_ref()
                .and_then(|numbers| numbers.format),
            pages: self.total.max(index + 1) as i32,
            section: start.section as i32 + 1,
            section_pages: section_pages.max(1) as i32,
            styles: Rc::default(),
        }
    }

    fn geometry(&self, section: &SectionProps, start: &PageStart) -> Geometry {
        let bare = |width: f64, height: f64, edges: (f64, f64, f64)| Geometry {
            page: Area {
                left: 0.0,
                top: 0.0,
                right: width,
                bottom: height,
            },
            margins: Area {
                left: edges.0,
                top: edges.1,
                right: (width - edges.0).max(edges.0 + 1.0),
                bottom: height - edges.2,
            },
            header: 0.0,
            footer: 0.0,
            fixed_top: true,
            fixed_bottom: true,
        };
        match self.arrangement() {
            Arrangement::Web { width } => {
                let is_first = start.section == 0 && start.token == Token::default();
                let top = if is_first { EDGE } else { 0.0 };
                return bare(width, f64::INFINITY, (EDGE, top, 0.0));
            }
            Arrangement::Read { width, height } => {
                let edge = (width * 0.08).clamp(8.0, 48.0);
                return bare(width, height, (edge, edge, edge));
            }
            Arrangement::Print | Arrangement::Draft => {}
        }
        let number = start.number;
        let size = section.size();
        let margins = section.page_margins();
        let (width, height) = (twips(size.width), twips(size.height));
        let gutter = twips(margins.gutter);
        let (mut left, mut right) = (twips(margins.left), twips(margins.right));
        let even = number % 2 == 0;
        let settings = self.context.resolver.settings();
        let mut top = twips(margins.top.abs());
        if settings.flag("gutterAtTop") {
            top += gutter;
        } else if settings.mirror_margins() {
            left += gutter;
            if even {
                std::mem::swap(&mut left, &mut right);
            }
        } else if section.right_gutter == Some(true) {
            right += gutter;
        } else {
            left += gutter;
        }
        Geometry {
            page: Area {
                left: 0.0,
                top: 0.0,
                right: width,
                bottom: height,
            },
            margins: Area {
                left,
                top,
                right: (width - right).max(left + 1.0),
                bottom: (height - twips(margins.bottom.abs())).max(top + 1.0),
            },
            header: twips(margins.header),
            footer: twips(margins.footer),
            fixed_top: margins.top < 0,
            fixed_bottom: margins.bottom < 0,
        }
    }

    /// Lays out a header or a footer, and returns it with its height.
    fn header(
        &self,
        story: StoryId,
        footer: bool,
        geometry: &Geometry,
        live: &Live,
        odd: bool,
    ) -> (Rc<Content>, f64) {
        let source = self.context.document.story(story).cloned();
        let distance = if footer {
            geometry.footer
        } else {
            geometry.header
        };
        let found = self.headers.borrow().iter().find_map(|known| {
            let same_source = match (&known.source, &source) {
                (Some(one), Some(other)) => Arc::ptr_eq(one, other),
                _ => false,
            };
            (known.story == story
                && same_source
                && known.footer == footer
                && known.page == geometry.page
                && known.margins == geometry.margins
                && known.distance == distance
                && known.content.uses.same(&known.live, live))
            .then(|| (known.content.clone(), known.height))
        });
        if let Some(found) = found {
            return found;
        }
        let nodes = self.context.story(story, None);
        let outline = nodes.outline.borrow();
        let column = (
            geometry.margins.left,
            geometry.margins.right - geometry.margins.left,
        );
        let place = Place {
            page: geometry.page,
            margins: geometry.margins,
            odd,
            cell: false,
            above: false,
            turn: None,
        };
        let mut top = distance;
        let mut content = stand_alone(&self.context, &outline.nodes, live, &place, column, top);
        let mut height = content.height - top;
        if footer {
            // The footer ends at its distance from the edge of the page.
            top = geometry.page.bottom - distance - height;
            content = stand_alone(&self.context, &outline.nodes, live, &place, column, top);
            height = content.height - top;
        }
        let content = Rc::new(content);
        let mut headers = self.headers.borrow_mut();
        if headers.len() > 24 {
            headers.remove(0);
        }
        headers.push(HeaderBox {
            story,
            source,
            page: geometry.page,
            margins: geometry.margins,
            distance,
            footer,
            live: live.clone(),
            content: content.clone(),
            height,
        });
        (content, height)
    }

    fn header_kind(&self, start: &PageStart) -> PageKind {
        let section = &self.outline.sections[start.section];
        let even = self.context.resolver.settings().even_and_odd_headers() && start.number % 2 == 0;
        if start.first && section.props.title_page == Some(true) {
            PageKind::First
        } else if even {
            PageKind::Even
        } else {
            PageKind::Default
        }
    }

    fn header_of(&self, start: &PageStart, footer: bool) -> Option<StoryId> {
        self.outline.sections[start.section].header(footer, self.header_kind(start))
    }

    fn build(&self, start: &PageStart, index: usize) -> Page {
        let section = &self.outline.sections[start.section];
        let arrangement = self.arrangement();
        let geometry = self.geometry(&section.props, start);
        let mut live = self.live(start, index);
        let odd = start.number % 2 != 0;
        let (mut width, mut height) = (geometry.page.right, geometry.page.bottom);
        if start.blank {
            let next = PageStart {
                blank: false,
                number: start.number + 1,
                ..start.clone()
            };
            return Page {
                stamp: stamp(),
                start: start.clone(),
                next: Some(next),
                reach: start.token.block,
                width,
                height,
                place: Place {
                    page: geometry.page,
                    margins: geometry.margins,
                    odd,
                    cell: false,
                    above: false,
                    turn: None,
                },
                turn: None,
                parts: Vec::new(),
                rules: Vec::new(),
                breaks: Vec::new(),
                uses: Uses::default(),
                live,
                stories: Vec::new(),
            };
        }
        // The draft has the same pages as the print, so it needs the room of the headers.
        let has_edges = matches!(arrangement, Arrangement::Print | Arrangement::Draft);
        let stories =
            [false, true].map(|footer| self.header_of(start, footer).filter(|_| has_edges));
        let titles: Vec<String> = stories
            .iter()
            .flatten()
            .flat_map(|story| self.context.story(*story, None).titles())
            .collect();
        if !titles.is_empty() {
            live.styles = Rc::new(self.running_titles(&titles, start.token.block, &[]));
        }
        let mut body = geometry.margins;
        if let Some(header) = stories[0] {
            let (_, height) = self.header(header, false, &geometry, &live, odd);
            if !geometry.fixed_top {
                body.top = body
                    .top
                    .max((geometry.header + height).min(geometry.page.bottom * 0.7));
            }
        }
        if let Some(footer) = stories[1] {
            let (_, height) = self.header(footer, true, &geometry, &live, odd);
            if !geometry.fixed_bottom {
                let top = geometry.page.bottom - geometry.footer - height;
                body.bottom = body.bottom.min(top.max(body.top + 48.0));
            }
        }
        let mut place = Place {
            page: geometry.page,
            margins: Area {
                top: body.top,
                bottom: body.bottom,
                ..geometry.margins
            },
            odd,
            cell: false,
            above: true,
            turn: None,
        };
        if arrangement.is_endless() {
            place.page.top = f64::NEG_INFINITY;
            place.margins.top = f64::NEG_INFINITY;
        }
        let direction = section.props.text_direction.unwrap_or(TextDirection::LrTb);
        let turn = has_edges
            .then(|| Turn::new(direction, width, height))
            .flatten();
        let turned = turn.map(|turn| Place {
            page: turn.area_inward(place.page),
            margins: turn.area_inward(place.margins),
            turn: Some(turn),
            ..place.clone()
        });
        let body = turn.map_or(body, |turn| turn.area_inward(body));
        let (fill, next) = self.fill_page(start, &live, turned.as_ref().unwrap_or(&place), body);
        let Fill {
            parts: mut filled,
            rules,
            mut breaks,
            reach,
            mut uses,
            ..
        } = fill;
        let turn = turn.filter(|_| arrangement.has_edges());
        if arrangement.is_seamless() {
            (width, height) = extent(&filled, if next.is_some() { 0.0 } else { EDGE });
            if let Arrangement::Web { width: least } = arrangement {
                // A table can be wider than the window.
                width = if width > least + 0.5 {
                    width.ceil()
                } else {
                    least
                };
            } else if let Some(next) = &next {
                breaks.push((height + BREAK, self.break_name(start, next)));
                height += 2.0 * BREAK;
            }
            place.page = Area {
                left: 0.0,
                top: 0.0,
                right: width,
                bottom: height,
            };
            place.margins = Area {
                left: EDGE,
                top: 0.0,
                right: width - EDGE,
                bottom: height,
            };
        }

        // The running titles show what the page has come to hold.
        if !titles.is_empty() {
            let blocks: Vec<usize> = filled
                .iter()
                .filter(|part| part.kind == StoryKind::Body)
                .flat_map(|part| part.content.blocks.iter().map(|fragment| fragment.block))
                .collect();
            live.styles = Rc::new(self.running_titles(&titles, start.token.block, &blocks));
        }
        let mut parts = Vec::new();
        for (story, footer) in stories.into_iter().zip([false, true]) {
            let Some(story) = story else { continue };
            if !arrangement.has_edges() {
                continue;
            }
            let (content, height) = self.header(story, footer, &geometry, &live, odd);
            uses.join(content.uses);
            let (top, bottom) = if footer {
                let bottom = geometry.page.bottom - geometry.footer;
                (bottom - height, bottom)
            } else {
                (geometry.header, geometry.header + height)
            };
            parts.push(Part {
                kind: if footer {
                    StoryKind::Footer
                } else {
                    StoryKind::Header
                },
                story,
                left: 0.0,
                top: 0.0,
                area: Area {
                    top,
                    bottom,
                    ..geometry.margins
                },
                content,
                turn: None,
                section: 0,
                line: 0,
            });
        }
        filled.iter_mut().for_each(|part| part.turn = turn);
        parts.append(&mut filled);
        let mut used: Vec<StoryId> = parts
            .iter()
            .map(|part| part.story)
            .filter(|story| *story != StoryId::BODY)
            .collect();
        if !arrangement.has_edges() {
            used.extend(stories.into_iter().flatten());
        }
        for part in &parts {
            collect_stories(&part.content, &mut used);
        }
        Page {
            stamp: stamp(),
            start: start.clone(),
            next,
            reach,
            width,
            height,
            place,
            turn,
            parts,
            rules,
            breaks,
            uses,
            live,
            stories: used,
        }
    }

    /// What the end of a page is called in the draft.
    fn break_name(&self, start: &PageStart, next: &PageStart) -> &'static str {
        if next.section == start.section {
            return if next.soft { "" } else { "Page Break" };
        }
        match self.outline.sections[next.section].props.start {
            Some(SectionStart::OddPage) => "Section Break (Odd Page)",
            Some(SectionStart::EvenPage) => "Section Break (Even Page)",
            Some(SectionStart::Continuous) => "Section Break (Continuous)",
            Some(SectionStart::NextColumn) => "Section Break (Next Column)",
            _ => "Section Break (Next Page)",
        }
    }

    /// The text of the first paragraph on the page with each style, or of the last one before.
    fn running_titles(
        &self,
        titles: &[String],
        first: usize,
        blocks: &[usize],
    ) -> Vec<(String, String)> {
        let styles = self.context.resolver.styles();
        let of = |title: &String| {
            let level = title.trim().parse::<u8>().ok();
            let style = match level {
                Some(level) => styles.by_name(&format!("heading {level}")),
                None => styles.by_name(title).or_else(|| styles.get(title)),
            }?;
            let text = |index: usize| {
                let node = self.outline.nodes.get(index)?.paragraph()?;
                let same = *self.context.resolver.paragraph_style(node.props()) == style.id;
                let text = same.then(|| node.paragraph().plain_text())?;
                (!text.trim().is_empty()).then(|| text.trim().to_owned())
            };
            let here = blocks.iter().find_map(|block| text(*block));
            here.or_else(|| (0..first).rev().find_map(text))
                .map(|text| (title.clone(), text))
        };
        titles.iter().filter_map(of).collect()
    }

    /// Fills the page between header and footer. It starts over while floating objects come to
    /// lie on text that did not know of them.
    fn fill_page<'p>(
        &self,
        start: &PageStart,
        live: &'p Live,
        place: &'p Place,
        body: Area,
    ) -> (Fill<'p>, Option<PageStart>) {
        const TRIES: usize = 12;
        let mut known: Vec<Exclusion> = Vec::new();
        for attempt in 0.. {
            let mut fill = Fill {
                live,
                place,
                body,
                settled: attempt >= TRIES,
                exclusions: Exclusions(known.clone()),
                notes: Notes::new(&self.context, body.right - body.left),
                parts: Vec::new(),
                rules: Vec::new(),
                breaks: Vec::new(),
                reach: start.token.block,
                uses: Uses::default(),
                line: start.line,
            };
            match self.fill(&mut fill, start) {
                Ok(next) => {
                    let is_here = |object: &Exclusion| {
                        fill.parts.iter().any(|part| {
                            part.content
                                .floats
                                .iter()
                                .any(|float| float.key == object.key)
                        })
                    };
                    if attempt < TRIES && !known.iter().all(is_here) {
                        // The paragraph of an object went to the next page because of the object.
                        known.retain(is_here);
                        continue;
                    }
                    if attempt < TRIES && self.number_notes(&fill, start, next.as_ref()) {
                        // Other numbers can be wider.
                        continue;
                    }
                    return (fill, next);
                }
                Err(Again(exclusion)) => {
                    known.retain(|other| other.key != exclusion.key);
                    known.push(exclusion);
                }
            }
        }
        unreachable!("the last attempt settles")
    }

    /// Gives the footnotes of a page their numbers where these begin again on every page. Returns
    /// whether any has another one than it was placed with.
    fn number_notes(&self, fill: &Fill<'_>, start: &PageStart, next: Option<&PageStart>) -> bool {
        let sections = &self.outline.sections;
        if self.arrangement().is_endless() || !sections.iter().any(Section::numbers_by_page) {
            return false;
        }
        let new = fill.notes.items.iter().filter(|item| !item.goes_on);
        let stories: Vec<StoryId> = new
            .filter(|item| !item.note.number.is_empty())
            .map(|item| item.note.story)
            .collect();
        if stories.is_empty() {
            return false;
        }
        let count = self.outline.nodes.len();
        let end = next.map_or(count, |next| (next.token.block + 1).min(count));
        let mut is_changed = false;
        for section in sections.iter().filter(|section| section.numbers_by_page()) {
            let (from, to) = (section.nodes.start, section.nodes.end);
            let range = from.max(start.token.block)..to.min(end);
            if range.is_empty() {
                continue;
            }
            is_changed |= renumber(&self.outline.nodes[range], &|story| {
                let index = stories.iter().position(|known| *known == story)?;
                Some(section.note_number(false, index as i32))
            });
        }
        is_changed
    }

    fn fill(&self, fill: &mut Fill<'_>, start: &PageStart) -> Result<Option<PageStart>, Again> {
        let context = &self.context;
        let body = fill.body;
        for (note, token) in &start.notes {
            let room = (body.bottom - body.top) * 0.85 - fill.notes.height();
            fill.notes.place(context, note, token.clone(), room, true);
        }
        let mut at = start.clone();
        let mut top = body.top;
        let next = loop {
            let (bottom, next) = self.section(fill, &at, top, top > body.top)?;
            match next {
                // A section that goes on on the same page.
                Some(next)
                    if next.section != at.section
                        && self.continues(&next)
                        && bottom + 12.0 < body.bottom - fill.notes.height() =>
                {
                    let numbers = self.outline.sections[next.section].props.line_numbers;
                    if numbers
                        .is_some_and(|numbers| numbers.restart == LineNumberRestart::NewSection)
                    {
                        fill.line = 0;
                    }
                    for part in &mut fill.parts {
                        part.area.bottom = part.area.bottom.min(bottom);
                    }
                    top = bottom;
                    at = next;
                }
                next => break next,
            }
        };
        if self.arrangement() == Arrangement::Draft {
            self.stack(fill, start);
        }
        self.place_notes(fill, &self.outline.sections[at.section]);
        let align = self.outline.sections[start.section].props.vertical_align;
        let align = align.filter(|_| self.arrangement().has_edges());
        if matches!(align, Some(VerticalAlign::Center | VerticalAlign::Bottom)) {
            let used = fill
                .parts
                .iter()
                .filter(|part| part.kind == StoryKind::Body)
                .map(|part| part.content.height)
                .fold(body.top, f64::max);
            let free = (body.bottom - fill.notes.height() - used).max(0.0);
            let shift = if align == Some(VerticalAlign::Center) {
                free / 2.0
            } else {
                free
            };
            fill.parts
                .iter_mut()
                .filter(|part| part.kind == StoryKind::Body)
                .for_each(|part| part.top += shift);
        }
        Ok(next
            .map(|mut next| {
                next.notes = fill
                    .notes
                    .items
                    .iter()
                    .filter_map(|item| Some((item.note.clone(), item.rest.clone()?)))
                    .collect();
                let numbers = self.outline.sections[next.section].props.line_numbers;
                let restarts = numbers.is_none_or(|numbers| match numbers.restart {
                    LineNumberRestart::NewPage => true,
                    LineNumberRestart::NewSection => next.section != at.section,
                    LineNumberRestart::Continuous => false,
                });
                next.line = if restarts { 0 } else { fill.line };
                next
            })
            .or_else(|| {
                // Notes that did not fit on the last page get one of their own.
                let rest: Vec<_> = fill
                    .notes
                    .items
                    .iter()
                    .filter_map(|item| Some((item.note.clone(), item.rest.clone()?)))
                    .collect();
                (!rest.is_empty()).then(|| PageStart {
                    first: false,
                    number: start.number + 1,
                    token: Token::at(self.outline.nodes.len()),
                    soft: true,
                    notes: rest,
                    ..start.clone()
                })
            }))
    }

    /// Puts the columns and the sections of a page below each other.
    fn stack(&self, fill: &mut Fill<'_>, start: &PageStart) {
        let is_first = start.section == 0 && start.token == Token::default();
        let mut y = if is_first { EDGE } else { BREAK };
        fill.rules.clear();
        let mut before: Option<(StoryKind, usize)> = None;
        for part in &mut fill.parts {
            let is_body = part.kind == StoryKind::Body;
            let top = if is_body { part.area.top } else { 0.0 };
            match before {
                Some((StoryKind::Body, section)) if is_body && section != part.section => {
                    fill.breaks.push((y + BREAK, "Section Break (Continuous)"));
                    y += 2.0 * BREAK;
                }
                Some((StoryKind::Body, _)) | None if part.kind == StoryKind::Endnote => {
                    // A document without a separator has a plain line there.
                    fill.rules.push(((EDGE, y + 7.0), (EDGE + 192.0, y + 7.0)));
                    y += 14.0;
                }
                _ => {}
            }
            before = Some((part.kind, part.section));
            let height = (part.content.height - top).max(0.0);
            part.left += EDGE - part.area.left;
            part.top = y - top;
            part.area = Area {
                left: EDGE,
                top: y,
                right: EDGE + part.area.right - part.area.left,
                bottom: y + height,
            };
            y += height;
        }
        fill.body = Area {
            left: EDGE,
            top: 0.0,
            right: EDGE + fill.notes.width,
            bottom: y + fill.notes.height(),
        };
    }

    /// Whether a section starts on the page where the one before it ends.
    fn continues(&self, next: &PageStart) -> bool {
        match self.arrangement() {
            Arrangement::Web { .. } => return true,
            Arrangement::Read { .. } => {
                return self.outline.sections[next.section].props.start
                    == Some(SectionStart::Continuous)
            }
            Arrangement::Print | Arrangement::Draft => {}
        }
        let (new, old) = (
            &self.outline.sections[next.section].props,
            &self.outline.sections[next.section - 1].props,
        );
        let (size, other) = (new.size(), old.size());
        new.start == Some(SectionStart::Continuous)
            && (size.width, size.height) == (other.width, other.height)
            && turns(new) == turns(old)
    }

    /// The columns of a section: their left edges and widths.
    fn columns(section: &SectionProps, body: Area) -> Vec<(f64, f64)> {
        let columns = section.columns.clone().unwrap_or_default();
        let width = body.right - body.left;
        let mut places: Vec<(f64, f64)> = Vec::new();
        if columns.widths.len() > 1 {
            let mut left = body.left;
            for (column, space) in &columns.widths {
                places.push((left, twips(*column).min(body.right - left).max(1.0)));
                left += twips(*column) + twips(*space);
            }
        } else {
            let count = usize::from(columns.count.max(1)).min(45);
            let space = twips(columns.space);
            let one = ((width - space * (count - 1) as f64) / count as f64).max(1.0);
            places.extend((0..count).map(|index| (body.left + (one + space) * index as f64, one)));
        }
        if section.right_to_left == Some(true) {
            places.reverse();
        }
        places
    }

    /// Fills the page with one section from a height on. Returns where its text ends, and what
    /// comes next.
    fn section(
        &self,
        fill: &mut Fill<'_>,
        start: &PageStart,
        top: f64,
        below: bool,
    ) -> Result<(f64, Option<PageStart>), Again> {
        let section = &self.outline.sections[start.section];
        let arrangement = self.arrangement();
        let columns = if matches!(arrangement, Arrangement::Print | Arrangement::Draft) {
            Self::columns(&section.props, fill.body)
        } else {
            vec![(fill.body.left, fill.body.right - fill.body.left)]
        };
        let marks = (fill.exclusions.0.len(), fill.notes.count(), fill.reach);
        let mut filled = self.fill_columns(fill, start, &columns, top, fill.body.bottom, below)?;
        let balances = columns.len() > 1
            && filled.stop == Stop::End
            && start.endnotes.is_none()
            && self
                .outline
                .sections
                .get(start.section + 1)
                .is_some_and(|next| next.props.start == Some(SectionStart::Continuous));
        if balances {
            // The lowest height at which all columns together hold the text.
            let (mut low, mut high) = (top, filled.bottom);
            for _ in 0..12 {
                if high - low < 2.0 {
                    break;
                }
                let middle = (low + high) / 2.0;
                let reset = |fill: &mut Fill<'_>| {
                    fill.exclusions.0.truncate(marks.0);
                    fill.notes.truncate(marks.1);
                };
                reset(fill);
                let attempt = self.fill_columns(fill, start, &columns, top, middle, below)?;
                if attempt.stop == Stop::End && attempt.bottom <= middle + 0.5 {
                    high = attempt.bottom.min(middle);
                    filled = attempt;
                } else {
                    low = middle;
                }
            }
            fill.exclusions.0.truncate(marks.0);
            fill.notes.truncate(marks.1);
            let last = self.fill_columns(fill, start, &columns, top, filled.bottom + 0.1, below)?;
            if last.stop == Stop::End {
                filled = last;
            }
        }
        fill.reach = fill.reach.max(marks.2);
        let used = filled.contents.len();
        if section
            .props
            .columns
            .as_ref()
            .is_some_and(|columns| columns.separator)
            && columns.len() > 1
        {
            for pair in columns[..used.max(1)].windows(2) {
                let (one, other) = if pair[0].0 < pair[1].0 {
                    (pair[0], pair[1])
                } else {
                    (pair[1], pair[0])
                };
                let x = (one.0 + one.1 + other.0) / 2.0;
                fill.rules.push(((x, top), (x, filled.bottom)));
            }
        }
        let mut bottom = filled.bottom;
        for (content, (left, width)) in filled.contents.into_iter().zip(&columns) {
            fill.uses.join(content.uses);
            let line = fill.line;
            if section.props.line_numbers.is_some() {
                fill.line += numbered_lines(&content);
            }
            fill.parts.push(Part {
                kind: StoryKind::Body,
                story: StoryId::BODY,
                left: 0.0,
                top: 0.0,
                area: Area {
                    left: *left,
                    top,
                    right: left + width,
                    bottom: fill.body.bottom,
                },
                content: Rc::new(content),
                turn: None,
                section: start.section,
                line,
            });
        }
        let is_endless = arrangement.is_endless();
        let going_on = |token: Token, soft: bool| PageStart {
            first: false,
            number: start.number + i32::from(!is_endless),
            token,
            soft,
            endnotes: None,
            notes: Vec::new(),
            ..start.clone()
        };
        // A page break at the end of a section that the next one follows on a new page is that
        // page already. Behind one at the end of the document is nothing to show.
        let next_starts = self.outline.sections.get(start.section + 1);
        let breaks_twice = filled.stop == Stop::Page
            && filled.next == Token::at(section.nodes.end)
            && next_starts.is_none_or(|next| next.props.start != Some(SectionStart::Continuous));
        if filled.stop != Stop::End && !breaks_twice {
            return Ok((
                bottom,
                Some(going_on(filled.next, filled.stop == Stop::Full)),
            ));
        }
        // All of the section is placed; its endnotes come next.
        let last = start.section + 1 == self.outline.sections.len();
        let at_section = section.notes[1].position == Some(NotePosition::SectionEnd) && !is_endless;
        if at_section || last {
            let range = if at_section {
                section.nodes.clone()
            } else {
                0..self.outline.nodes.len()
            };
            let notes = self.endnotes(range);
            let (note, token) = start.endnotes.clone().unwrap_or_default();
            if note < notes.len() {
                let (end, rest) =
                    self.place_endnotes(fill, &notes, (note, token), columns[0], bottom)?;
                bottom = end;
                if rest.is_some() {
                    let token = Token::at(section.nodes.end);
                    return Ok((
                        bottom,
                        Some(PageStart {
                            endnotes: rest,
                            ..going_on(token, true)
                        }),
                    ));
                }
            }
        }
        if last {
            return Ok((bottom, None));
        }
        Ok((bottom, Some(self.next_section(start))))
    }

    /// The start of the section behind the one of a page.
    fn next_section(&self, start: &PageStart) -> PageStart {
        let section = start.section + 1;
        let props = &self.outline.sections[section].props;
        let numbers = props.page_numbers.clone().unwrap_or_default();
        let number = numbers.start.unwrap_or(start.number + 1);
        let number = if self.arrangement().is_endless() {
            1
        } else {
            number
        };
        let blank = match props.start {
            _ if self.arrangement() != Arrangement::Print => false,
            Some(SectionStart::OddPage) => number % 2 == 0,
            Some(SectionStart::EvenPage) => number % 2 != 0,
            _ => false,
        };
        let restarts = props
            .line_numbers
            .is_some_and(|lines| lines.restart != LineNumberRestart::Continuous);
        PageStart {
            section,
            first: true,
            token: Token::at(self.outline.sections[section].nodes.start),
            // A section that goes on on the same page shares its number.
            number,
            blank,
            soft: false,
            notes: Vec::new(),
            endnotes: None,
            line: if restarts { 0 } else { start.line },
        }
    }

    fn fill_columns(
        &self,
        fill: &mut Fill<'_>,
        start: &PageStart,
        columns: &[(f64, f64)],
        top: f64,
        bottom: f64,
        below: bool,
    ) -> Result<Filled, Again> {
        let section = &self.outline.sections[start.section];
        let pitch = section
            .props
            .grid
            .filter(|grid| grid.kind != GridKind::Default && grid.line_pitch > 0);
        let pitch = pitch.map_or(0.0, |grid| twips(grid.line_pitch));
        let mut filled = Filled {
            contents: Vec::new(),
            stop: Stop::End,
            next: start.token.clone(),
            bottom: top,
        };
        let mut soft = start.soft;
        let is_endless = self.arrangement().is_endless();
        let began = |block: usize| self.old.as_ref().and_then(|old| old.began(block));
        for (index, (left, width)) in columns.iter().enumerate() {
            let mut flow = Flow::new(
                &self.context,
                fill.live,
                fill.place,
                &mut fill.exclusions,
                (*left, *width),
                (top, bottom),
            );
            flow.pitch = pitch;
            if is_endless {
                flow.ends = Some(Ends {
                    least: PARTS.0,
                    usual: PARTS.1,
                    most: PARTS.1 * 2.0,
                    began: &began,
                });
            } else {
                flow.notes = Some(&mut fill.notes);
            }
            flow.settled = fill.settled;
            flow.soft = soft;
            flow.page_top = index == 0 && !below;
            flow.forced = !below;
            let flowed = flow.run(&self.outline.nodes, section.nodes.end, filled.next.clone())?;
            // The block that did not fit, and the one it may join, were looked at.
            fill.reach = fill.reach.max(flowed.looked);
            filled.bottom = filled.bottom.max(flowed.content.height);
            filled.contents.push(flowed.content);
            filled.next = flowed.next;
            filled.stop = flowed.stop;
            soft = flowed.stop == Stop::Full;
            if matches!(flowed.stop, Stop::End | Stop::Page) {
                break;
            }
        }
        // A column break in the last column leads to the next page.
        if filled.stop == Stop::Column {
            filled.stop = Stop::Page;
        }
        Ok(filled)
    }

    /// The endnotes that blocks refer to.
    fn endnotes(&self, range: std::ops::Range<usize>) -> Vec<NoteAt> {
        let mut notes = Vec::new();
        let nodes = &self.outline.nodes[range.start..range.end.min(self.outline.nodes.len())];
        // An endless page has no foot, so the footnotes are at its end too.
        for endnotes in [false, true] {
            let mut known = self.context.document.notes(endnotes).iter();
            let is_wanted = endnotes || self.arrangement().is_endless();
            if is_wanted && known.any(|note| note.separator.is_none()) {
                collect_notes(nodes, endnotes, &mut notes);
            }
        }
        notes
    }

    #[allow(clippy::type_complexity)] // The rest of the notes is stored as it is.
    fn place_endnotes(
        &self,
        fill: &mut Fill<'_>,
        notes: &[NoteAt],
        from: (usize, Token),
        (left, width): (f64, f64),
        top: f64,
    ) -> Result<(f64, Option<(usize, Token)>), Again> {
        let context = &self.context;
        let bottom = fill.body.bottom - fill.notes.height();
        let mut y = top;
        let goes_on = from != (0, Token::default());
        let line = separator(context, true, goes_on, width);
        let height = line.as_ref().map_or(14.0, |(_, content)| content.height);
        if y + height > bottom && y > fill.body.top {
            return Ok((y, Some(from)));
        }
        match line {
            Some((story, content)) => fill.parts.push(Part {
                kind: StoryKind::NoteSeparator,
                story,
                left,
                top: y,
                area: Area {
                    left,
                    top: y,
                    right: left + width,
                    bottom: y + height,
                },
                content,
                turn: None,
                section: 0,
                line: 0,
            }),
            None => fill
                .rules
                .push(((left, y + height / 2.0), (left + 192.0, y + height / 2.0))),
        }
        y += height;
        let (first, mut token) = from;
        let place = Place::cell(width);
        for (index, note) in notes.iter().enumerate().skip(first) {
            let story = context.story(note.story, Some(&note.number));
            let outline = story.outline.borrow();
            let mut exclusions = Exclusions::default();
            let from = std::mem::take(&mut token);
            let mut flow = Flow::new(
                context,
                fill.live,
                &place,
                &mut exclusions,
                (0.0, width),
                (0.0, bottom - y),
            );
            flow.settled = true;
            flow.forced = y <= fill.body.top + height + 0.1;
            flow.soft = from != Token::default();
            let flowed = flow.run(&outline.nodes, outline.nodes.len(), from.clone())?;
            let height = flowed.content.height;
            if !flowed.content.blocks.is_empty() {
                fill.parts.push(Part {
                    kind: StoryKind::Endnote,
                    story: note.story,
                    left,
                    top: y,
                    area: Area {
                        left,
                        top: y,
                        right: left + width,
                        bottom: y + height,
                    },
                    content: Rc::new(flowed.content),
                    turn: None,
                    section: 0,
                    line: 0,
                });
            }
            y += height;
            if flowed.stop != Stop::End {
                return Ok((y, Some((index, flowed.next))));
            }
        }
        Ok((y, None))
    }

    /// Places the footnotes at the foot of the page, or right below the text.
    fn place_notes(&self, fill: &mut Fill<'_>, section: &Section) {
        if fill.notes.items.is_empty() {
            return;
        }
        let context = &self.context;
        let (left, width) = (fill.body.left, fill.notes.width);
        let position = section.notes[0].position;
        let used = fill
            .parts
            .iter()
            .filter(|part| part.kind == StoryKind::Body)
            .map(|part| part.content.height)
            .fold(fill.body.top, f64::max);
        let height = fill.notes.height();
        let mut y = fill.body.bottom - height;
        if position == Some(NotePosition::BeneathText) && self.arrangement().has_edges() {
            y = y.min(used);
        }
        let goes_on = fill.notes.items[0].goes_on;
        let line = separator(context, false, goes_on, width)
            .or_else(|| separator(context, false, false, width));
        match line {
            Some((story, content)) => fill.parts.push(Part {
                kind: StoryKind::NoteSeparator,
                story,
                left,
                top: y,
                area: Area {
                    left,
                    top: y,
                    right: left + width,
                    bottom: y + fill.notes.separator,
                },
                content,
                turn: None,
                section: 0,
                line: 0,
            }),
            None => {
                let middle = y + fill.notes.separator / 2.0;
                fill.rules.push((
                    (left, middle),
                    (left + if goes_on { width } else { 192.0 }, middle),
                ));
            }
        }
        y += fill.notes.separator;
        for item in &fill.notes.items {
            fill.parts.push(Part {
                kind: StoryKind::Footnote,
                story: item.note.story,
                left,
                top: y,
                area: Area {
                    left,
                    top: y,
                    right: left + width,
                    bottom: y + item.height,
                },
                content: item.content.clone(),
                turn: None,
                section: 0,
                line: 0,
            });
            y += item.height;
        }
    }
}

/// How the text of a section is turned.
fn turns(section: &SectionProps) -> i32 {
    section.text_direction.map_or(0, TextDirection::turns)
}

/// How many lines of a content have a number.
fn numbered_lines(content: &Content) -> i32 {
    let count = |fragment: &Fragment| match &fragment.kind {
        FragmentKind::Paragraph(paragraph)
            if paragraph.node.props().suppress_line_numbers != Some(true) =>
        {
            let lines = paragraph.boxes().iter();
            lines.filter(|line| !line.beside).count() as i32
        }
        _ => 0,
    };
    content.blocks.iter().map(count).sum()
}

/// The columns of a section, filled.
struct Filled {
    contents: Vec<Content>,
    stop: Stop,
    next: Token,
    bottom: f64,
}

/// The size of what is on a page, with some room beside and below it.
fn extent(parts: &[Part], below: f64) -> (f64, f64) {
    let (mut right, mut bottom) = (0.0_f64, 0.0_f64);
    for part in parts {
        right = right.max(part.area.right);
        bottom = bottom.max(part.top + part.content.height);
        for fragment in &part.content.blocks {
            if let FragmentKind::Table(table) = &fragment.kind {
                right = right.max(part.left + table.left + table.width);
            }
        }
        for float in &part.content.floats {
            right = right.max(part.left + float.left + float.width);
            bottom = bottom.max(part.top + float.top + float.height);
        }
    }
    (right + EDGE, (bottom + below).ceil().max(1.0))
}

fn collect_notes(nodes: &[Node], endnotes: bool, notes: &mut Vec<NoteAt>) {
    for node in nodes {
        match node {
            Node::Paragraph(node) if !node.notes.borrow().is_empty() => {
                let objects = node
                    .paragraph()
                    .runs
                    .iter()
                    .filter_map(|run| run.content.object());
                let marks = objects.filter(|object| {
                    matches!(***object, Object::Note { .. } | Object::NoteNumber { .. })
                });
                for (object, number) in marks.zip(node.notes.borrow().iter()) {
                    if let Object::Note { endnote, story, .. } = &**object {
                        if *endnote == endnotes {
                            notes.push(NoteAt {
                                at: 0,
                                endnote: endnotes,
                                story: *story,
                                number: number.clone(),
                            });
                        }
                    }
                }
            }
            Node::Table(table) => {
                for cell in table.rows.iter().flat_map(|row| &row.cells) {
                    collect_notes(&cell.nodes, endnotes, notes);
                }
            }
            _ => {}
        }
    }
}

/// The stories of the text boxes in content.
fn collect_stories(content: &Content, stories: &mut Vec<StoryId>) {
    for float in &content.floats {
        match &float.content {
            FloatContent::Drawing(object) => {
                if let Object::Drawing(drawing) = &**object {
                    stories.extend(&drawing.stories);
                }
            }
            FloatContent::Blocks(content) => collect_stories(content, stories),
        }
    }
    for fragment in &content.blocks {
        match &fragment.kind {
            FragmentKind::Paragraph(paragraph) => {
                for run in &paragraph.node.paragraph().runs {
                    if let Some(Object::Drawing(drawing)) =
                        run.content.object().map(|object| &**object)
                    {
                        stories.extend(&drawing.stories);
                    }
                }
            }
            FragmentKind::Table(table) => {
                for cell in &table.cells {
                    collect_stories(&cell.content, stories);
                }
            }
        }
    }
}

pub(crate) type Stories = RefCell<FxHashMap<StoryId, Rc<StoryNodes>>>;
