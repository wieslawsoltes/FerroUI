//! Reading of RTF.
//!
//! The reader goes through the file once. Groups are kept on a stack of their own, so files can
//! nest them as they like; what a group says about its text is a [`State`], and what its end does
//! is a [`Close`].

mod build;
mod chars;
mod header;
mod paragraph;
mod picture;
mod section;
mod table;

pub(crate) use picture::shape_name;
pub(super) use picture::shape_number;

use super::codepage::CodePage;
use super::math::{self, MathReader};
use super::tokens::{Token, Tokens};
use super::words;
use crate::content::*;
use crate::dates::DateTime;
use crate::docx::Interner;
use crate::props::*;
use crate::settings::ProtectionKind;
use crate::{chars as characters, Comment, Document, FieldCode, Note, Settings, Str};
use build::{Builder, Revisions, RowDef};
use chars::{Chars, WrapKey};
use ferroui_openxml::{Element, Error, Ns, Result};
use header::*;
use paragraph::{BorderPlace, OldNumber, Par};
use picture::{Loaded, PictureEntry, ShapeEntry};
use rustc_hash::{FxHashMap, FxHashSet};
use section::{Sections, Time};
use std::sync::Arc;

/// Groups deeper than this count as part of the last one that is not.
const MAX_GROUPS: usize = 2000;
/// Stories in stories: a note in a text box in a header.
const MAX_STORIES: usize = 12;

/// What the text of a group is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Destination {
    /// The text of a story.
    #[default]
    Text,
    /// The code of a field in it.
    Code,
    /// Nothing that is read.
    Skip,
    /// The first of two forms of the same text, of which the second is in Unicode.
    Older,
    /// Text that the end of the group does something with.
    Collected,
    Fonts,
    Font,
    Colors,
    Styles,
    Style,
    Lists,
    List,
    Level {
        in_override: bool,
    },
    Overrides,
    Override,
    OverrideLevel,
    Authors,
    Picture,
    /// Data in hexadecimal digits.
    Data,
    Shape,
    /// The number of a paragraph in the way of old files.
    Number,
    Math,
    Form,
}

/// Who gets the text of a group.
#[derive(Clone, Debug, PartialEq)]
enum Target {
    Info(&'static str),
    Author,
    LevelText,
    ListName,
    BookmarkStart,
    BookmarkEnd,
    MoveStart(bool),
    MoveEnd(bool),
    PropName,
    PropValue,
    Before,
    After,
    Generator,
    CommentInitials,
    CommentAuthor,
    CommentStart,
    CommentEnd,
    CommentNumber,
    CommentDate,
    CommentParent,
    Entry(&'static str),
    Form(&'static str),
}

/// What the end of a group does.
#[derive(Debug)]
enum Close {
    Nothing,
    Text(Target),
    Theme,
    ColorMapping,
    Styles,
    Style,
    List,
    Level { in_override: bool },
    Override,
    OverrideLevel,
    DefaultChars,
    DefaultParagraph,
    Number,
    OldChars,
    OldParagraph,
    Field,
    Code,
    Form,
    Note,
    Header { footer: bool, kind: PageKind },
    Separator { endnote: bool, name: &'static str },
    Annotation,
    Picture,
    Shape,
    ShapeText,
    Background,
    Time(&'static str),
    NestedRow(Arc<RowDef>),
    Math,
}

/// What is said about text at a place in the file.
#[derive(Clone, Debug)]
struct State {
    place: Destination,
    /// Where the second form of text goes.
    outer: Destination,
    chars: Arc<Chars>,
    paragraph: Arc<Par>,
    link: Option<Arc<Hyperlink>>,
    /// The characters that stand for a `\u` in programs without Unicode.
    fallback: u32,
}

struct Frame {
    state: State,
    close: Close,
}

/// A field whose end is not reached yet.
#[derive(Debug)]
struct OpenField {
    /// Where its code is: the number of the paragraph and the lengths of its parts.
    paragraph: u32,
    text: usize,
    runs: usize,
    points: usize,
    has_code: bool,
    has_result: bool,
    /// It has become a link and has no marks.
    is_link: bool,
    is_dirty: bool,
    is_locked: bool,
    /// The look of its marks.
    look: Option<Arc<RunProps>>,
}

/// A comment that is read.
#[derive(Debug, Default)]
struct CommentEntry {
    initials: String,
    author: String,
    number: Option<i64>,
    parent: Option<i64>,
    date: i32,
}

/// A form field that is read.
#[derive(Debug, Default)]
struct FormEntry {
    kind: i32,
    name: String,
    text: String,
    format: String,
    items: Vec<String>,
    result: Option<i32>,
    default: Option<i32>,
    size: Option<i32>,
    length: Option<i32>,
}

struct Reader {
    document: Document,
    state: State,
    frames: Vec<Frame>,
    /// The groups that are not on the stack any more.
    too_deep: usize,
    /// The next word starts a group that can be left out.
    is_optional: bool,
    /// Characters to leave out behind a `\u`.
    skip: u32,
    /// Bytes that are no characters yet, and characters that are not in the document yet.
    bytes: Vec<u8>,
    units: Vec<u16>,
    collected: Vec<Vec<u16>>,
    builders: Vec<Builder>,
    fields: Vec<OpenField>,

    encoding: CodePage,
    default_font: Option<i32>,
    default_fonts: [Option<i32>; 4],
    default_language: Option<i32>,
    has_widow_control: bool,
    /// The file carries a theme, so that its colours and fonts can be named.
    has_theme: bool,
    fonts: FxHashMap<i32, Font>,
    font: FontEntry,
    colors: Vec<Color>,
    color_entry: ColorEntry,
    styles: Vec<StyleEntry>,
    style: StyleEntry,
    style_row: Arc<RowDef>,
    style_ids: FxHashMap<(u8, i32), Str>,
    used_ids: FxHashSet<Str>,
    default_chars: Option<Arc<Chars>>,
    default_paragraph: Option<Arc<Par>>,
    authors: Vec<Str>,

    definitions: FxHashMap<i32, i32>,
    lists: FxHashMap<i32, ()>,
    list: ListEntry,
    level: LevelEntry,
    list_override: OverrideEntry,
    old_lists: OldLists,
    old_number: OldNumber,

    sections: Sections,
    page_start: Option<i32>,
    notes: [NoteProps; 2],
    time: Time,
    /// The name and the type of a property of the document.
    property: (String, i32),
    is_from_office: bool,

    border: BorderPlace,
    row: Arc<RowDef>,
    fit_texts: i64,
    runs: Interner<RunProps>,
    paragraphs: Interner<ParagraphProps>,
    last_run: Option<(Arc<Chars>, Arc<RunProps>)>,
    last_paragraph: Option<(Arc<Par>, Arc<ParagraphProps>)>,
    /// What the last text was in, with the element of its link.
    last_wrap: Option<(WrapKey, Option<Arc<Wrap>>, Arc<Wrap>)>,

    /// The mark of a note whose text comes.
    note_mark: Option<Arc<RunProps>>,
    picture: PictureEntry,
    data: (Option<u8>, Vec<u8>),
    /// The picture in the better of two forms was read.
    has_picture: bool,
    shapes: Vec<ShapeEntry>,
    in_background: bool,
    comment: CommentEntry,
    comment_ids: FxHashMap<i64, u32>,
    comment_count: u32,
    bookmarks: FxHashMap<Str, u32>,
    bookmark_columns: [Option<u16>; 2],
    moves: FxHashMap<Str, u32>,
    marks: u32,
    math: MathReader,
    form: FormEntry,
    /// Whether the word before was a break of a line that says more about it.
    has_break: bool,
    tab_leader: TabLeader,
    /// Whether the file names all properties that are on, also those that usually are.
    states_all: bool,
    /// The words about the document that are on, as bits in the order of [`OPTIONS`].
    ///
    /// [`OPTIONS`]: super::options::OPTIONS
    options: u64,
    protection: Option<(ProtectionKind, &'static str)>,
    /// The protection is known but not in force.
    is_unprotected: bool,
}

/// Reads a file. The second value says whether its last paragraph ends in it.
pub(super) fn read(data: &[u8]) -> Result<(Document, bool)> {
    let start = data
        .iter()
        .take(1024)
        .position(|byte| *byte == b'{')
        .filter(|start| data[*start..].starts_with(b"{\\rtf"));
    let Some(start) = start else {
        return Err(Error::Package("the file is not RTF".into()));
    };
    let data = &data[start..];
    let has_theme = contains(data, b"\\themedata");
    let mut reader = Reader::new(has_theme);
    for token in Tokens::new(data) {
        reader.token(token);
        // What comes behind the end of the file is none of it.
        if reader.frames.is_empty() {
            break;
        }
    }
    Ok(reader.finish())
}

fn contains(data: &[u8], part: &[u8]) -> bool {
    data.windows(part.len()).any(|window| window == part)
}

impl Reader {
    fn new(has_theme: bool) -> Self {
        let document = Document {
            section: Arc::new(SectionProps::default()),
            settings: Arc::new(Settings::default()),
            ..Document::default()
        };
        let mut reader = Self {
            document,
            state: State {
                place: Destination::Text,
                outer: Destination::Text,
                chars: Arc::default(),
                paragraph: Arc::default(),
                link: None,
                fallback: 1,
            },
            frames: Vec::new(),
            too_deep: 0,
            is_optional: false,
            skip: 0,
            bytes: Vec::new(),
            units: Vec::new(),
            collected: Vec::new(),
            builders: vec![Builder::new(StoryKind::Body)],
            fields: Vec::new(),
            encoding: CodePage::WESTERN,
            default_font: None,
            default_fonts: [None; 4],
            default_language: None,
            has_widow_control: false,
            has_theme,
            fonts: FxHashMap::default(),
            font: FontEntry::default(),
            colors: Vec::new(),
            color_entry: ColorEntry::default(),
            styles: Vec::new(),
            style: StyleEntry::default(),
            style_row: Arc::default(),
            style_ids: FxHashMap::default(),
            used_ids: FxHashSet::default(),
            default_chars: None,
            default_paragraph: None,
            authors: Vec::new(),
            definitions: FxHashMap::default(),
            lists: FxHashMap::default(),
            list: ListEntry::default(),
            level: LevelEntry::default(),
            list_override: OverrideEntry::default(),
            old_lists: OldLists::default(),
            old_number: OldNumber::default(),
            sections: Sections::default(),
            page_start: None,
            notes: [NoteProps::default(); 2],
            time: Time::default(),
            property: (String::new(), 30),
            is_from_office: false,
            border: BorderPlace::None,
            row: Arc::default(),
            fit_texts: 0,
            runs: Interner::default(),
            paragraphs: Interner::default(),
            last_run: None,
            last_paragraph: None,
            last_wrap: None,
            note_mark: None,
            picture: PictureEntry::default(),
            data: (None, Vec::new()),
            has_picture: false,
            shapes: Vec::new(),
            in_background: false,
            comment: CommentEntry::default(),
            comment_ids: FxHashMap::default(),
            comment_count: 0,
            bookmarks: FxHashMap::default(),
            bookmark_columns: [None; 2],
            moves: FxHashMap::default(),
            marks: 0,
            math: MathReader::default(),
            form: FormEntry::default(),
            has_break: false,
            states_all: false,
            options: 0,
            protection: None,
            is_unprotected: false,
            tab_leader: TabLeader::None,
        };
        reader.reset_formatting();
        reader
    }

    /// The formatting text starts with, once the fonts are known.
    fn reset_formatting(&mut self) {
        self.settle();
        self.state.chars = Arc::new(self.plain());
        self.state.paragraph = Arc::new(self.usual_paragraph());
        // The groups around the table of fonts end with it.
        for frame in &mut self.frames {
            frame.state.chars = self.state.chars.clone();
            frame.state.paragraph = self.state.paragraph.clone();
        }
    }

    fn settings(&mut self) -> &mut Settings {
        Arc::make_mut(&mut self.document.settings)
    }

    fn builder(&mut self) -> &mut Builder {
        if self.builders.is_empty() {
            self.builders.push(Builder::new(StoryKind::Body));
        }
        let last = self.builders.len() - 1;
        &mut self.builders[last]
    }

    fn token(&mut self, token: Token<'_>) {
        match token {
            Token::Open => self.open(),
            Token::Close => self.close(),
            Token::Word(word, value) => self.word(word, value),
            Token::Symbol(symbol) => self.symbol(symbol),
            Token::Byte(byte) => {
                self.is_optional = false;
                if self.skip > 0 {
                    self.skip -= 1;
                } else {
                    self.byte(byte);
                }
            }
            Token::Text(text) => {
                self.is_optional = false;
                let skipped = (self.skip as usize).min(text.len());
                self.skip -= skipped as u32;
                self.text(&text[skipped..]);
            }
            Token::Binary(data) => match self.state.place {
                Destination::Picture => self.picture.data.extend_from_slice(data),
                Destination::Data => self.data.1.extend_from_slice(data),
                _ => {}
            },
        }
    }

    fn byte(&mut self, byte: u8) {
        match self.state.place {
            Destination::Text
            | Destination::Code
            | Destination::Collected
            | Destination::Font
            | Destination::Math
            | Destination::Style => self.bytes.push(byte),
            Destination::Fonts => self.bytes.push(byte),
            _ => {}
        }
    }

    fn text(&mut self, text: &[u8]) {
        match self.state.place {
            Destination::Text | Destination::Code | Destination::Collected | Destination::Math => {
                self.bytes.extend_from_slice(text);
            }
            Destination::Style => self.bytes.extend_from_slice(text),
            Destination::Font | Destination::Fonts => {
                for part in text.split_inclusive(|byte| *byte == b';') {
                    let name = part.strip_suffix(b";");
                    self.bytes.extend_from_slice(name.unwrap_or(part));
                    if name.is_some() {
                        self.end_font();
                    }
                }
            }
            Destination::Colors => {
                for _ in text.iter().filter(|byte| **byte == b';') {
                    self.end_color();
                }
            }
            Destination::Picture => self.picture_text(text),
            Destination::Data => picture::add_hex(text, &mut self.data.0, &mut self.data.1),
            _ => {}
        }
    }

    /// How the bytes of text are to be read.
    fn text_encoding(&self) -> CodePage {
        match self.state.place {
            Destination::Font | Destination::Fonts => {
                match self.font.encoding.unwrap_or(self.encoding) {
                    // The name of a symbol font is no text in it.
                    CodePage::Symbol => self.encoding,
                    encoding => encoding,
                }
            }
            Destination::Text | Destination::Code | Destination::Collected | Destination::Math => {
                let font = self.current_font().and_then(|font| self.fonts.get(&font));
                match font.and_then(|font| font.encoding) {
                    // East Asian text is often in a font that says it is western.
                    Some(CodePage::WESTERN)
                        if self.is_east_asian() && matches!(self.encoding, CodePage::Double(_)) =>
                    {
                        self.encoding
                    }
                    Some(encoding) => encoding,
                    None => self.encoding,
                }
            }
            _ => self.encoding,
        }
    }

    fn decode(&mut self) {
        if self.bytes.is_empty() {
            return;
        }
        let encoding = self.text_encoding();
        encoding.decode(&self.bytes, &mut self.units);
        self.bytes.clear();
    }

    /// Puts the characters read so far where they belong.
    fn settle(&mut self) {
        self.decode();
        if self.units.is_empty() {
            return;
        }
        let mut units = std::mem::take(&mut self.units);
        match self.state.place {
            Destination::Text | Destination::Code => {
                let is_code = self.state.place == Destination::Code;
                units.retain(|unit| match *unit {
                    0..0x20 => {
                        matches!(
                            *unit,
                            characters::TAB
                                | characters::LINE_BREAK
                                | characters::PAGE_BREAK
                                | characters::COLUMN_BREAK
                                | characters::NO_BREAK_HYPHEN
                                | characters::SOFT_HYPHEN
                        )
                    }
                    characters::OBJECT | 0xFFFE | 0xFFFF => false,
                    _ => true,
                });
                if !units.is_empty() {
                    let (props, wrap) = self.run();
                    let content = if is_code {
                        Content::Code
                    } else {
                        Content::Text
                    };
                    let paragraph = &mut self.builder().paragraph;
                    paragraph.text.extend_from_slice(&units);
                    paragraph.push_run(units.len(), &props, content, wrap);
                }
            }
            Destination::Collected => {
                if let Some(text) = self.collected.last_mut() {
                    // Names and codes are short; what is longer is no such thing.
                    if text.len() < 1 << 20 {
                        text.extend_from_slice(&units);
                    }
                }
            }
            Destination::Style => self.style.name.extend_from_slice(&units),
            Destination::Font | Destination::Fonts => self.font.name.extend_from_slice(&units),
            Destination::Math => self.math.text(&String::from_utf16_lossy(&units)),
            _ => {}
        }
        units.clear();
        self.units = units;
    }

    /// Adds a character that is not in the code page.
    fn unit(&mut self, unit: u16) {
        match self.state.place {
            Destination::Text
            | Destination::Code
            | Destination::Collected
            | Destination::Font
            | Destination::Fonts
            | Destination::Math
            | Destination::Style => {
                self.decode();
                self.units.push(unit);
            }
            _ => {}
        }
    }

    fn add_object(&mut self, object: Object) {
        self.settle();
        if !matches!(self.state.place, Destination::Text | Destination::Code) {
            return;
        }
        let (props, wrap) = self.run();
        self.builder().paragraph.push_object(object, &props, wrap);
    }

    fn add_point(&mut self, kind: PointKind) {
        let paragraph = &mut self.builder().paragraph;
        let offset = paragraph.text.len() as u32;
        paragraph.points.push(Point { offset, kind });
    }

    fn open(&mut self) {
        self.settle();
        (self.skip, self.is_optional) = (0, false);
        if self.frames.len() >= MAX_GROUPS {
            self.too_deep += 1;
            return;
        }
        self.frames.push(Frame {
            state: self.state.clone(),
            close: Close::Nothing,
        });
        match self.state.place {
            Destination::Styles => {
                self.start_style();
                self.set(Destination::Style, Close::Style);
            }
            Destination::Fonts => {
                self.end_font();
                self.state.place = Destination::Font;
            }
            Destination::Authors => self.collect(Target::Author),
            _ => {}
        }
    }

    /// Says what the group is and what its end does.
    fn set(&mut self, place: Destination, close: Close) {
        self.state.place = place;
        if let Some(frame) = self.frames.last_mut() {
            frame.close = close;
        }
    }

    fn collect(&mut self, target: Target) {
        self.collected.push(Vec::new());
        self.set(Destination::Collected, Close::Text(target));
        // The text is none of the document, and its font is the one of the file.
        self.state.chars = Arc::default();
    }

    fn skip_group(&mut self) {
        self.state.place = Destination::Skip;
    }

    fn symbol(&mut self, symbol: u8) {
        if symbol == b'*' {
            self.is_optional = true;
            return;
        }
        self.is_optional = false;
        if self.skip > 0 {
            self.skip -= 1;
            return;
        }
        match symbol {
            b'\\' | b'{' | b'}' => self.text(&[symbol]),
            b'~' => self.unit(0xA0),
            b'_' => self.unit(characters::NO_BREAK_HYPHEN),
            b'-' => self.unit(characters::SOFT_HYPHEN),
            // The levels of an entry for an index.
            b':' => self.unit(u16::from(b':')),
            b'\n' | b'\r' => self.word("par", None),
            b'\t' => self.unit(characters::TAB),
            _ => {}
        }
    }

    fn word(&mut self, word: &str, value: Option<i32>) {
        let is_optional = std::mem::take(&mut self.is_optional);
        if word == "u" {
            let unit = value.unwrap_or(0) as u16;
            self.unit(unit);
            self.skip = self.state.fallback;
            return;
        }
        if self.skip > 0 {
            self.skip -= 1;
            if words::character(word).is_some() {
                return;
            }
            self.skip = 0;
        }
        match self.state.place {
            Destination::Skip => return,
            Destination::Older => {
                if word == "ud" {
                    self.state.place = self.state.outer;
                }
                return;
            }
            Destination::Fonts | Destination::Font => {
                if self.destination(word) {
                    return;
                }
                if is_optional {
                    return self.skip_group();
                }
                return self.font_word(word, value);
            }
            Destination::Colors => return self.color_word(word, value),
            Destination::Style => {
                if self.style_word(word, value) {
                    return;
                }
            }
            Destination::Lists
            | Destination::List
            | Destination::Overrides
            | Destination::Override
            | Destination::OverrideLevel => {
                if self.list_word(word, value) {
                    return;
                }
            }
            Destination::Level { .. } => {
                if self.level_word(word, value) {
                    return;
                }
            }
            Destination::Picture => {
                if self.picture_word(word, value) {
                    return;
                }
            }
            Destination::Shape => {
                if self.shape_word(word, value) {
                    return;
                }
            }
            Destination::Number => self.old_number_word(word, value),
            Destination::Form => {
                if self.form_word(word, value) {
                    return;
                }
            }
            Destination::Math => {
                if self.math_word(word, value) {
                    return;
                }
            }
            _ => {}
        }
        if self.destination(word) {
            return;
        }
        if is_optional {
            return self.skip_group();
        }
        if let Some(unit) = words::character(word) {
            // The line that is broken for the object at its side.
            if std::mem::take(&mut self.has_break) && word == "line" && self.units.is_empty() {
                return;
            }
            return match (unit, self.state.place) {
                (characters::LINE_BREAK, Destination::Code | Destination::Collected) => {
                    self.unit(u16::from(b' '));
                }
                _ => self.unit(unit),
            };
        }
        let _ = self.chars_word(word, value)
            || self.text_word(word, value)
            || self.paragraph_word(word, value)
            || self.table_word(word, value)
            || self.section_word(word, value)
            || self.time_word(word, value.unwrap_or(0));
    }

    /// The words that stand for something in the text.
    fn text_word(&mut self, word: &str, value: Option<i32>) -> bool {
        let number = value.unwrap_or(0);
        match word {
            "uc" => self.state.fallback = number.clamp(0, 100) as u32,
            "par" => self.end_paragraph(None),
            "sect" => self.end_section(),
            "cell" => {
                let depth = self.state.paragraph.depth().max(1);
                // The word is for the outer table; the inner ones have another.
                self.end_cell(if depth > 1 { 1 } else { depth });
            }
            "nestcell" => self.end_cell(self.state.paragraph.depth().max(2)),
            "row" => self.end_row(1),
            "nestrow" => self.end_row(self.state.paragraph.depth().max(2)),
            "lbr" => {
                let clear = match number {
                    1 => BreakClear::Left,
                    2 => BreakClear::Right,
                    3 => BreakClear::All,
                    _ => BreakClear::None,
                };
                self.add_object(Object::Break(clear));
                self.has_break = true;
            }
            "ptablnone" | "ptabldot" | "ptablminus" | "ptabluscore" | "ptablmdot" => {
                self.tab_leader = match word {
                    "ptabldot" => TabLeader::Dot,
                    "ptablminus" => TabLeader::Hyphen,
                    "ptabluscore" => TabLeader::Underscore,
                    "ptablmdot" => TabLeader::MiddleDot,
                    _ => TabLeader::None,
                };
            }
            "pindtabql" | "pindtabqc" | "pindtabqr" | "pmartabql" | "pmartabqc" | "pmartabqr" => {
                let base = if word.starts_with("pmar") {
                    TabBase::Margin
                } else {
                    TabBase::Indent
                };
                let alignment = match word.as_bytes().last() {
                    Some(b'l') => TabAlignment::Left,
                    Some(b'c') => TabAlignment::Center,
                    _ => TabAlignment::Right,
                };
                let leader = std::mem::replace(&mut self.tab_leader, TabLeader::None);
                self.add_object(Object::Tab {
                    alignment,
                    base,
                    leader,
                });
            }
            "chftn" => {
                self.settle();
                let kind = self.builder().kind;
                if matches!(kind, StoryKind::Footnote | StoryKind::Endnote) {
                    self.add_object(Object::NoteNumber {
                        endnote: kind == StoryKind::Endnote,
                    });
                } else if self.state.place == Destination::Text {
                    self.note_mark = Some(self.run().0);
                }
            }
            "ftnalt" => {
                let builder = self.builder();
                if builder.kind == StoryKind::Footnote {
                    builder.kind = StoryKind::Endnote;
                }
            }
            "chftnsep" => self.add_object(Object::Separator),
            "chftnsepc" => self.add_object(Object::ContinuationSeparator),
            "chatn" => {
                if self.builder().kind == StoryKind::Comment {
                    self.add_object(Object::CommentNumber);
                }
            }
            "chpgn" => self.small_field("PAGE"),
            "sectnum" => self.small_field("SECTION"),
            "chdate" | "chdpl" | "chdpa" => self.small_field("DATE"),
            "chtime" => self.small_field("TIME"),
            "fldlock" | "flddirty" => {
                if let Some(field) = self.fields.last_mut() {
                    if word == "fldlock" {
                        field.is_locked = true;
                    } else {
                        field.is_dirty = true;
                    }
                }
            }
            "fldedit" | "fldpriv" => {}
            "bkmkcolf" => self.bookmark_columns[0] = u16::try_from(number).ok(),
            "bkmkcoll" => self.bookmark_columns[1] = u16::try_from(number).ok(),
            "proptype" => self.property.1 = number,
            _ => return false,
        }
        true
    }

    /// A field that is a word of its own.
    fn small_field(&mut self, code: &str) {
        self.settle();
        if self.state.place != Destination::Text {
            return;
        }
        let (props, wrap) = self.run();
        let paragraph = &mut self.builder().paragraph;
        paragraph.push_object(
            Object::FieldBegin(FieldMark::default()),
            &props,
            wrap.clone(),
        );
        paragraph.push_units(&format!(" {code} "), &props, Content::Code, wrap.clone());
        paragraph.push_object(Object::FieldSeparator, &props, wrap.clone());
        paragraph.push_units("1", &props, Content::Text, wrap.clone());
        paragraph.push_object(Object::FieldEnd, &props, wrap);
    }

    /// Whether the text that comes is in a story.
    fn is_text(&self) -> bool {
        self.state.place == Destination::Text
    }

    fn end_mark(&mut self, section: Option<Arc<SectionProps>>) -> usize {
        self.settle();
        let (mark, _) = self.run();
        let props = self.current_paragraph();
        let changes = self.state.chars.revisions;
        let revisions: Revisions = self.revisions_of(&changes).map(Arc::new).collect();
        let depth = self.state.paragraph.depth();
        let paragraph = &mut self.builder().paragraph;
        paragraph.props = props;
        paragraph.mark = mark;
        paragraph.mark_revisions = revisions;
        paragraph.section = section;
        depth
    }

    fn end_paragraph(&mut self, section: Option<Arc<SectionProps>>) {
        self.settle();
        if !matches!(self.state.place, Destination::Text | Destination::Code) {
            return;
        }
        self.builder().is_started = false;
        let depth = if section.is_some() { 0 } else { usize::MAX };
        let depth = self.end_mark(section).min(depth);
        let row = self.row.clone();
        self.builder().end_paragraph(depth, &row);
    }

    fn end_cell(&mut self, depth: usize) {
        self.settle();
        if !self.is_text() {
            return;
        }
        self.end_mark(None);
        let row = self.row.clone();
        self.builder().end_cell(depth, &row);
    }

    fn end_row(&mut self, depth: usize) {
        self.settle();
        if !self.is_text() {
            return;
        }
        if !self.builder().paragraph.is_empty() {
            self.end_cell(depth);
        }
        let changes = self.state.chars.revisions;
        if changes[0].is_some() || changes[1].is_some() {
            let authors = [0, 1].map(|index| changes[index].map(|change| self.author(change)));
            let [inserted, deleted] = authors;
            let row = Arc::make_mut(&mut self.row);
            (row.row.inserted, row.row.deleted) = (inserted, deleted);
        } else if self.row.row.inserted.is_some() || self.row.row.deleted.is_some() {
            let row = Arc::make_mut(&mut self.row);
            (row.row.inserted, row.row.deleted) = (None, None);
        }
        let row = self.row.clone();
        self.builder().end_row(depth, &row);
    }

    fn end_section(&mut self) {
        self.settle();
        if !self.is_text() || self.builders.len() > 1 {
            return;
        }
        let props = Arc::new(self.sections.take());
        // LibreOffice ends the paragraph first, the word processor ends it with the section.
        let is_ended = self.is_from_office && !self.builder().has_text();
        if is_ended {
            if let Some(last) = self.builder().last_block() {
                if let Block::Paragraph(paragraph) = Arc::make_mut(last) {
                    if paragraph.section.is_none() {
                        paragraph.section = Some(props);
                        return;
                    }
                }
            }
        }
        self.end_paragraph(Some(props));
    }

    /// The words that say what a group is.
    fn destination(&mut self, word: &str) -> bool {
        let place = self.state.place;
        let in_text = matches!(place, Destination::Text | Destination::Code);
        match word {
            "rtf" => {}
            "fonttbl" => self.set(Destination::Fonts, Close::Nothing),
            "falt" | "fname" | "panose" | "fontemb" | "fontfile" => self.skip_group(),
            "colortbl" => self.set(Destination::Colors, Close::Nothing),
            "stylesheet" => self.set(Destination::Styles, Close::Styles),
            "listtable" => self.set(Destination::Lists, Close::Nothing),
            "list" if place == Destination::Lists => self.set(Destination::List, Close::List),
            "listlevel" => {
                let in_override =
                    matches!(place, Destination::OverrideLevel | Destination::Override);
                self.start_level(in_override);
                self.set(
                    Destination::Level { in_override },
                    Close::Level { in_override },
                );
            }
            "leveltext" => {
                self.settle();
                let chars = self.state.chars.clone();
                self.collect(Target::LevelText);
                self.state.chars = chars;
            }
            "listname" => self.collect(Target::ListName),
            "levelnumbers" | "liststylename" | "listpicture" => self.skip_group(),
            "listoverridetable" => self.set(Destination::Overrides, Close::Nothing),
            "listoverride" => self.set(Destination::Override, Close::Override),
            "lfolevel" => {
                self.start_override_level();
                self.set(Destination::OverrideLevel, Close::OverrideLevel);
            }
            "defchp" => {
                self.state.chars = Arc::new(self.plain());
                self.set(Destination::Styles, Close::DefaultChars);
            }
            "defpap" => {
                self.state.paragraph = Arc::new(self.usual_paragraph());
                self.set(Destination::Styles, Close::DefaultParagraph);
            }
            "revtbl" => self.set(Destination::Authors, Close::Nothing),
            "info" | "userprops" => self.set(Destination::Number, Close::Nothing),
            "title" | "subject" | "author" | "operator" | "keywords" | "category" | "doccomm"
            | "company" | "manager" | "hlinkbase" => {
                const NAMES: [&str; 10] = [
                    "title",
                    "subject",
                    "author",
                    "operator",
                    "keywords",
                    "category",
                    "doccomm",
                    "company",
                    "manager",
                    "hlinkbase",
                ];
                let name = NAMES.iter().find(|name| **name == word);
                self.collect(Target::Info(name.copied().unwrap_or_default()));
            }
            "propname" => self.collect(Target::PropName),
            "staticval" => self.collect(Target::PropValue),
            "linkval" | "comment" => self.skip_group(),
            "creatim" | "revtim" | "printim" | "buptim" => {
                self.time = Time::default();
                let name = match word {
                    "creatim" => "creatim",
                    "revtim" => "revtim",
                    _ => "printim",
                };
                self.set(Destination::Number, Close::Time(name));
            }
            "generator" => self.collect(Target::Generator),
            "themedata" | "colorschememapping" => {
                self.data = (None, Vec::new());
                let close = if word == "themedata" {
                    Close::Theme
                } else {
                    Close::ColorMapping
                };
                self.set(Destination::Data, close);
            }
            "upr" => {
                self.state.outer = place;
                self.state.place = Destination::Older;
            }
            "ud" => {}
            "pn" if in_text => {
                self.old_number = OldNumber {
                    start: 1,
                    ..OldNumber::default()
                };
                self.set(Destination::Number, Close::Number);
            }
            "pntxtb" => self.collect(Target::Before),
            "pntxta" => self.collect(Target::After),
            "pntext" | "listtext" | "pnseclvl" | "nonesttables" | "objclass" | "objdata"
            | "objname" | "objalias" | "objtime" | "objsect" | "datafield" | "ffdata"
            | "filetbl" | "rsidtbl" | "latentstyles" | "datastore" | "xmlnstbl" | "mmathPr"
            | "wgrffmtfilter" | "template" | "pgdsctbl" | "pgptbl" | "docvar" | "fontfamily"
            | "blipuid" | "mmathPict" | "private" | "passwordhash" | "protusertbl" | "xmlopen"
            | "xmlattrname" | "xmlattrvalue" | "tcn" | "atntime" | "atnicn" | "ebcstart"
            | "ebcend" | "shprslt" | "oldtprops" | "oldsprops" | "keycode" | "nextfile"
            | "htmltag" | "mhtmltag" | "factoidname" => self.skip_group(),
            "oldcprops" => {
                self.state.chars = Arc::new(self.plain());
                self.set(Destination::Number, Close::OldChars);
            }
            "oldpprops" => {
                self.state.paragraph = Arc::new(self.usual_paragraph());
                self.set(Destination::Number, Close::OldParagraph);
            }
            "nesttableprops" => {
                let row = self.row.clone();
                self.set(place, Close::NestedRow(row));
            }
            "field" => {
                self.settle();
                let builder = self.builder();
                let field = OpenField {
                    paragraph: builder.count,
                    text: builder.paragraph.text.len(),
                    runs: builder.paragraph.runs.len(),
                    points: builder.paragraph.points.len(),
                    has_code: false,
                    has_result: false,
                    is_link: false,
                    is_dirty: false,
                    is_locked: false,
                    look: None,
                };
                self.fields.push(field);
                self.set(place, Close::Field);
            }
            "fldinst" => {
                if !in_text {
                    self.skip_group();
                } else if !self.fields.last().is_some_and(|field| field.has_code) {
                    self.start_code();
                }
            }
            "fldrslt" => {
                if in_text {
                    self.start_result();
                }
            }
            "formfield" => {
                self.form = FormEntry::default();
                self.set(Destination::Form, Close::Form);
            }
            "ffname" | "ffdeftext" | "ffformat" | "ffl" | "ffhelptext" | "ffstattext"
            | "ffentrymcr" | "ffexitmcr" => {
                let name = match word {
                    "ffname" => "name",
                    "ffdeftext" => "text",
                    "ffformat" => "format",
                    "ffl" => "item",
                    _ => "",
                };
                self.collect(Target::Form(name));
            }
            "xe" | "tc" if in_text => {
                let name = if word == "xe" { "XE" } else { "TC" };
                self.collect(Target::Entry(name));
            }
            "bkmkstart" | "bkmkend" | "mvfmf" | "mvfml" | "mvtof" | "mvtol" => {
                if word == "bkmkstart" {
                    self.bookmark_columns = [None; 2];
                }
                self.collect(match word {
                    "bkmkstart" => Target::BookmarkStart,
                    "bkmkend" => Target::BookmarkEnd,
                    "mvfmf" => Target::MoveStart(true),
                    "mvfml" => Target::MoveEnd(true),
                    "mvtof" => Target::MoveStart(false),
                    _ => Target::MoveEnd(false),
                });
            }
            "atnid" => self.collect(Target::CommentInitials),
            "atnauthor" => self.collect(Target::CommentAuthor),
            "atrfstart" => self.collect(Target::CommentStart),
            "atrfend" => self.collect(Target::CommentEnd),
            "atnref" => self.collect(Target::CommentNumber),
            "atndate" => self.collect(Target::CommentDate),
            "atnparent" => self.collect(Target::CommentParent),
            "annotation" => self.start_story(StoryKind::Comment, Close::Annotation),
            "footnote" => self.start_story(StoryKind::Footnote, Close::Note),
            "header" | "headerr" | "headerl" | "headerf" | "footer" | "footerr" | "footerl"
            | "footerf" => {
                let footer = word.starts_with("footer");
                let kind = match word.as_bytes()[6..] {
                    [b'l'] => PageKind::Even,
                    [b'f'] => PageKind::First,
                    _ => PageKind::Default,
                };
                let story = if footer {
                    StoryKind::Footer
                } else {
                    StoryKind::Header
                };
                self.start_story(story, Close::Header { footer, kind });
            }
            "ftnsep" | "ftnsepc" | "ftncn" | "aftnsep" | "aftnsepc" | "aftncn" => {
                let endnote = word.starts_with('a');
                let name = match word.trim_start_matches('a') {
                    "ftnsep" => "separator",
                    "ftnsepc" => "continuationSeparator",
                    _ => "continuationNotice",
                };
                self.start_story(StoryKind::NoteSeparator, Close::Separator { endnote, name });
            }
            "shppict" => self.has_picture = false,
            "nonshppict" => {
                if std::mem::take(&mut self.has_picture) {
                    self.skip_group();
                }
            }
            "pict" => {
                self.picture = PictureEntry::default();
                self.set(Destination::Picture, Close::Picture);
            }
            "picprop" => self.set(Destination::Shape, Close::Nothing),
            "object" | "result" => {}
            "shp" | "do" if in_text || place == Destination::Shape => {
                self.shapes.push(ShapeEntry::default());
                self.set(Destination::Shape, Close::Shape);
            }
            "shpgrp" => {
                // The word stands in the place of the one for a single shape.
                if let Some(shape) = self.shapes.last_mut().filter(|shape| !shape.is_group) {
                    shape.is_group = true;
                } else {
                    let mut group = ShapeEntry::default();
                    group.is_group = true;
                    self.shapes.push(group);
                    self.set(Destination::Shape, Close::Shape);
                }
            }
            "shpinst" | "sp" => {}
            "sn" => self.collect(Target::Info("sn")),
            "sv" => self.collect(Target::Info("sv")),
            // The link of a shape is the value of a property, in parts.
            "hl" => {}
            "hlloc" => self.collect(Target::Info("hlloc")),
            "hlsrc" => self.collect(Target::Info("hlsrc")),
            "shptxt" | "dptxbxtext" => {
                if place == Destination::Shape {
                    self.start_story(StoryKind::TextBox, Close::ShapeText);
                } else {
                    self.skip_group();
                }
            }
            "background" => {
                self.in_background = true;
                self.set(Destination::Text, Close::Background);
            }
            "mmath" => {}
            "moMath" | "moMathPara" if in_text => self.start_math(word),
            _ => return false,
        }
        true
    }

    /// Starts a story of its own.
    fn start_story(&mut self, kind: StoryKind, close: Close) {
        self.settle();
        let is_open = match kind {
            StoryKind::NoteSeparator | StoryKind::Header | StoryKind::Footer => {
                self.builders.len() == 1
            }
            StoryKind::TextBox => self.builders.len() < MAX_STORIES,
            _ => self.builders.len() < MAX_STORIES && self.is_text(),
        };
        if !is_open {
            return self.skip_group();
        }
        self.builders.push(Builder::new(kind));
        self.set(Destination::Text, close);
        self.state.chars = Arc::new(self.plain());
        self.state.paragraph = Arc::new(self.usual_paragraph());
        self.state.link = None;
    }

    /// Ends the story of a group.
    fn end_story(&mut self) -> Option<Story> {
        if self.builders.len() < 2 {
            return None;
        }
        let builder = self.builder();
        // The last paragraph of notes ends with them, with text or without.
        let is_note = matches!(
            builder.kind,
            StoryKind::Footnote | StoryKind::Endnote | StoryKind::Comment
        );
        if builder.has_text() || is_note && builder.is_started {
            self.end_mark(None);
            // No word for the mark: it looks like the text in front of it.
            let paragraph = &mut self.builder().paragraph;
            if let Some(run) = paragraph.runs.last() {
                paragraph.mark = run.props.clone();
            }
        }
        let builder = self.builders.pop()?;
        Some(builder.finish(&self.row).0)
    }

    fn start_code(&mut self) {
        let is_known = match self.fields.last_mut() {
            Some(field) => {
                field.has_code = true;
                true
            }
            None => false,
        };
        if !is_known {
            return self.skip_group();
        }
        self.add_object(Object::FieldBegin(FieldMark::default()));
        self.set(Destination::Code, Close::Code);
    }

    fn start_result(&mut self) {
        let Some(field) = self.fields.last_mut() else {
            return;
        };
        if !field.has_code || field.has_result {
            return;
        }
        field.has_result = true;
        if let Some(link) = self.link_of_code() {
            self.state.link = Some(Arc::new(link));
            return;
        }
        self.look_of_code();
        let look = self.fields.last().and_then(|field| field.look.clone());
        self.add_mark(Object::FieldSeparator, look);
    }

    /// Gives the first mark of the field the look of its code: it is often in front of the group
    /// that states the look.
    fn look_of_code(&mut self) {
        let Some(field) = self.fields.last() else {
            return;
        };
        let (number, begin) = (field.paragraph, field.runs);
        let builder = self.builder();
        if builder.count != number {
            return;
        }
        let runs = &mut builder.paragraph.runs;
        let code = runs
            .get(begin + 1)
            .filter(|run| matches!(run.content, Content::Code));
        let Some(look) = code.map(|run| run.props.clone()) else {
            return;
        };
        if let Some(run) = runs.get_mut(begin) {
            run.props = look.clone();
        }
        if let Some(field) = self.fields.last_mut() {
            field.look = Some(look);
        }
    }

    /// Adds another mark of a field, which looks like the first.
    fn add_mark(&mut self, object: Object, look: Option<Arc<RunProps>>) {
        self.settle();
        if !matches!(self.state.place, Destination::Text | Destination::Code) {
            return;
        }
        let (props, wrap) = self.run();
        let props = look.unwrap_or(props);
        self.builder().paragraph.push_object(object, &props, wrap);
    }

    /// Takes the code of a link out of the text again.
    fn link_of_code(&mut self) -> Option<Hyperlink> {
        if self.state.link.is_some() || self.state.place != Destination::Text {
            return None;
        }
        let (number, start, runs, points) = {
            let field = self.fields.last()?;
            (field.paragraph, field.text, field.runs, field.points)
        };
        let builder = self.builder();
        if builder.count != number || builder.paragraph.points.len() != points {
            return None;
        }
        let paragraph = &mut builder.paragraph;
        // The mark of the field is in a run of its own.
        let codes = paragraph.runs.get(runs + 1..)?;
        if !codes.iter().all(|run| matches!(run.content, Content::Code)) {
            return None;
        }
        let code = String::from_utf16_lossy(paragraph.text.get(start + 1..)?);
        let code = FieldCode::parse(&code);
        if code.name != "HYPERLINK" {
            return None;
        }
        let mut link = Hyperlink::of_code(&code)?;
        if link.target.is_none() && link.anchor.is_none() {
            return None;
        }
        link.history = Some(true);
        paragraph.text.truncate(start);
        paragraph.runs.truncate(runs);
        if let Some(field) = self.fields.last_mut() {
            field.is_link = true;
        }
        Some(link)
    }

    fn end_field(&mut self) {
        if self.fields.last().is_some_and(|field| !field.has_result) {
            self.look_of_code();
        }
        let Some(field) = self.fields.pop() else {
            return;
        };
        if !field.has_code || field.is_link {
            return;
        }
        if !field.has_result && self.symbol_of_code(&field) || self.ruby_of_code(&field) {
            return;
        }
        if field.is_dirty || field.is_locked {
            let builder = self.builder();
            if builder.count == field.paragraph {
                let run = builder.paragraph.runs.get_mut(field.runs);
                if let Some(Content::Object(object)) = run.map(|run| &mut run.content) {
                    if let Object::FieldBegin(mark) = Arc::make_mut(object) {
                        (mark.dirty, mark.locked) = (field.is_dirty, field.is_locked);
                    }
                }
            }
        }
        self.add_mark(Object::FieldEnd, field.look);
    }

    /// Makes a field that only names a character that character.
    fn symbol_of_code(&mut self, field: &OpenField) -> bool {
        let builder = self.builder();
        if builder.count != field.paragraph {
            return false;
        }
        let paragraph = &mut builder.paragraph;
        let Some(code) = paragraph.text.get(field.text + 1..) else {
            return false;
        };
        let code = FieldCode::parse(&String::from_utf16_lossy(code));
        let number = code.argument(0).and_then(|number| {
            match number.strip_prefix("0x").or(number.strip_prefix("0X")) {
                Some(digits) => u16::from_str_radix(digits, 16).ok(),
                None => number.parse().ok(),
            }
        });
        let (Some(number), "SYMBOL") = (number, &*code.name) else {
            return false;
        };
        let props = paragraph
            .runs
            .get(field.runs)
            .map(|run| run.props.clone())
            .unwrap_or_default();
        paragraph.text.truncate(field.text);
        paragraph.runs.truncate(field.runs);
        let mut props = RunProps::clone(&props);
        if let Some(size) = code.switch("s").and_then(|size| size.parse::<i32>().ok()) {
            props.set_size((size * 2).clamp(2, 3276));
        }
        let props = Arc::new(props);
        match code.switch("f") {
            Some(font) => {
                let unit = if number < 0x100 {
                    0xF000 + number
                } else {
                    number
                };
                let object = Object::Symbol {
                    font: font.into(),
                    unit,
                };
                paragraph.push_object(object, &props, None);
            }
            None => {
                let text = String::from_utf16_lossy(&[number]);
                paragraph.push_text(&text, &props);
            }
        }
        true
    }

    /// Makes the field that stands for small text over other text that text.
    fn ruby_of_code(&mut self, field: &OpenField) -> bool {
        let builder = self.builder();
        if builder.count != field.paragraph {
            return false;
        }
        let paragraph = &mut builder.paragraph;
        // The result of such a field is never written; its mark can be there.
        let end = paragraph.text.len();
        let end = if paragraph.text.last() == Some(&characters::OBJECT) {
            end - 1
        } else {
            end
        };
        let Some(code) = paragraph.text.get(field.text + 1..end) else {
            return false;
        };
        if code.len() > 2000 || code.contains(&characters::OBJECT) {
            return false;
        }
        let Some(parts) = ruby_of(&String::from_utf16_lossy(code)) else {
            return false;
        };
        let own = paragraph.runs.get(field.runs + 1);
        let props = own.map(|run| run.props.clone()).unwrap_or_default();
        paragraph.text.truncate(field.text);
        paragraph.runs.truncate(field.runs);
        let mut small = RunProps::clone(&props);
        small.set_size(parts.size);
        if let Some(font) = parts.font {
            small.font_east_asia = Some(FontRef::Name(font));
        }
        let look = crate::exchange::RubyLook {
            alignment: parts.alignment,
            size: parts.size,
            raise: parts.raise,
            base_size: props.size.unwrap_or(20),
        };
        let base = vec![(parts.base, props.clone())];
        let small = vec![(parts.small, Arc::new(small))];
        let ruby = crate::exchange::ruby(&self.document, base, small, &look);
        let wrap = self.wrap();
        self.builder()
            .paragraph
            .push_object(Object::Ruby(ruby), &props, wrap);
        true
    }

    fn start_math(&mut self, word: &str) {
        self.settle();
        let Some(name) = math::element_of(word) else {
            return;
        };
        self.math.start(name);
        self.set(Destination::Math, Close::Math);
        self.state.chars = Arc::default();
    }

    fn math_word(&mut self, word: &str, value: Option<i32>) -> bool {
        self.settle();
        if self.math.word(word, value) {
            return true;
        }
        let is_new = matches!(
            self.frames.last(),
            Some(Frame {
                close: Close::Nothing,
                ..
            })
        );
        match math::element_of(word).filter(|_| is_new) {
            Some(_) if self.math.depth() >= math::MAX_DEPTH => self.skip_group(),
            Some(name) => {
                self.math.start(name);
                self.set(Destination::Math, Close::Math);
            }
            None => return false,
        }
        true
    }

    fn form_word(&mut self, word: &str, value: Option<i32>) -> bool {
        match word {
            "fftype" => self.form.kind = value.unwrap_or(0),
            "ffres" => self.form.result = value.filter(|number| *number != 25),
            "ffdefres" => self.form.default = value,
            "ffhps" => self.form.size = value,
            "ffmaxlen" => self.form.length = value.filter(|number| *number > 0),
            _ => return word.starts_with("ff") && !self.destination(word),
        }
        true
    }

    fn end_form(&mut self) {
        let form = std::mem::take(&mut self.form);
        let w = |local: &str| Element::new(Ns::W, local);
        let value = |local: &str, value: &str| w(local).with_attr_ns(Ns::W, "val", value);
        let number = |local: &str, number: i32| value(local, &number.to_string());
        let mut data = w("ffData")
            .with_child(value("name", &form.name))
            .with_child(w("enabled"))
            .with_child(value("calcOnExit", "0"));
        match form.kind {
            1 => {
                let mut check = w("checkBox");
                check.push(match form.size {
                    Some(size) if size != 20 => number("size", size),
                    _ => w("sizeAuto"),
                });
                check.push(number("default", form.default.unwrap_or(0)));
                if let Some(result) = form.result {
                    check.push(number("checked", result));
                }
                data.push(check);
            }
            2 => {
                let mut list = w("ddList");
                if let Some(result) = form.result.or(form.default) {
                    list.push(number("result", result));
                }
                for item in &form.items {
                    list.push(value("listEntry", item));
                }
                data.push(list);
            }
            _ => {
                let mut input = w("textInput");
                if !form.text.is_empty() {
                    input.push(value("default", &form.text));
                }
                if let Some(length) = form.length {
                    input.push(number("maxLength", length));
                }
                if !form.format.is_empty() {
                    input.push(value("format", &form.format));
                }
                data.push(input);
            }
        }
        let Some((number, run)) = self.fields.last().map(|own| (own.paragraph, own.runs)) else {
            return;
        };
        let builder = self.builder();
        if builder.count != number {
            return;
        }
        let run = builder.paragraph.runs.get_mut(run);
        if let Some(Content::Object(object)) = run.map(|run| &mut run.content) {
            if let Object::FieldBegin(mark) = Arc::make_mut(object) {
                mark.data = vec![Arc::new(data)];
            }
        }
    }

    fn close(&mut self) {
        self.settle();
        (self.skip, self.is_optional) = (0, false);
        if self.too_deep > 0 {
            self.too_deep -= 1;
            return;
        }
        let Some(frame) = self.frames.pop() else {
            return;
        };
        self.end_group(frame);
    }

    fn end_group(&mut self, frame: Frame) {
        let Frame { state, close } = frame;
        if let Destination::Font = self.state.place {
            self.end_font();
        }
        // These need what the group said last.
        match close {
            Close::Style => self.end_style(),
            Close::Level { in_override } => self.end_level(in_override),
            Close::DefaultChars => self.default_chars = Some(self.state.chars.clone()),
            Close::DefaultParagraph => {
                self.default_paragraph = Some(self.state.paragraph.clone());
            }
            _ => {}
        }
        let story = matches!(
            close,
            Close::Note
                | Close::Header { .. }
                | Close::Separator { .. }
                | Close::Annotation
                | Close::ShapeText
        )
        .then(|| self.end_story())
        .flatten();
        let inner = std::mem::replace(&mut self.state, state);
        match close {
            Close::Nothing
            | Close::Style
            | Close::Level { .. }
            | Close::DefaultChars
            | Close::DefaultParagraph
            | Close::Styles
            | Close::Code => {}
            Close::Text(target) => {
                let text = self.collected.pop().unwrap_or_default();
                self.collected_text(target, text);
            }
            Close::Theme => self.end_theme(),
            Close::ColorMapping => self.end_color_mapping(),
            Close::List => self.end_list(),
            Close::Override => self.end_override(),
            Close::OverrideLevel => self.end_override_level(),
            Close::Number => {
                let number = std::mem::take(&mut self.old_number);
                self.set_number(number);
            }
            Close::OldChars => self.set_old_chars(&inner),
            Close::OldParagraph => self.set_old_paragraph(&inner),
            Close::Field => self.end_field(),
            Close::Form => self.end_form(),
            Close::Note => self.end_note(story),
            Close::Header { footer, kind } => {
                if let Some(story) = story {
                    let story = self.document.add_story(story);
                    self.add_header(footer, kind, story);
                }
            }
            Close::Separator { endnote, name } => {
                if let Some(story) = story {
                    self.add_separator(endnote, name, story);
                }
            }
            Close::Annotation => self.end_comment(story),
            Close::Picture => {
                let picture = std::mem::take(&mut self.picture);
                self.end_picture(picture);
            }
            Close::Shape => self.end_shape(),
            Close::ShapeText => {
                if let Some(story) = story {
                    let story = self.document.add_story(story);
                    if let Some(shape) = self.shapes.last_mut() {
                        shape.story = Some(story);
                    }
                }
            }
            Close::Background => self.in_background = false,
            Close::Time(name) => self.set_time(name),
            Close::NestedRow(row) => self.row = row,
            Close::Math => {
                if let Some(element) = self.math.end() {
                    let element = Arc::new(element);
                    self.add_object(Object::Equation(Equation { element }));
                }
            }
        }
    }

    fn end_picture(&mut self, entry: PictureEntry) {
        let loaded: Option<Loaded> = self.load_picture(entry);
        self.has_picture = loaded.is_some();
        let Some(picture) = loaded else { return };
        match self.state.place {
            Destination::Text => self.add_picture(&picture),
            // The value of a property of a shape.
            _ => {
                if let Some(shape) = self.shapes.last_mut() {
                    shape.picture = Some(picture);
                }
            }
        }
    }

    fn collected_text(&mut self, target: Target, units: Vec<u16>) {
        if target == Target::LevelText {
            self.level.text = units;
            return;
        }
        let text = String::from_utf16_lossy(&units);
        let name = || text.trim().trim_end_matches(';').trim();
        match target {
            Target::Info("sn") => {
                if let Some(shape) = self.shapes.last_mut() {
                    shape.name = text.trim().to_owned();
                }
                self.property.0 = text.trim().to_owned();
            }
            Target::Info("sv") => self.end_shape_prop(text),
            Target::Info(part @ ("hlloc" | "hlsrc")) => {
                let name = std::mem::replace(&mut self.property.0, part.to_owned());
                self.end_shape_prop(text);
                self.property.0 = name;
            }
            Target::Info(name) => self.set_info(name, text),
            Target::PropName => self.set_info("propname", text),
            Target::PropValue => self.set_info("staticval", text),
            Target::Author => {
                if self.authors.len() < 100_000 {
                    self.authors.push(name().into());
                }
            }
            Target::LevelText => {}
            Target::ListName => {
                let name = name();
                self.list.name = (!name.is_empty()).then(|| name.into());
            }
            Target::BookmarkStart => {
                let name: Str = text.trim().into();
                self.marks += 1;
                let id = self.marks;
                self.bookmarks.insert(name.clone(), id);
                let [first, last] = std::mem::take(&mut self.bookmark_columns);
                let columns = first.map(|first| (first, last.unwrap_or(first)));
                self.add_point(PointKind::BookmarkStart { id, name, columns });
            }
            Target::BookmarkEnd => {
                if let Some(id) = self.bookmarks.remove(text.trim()) {
                    self.add_point(PointKind::BookmarkEnd { id });
                }
            }
            Target::MoveStart(from) => {
                let name: Str = text.trim().into();
                self.marks += 1;
                let id = self.marks;
                self.moves.insert(name.clone(), id);
                self.add_point(PointKind::MoveStart {
                    from,
                    id,
                    name,
                    author: Author::default(),
                });
            }
            Target::MoveEnd(from) => {
                if let Some(id) = self.moves.remove(text.trim()) {
                    self.add_point(PointKind::MoveEnd { from, id });
                }
            }
            Target::Before => self.old_number.before = text.as_str().into(),
            Target::After => self.old_number.after = text.as_str().into(),
            Target::Generator => {
                self.is_from_office = ["LibreOffice", "OpenOffice", "NeoOffice"]
                    .iter()
                    .any(|name| text.contains(name));
            }
            Target::CommentInitials => self.comment.initials = text,
            Target::CommentAuthor => self.comment.author = text,
            Target::CommentNumber => self.comment.number = text.trim().parse().ok(),
            Target::CommentDate => {
                // The number can be written without its sign.
                let date = text.trim().parse::<i64>().unwrap_or(0);
                self.comment.date = date as i32;
            }
            Target::CommentParent => self.comment.parent = text.trim().parse().ok(),
            Target::CommentStart | Target::CommentEnd => {
                let Ok(number) = text.trim().parse::<i64>() else {
                    return;
                };
                let id = self.comment_id(number);
                self.add_point(if target == Target::CommentStart {
                    PointKind::CommentStart { id }
                } else {
                    PointKind::CommentEnd { id }
                });
            }
            Target::Entry(name) => {
                let text = text.replace('\\', "\\\\").replace('"', "\\\"");
                let (props, wrap) = self.run();
                let paragraph = &mut self.builder().paragraph;
                let begin = Object::FieldBegin(FieldMark::default());
                paragraph.push_object(begin, &props, wrap.clone());
                let code = format!(" {name} \"{}\" ", text.trim());
                paragraph.push_units(&code, &props, Content::Code, wrap.clone());
                paragraph.push_object(Object::FieldEnd, &props, wrap);
            }
            Target::Form(name) => match name {
                "name" => self.form.name = text,
                "text" => self.form.text = text,
                "format" => self.form.format = text,
                "item" if self.form.items.len() < 1000 => self.form.items.push(text),
                _ => {}
            },
        }
    }

    /// A property of a shape or of a picture.
    fn end_shape_prop(&mut self, text: String) {
        let name = std::mem::take(&mut self.property.0);
        let in_picture = self.frames.iter().rev().take(4).any(|frame| {
            matches!(frame.close, Close::Picture) || frame.state.place == Destination::Picture
        });
        let props = if in_picture {
            &mut self.picture.props
        } else {
            match self.shapes.last_mut() {
                Some(shape) => &mut shape.props,
                None => return,
            }
        };
        if props.len() < 2000 {
            props.push((name, text));
        }
    }

    fn comment_id(&mut self, number: i64) -> u32 {
        if let Some(id) = self.comment_ids.get(&number) {
            return *id;
        }
        let id = self.comment_count;
        self.comment_count += 1;
        self.comment_ids.insert(number, id);
        id
    }

    fn end_comment(&mut self, story: Option<Story>) {
        let entry = std::mem::take(&mut self.comment);
        let Some(story) = story else { return };
        let id = match entry.number {
            Some(number) => self.comment_id(number),
            None => {
                self.comment_count += 1;
                self.comment_count - 1
            }
        };
        let comments = &self.document.comments;
        let parent = entry.parent.and_then(|parent| {
            if parent < 0 {
                // How many comments it is before this one.
                let index = comments.len().checked_sub(parent.unsigned_abs() as usize)?;
                return comments.get(index).map(|parent| parent.id);
            }
            self.comment_ids.get(&parent).copied()
        });
        let parent =
            parent.filter(|parent| *parent != id && self.document.comment(*parent).is_some());
        let story = self.document.add_story(story);
        let comment = Comment {
            id,
            author: Author {
                name: entry.author.trim().into(),
                date: packed_date(entry.date),
            },
            initials: Some(entry.initials.trim())
                .filter(|initials| !initials.is_empty())
                .map(Str::from),
            story,
            parent,
            done: false,
            durable_id: None,
        };
        Arc::make_mut(&mut self.document.comments).push(comment);
        self.add_object(Object::Comment { id });
    }

    fn end_note(&mut self, story: Option<Story>) {
        let mark = self.note_mark.take();
        let Some(story) = story else { return };
        let endnote = story.kind == StoryKind::Endnote;
        let story = self.document.add_story(story);
        let notes = if endnote {
            &mut self.document.endnotes
        } else {
            &mut self.document.footnotes
        };
        let notes = Arc::make_mut(notes);
        let id = notes.iter().filter(|note| note.separator.is_none()).count() as i32 + 1;
        notes.push(Note {
            id,
            separator: None,
            story,
        });
        self.settle();
        let (own, wrap) = self.run();
        let custom_mark = mark.is_none();
        let object = Object::Note {
            endnote,
            story,
            custom_mark,
        };
        let paragraph = &mut self.builder().paragraph;
        let last = paragraph
            .runs
            .last()
            .filter(|run| custom_mark && matches!(run.content, Content::Text));
        let Some((length, props)) = last.map(|run| (run.length, run.props.clone())) else {
            let object = Object::Note {
                endnote,
                story,
                custom_mark: false,
            };
            paragraph.push_object(object, &mark.unwrap_or(own), wrap);
            return;
        };
        // The text before the note is its mark: all of it where it is raised, else a character.
        let is_raised = props.vertical == Some(VerticalPosition::Superscript)
            || props.position.is_some_and(|position| position > 0)
            || props.style.is_some();
        let length = if is_raised { length.min(20) } else { 1 } as usize;
        let at = paragraph.text.len() - length;
        paragraph.text.insert(at, object.unit());
        if let Some(run) = paragraph.runs.pop() {
            let before = run.length - length as u32;
            if before > 0 {
                paragraph.runs.push(Run {
                    length: before,
                    ..run.clone()
                });
            }
            paragraph.runs.push(Run {
                length: 1,
                content: Content::Object(Arc::new(object)),
                ..run.clone()
            });
            paragraph.runs.push(Run {
                length: length as u32,
                ..run
            });
        }
    }

    fn add_separator(&mut self, endnote: bool, name: &str, story: Story) {
        let notes = if endnote {
            &self.document.endnotes
        } else {
            &self.document.footnotes
        };
        let count = notes.iter().filter(|note| note.separator.is_some()).count();
        if notes
            .iter()
            .any(|note| note.separator.as_deref() == Some(name))
        {
            return;
        }
        let story = self.document.add_story(story);
        let notes = if endnote {
            &mut self.document.endnotes
        } else {
            &mut self.document.footnotes
        };
        Arc::make_mut(notes).insert(
            count,
            Note {
                id: count as i32 - 1,
                separator: Some(name.into()),
                story,
            },
        );
    }

    fn end_theme(&mut self) {
        let (_, data) = std::mem::take(&mut self.data);
        let Ok(package) = ferroui_openxml::Package::open(data) else {
            return;
        };
        let theme = package
            .parts()
            .iter()
            .find(|part| part.uri().starts_with("/theme/theme/theme"))
            .filter(|part| !part.uri().contains("Manager"))
            .or_else(|| {
                let is_theme = |uri: &str| uri.ends_with(".xml") && uri.contains("/theme1");
                package.parts().iter().find(|part| is_theme(part.uri()))
            });
        if let Some(element) = theme.and_then(|part| part.element().ok()) {
            self.document.theme = Arc::new(crate::Theme::read(element));
        }
    }

    fn end_color_mapping(&mut self) {
        let (_, data) = std::mem::take(&mut self.data);
        let Ok(element) = Element::parse_bytes(&data) else {
            return;
        };
        let names = [("bg1", "bg1"), ("tx1", "t1"), ("bg2", "bg2"), ("tx2", "t2")];
        let long = |name: &str| {
            Some(match name {
                "lt1" => "light1",
                "dk1" => "dark1",
                "lt2" => "light2",
                "dk2" => "dark2",
                _ => return None,
            })
        };
        let usual = ["light1", "dark1", "light2", "dark2"];
        let found: Vec<_> = names
            .iter()
            .filter_map(|(name, own)| Some((*own, long(element.attr(name)?)?)))
            .collect();
        if found.len() < 4 || found.iter().map(|(_, color)| *color).eq(usual) {
            return;
        }
        let mut mapping = Element::new(Ns::W, "clrSchemeMapping");
        for (name, color) in found {
            mapping.set_attr(Ns::W, name, color);
        }
        for (name, color) in [
            "accent1", "accent2", "accent3", "accent4", "accent5", "accent6",
        ]
        .iter()
        .map(|name| (*name, *name))
        .chain([
            ("hyperlink", "hyperlink"),
            ("followedHyperlink", "followedHyperlink"),
        ]) {
            mapping.set_attr(Ns::W, name, color);
        }
        self.settings().set("clrSchemeMapping", Some(mapping));
    }

    fn finish(mut self) -> (Document, bool) {
        self.settle();
        self.too_deep = 0;
        while let Some(frame) = self.frames.pop() {
            self.settle();
            // The last group is the file, whose end has to leave what it said.
            if self.frames.is_empty() {
                break;
            }
            self.end_group(frame);
        }
        if self.builder().has_text() {
            self.state.place = Destination::Text;
            self.end_mark(None);
        }
        let row = self.row.clone();
        let builder = self.builders.swap_remove(0);
        let is_empty = builder.is_empty();
        let (mut body, mut is_whole) = builder.finish(&row);
        if is_empty {
            is_whole = false;
            if let Some(Block::Paragraph(last)) = body.blocks.last_mut().map(Arc::make_mut) {
                last.mark = self.run().0;
                last.props = self.current_paragraph();
            }
        }
        self.document.stories[0] = Arc::new(body);
        self.document.section = Arc::new(self.sections.take());
        self.finish_settings();
        self.finish_styles();
        let mut document = self.document;
        crate::exchange::leave_out_styles(&mut document, true);
        crate::exchange::need_separators(&mut document);
        (document, is_whole)
    }
}

/// The highlight of a number, or the ground where the colour is none of those.
fn highlight(number: i32, color: Option<Color>) -> (Option<Highlight>, Option<Color>) {
    if number == 0 {
        return (Some(Highlight::None), None);
    }
    let rgb = match color {
        Some(Color::Rgb(rgb)) => rgb,
        Some(color @ Color::Theme { .. }) => return (None, Some(color)),
        _ => {
            let own = usize::try_from(number)
                .ok()
                .and_then(|number| Highlight::ALL.get(number));
            return (own.copied(), None);
        }
    };
    let known = Highlight::ALL
        .iter()
        .find(|highlight| highlight.rgb() == Some(rgb));
    match known {
        Some(highlight) => (Some(*highlight), None),
        None => (None, Some(Color::Rgb(rgb))),
    }
}

/// What the code of a field for small text over other text says.
struct RubyParts {
    base: Arc<str>,
    small: Arc<str>,
    font: Option<Str>,
    alignment: &'static str,
    size: i32,
    raise: i32,
}

/// Reads codes like `EQ \* jc2 \* "Font:Mincho" \* hps10 \o\ad(\s\up 9(small),base)`.
fn ruby_of(code: &str) -> Option<RubyParts> {
    let code = code.trim();
    let rest = code.strip_prefix("EQ").or(code.strip_prefix("eq"))?;
    let (options, rest) = rest.split_once("\\o")?;
    let number = |name: &str| {
        let start = options.find(name)? + name.len();
        let digits = options[start..]
            .bytes()
            .take_while(u8::is_ascii_digit)
            .count();
        options[start..start + digits].parse::<i32>().ok()
    };
    let size = number("hps")?;
    let alignments = [
        "center",
        "distributeLetter",
        "distributeSpace",
        "left",
        "right",
        "rightVertical",
    ];
    let alignment = number("jc").and_then(|index| alignments.get(usize::try_from(index).ok()?));
    let font = options.split_once("Font:").map(|(_, rest)| {
        let end = rest.find(['"', '\\']).unwrap_or(rest.len());
        rest[..end].trim()
    });
    let rest = &rest[rest.find("\\up")? + 3..];
    let (raise, rest) = rest.split_once('(')?;
    // The parts end at the brackets and the separator that belong to them.
    let (small, rest) = rest.split_once(')')?;
    let base = rest.trim_start().strip_prefix([',', ';'])?;
    let base = base.trim_end().strip_suffix(')')?;
    Some(RubyParts {
        base: base.into(),
        small: small.into(),
        font: font.filter(|font| !font.is_empty()).map(Str::from),
        alignment: alignment.copied().unwrap_or("distributeSpace"),
        size: size.clamp(2, 3276),
        raise: raise.trim().parse::<i32>().unwrap_or(9).clamp(0, 1000) * 2,
    })
}

/// A date packed into the bits of a number, as documents write it.
fn packed_date(number: i32) -> Option<Str> {
    let number = number as u32;
    let part = |shift: u32, bits: u32| (number >> shift & ((1 << bits) - 1)) as u8;
    let (month, day) = (part(16, 4), part(11, 5));
    if !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let date = DateTime {
        year: 1900 + (number >> 20 & 0x1FF) as i32,
        month,
        day,
        hour: part(6, 5).min(23),
        minute: part(0, 6).min(59),
        second: 0,
    };
    Some(format!("{}Z", section::date_text(date)).into())
}

/// The number of a date in the same form.
pub(super) fn pack_date(text: &str) -> Option<i32> {
    let date = DateTime::parse(text)?;
    let year = u32::try_from(date.year - 1900)
        .ok()
        .filter(|year| *year < 512)?;
    let weekday = u32::from(date.weekday());
    let number = u32::from(date.minute)
        | u32::from(date.hour) << 6
        | u32::from(date.day) << 11
        | u32::from(date.month) << 16
        | year << 20
        | weekday << 29;
    Some(number as i32)
}
