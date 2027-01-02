//! Writes documents as pages.
//!
//! Every element has its looks itself, so that programs that drop style sheets show the text as
//! it was. The style sheet in front only tells word processors the names of the styles and how
//! the lists are numbered. What only these know has names that begin with `mso`, as Word writes
//! it.

mod css;
mod list;
mod paragraph;
mod picture;
mod sheet;
mod table;
mod text;

use crate::content::*;
use crate::props::*;
use crate::resolve::{CellFormat, ListCounters, ParagraphFormat, Resolver};
use crate::{Document, Str};
use css::Css;
use list::{OpenList, WordLists};
use rustc_hash::{FxHashMap, FxHashSet};
use std::fmt::Write;
use std::rc::Rc;
use std::sync::Arc;
use text::{Fields, RunLook};

/// Stories in stories.
const MAX_DEPTH: usize = 12;

/// Names a picture that is not put into the page itself: gets its number, its content type and
/// its data, and gives its address.
pub type PictureNames<'n> = &'n dyn Fn(u32, &str, &[u8]) -> String;

/// How a page is written.
#[derive(Clone, Copy, Default)]
pub struct Options<'o> {
    /// Gives the pictures addresses. Without it their data is in the page.
    pub pictures: Option<PictureNames<'o>>,
    /// Only what is in the `body`, for a page that is there already. Word processors do not
    /// learn the names of the styles then.
    pub body_only: bool,
    /// Without all that only word processors understand: the styles, the exact lists, the
    /// fields, the changes of borders and patterns no browser has.
    pub plain: bool,
}

impl std::fmt::Debug for Options<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Options")
            .field("pictures", &self.pictures.is_some())
            .field("body_only", &self.body_only)
            .field("plain", &self.plain)
            .finish()
    }
}

/// A note whose text follows at the end.
#[derive(Clone, Debug)]
struct PendingNote {
    endnote: bool,
    story: StoryId,
    number: String,
    /// The number of the note among those of its kind.
    index: usize,
}

/// What the text of a paragraph starts from, and that as CSS, also for a heading.
type TextBase = (Arc<RunProps>, Rc<str>, Rc<str>);

struct Writer<'d, 'o> {
    document: &'d Document,
    options: Options<'o>,
    resolver: Resolver,
    counters: ListCounters,
    out: String,
    /// By the addresses of the properties of a run and of what is around it. The resolver keeps
    /// these, and `bases` and `links` the others.
    runs: FxHashMap<(usize, usize), Rc<RunLook>>,
    /// What the text of a paragraph starts from, by the address of its format.
    bases: FxHashMap<usize, TextBase>,
    links: FxHashMap<(usize, usize), Arc<RunProps>>,
    /// The properties of the styles of paragraphs.
    usuals: FxHashMap<Str, (Arc<ParagraphProps>, Arc<RunProps>)>,
    plain_run: Arc<RunProps>,
    lists: Vec<OpenList>,
    notes: Vec<PendingNote>,
    note_counts: [usize; 2],
    /// The note whose text is written.
    note: Option<PendingNote>,
    /// The link back from the note is not there yet.
    wants_back_link: bool,
    fields: Fields,
    /// The names of bookmarks that links lead to.
    targets: FxHashSet<Str>,
    /// The classes of the styles that the page uses.
    classes: FxHashMap<Str, Option<Str>>,
    word_lists: WordLists,
    addresses: FxHashMap<u32, Rc<str>>,
    /// The rules for pictures that cover text or are behind it.
    places: String,
    place_count: usize,
    /// The pictures of the paragraph that are out of its text. They are written first, so that
    /// their places count from its start.
    lifted: String,
    /// The next picture is in the text as a link or a revision is.
    is_held: bool,
    /// Where the first line of the paragraph starts, in twips from the edge of the text.
    line_start: i32,
    /// Boxes with text, which go behind the paragraph.
    boxes: Vec<String>,
    /// The paragraph that is written has no space above it, and below.
    joins: [bool; 2],
    depth: usize,
    table_depth: usize,
    /// The width of the text of the section in twips.
    text_width: i32,
}

/// What is around copied content.
const FRAGMENT: (&str, &str) = ("<!--StartFragment-->", "<!--EndFragment-->");

/// Writes a document, or content that was copied and whose last paragraph ends in it or not.
pub(super) fn write(document: &Document, options: Options<'_>, part: Option<bool>) -> String {
    let mut writer = Writer {
        document,
        options,
        resolver: Resolver::new(document),
        counters: ListCounters::default(),
        out: String::new(),
        runs: FxHashMap::default(),
        bases: FxHashMap::default(),
        links: FxHashMap::default(),
        usuals: FxHashMap::default(),
        plain_run: Arc::default(),
        lists: Vec::new(),
        notes: Vec::new(),
        note_counts: [0; 2],
        note: None,
        wants_back_link: false,
        fields: Fields::default(),
        targets: text::link_targets(document),
        classes: FxHashMap::default(),
        word_lists: WordLists::default(),
        addresses: FxHashMap::default(),
        places: String::new(),
        place_count: 0,
        line_start: 0,
        boxes: Vec::new(),
        lifted: String::new(),
        is_held: false,
        joins: [false; 2],
        depth: 0,
        table_depth: 0,
        text_width: 9360,
    };
    writer.body(part);
    writer.note_lists();
    let mut body = std::mem::take(&mut writer.out);
    if options.body_only {
        return body;
    }
    if part.is_some() {
        if !body.contains(FRAGMENT.1) {
            body.push_str(FRAGMENT.1);
        }
        body = format!("{}{body}\n", FRAGMENT.0);
    }
    let mut out = String::with_capacity(body.len() + 4096);
    out.push_str("<!DOCTYPE html>\n<html");
    if !options.plain {
        out.push_str(
            " xmlns:o=\"urn:schemas-microsoft-com:office:office\"\
             \n xmlns:w=\"urn:schemas-microsoft-com:office:word\"\
             \n xmlns:m=\"http://schemas.microsoft.com/office/2004/12/omml\"\
             \n xmlns=\"http://www.w3.org/TR/REC-html40\"",
        );
    }
    let language = document.styles.run_defaults.language.as_deref();
    if let Some(language) = language.filter(|language| !language.is_empty()) {
        out.push_str(" lang=\"");
        escape(language, &mut out);
        out.push('"');
    }
    out.push_str(">\n<head>\n<meta charset=\"utf-8\">\n");
    writer.head(&mut out);
    if !options.plain {
        if part.is_none() {
            out.push_str("<style>\n<!--\n");
            writer.page_rules(&mut out);
            out.push_str("-->\n</style>\n");
        }
        // All is beside the text, too. Some programs take both for more than one of them.
        out.push_str("<!--[if gte mso 9]><style>\n");
        writer.sheet(&mut out);
        out.push_str("</style><![endif]-->\n");
    }
    if !writer.places.is_empty() {
        // Programs that would put them somewhere else do not read these.
        let _ = writeln!(
            out,
            "<style>\n@media screen, print {{\n{}}}\n</style>",
            writer.places
        );
    }
    out.push_str("</head>\n<body");
    if let Some(rgb) = writer.background() {
        out.push_str(" style=\"background:");
        css::color(&mut out, rgb);
        out.push('"');
    }
    out.push_str(">\n");
    out.push_str(&body);
    out.push_str("</body>\n</html>\n");
    out
}

/// Adds text with the signs that have a meaning of their own in names for them.
pub(super) fn escape(text: &str, out: &mut String) {
    let mut from = 0;
    for (index, byte) in text.bytes().enumerate() {
        let name = match byte {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            0..=8 | 11 | 12 | 14..=31 => "",
            _ => continue,
        };
        out.push_str(&text[from..index]);
        out.push_str(name);
        from = index + 1;
    }
    out.push_str(&text[from..]);
}

/// The looks of a group of paragraphs in one box.
type BoxKey = (
    Option<Arc<ParagraphBorders>>,
    Option<[u8; 3]>,
    (i32, i32),
    bool,
);

impl Writer<'_, '_> {
    fn head(&self, out: &mut String) {
        let core = &self.document.core;
        let title = core.title.as_deref().unwrap_or("").trim();
        out.push_str("<title>");
        escape(title, out);
        out.push_str("</title>\n<meta name=\"generator\" content=\"FerroUI\">\n");
        for (name, value) in [
            ("author", &core.creator),
            ("keywords", &core.keywords),
            ("description", &core.description),
            ("subject", &core.subject),
        ] {
            if let Some(value) = value.as_deref().filter(|value| !value.is_empty()) {
                let _ = write!(out, "<meta name=\"{name}\" content=\"");
                escape(value, out);
                out.push_str("\">\n");
            }
        }
    }

    /// The colour behind the pages.
    fn background(&self) -> Option<[u8; 3]> {
        let color = self.document.background.as_ref()?.attr("color")?;
        ferroui_openxml::units::hex_color(color)
    }

    fn body(&mut self, part: Option<bool>) {
        let story = self.document.body().clone();
        let sections = self.document.sections();
        let count = story.blocks.len();
        let marks_sections = part.is_none() && !self.options.plain && !self.options.body_only;
        let mut from = 0;
        for (index, (end, props)) in sections.iter().enumerate() {
            let (size, margins) = (props.size(), props.page_margins());
            self.text_width = (size.width - margins.left - margins.right).max(1440);
            if index > 0 {
                let is_page = props.start != Some(SectionStart::Continuous);
                if marks_sections {
                    self.out.push_str("<br style=\"page-break-before:");
                    self.out.push_str(if is_page { "always" } else { "auto" });
                    self.out.push_str(";mso-break-type:section-break\">\n");
                }
            }
            if marks_sections {
                let _ = writeln!(self.out, "<div class=\"WordSection{}\">", index + 1);
            }
            let to = (end + 1).min(count);
            let blocks = story.blocks.get(from..to).unwrap_or_default();
            let is_open = part == Some(false) && index + 1 == sections.len();
            let has_text = |block: &Arc<Block>| {
                block
                    .paragraph()
                    .is_some_and(|paragraph| !paragraph.text.is_empty())
            };
            if is_open
                && count > 1
                && !self.options.body_only
                && blocks.last().is_some_and(has_text)
            {
                // The last paragraph looks as it is, but what was copied ends before its end.
                self.blocks(blocks, None, false);
                let mut end = self.out.len();
                while let Some(from) = self.out[..end].trim_end().rfind("</") {
                    let tag = self.out[from..end].trim_end();
                    let is_block = ["</p>", "</li>", "</ol>", "</ul>"].contains(&tag)
                        || tag.len() == 5 && tag.starts_with("</h");
                    if !is_block {
                        break;
                    }
                    end = from;
                }
                self.out.insert_str(end, FRAGMENT.1);
            } else {
                self.blocks(blocks, None, is_open);
            }
            if marks_sections {
                self.out.push_str("</div>\n");
            }
            from = to;
        }
    }

    /// Writes a story of its own.
    fn story(&mut self, id: StoryId) {
        let Some(story) = self.document.story(id).cloned() else {
            return;
        };
        if self.depth >= MAX_DEPTH {
            return;
        }
        self.depth += 1;
        let lists = std::mem::take(&mut self.lists);
        let fields = std::mem::take(&mut self.fields);
        let boxes = std::mem::take(&mut self.boxes);
        self.blocks(&story.blocks, None, false);
        (self.lists, self.fields, self.boxes) = (lists, fields, boxes);
        self.depth -= 1;
    }

    /// Writes blocks. The last paragraph has no element of its own when it does not end there.
    fn blocks(&mut self, blocks: &[Arc<Block>], cell: Option<&Arc<CellFormat>>, is_inline: bool) {
        let count = blocks.len();
        let mut index = 0;
        while index < count {
            match &*blocks[index] {
                Block::Table(table) => {
                    self.close_lists(0);
                    self.table(table);
                    index += 1;
                }
                Block::Other(_) => index += 1,
                Block::Paragraph(paragraph) => {
                    if is_inline && index + 1 == count {
                        self.close_lists(0);
                        let format = self.resolver.paragraph(&paragraph.props, cell);
                        self.inline_paragraph(paragraph, &format);
                        index += 1;
                        continue;
                    }
                    let format = self.resolver.paragraph(&paragraph.props, cell);
                    if let Some(frame) = format.props.frame.clone() {
                        let end = (index..count)
                            .take_while(|next| {
                                blocks[*next].paragraph().is_some_and(|next| {
                                    let format = self.resolver.paragraph(&next.props, cell);
                                    format.props.frame.as_ref() == Some(&frame)
                                }) && !(is_inline && *next + 1 == count)
                            })
                            .count();
                        self.close_lists(0);
                        self.start_frame(&frame);
                        for block in &blocks[index..index + end.max(1)] {
                            if let Block::Paragraph(paragraph) = &**block {
                                let format = self.resolver.paragraph(&paragraph.props, cell);
                                self.paragraph(paragraph, &format, None);
                            }
                        }
                        self.close_lists(0);
                        self.out.push_str("</div>\n");
                        index += end.max(1);
                        continue;
                    }
                    let key = self.box_key(&format, cell);
                    if key.is_some() {
                        let same = (index + 1..count)
                            .take_while(|next| {
                                blocks[*next].paragraph().is_some_and(|next| {
                                    let format = self.resolver.paragraph(&next.props, cell);
                                    self.box_key(&format, cell) == key
                                }) && !(is_inline && *next + 1 == count)
                            })
                            .count();
                        let has_borders =
                            key.as_ref().is_some_and(|(borders, ..)| borders.is_some());
                        if same > 0 || has_borders {
                            self.close_lists(0);
                            self.boxed(&blocks[index..=index + same], cell);
                            index += same + 1;
                            continue;
                        }
                    }
                    self.joins = self.joins(blocks, index, &format);
                    self.paragraph(paragraph, &format, None);
                    self.joins = [false; 2];
                    index += 1;
                }
            }
        }
        self.close_lists(0);
    }

    /// Whether a paragraph has no space above and below because those beside it have its style.
    fn joins(&self, blocks: &[Arc<Block>], index: usize, format: &ParagraphFormat) -> [bool; 2] {
        if format.props.contextual_spacing != Some(true) {
            return [false; 2];
        }
        let style = self.resolver.paragraph_style(&format.props);
        [index.checked_sub(1), Some(index + 1)].map(|beside| {
            beside
                .and_then(|beside| blocks.get(beside))
                .and_then(|block| block.paragraph())
                .is_some_and(|paragraph| self.resolver.paragraph_style(&paragraph.props) == style)
        })
    }

    /// What paragraphs in the same box have in common; nothing for one without a box.
    fn box_key(&self, format: &ParagraphFormat, cell: Option<&Arc<CellFormat>>) -> Option<BoxKey> {
        let props = &format.props;
        let visible = |border: &Option<Border>| border.as_ref().is_some_and(Border::is_visible);
        let borders = props.borders.clone().filter(|borders| {
            [&borders.top, &borders.right, &borders.bottom, &borders.left]
                .into_iter()
                .any(visible)
        });
        let back = props
            .shading
            .as_ref()
            .and_then(|shading| self.resolver.shade(shading));
        if borders.is_none() && back.is_none() || self.list_item(format).is_some() {
            return None;
        }
        let indents = (
            props.indent_start.unwrap_or(0) + props.first_line.unwrap_or(0).min(0),
            props.indent_end.unwrap_or(0),
        );
        Some((borders, back, indents, cell.is_some()))
    }

    /// Paragraphs in one box.
    fn boxed(&mut self, blocks: &[Arc<Block>], cell: Option<&Arc<CellFormat>>) {
        let count = blocks.len();
        for (index, block) in blocks.iter().enumerate() {
            if let Block::Paragraph(paragraph) = &**block {
                let format = self.resolver.paragraph(&paragraph.props, cell);
                let place = (count > 1).then_some((index == 0, index + 1 == count));
                self.joins = self.joins(blocks, index, &format);
                self.paragraph(paragraph, &format, place);
                self.joins = [false; 2];
            }
        }
    }

    /// The text of the notes at the end of the page.
    fn note_lists(&mut self) {
        for endnote in [false, true] {
            let name = if endnote { "endnote" } else { "footnote" };
            let mut is_open = false;
            let mut index = 0;
            // Notes can have notes of their own.
            while index < self.notes.len() && self.notes.len() < 1_000_000 {
                let note = self.notes[index].clone();
                index += 1;
                if note.endnote != endnote {
                    continue;
                }
                if !std::mem::replace(&mut is_open, true) {
                    self.out.push_str("<div");
                    if !self.options.plain {
                        let _ = write!(self.out, " style=\"mso-element:{name}-list\"");
                    }
                    self.out
                        .push_str(">\n<hr style=\"width:33%;margin-left:0pt;text-align:left\">\n");
                }
                let short = note_name(endnote);
                let _ = write!(self.out, "<div id=\"{short}{}\"", note.index);
                if !self.options.plain {
                    let _ = write!(self.out, " style=\"mso-element:{name}\"");
                }
                self.out.push_str(">\n");
                self.wants_back_link = true;
                self.note = Some(note.clone());
                self.story(note.story);
                self.note = None;
                self.wants_back_link = false;
                self.out.push_str("</div>\n");
            }
            if is_open {
                self.out.push_str("</div>\n");
            }
        }
    }

    /// What the text of a paragraph starts from, its looks for the element of the paragraph,
    /// once for headings, which are bold anyway.
    fn base(&mut self, format: &Arc<ParagraphFormat>) -> TextBase {
        let key = Arc::as_ptr(format) as usize;
        if let Some(known) = self.bases.get(&key) {
            return known.clone();
        }
        let all = self.resolver.run(&self.plain_run, format);
        let base = Arc::new(RunProps {
            underline: None,
            strike: None,
            double_strike: None,
            vertical: None,
            position: None,
            highlight: None,
            shading: None,
            border: None,
            vanish: None,
            emboss: None,
            imprint: None,
            outline: None,
            shadow: None,
            emphasis: None,
            ..(*all).clone()
        });
        let plain = self.options.plain;
        let (_, usual) = self.usual(&format.props);
        let css = |is_heading: bool| -> Rc<str> {
            css::paragraph_text(&self.resolver, &base, &usual, is_heading, plain)
                .0
                .into()
        };
        let (normal, heading) = (css(false), css(true));
        let found = (base, normal, heading);
        self.bases.insert(key, found.clone());
        found
    }

    /// Starts the element of a frame.
    fn start_frame(&mut self, frame: &Frame) {
        let mut css = Css::default();
        if frame.x_align == Some(AnchorAlign::Right) {
            css.add("float", "right");
        } else if frame.wrap != Some(FrameWrap::None) {
            css.add("float", "left");
        }
        if let Some(width) = frame.width.filter(|width| *width > 0) {
            css.points("width", width);
        }
        css.add("margin", "0pt");
        css.points("margin-right", frame.horizontal_space.unwrap_or(0).max(100));
        if !self.options.plain {
            self.frame_css(&mut css, frame);
        }
        self.out.push_str("<div style=\"");
        self.out.push_str(&css.0);
        self.out.push_str("\">\n");
    }
}

/// How the names of links to notes begin.
fn note_name(endnote: bool) -> &'static str {
    if endnote {
        "edn"
    } else {
        "ftn"
    }
}
