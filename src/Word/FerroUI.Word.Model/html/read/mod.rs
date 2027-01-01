//! Reads pages into documents.

mod list;
mod look;
mod math;
mod picture;
mod side;
mod styles;
mod table;
mod text;

use super::css::sheet::{clean, declarations, Declaration, Sheet};
use super::css::value::{length, words, Units};
use super::data::join;
use super::tree::{parse, Element, Kind, NodeId, Tree, NONE, ROOT};
use crate::content::*;
use crate::props::*;
use crate::{Document, Note, Str};
use list::{Lists, OpenList};
use look::{Align, BreakKind, Display, Look, Marker, Own, Styler};
use rustc_hash::{FxHashMap, FxHashSet};
use side::twips;
use smallvec::SmallVec;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
pub(super) use styles::CLASSES;
use table::OpenTable;
use text::{make_rule, Open};

/// Gives the data and the content type of a picture by its address.
pub type Pictures<'p> = &'p dyn Fn(&str) -> Option<(Vec<u8>, String)>;

/// Reads a page. The result says also whether the last paragraph ends in it.
pub(super) fn read(
    text: &str,
    pictures: Option<Pictures<'_>>,
    is_fragment: bool,
) -> (Document, bool) {
    let mut tree = parse(text.strip_prefix('\u{FEFF}').unwrap_or(text));
    let texts: Vec<_> = tree.sheets.iter().map(|text| clean(text)).collect();
    let sheet = Sheet::new(texts.iter().map(|text| &**text));
    let count = tree.nodes.len() as NodeId;
    let kind = kind_of(&tree, &sheet);
    let examples = styles::add_examples(&mut tree, &sheet);
    let mut reader = Reader::new(&tree, &sheet, kind, pictures, is_fragment, count);
    reader.define_styles(&examples);
    reader.find_notes();
    reader.page();
    reader.finish()
}

/// What an element and the text in it have around them.
#[derive(Clone)]
struct Level {
    look: Rc<Look>,
    block: Rc<Block>,
    wrap: Option<Arc<Wrap>>,
    list: Option<Rc<OpenList>>,
    /// The bookmark that ends with the element.
    bookmark: Option<u32>,
    /// Rows and cells belong to the last table that is open.
    in_cells: bool,
    end: End,
}

/// What the end of an element means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Inline,
    Block,
    Cell,
    Caption,
    Row,
    Table,
    TextBox,
}

/// The element that makes the paragraphs of the text in it.
#[derive(Debug)]
struct Block {
    node: NodeId,
    props: Arc<ParagraphProps>,
    mark: Arc<RunProps>,
    /// The space below in points.
    after: f64,
    /// Space that is below the element anyway.
    after_padding: f64,
    /// The item of a list whose first paragraph is not there yet.
    item: Cell<Option<list::Item>>,
    /// A paragraph was made for the element.
    used: Cell<bool>,
    break_after: Option<BreakKind>,
    /// The element is seen also when nothing is in it.
    is_seen: bool,
    page: Option<Str>,
    /// The element around in the same cell.
    parent: Option<Rc<Block>>,
}

/// A place where blocks are collected: a story or a cell.
#[derive(Debug, Default)]
struct Frame {
    blocks: Vec<Arc<crate::content::Block>>,
    open: Option<Open>,
    /// The space that the elements around the next paragraph want above it, and that of the
    /// element itself, in points.
    space: f64,
    own_space: f64,
    /// The space below the last paragraph.
    after: f64,
    /// A table is above, which has no space of its own.
    is_below_table: bool,
    /// The next paragraph begins a page.
    begins_page: bool,
    /// Points for the next paragraph.
    points: Vec<PointKind>,
    /// Fields that did not end yet, and whether their code goes on.
    fields: Vec<bool>,
}

/// The note a reference leads to.
#[derive(Clone, Copy, Debug)]
struct NoteTarget {
    /// The element with the text of the note.
    content: NodeId,
    endnote: bool,
}

struct Reader<'t> {
    tree: &'t Tree<'t>,
    sheet: &'t Sheet<'t>,
    kind: look::Kind,
    document: Document,
    pictures: Option<Pictures<'t>>,
    /// The address that others in the page are relative to.
    base: &'t str,
    known_pictures: FxHashMap<String, Option<picture::Known>>,
    is_fragment: bool,
    /// The nodes that are wanted.
    range: std::ops::Range<NodeId>,
    frames: Vec<Frame>,
    tables: Vec<OpenTable>,
    lists: Lists,
    /// The identifiers of styles by their names.
    styles: FxHashMap<String, Str>,
    classes: FxHashMap<String, Option<(String, bool)>>,
    /// The elements that links lead to.
    ids: FxHashMap<&'t str, NodeId>,
    targets: FxHashSet<&'t str>,
    bookmarks: FxHashMap<Str, u32>,
    /// By the links that are references.
    notes: FxHashMap<NodeId, NoteTarget>,
    /// The elements that are read where their reference is.
    note_content: FxHashMap<NodeId, bool>,
    /// The links from a note back to its reference.
    back_links: FxHashMap<NodeId, bool>,
    /// The note that is read.
    note: Option<bool>,
    /// The element of the last paragraph that has an end.
    last_block: NodeId,
    ends_whole: bool,
    /// The name of the page of the section that ended last.
    page: Option<Str>,
    section_ended: bool,
    /// How the section that begins does so, and the same for the one after it.
    start: Option<SectionStart>,
    next_start: Option<SectionStart>,
    boxes: Vec<Own>,
    picture_count: u32,
}

impl<'t> Reader<'t> {
    fn new(
        tree: &'t Tree<'t>,
        sheet: &'t Sheet<'t>,
        kind: look::Kind,
        pictures: Option<Pictures<'t>>,
        is_fragment: bool,
        count: NodeId,
    ) -> Self {
        let range = tree.fragment.filter(|_| is_fragment).unwrap_or((0, count));
        Self {
            tree,
            sheet,
            kind,
            document: Document::blank(),
            pictures,
            base: "",
            known_pictures: FxHashMap::default(),
            is_fragment,
            range: range.0..range.1,
            frames: vec![Frame::default()],
            tables: Vec::new(),
            lists: Lists::default(),
            styles: FxHashMap::default(),
            classes: FxHashMap::default(),
            ids: FxHashMap::default(),
            targets: FxHashSet::default(),
            bookmarks: FxHashMap::default(),
            notes: FxHashMap::default(),
            note_content: FxHashMap::default(),
            back_links: FxHashMap::default(),
            note: None,
            last_block: NONE,
            ends_whole: false,
            page: None,
            section_ended: false,
            start: None,
            next_start: None,
            boxes: Vec::new(),
            picture_count: 0,
        }
    }

    fn frame(&mut self) -> &mut Frame {
        if self.frames.is_empty() {
            self.frames.push(Frame::default());
        }
        let last = self.frames.len() - 1;
        &mut self.frames[last]
    }

    /// How an element looks in one that looks like `parent`.
    fn style(&self, node: NodeId, element: &Element<'_>, parent: &Look, tag: &str) -> (Look, Own) {
        let mut styler = Styler::new(parent, self.kind);
        styler.tag(tag);
        styler.attributes(element);
        let rules = self
            .sheet
            .index
            .rules_for(&self.sheet.rules, self.tree, node);
        let style = element.attr("style").unwrap_or("");
        let inline: SmallVec<[Declaration<'_>; 12]> = declarations(style)
            .map(|mut declaration| {
                if declaration.value.contains("var(") {
                    let value = self.sheet.resolved(&declaration.value).into_owned();
                    declaration.value = value.into();
                }
                declaration
            })
            .collect();
        let mut all: SmallVec<[(&str, &str); 32]> = SmallVec::new();
        for important in [false, true] {
            let rules = rules
                .iter()
                .flat_map(|rule| self.sheet.rules[*rule as usize].block.iter());
            all.extend(
                rules
                    .chain(&inline)
                    .filter(|declaration| declaration.important == important)
                    .map(|declaration| (&*declaration.name, &*declaration.value)),
            );
        }
        styler.declarations(all.iter().copied());
        let (look, mut own) = styler.finish(tag);
        let is_of_word = || {
            element
                .attr("class")
                .is_some_and(|class| class.starts_with("Mso"))
        };
        if rules.is_empty() && is_of_word() {
            // The page came without its styles: they are those that the program has.
            own.is_unknown = true;
            let states = |name: &str| all.iter().any(|(known, _)| known.starts_with(name));
            if tag == "p" && !states("margin") {
                own.margin = [None; 4];
            }
        }
        (look, own)
    }

    /// Reads all of the page.
    fn page(&mut self) {
        self.head();
        let look = Rc::new(Look::default());
        let level = Level {
            block: Rc::new(self.plain_block(ROOT)),
            look,
            wrap: None,
            list: None,
            bookmark: None,
            in_cells: false,
            end: End::Block,
        };
        let root = self.tree.element(ROOT).cloned().unwrap_or_default();
        let (look, _) = self.style(ROOT, &root, &level.look, "html");
        let level = Level {
            look: Rc::new(Look {
                left: 0.0,
                right: 0.0,
                back: None,
                borders: None,
                ..look
            }),
            ..level
        };
        self.walk(ROOT, level);
        let is_open = self.frame().open.is_some();
        self.end_paragraph();
        let is_cut = is_open || self.tree.cut.contains(&self.last_block);
        self.ends_whole = !is_cut && self.last_block != NONE || self.ends_whole;
    }

    fn plain_block(&self, node: NodeId) -> Block {
        Block {
            node,
            props: Arc::new(ParagraphProps {
                before: Some(0),
                after: Some(0),
                ..ParagraphProps::default()
            }),
            mark: Arc::default(),
            after: 0.0,
            after_padding: 0.0,
            item: Cell::new(None),
            used: Cell::new(false),
            break_after: None,
            is_seen: false,
            page: None,
            parent: None,
        }
    }

    /// What the head says about the page.
    fn head(&mut self) {
        let tree = self.tree;
        for (node, element) in elements(tree) {
            match &*element.name {
                "title" => {
                    let title = tree.text_of(node);
                    let title = title.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
                    if !title.is_empty() && self.document.core.title.is_none() {
                        self.document.core.title = Some(title);
                    }
                }
                "base" if self.base.is_empty() => {
                    self.base = element.attr("href").unwrap_or("").trim();
                }
                "meta" => {
                    let Some(content) = element.attr("content").filter(|text| !text.is_empty())
                    else {
                        continue;
                    };
                    let core = &mut self.document.core;
                    let slot = match &*element.attr("name").unwrap_or("").to_ascii_lowercase() {
                        "author" => &mut core.creator,
                        "keywords" => &mut core.keywords,
                        "description" => &mut core.description,
                        "subject" => &mut core.subject,
                        _ => continue,
                    };
                    *slot = Some(content.to_owned());
                }
                "body" => break,
                _ => {}
            }
        }
        if let Some(language) = tree.element(ROOT).and_then(|element| element.attr("lang")) {
            let language = language.trim();
            if !language.is_empty() && language.len() < 30 {
                let styles = Arc::make_mut(&mut self.document.styles);
                Arc::make_mut(&mut styles.run_defaults).language = Some(language.into());
            }
        }
    }

    /// Goes through all in a node, from its start to its end, without calling itself.
    fn walk(&mut self, top: NodeId, level: Level) {
        let tree = self.tree;
        let mut levels = vec![level];
        let mut node = tree.nodes[top as usize].first;
        while node != NONE {
            let Some(parent) = levels.last().cloned() else {
                return;
            };
            if let Some(level) = self.enter(node, parent) {
                let first = tree.nodes[node as usize].first;
                if first != NONE {
                    levels.push(level);
                    node = first;
                    continue;
                }
                self.leave(level);
            }
            while node != NONE {
                let next = tree.nodes[node as usize].next;
                if next != NONE {
                    node = next;
                    break;
                }
                node = tree.nodes[node as usize].parent;
                if node == top {
                    return;
                }
                if let Some(level) = levels.pop() {
                    self.leave(level);
                }
            }
        }
    }

    fn is_wanted(&self, node: NodeId) -> bool {
        self.range.contains(&node)
    }

    /// Starts an element or adds text. Nothing comes back for what is not looked into.
    fn enter(&mut self, node: NodeId, parent: Level) -> Option<Level> {
        let tree = self.tree;
        let element = match &tree.nodes[node as usize].kind {
            Kind::Text(text) => {
                if self.is_wanted(node) {
                    self.add_text(text, &parent);
                }
                return None;
            }
            Kind::Element(element) => element,
        };
        let name = &*element.name;
        // Text between rows, and what is around the fragment of a clipboard.
        if self.note_content.contains_key(&node) {
            return None;
        }
        if let Some(target) = self.notes.get(&node).copied() {
            self.add_note(target, element, node, &parent);
            return None;
        }
        if let Some(endnote) = self.back_links.get(&node).copied() {
            if self.note.is_some() {
                let name = note_style(endnote);
                let mut run = (*parent.look.run).clone();
                run.style = Some(self.need_style(name));
                run.vertical = None;
                self.add_object(Object::NoteNumber { endnote }, &Arc::new(run), &parent);
                return None;
            }
        }
        if name.contains(':') {
            return self.foreign(node, element, parent);
        }
        let revision = self.revision(element);
        let tag = if revision.is_some() { "span" } else { name };
        let (mut look, mut own) = self.style(node, element, &parent.look, tag);
        if own.display == Display::None {
            if own.is_hidden_by_word {
                Arc::make_mut(&mut look.run).vanish = Some(true);
            } else {
                return None;
            }
        }
        if matches!(
            &*own.special,
            "ignore"
                | "comment"
                | "footnote-separator"
                | "footnote-continuation-separator"
                | "footnote-continuation-notice"
        ) || matches!(&*own.role, "comment-list" | "comment" | "header" | "footer")
            || element
                .attr("class")
                .is_some_and(|class| class.contains("msocomanchor"))
        {
            return None;
        }
        if self.field_part(&own, &look, &parent) {
            return None;
        }
        if let Some(count) = own.tab_count {
            if self.is_wanted(node) {
                for _ in 0..count.min(100) {
                    self.add_units("\t", &look.run, &parent);
                }
            }
            return None;
        }
        let wrap = match revision {
            Some(revision) => Some(Wrap::new(parent.wrap.clone(), WrapKind::Revision(revision))),
            None => parent.wrap.clone(),
        };
        let mut level = Level {
            look: Rc::new(look),
            wrap,
            ..parent.clone()
        };
        level.bookmark = None;
        level.end = End::Inline;
        if element.attr("class") == Some("Apple-converted-space") {
            Rc::make_mut(&mut level.look).is_space = true;
        }
        if let Some(frame) = &own.frame {
            if element.attr("class") == Some("TextBox") {
                return self.start_box(own, level);
            }
            Rc::make_mut(&mut level.look).frame = Some(Arc::new(frame.clone()));
            // These are only for programs that do not know frames.
            own.margin = Default::default();
            own.padding = Default::default();
        }
        match name {
            "br" => {
                if own.is_section_break && self.is_wanted(node) {
                    let is_page = own.before == Some(BreakKind::Page);
                    self.next_start = (!is_page).then_some(SectionStart::Continuous);
                }
                if self.is_wanted(node) {
                    self.add_break(element, &own, &level);
                }
                return None;
            }
            "img" => {
                if self.is_wanted(node) {
                    self.add_picture(element, &own, &level);
                }
                return None;
            }
            "input" | "select" => {
                self.add_control(node, element, &level);
                return None;
            }
            "ruby" => {
                if self.add_ruby(node, &level) {
                    return None;
                }
            }
            "math" => {
                if self.is_wanted(node) && self.add_math(node, &level) {
                    return None;
                }
            }
            "wbr" => {
                if self.frame().open.is_some() {
                    self.add_text("\u{200B}", &level);
                }
                return None;
            }
            "q" => self.add_text("“", &level),
            "thead" | "tbody" | "tfoot" | "colgroup" | "tr" | "td" | "th" | "caption"
                if !level.in_cells =>
            {
                return Some(level);
            }
            "col" if !level.in_cells => return None,
            "table" => return self.start_table(element, &own, level),
            "thead" | "tbody" | "tfoot" | "colgroup" => {
                return self.start_rows(name, element, &own, level);
            }
            "col" => {
                self.add_column(element, &own);
                return None;
            }
            "tr" => return self.start_row(&own, level),
            "td" | "th" => return self.start_cell(node, element, &own, level),
            "caption" => {
                self.frames.push(Frame::default());
                level.end = End::Caption;
                level.look = Rc::new(Look {
                    left: 0.0,
                    right: 0.0,
                    ..(*level.look).clone()
                });
                level.block = Rc::new(self.block(node, element, &level.look, &own, None));
                return Some(level);
            }
            "a" => self.start_link(element, &mut level),
            _ => {}
        }
        if own.display == Display::Block {
            return Some(self.start_block(node, element, own, level));
        }
        let style = self.class_style(element, true);
        if let Some(style) = style {
            let mut look = (*level.look).clone();
            Arc::make_mut(&mut look.run).style = Some(style);
            level.look = Rc::new(look);
        }
        if name != "a" {
            self.start_bookmark(element, &mut level);
        }
        Some(level)
    }

    fn leave(&mut self, level: Level) {
        if let Some(id) = level.bookmark {
            self.add_point(PointKind::BookmarkEnd { id });
        }
        match level.end {
            End::Inline => {}
            End::Block => self.end_block(&level.block),
            End::Cell => {
                self.end_block(&level.block);
                self.end_cell();
            }
            End::Caption => {
                self.end_paragraph();
                let frame = self.frames.pop().unwrap_or_default();
                if let Some(table) = self.tables.last_mut() {
                    table.caption.extend(frame.blocks);
                }
            }
            End::Row => self.end_row(),
            End::TextBox => self.end_box(&level),
            End::Table => self.end_table(&level),
        }
    }

    /// Elements of other languages: those of Office in the pages of Word.
    fn foreign(&mut self, node: NodeId, element: &Element<'_>, parent: Level) -> Option<Level> {
        match &*element.name {
            "m:omath" | "m:omathpara" => {
                if self.is_wanted(node) {
                    self.add_office_math(node, &parent);
                }
                None
            }
            "o:p" if self.is_wanted(node) && self.add_mark(&self.tree.text_of(node), &parent) => {
                None
            }
            name if name.starts_with("v:") || name.starts_with("m:") => None,
            _ => Some(Level {
                bookmark: None,
                end: End::Inline,
                ..parent
            }),
        }
    }

    /// The change that an element stands for.
    fn revision(&self, element: &Element<'_>) -> Option<Revision> {
        let class = element.attr("class").unwrap_or("");
        let kind = match &*element.name {
            "ins" => RevisionKind::Inserted,
            "del" => RevisionKind::Deleted,
            "span" if class == "msoIns" => RevisionKind::Inserted,
            "span" if class == "msoDel" => RevisionKind::Deleted,
            _ => return None,
        };
        let (cite, date) = (element.attr("cite"), element.attr("datetime"));
        if cite.is_none() && date.is_none() && !class.starts_with("mso") {
            return None;
        }
        let name = cite.unwrap_or("").trim();
        let name = name.strip_prefix("mailto:").unwrap_or(name);
        let date = date
            .map(str::trim)
            .filter(|date| date.len() >= 10 && date.len() < 40);
        Some(Revision {
            kind,
            author: Author {
                name: (&*super::decoded(name)).into(),
                date: date.map(|date| match date.len() {
                    10 => format!("{date}T00:00:00Z").as_str().into(),
                    16 => format!("{date}:00Z").as_str().into(),
                    19 => format!("{date}Z").as_str().into(),
                    _ => date.into(),
                }),
            },
        })
    }

    /// Starts a paragraph or an element with several.
    fn start_block(
        &mut self,
        node: NodeId,
        element: &Element<'_>,
        own: Own,
        mut level: Level,
    ) -> Level {
        self.end_paragraph();
        let name = &*element.name;
        let parent = level.look.clone();
        let mut look = (*parent).clone();
        // The edges of the page are those of the paper.
        let is_page = matches!(name, "body" | "html");
        if !is_page {
            self.set_box(&mut look, &own, &parent);
        } else if name == "body" {
            self.start_body(&own, &mut look);
        }
        if let Some(style) = self.class_style(element, false) {
            look.style = Some(style);
        } else if matches!(name, "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
            && element.attr("class") == Some("MsoNormal")
        {
            look.style = None;
        }
        let is_list = matches!(name, "ul" | "ol" | "menu" | "dir");
        if is_list {
            level.list = Some(Rc::new(OpenList::new(
                level.list.take(),
                name == "ol",
                element
                    .attr("start")
                    .and_then(|start| start.trim().parse().ok()),
            )));
        }
        let mut list = None;
        if let Some(word) = &own.list {
            let first = own.margin[3].is_some();
            if own.is_unknown && own.margin[3].is_none() {
                look.left += 36.0 * f64::from(word.level + 1);
            }
            list = Some(self.word_list(word, node, &look, first));
        } else if name == "li" {
            let value = element
                .attr("value")
                .and_then(|value| value.trim().parse().ok());
            list = match (&level.list, &look.marker) {
                (_, Some(Marker::None)) => None,
                (Some(open), marker) => {
                    Some(
                        self.lists
                            .item(open, marker.as_ref(), value, twips(look.left)),
                    )
                }
                // An item without a list around it.
                (None, marker) => {
                    let open = Rc::new(OpenList::new(None, false, None));
                    look.left += 36.0;
                    Some(
                        self.lists
                            .item(&open, marker.as_ref(), value, twips(look.left)),
                    )
                }
            };
        }
        let space = own.margin[0].unwrap_or(0.0);
        let padding = own.outer_padding(0);
        let is_plain = is_list && own.margin[0] == own.margin[2];
        let frame = self.frame();
        frame.space = frame.space.max(frame.own_space);
        frame.own_space = if is_page || is_plain {
            0.0
        } else {
            space.max(0.0)
        };
        frame.space += if is_page { 0.0 } else { padding };
        if own.before == Some(BreakKind::Page) {
            frame.begins_page = true;
        }
        let look = Rc::new(look);
        let mut block = self.block(node, element, &look, &own, list);
        block.parent = Some(level.block.clone());
        if name == "hr" {
            make_rule(&mut block, &own, element);
        }
        level.block = Rc::new(block);
        level.look = look;
        level.end = End::Block;
        self.start_bookmark(element, &mut level);
        level
    }

    /// The paragraph that the text in an element makes.
    fn block(
        &mut self,
        node: NodeId,
        element: &Element<'_>,
        look: &Look,
        own: &Own,
        list: Option<list::Item>,
    ) -> Block {
        let name = &*element.name;
        let is_rtl = look.rtl == Some(true);
        let mut props = ParagraphProps {
            style: look.style.clone(),
            right_to_left: look.rtl,
            keep_next: own.keep_next,
            keep_lines: own.keep_lines,
            widow_control: own.widow_control,
            outline_level: own.outline_level,
            contextual_spacing: own.is_contextual,
            suppress_line_numbers: own.no_line_numbers.then_some(true),
            snap_to_grid: own.snaps,
            borders: look.borders.clone(),
            frame: look.frame.clone(),
            ..ParagraphProps::default()
        };
        props.tabs = own.tabs.clone();
        let (start, end) = if is_rtl {
            (look.right, look.left)
        } else {
            (look.left, look.right)
        };
        let (start, end) = (twips(start), twips(end));
        // The marker of an item hangs in front of it, whatever its text does.
        let first = look.first_line.filter(|first| name != "li" || *first > 0);
        let first = own.hanging.or(first);
        let is_numbered = list.is_some();
        let states = |side: usize, value: i32| own.margin[side].is_some() || value != 0;
        let (left, right) = if is_rtl { (1, 3) } else { (3, 1) };
        props.indent_end = states(right, end).then_some(end);
        props.indent_start = states(left, start).then_some(start);
        props.first_line = first;
        let align = look.align.map(|align| match (align, is_rtl) {
            (Align::Left, false) | (Align::Right, true) | (Align::Start, _) => Justification::Start,
            (Align::Left, true) | (Align::Right, false) | (Align::End, _) => Justification::End,
            (Align::Center, _) => Justification::Center,
            (Align::Justify, _) => Justification::Both,
        });
        props.justification = align;
        if let Some((line, rule)) = look.line {
            props.line = Some(line);
            props.line_rule = Some(rule);
        }
        if own.is_unknown && own.margin[3].is_none() && list.is_none() {
            // The style says it.
            props.indent_start = None;
        }
        if let Some(shading) = own.shading {
            props.shading = Some(shading);
        } else if let Some(back) = look.back {
            props.shading = Some(Shading::fill(Color::Rgb(back)));
        }
        let (top, bottom) = (own.margin[0].unwrap_or(0.0), own.margin[2].unwrap_or(0.0));
        let above = if self.kind.adds_spaces {
            top
        } else {
            top - bottom
        };
        let is_item = name == "li";
        let (before, after) = (twips(above.max(0.0)), twips(bottom.max(0.0)));
        if !own.is_unknown || own.margin[0].is_some() || own.margin[2].is_some() {
            props.before = Some(before);
            props.after = Some(after);
        }
        props.before_auto = own.auto_space[0];
        props.after_auto = own.auto_space[1];
        // Items have no space between them, but below the last one.
        let states_space = own.margin[0].is_some() || own.margin[2].is_some();
        if is_item && !states_space && is_numbered && look.style.is_none() {
            props.style = Some(self.need_style("List Paragraph"));
            (props.before, props.after) = (None, None);
        }
        Block {
            node,
            props: Arc::new(props),
            mark: look.run.clone(),
            after: bottom,
            after_padding: own.outer_padding(2),
            item: Cell::new(list),
            used: Cell::new(false),
            break_after: own.after,
            is_seen: is_item,
            page: own.page.clone().filter(|_| name == "div"),
            parent: None,
        }
    }

    fn end_block(&mut self, block: &Block) {
        // An item without text has a marker, too.
        if block.is_seen && !block.used.get() && self.is_wanted(block.node) {
            self.open_paragraph(block);
        }
        self.end_paragraph();
        let is_page = matches!(
            self.tree.element(block.node).map(|element| &*element.name),
            Some("html" | "body")
        );
        let adds = self.kind.adds_spaces;
        let frame = self.frame();
        if !is_page {
            // An element without text has no space in front of what follows.
            frame.own_space = 0.0;
            let space = block.after.max(0.0);
            let wanted = frame.after.max(space) + block.after_padding;
            if wanted > frame.after + 0.01 && !adds | !block.used.get() {
                frame.after = wanted;
                if let Some(last) = frame.blocks.last_mut() {
                    if let crate::content::Block::Paragraph(last) = Arc::make_mut(last) {
                        Arc::make_mut(&mut last.props).after = Some(twips(wanted));
                    }
                }
            }
        }
        if block.break_after == Some(BreakKind::Page) {
            frame.begins_page = true;
        }
        if let Some(page) = &block.page {
            self.end_section(page.clone());
        }
    }

    /// Colours and the background of the page.
    fn start_body(&mut self, own: &Own, look: &mut Look) {
        if let Some(back) = own.back.filter(|back| *back != [255; 3]) {
            look.behind = Some(back);
            if !self.is_fragment {
                let [red, green, blue] = back;
                let mut background =
                    ferroui_openxml::Element::new(ferroui_openxml::Ns::W, "background");
                background.set_attr(
                    ferroui_openxml::Ns::W,
                    "color",
                    format!("{red:02X}{green:02X}{blue:02X}"),
                );
                self.document.background = Some(Arc::new(background));
                let settings = Arc::make_mut(&mut self.document.settings);
                settings.set_flag("displayBackgroundShape", true);
            }
        }
    }

    /// Starts a link, a bookmark or both.
    fn start_link(&mut self, element: &Element<'_>, level: &mut Level) {
        self.start_bookmark(element, level);
        let Some(address) = element.attr("href").map(str::trim) else {
            return;
        };
        let small = address.get(..11).unwrap_or("").to_ascii_lowercase();
        if address.is_empty() || small == "javascript:" {
            return;
        }
        let mut link = Hyperlink::default();
        match address.strip_prefix('#') {
            Some("") => link.anchor = Some("_top".into()),
            Some(anchor) => link.anchor = Some(bookmark_name(&super::decoded(anchor))),
            None => link.target = Some((&*join(self.base, address)).into()),
        }
        let text = |name: &str| {
            let text = element.attr(name)?.trim();
            (!text.is_empty()).then(|| text.into())
        };
        link.tooltip = text("title");
        link.frame = text("target");
        level.wrap = Some(Wrap::new(level.wrap.take(), WrapKind::Hyperlink(link)));
        let style = self.need_style("Hyperlink");
        let mut look = (*level.look).clone();
        Arc::make_mut(&mut look.run).style = Some(style);
        level.look = Rc::new(look);
    }

    /// Starts a bookmark where an element has a name that somebody needs.
    fn start_bookmark(&mut self, element: &Element<'_>, level: &mut Level) {
        let is_link = &*element.name == "a";
        let name = element
            .attr("name")
            .filter(|_| is_link)
            .or_else(|| element.attr("id").filter(|id| self.targets.contains(id)));
        let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) else {
            return;
        };
        let name = bookmark_name(name);
        let id = self.bookmarks.len() as u32;
        if self.bookmarks.contains_key(&name) {
            return;
        }
        self.bookmarks.insert(name.clone(), id);
        self.add_point(PointKind::BookmarkStart {
            id,
            name,
            columns: None,
        });
        level.bookmark = Some(id);
    }

    fn add_point(&mut self, point: PointKind) {
        let frame = self.frame();
        if let Some(open) = &mut frame.open {
            open.points.push(point);
            return;
        }
        // The end of a bookmark goes to the last paragraph when its start did.
        if let PointKind::BookmarkEnd { id } = point {
            let is_waiting = frame.points.iter().any(
                |other| matches!(other, PointKind::BookmarkStart { id: other, .. } if *other == id),
            );
            if !is_waiting {
                if let Some(last) = frame.blocks.last_mut() {
                    if let crate::content::Block::Paragraph(last) = Arc::make_mut(last) {
                        let offset = last.text.len() as u32;
                        last.points.push(Point {
                            offset,
                            kind: PointKind::BookmarkEnd { id },
                        });
                        return;
                    }
                }
            }
        }
        frame.points.push(point);
    }

    /// Finds footnotes and endnotes in the forms of Word, LibreOffice, Google Docs and the
    /// converters of plain text, and the names that links lead to.
    fn find_notes(&mut self) {
        let tree = self.tree;
        for (node, element) in elements(tree) {
            for name in ["id", "name"] {
                if name == "id" || &*element.name == "a" {
                    if let Some(id) = element.attr(name) {
                        self.ids.entry(id).or_insert(node);
                    }
                }
            }
        }
        for (node, element) in elements(tree) {
            let Some(target) = element.attr("href").and_then(|href| href.strip_prefix('#')) else {
                continue;
            };
            if &*element.name != "a" {
                continue;
            }
            self.targets.insert(target);
            let Some(endnote) = is_note_reference(element, target) else {
                continue;
            };
            let Some(content) = self
                .ids
                .get(target)
                .and_then(|node| self.note_element(*node))
            else {
                continue;
            };
            // Each note has one reference, and none is in a note.
            if self.note_content.contains_key(&content)
                || tree.ancestors(node).any(|above| above == content)
            {
                continue;
            }
            self.note_content.insert(content, endnote);
            self.notes.insert(node, NoteTarget { content, endnote });
            let own = [element.attr("id"), element.attr("name")];
            let around = tree.element(tree.nodes[node as usize].parent);
            let around = around.and_then(|element| element.attr("id"));
            let back = tree.all_in(content).find(|node| {
                let href = tree.element(*node).and_then(|element| element.attr("href"));
                let Some(href) = href.and_then(|href| href.strip_prefix('#')) else {
                    return false;
                };
                own.contains(&Some(href)) || around == Some(href)
            });
            if let Some(back) = back {
                self.back_links.insert(back, endnote);
            }
        }
        // The line above the notes, and what Word has around it for other programs.
        let contents: Vec<NodeId> = self.note_content.keys().copied().collect();
        for content in contents {
            self.skip_rule_above(content);
        }
        // Notes in notes would have to be read again and again.
        let inner: Vec<NodeId> = self
            .notes
            .iter()
            .filter(|(node, _)| {
                tree.ancestors(**node)
                    .any(|above| self.note_content.contains_key(&above))
            })
            .map(|(node, _)| *node)
            .collect();
        for node in inner {
            if let Some(target) = self.notes.remove(&node) {
                self.note_content.remove(&target.content);
            }
        }
    }

    /// Finds the line between the text and the notes, when nothing else is between them.
    fn skip_rule_above(&mut self, content: NodeId) {
        let tree = self.tree;
        let mut node = content;
        let mut lines: SmallVec<[NodeId; 4]> = SmallVec::new();
        for _ in 0..40 {
            let previous = tree.nodes[node as usize].previous;
            if previous == NONE {
                node = tree.nodes[node as usize].parent;
                if node == NONE || node == ROOT {
                    return;
                }
                continue;
            }
            node = previous;
            match &tree.nodes[node as usize].kind {
                Kind::Text(text) if text.trim().is_empty() => {}
                Kind::Text(_) => return,
                Kind::Element(_) if self.note_content.contains_key(&node) => return,
                Kind::Element(element) => match &*element.name {
                    "br" => lines.push(node),
                    "hr" => {
                        lines.push(node);
                        // Word has an empty line in front of it.
                        let before = std::iter::successors(Some(node), |node| {
                            Some(tree.nodes[*node as usize].previous).filter(|node| *node != NONE)
                        });
                        let first = before.skip(1).take(3).find(|node| {
                            !matches!(&tree.nodes[*node as usize].kind, Kind::Text(text) if text.trim().is_empty())
                        });
                        let is_break = |node: &NodeId| {
                            tree.element(*node)
                                .is_some_and(|element| &*element.name == "br")
                        };
                        lines.extend(first.filter(is_break));
                        self.note_content
                            .extend(lines.into_iter().map(|line| (line, false)));
                        return;
                    }
                    _ => return,
                },
            }
        }
    }

    /// The element with all of the note that a link leads into.
    fn note_element(&self, node: NodeId) -> Option<NodeId> {
        let tree = self.tree;
        let is_note = |node: NodeId| {
            let Some(element) = tree.element(node) else {
                return false;
            };
            let id = element.attr("id").unwrap_or("");
            let style = element.attr("style").unwrap_or("");
            matches!(&*element.name, "li" | "aside")
                || ["sdfootnote", "sdendnote", "ftn", "edn"]
                    .iter()
                    .any(|start| &*element.name == "div" && id.starts_with(start))
                || style.contains("mso-element:footnote") && !style.contains("-list")
                || style.contains("mso-element:endnote") && !style.contains("-list")
        };
        let around = std::iter::once(node).chain(tree.ancestors(node)).take(8);
        let mut paragraph = None;
        for node in around {
            if is_note(node) {
                return Some(node);
            }
            let name = tree.element(node).map_or("", |element| &*element.name);
            match name {
                "p" => paragraph = paragraph.or(Some(node)),
                "body" | "html" | "td" | "section" => break,
                _ => {}
            }
        }
        paragraph
    }

    fn add_note(
        &mut self,
        target: NoteTarget,
        element: &Element<'_>,
        node: NodeId,
        parent: &Level,
    ) {
        if !self.is_wanted(node) || self.note.is_some() {
            return;
        }
        let _ = element;
        let kind = if target.endnote {
            StoryKind::Endnote
        } else {
            StoryKind::Footnote
        };
        let tables = std::mem::take(&mut self.tables);
        let last_block = self.last_block;
        self.note = Some(target.endnote);
        self.frames.push(Frame::default());
        let level = Level {
            look: Rc::new(Look::default()),
            block: Rc::new(self.plain_block(target.content)),
            wrap: None,
            list: None,
            bookmark: None,
            in_cells: false,
            end: End::Block,
        };
        // The element itself is a part of the note: it can be the paragraph.
        if let Kind::Element(content) = &self.tree.nodes[target.content as usize].kind {
            let (look, own) = self.style(target.content, content, &level.look, &content.name);
            if own.display == Display::Block && &*content.name == "p" {
                let inner = self.start_block(
                    target.content,
                    content,
                    own,
                    Level {
                        look: Rc::new(look),
                        ..level
                    },
                );
                self.walk(target.content, inner.clone());
                self.leave(inner);
            } else {
                self.walk(target.content, level);
            }
        }
        self.end_paragraph();
        let frame = self.frames.pop().unwrap_or_default();
        self.note = None;
        self.tables = tables;
        self.last_block = last_block;
        let mut story = frame.into_story(kind);
        number_note(&mut story, target.endnote);
        let story = self.document.add_story(story);
        let notes = if target.endnote {
            &mut self.document.endnotes
        } else {
            &mut self.document.footnotes
        };
        let notes = Arc::make_mut(notes);
        notes.push(Note {
            id: notes.len() as i32 + 1,
            separator: None,
            story,
        });
        let name = note_style(target.endnote);
        let mut run = (*parent.look.run).clone();
        run.style = Some(self.need_style(name));
        run.vertical = None;
        self.add_object(
            Object::Note {
                endnote: target.endnote,
                story,
                custom_mark: false,
            },
            &Arc::new(run),
            parent,
        );
    }

    /// Starts a box with text. What is in it has nothing of the text around it.
    fn start_box(&mut self, own: Own, mut level: Level) -> Option<Level> {
        if self.boxes.len() >= 8 {
            return Some(level);
        }
        self.end_paragraph();
        self.frames.push(Frame::default());
        self.boxes.push(own);
        level.look = Rc::new(Look {
            run: level.look.run.clone(),
            size: level.look.size,
            ..Look::default()
        });
        level.block = Rc::new(self.plain_block(ROOT));
        level.list = None;
        level.end = End::TextBox;
        Some(level)
    }

    /// Puts a box with text at the end of the paragraph in front of it.
    fn end_box(&mut self, level: &Level) {
        self.end_paragraph();
        let inner = self.frames.pop().unwrap_or_default();
        let Some(own) = self.boxes.pop() else {
            return;
        };
        let story = self
            .document
            .add_story(inner.into_story(StoryKind::TextBox));
        let number = self.picture_count;
        self.picture_count += 1;
        let object = Object::Drawing(picture::text_box(&own, story, number));
        let frame = self.frame();
        if let Some(crate::content::Block::Paragraph(last)) =
            frame.blocks.last_mut().map(Arc::make_mut)
        {
            last.push_object(object, &Arc::default(), None);
            return;
        }
        self.add_object(object, &Arc::default(), &level.clone());
        self.end_paragraph();
    }

    /// Ends the section of a page with a name of its own.
    fn end_section(&mut self, page: Str) {
        if self.is_fragment || self.frames.len() > 1 {
            return;
        }
        self.page = Some(page);
        self.section_ended = true;
    }

    /// Puts the section that ended before on the last paragraph, now that text follows.
    fn split_section(&mut self) {
        if !std::mem::take(&mut self.section_ended) || self.frames.len() > 1 {
            return;
        }
        let Some(page) = self.page.take() else {
            return;
        };
        let section = Arc::new(self.section(Some(&page)));
        self.start = self.next_start.take();
        let frame = self.frame();
        match frame.blocks.last_mut().map(Arc::make_mut) {
            Some(crate::content::Block::Paragraph(last)) if last.section.is_none() => {
                last.section = Some(section);
            }
            _ => {
                let paragraph = Paragraph {
                    section: Some(section),
                    ..Paragraph::default()
                };
                frame
                    .blocks
                    .push(Arc::new(crate::content::Block::Paragraph(paragraph)));
            }
        }
    }

    /// The properties of the section on pages with a name.
    fn section(&self, name: Option<&str>) -> SectionProps {
        let mut section = (*self.document.section).clone();
        let rules = self
            .sheet
            .pages
            .iter()
            .filter(|(page, _)| page.is_empty() || Some(*page) == name);
        for (_, block) in rules {
            for declaration in block {
                page_property(&mut section, &declaration.name, &declaration.value);
            }
        }
        section.start = self.start;
        section
    }

    fn finish(mut self) -> (Document, bool) {
        let frame = self.frames.pop().unwrap_or_default();
        let is_table_last = frame
            .blocks
            .last()
            .is_some_and(|block| block.table().is_some());
        if !self.is_fragment {
            let page = self.page.take();
            self.document.section = Arc::new(self.section(page.as_deref()));
        }
        let story = frame.into_story(StoryKind::Body);
        self.document.set_story(StoryId::BODY, Arc::new(story));
        self.lists.finish(&mut self.document);
        crate::exchange::leave_out_styles(&mut self.document, false);
        crate::exchange::need_separators(&mut self.document);
        (self.document, self.ends_whole && !is_table_last)
    }
}

impl Frame {
    /// The story with a paragraph at its end, as each needs one.
    fn into_story(mut self, kind: StoryKind) -> Story {
        self.close();
        Story {
            kind,
            blocks: self.blocks,
        }
    }

    fn close(&mut self) {
        let has_end = self
            .blocks
            .last()
            .is_some_and(|block| block.paragraph().is_some());
        if !has_end {
            self.blocks.push(Arc::new(crate::content::Block::Paragraph(
                Paragraph::default(),
            )));
        }
        if let Some(crate::content::Block::Paragraph(last)) =
            self.blocks.last_mut().map(Arc::make_mut)
        {
            let props: Arc<RunProps> = Arc::default();
            for _ in std::mem::take(&mut self.fields) {
                last.push_object(Object::FieldEnd, &props, None);
            }
            let offset = last.text.len() as u32;
            let points = std::mem::take(&mut self.points);
            last.points
                .extend(points.into_iter().map(|kind| Point { offset, kind }));
        }
    }
}

impl Reader<'_> {
    /// The room around an element, its background and its borders, in those of its parent.
    fn set_box(&self, look: &mut Look, own: &Own, parent: &Look) {
        let is_office = self.kind.counts_lines;
        let side = |side: usize| {
            // The borders of word processors are outside of the edges of the text.
            let has_border = is_office && own.border(side).as_ref().is_some_and(Border::is_visible);
            let padding = own.padding[side].filter(|_| !has_border);
            own.margin[side].unwrap_or(0.0) + padding.unwrap_or(0.0)
        };
        look.left = (look.left + side(3)).clamp(-1500.0, 1500.0);
        look.right = (look.right + side(1)).clamp(-1500.0, 1500.0);
        if let Some(back) = own.back {
            let is_paper = back == [255; 3] && parent.behind.is_none();
            look.back = (!is_paper).then_some(back);
        }
        let [top, right, bottom, left] = std::array::from_fn(|side| own.border(side));
        let mut all = look
            .borders
            .take()
            .map_or_else(Default::default, |borders| (*borders).clone());
        let put = |slot: &mut Option<Border>, border: Option<Border>| {
            // What says that there is none counts where the style has one.
            let is_seen = border.as_ref().is_some_and(Border::is_visible);
            if is_seen || slot.is_none() && is_office {
                *slot = border;
            }
        };
        put(&mut all.top, top);
        put(&mut all.right, right);
        put(&mut all.bottom, bottom);
        put(&mut all.left, left);
        put(&mut all.between, own.between.clone());
        look.borders = (all != ParagraphBorders::default()).then(|| Arc::new(all));
    }
}

fn note_style(endnote: bool) -> &'static str {
    if endnote {
        "endnote reference"
    } else {
        "footnote reference"
    }
}

/// A note begins with its number.
fn number_note(story: &mut Story, endnote: bool) {
    let has_number = story.blocks.iter().any(|block| {
        block.paragraph().is_some_and(|paragraph| {
            paragraph.runs.iter().any(|run| {
                matches!(&run.content, Content::Object(object) if matches!(**object, Object::NoteNumber { .. }))
            })
        })
    });
    if has_number {
        return;
    }
    let first = story
        .blocks
        .iter_mut()
        .find(|block| block.paragraph().is_some());
    if let Some(crate::content::Block::Paragraph(first)) = first.map(Arc::make_mut) {
        let old = std::mem::take(first);
        let mut new = Paragraph {
            text: Vec::new(),
            runs: Vec::new(),
            points: Vec::new(),
            ..old.clone()
        };
        let props = Arc::new(RunProps {
            vertical: Some(VerticalPosition::Superscript),
            ..RunProps::default()
        });
        new.push_object(Object::NoteNumber { endnote }, &props, None);
        new.push_text(" ", &Arc::default());
        let shift = new.text.len() as u32;
        new.text.extend(&old.text);
        new.runs.extend(old.runs);
        new.points.extend(old.points.into_iter().map(|point| Point {
            offset: point.offset + shift,
            ..point
        }));
        *first = new;
    }
}

/// The elements of a page in their order.
fn elements<'t>(tree: &'t Tree<'t>) -> impl Iterator<Item = (NodeId, &'t Element<'t>)> {
    tree.nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| match &node.kind {
            Kind::Element(element) => Some((index as NodeId, element)),
            Kind::Text(_) => None,
        })
}

/// Which program made a page, as far as that changes what its numbers mean.
fn kind_of(tree: &Tree<'_>, sheet: &Sheet<'_>) -> look::Kind {
    let mut is_office = !sheet.lists.is_empty() || !sheet.styles.is_empty();
    let mut is_docs = false;
    for (_, element) in elements(tree).take(2000) {
        let has =
            |name: &str, part: &str| element.attr(name).is_some_and(|text| text.contains(part));
        match &*element.name {
            "html" => is_office |= has("xmlns:o", "microsoft") || has("xmlns:w", "microsoft"),
            "meta" => {
                let name = element.attr("name").unwrap_or("");
                let content = element.attr("content").unwrap_or("");
                is_office |= name.eq_ignore_ascii_case("generator")
                    && [
                        "LibreOffice",
                        "OpenOffice",
                        "StarOffice",
                        "Microsoft Word",
                        "FerroUI",
                    ]
                    .iter()
                    .any(|program| content.contains(program));
            }
            _ => {
                is_docs |= has("id", "docs-internal-guid");
                is_office |= has("class", "MsoNormal") || has("style", "mso-");
            }
        }
    }
    look::Kind {
        adds_spaces: is_office || is_docs,
        counts_lines: is_office,
    }
}

/// Whether a link is the reference to a note, and to an endnote.
fn is_note_reference(element: &Element<'_>, target: &str) -> Option<bool> {
    let class = element.attr("class").unwrap_or("");
    let style = element.attr("style").unwrap_or("");
    let role = element.attr("role").unwrap_or("");
    let is_word = |name: &str| {
        style.contains(name)
            && (target.starts_with("_ftn") || target.starts_with("_edn"))
            && !target.contains("ref")
    };
    if is_word("mso-footnote-id") || class.contains("sdfootnoteanc") {
        return Some(false);
    }
    if is_word("mso-endnote-id") || class.contains("sdendnoteanc") {
        return Some(true);
    }
    let is_reference = role == "doc-noteref"
        || class
            .split_ascii_whitespace()
            .any(|class| matches!(class, "footnote-ref" | "footnoteRef" | "data-footnote-ref"))
        || target
            .strip_prefix("ftnt")
            .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()));
    is_reference.then_some(false)
}

/// A name that a bookmark can have: no longer than 40 characters.
fn bookmark_name(name: &str) -> Str {
    if name.chars().count() <= 40 {
        return name.into();
    }
    // Long names are told apart by their sums.
    let sum = name.bytes().fold(0xCBF2_9CE4_8422_2325_u64, |sum, byte| {
        (sum ^ u64::from(byte)).wrapping_mul(0x100_0000_01B3)
    });
    let start: String = name.chars().take(23).collect();
    format!("{start}_{sum:016x}").as_str().into()
}

/// A property of `@page`.
fn page_property(section: &mut SectionProps, name: &str, value: &str) {
    let units = Units {
        em: look::USUAL_SIZE,
        root: look::USUAL_SIZE,
        whole: 0.0,
    };
    let points = |value: &str| length(value, units).map(twips);
    let all: Vec<&str> = words(value).collect();
    let usual = SectionProps::letter();
    let (Some(usual_margins), Some(usual_size)) = (usual.margins, usual.page_size) else {
        return;
    };
    let margins = section.margins.get_or_insert(usual_margins);
    match name {
        "size" => {
            let mut lengths = all.iter().filter_map(|word| points(word));
            let size = match (lengths.next(), lengths.next()) {
                (Some(width), Some(height)) => Some((width, height)),
                _ => all.iter().find_map(|word| {
                    Some(match &*word.to_ascii_lowercase() {
                        "a3" => (16_838, 23_811),
                        "a4" => (11_906, 16_838),
                        "a5" => (8391, 11_906),
                        "letter" => (12_240, 15_840),
                        "legal" => (12_240, 20_160),
                        _ => return None,
                    })
                }),
            };
            let is_landscape = all
                .iter()
                .any(|word| word.eq_ignore_ascii_case("landscape"));
            if let Some((width, height)) =
                size.filter(|(width, height)| *width > 100 && *height > 100)
            {
                let turns = is_landscape && width < height;
                let page = section.page_size.get_or_insert(usual_size);
                (page.width, page.height) = if turns {
                    (height, width)
                } else {
                    (width, height)
                };
                page.landscape = page.width > page.height;
                page.code = None;
            }
        }
        "margin" => {
            let get = |index: usize| all.get(index).and_then(|word| points(word));
            if let Some(top) = get(0) {
                let right = get(1).unwrap_or(top);
                margins.top = top;
                margins.right = right;
                margins.bottom = get(2).unwrap_or(top);
                margins.left = get(3).unwrap_or(right);
            }
        }
        "margin-top" => margins.top = points(value).unwrap_or(margins.top),
        "margin-right" => margins.right = points(value).unwrap_or(margins.right),
        "margin-bottom" => margins.bottom = points(value).unwrap_or(margins.bottom),
        "margin-left" => margins.left = points(value).unwrap_or(margins.left),
        "mso-header-margin" => margins.header = points(value).unwrap_or(margins.header),
        "mso-footer-margin" => margins.footer = points(value).unwrap_or(margins.footer),
        "mso-gutter-margin" => margins.gutter = points(value).unwrap_or(margins.gutter),
        "mso-page-orientation" => {
            section.page_size.get_or_insert(usual_size).landscape = value == "landscape";
        }
        "mso-columns" => {
            let count = all.first().and_then(|count| count.parse::<u16>().ok());
            if let Some(count) = count.filter(|count| (1..=45).contains(count)) {
                let columns = section.columns.get_or_insert_with(Default::default);
                columns.count = count;
                if let Some(space) = all.get(2).and_then(|word| points(word)) {
                    columns.space = space;
                }
            }
        }
        "mso-title-page" => section.title_page = Some(value == "yes"),
        _ => {}
    }
}
