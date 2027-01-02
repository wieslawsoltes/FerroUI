//! The elements of a page, with the ends and the parents that the text leaves out.
//!
//! This is the tree building of HTML 5 without its rare states: what belongs where is found by
//! the open elements.

use super::tokens::{unescape, Attribute, Token, Tokens};
use std::borrow::Cow;

pub(super) type NodeId = u32;

/// No node.
pub(super) const NONE: NodeId = u32::MAX;

#[derive(Debug)]
pub(super) struct Node<'a> {
    pub kind: Kind<'a>,
    pub parent: NodeId,
    pub first: NodeId,
    pub last: NodeId,
    pub previous: NodeId,
    pub next: NodeId,
}

#[derive(Debug)]
pub(super) enum Kind<'a> {
    Element(Element<'a>),
    Text(Cow<'a, str>),
}

#[derive(Clone, Debug, Default)]
pub(super) struct Element<'a> {
    pub name: Cow<'a, str>,
    pub attributes: Vec<Attribute<'a>>,
}

impl Element<'_> {
    pub(super) fn attr(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| &**value)
    }
}

/// A page.
#[derive(Debug)]
pub(super) struct Tree<'a> {
    pub nodes: Vec<Node<'a>>,
    /// The text of the style sheets.
    pub sheets: Vec<&'a str>,
    /// The nodes that are in the fragment of a clipboard; everything without its marks.
    pub fragment: Option<(NodeId, NodeId)>,
    /// The elements that the fragment ends in.
    pub cut: Vec<NodeId>,
}

/// The node of the page itself.
pub(super) const ROOT: NodeId = 0;

fn some(node: NodeId) -> Option<NodeId> {
    (node != NONE).then_some(node)
}

impl<'a> Tree<'a> {
    pub(super) fn element(&self, node: NodeId) -> Option<&Element<'a>> {
        match &self.nodes.get(node as usize)?.kind {
            Kind::Element(element) => Some(element),
            Kind::Text(_) => None,
        }
    }

    pub(super) fn children(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let first = some(self.nodes[node as usize].first);
        std::iter::successors(first, |node| some(self.nodes[*node as usize].next))
    }

    /// The nodes around one, from the nearest on.
    pub(super) fn ancestors(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let parent = some(self.nodes[node as usize].parent);
        std::iter::successors(parent, |node| some(self.nodes[*node as usize].parent))
    }

    /// The node behind one and all that is in it, and in front of the end of `top`.
    pub(super) fn behind(&self, node: NodeId, top: NodeId) -> NodeId {
        let mut node = node;
        while node != top && node != NONE {
            let Node { next, parent, .. } = self.nodes[node as usize];
            if next != NONE {
                return next;
            }
            node = parent;
        }
        NONE
    }

    /// A node and all below it.
    pub(super) fn all_in(&self, top: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(Some(top), move |node| {
            let first = some(self.nodes[*node as usize].first);
            first.or_else(|| some(self.behind(*node, top)))
        })
    }

    pub(super) fn text_of(&self, top: NodeId) -> String {
        self.all_in(top)
            .filter_map(|node| match &self.nodes[node as usize].kind {
                Kind::Text(text) => Some(&**text),
                Kind::Element(_) => None,
            })
            .collect()
    }

    /// Adds a node that no other has as a child.
    pub(super) fn add(&mut self, kind: Kind<'a>, parent: NodeId) -> NodeId {
        self.nodes.push(Node {
            kind,
            parent,
            first: NONE,
            last: NONE,
            previous: NONE,
            next: NONE,
        });
        self.nodes.len() as NodeId - 1
    }

    fn cut(&mut self, node: NodeId) {
        let Node {
            parent,
            previous,
            next,
            ..
        } = self.nodes[node as usize];
        if parent == NONE {
            return;
        }
        match previous {
            NONE => self.nodes[parent as usize].first = next,
            _ => self.nodes[previous as usize].next = next,
        }
        match next {
            NONE => self.nodes[parent as usize].last = previous,
            _ => self.nodes[next as usize].previous = previous,
        }
        let node = &mut self.nodes[node as usize];
        (node.parent, node.previous, node.next) = (NONE, NONE, NONE);
    }

    fn append(&mut self, node: NodeId, parent: NodeId) {
        let last = std::mem::replace(&mut self.nodes[parent as usize].last, node);
        match last {
            NONE => self.nodes[parent as usize].first = node,
            _ => self.nodes[last as usize].next = node,
        }
        let node = &mut self.nodes[node as usize];
        (node.parent, node.previous) = (parent, last);
    }

    fn insert_before(&mut self, node: NodeId, next: NodeId) {
        let Node {
            parent, previous, ..
        } = self.nodes[next as usize];
        match previous {
            NONE => self.nodes[parent as usize].first = node,
            _ => self.nodes[previous as usize].next = node,
        }
        self.nodes[next as usize].previous = node;
        let node = &mut self.nodes[node as usize];
        (node.parent, node.previous, node.next) = (parent, previous, next);
    }
}

/// Elements in more than these are put beside each other.
const MAX_DEPTH: usize = 256;
/// The formatting that is opened again in each paragraph is limited to this.
const MAX_ACTIVE: usize = 32;
/// The elements in which the same formatting lies are looked through this far.
const MAX_ROUNDS: usize = 8;

struct Builder<'a> {
    tree: Tree<'a>,
    /// From the page to the innermost element.
    open: Vec<NodeId>,
    /// Formatting that goes on behind the end of a paragraph; nothing for the start of a cell.
    active: Vec<Option<NodeId>>,
    /// Elements that were opened again without a tag in the text.
    extra: usize,
    tokens: usize,
    start: Option<NodeId>,
    end: Option<NodeId>,
    /// An equation or a field was taken from a comment, and what stands for it is skipped.
    skips_picture: bool,
}

/// Builds the tree of a page.
pub(super) fn parse(text: &str) -> Tree<'_> {
    let mut builder = Builder {
        tree: Tree {
            nodes: Vec::with_capacity(text.len() / 40 + 16),
            sheets: Vec::new(),
            fragment: None,
            cut: Vec::new(),
        },
        open: vec![ROOT],
        active: Vec::new(),
        extra: 0,
        tokens: 0,
        start: None,
        end: None,
        skips_picture: false,
    };
    builder.tree.add(
        Kind::Element(Element {
            name: "html".into(),
            attributes: Vec::new(),
        }),
        NONE,
    );
    builder.run(Tokens::new(text));
    let count = builder.tree.nodes.len() as NodeId;
    if builder.start.is_some() || builder.end.is_some() {
        builder.tree.fragment = Some((
            builder.start.unwrap_or(0),
            builder.end.unwrap_or(count).max(builder.start.unwrap_or(0)),
        ));
    }
    builder.tree
}

fn is_void(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "basefont"
            | "bgsound"
            | "br"
            | "col"
            | "embed"
            | "frame"
            | "hr"
            | "img"
            | "input"
            | "keygen"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn is_formatting(name: &str) -> bool {
    matches!(
        name,
        "a" | "b"
            | "big"
            | "code"
            | "em"
            | "font"
            | "i"
            | "nobr"
            | "s"
            | "small"
            | "strike"
            | "strong"
            | "tt"
            | "u"
    )
}

fn is_heading(name: &str) -> bool {
    matches!(name, "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
}

/// Elements that end a paragraph before them.
fn closes_paragraph(name: &str) -> bool {
    matches!(
        name,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "center"
            | "details"
            | "dialog"
            | "dir"
            | "div"
            | "dl"
            | "dd"
            | "dt"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "header"
            | "hgroup"
            | "hr"
            | "li"
            | "listing"
            | "main"
            | "menu"
            | "nav"
            | "ol"
            | "p"
            | "plaintext"
            | "pre"
            | "search"
            | "section"
            | "summary"
            | "table"
            | "ul"
            | "xmp"
    ) || is_heading(name)
}

/// Elements that an end tag of another name does not reach over.
fn is_special(name: &str) -> bool {
    closes_paragraph(name)
        || is_boundary(name)
        || matches!(
            name,
            "tbody" | "thead" | "tfoot" | "tr" | "colgroup" | "body" | "button"
        )
}

/// Elements that keep what is in them apart from what is around them.
fn is_boundary(name: &str) -> bool {
    matches!(
        name,
        "applet" | "caption" | "html" | "table" | "td" | "th" | "marquee" | "object" | "template"
    )
}

fn is_table_part(name: &str) -> bool {
    matches!(name, "table" | "tbody" | "thead" | "tfoot" | "tr")
}

impl<'a> Builder<'a> {
    fn name(&self, node: NodeId) -> &str {
        self.tree.element(node).map_or("", |element| &element.name)
    }

    fn current(&self) -> NodeId {
        self.open.last().copied().unwrap_or(ROOT)
    }

    fn run(&mut self, tokens: Tokens<'a>) {
        let mut sheet = false;
        for token in tokens {
            self.tokens += 1;
            if self.skips_picture {
                match &token {
                    Token::Comment(text) if text.trim_start().starts_with("[endif") => {
                        self.skips_picture = false;
                    }
                    Token::End(name) if matches!(&**name, "p" | "div" | "td" | "body") => {
                        self.skips_picture = false;
                    }
                    _ => continue,
                }
            }
            match token {
                Token::Text(text) => self.text(unescape(text)),
                Token::Raw(text) if sheet => self.tree.sheets.push(text),
                Token::Raw(text) => {
                    if !matches!(self.name(self.current()), "script" | "iframe" | "noembed") {
                        self.text(Cow::Borrowed(text));
                    }
                }
                Token::Start {
                    name,
                    attributes,
                    is_closed,
                } => {
                    sheet = name == "style";
                    self.start(name, attributes, is_closed);
                }
                Token::End(name) => {
                    sheet = false;
                    self.end(&name);
                }
                Token::Comment(text) => self.comment(text),
            }
        }
    }

    fn comment(&mut self, text: &'a str) {
        let count = self.tree.nodes.len() as NodeId;
        match text.trim() {
            "StartFragment" if self.start.is_none() => self.start = Some(count),
            "EndFragment" => {
                self.end = Some(count);
                self.tree.cut.clone_from(&self.open);
            }
            _ => {}
        }
        // The codes of fields, and equations of Word with a picture behind them for the others.
        let Some((condition, content)) = text
            .strip_prefix("[if ")
            .and_then(|text| text.split_once("]>"))
        else {
            return;
        };
        if condition == "!supportFields" {
            self.skips_picture = true;
            return;
        }
        if condition == "gte mso 9" {
            // The styles of Word, where others do not see them.
            let sheets = Tokens::new(content).filter_map(|token| match token {
                Token::Raw(text) if text.contains("mso-") => Some(text),
                _ => None,
            });
            self.tree.sheets.extend(sheets);
            return;
        }
        let is_equation = condition.starts_with("gte msEquation");
        if !is_equation && condition != "supportFields" {
            return;
        }
        let content = content.trim_end_matches("<![endif]");
        let depth = self.open.len();
        for token in Tokens::new(content) {
            match token {
                Token::Text(text) => self.insert_text(unescape(text)),
                Token::Start {
                    name,
                    attributes,
                    is_closed,
                } => {
                    let is_closed = is_closed || is_void(&name);
                    let node = self.insert(name, attributes);
                    if !is_closed {
                        self.push(node);
                    }
                }
                Token::End(name) => {
                    let place = self.open[depth..]
                        .iter()
                        .rposition(|node| self.name(*node) == name);
                    if let Some(place) = place {
                        self.open.truncate(depth + place);
                    }
                }
                _ => {}
            }
        }
        self.open.truncate(depth);
        self.skips_picture = is_equation;
    }

    fn text(&mut self, text: Cow<'a, str>) {
        if text.is_empty() {
            return;
        }
        let is_space = text.bytes().all(|byte| byte.is_ascii_whitespace());
        let current = self.name(self.current());
        if matches!(current, "script" | "style") {
            return;
        }
        if current == "head" && !is_space {
            self.open.pop();
        }
        if !is_space || !is_table_part(self.name(self.current())) {
            self.reopen();
        }
        if is_space && is_table_part(self.name(self.current())) {
            return;
        }
        self.insert_text(text);
    }

    fn insert_text(&mut self, text: Cow<'a, str>) {
        let node = self.tree.add(Kind::Text(text), NONE);
        self.place(node);
    }

    /// Puts a node at the end of the innermost element. What is between the cells of a table goes
    /// in front of it.
    fn place(&mut self, node: NodeId) {
        let current = self.current();
        let name = self.name(node);
        let belongs = matches!(
            name,
            "caption"
                | "col"
                | "colgroup"
                | "tbody"
                | "thead"
                | "tfoot"
                | "tr"
                | "td"
                | "th"
                | "script"
                | "style"
                | "template"
        );
        if is_table_part(self.name(current)) && !belongs {
            let table = self
                .open
                .iter()
                .rev()
                .copied()
                .find(|node| self.name(*node) == "table");
            if let Some(table) =
                table.filter(|table| self.tree.nodes[*table as usize].parent != NONE)
            {
                self.tree.insert_before(node, table);
                return;
            }
        }
        self.tree.append(node, current);
    }

    fn insert(&mut self, name: Cow<'a, str>, attributes: Vec<Attribute<'a>>) -> NodeId {
        if self.open.len() >= MAX_DEPTH {
            self.open.pop();
        }
        let node = self
            .tree
            .add(Kind::Element(Element { name, attributes }), NONE);
        self.place(node);
        node
    }

    fn push(&mut self, node: NodeId) {
        self.open.push(node);
    }

    fn open(&mut self, name: &'static str) {
        let node = self.insert(Cow::Borrowed(name), Vec::new());
        self.push(node);
    }

    /// The place of an open element that no boundary hides.
    fn in_scope(&self, is_wanted: impl Fn(&str) -> bool) -> Option<usize> {
        for (index, node) in self.open.iter().enumerate().rev() {
            let name = self.name(*node);
            if is_wanted(name) {
                return Some(index);
            }
            if is_boundary(name) {
                return None;
            }
        }
        None
    }

    fn close_paragraph(&mut self) {
        if let Some(index) = self.in_scope(|name| name == "p") {
            self.open.truncate(index);
        }
    }

    /// Opens the formatting again that the end of another element closed.
    fn reopen(&mut self) {
        let from = self
            .active
            .iter()
            .rposition(|node| node.is_none_or(|node| self.open.contains(&node)))
            .map_or(0, |index| index + 1);
        for index in from..self.active.len() {
            if self.extra > 100_000 + self.tokens * 2 {
                return;
            }
            self.extra += 1;
            let Some(element) = self.active[index].and_then(|node| self.tree.element(node)) else {
                continue;
            };
            let Element { name, attributes } = element.clone();
            let node = self.insert(name, attributes);
            self.push(node);
            self.active[index] = Some(node);
        }
    }

    fn activate(&mut self, node: NodeId) {
        // No more than three of the same.
        let same: Vec<usize> = {
            let new = self.tree.element(node);
            self.active
                .iter()
                .enumerate()
                .rev()
                .map_while(|(index, known)| Some((index, (*known)?)))
                .filter(|(_, known)| {
                    let known = self.tree.element(*known);
                    known.zip(new).is_some_and(|(known, new)| {
                        known.name == new.name && known.attributes == new.attributes
                    })
                })
                .map(|(index, _)| index)
                .collect()
        };
        if same.len() >= 3 {
            self.active.remove(same[same.len() - 1]);
        }
        if self.active.len() >= MAX_ACTIVE {
            if let Some(first) = self.active.iter().position(Option::is_some) {
                self.active.remove(first);
            }
        }
        self.active.push(Some(node));
    }

    /// Forgets the formatting of a cell.
    fn leave_cell(&mut self) {
        while let Some(Some(_)) = self.active.pop() {}
    }

    /// Ends the cell and the paragraphs in it up to the innermost part of a table, and gives the
    /// name of that.
    fn table_context(&mut self) -> Option<Cow<'a, str>> {
        loop {
            let index = self.open.iter().rposition(|node| {
                let name = self.name(*node);
                is_table_part(name) || matches!(name, "td" | "th" | "caption" | "colgroup")
            })?;
            let name = self.tree.element(self.open[index])?.name.clone();
            match &*name {
                "td" | "th" | "caption" => {
                    self.open.truncate(index);
                    self.leave_cell();
                }
                "colgroup" => self.open.truncate(index),
                _ => {
                    self.open.truncate(index + 1);
                    return Some(name);
                }
            }
        }
    }

    /// A tag of a table. The result says whether it is done.
    fn start_in_table(&mut self, name: &str) -> bool {
        // Cells and rows without a table are not shown as such.
        let Some(mut context) = self.table_context() else {
            return false;
        };
        let level = |name: &str| match name {
            "table" => 0,
            "tr" => 2,
            _ => 1,
        };
        let wanted = match name {
            "td" | "th" => 2,
            "tr" => 1,
            _ => 0,
        };
        while level(&context) > wanted {
            self.open.pop();
            context = Cow::Borrowed(if level(&context) == 2 {
                "tbody"
            } else {
                "table"
            });
            if !is_table_part(self.name(self.current())) {
                break;
            }
            context = self
                .tree
                .element(self.current())
                .map_or(context, |element| element.name.clone());
        }
        if wanted >= 1 && level(&context) == 0 {
            self.open("tbody");
        }
        if wanted == 2 && level(&context) < 2 {
            self.open("tr");
        }
        true
    }

    fn start(&mut self, name: Cow<'a, str>, attributes: Vec<Attribute<'a>>, is_closed: bool) {
        // Prefixes of other languages do not make a difference.
        match &*name {
            "html" | "body" => {
                self.start_page(name, attributes);
                return;
            }
            "head" => {
                if self.open.len() == 1 && self.tree.nodes[ROOT as usize].first == NONE {
                    self.open("head");
                }
                return;
            }
            "title" | "meta" | "link" | "base" | "style" | "script" | "noscript" => {
                let node = self.insert(name.clone(), attributes);
                if !is_void(&name) {
                    self.push(node);
                }
                return;
            }
            "caption" | "col" | "colgroup" | "tbody" | "thead" | "tfoot" | "tr" | "td" | "th" => {
                let is_column = name == "col" && self.name(self.current()) == "colgroup";
                if !is_column && !self.start_in_table(&name) {
                    return;
                }
                let node = self.insert(name.clone(), attributes);
                if name != "col" {
                    self.push(node);
                }
                if matches!(&*name, "td" | "th" | "caption") {
                    self.active.push(None);
                }
                return;
            }
            _ => {}
        }
        if self.name(self.current()) == "head" {
            self.open.pop();
        }
        if name == "table" && is_table_part(self.name(self.current())) {
            self.end("table");
        }
        if closes_paragraph(&name) {
            self.close_paragraph();
        }
        match &*name {
            "li" => self.close_item(|open| open == "li"),
            "dd" | "dt" => self.close_item(|open| matches!(open, "dd" | "dt")),
            "option" | "optgroup" => {
                if self.name(self.current()) == "option" {
                    self.open.pop();
                }
            }
            "rb" | "rt" | "rp" | "rtc" => {
                while matches!(self.name(self.current()), "rb" | "rt" | "rp") {
                    self.open.pop();
                }
            }
            "button" => {
                if let Some(index) = self.in_scope(|open| open == "button") {
                    self.open.truncate(index);
                }
            }
            "a" | "nobr" => {
                let is_open = self
                    .active
                    .iter()
                    .rev()
                    .map_while(|node| *node)
                    .any(|node| self.name(node) == name);
                if is_open {
                    self.end_formatting(&name);
                }
            }
            heading if is_heading(heading) && is_heading(self.name(self.current())) => {
                self.open.pop();
            }
            _ => {}
        }
        if !closes_paragraph(&name) {
            self.reopen();
        }
        let formatting = is_formatting(&name);
        // Only elements of other languages can be closed in themselves.
        let is_void = is_void(&name) || is_closed && name.contains(':');
        let node = self.insert(name, attributes);
        if !is_void {
            self.push(node);
        }
        if formatting {
            self.activate(node);
        }
    }

    fn start_page(&mut self, name: Cow<'a, str>, attributes: Vec<Attribute<'a>>) {
        let node = if name == "html" {
            ROOT
        } else {
            if self.name(self.current()) == "head" {
                self.open.pop();
            }
            let known = self
                .tree
                .children(ROOT)
                .find(|node| self.name(*node) == "body");
            known.unwrap_or_else(|| {
                // What was shown before belongs to the body, too.
                let node = self.insert(name, Vec::new());
                self.push(node);
                node
            })
        };
        if let Kind::Element(element) = &mut self.tree.nodes[node as usize].kind {
            for (name, value) in attributes {
                if !element.attributes.iter().any(|(known, _)| *known == name) {
                    element.attributes.push((name, value));
                }
            }
        }
    }

    /// Ends the item of a list before the next one.
    fn close_item(&mut self, is_same: impl Fn(&str) -> bool) {
        for (index, node) in self.open.iter().enumerate().rev() {
            let name = self.name(*node);
            if is_same(name) {
                self.open.truncate(index);
                return;
            }
            if is_special(name) && !matches!(name, "address" | "div" | "p") {
                return;
            }
        }
    }

    fn end(&mut self, name: &str) {
        match name {
            "html" | "body" => {}
            "br" => {
                self.reopen();
                self.insert("br".into(), Vec::new());
            }
            "p" => {
                if self.in_scope(|open| open == "p").is_none() {
                    self.insert("p".into(), Vec::new());
                }
                self.close_paragraph();
            }
            "td" | "th" | "caption" => {
                if let Some(index) = self.in_scope(|open| open == name) {
                    self.open.truncate(index);
                    self.leave_cell();
                }
            }
            "table" | "tbody" | "thead" | "tfoot" | "tr" => {
                let index = self.open.iter().rposition(|node| {
                    let open = self.name(*node);
                    open == name || open == "table"
                });
                let Some(index) = index.filter(|index| self.name(self.open[*index]) == name) else {
                    return;
                };
                let has_cell = self.open[index..]
                    .iter()
                    .any(|node| matches!(self.name(*node), "td" | "th" | "caption"));
                self.open.truncate(index);
                if has_cell {
                    self.leave_cell();
                }
            }
            name if is_heading(name) => {
                if let Some(index) = self.in_scope(is_heading) {
                    self.open.truncate(index);
                }
            }
            name if is_formatting(name) => self.end_formatting(name),
            name if is_special(name) => {
                if let Some(index) = self.in_scope(|open| open == name) {
                    self.open.truncate(index);
                }
            }
            name => self.end_other(name),
        }
    }

    fn end_other(&mut self, name: &str) {
        for (index, node) in self.open.iter().enumerate().skip(1).rev() {
            let open = self.name(*node);
            if open == name {
                self.open.truncate(index);
                return;
            }
            if is_special(open) {
                return;
            }
        }
    }

    /// Ends formatting, also where a paragraph that began in it goes on. Then the rest of the
    /// paragraph is without it.
    fn end_formatting(&mut self, name: &str) {
        for _ in 0..MAX_ROUNDS {
            let place = self
                .active
                .iter()
                .enumerate()
                .rev()
                .map_while(|(index, node)| Some((index, (*node)?)))
                .find(|(_, node)| self.name(*node) == name);
            let Some((mut place, formatting)) = place else {
                self.end_other(name);
                return;
            };
            let Some(depth) = self.open.iter().rposition(|node| *node == formatting) else {
                self.active.remove(place);
                return;
            };
            if self.open[depth..]
                .iter()
                .any(|node| is_boundary(self.name(*node)))
            {
                return;
            }
            let block = self.open[depth..]
                .iter()
                .position(|node| is_special(self.name(*node)));
            let Some(block) = block.map(|block| depth + block) else {
                self.open.truncate(depth);
                self.active.remove(place);
                return;
            };
            let above = self.open[depth - 1];
            let block_node = self.open[block];
            // The elements between both are made again around the block.
            let mut last = block_node;
            for index in (depth + 1..block).rev() {
                let node = self.open[index];
                let known = self.active.iter().position(|active| *active == Some(node));
                let Some(known) = known.filter(|_| block - index <= 3) else {
                    self.open.remove(index);
                    if let Some(known) = known {
                        self.active.remove(known);
                        if known < place {
                            place -= 1;
                        }
                    }
                    continue;
                };
                let Some(element) = self.tree.element(node).cloned() else {
                    continue;
                };
                let copy = self.tree.add(Kind::Element(element), NONE);
                self.active[known] = Some(copy);
                self.open[index] = copy;
                self.tree.cut(last);
                self.tree.append(last, copy);
                last = copy;
            }
            self.tree.cut(last);
            if is_table_part(self.name(above)) {
                let table = self.open[..depth]
                    .iter()
                    .rev()
                    .copied()
                    .find(|node| self.name(*node) == "table");
                match table.filter(|table| self.tree.nodes[*table as usize].parent != NONE) {
                    Some(table) => self.tree.insert_before(last, table),
                    None => self.tree.append(last, above),
                }
            } else {
                self.tree.append(last, above);
            }
            // The content of the block gets the formatting for itself.
            let Some(element) = self.tree.element(formatting).cloned() else {
                return;
            };
            let copy = self.tree.add(Kind::Element(element), NONE);
            let Node { first, last, .. } = self.tree.nodes[block_node as usize];
            let mut child = first;
            while child != NONE {
                self.tree.nodes[child as usize].parent = copy;
                child = self.tree.nodes[child as usize].next;
            }
            let node = &mut self.tree.nodes[copy as usize];
            (node.first, node.last) = (first, last);
            let node = &mut self.tree.nodes[block_node as usize];
            (node.first, node.last) = (NONE, NONE);
            self.tree.append(copy, block_node);
            self.active[place] = Some(copy);
            let formatting_at = self.open.iter().position(|node| *node == formatting);
            if let Some(at) = formatting_at {
                self.open.remove(at);
            }
            let block_at = self.open.iter().position(|node| *node == block_node);
            if let Some(at) = block_at {
                self.open.insert(at + 1, copy);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tree as text: elements in brackets.
    fn shown(text: &str) -> String {
        fn add(tree: &Tree<'_>, node: NodeId, out: &mut String) {
            match &tree.nodes[node as usize].kind {
                Kind::Text(text) => out.push_str(text),
                Kind::Element(element) => {
                    out.push('<');
                    out.push_str(&element.name);
                    if tree.nodes[node as usize].first != NONE {
                        out.push(' ');
                    }
                    for child in tree.children(node) {
                        add(tree, child, out);
                    }
                    out.push('>');
                }
            }
        }
        let tree = parse(text);
        let mut out = String::new();
        for child in tree.children(ROOT) {
            add(&tree, child, &mut out);
        }
        out
    }

    #[test]
    fn ends_are_found_where_they_are_left_out() {
        for (text, expected) in [
            ("<p>a<p>b<div>c</div>d", "<p a><p b><div c>d"),
            (
                "<ul><li>a<li>b<ul><li>c</ul><li>d</ul>",
                "<ul <li a><li b<ul <li c>>><li d>>",
            ),
            ("<dl><dt>a<dd>b<dt>c</dl>", "<dl <dt a><dd b><dt c>>"),
            (
                "<table><tr><td>a<td>b<tr><th>c</table>d",
                "<table <tbody <tr <td a><td b>><tr <th c>>>>d",
            ),
            (
                "<table><colgroup><col><col><tbody><tr><td><table><td>x</table>y</table>",
                "<table <colgroup <col><col>><tbody <tr <td <table <tbody <tr <td x>>>>y>>>>",
            ),
            ("<h1>a<h2>b</h1>c", "<h1 a><h2 b>c"),
            ("a</p>b<br></br>", "a<p>b<br><br>"),
            ("<td>a</td></tr>b", "ab"),
            ("</div></b>a", "a"),
        ] {
            assert_eq!(shown(text), expected, "{text}");
        }
    }

    #[test]
    fn formatting_goes_on_over_wrong_ends() {
        for (text, expected) in [
            ("<b>a<i>b</b>c</i>d", "<b a<i b>><i c>d"),
            ("<p><b>a<p>b</b>c", "<p <b a>><p <b b>c>"),
            ("<b>a<p>b</b>c</p>", "<b a><p <b b>c>"),
            ("<a>a<div><a>b</a>c</div>", "<a a><div <a ><a b>c>"),
            ("<b><i><p>a</b>b</i>c", "<b <i >><i ><p <i <b a>b>c>"),
            (
                "<table><b>x<tr><td>y</table>z",
                "<b x><table <tbody <tr <td y>>>><b z>",
            ),
        ] {
            let shown = shown(text).replace(" >", ">");
            assert_eq!(shown, expected.replace(" >", ">"), "{text}");
        }
    }

    #[test]
    fn text_between_cells_goes_before_the_table() {
        assert_eq!(
            shown("<table>a<tr>b<div>c</div><td>d</td> </tr></table>"),
            "ab<div c><table <tbody <tr <td d>>>>"
        );
    }

    #[test]
    fn heads_and_scripts_are_kept_apart() {
        let tree = parse("<html lang=de><head><title>t</title><style>p{}</style><body class=x>a");
        assert_eq!(tree.sheets, ["p{}"]);
        assert_eq!(tree.element(ROOT).unwrap().attr("lang"), Some("de"));
        let text = "<title>t</title><p>a<script>b</script>c";
        assert_eq!(shown(text), "<title t><p a<script>c>");
        let tree = parse("<body><!--StartFragment-->a<!--EndFragment--></body>");
        let (start, end) = tree.fragment.unwrap();
        assert_eq!(end - start, 1);
    }

    #[test]
    fn deep_and_wrong_pages_end() {
        for part in [
            "<div>",
            "<b>",
            "<table>",
            "<b><p>",
            "<a><div>",
            "</b><i><div>",
            "<table><tr><td>",
            "<font size=1><p>",
        ] {
            let text = part.repeat(20_000);
            let tree = parse(&text);
            assert!(tree.nodes.len() < 2_000_000, "{part}: {}", tree.nodes.len());
            for node in (0..tree.nodes.len() as NodeId).step_by(997) {
                assert!(tree.ancestors(node).count() < 2000, "{part}");
            }
        }
    }
}
