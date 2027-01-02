use crate::chars;
use crate::props::*;
use crate::Str;
use ferroui_openxml::Element;
use smallvec::SmallVec;
use std::sync::Arc;

/// A story of a document: its body, a header, a note, a text box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StoryId(pub u32);

impl StoryId {
    pub const BODY: Self = Self(0);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StoryKind {
    #[default]
    Body,
    Header,
    Footer,
    Footnote,
    Endnote,
    /// The line between text and footnotes, or the one over notes that continue.
    NoteSeparator,
    Comment,
    TextBox,
}

/// A text of its own in a document. It always has at least one paragraph, and ends with one.
#[derive(Clone, Debug, Default)]
pub struct Story {
    pub kind: StoryKind,
    pub blocks: Vec<Arc<Block>>,
}

impl Story {
    /// A story with one empty paragraph.
    pub fn empty(kind: StoryKind) -> Self {
        Self {
            kind,
            blocks: vec![Arc::new(Block::Paragraph(Paragraph::default()))],
        }
    }

    /// Calls `visit` with every paragraph, also those in tables.
    pub fn visit_paragraphs<'s>(&'s self, visit: &mut dyn FnMut(&'s Paragraph)) {
        visit_paragraphs(&self.blocks, visit);
    }

    /// The text without formatting: paragraphs end with a line feed, cells with a tab.
    pub fn plain_text(&self) -> String {
        let mut text = String::new();
        plain_text(&self.blocks, &mut text);
        text
    }
}

/// Calls `visit` with every paragraph of blocks, also those in tables.
pub fn visit_paragraphs<'b>(blocks: &'b [Arc<Block>], visit: &mut dyn FnMut(&'b Paragraph)) {
    for block in blocks {
        match &**block {
            Block::Paragraph(paragraph) => visit(paragraph),
            Block::Table(table) => {
                for cell in table.rows.iter().flat_map(|row| &row.cells) {
                    visit_paragraphs(&cell.blocks, visit);
                }
            }
            Block::Other(_) => {}
        }
    }
}

fn plain_text(blocks: &[Arc<Block>], text: &mut String) {
    for block in blocks {
        match &**block {
            Block::Paragraph(paragraph) => {
                text.push_str(&paragraph.plain_text());
                text.push('\n');
            }
            Block::Table(table) => {
                for row in &table.rows {
                    for (index, cell) in row.cells.iter().enumerate() {
                        if index > 0 {
                            text.push('\t');
                        }
                        plain_text(&cell.blocks, text);
                        if text.ends_with('\n') {
                            text.pop();
                        }
                    }
                    text.push('\n');
                }
            }
            Block::Other(_) => {}
        }
    }
}

/// A part of a story.
#[derive(Clone, Debug)]
pub enum Block {
    Paragraph(Paragraph),
    Table(Table),
    /// Something between paragraphs the model does not know. It is not shown.
    Other(Other),
}

impl Block {
    pub fn paragraph(&self) -> Option<&Paragraph> {
        match self {
            Self::Paragraph(paragraph) => Some(paragraph),
            _ => None,
        }
    }

    pub fn table(&self) -> Option<&Table> {
        match self {
            Self::Table(table) => Some(table),
            _ => None,
        }
    }

    pub fn wrap(&self) -> Option<&Arc<Wrap>> {
        match self {
            Self::Paragraph(paragraph) => paragraph.wrap.as_ref(),
            Self::Table(table) => table.wrap.as_ref(),
            Self::Other(other) => other.wrap.as_ref(),
        }
    }

    pub fn set_wrap(&mut self, wrap: Option<Arc<Wrap>>) {
        match self {
            Self::Paragraph(paragraph) => paragraph.wrap = wrap,
            Self::Table(table) => table.wrap = wrap,
            Self::Other(other) => other.wrap = wrap,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Other {
    pub element: Arc<Element>,
    pub wrap: Option<Arc<Wrap>>,
}

/// An element around blocks, rows, cells or runs. What lies between the same elements shares the
/// same address; the elements further out are the parents.
#[derive(Clone, Debug)]
pub struct Wrap {
    pub parent: Option<Arc<Wrap>>,
    pub kind: WrapKind,
}

#[derive(Clone, Debug)]
pub enum WrapKind {
    Hyperlink(Hyperlink),
    /// Inserted, deleted or moved content that is not accepted yet.
    Revision(Revision),
    /// A content control.
    Control(Control),
    /// A smart tag, custom markup or a direction override: the element without its content.
    Element(Arc<Element>),
}

impl Wrap {
    pub fn new(parent: Option<Arc<Self>>, kind: WrapKind) -> Arc<Self> {
        Arc::new(Self { parent, kind })
    }

    /// The elements from the innermost to the outermost.
    pub fn chain(wrap: Option<&Arc<Self>>) -> impl Iterator<Item = &Arc<Self>> {
        std::iter::successors(wrap, |wrap| wrap.parent.as_ref())
    }

    /// The elements from the outermost to the innermost.
    pub fn outside_in(wrap: Option<&Arc<Self>>) -> SmallVec<[&Arc<Self>; 4]> {
        let mut chain: SmallVec<[&Arc<Self>; 4]> = Self::chain(wrap).collect();
        chain.reverse();
        chain
    }

    pub fn hyperlink(wrap: Option<&Arc<Self>>) -> Option<&Hyperlink> {
        Self::chain(wrap).find_map(|wrap| match &wrap.kind {
            WrapKind::Hyperlink(link) => Some(link),
            _ => None,
        })
    }

    pub fn control(wrap: Option<&Arc<Self>>) -> Option<(&Arc<Self>, &Control)> {
        Self::chain(wrap).find_map(|wrap| match &wrap.kind {
            WrapKind::Control(control) => Some((wrap, control)),
            _ => None,
        })
    }

    pub fn revisions(wrap: Option<&Arc<Self>>) -> impl Iterator<Item = &Revision> {
        Self::chain(wrap).filter_map(|wrap| match &wrap.kind {
            WrapKind::Revision(revision) => Some(revision),
            _ => None,
        })
    }
}

/// Where a link leads.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Hyperlink {
    /// The address outside of the document.
    pub target: Option<Str>,
    /// A bookmark in this document, or a place in the target.
    pub anchor: Option<Str>,
    pub tooltip: Option<Str>,
    pub frame: Option<Str>,
    pub location: Option<Str>,
    pub history: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RevisionKind {
    Inserted,
    Deleted,
    MovedFrom,
    MovedTo,
}

impl RevisionKind {
    /// Whether the content is gone when the revision is accepted.
    pub fn removes(self) -> bool {
        matches!(self, Self::Deleted | Self::MovedFrom)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Revision {
    pub kind: RevisionKind,
    pub author: Author,
}

named! {
    /// What of a content control is locked.
    pub enum ControlLock {
        Unlocked = "unlocked",
        /// The control cannot be deleted.
        Control = "sdtLocked",
        /// The content cannot be edited.
        Content = "contentLocked",
        Both = "sdtContentLocked",
    }
}
named! {
    pub enum ControlAppearance { Box = "boundingBox", Tags = "tags", Hidden = "hidden", }
}

/// A content control.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Control {
    pub kind: ControlKind,
    pub title: Option<Str>,
    pub tag: Option<Str>,
    pub id: Option<i32>,
    pub lock: Option<ControlLock>,
    /// The building block that holds the placeholder text.
    pub placeholder: Option<Str>,
    pub shows_placeholder: bool,
    /// The control goes when its content is edited.
    pub temporary: bool,
    pub props: Option<Arc<RunProps>>,
    pub color: Option<Color>,
    pub appearance: Option<ControlAppearance>,
    /// Other elements of the properties, among them the data binding.
    pub extra: Vec<Arc<Element>>,
    pub end_props: Option<Arc<Element>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum ControlKind {
    /// A control without a type holds any content, as a rich text one does.
    #[default]
    Any,
    RichText,
    Text {
        multi_line: bool,
    },
    ComboBox(ControlList),
    DropDown(ControlList),
    Date(ControlDate),
    CheckBox(ControlCheck),
    Picture,
    Equation,
    Group,
    Citation,
    Bibliography,
    /// A gallery of building blocks: a table of contents, page numbers.
    Gallery {
        list: bool,
        gallery: Option<Str>,
        category: Option<Str>,
        unique: bool,
    },
    RepeatingSection(Option<Arc<Element>>),
    RepeatingItem,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ControlList {
    /// What is shown and what is stored.
    pub items: Vec<(Str, Str)>,
    pub last_value: Option<Str>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ControlDate {
    pub value: Option<Str>,
    pub format: Option<Str>,
    pub language: Option<Str>,
    pub store_as: Option<Str>,
    pub calendar: Option<Str>,
}

/// The state of a check box and the characters for both states.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ControlCheck {
    pub checked: bool,
    pub checked_symbol: (Str, u16),
    pub unchecked_symbol: (Str, u16),
}

impl Default for ControlCheck {
    fn default() -> Self {
        Self {
            checked: false,
            checked_symbol: ("MS Gothic".into(), 0x2612),
            unchecked_symbol: ("MS Gothic".into(), 0x2610),
        }
    }
}

/// A paragraph: text with formatting, and the properties its mark carries.
#[derive(Clone, Debug, Default)]
pub struct Paragraph {
    pub props: Arc<ParagraphProps>,
    /// The properties of the paragraph mark. They decide the height of an empty paragraph and the
    /// look of its number.
    pub mark: Arc<RunProps>,
    /// Whether the mark itself is inserted or deleted.
    pub mark_revisions: SmallVec<[Arc<Revision>; 1]>,
    /// The section that ends with this paragraph.
    pub section: Option<Arc<SectionProps>>,
    pub text: Vec<u16>,
    /// Cover the text without gaps.
    pub runs: Vec<Run>,
    /// Points in the text, in the order of their offsets.
    pub points: Vec<Point>,
    pub wrap: Option<Arc<Wrap>>,
    /// An identifier other parts of the file use for the paragraph.
    pub id: Option<u32>,
    /// Whether what is under the heading is hidden at the moment. Files do not have it: without
    /// it [`ParagraphProps::collapsed`] counts.
    pub folded: Option<bool>,
}

/// Text with the same formatting.
#[derive(Clone, Debug)]
pub struct Run {
    /// UTF-16 units.
    pub length: u32,
    pub props: Arc<RunProps>,
    pub content: Content,
    pub wrap: Option<Arc<Wrap>>,
}

#[derive(Clone, Debug)]
pub enum Content {
    Text,
    /// The code of a field, which is not shown.
    Code,
    /// One character of the text stands for an object.
    Object(Arc<Object>),
}

impl Content {
    pub fn object(&self) -> Option<&Arc<Object>> {
        match self {
            Self::Object(object) => Some(object),
            _ => None,
        }
    }
}

/// A point between two characters that other parts of the document refer to.
#[derive(Clone, Debug)]
pub struct Point {
    pub offset: u32,
    pub kind: PointKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PointKind {
    BookmarkStart {
        id: u32,
        name: Str,
        /// The columns of a table the bookmark covers.
        columns: Option<(u16, u16)>,
    },
    BookmarkEnd {
        id: u32,
    },
    CommentStart {
        id: u32,
    },
    CommentEnd {
        id: u32,
    },
    /// A range that somebody may edit in a protected document.
    PermissionStart {
        id: Str,
        editor: Option<Str>,
        group: Option<Str>,
        columns: Option<(u16, u16)>,
    },
    PermissionEnd {
        id: Str,
    },
    /// The ends of moved text; the name connects where it was and where it is.
    MoveStart {
        from: bool,
        id: u32,
        name: Str,
        author: Author,
    },
    MoveEnd {
        from: bool,
        id: u32,
    },
    /// An empty element the model does not know.
    Other(Arc<Element>),
}

impl PointKind {
    /// Whether the point belongs to what follows it.
    pub fn is_start(&self) -> bool {
        matches!(
            self,
            Self::BookmarkStart { .. }
                | Self::CommentStart { .. }
                | Self::PermissionStart { .. }
                | Self::MoveStart { .. }
        )
    }
}

named! {
    pub enum TabAlignment { Left = "left", Center = "center", Right = "right", }
}
named! {
    pub enum TabBase { Margin = "margin", Indent = "indent", }
}
named! {
    /// Where the text goes on behind a line break.
    pub enum BreakClear { None = "none", Left = "left", Right = "right", All = "all", }
}

/// What a single character of the text stands for.
#[derive(Clone, Debug)]
pub enum Object {
    /// A picture, a shape, a chart or an embedded object.
    Drawing(Drawing),
    Equation(Equation),
    FieldBegin(FieldMark),
    FieldSeparator,
    FieldEnd,
    /// The reference to a footnote or an endnote.
    Note {
        endnote: bool,
        story: StoryId,
        /// The text behind the reference is its mark, and not a number.
        custom_mark: bool,
    },
    /// The number of a note at its start.
    NoteNumber {
        endnote: bool,
    },
    /// The mark of a comment.
    Comment {
        id: u32,
    },
    /// The mark at the start of a comment.
    CommentNumber,
    /// The line between text and notes.
    Separator,
    ContinuationSeparator,
    /// A character by its number in a font.
    Symbol {
        font: Str,
        unit: u16,
    },
    /// A tab to an edge or the middle of the line.
    Tab {
        alignment: TabAlignment,
        base: TabBase,
        leader: TabLeader,
    },
    /// A line break behind which the text goes on below floating objects.
    Break(BreakClear),
    /// Small text over other text.
    Ruby(Ruby),
    /// The number of the page, or a part of the date, as old files have them.
    Value(ValueKind),
    /// Anything else, which is not shown.
    Other(Arc<Element>),
}

named! {
    pub enum ValueKind {
        PageNumber = "pgNum",
        DayShort = "dayShort",
        DayLong = "dayLong",
        MonthShort = "monthShort",
        MonthLong = "monthLong",
        YearShort = "yearShort",
        YearLong = "yearLong",
    }
}

impl Object {
    /// The character that stands for the object.
    pub fn unit(&self) -> u16 {
        match self {
            Self::FieldBegin(_) => chars::FIELD_BEGIN,
            Self::FieldSeparator => chars::FIELD_SEPARATOR,
            Self::FieldEnd => chars::FIELD_END,
            Self::Note { .. } | Self::NoteNumber { .. } => chars::NOTE,
            Self::Comment { .. } | Self::CommentNumber => chars::COMMENT,
            Self::Tab { .. } => chars::TAB,
            Self::Break(_) => chars::LINE_BREAK,
            _ => chars::OBJECT,
        }
    }
}

/// The start of a field.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FieldMark {
    /// The result has to be computed again.
    pub dirty: bool,
    /// The result is never computed again.
    pub locked: bool,
    /// Data of the program that wrote the field, and the properties of a form field.
    pub data: Vec<Arc<Element>>,
}

/// An equation in Office Math.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Equation {
    /// `m:oMath`, or `m:oMathPara` for equations on lines of their own.
    pub element: Arc<Element>,
}

impl Equation {
    pub fn is_display(&self) -> bool {
        &*self.element.local == "oMathPara"
    }
}

/// Text with small text over it.
#[derive(Clone, Debug)]
pub struct Ruby {
    pub element: Arc<Element>,
    pub base: Vec<(Arc<str>, Arc<RunProps>)>,
    pub text: Vec<(Arc<str>, Arc<RunProps>)>,
    pub alignment: Str,
    /// Half-points.
    pub size: i32,
    /// The distance of the baselines in half-points.
    pub raise: i32,
}

/// A picture, a shape, a chart or an embedded object. The element is what the file says; the
/// other fields are read from it.
#[derive(Clone, Debug)]
pub struct Drawing {
    /// `w:drawing`, `w:pict`, `w:object`, or the alternate content around them. The stories of
    /// text boxes are replaced by [`story_element`]s, and the identifiers of relationships by
    /// those of the resources of the document.
    pub element: Arc<Element>,
    /// The size in EMU.
    pub width: i64,
    pub height: i64,
    /// The room effects take outside of the size: left, top, right, bottom.
    pub effects: [i64; 4],
    /// Absent for a drawing in the line.
    pub anchor: Option<Arc<Anchor>>,
    pub name: Str,
    pub description: Str,
    /// It is in the document, but not shown.
    pub hidden: bool,
    /// The stories of its text boxes in the order of the element.
    pub stories: Vec<StoryId>,
}

named! {
    pub enum HorizontalBase {
        Margin = "margin",
        Page = "page",
        Column = "column",
        Character = "character",
        LeftMargin = "leftMargin",
        RightMargin = "rightMargin",
        InsideMargin = "insideMargin",
        OutsideMargin = "outsideMargin",
    }
}
named! {
    pub enum VerticalBase {
        Margin = "margin",
        Page = "page",
        Paragraph = "paragraph",
        Line = "line",
        TopMargin = "topMargin",
        BottomMargin = "bottomMargin",
        InsideMargin = "insideMargin",
        OutsideMargin = "outsideMargin",
    }
}

/// Where along one axis a floating object is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// EMU.
    Offset(i64),
    Align(AnchorAlign),
    /// Thousandths of a percent of the base.
    Percent(i32),
}

named! {
    /// Which sides of an object have text.
    pub enum WrapSide { Both = "bothSides", Left = "left", Right = "right", Largest = "largest", }
}

/// How text runs around a floating object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextWrap {
    None,
    Square(WrapSide),
    /// Along a contour in 21600ths of the size; `through` also fills its gaps.
    Tight {
        side: WrapSide,
        through: bool,
        contour: Arc<[(i32, i32)]>,
    },
    TopBottom,
}

/// The place of a floating object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub behind_text: bool,
    /// The order of the objects, from the back to the front.
    pub order: u32,
    pub locked: bool,
    pub in_cell: bool,
    pub allow_overlap: bool,
    pub horizontal: (HorizontalBase, Place),
    pub vertical: (VerticalBase, Place),
    pub wrap: TextWrap,
    /// The distance of the text in EMU: left, top, right, bottom.
    pub distance: [i64; 4],
    /// A size relative to the page: the base and thousandths of a percent.
    pub relative_width: Option<(Str, i32)>,
    pub relative_height: Option<(Str, i32)>,
}

/// The name of the element that stands for the content of a text box in the element of a drawing.
const STORY: &str = "ferroui-story";

/// The element that stands for a story in the element of a drawing.
pub fn story_element(story: StoryId) -> Element {
    Element::new(ferroui_openxml::Ns::NONE, STORY).with_attr("id", story.0.to_string())
}

/// The story an element made by [`story_element`] stands for.
pub fn element_story(element: &Element) -> Option<StoryId> {
    (&*element.local == STORY)
        .then(|| element.attr("id")?.parse().ok().map(StoryId))
        .flatten()
}

impl Paragraph {
    /// A paragraph of plain text.
    pub fn new(text: &str) -> Self {
        let mut paragraph = Self::default();
        paragraph.push_text(text, &Arc::default());
        paragraph
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Adds text at the end. Tabs and line feeds become the tab and the line break of a
    /// paragraph; other control characters are left out.
    pub fn push_text(&mut self, text: &str, props: &Arc<RunProps>) {
        self.push_units(text, props, Content::Text, None);
    }

    /// Adds text at the end, in a run of its own where the last one differs.
    pub fn push_units(
        &mut self,
        text: &str,
        props: &Arc<RunProps>,
        content: Content,
        wrap: Option<Arc<Wrap>>,
    ) {
        if matches!(content, Content::Code) {
            // A line break in a code is one of the text, as it is in files.
            if let Some((line, rest)) = text.split_once('\u{B}') {
                self.push_units(line, props, Content::Code, wrap.clone());
                self.push_units("\n", props, Content::Text, wrap.clone());
                self.push_units(rest, props, Content::Code, wrap);
                return;
            }
        }
        let start = self.text.len();
        let line = if matches!(content, Content::Code) {
            u16::from(b' ')
        } else {
            chars::LINE_BREAK
        };
        for unit in text.encode_utf16() {
            match unit {
                0x0A => self.text.push(line),
                0..0x20 if unit != chars::TAB => {}
                chars::OBJECT => {}
                unit => self.text.push(unit),
            }
        }
        self.push_run(self.text.len() - start, props, content, wrap);
    }

    /// Covers text just added to [`text`](Self::text) by a run.
    pub fn push_run(
        &mut self,
        length: usize,
        props: &Arc<RunProps>,
        content: Content,
        wrap: Option<Arc<Wrap>>,
    ) {
        if length == 0 {
            return;
        }
        if let Some(last) = self.runs.last_mut() {
            if last.joins(props, &content, &wrap) {
                last.length += length as u32;
                return;
            }
        }
        self.runs.push(Run {
            length: length as u32,
            props: props.clone(),
            content,
            wrap,
        });
    }

    pub fn push_object(&mut self, object: Object, props: &Arc<RunProps>, wrap: Option<Arc<Wrap>>) {
        self.text.push(object.unit());
        self.runs.push(Run {
            length: 1,
            props: props.clone(),
            content: Content::Object(Arc::new(object)),
            wrap,
        });
    }

    /// The runs with the offsets at which they start.
    pub fn spans(&self) -> impl DoubleEndedIterator<Item = (usize, &Run)> {
        let mut end = 0;
        self.runs
            .iter()
            .map(move |run| {
                let start = end;
                end += run.length as usize;
                (start, run)
            })
            .collect::<SmallVec<[_; 8]>>()
            .into_iter()
    }

    /// The index of the run that holds the character at `offset`, and where it starts.
    pub fn run_at(&self, offset: usize) -> Option<(usize, usize)> {
        let mut start = 0;
        for (index, run) in self.runs.iter().enumerate() {
            let end = start + run.length as usize;
            if offset < end {
                return Some((index, start));
            }
            start = end;
        }
        None
    }

    /// The object at an offset.
    pub fn object_at(&self, offset: usize) -> Option<&Arc<Object>> {
        let (index, _) = self.run_at(offset)?;
        self.runs[index].content.object()
    }

    /// The text that can be read: without the codes of fields and without objects.
    pub fn plain_text(&self) -> String {
        let mut text = Vec::with_capacity(self.text.len());
        let mut depth: SmallVec<[bool; 4]> = SmallVec::new();
        for (index, (start, run)) in self.spans().enumerate() {
            match &run.content {
                Content::Object(object) => match &**object {
                    Object::FieldBegin(_) => depth.push(true),
                    Object::FieldSeparator => {
                        if let Some(code) = depth.last_mut() {
                            *code = false;
                        }
                    }
                    Object::FieldEnd => {
                        let was_code = depth.pop() == Some(true);
                        if was_code && !depth.contains(&true) {
                            text.extend(self.figure_text(index).encode_utf16());
                        }
                    }
                    _ if depth.contains(&true) => {}
                    Object::Tab { .. } => text.push(chars::TAB),
                    Object::Break(_) => text.push(0x0A),
                    Object::Ruby(ruby) => {
                        text.extend(ruby.base.iter().flat_map(|(part, _)| part.encode_utf16()));
                    }
                    Object::Symbol { unit, .. } => text.push(*unit),
                    _ => {}
                },
                Content::Text if !depth.contains(&true) => {
                    for &unit in &self.text[start..start + run.length as usize] {
                        match unit {
                            0..0x20 => text.extend(chars::plain(unit).map(|plain| plain as u16)),
                            unit => text.push(unit),
                        }
                    }
                }
                _ => {}
            }
        }
        String::from_utf16_lossy(&text)
    }

    /// Joins neighbouring runs of the same formatting and drops empty ones.
    pub fn normalize(&mut self) {
        let mut runs: Vec<Run> = Vec::with_capacity(self.runs.len());
        for run in self.runs.drain(..) {
            match runs.last_mut() {
                _ if run.length == 0 => {}
                Some(last) if last.joins(&run.props, &run.content, &run.wrap) => {
                    last.length += run.length
                }
                _ => runs.push(run),
            }
        }
        self.runs = runs;
        debug_assert_eq!(
            self.runs
                .iter()
                .map(|run| run.length as usize)
                .sum::<usize>(),
            self.text.len()
        );
    }
}

impl Run {
    fn joins(&self, props: &Arc<RunProps>, content: &Content, wrap: &Option<Arc<Wrap>>) -> bool {
        let same_content = matches!(
            (&self.content, content),
            (Content::Text, Content::Text) | (Content::Code, Content::Code)
        );
        same_content
            && same_wrap(&self.wrap, wrap)
            && (Arc::ptr_eq(&self.props, props) || self.props == *props)
    }
}

/// Whether two things are in the same element.
pub fn same_wrap(one: &Option<Arc<Wrap>>, other: &Option<Arc<Wrap>>) -> bool {
    match (one, other) {
        (None, None) => true,
        (Some(one), Some(other)) => Arc::ptr_eq(one, other),
        _ => false,
    }
}

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub props: Arc<TableProps>,
    /// The widths of the columns in twips.
    pub grid: Vec<i32>,
    pub rows: Vec<Arc<Row>>,
    pub wrap: Option<Arc<Wrap>>,
}

#[derive(Clone, Debug, Default)]
pub struct Row {
    pub props: Arc<RowProps>,
    pub cells: Vec<Arc<Cell>>,
    pub wrap: Option<Arc<Wrap>>,
    pub id: Option<u32>,
}

/// A cell. It always ends with a paragraph.
#[derive(Clone, Debug, Default)]
pub struct Cell {
    pub props: Arc<CellProps>,
    pub blocks: Vec<Arc<Block>>,
    pub wrap: Option<Arc<Wrap>>,
}

impl Cell {
    pub fn empty(width: i32) -> Self {
        Self {
            props: Arc::new(CellProps {
                width: Some(Measure::Twips(width)),
                ..CellProps::default()
            }),
            blocks: vec![Arc::new(Block::Paragraph(Paragraph::default()))],
            wrap: None,
        }
    }
}

/// Where a cell is, and how many columns and rows of the grid it has with the cells it is merged
/// with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellSpan {
    pub column: usize,
    pub columns: usize,
    pub rows: usize,
    /// The cell is a part of the one above it or beside it.
    pub is_covered: bool,
}

impl Table {
    /// A table of empty cells with columns of these widths in twips.
    pub fn new(rows: usize, widths: &[i32]) -> Self {
        let row = || {
            let cells = widths
                .iter()
                .map(|width| Arc::new(Cell::empty(*width)))
                .collect();
            Arc::new(Row {
                cells,
                ..Row::default()
            })
        };
        Self {
            grid: widths.to_vec(),
            rows: (0..rows).map(|_| row()).collect(),
            ..Self::default()
        }
    }

    /// The column of the grid at which a cell starts.
    pub fn column_of(&self, row: usize, cell: usize) -> usize {
        let row = &self.rows[row];
        let before = usize::from(row.props.grid_before.unwrap_or(0));
        before
            + row.cells[..cell]
                .iter()
                .map(|cell| cell.props.span())
                .sum::<usize>()
    }

    /// The number of columns, which can be more than the grid lists.
    pub fn column_count(&self) -> usize {
        (0..self.rows.len())
            .map(|row| {
                let after = usize::from(self.rows[row].props.grid_after.unwrap_or(0));
                self.column_of(row, self.rows[row].cells.len()) + after
            })
            .max()
            .unwrap_or(0)
            .max(self.grid.len())
    }

    /// The places of the cells of each row. Cells that go on below are one with more rows.
    pub fn spans(&self) -> Vec<Vec<CellSpan>> {
        let columns = self.column_count().max(1);
        let mut places: Vec<Vec<CellSpan>> = Vec::with_capacity(self.rows.len());
        for row in &self.rows {
            let mut column = usize::from(row.props.grid_before.unwrap_or(0)).min(columns - 1);
            let mut line: Vec<CellSpan> = Vec::with_capacity(row.cells.len());
            for cell in &row.cells {
                let span = cell.props.span().max(1);
                let is_part =
                    cell.props.horizontal_merge == Some(CellMerge::Continue) && !line.is_empty();
                if is_part {
                    if let Some(last) = line.iter_mut().rev().find(|place| !place.is_covered) {
                        last.columns += span;
                    }
                }
                line.push(CellSpan {
                    column,
                    columns: span,
                    rows: 1,
                    is_covered: is_part,
                });
                column += span;
            }
            places.push(line);
        }
        // From the last row up: each part knows how many are below it.
        for index in (1..places.len()).rev() {
            let (above, below) = places.split_at_mut(index);
            let (above, below) = (&mut above[index - 1], &mut below[0]);
            for (cell, place) in below.iter_mut().enumerate() {
                let merge = self.rows[index].cells[cell].props.vertical_merge;
                if merge != Some(CellMerge::Continue) || place.is_covered {
                    continue;
                }
                let Ok(other) = above.binary_search_by_key(&place.column, |place| place.column)
                else {
                    continue;
                };
                let top = self.rows[index - 1].cells[other].props.vertical_merge;
                if top.is_some()
                    && above[other].columns == place.columns
                    && !above[other].is_covered
                {
                    above[other].rows += place.rows;
                    place.is_covered = true;
                }
            }
        }
        places
    }
}
