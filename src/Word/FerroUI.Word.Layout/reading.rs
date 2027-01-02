//! The text of a story as it is read aloud: with the numbers of lists and notes, and without the
//! codes of fields and what is hidden. Each place in it leads to one in the document and back.

use crate::context::Options;
use crate::locate::Locator;
use crate::node::{is_removed, Node, ParagraphNode};
use ferroui_word_model::props::{RunProps, UnderlineKind};
use ferroui_word_model::resolve::ParagraphFormat;
use ferroui_word_model::{chars, Content, Object, Path, Position, StoryId, TextRange};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

/// Units of a paragraph that are read as other ones, or not at all.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Swap {
    /// Empty for what is only read, such as the number of a list.
    own: Range<u32>,
    read: Range<u32>,
}

/// A paragraph as it is read, without its end.
#[derive(Default)]
pub(crate) struct Reading {
    text: Vec<u16>,
    /// Between them the text is the same.
    swaps: Vec<Swap>,
    /// Pictures, shapes and equations: where they are read, and where they are.
    objects: Vec<(u32, u32)>,
}

impl Reading {
    fn of(node: &ParagraphNode, options: &Options) -> Self {
        let mut reading = Self::default();
        if let Some(label) = &node.label {
            if !label.text.is_empty() {
                reading.instead(0..0, label.text.encode_utf16());
                reading.instead(0..0, [0x20]);
            }
        }
        let mut codes: Vec<bool> = node.fields.iter().map(|field| !field.result).collect();
        let own_numbers = node.notes.borrow();
        let mut numbers = own_numbers.iter();
        let paragraph = node.paragraph();
        for (index, (start, run)) in paragraph.spans().enumerate() {
            let own = start as u32..start as u32 + run.length;
            let is_hidden = codes.contains(&true)
                || is_removed(options, run.wrap.as_ref())
                || run.props.vanish == Some(true) && !options.hidden_text;
            let object = match &run.content {
                Content::Text if !is_hidden => {
                    let units = &paragraph.text[start..start + run.length as usize];
                    reading.same(own, units);
                    continue;
                }
                Content::Text | Content::Code => {
                    reading.instead(own, []);
                    continue;
                }
                Content::Object(object) => object,
            };
            match &**object {
                Object::FieldBegin(_) => codes.push(true),
                Object::FieldSeparator => {
                    if let Some(code) = codes.last_mut() {
                        *code = false;
                    }
                }
                Object::FieldEnd => {
                    let was_code = codes.pop() == Some(true);
                    if was_code && !codes.contains(&true) && !is_removed(options, run.wrap.as_ref())
                    {
                        reading.instead(own, paragraph.figure_text(index).encode_utf16());
                        continue;
                    }
                }
                Object::Note { .. } | Object::NoteNumber { .. } => {
                    let number = numbers.next().filter(|_| !is_hidden);
                    reading.instead(own, number.iter().flat_map(|number| number.encode_utf16()));
                    continue;
                }
                _ if is_hidden => {}
                Object::Drawing(_) | Object::Equation(_) => {
                    reading.objects.push((reading.text.len() as u32, own.start));
                    reading.text.push(chars::OBJECT);
                    continue;
                }
                Object::Tab { .. } => {
                    reading.instead(own, [chars::TAB]);
                    continue;
                }
                Object::Break(_) => {
                    reading.instead(own, [chars::LINE_BREAK]);
                    continue;
                }
                Object::Symbol { unit, .. } => {
                    reading.instead(own, [*unit]);
                    continue;
                }
                Object::Ruby(ruby) => {
                    let base = ruby.base.iter().flat_map(|(part, _)| part.encode_utf16());
                    reading.instead(own, base);
                    continue;
                }
                _ => {}
            }
            reading.instead(own, []);
        }
        reading
    }

    fn same(&mut self, own: Range<u32>, units: &[u16]) {
        for (at, unit) in (own.start..).zip(units) {
            match *unit {
                0..0x20 => match chars::plain(*unit) {
                    // A line feed is only at the end of a paragraph.
                    Some('\n') => self.text.push(chars::LINE_BREAK),
                    Some(plain) => self.text.push(plain as u16),
                    None => self.instead(at..at + 1, []),
                },
                unit => self.text.push(unit),
            }
        }
    }

    fn instead(&mut self, own: Range<u32>, units: impl IntoIterator<Item = u16>) {
        let start = self.text.len() as u32;
        self.text.extend(units);
        let read = start..self.text.len() as u32;
        if read.len() == own.len() {
            return;
        }
        match self.swaps.last_mut() {
            // What is left out goes together.
            Some(last) if last.own.end == own.start && last.read.is_empty() && read.is_empty() => {
                last.own.end = own.end;
            }
            _ => self.swaps.push(Swap { own, read }),
        }
    }

    fn read(&self, own: usize) -> usize {
        let own = own as u32;
        let mut known = (0, 0);
        for swap in &self.swaps {
            if own < swap.own.start {
                break;
            }
            if own < swap.own.end {
                return swap.read.start as usize;
            }
            known = (swap.own.end, swap.read.end);
        }
        ((known.1 + own - known.0) as usize).min(self.text.len())
    }

    /// Where something is that is read. Between two places that read the same, `after` takes the
    /// later one.
    fn own(&self, read: usize, after: bool) -> usize {
        let read = read as u32;
        let mut known = (0, 0);
        for swap in &self.swaps {
            if read < swap.read.start || read == swap.read.start && !after {
                break;
            }
            if read < swap.read.end {
                return swap.own.start as usize;
            }
            known = (swap.own.end, swap.read.end);
        }
        (known.0 + read - known.1) as usize
    }
}

impl ParagraphNode {
    fn reading(&self, options: &Options) -> Rc<Reading> {
        let mut reading = self.reading.borrow_mut();
        let reading = reading.get_or_insert_with(|| Rc::new(Reading::of(self, options)));
        reading.clone()
    }
}

struct Place {
    /// Where it begins in the text.
    start: usize,
    path: Path,
    reading: Rc<Reading>,
}

/// The text of a story as it is read aloud, in UTF-16 units. Each paragraph ends with a line feed.
pub struct StoryReading {
    story: StoryId,
    text: Rc<[u16]>,
    places: Vec<Place>,
    tables: Vec<(Path, Range<usize>)>,
}

impl StoryReading {
    fn of(story: StoryId, nodes: &[Node], options: &Options) -> Self {
        struct Reader<'o> {
            options: &'o Options,
            text: Vec<u16>,
            places: Vec<Place>,
            tables: Vec<(Path, Range<usize>)>,
        }
        impl Reader<'_> {
            fn read(&mut self, nodes: &[Node], path: &dyn Fn(usize) -> Path) {
                for (index, node) in nodes.iter().enumerate() {
                    match node {
                        Node::Paragraph(node) if !node.hidden => {
                            let reading = node.reading(self.options);
                            let start = self.text.len();
                            self.text.extend(&reading.text);
                            self.text.push(0x0A);
                            self.places.push(Place {
                                start,
                                path: path(index),
                                reading,
                            });
                        }
                        Node::Table(table) => {
                            let (own, start) = (path(index), self.text.len());
                            let number = self.tables.len();
                            self.tables.push((own.clone(), start..start));
                            for (row, cells) in table.rows.iter().enumerate() {
                                for (cell, content) in cells.cells.iter().enumerate() {
                                    self.read(&content.nodes, &|block| {
                                        own.inside(row, cell, block)
                                    });
                                }
                            }
                            self.tables[number].1.end = self.text.len();
                        }
                        _ => {}
                    }
                }
            }
        }
        let mut reader = Reader {
            options,
            text: Vec::new(),
            places: Vec::new(),
            tables: Vec::new(),
        };
        reader.read(nodes, &Path::top);
        Self {
            story,
            text: reader.text.into(),
            places: reader.places,
            tables: reader.tables,
        }
    }

    pub fn story(&self) -> StoryId {
        self.story
    }

    pub fn text(&self) -> &Rc<[u16]> {
        &self.text
    }

    /// Where a place of the document is read. For text that is not read it is the place after it.
    pub fn offset(&self, position: &Position) -> usize {
        let index = self
            .places
            .partition_point(|place| place.path < position.path);
        match self.places.get(index) {
            Some(place) if place.path == position.path => {
                place.start + place.reading.read(position.offset as usize)
            }
            Some(place) => place.start,
            None => self.text.len().saturating_sub(1),
        }
    }

    /// The place in the document of what is read. `after` takes the later one of two places that
    /// are read as the same one, as around the code of a field.
    pub fn position(&self, offset: usize, after: bool) -> Option<Position> {
        let index = self.places.partition_point(|place| place.start <= offset);
        let place = self.places.get(index.checked_sub(1)?)?;
        let read = (offset - place.start).min(place.reading.text.len());
        let own = place.reading.own(read, after);
        Some(Position::new(self.story, place.path.clone(), own))
    }

    /// The range of the document that is read as some text.
    pub fn range(&self, range: Range<usize>) -> Option<TextRange> {
        if range.is_empty() {
            return Some(TextRange::at(self.position(range.start, true)?));
        }
        let start = self.position(range.start, true)?;
        // With the end of a paragraph the next one begins, except behind the last.
        let end = self.position(range.end.min(self.text.len() - 1), false)?;
        Some(TextRange::new(start, end))
    }

    /// The pictures, shapes and equations in a part of the text: where they are read, and where
    /// they are.
    pub fn objects(&self, range: Range<usize>) -> impl Iterator<Item = (usize, Position)> + '_ {
        let first = self
            .places
            .partition_point(|place| place.start <= range.start);
        let places = self.places[first.saturating_sub(1)..].iter();
        let places = places.take_while(move |place| place.start < range.end);
        places.flat_map(move |place| {
            let objects = place.reading.objects.iter();
            objects.filter_map(move |(read, own)| {
                let at = place.start + *read as usize;
                let position = || Position::new(self.story, place.path.clone(), *own as usize);
                (range.start..range.end)
                    .contains(&at)
                    .then(|| (at, position()))
            })
        })
    }

    /// The tables with the text in them, in the order in which they begin.
    pub fn tables(&self) -> &[(Path, Range<usize>)] {
        &self.tables
    }
}

/// How text looks, with everything from its styles.
#[derive(Clone, Debug)]
pub struct TextLook {
    pub props: Arc<RunProps>,
    pub paragraph: Arc<ParagraphFormat>,
    pub font: Arc<str>,
    /// In points.
    pub size: f64,
    /// Nothing for the automatic color.
    pub color: Option<[u8; 3]>,
    /// The highlight or the shading.
    pub ground: Option<[u8; 3]>,
    pub underline: Option<UnderlineKind>,
}

impl Locator<'_> {
    /// A number that is another one after each change of the document.
    pub fn version(&self) -> u64 {
        self.layout.version()
    }

    pub fn made_pages(&self) -> usize {
        self.layout.made_pages()
    }

    /// The text of a story as it is read aloud.
    pub fn reading(&self, story: StoryId) -> StoryReading {
        let context = &self.layout.context;
        if story == StoryId::BODY {
            return StoryReading::of(story, &self.layout.outline.nodes, &context.options);
        }
        let nodes = self.story_nodes(story);
        let outline = nodes.outline.borrow();
        StoryReading::of(story, &outline.nodes, &context.options)
    }

    /// How the text behind a position looks, and the offsets in its paragraph between which it
    /// looks the same.
    pub fn look(&self, position: &Position) -> Option<(TextLook, Range<usize>)> {
        let node = self.node(position)?;
        let paragraph = node.paragraph();
        let end = paragraph.len();
        let (props, range) = match paragraph.run_at(position.offset as usize) {
            Some((index, start)) => {
                let run = &paragraph.runs[index];
                (&run.props, start..start + run.length as usize)
            }
            None => (&paragraph.mark, end..end),
        };
        let look = self.layout.context.look(props, &node.format);
        let found = TextLook {
            props: look.props.clone(),
            paragraph: node.format.clone(),
            font: look.style.style().fonts[0].family.clone(),
            size: look.size * 0.75,
            color: look.color,
            ground: look.ground,
            underline: look.underline.map(|(kind, _)| kind),
        };
        Some((found, range))
    }
}
