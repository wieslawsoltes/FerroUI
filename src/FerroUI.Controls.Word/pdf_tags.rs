//! What the parts of a document are in its PDF document: headings, paragraphs, lists, tables,
//! pictures and notes in the order in which they are read, with their places on the pages.

use ferroui_printing::{PdfArea, PdfElement, PdfNode, PdfRole, PdfStructure};
use ferroui_word_layout::equations::Math;
use ferroui_word_layout::{Locator, Patch};
use ferroui_word_model::resolve::Resolver;
use ferroui_word_model::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

/// The links that begin in a paragraph: from where to where each one is, and the numbers of its
/// areas.
pub(crate) type ParagraphLinks = FxHashMap<(StoryId, Path), Vec<(usize, usize, Vec<usize>)>>;

/// A paragraph, or some of its lines, on a page that is written.
struct Place {
    /// The index of the page in the document, and the one among the written pages.
    page: usize,
    written: usize,
    lines: Vec<Patch>,
    label: Option<Patch>,
}

/// Lists whose items are still being added, each one in an item of the one before it.
struct OpenList {
    list: i32,
    level: u8,
    element: PdfElement,
}

/// What a piece of a paragraph is.
enum Kind<'d> {
    Text,
    /// The number of a note at its start.
    NoteNumber,
    Drawing(&'d Drawing),
    Equation(&'d Equation),
}

/// A part of a paragraph that is read at once.
struct Piece<'d> {
    start: usize,
    end: usize,
    link: Option<usize>,
    language: Option<Str>,
    kind: Kind<'d>,
}

/// Collects the parts of a document.
pub(crate) struct Tags<'a> {
    document: &'a Document,
    resolver: Resolver,
    locator: Locator<'a>,
    /// The levels of the headings of the body.
    headings: FxHashMap<Path, u8>,
    links: ParagraphLinks,
    places: FxHashMap<(StoryId, Path), Vec<Place>>,
    /// The headers, the footers and what is repeated.
    edges: Vec<PdfArea>,
    /// The stories that were read already.
    seen: FxHashSet<StoryId>,
    endnotes: Vec<StoryId>,
}

fn element(role: PdfRole, children: Vec<PdfNode>) -> PdfElement {
    PdfElement {
        children,
        ..PdfElement::new(role)
    }
}

/// The text has letters that belong to the East Asian language of a run.
fn is_east_asian(text: &[u16]) -> bool {
    text.iter().any(|unit| {
        matches!(unit, 0x1100..=0x11FF | 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF)
    })
}

impl<'a> Tags<'a> {
    /// The written pages are `written`: the index of each among them.
    pub fn new(
        document: &'a Document,
        locator: Locator<'a>,
        written: &FxHashMap<usize, usize>,
        headings: FxHashMap<Path, u8>,
        links: ParagraphLinks,
    ) -> Self {
        let mut pages: Vec<(usize, usize)> = written.iter().map(|at| (*at.0, *at.1)).collect();
        pages.sort_unstable();
        let mut places: FxHashMap<(StoryId, Path), Vec<Place>> = FxHashMap::default();
        let mut edges = Vec::new();
        for (page, written) in pages {
            for place in locator.paragraphs(page) {
                let is_edge = matches!(
                    place.kind,
                    StoryKind::Header | StoryKind::Footer | StoryKind::NoteSeparator
                );
                if is_edge || place.is_repeated {
                    let patches = place.lines.iter().chain(&place.label);
                    edges.extend(patches.map(|patch| PdfArea {
                        page: written,
                        area: patch.bounds(),
                    }));
                    continue;
                }
                let own = places.entry((place.story, place.path)).or_default();
                own.push(Place {
                    page,
                    written,
                    lines: place.lines,
                    label: place.label,
                });
            }
        }
        Self {
            document,
            resolver: Resolver::new(document),
            locator,
            headings,
            links,
            places,
            edges,
            seen: FxHashSet::default(),
            endnotes: Vec::new(),
        }
    }

    /// The whole document.
    pub fn structure(mut self) -> PdfStructure {
        let mut nodes = self.story(StoryId::BODY);
        for note in std::mem::take(&mut self.endnotes) {
            nodes.extend(self.note(note));
        }
        let parts = nodes.into_iter().filter_map(|node| match node {
            PdfNode::Element(element) => Some(element),
            PdfNode::Content(_) => None,
        });
        PdfStructure {
            parts: parts.collect(),
            edges: self.edges,
        }
    }

    /// The parts of a story, nothing when it was read already.
    fn story(&mut self, id: StoryId) -> Vec<PdfNode> {
        let document = self.document;
        match document.story(id).filter(|_| self.seen.insert(id)) {
            Some(story) => self.blocks(id, &story.blocks, &Path::top),
            None => Vec::new(),
        }
    }

    fn note(&mut self, id: StoryId) -> Option<PdfNode> {
        let note = PdfNode::Element(element(PdfRole::Note, self.story(id)));
        Some(note).filter(|note| !is_empty(note))
    }

    fn blocks(
        &mut self,
        story: StoryId,
        blocks: &'a [Arc<Block>],
        path: &dyn Fn(usize) -> Path,
    ) -> Vec<PdfNode> {
        let mut out = Vec::new();
        let mut lists: Vec<OpenList> = Vec::new();
        let mut contents: Option<PdfElement> = None;
        for (index, block) in blocks.iter().enumerate() {
            let path = path(index);
            let nodes = match &**block {
                Block::Paragraph(paragraph) => {
                    let (inside, after) = self.paragraph(story, &path, paragraph);
                    let places = self.places.get(&(story, path.clone()));
                    let first = places.and_then(|places| places.first());
                    let label = first.and_then(|first| {
                        Some(PdfArea {
                            page: first.written,
                            area: first.label?.bounds(),
                        })
                    });
                    if inside.is_empty() && after.is_empty() && label.is_none() {
                        continue;
                    }
                    let heading = (story == StoryId::BODY).then(|| self.headings.get(&path));
                    if let Some(level) = heading.flatten() {
                        let number = label.map(|label| PdfNode::Content(vec![label]));
                        let inside = number.into_iter().chain(inside).collect();
                        let heading = element(PdfRole::Heading(*level), inside);
                        [PdfNode::Element(heading)]
                            .into_iter()
                            .chain(after)
                            .collect()
                    } else if self.is_contents(paragraph) {
                        close_lists(&mut lists, &mut out, 0);
                        let table =
                            contents.get_or_insert_with(|| element(PdfRole::Contents, Vec::new()));
                        let line = element(PdfRole::ContentsItem, inside);
                        table.children.push(PdfNode::Element(line));
                        table.children.extend(after);
                        continue;
                    } else if let Some((label, list)) = label.zip(self.list_of(story, &path)) {
                        out.extend(contents.take().map(PdfNode::Element));
                        let label = element(PdfRole::Label, vec![PdfNode::Content(vec![label])]);
                        let body = inside.into_iter().chain(after).collect();
                        let item = element(
                            PdfRole::ListItem,
                            vec![
                                PdfNode::Element(label),
                                PdfNode::Element(element(PdfRole::ListBody, body)),
                            ],
                        );
                        self.add_item(&mut lists, &mut out, list, item);
                        continue;
                    } else {
                        let paragraph = element(PdfRole::Paragraph, inside);
                        let paragraph = with_language(paragraph);
                        [PdfNode::Element(paragraph)]
                            .into_iter()
                            .filter(|node| !is_empty(node))
                            .chain(after)
                            .collect()
                    }
                }
                Block::Table(table) => vec![PdfNode::Element(self.table(story, &path, table))],
                Block::Other(_) => continue,
            };
            close_lists(&mut lists, &mut out, 0);
            out.extend(contents.take().map(PdfNode::Element));
            out.extend::<Vec<PdfNode>>(nodes);
        }
        close_lists(&mut lists, &mut out, 0);
        out.extend(contents.map(PdfNode::Element));
        out
    }

    /// A line of a table of contents or of a list of figures.
    fn is_contents(&self, paragraph: &Paragraph) -> bool {
        let style = self.resolver.paragraph_style(&paragraph.props);
        self.resolver.styles().get(style).is_some_and(|style| {
            let name = style.name.to_lowercase();
            name.strip_prefix("toc ")
                .is_some_and(|level| level.parse::<u8>().is_ok())
                || name == "table of figures"
        })
    }

    /// The list of a paragraph, the level in it, and whether it has numbers there.
    fn list_of(&self, story: StoryId, path: &Path) -> Option<(i32, u8, bool)> {
        let content = self.document.story(story)?;
        let (list, level) = self.resolver.paragraph_in(content, path).list?;
        let numbering = self.resolver.numbering();
        let (shape, _) = numbering.level(list, level, self.resolver.styles())?;
        Some((list, level, shape.format != NumberFormat::Bullet))
    }

    fn add_item(
        &self,
        lists: &mut Vec<OpenList>,
        out: &mut Vec<PdfNode>,
        (list, level, is_numbered): (i32, u8, bool),
        item: PdfElement,
    ) {
        let inner = lists.iter().take_while(|open| open.level < level).count();
        // A list of the same level that is another one ends here.
        let goes_on = lists
            .get(inner)
            .is_some_and(|open| open.level == level && open.list == list);
        close_lists(lists, out, inner + usize::from(goes_on));
        if !goes_on {
            let element = element(PdfRole::List { is_numbered }, Vec::new());
            lists.push(OpenList {
                list,
                level,
                element,
            });
        }
        if let Some(open) = lists.last_mut() {
            open.element.children.push(PdfNode::Element(item));
        }
    }

    fn table(&mut self, story: StoryId, path: &Path, table: &'a Table) -> PdfElement {
        let has_header = table.props.look.unwrap_or_default().first_row && table.rows.len() > 1;
        let spans = table.spans();
        let mut rows = Vec::with_capacity(table.rows.len());
        for (row, (own, spans)) in table.rows.iter().zip(&spans).enumerate() {
            let is_header = own.props.header == Some(true) || (row == 0 && has_header);
            let mut cells = Vec::with_capacity(own.cells.len());
            for (cell, (own, span)) in own.cells.iter().zip(spans).enumerate() {
                if span.is_covered {
                    continue;
                }
                let (columns, rows) = (span.columns as u32, span.rows as u32);
                let role = match is_header {
                    true => PdfRole::TableHeader { columns, rows },
                    false => PdfRole::TableCell { columns, rows },
                };
                let inside = |block: usize| path.inside(row, cell, block);
                let children = self.blocks(story, &own.blocks, &inside);
                cells.push(PdfNode::Element(element(role, children)));
            }
            rows.push(PdfNode::Element(element(PdfRole::TableRow, cells)));
        }
        let description = table.props.description.as_deref();
        PdfElement {
            description: description
                .filter(|text| !text.trim().is_empty())
                .map(str::to_owned),
            ..element(PdfRole::Table, rows)
        }
    }

    /// The language of a run, `None` when nothing says it.
    fn language(&self, paragraph: &Paragraph, at: usize, run: &Run, of: &Formats) -> Option<Str> {
        let props = self.resolver.run(&run.props, of);
        let text = paragraph.text.get(at..at + run.length as usize);
        let language = if props.right_to_left == Some(true) {
            &props.language_complex
        } else if text.is_some_and(is_east_asian) {
            &props.language_east_asia
        } else {
            &props.language
        };
        language
            .clone()
            .filter(|language| !language.is_empty() && !language.eq_ignore_ascii_case("x-none"))
    }

    fn pieces(&self, story: StoryId, path: &Path, paragraph: &'a Paragraph) -> Vec<Piece<'a>> {
        let Some(content) = self.document.story(story) else {
            return Vec::new();
        };
        let format = self.resolver.paragraph_in(content, path);
        let links = self.links.get(&(story, path.clone()));
        let mut pieces: Vec<Piece<'a>> = Vec::new();
        for (start, run) in paragraph.spans() {
            let end = start + run.length as usize;
            let object = run.content.object().map(|object| &**object);
            let kind = match object {
                Some(Object::Drawing(drawing)) => Kind::Drawing(drawing),
                Some(Object::Equation(equation)) => Kind::Equation(equation),
                Some(Object::NoteNumber { .. }) => Kind::NoteNumber,
                _ => Kind::Text,
            };
            let link = links.and_then(|links| {
                links
                    .iter()
                    .position(|(from, to, _)| (*from..*to).contains(&start))
            });
            let language = match object {
                None => self.language(paragraph, start, run, &format),
                // The marks of fields and the like say nothing.
                Some(_) => pieces.last().and_then(|last| last.language.clone()),
            };
            match (&kind, pieces.last_mut()) {
                (Kind::Text, Some(last))
                    if matches!(last.kind, Kind::Text)
                        && last.link == link
                        && (last.language == language || link.is_some()) =>
                {
                    last.end = end;
                }
                _ => pieces.push(Piece {
                    start,
                    end,
                    link,
                    language,
                    kind,
                }),
            }
        }
        pieces
    }

    /// What is in a paragraph, and what comes after it: the objects beside the text and the notes.
    fn paragraph(
        &mut self,
        story: StoryId,
        path: &Path,
        paragraph: &'a Paragraph,
    ) -> (Vec<PdfNode>, Vec<PdfNode>) {
        let (mut inside, mut after) = (Vec::new(), Vec::new());
        let key = (story, path.clone());
        let Some(places) = self.places.get(&key).filter(|_| !paragraph.is_empty()) else {
            return (inside, after);
        };
        let near = places[0].page;
        let mut pieces = self.pieces(story, path, paragraph);
        // The language of the paragraph is the one of its first words.
        let usual = self.document.styles.run_defaults.language.clone();
        let is_plain = |piece: &Piece| {
            matches!(piece.kind, Kind::Text) && piece.link.is_none() && piece.language == usual
        };
        if pieces.iter().all(is_plain) {
            let lines = places.iter().flat_map(|place| {
                let page = place.written;
                place.lines.iter().map(move |line| PdfArea {
                    page,
                    area: line.bounds(),
                })
            });
            inside.push(PdfNode::Content(lines.collect()));
            pieces.clear();
        }
        let pages: Vec<(usize, usize)> = places.iter().map(|at| (at.page, at.written)).collect();
        let mut links = self.links.remove(&key).unwrap_or_default();
        for piece in pieces {
            let at = Position::new(story, path.clone(), piece.start);
            let range = TextRange {
                start: at.clone(),
                end: at.with_offset(piece.end),
            };
            let areas = || -> Vec<PdfArea> {
                let on = |(page, written): &(usize, usize)| {
                    let (written, areas) = (*written, self.locator.selection(*page, &range));
                    areas.into_iter().map(move |area| PdfArea {
                        page: written,
                        area: area.bounds(),
                    })
                };
                pages.iter().flat_map(on).collect()
            };
            let (mut nodes, mut is_beside) = (Vec::new(), false);
            match &piece.kind {
                Kind::Text | Kind::NoteNumber => {
                    let areas = areas();
                    if !areas.is_empty() {
                        nodes.push(PdfNode::Content(areas));
                    }
                }
                Kind::Equation(equation) => {
                    nodes.extend(self.equation(&at, near, &pages, equation));
                }
                Kind::Drawing(drawing) => {
                    is_beside = drawing.anchor.is_some();
                    nodes = self.drawing(&at, near, &pages, drawing);
                }
            }
            if nodes.is_empty() {
                continue;
            }
            let other = piece
                .language
                .filter(|language| Some(language) != usual.as_ref());
            let language = other.map(|language| language.to_string());
            let role = match (&piece.kind, piece.link) {
                (_, Some(_)) => Some(PdfRole::Link),
                (Kind::NoteNumber, _) => Some(PdfRole::Label),
                (Kind::Text, _) if language.is_some() => Some(PdfRole::Span),
                _ => None,
            };
            if let Some(role) = role {
                let link = piece.link.and_then(|link| links.get_mut(link));
                nodes = vec![PdfNode::Element(PdfElement {
                    language,
                    links: link.map_or_else(Vec::new, |link| std::mem::take(&mut link.2)),
                    ..element(role, nodes)
                })];
            }
            match is_beside {
                true => after.extend(nodes),
                false => inside.extend(nodes),
            }
        }
        for (_, run) in paragraph.spans() {
            if let Some(Object::Note { endnote, story, .. }) =
                run.content.object().map(|object| &**object)
            {
                match endnote {
                    true => self.endnotes.push(*story),
                    false => after.extend(self.note(*story)),
                }
            }
        }
        (inside, after)
    }

    fn equation(
        &self,
        at: &Position,
        near: usize,
        pages: &[(usize, usize)],
        equation: &Equation,
    ) -> Option<PdfNode> {
        let areas = self.locator.equation(at, near)?.areas();
        let areas = areas.into_iter().filter_map(|(page, area)| {
            let (_, page) = *pages.iter().find(|known| known.0 == page)?;
            let area = area.bounds();
            Some(PdfArea { page, area })
        });
        Some(PdfNode::Element(PdfElement {
            description: Some(Math::read(&equation.element).to_linear()),
            ..element(PdfRole::Formula, vec![PdfNode::Content(areas.collect())])
        }))
    }

    /// A picture or a shape, with the text in it.
    fn drawing(
        &mut self,
        at: &Position,
        near: usize,
        pages: &[(usize, usize)],
        drawing: &Drawing,
    ) -> Vec<PdfNode> {
        let mut text = Vec::new();
        for story in &drawing.stories {
            text.extend(self.story(*story));
        }
        let description = drawing.description.trim();
        let is_silent = drawing.is_decorative() || (description.is_empty() && !text.is_empty());
        let place = self.locator.object(at, near).filter(|_| !is_silent);
        let figure = place.and_then(|place| {
            let (_, page) = *pages.iter().find(|known| known.0 == place.page)?;
            let area = place.place.bounds();
            Some(PdfNode::Element(PdfElement {
                description: (!description.is_empty()).then(|| description.to_owned()),
                ..element(
                    PdfRole::Figure,
                    vec![PdfNode::Content(vec![PdfArea { page, area }])],
                )
            }))
        });
        if text.is_empty() {
            return figure.into_iter().collect();
        }
        let section = element(PdfRole::Section, figure.into_iter().chain(text).collect());
        vec![PdfNode::Element(section)]
    }
}

type Formats = Arc<ferroui_word_model::resolve::ParagraphFormat>;

fn is_empty(node: &PdfNode) -> bool {
    matches!(node, PdfNode::Element(element) if element.children.is_empty())
}

/// Gives a paragraph the language of its text where all of it has the same one.
fn with_language(mut paragraph: PdfElement) -> PdfElement {
    let [PdfNode::Element(only)] = paragraph.children.as_mut_slice() else {
        return paragraph;
    };
    if only.role == PdfRole::Span {
        paragraph.language = only.language.take();
        paragraph.children = std::mem::take(&mut only.children);
    }
    paragraph
}

/// Puts the lists that are deeper than `keep` into the items they belong to.
fn close_lists(lists: &mut Vec<OpenList>, out: &mut Vec<PdfNode>, keep: usize) {
    while lists.len() > keep {
        let Some(list) = lists.pop() else { return };
        let item = lists
            .last_mut()
            .and_then(|below| below.element.children.last_mut());
        let body = item.and_then(|item| match item {
            PdfNode::Element(item) => item.children.last_mut(),
            PdfNode::Content(_) => None,
        });
        match body {
            Some(PdfNode::Element(body)) => body.children.push(PdfNode::Element(list.element)),
            _ => out.push(PdfNode::Element(list.element)),
        }
    }
}
