//! Writing of RTF.
//!
//! The text is written first, and while it is, the fonts, the colours and the authors it uses get
//! their numbers. Their tables are put in front of it.

mod chars;
mod header;
mod paragraph;
mod picture;
mod table;

use super::options::{OPTIONS, PROTECTIONS};
use super::words;
use crate::content::*;
use crate::props::*;
use crate::resolve::{CellFormat, ListCounters, ParagraphFormat, Resolver};
use crate::{Document, Str, StyleKind};
use chars::{flag, word, CharWords};
use paragraph::{End, PendingNote};
use rustc_hash::FxHashMap;
use std::hash::Hash;
use std::rc::Rc;
use std::sync::Arc;

/// The number of the style of characters without one.
const DEFAULT_CHARS: i32 = 10;

/// Stories in stories.
const MAX_STORIES: usize = 12;

#[derive(Clone, Copy, Debug)]
pub(super) struct Options {
    /// The colours and fonts keep their names in the theme.
    pub theme: bool,
    /// The last paragraph ends in the file.
    pub whole: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum FontKey {
    Name(Str),
    Theme(ThemeFont),
}

/// Things that are known by their number in a table.
struct Numbers<T> {
    first: i32,
    items: Vec<T>,
    index: FxHashMap<T, i32>,
}

impl<T: Clone + Eq + Hash> Numbers<T> {
    fn new(first: i32, items: impl IntoIterator<Item = T>) -> Self {
        let mut table = Self {
            first,
            items: Vec::new(),
            index: FxHashMap::default(),
        };
        for item in items {
            table.number(item);
        }
        table
    }

    fn number(&mut self, item: T) -> i32 {
        if let Some(number) = self.index.get(&item) {
            return *number;
        }
        let number = self.first + self.items.len() as i32;
        self.items.push(item.clone());
        self.index.insert(item, number);
        number
    }

    fn iter(&self) -> impl Iterator<Item = (i32, &T)> {
        self.items
            .iter()
            .enumerate()
            .map(|(index, item)| (self.first + index as i32, item))
    }
}

/// The groups of a field or of a link that are not closed yet.
enum Open {
    Link {
        address: usize,
        is_done: bool,
        /// The number of the paragraph it starts in.
        paragraph: u32,
    },
    Field {
        in_code: bool,
        has_ended: bool,
        paragraph: u32,
    },
}

struct Writer<'d> {
    document: &'d Document,
    resolver: Resolver,
    has_theme: bool,
    out: String,
    fonts: Numbers<FontKey>,
    colors: Numbers<Color>,
    authors: Vec<Str>,
    styles: FxHashMap<(StyleKind, Str), i32>,
    lists: FxHashMap<i32, i32>,
    /// By the addresses of what the resolver keeps.
    chars: FxHashMap<(usize, usize), Rc<CharWords>>,
    /// Properties that only name a style, by it.
    styled: FxHashMap<Option<Str>, Arc<RunProps>>,
    paragraphs: FxHashMap<usize, Rc<str>>,
    counters: ListCounters,
    open: Vec<Open>,
    /// The number of the paragraph, and the words it started with.
    current: (u32, String),
    /// Where the groups start that end with the paragraph.
    ends_from: Option<usize>,
    note_mark: Option<PendingNote>,
    /// The text that was squeezed last.
    fit: Option<i64>,
    bookmarks: FxHashMap<u32, Str>,
    moves: FxHashMap<u32, Str>,
    /// The comments in the order they are in the file.
    comments: Vec<u32>,
    shapes: i32,
    /// The stories that are open.
    depth: usize,
    /// The width of the text of the section in twips.
    text_width: i32,
    page: (PageSize, PageMargins),
}

pub(super) fn write(document: &Document, options: Options) -> Vec<u8> {
    let has_theme = options.theme && !document.theme.element.local.is_empty();
    let mut writer = Writer {
        document,
        resolver: Resolver::new(document),
        has_theme,
        out: String::new(),
        fonts: Numbers::new(0, [FontKey::Name("Times New Roman".into())]),
        // The highlights are the first colours, in the order of their numbers.
        colors: Numbers::new(
            1,
            Highlight::ALL
                .iter()
                .filter_map(|highlight| highlight.rgb())
                .map(Color::Rgb),
        ),
        authors: vec!["Unknown".into()],
        styles: style_numbers(document),
        lists: document
            .numbering
            .lists()
            .enumerate()
            .map(|(index, list)| (list.id, index as i32 + 1))
            .collect(),
        chars: FxHashMap::default(),
        styled: FxHashMap::default(),
        paragraphs: FxHashMap::default(),
        counters: ListCounters::default(),
        open: Vec::new(),
        current: (0, String::new()),
        ends_from: None,
        note_mark: None,
        fit: None,
        bookmarks: FxHashMap::default(),
        moves: FxHashMap::default(),
        comments: Vec::new(),
        shapes: 0,
        depth: 0,
        text_width: 9360,
        page: (
            SectionProps::letter().size(),
            SectionProps::letter().page_margins(),
        ),
    };
    writer.document_words();
    writer.body(options.whole);
    let text = std::mem::take(&mut writer.out);
    let lists = writer.list_tables();
    let defaults = writer.defaults();
    let styles = writer.style_sheet();

    let mut out = String::with_capacity(text.len() + styles.len() + lists.len() + 10_000);
    let usual = &document.styles.run_defaults;
    out.push_str("{\\rtf1\\adeflang1025\\ansi\\ansicpg1252\\uc1\\adeff0\\deff0");
    out.push_str("\\stshfdbch0\\stshfloch0\\stshfhich0\\stshfbi0");
    let language = |name: &Option<Str>| name.as_deref().and_then(words::language_number);
    word(
        &mut out,
        "deflang",
        language(&usual.language).unwrap_or(1033),
    );
    let east = language(&usual.language_east_asia);
    word(&mut out, "deflangfe", east.unwrap_or(1033));
    writer.font_table(&mut out);
    writer.color_table(&mut out);
    out.push_str(&defaults);
    out.push_str(&styles);
    out.push_str(&lists);
    writer.author_table(&mut out);
    out.push_str("{\\*\\generator FerroUI;}\r\n");
    writer.info(&mut out);
    out.push_str(&text);
    writer.theme(&mut out);
    out.push('}');
    out.into_bytes()
}

/// The numbers of the styles. Those of the usual ones are the same in all files.
fn style_numbers(document: &Document) -> FxHashMap<(StyleKind, Str), i32> {
    let mut next = 15;
    document
        .styles
        .iter()
        .filter(|style| style.kind != StyleKind::Numbering)
        .map(|style| {
            let number = match style.kind {
                StyleKind::Paragraph if style.default => 0,
                StyleKind::Character if style.default => DEFAULT_CHARS,
                StyleKind::Table if style.default => 11,
                StyleKind::Paragraph if style.heading_level().is_some() => {
                    i32::from(style.heading_level().unwrap_or(1))
                }
                _ => {
                    next += 1;
                    next - 1
                }
            };
            ((style.kind, style.id.clone()), number)
        })
        .collect()
}

impl Writer<'_> {
    /// What the style of text makes of it in a paragraph.
    fn base_of(&mut self, style: &Option<Str>, format: &Arc<ParagraphFormat>) -> Arc<RunProps> {
        let styled = self.styled.entry(style.clone()).or_insert_with(|| {
            Arc::new(RunProps {
                style: style.clone(),
                ..RunProps::default()
            })
        });
        self.resolver.run(styled, format)
    }

    fn paragraph_style(&self, id: &Str) -> Option<i32> {
        self.styles
            .get(&(StyleKind::Paragraph, id.clone()))
            .copied()
    }

    fn char_style(&self, id: &Str) -> Option<i32> {
        self.styles
            .get(&(StyleKind::Character, id.clone()))
            .copied()
    }

    fn table_style(&self, id: &Str) -> Option<i32> {
        self.styles.get(&(StyleKind::Table, id.clone())).copied()
    }

    fn list_number(&self, list: i32) -> Option<i32> {
        self.lists.get(&list).copied()
    }

    /// The settings of the whole document.
    fn document_words(&mut self) {
        let settings = self.document.settings.clone();
        let sections = self.document.sections();
        let first = sections
            .first()
            .map_or(&self.document.section, |(_, first)| first);
        let (size, margins) = (first.size(), first.page_margins());
        let out = &mut self.out;
        for (name, value) in [
            ("paperw", size.width),
            ("paperh", size.height),
            ("margl", margins.left),
            ("margr", margins.right),
            ("margt", margins.top),
            ("margb", margins.bottom),
            ("gutter", margins.gutter),
        ] {
            word(out, name, value);
        }
        if size.landscape {
            flag(out, "landscape");
        }
        word(out, "deftab", settings.default_tab());
        for (name, setting) in [
            ("hyphhotz", "hyphenationZone"),
            ("hyphconsec", "consecutiveHyphenLimit"),
        ] {
            let value = settings.value(setting).and_then(|value| value.parse().ok());
            if let Some(value) = value {
                word(out, name, value);
            }
        }
        if settings.flag("doNotHyphenateCaps") {
            out.push_str("\\hyphcaps0");
        }
        let protection = settings.protection();
        if let Some(level) = PROTECTIONS
            .iter()
            .position(|(kind, _)| protection.enforced && protection.kind == Some(*kind))
        {
            flag(out, PROTECTIONS[level].1);
            word(out, "enforceprot", 1);
            word(out, "protlevel", level as i32);
        }
        out.push_str(
            "\\widowctrl\\trackmoves1\\trackformatting1\\donotembedsysfont1\\relyonvml0\\formshade\
             \\horzdoc\\dghspace180\\dgvspace180\\dghorigin1701\\dgvorigin1984\\dghshow0\\dgvshow0\
             \\jexpand\\viewkind1\\viewscale100\\nojkernpunct\\nouicompat",
        );
        for option in &OPTIONS {
            let is_on = if option.is_old_layout {
                settings.compatibility_flag(option.setting)
            } else {
                settings.flag(option.setting)
            };
            if is_on != option.is_off {
                flag(out, option.word);
            }
        }
        out.push_str("\r\n");
        for endnotes in [false, true] {
            let mut words = String::new();
            note_words(
                &mut words,
                settings.notes(endnotes),
                if endnotes { "a" } else { "" },
            );
            self.out.push_str(&words);
        }
        self.out.push_str(match settings.notes(true).position {
            Some(NotePosition::SectionEnd) => "\\aendnotes",
            _ => "\\aenddoc",
        });
        if let Some(color) = self.background() {
            self.out
                .push_str("\\viewbksp1{\\*\\background {\\shp{\\*\\shpinst\\shpleft0\\shptop0");
            self.out
                .push_str("\\shpright0\\shpbottom0\\shpfhdr0\\shpbxmargin\\shpbymargin\\shpwr0");
            self.out
                .push_str("\\shpwrk0\\shpfblwtxt1\\shpz0\\shplid1025");
            self.out.push_str(&format!(
                "{{\\sp{{\\sn shapeType}}{{\\sv 1}}}}{{\\sp{{\\sn fillColor}}{{\\sv {color}}}}}\
                 {{\\sp{{\\sn fFilled}}{{\\sv 1}}}}{{\\sp{{\\sn fBackground}}{{\\sv 1}}}}}}}}}}"
            ));
        }
        for endnotes in [false, true] {
            for note in self.document.notes(endnotes).clone().iter() {
                let name = match note.separator.as_deref() {
                    Some("separator") => "ftnsep",
                    Some("continuationSeparator") => "ftnsepc",
                    Some("continuationNotice") => "ftncn",
                    _ => continue,
                };
                let Some(story) = self.document.story(note.story).cloned() else {
                    continue;
                };
                self.out.push_str("{\\*\\");
                self.out.push_str(if endnotes { "a" } else { "" });
                self.out.push_str(name);
                self.out.push(' ');
                self.story(&story, End::Paragraph);
                self.out.push_str("}\r\n");
            }
        }
    }

    /// The colour behind the pages as shapes state colours.
    fn background(&self) -> Option<u32> {
        let color = self.document.background.as_ref()?.attr("color")?;
        let [red, green, blue] = ferroui_openxml::units::hex_color(color)?;
        Some(u32::from(red) | u32::from(green) << 8 | u32::from(blue) << 16)
    }

    fn body(&mut self, whole: bool) {
        let story = self.document.body().clone();
        let mut sections = self.document.sections().into_iter();
        let count = story.blocks.len();
        let last = if whole { End::Paragraph } else { End::Nothing };
        let mut from = 0;
        while let Some((end, props)) = sections.next() {
            self.section(&props);
            let to = (end + 1).min(count);
            let is_last = sections.len() == 0;
            let end = if is_last { last } else { End::Section };
            let blocks = story.blocks.get(from..to).unwrap_or_default();
            self.blocks(blocks, None, 0, end, 0);
            from = to;
        }
        self.end_note_mark();
        self.close_open(0);
    }

    /// Writes a story of its own.
    fn story(&mut self, story: &Story, last: End) {
        self.depth += 1;
        if self.depth <= MAX_STORIES {
            let open = std::mem::take(&mut self.open);
            let mark = self.note_mark.take();
            let current = self.current.clone();
            self.blocks(&story.blocks, None, 0, last, 0);
            self.close_open(0);
            (self.open, self.note_mark) = (open, mark);
            self.current.1 = current.1;
        }
        self.depth -= 1;
    }

    /// Writes blocks in `depth` tables. What was opened in them since there were `open` groups is
    /// closed before the last one ends.
    fn blocks(
        &mut self,
        blocks: &[Arc<Block>],
        cell: Option<&Arc<CellFormat>>,
        depth: usize,
        last: End,
        open: usize,
    ) {
        let mut has_ended = false;
        let count = blocks.len();
        for (index, block) in blocks.iter().enumerate() {
            let is_last = index + 1 == count;
            match &**block {
                Block::Paragraph(paragraph) => {
                    let end = if is_last { last } else { End::Paragraph };
                    if is_last && matches!(last, End::Cell | End::Section) {
                        self.last_paragraph(paragraph, cell, depth, end, open);
                    } else {
                        self.paragraph(paragraph, cell, depth, end);
                    }
                    has_ended = is_last;
                }
                Block::Table(table) => self.table(table, depth + 1),
                Block::Other(_) => {}
            }
        }
        if !has_ended {
            self.last_paragraph(&Paragraph::default(), cell, depth, last, open);
        }
    }

    /// Writes the last paragraph of a cell or a section: no field goes on behind it.
    fn last_paragraph(
        &mut self,
        paragraph: &Paragraph,
        cell: Option<&Arc<CellFormat>>,
        depth: usize,
        end: End,
        open: usize,
    ) {
        let ends = self.ends_from.replace(open);
        self.paragraph(paragraph, cell, depth, end);
        self.ends_from = ends;
    }

    fn section(&mut self, props: &SectionProps) {
        let (size, margins) = (props.size(), props.page_margins());
        self.page = (size, margins);
        self.text_width = (size.width - margins.left - margins.right - margins.gutter).max(720);
        let mut out = String::from("\\sectd ");
        let is_mirrored = props.right_to_left == Some(true);
        flag(&mut out, if is_mirrored { "rtlsect" } else { "ltrsect" });
        match props.start.unwrap_or(SectionStart::NextPage) {
            SectionStart::NextPage => flag(&mut out, "sbkpage"),
            SectionStart::NextColumn => flag(&mut out, "sbkcol"),
            SectionStart::Continuous => flag(&mut out, "sbknone"),
            SectionStart::EvenPage => flag(&mut out, "sbkeven"),
            SectionStart::OddPage => flag(&mut out, "sbkodd"),
        }
        for (name, value) in [
            ("pgwsxn", size.width),
            ("pghsxn", size.height),
            ("marglsxn", margins.left),
            ("margrsxn", margins.right),
            ("margtsxn", margins.top),
            ("margbsxn", margins.bottom),
            ("guttersxn", margins.gutter),
            ("headery", margins.header),
            ("footery", margins.footer),
        ] {
            word(&mut out, name, value);
        }
        if size.landscape {
            flag(&mut out, "lndscpsxn");
        }
        if let Some(code) = size.code {
            word(&mut out, "psz", code);
        }
        if props.right_gutter == Some(true) {
            flag(&mut out, "rtlgutter");
        }
        if let Some((first, other)) = props.paper_source {
            for (source, name) in [(first, "binfsxn"), (other, "binsxn")] {
                if let Some(source) = source {
                    word(&mut out, name, source);
                }
            }
        }
        let columns = props.columns.clone().unwrap_or_default();
        if columns.count > 1 {
            word(&mut out, "cols", i32::from(columns.count));
        }
        word(&mut out, "colsx", columns.space);
        for (index, (width, space)) in columns.widths.iter().enumerate() {
            word(&mut out, "colno", index as i32 + 1);
            word(&mut out, "colw", *width);
            word(&mut out, "colsr", *space);
        }
        if columns.separator {
            flag(&mut out, "linebetcol");
        }
        out.push_str("\\endnhere");
        if let Some(grid) = props.grid {
            word(&mut out, "sectlinegrid", grid.line_pitch);
            if grid.char_space != 0 {
                word(&mut out, "sectexpand", grid.char_space);
            }
            flag(
                &mut out,
                match grid.kind {
                    GridKind::Default => "sectdefaultcl",
                    GridKind::Lines => "sectspecifyl",
                    GridKind::LinesAndChars => "sectspecifycl",
                    GridKind::SnapToChars => "sectspecifygen",
                },
            );
        }
        if props.title_page == Some(true) {
            flag(&mut out, "titlepg");
        }
        match props.vertical_align {
            Some(VerticalAlign::Center) => flag(&mut out, "vertalc"),
            Some(VerticalAlign::Both) => flag(&mut out, "vertalj"),
            Some(VerticalAlign::Bottom) => flag(&mut out, "vertalb"),
            _ => {}
        }
        let flow = match props.text_direction {
            Some(TextDirection::TbRl) => 1,
            Some(TextDirection::BtLr) => 2,
            Some(TextDirection::LrTbV) => 4,
            Some(TextDirection::TbRlV | TextDirection::TbLrV) => 5,
            _ => 0,
        };
        if flow > 0 {
            word(&mut out, "stextflow", flow);
        }
        if let Some(numbers) = &props.page_numbers {
            if let Some(start) = numbers.start {
                word(&mut out, "pgnstarts", start);
                flag(&mut out, "pgnrestart");
            }
            if let Some(name) = numbers
                .format
                .and_then(|format| words::word_of(words::PAGE_NUMBERS, format))
            {
                flag(&mut out, name);
            }
            if let Some(level) = numbers.chapter_style {
                word(&mut out, "pgnhn", i32::from(level));
                let separator = match numbers.chapter_separator.as_deref() {
                    Some("period") => "pgnhnsp",
                    Some("colon") => "pgnhnsc",
                    Some("emDash") => "pgnhnsm",
                    Some("enDash") => "pgnhnsn",
                    _ => "pgnhnsh",
                };
                flag(&mut out, separator);
            }
        }
        if let Some(lines) = props.line_numbers {
            word(&mut out, "linemod", lines.every);
            word(&mut out, "linex", lines.distance.unwrap_or(0));
            word(&mut out, "linestarts", lines.start);
            flag(
                &mut out,
                match lines.restart {
                    LineNumberRestart::NewPage => "lineppage",
                    LineNumberRestart::NewSection => "linerestart",
                    LineNumberRestart::Continuous => "linecont",
                },
            );
        }
        if let Some(borders) = &props.borders {
            let mut options = match borders.display {
                BorderDisplay::AllPages => 0,
                BorderDisplay::FirstPage => 1,
                BorderDisplay::NotFirstPage => 2,
            };
            if !borders.in_front {
                options |= 8;
            }
            if borders.offset_from == BorderOffset::Page {
                options |= 32;
            }
            word(&mut out, "pgbrdropt", options);
            for (border, name) in [
                (&borders.top, "pgbrdrt"),
                (&borders.left, "pgbrdrl"),
                (&borders.bottom, "pgbrdrb"),
                (&borders.right, "pgbrdrr"),
            ] {
                if let Some(border) = border.as_ref().filter(|border| border.is_visible()) {
                    flag(&mut out, name);
                    self.border(&mut out, border);
                }
            }
        }
        for (notes, prefix) in [(props.footnotes, "s"), (props.endnotes, "sa")] {
            if let Some(notes) = notes {
                note_words(&mut out, notes, prefix);
            }
        }
        if props.form_protection == Some(false) {
            flag(&mut out, "sectunlocked");
        }
        self.out.push_str(&out);
        self.out.push_str("\r\n");
        let is_facing = self.document.settings.even_and_odd_headers();
        for header in props.headers.iter().flatten() {
            let Some(story) = self.document.story(header.story).cloned() else {
                continue;
            };
            self.out.push_str(if header.footer {
                "{\\footer"
            } else {
                "{\\header"
            });
            self.out.push_str(match header.kind {
                PageKind::Default if is_facing => "r ",
                PageKind::Default => " ",
                PageKind::Even => "l ",
                PageKind::First => "f ",
            });
            self.story(&story, End::Paragraph);
            self.out.push_str("}\r\n");
        }
    }
}

/// How notes are numbered. The words start with `s` for a section and with an `a` for endnotes.
fn note_words(out: &mut String, notes: NoteProps, prefix: &str) {
    let name = |rest: &str| format!("{prefix}ftn{rest}");
    if !prefix.ends_with('a') {
        flag(
            out,
            &name(match notes.position {
                Some(NotePosition::BeneathText) => "tj",
                _ => "bj",
            }),
        );
    }
    if let Some(start) = notes.start {
        word(out, &name("start"), start);
    }
    match notes.restart {
        Some(NoteRestart::EachPage) => flag(out, &name("rstpg")),
        Some(NoteRestart::EachSection) => flag(out, &name("restart")),
        Some(NoteRestart::Continuous) => flag(out, &name("rstcont")),
        None => {}
    }
    let format = notes
        .format
        .and_then(|format| words::word_of(words::NOTE_NUMBERS, format));
    if let Some(format) = format {
        flag(out, &name(format));
    }
}
