//! How an element looks: what its tag, its attributes and the style sheets say, in the terms of
//! the model.

use super::side::{border_kind, half_points, twips, Side};
use crate::html::css::color::{parse as color, parse_old as old_color, Rgba};
use crate::html::css::value::{items, length, number, plain_number, unquoted, words, Units};
use crate::html::tree::Element;
use crate::props::*;
use crate::Str;
use std::sync::Arc;

/// The size of text in points where nothing states one.
pub(super) const USUAL_SIZE: f64 = 12.0;
/// The width of the text of a page in points, for percentages.
const PAGE_WIDTH: f64 = 468.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum White {
    #[default]
    Normal,
    /// Spaces and ends of lines are kept.
    Pre,
    /// Ends of lines are kept.
    Lines,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Case {
    #[default]
    AsIs,
    Lower,
    Capitals,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Align {
    Left,
    Right,
    Start,
    End,
    Center,
    Justify,
}

/// What is in front of the items of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Marker {
    None,
    Bullet(&'static str, &'static str),
    Number(NumberFormat),
    Text(Str),
}

/// What the elements in an element get from it.
#[derive(Clone, Debug)]
pub(super) struct Look {
    /// The formatting of text that is stated.
    pub run: Arc<RunProps>,
    /// The size of the text in points.
    pub size: f64,
    /// The size comes from a font for programs.
    pub is_mono: bool,
    pub white: White,
    pub case: Case,
    pub align: Option<Align>,
    pub rtl: Option<bool>,
    pub line: Option<(i32, LineRule)>,
    pub first_line: Option<i32>,
    pub marker: Option<Marker>,
    pub collapses: bool,
    pub caption_is_below: bool,
    /// The distances of the text from the edges of the page or of the cell in points.
    pub left: f64,
    pub right: f64,
    /// The colour behind the paragraphs.
    pub back: Option<[u8; 3]>,
    /// The colour the text is seen on, where it is not that of paper.
    pub behind: Option<[u8; 3]>,
    /// Where old pages put tables in an element.
    pub tables: Option<Align>,
    pub borders: Option<Arc<ParagraphBorders>>,
    /// The name of the style of the paragraphs.
    pub style: Option<Str>,
    /// The font whose symbols the letters stand for.
    pub symbols: Option<Str>,
    /// Spaces that cannot break are usual ones, which Word writes in this way.
    pub is_space: bool,
    /// The element around cuts off parts of the picture in it.
    pub cut: Option<super::picture::Cut>,
    /// The place of paragraphs that are taken out of the text.
    pub frame: Option<Arc<Frame>>,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            run: Arc::default(),
            size: USUAL_SIZE,
            is_mono: false,
            white: White::Normal,
            case: Case::AsIs,
            align: None,
            rtl: None,
            line: None,
            first_line: None,
            marker: None,
            collapses: false,
            caption_is_below: false,
            left: 0.0,
            right: 0.0,
            back: None,
            behind: None,
            tables: None,
            borders: None,
            style: None,
            symbols: None,
            is_space: false,
            cut: None,
            frame: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Display {
    #[default]
    Inline,
    Block,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BreakKind {
    Page,
    Column,
}

/// A width or a height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Size {
    Points(f64),
    Percent(f64),
}

/// The list of a paragraph in the pages of Word: `mso-list:l0 level1 lfo1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct WordList {
    pub list: Str,
    pub level: u8,
    pub over: Str,
}

/// What is true for the element itself only.
#[derive(Clone, Debug, Default)]
pub(super) struct Own {
    pub display: Display,
    /// Top, right, bottom, left, in points.
    pub margin: [Option<f64>; 4],
    pub is_auto: [bool; 4],
    pub padding: [Option<f64>; 4],
    /// The padding as Word means it: that of all cells of a table, or the distance of the
    /// borders of a paragraph.
    pub exact_padding: [Option<f64>; 4],
    /// A class of Word whose properties are not in the page.
    pub is_unknown: bool,
    pub borders: [Side; 4],
    /// The borders of the same sides as Word means them.
    pub exact: [Option<Border>; 4],
    pub between: Option<Border>,
    pub back: Option<[u8; 3]>,
    pub shading: Option<Shading>,
    pub width: Option<Size>,
    pub height: Option<Size>,
    /// What is outside of the element is not seen.
    pub hides_rest: bool,
    /// Text runs around the element, which is at the right side.
    pub float: Option<bool>,
    pub vertical: Option<VerticalAlign>,
    pub before: Option<BreakKind>,
    pub after: Option<BreakKind>,
    pub auto_space: [Option<bool>; 2],
    pub keep_next: Option<bool>,
    pub keep_lines: Option<bool>,
    pub widow_control: Option<bool>,
    pub outline_level: Option<u8>,
    pub is_contextual: Option<bool>,
    pub no_line_numbers: bool,
    /// How far the first line of an item begins before its text.
    pub hanging: Option<i32>,
    pub snaps: Option<bool>,
    pub tabs: Option<Vec<Tab>>,
    pub list: Option<WordList>,
    /// The role of an element in the pages of Word.
    pub role: Str,
    pub special: Str,
    pub tab_count: Option<usize>,
    /// The name of the page the element is on.
    pub page: Option<Str>,
    pub note: Option<Str>,
    pub spacing: Option<f64>,
    pub is_fixed: bool,
    pub no_wrap: bool,
    pub direction: Option<TextDirection>,
    pub is_hidden_by_word: bool,
    pub is_section_break: bool,
    /// The place of a floating table.
    pub position: Option<TablePosition>,
    /// The height of a row is never more.
    pub is_exact_height: bool,
    /// The row is shown on each page again.
    pub is_head: bool,
    /// A place in a row without a cell.
    pub is_gap: bool,
    /// The place of a frame or of a box with text.
    pub frame: Option<Frame>,
    /// A drawing is behind the text.
    pub is_behind: bool,
    /// 60000ths of a degree, and the sides that are turned over.
    pub rotation: i32,
    pub flip: (bool, bool),
}

/// What the reader knows about the page.
#[derive(Clone, Copy, Debug)]
pub(super) struct Kind {
    /// The spaces between paragraphs add up, as in word processors. In browsers only the larger
    /// one counts.
    pub adds_spaces: bool,
    /// The height of lines is a part of the usual distance of lines; otherwise of the size of
    /// the text.
    pub counts_lines: bool,
}

/// The distance of lines is this times the size of the text in most fonts.
const LINE: f64 = 1.2;

pub(super) struct Styler<'s> {
    pub look: Look,
    pub own: Own,
    parent: &'s Look,
    kind: Kind,
    /// The underline of the element itself.
    underline: Option<Option<Underline>>,
    strike: Option<bool>,
    font_size_is_stated: bool,
    first_line_is_stated: bool,
}

/// A property with its value in small letters where these do not count.
type Pair<'p> = (&'p str, &'p str);

impl<'s> Styler<'s> {
    pub(super) fn new(parent: &'s Look, kind: Kind) -> Self {
        Self {
            look: parent.clone(),
            own: Own::default(),
            parent,
            kind,
            underline: None,
            strike: None,
            font_size_is_stated: false,
            first_line_is_stated: false,
        }
    }

    fn run(&mut self) -> &mut RunProps {
        Arc::make_mut(&mut self.look.run)
    }

    fn units(&self) -> Units {
        Units {
            em: self.look.size,
            root: USUAL_SIZE,
            whole: PAGE_WIDTH,
        }
    }

    fn set_size(&mut self, points: f64) {
        let points = points.clamp(0.0, 1638.0);
        self.look.size = points;
        let size = half_points(points);
        let run = self.run();
        (run.size, run.size_complex) = (Some(size), Some(size));
    }

    fn set_font(&mut self, name: &str) {
        self.run().set_font(name);
    }

    fn set_bold(&mut self, on: bool) {
        let run = self.run();
        (run.bold, run.bold_complex) = (Some(on), Some(on));
    }

    fn set_italic(&mut self, on: bool) {
        let run = self.run();
        (run.italic, run.italic_complex) = (Some(on), Some(on));
    }

    fn set_mono(&mut self) {
        self.set_font("Courier New");
        if !self.parent.is_mono {
            self.look.is_mono = true;
            self.set_size(self.parent.size * 10.0 / 12.0);
        }
    }

    /// What the tag of an element says in every browser.
    pub(super) fn tag(&mut self, name: &str) {
        use Display::{Block, Inline};
        let em = self.parent.size;
        self.own.display = Block;
        let space = |own: &mut Own, space: f64| {
            own.margin[0] = Some(space);
            own.margin[2] = Some(space);
        };
        match name {
            "p" | "dl" | "figure" | "listing" | "xmp" | "plaintext" => space(&mut self.own, em),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let (size, margin) = match name {
                    "h1" => (2.0, 0.67),
                    "h2" => (1.5, 0.83),
                    "h3" => (1.17, 1.0),
                    "h4" => (1.0, 1.33),
                    "h5" => (0.83, 1.67),
                    _ => (0.67, 2.33),
                };
                self.set_size(em * size);
                self.set_bold(true);
                space(&mut self.own, em * size * margin);
                self.own.keep_next = Some(true);
            }
            "blockquote" => {
                space(&mut self.own, em);
                (self.own.margin[1], self.own.margin[3]) = (Some(30.0), Some(30.0));
            }
            "ul" | "ol" | "dir" | "menu" => {
                // The usual distance of word processors.
                self.own.padding[3] = Some(36.0);
                self.look.marker = None;
                self.look.first_line = None;
            }
            "dd" => self.own.margin[3] = Some(36.0),
            "pre" => {
                self.set_mono();
                self.look.white = White::Pre;
                space(&mut self.own, 0.0);
            }
            "center" => {
                self.look.align = Some(Align::Center);
                self.look.tables = Some(Align::Center);
            }
            "th" => {
                self.set_bold(true);
                self.look.align = Some(Align::Center);
                self.own.vertical = Some(VerticalAlign::Center);
            }
            "td" => self.own.vertical = Some(VerticalAlign::Center),
            "caption" => self.look.align = Some(Align::Center),
            "table" => {
                // Tables begin anew with the alignment, but not with the font.
                self.look.align = None;
                self.look.first_line = None;
                self.look.white = White::Normal;
            }
            "hr" => space(&mut self.own, 6.0),
            "address" => self.set_italic(true),
            "html" | "body" | "div" | "article" | "aside" | "section" | "nav" | "header"
            | "footer" | "main" | "hgroup" | "form" | "fieldset" | "legend" | "li" | "dt"
            | "figcaption" | "details" | "summary" | "dialog" | "search" | "optgroup" | "tr"
            | "tbody" | "thead" | "tfoot" | "colgroup" | "col" => {}
            "head" | "script" | "style" | "title" | "meta" | "link" | "base" | "template"
            | "noscript" | "xml" | "svg" | "iframe" | "audio" | "video" | "canvas" | "map"
            | "area" | "datalist" | "param" | "source" | "track" | "noembed" | "noframes" => {
                self.own.display = Display::None;
            }
            _ => {
                self.own.display = Inline;
                self.inline_tag(name);
            }
        }
    }

    fn inline_tag(&mut self, name: &str) {
        let line = |kind| Some(Some(Underline { kind, color: None }));
        match name {
            "b" | "strong" => self.set_bold(true),
            "i" | "em" | "cite" | "dfn" | "var" => self.set_italic(true),
            "u" | "ins" => self.underline = line(UnderlineKind::Single),
            "s" | "strike" | "del" => self.strike = Some(true),
            "sub" => self.run().vertical = Some(VerticalPosition::Subscript),
            "sup" => self.run().vertical = Some(VerticalPosition::Superscript),
            "code" | "kbd" | "samp" | "tt" => self.set_mono(),
            "small" => self.set_size(self.parent.size / LINE),
            "big" => self.set_size(self.parent.size * LINE),
            "mark" => self.run().highlight = Some(Highlight::Yellow),
            _ => {}
        }
    }

    /// The attributes that old pages have in the place of styles.
    pub(super) fn attributes(&mut self, element: &Element<'_>) {
        let units = self.units();
        let name = &*element.name;
        for (key, value) in &element.attributes {
            let value = value.trim();
            let size = || {
                let percent = value.strip_suffix('%');
                match percent {
                    Some(share) => share.trim().parse().ok().map(Size::Percent),
                    None => length(value, units).map(Size::Points),
                }
            };
            match &**key {
                "align" => match name {
                    "table" => match &*value.to_ascii_lowercase() {
                        "center" => self.own.is_auto = [false, true, false, true],
                        "right" => self.own.is_auto[3] = true,
                        _ => {}
                    },
                    "img" | "object" | "embed" => match &*value.to_ascii_lowercase() {
                        "left" => self.own.float = Some(false),
                        "right" => self.own.float = Some(true),
                        _ => {}
                    },
                    "hr" | "caption" => {}
                    _ => {
                        if let Some(align) = alignment(value) {
                            self.look.align = Some(align);
                            self.look.tables = Some(align);
                        }
                    }
                },
                "valign" => self.own.vertical = vertical_alignment(value).or(self.own.vertical),
                "width" => self.own.width = size().or(self.own.width),
                "height" => self.own.height = size().or(self.own.height),
                "bgcolor" => self.own.back = old_color(value).or(self.own.back),
                "nowrap" => self.own.no_wrap = true,
                "hidden" if value != "until-found" => self.own.display = Display::None,
                "dir" => match &*value.to_ascii_lowercase() {
                    "rtl" => self.set_direction(true, name),
                    "ltr" => self.set_direction(false, name),
                    _ => {}
                },
                "lang" | "xml:lang" if !value.is_empty() && name != "html" && value.len() < 30 => {
                    self.set_language(value);
                }
                "color" if name == "font" || name == "basefont" => {
                    if let Some(rgb) = old_color(value) {
                        self.set_color((rgb, 1.0));
                    }
                }
                "text" if name == "body" => {
                    if let Some(rgb) = old_color(value) {
                        self.set_color((rgb, 1.0));
                    }
                }
                "face" if name == "font" => self.set_family(value),
                "size" if name == "font" => {
                    if let Some(size) = font_size(value) {
                        self.set_size(size);
                        self.font_size_is_stated = true;
                    }
                }
                "type" if matches!(name, "ul" | "ol" | "li") => {
                    self.look.marker = old_marker(value).or(self.look.marker.take());
                }
                "cellspacing" if name == "table" => {
                    self.own.spacing = length(value, units);
                }
                "clear" if name == "br" => {}
                "noshade" => {}
                _ => {}
            }
        }
    }

    fn set_direction(&mut self, rtl: bool, name: &str) {
        self.look.rtl = Some(rtl);
        if self.kind.counts_lines && name != "table" {
            self.run().right_to_left = Some(rtl);
        }
    }

    fn set_language(&mut self, language: &str) {
        let script = language
            .split(['-', '_'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let run = self.run();
        match &*script {
            "ja" | "zh" | "ko" => run.language_east_asia = Some(language.into()),
            "ar" | "he" | "fa" | "ur" | "yi" | "th" | "hi" => {
                run.language_complex = Some(language.into());
            }
            _ => run.language = Some(language.into()),
        }
    }

    fn set_color(&mut self, (rgb, opacity): Rgba) {
        if opacity <= 0.0 {
            return;
        }
        let rgb = over(rgb, opacity, self.look.behind.unwrap_or([255; 3]));
        // Black is the colour of text anyway, but where it would be white on black.
        let is_usual = self.look.run.color.is_none_or(|color| color == Color::Auto)
            && self.look.behind.is_none();
        self.run().color = Some(if rgb == [0; 3] && is_usual {
            Color::Auto
        } else {
            Color::Rgb(rgb)
        });
    }

    /// The first font of a list that is the name of one.
    fn set_family(&mut self, list: &str) {
        let mut general = None;
        for name in items(list) {
            let name = unquoted(name);
            let name = name.trim();
            if name.is_empty() {
                continue;
            }
            let known = match &*name.to_ascii_lowercase() {
                "serif" | "ui-serif" => "Times New Roman",
                "sans-serif" | "ui-sans-serif" | "system-ui" | "-apple-system"
                | "blinkmacsystemfont" | "ui-rounded" => "Arial",
                "monospace" | "ui-monospace" => "Courier New",
                "cursive" => "Comic Sans MS",
                "fantasy" => "Impact",
                "math" => "Cambria Math",
                "inherit" | "initial" | "unset" | "revert" | "emoji" | "fangsong" => continue,
                // A bold or a narrow cut is no font of its own.
                "google sans text" | "google sans" => "Google Sans",
                _ => {
                    self.set_font(name);
                    return;
                }
            };
            if known == "Google Sans" {
                self.set_font(name);
                return;
            }
            general = general.or(Some(known));
        }
        if let Some(name) = general {
            self.set_font(name);
        }
    }

    /// The declarations from the weakest to the strongest.
    pub(super) fn declarations<'p>(&mut self, pairs: impl Iterator<Item = Pair<'p>> + Clone) {
        // Other lengths are parts of the size of the text.
        for (name, value) in pairs.clone() {
            match name {
                "font-size" => self.font_size(value),
                "font" => self.font(value),
                _ => {}
            }
        }
        for (name, value) in pairs {
            if matches!(value, "inherit" | "initial" | "unset" | "revert") {
                continue;
            }
            self.declaration(name, value);
        }
    }

    fn font_size(&mut self, value: &str) {
        let value = value.trim();
        let parent = self.parent.size;
        let size = match &*value.to_ascii_lowercase() {
            "xx-small" => 7.5,
            "x-small" => 7.5,
            "small" => 10.0,
            "medium" => 12.0,
            "large" => 13.5,
            "x-large" => 18.0,
            "xx-large" => 24.0,
            "xxx-large" => 36.0,
            "smaller" => parent / LINE,
            "larger" => parent * LINE,
            _ => {
                let units = Units {
                    em: parent,
                    root: USUAL_SIZE,
                    whole: parent,
                };
                match length(value, units) {
                    Some(size) if size >= 0.0 => size,
                    _ => return,
                }
            }
        };
        self.set_size(size);
        self.look.is_mono = self.parent.is_mono;
        self.font_size_is_stated = true;
    }

    /// `font: italic bold 12pt/1.5 "Arial", serif`
    fn font(&mut self, value: &str) {
        let mut rest = value.trim();
        while !rest.is_empty() {
            let end = rest
                .find(|char: char| char.is_ascii_whitespace())
                .unwrap_or(rest.len());
            let (word, behind) = (&rest[..end], rest[end..].trim_start());
            let (size, line) = match word.split_once('/') {
                Some((size, line)) => (size, Some(line)),
                None => (word, None),
            };
            let is_size = match number(size) {
                // The weight is a number, too.
                Some((_, unit)) => !unit.is_empty(),
                None => matches!(
                    size,
                    "xx-small"
                        | "x-small"
                        | "small"
                        | "medium"
                        | "large"
                        | "x-large"
                        | "xx-large"
                        | "smaller"
                        | "larger"
                ),
            };
            if is_size {
                self.font_size(size);
                if let Some(line) = line.filter(|line| *line != "normal") {
                    self.line_height(line);
                }
                self.set_family(behind);
                return;
            }
            match word {
                "italic" | "oblique" => self.set_italic(true),
                "small-caps" => self.run().small_caps = Some(true),
                _ => {
                    if let Some(bold) = weight(word) {
                        if word != "normal" {
                            self.set_bold(bold);
                        }
                    }
                }
            }
            rest = behind;
        }
    }

    fn line_height(&mut self, value: &str) {
        let value = value.trim();
        if value == "normal" {
            self.look.line = Some((240, LineRule::Auto));
            return;
        }
        let share = match value.strip_suffix('%') {
            Some(share) => share.trim().parse::<f64>().ok().map(|share| share / 100.0),
            None => plain_number(value),
        };
        let unit = if self.kind.counts_lines { 1.0 } else { LINE };
        if let Some(share) = share {
            if share > 0.0 && share < 100.0 {
                let line = (share / unit * 240.0).round() as i32;
                self.look.line = Some((line.max(1), LineRule::Auto));
            }
        } else if let Some(points) = length(value, self.units()).filter(|points| *points > 0.0) {
            self.look.line = Some((twips(points).max(1), LineRule::AtLeast));
        }
    }

    fn declaration(&mut self, name: &str, value: &str) {
        let small = value.to_ascii_lowercase();
        let small = small.as_str();
        let units = self.units();
        let points = || length(value, units);
        match name {
            "color" => {
                if let Some(color) = color(value) {
                    self.set_color(color);
                }
            }
            "font-family" => self.set_family(value),
            "mso-ascii-font-family" => self.part_font(value, |run| &mut run.font_ascii),
            "mso-hansi-font-family" => self.part_font(value, |run| &mut run.font_high_ansi),
            "mso-fareast-font-family" => self.part_font(value, |run| &mut run.font_east_asia),
            "mso-bidi-font-family" => self.part_font(value, |run| &mut run.font_complex),
            "font-weight" => {
                if let Some(bold) = weight(small) {
                    self.set_bold(bold);
                }
            }
            "mso-bidi-font-weight" => self.run().bold_complex = weight(small),
            "font-style" => match small {
                "normal" => self.set_italic(false),
                _ => self.set_italic(small.starts_with("italic") || small.starts_with("oblique")),
            },
            "mso-bidi-font-style" => self.run().italic_complex = Some(small != "normal"),
            "mso-bidi-font-size" => {
                if let Some(points) = points() {
                    self.run().size_complex = Some(half_points(points));
                }
            }
            "text-decoration" | "text-decoration-line" | "-webkit-text-decoration" => {
                self.decoration(small);
            }
            "text-decoration-style" => {
                let kind = underline_kind(small);
                if let (Some(Some(line)), Some(kind)) = (&mut self.underline, kind) {
                    line.kind = kind;
                }
            }
            "text-decoration-color" | "text-underline-color" => {
                let color = color(value).map(|(rgb, _)| Color::Rgb(rgb));
                if let (Some(Some(line)), Some(color)) = (&mut self.underline, color) {
                    line.color = Some(color);
                }
            }
            "text-underline" => self.word_underline(small),
            "text-transform" => {
                self.look.case = Case::AsIs;
                match small {
                    "uppercase" => self.run().caps = Some(true),
                    "lowercase" => self.look.case = Case::Lower,
                    "capitalize" => self.look.case = Case::Capitals,
                    _ => self.run().caps = Some(false),
                }
            }
            "font-variant" | "font-variant-caps" => {
                let on = small.contains("small-caps");
                if on || small == "normal" {
                    self.run().small_caps = Some(on);
                }
            }
            "letter-spacing" => {
                let spacing = points().map_or(0, twips);
                if spacing != 0 || self.look.run.spacing.is_some() {
                    self.run().spacing = Some(spacing);
                }
            }
            "mso-font-width" => {
                let scale = value.trim_end_matches('%').trim().parse().ok();
                self.run().scale = scale.filter(|scale| (1..=600).contains(scale));
            }
            "mso-font-kerning" => {
                if let Some(points) = points() {
                    self.run().kern = Some(half_points(points));
                }
            }
            "mso-text-raise" => self.run().position = points().map(half_points),
            "mso-ansi-language" => self.run().language = Some(language(value)),
            "mso-fareast-language" => self.run().language_east_asia = Some(language(value)),
            "mso-bidi-language" => self.run().language_complex = Some(language(value)),
            "mso-no-proof" => self.run().no_proof = Some(small == "yes"),
            "mso-highlight" => {
                self.run().highlight = highlight_name(small)
                    .or_else(|| color(value).and_then(|(rgb, _)| highlight_of(rgb)));
            }
            "text-effect" => match small {
                "emboss" => self.run().emboss = Some(true),
                "engrave" => self.run().imprint = Some(true),
                "outline" => self.run().outline = Some(true),
                _ => {}
            },
            "text-shadow" => self.run().shadow = (small == "auto").then_some(true),
            "mso-hide" => self.own.is_hidden_by_word = small == "all",
            "text-emphasis" | "text-emphasis-style" | "-webkit-text-emphasis" => {
                self.run().emphasis = emphasis(small);
            }
            "vertical-align" => self.vertical_align(small),
            "display" => match small.split_ascii_whitespace().next().unwrap_or("") {
                "none" => self.own.display = Display::None,
                "block" | "flex" | "grid" | "list-item" | "table" | "flow-root" | "table-row"
                | "table-cell" | "table-row-group" | "-webkit-box" | "-webkit-flex" => {
                    self.own.display = Display::Block;
                }
                "inline" | "inline-block" | "inline-flex" | "inline-grid" | "contents"
                | "inline-table" | "ruby" | "math" => self.own.display = Display::Inline,
                _ => {}
            },
            "visibility" if matches!(small, "hidden" | "collapse") => {
                self.own.display = Display::None;
            }
            "white-space" | "white-space-collapse" => {
                self.look.white = match small {
                    "pre" | "pre-wrap" | "break-spaces" | "preserve" => White::Pre,
                    "pre-line" | "preserve-breaks" => White::Lines,
                    "nowrap" => {
                        self.own.no_wrap = true;
                        White::Normal
                    }
                    _ => White::Normal,
                };
            }
            "text-align" => {
                if let Some(align) = alignment(small) {
                    self.look.align = Some(align);
                }
            }
            "mso-text-indent-alt" => self.own.hanging = points().map(twips),
            "text-indent" => {
                if let Some(points) = points() {
                    self.look.first_line = Some(twips(points));
                    self.first_line_is_stated = true;
                }
            }
            "line-height" => self.line_height(small),
            "mso-line-height-rule" => {
                if let (Some((_, rule @ LineRule::AtLeast)), "exactly") =
                    (&mut self.look.line, small)
                {
                    *rule = LineRule::Exact;
                }
            }
            "direction" => self.set_direction(small == "rtl", ""),
            "background" | "background-color" => self.background(value),
            "mso-shading" => {
                if let Some((rgb, _)) = color(value) {
                    let fill = Color::Rgb(rgb);
                    self.own.shading = Some(Shading {
                        pattern: ShadingPattern::Clear,
                        color: Color::Auto,
                        fill: if small == "windowtext" {
                            Color::Auto
                        } else {
                            fill
                        },
                    });
                }
            }
            "mso-pattern" => self.pattern(small),
            "z-index" => self.own.is_behind = small.starts_with('-'),
            "width" => self.own.width = size(value, units).or(self.own.width),
            "height" | "min-height" => self.own.height = size(value, units).or(self.own.height),
            "max-width" => {
                if let (Some(Size::Points(own)), Some(Size::Points(most))) =
                    (self.own.width, size(value, units))
                {
                    self.own.width = Some(Size::Points(own.min(most)));
                }
            }
            "float" => {
                self.own.float = match small {
                    "left" | "inline-start" => Some(false),
                    "right" | "inline-end" => Some(true),
                    _ => None,
                };
            }
            "list-style" | "list-style-type" => {
                if let Some(marker) = marker(value) {
                    self.look.marker = Some(marker);
                }
            }
            "border-collapse" => self.look.collapses = small == "collapse",
            "border-spacing" => {
                self.own.spacing = words(value).next().and_then(|word| length(word, units));
            }
            "mso-cellspacing" => self.own.spacing = points(),
            "table-layout" => self.own.is_fixed = small == "fixed",
            "writing-mode" | "layout-flow" | "mso-layout-flow-alt" => {
                self.own.direction = match small {
                    "vertical-rl" | "tb-rl" | "vertical" | "sideways-rl" => {
                        Some(TextDirection::TbRl)
                    }
                    "vertical-lr" => Some(TextDirection::TbLrV),
                    "bottom-to-top" | "sideways-lr" | "bt-lr" => Some(TextDirection::BtLr),
                    "top-to-bottom" => Some(TextDirection::TbRl),
                    "horizontal" | "horizontal-tb" | "lr-tb" => None,
                    "vertical-ideographic" => Some(TextDirection::TbRlV),
                    "horizontal-ideographic" => Some(TextDirection::LrTbV),
                    _ => self.own.direction,
                };
            }
            "page-break-before" | "break-before" => {
                self.own.before = break_kind(small);
            }
            "page-break-after" | "break-after" => match small {
                "avoid" | "avoid-page" => self.own.keep_next = Some(true),
                "auto" => self.own.keep_next = Some(false),
                _ => self.own.after = break_kind(small),
            },
            "page-break-inside" | "break-inside" => {
                self.own.keep_lines = Some(small.starts_with("avoid"));
            }
            "mso-break-type" => self.own.is_section_break = small == "section-break",
            "mso-pagination" => {
                self.own.widow_control = Some(small.contains("widow-orphan"));
                if small.contains("lines-together") {
                    self.own.keep_lines = Some(true);
                }
                self.own.no_line_numbers = small.contains("no-line-numbers");
            }
            "mso-outline-level" => {
                let level = match small {
                    "body-text" => Some(10),
                    _ => small.parse().ok(),
                };
                let level: Option<u8> = level.filter(|level| (1..=10).contains(level));
                self.own.outline_level = level.map(|level| level - 1);
            }
            "mso-add-space" => self.own.is_contextual = Some(small == "auto"),
            "mso-margin-top-alt" | "mso-margin-bottom-alt" => {
                let is_below = name == "mso-margin-bottom-alt";
                self.own.auto_space[usize::from(is_below)] = Some(small == "auto");
                if let Some(space) = points().filter(|_| small != "auto") {
                    // The space that other programs must not show, as the style says it.
                    self.own.margin[if is_below { 2 } else { 0 }] = Some(space);
                }
            }
            "mso-layout-grid-align" | "layout-grid-mode" => {
                self.own.snaps = Some(small != "none" && small != "char");
            }
            "tab-stops" => self.own.tabs = Some(tabs(small, units)),
            "mso-list" => self.word_list(value),
            "mso-element" => {
                self.own.role = small.into();
                let drop = match small {
                    "frame" => None,
                    "dropcap-dropped" => Some(DropCap::Drop),
                    "dropcap-in-margin" => Some(DropCap::Margin),
                    _ => return,
                };
                self.own.frame.get_or_insert_with(Frame::default).drop_cap = drop;
            }
            "mso-special-character" => self.own.special = small.into(),
            "mso-footnote-id" | "mso-endnote-id" => {
                self.own.note = Some(value.into());
            }
            "mso-tab-count" => {
                let count = small.split_ascii_whitespace().next();
                self.own.tab_count = count.and_then(|count| count.parse().ok());
            }
            "mso-symbol-font-family" => {
                self.look.symbols = items(value).next().map(|name| (&*unquoted(name)).into());
            }
            "mso-height-rule" => {
                self.own.is_exact_height = small == "exactly";
                if let Some(frame) = &mut self.own.frame {
                    frame.height_rule = Some(LineRule::Exact);
                }
            }
            "mso-cell-special" => self.own.is_gap = small == "placeholder",
            "mso-spacerun" => self.look.is_space = small == "yes",
            "mso-column-break-before" if small == "always" => {
                self.own.before = Some(BreakKind::Column);
            }
            "overflow" => self.own.hides_rest = small == "hidden",
            "transform" => self.transform(small),
            "mso-yfti-tblheader" => self.own.is_head = small == "yes",
            "caption-side" => self.look.caption_is_below = small == "bottom",
            "page" => self.own.page = (small != "auto").then(|| value.into()),
            _ if name.starts_with("mso-table-") => self.table_position(name, small),
            _ if name.starts_with("mso-element-") => self.frame(&name[12..], small),
            _ => self.sides(name, value),
        }
    }

    fn part_font(&mut self, value: &str, part: impl Fn(&mut RunProps) -> &mut Option<FontRef>) {
        let name = items(value).next().map(unquoted);
        if let Some(name) = name.filter(|name| !name.is_empty()) {
            *part(self.run()) = Some(FontRef::Name((&*name).into()));
        }
    }

    fn decoration(&mut self, value: &str) {
        let mut color_of_line = None;
        let mut kind = None;
        let mut lines = (false, false);
        for word in words(value) {
            match word {
                "underline" => lines.0 = true,
                "line-through" => lines.1 = true,
                "none" | "overline" | "blink" | "solid" | "auto" | "from-font" => {}
                word => match underline_kind(word) {
                    Some(known) => kind = Some(known),
                    None => color_of_line = color(word).map(|(rgb, _)| Color::Rgb(rgb)),
                },
            }
        }
        self.underline = Some(lines.0.then(|| Underline {
            kind: kind.unwrap_or(UnderlineKind::Single),
            color: color_of_line,
        }));
        self.strike = Some(lines.1);
        if lines.1 && kind == Some(UnderlineKind::Double) {
            self.run().double_strike = Some(true);
            self.strike = None;
        }
    }

    /// The underlines of Word. None of them takes away one of an element around.
    fn word_underline(&mut self, value: &str) {
        let kind = words(value).find_map(|word| {
            let name = camel(word);
            UnderlineKind::parse(&name).or_else(|| underline_kind(word))
        });
        let kind = match kind {
            Some(kind) => kind,
            None => match value {
                "wave-heavy" => UnderlineKind::WavyHeavy,
                "wave-double" => UnderlineKind::WavyDouble,
                "dash-heavy" => UnderlineKind::DashedHeavy,
                "dot-dash-heavy" => UnderlineKind::DashDotHeavy,
                "dot-dot-dash-heavy" => UnderlineKind::DashDotDotHeavy,
                _ => return,
            },
        };
        let color = self.underline.flatten().and_then(|line| line.color);
        if kind == UnderlineKind::None {
            self.underline = None;
            self.run().underline = Some(Underline { kind, color: None });
        } else {
            self.underline = Some(Some(Underline { kind, color }));
        }
    }

    fn vertical_align(&mut self, value: &str) {
        let position = match value {
            "sub" => Some(VerticalPosition::Subscript),
            "super" => Some(VerticalPosition::Superscript),
            "baseline" => {
                // Sheets that set the tags back move them by other means.
                if self.parent.run.vertical.is_some() && self.look.run.vertical.is_some() {
                    Some(VerticalPosition::Baseline)
                } else {
                    return;
                }
            }
            _ => None,
        };
        if position.is_some() {
            self.run().vertical = position;
        } else if let Some(points) = length(value, self.units()) {
            if self.own.display == Display::Inline && !value.ends_with('%') {
                self.run().position = Some(half_points(points)).filter(|raise| *raise != 0);
            }
        }
        self.own.vertical = vertical_alignment(value).or(self.own.vertical);
    }

    fn background(&mut self, value: &str) {
        let found = words(value).find_map(color);
        match found {
            Some((_, opacity)) if opacity <= 0.0 => self.no_background(),
            Some((rgb, opacity)) => {
                let below = self.parent.behind.unwrap_or([255; 3]);
                self.own.back = Some(over(rgb, opacity, below));
            }
            None if value == "none" => self.no_background(),
            None => {}
        }
    }

    fn no_background(&mut self) {
        if self.own.back.take().is_some() || self.own.shading.is_some() {
            // The one of the style is not wanted.
            self.own.shading = Some(Shading::fill(Color::Auto));
        }
    }

    /// `mso-pattern: gray-25 auto`
    fn pattern(&mut self, value: &str) {
        let mut words = words(value);
        let name = words.next().unwrap_or("");
        let pattern = match name {
            "solid" => Some(ShadingPattern::Solid),
            _ => name
                .strip_prefix("gray-")
                .and_then(|share| ShadingPattern::parse(&format!("pct{share}")))
                .or_else(|| ShadingPattern::parse(&camel(name))),
        };
        let ink = words.next().and_then(color).map(|(rgb, _)| Color::Rgb(rgb));
        if let Some(pattern) = pattern {
            let fill = self.own.shading.map(|shading| shading.fill);
            self.own.shading = Some(Shading {
                pattern,
                color: ink.unwrap_or(Color::Auto),
                fill: fill.unwrap_or(Color::Auto),
            });
        }
    }

    /// `mso-list: l0 level1 lfo1`
    fn word_list(&mut self, value: &str) {
        if value.eq_ignore_ascii_case("ignore") {
            self.own.special = "ignore".into();
            return;
        }
        let mut words = words(value);
        let (Some(list), Some(level)) = (words.next(), words.next()) else {
            return;
        };
        let level = level
            .to_ascii_lowercase()
            .strip_prefix("level")
            .and_then(|level| level.parse::<u8>().ok());
        if let Some(level) = level.filter(|level| (1..=9).contains(level)) {
            self.own.list = Some(WordList {
                list: list.into(),
                level: level - 1,
                over: words.next().unwrap_or("").into(),
            });
        }
    }

    fn table_position(&mut self, name: &str, value: &str) {
        let units = self.units();
        let position = self.own.position.get_or_insert_with(TablePosition::default);
        let points = length(value, units).map(twips);
        let align = || AnchorAlign::parse(value);
        match &name[10..] {
            "lspace" => position.left_space = points.unwrap_or(0),
            "rspace" => position.right_space = points.unwrap_or(0),
            "tspace" => position.top_space = points.unwrap_or(0),
            "bspace" => position.bottom_space = points.unwrap_or(0),
            "anchor-vertical" => {
                position.vertical_anchor = match value {
                    "paragraph" => Some(VerticalAnchor::Text),
                    _ => VerticalAnchor::parse(value),
                };
            }
            "anchor-horizontal" => {
                position.horizontal_anchor = match value {
                    "column" => Some(HorizontalAnchor::Text),
                    _ => HorizontalAnchor::parse(value),
                };
            }
            "left" => match align() {
                Some(align) => position.x_align = Some(align),
                None => position.x = points,
            },
            "top" => match align() {
                Some(align) => position.y_align = Some(align),
                None => position.y = points,
            },
            _ => {}
        }
    }

    fn frame(&mut self, name: &str, value: &str) {
        let points = length(value, self.units()).map(twips);
        let align = || AnchorAlign::parse(value);
        let frame = self.own.frame.get_or_insert_with(Frame::default);
        match name {
            "dropcap-lines" => frame.lines = value.parse().ok(),
            "frame-width" => frame.width = points,
            "frame-height" => frame.height = points,
            "frame-hspace" => frame.horizontal_space = points,
            "frame-vspace" => frame.vertical_space = points,
            "wrap" => {
                frame.wrap = match value {
                    "no-wrap-beside" | "notbeside" => Some(FrameWrap::NotBeside),
                    _ => FrameWrap::parse(value),
                };
            }
            "anchor-vertical" => {
                frame.vertical_anchor = match value {
                    "paragraph" => Some(VerticalAnchor::Text),
                    _ => VerticalAnchor::parse(value),
                };
            }
            "anchor-horizontal" => {
                frame.horizontal_anchor = match value {
                    "column" => Some(HorizontalAnchor::Text),
                    _ => HorizontalAnchor::parse(value),
                };
            }
            "left" => match align() {
                Some(align) => frame.x_align = Some(align),
                None => frame.x = points,
            },
            "top" => match align() {
                Some(align) => frame.y_align = Some(align),
                None => frame.y = points,
            },
            _ => {}
        }
    }

    /// `rotate(90deg) scaleX(-1)`
    fn transform(&mut self, value: &str) {
        for part in value.split(')') {
            let Some((name, value)) = part.trim().split_once('(') else {
                continue;
            };
            let mut numbers = value.split(',').map(|value| number(value.trim()));
            let first = numbers.next().flatten();
            let second = numbers.next().flatten();
            match (name, first) {
                ("rotate" | "rotatez", Some((value, unit))) => {
                    let degrees = match unit {
                        "turn" => value * 360.0,
                        "rad" => value.to_degrees(),
                        "grad" => value * 0.9,
                        _ => value,
                    };
                    self.own.rotation = (degrees.rem_euclid(360.0) * 60_000.0).round() as i32;
                }
                ("scalex", Some((value, _))) => self.own.flip.0 = value < 0.0,
                ("scaley", Some((value, _))) => self.own.flip.1 = value < 0.0,
                ("scale", Some((value, _))) => {
                    self.own.flip.0 = value < 0.0;
                    self.own.flip.1 = second.map_or(value, |(value, _)| value) < 0.0;
                }
                _ => {}
            }
        }
    }

    /// Margins, paddings and borders, for one side or for all.
    fn sides(&mut self, name: &str, value: &str) {
        let units = self.units();
        let name = name.strip_prefix("-webkit-").unwrap_or(name);
        let (kind, rest) = name.split_once('-').unwrap_or((name, ""));
        match kind {
            "margin" | "padding" => {
                let set = |own: &mut Own, side: usize, value: &str| {
                    let is_auto = value.eq_ignore_ascii_case("auto");
                    let value = length(value, units);
                    if kind == "margin" {
                        own.is_auto[side] = is_auto;
                        own.margin[side] = value.or(own.margin[side]).filter(|_| !is_auto);
                    } else {
                        own.padding[side] =
                            value.filter(|value| *value >= 0.0).or(own.padding[side]);
                    }
                };
                match rest {
                    "" => {
                        let words: Vec<&str> = words(value).take(4).collect();
                        for (side, value) in four(&words).into_iter().enumerate() {
                            if let Some(value) = value {
                                set(&mut self.own, side, value);
                            }
                        }
                    }
                    "inline" | "block" => {
                        let words: Vec<&str> = words(value).take(2).collect();
                        let sides = if rest == "inline" { [3, 1] } else { [0, 2] };
                        for (side, value) in sides.into_iter().zip([words.first(), words.last()]) {
                            if let Some(value) = value {
                                set(&mut self.own, side, value);
                            }
                        }
                    }
                    _ => {
                        if let Some(side) = side_of(rest) {
                            set(&mut self.own, side, value);
                        }
                    }
                }
            }
            "border" => self.border(rest, value, units),
            "mso" if rest == "padding-alt" => {
                let words: Vec<&str> = words(value).take(4).collect();
                self.own.exact_padding =
                    four(&words).map(|word| word.and_then(|word| length(word, units)));
            }
            "mso" => {
                let Some(rest) = rest.strip_prefix("border-") else {
                    return;
                };
                let Some(side) = rest.strip_suffix("-alt").or((rest == "alt").then_some("")) else {
                    if rest == "between" {
                        self.own.between = exact_border(value, units);
                    }
                    return;
                };
                let border = exact_border(value, units);
                match (side, side_of(side)) {
                    ("", _) => self.own.exact = std::array::from_fn(|_| border.clone()),
                    (_, Some(side)) => self.own.exact[side] = border,
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn border(&mut self, rest: &str, value: &str, units: Units) {
        match rest {
            "width" | "style" | "color" => {
                let words: Vec<&str> = words(value).take(4).collect();
                for (side, value) in four(&words).into_iter().enumerate() {
                    if let Some(value) = value {
                        self.own.borders[side].set(rest, value, units);
                    }
                }
            }
            "" => {
                let side = Side::parse(value, units);
                self.own.borders = [side; 4];
                self.own.exact = Default::default();
            }
            _ => {
                let (side, part) = match rest.rsplit_once('-') {
                    Some((side, part @ ("width" | "style" | "color"))) => (side, part),
                    _ => (rest, ""),
                };
                let sides: &[usize] = match side {
                    "inline" => &[1, 3],
                    "block" => &[0, 2],
                    _ => match side_of(side) {
                        Some(0) => &[0],
                        Some(1) => &[1],
                        Some(2) => &[2],
                        Some(_) => &[3],
                        None => return,
                    },
                };
                for side in sides {
                    if part.is_empty() {
                        self.own.borders[*side] = Side::parse(value, units);
                        self.own.exact[*side] = None;
                    } else {
                        self.own.borders[*side].set(part, value, units);
                    }
                }
            }
        }
    }

    /// The end of the work on an element.
    pub(super) fn finish(mut self, name: &str) -> (Look, Own) {
        if let Some(line) = self.underline {
            match line {
                Some(line) => self.run().underline = Some(line),
                // A link without the line that links have.
                None if name == "a" && self.parent.run.underline.is_none() => {
                    self.run().underline = Some(Underline {
                        kind: UnderlineKind::None,
                        color: None,
                    });
                }
                None => {}
            }
        }
        if self.strike == Some(true) {
            self.run().strike = Some(true);
        }
        // Raised text is small in the model, too.
        let vertical = self.look.run.vertical;
        let is_raised = matches!(
            vertical,
            Some(VerticalPosition::Subscript | VerticalPosition::Superscript)
        ) && self.parent.run.vertical.is_none();
        if is_raised && self.font_size_is_stated && self.look.size < self.parent.size {
            self.look.size = self.parent.size;
            let size = (self.parent.run.size, self.parent.run.size_complex);
            let run = self.run();
            (run.size, run.size_complex) = size;
        }
        let is_block = self.own.display == Display::Block;
        if let Some(back) = self.own.back {
            let is_plain = self.look.behind.is_none();
            let is_same = self.look.behind.unwrap_or([255; 3]) == back;
            self.look.behind = (back != [255; 3]).then_some(back);
            if !is_block && !is_same {
                let run = self.run();
                if let Some(highlight) = highlight_of(back)
                    .filter(|known| *known != Highlight::White && *known != Highlight::Black)
                {
                    run.highlight = run.highlight.or(Some(highlight));
                } else if back != [255; 3] || !is_plain {
                    run.highlight = None;
                    run.shading = Some(Shading::fill(Color::Rgb(back)));
                }
            }
        }
        if let (false, Some(shading)) = (is_block, self.own.shading) {
            self.run().highlight = None;
            self.run().shading = Some(shading);
        }
        if !is_block && name != "img" {
            let border = self.border_of(0).filter(Border::is_visible);
            if border.is_some() && self.border_of(1) == border && self.border_of(3) == border {
                self.run().border = border;
            }
        }
        if name == "span" {
            self.look.cut = match (self.own.width, self.own.height) {
                (Some(Size::Points(width)), Some(Size::Points(height))) if self.own.hides_rest => {
                    Some(super::picture::Cut {
                        width,
                        height,
                        float: self.own.float,
                    })
                }
                _ => None,
            };
        }
        (self.look, self.own)
    }

    fn border_of(&self, side: usize) -> Option<Border> {
        self.own.border(side)
    }
}

impl Own {
    /// The space between what is in the element and its edge that no border is in.
    pub(super) fn outer_padding(&self, side: usize) -> f64 {
        // In the pages of Word this space is in the box, and it is also a margin.
        match self.border(side).filter(Border::is_visible) {
            Some(_) => 0.0,
            None if self.exact_padding[side].is_some() => 0.0,
            None => self.padding[side].unwrap_or(0.0),
        }
    }

    /// A border of the element: nothing where it states none.
    pub(super) fn border(&self, side: usize) -> Option<Border> {
        let exact = self.exact[side].clone().filter(|exact| {
            // Word also names the borders it does not want the browsers to show.
            exact.is_visible() || self.borders[side].is_none()
        });
        let mut border = exact.or_else(|| self.borders[side].border())?;
        if border.is_visible() {
            let space = self.exact_padding[side].or(self.padding[side]);
            let space = space.unwrap_or(0.0).round();
            border.space = space.clamp(0.0, 31.0) as u16;
        }
        Some(border)
    }
}

/// Four values for top, right, bottom and left from one to four words.
fn four<'w>(words: &[&'w str]) -> [Option<&'w str>; 4] {
    let get = |index: usize| words.get(index).copied();
    let top = get(0);
    let right = get(1).or(top);
    [top, right, get(2).or(top), get(3).or(right)]
}

fn side_of(name: &str) -> Option<usize> {
    Some(match name {
        "top" | "block-start" | "before" => 0,
        "right" | "inline-end" | "end" => 1,
        "bottom" | "block-end" | "after" => 2,
        "left" | "inline-start" | "start" => 3,
        _ => return None,
    })
}

/// `mso-border-alt: thin-thick-small-gap windowtext 3.0pt`
fn exact_border(value: &str, units: Units) -> Option<Border> {
    let mut border = Border {
        size: 4,
        ..Border::NONE
    };
    for word in words(value) {
        if let Some(points) = length(word, units) {
            border.size = (points * 8.0).round().clamp(0.0, 255.0) as u16;
        } else if let Some(kind) = border_kind(word) {
            border.kind = kind;
        } else if !matches!(word, "windowtext" | "auto") {
            if let Some((rgb, _)) = color(word) {
                border.color = Color::Rgb(rgb);
            }
        }
    }
    Some(border)
}

/// A colour that is seen through on another one.
pub(super) fn over(rgb: [u8; 3], opacity: f32, below: [u8; 3]) -> [u8; 3] {
    std::array::from_fn(|index| {
        let (own, below) = (f32::from(rgb[index]), f32::from(below[index]));
        (own * opacity + below * (1.0 - opacity)).round() as u8
    })
}

/// A name of the styles of the web as the model writes it: `dot-dash` as `dotDash`.
pub(super) fn camel(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut is_next = false;
    for char in name.chars() {
        if char == '-' {
            is_next = true;
        } else if std::mem::take(&mut is_next) {
            out.extend(char.to_uppercase());
        } else {
            out.push(char);
        }
    }
    out
}

fn language(value: &str) -> Str {
    let value = value.trim();
    if value.eq_ignore_ascii_case("x-none") {
        return "x-none".into();
    }
    // `EN-US` is written `en-US`.
    match value.split_once('-') {
        Some((language, land)) if value.len() < 30 => {
            format!("{}-{land}", language.to_ascii_lowercase())
                .as_str()
                .into()
        }
        _ => value
            .chars()
            .take(30)
            .collect::<String>()
            .to_ascii_lowercase()
            .as_str()
            .into(),
    }
}

fn weight(value: &str) -> Option<bool> {
    match value.trim() {
        "bold" | "bolder" => Some(true),
        "normal" | "lighter" => Some(false),
        value => plain_number(value).map(|weight| weight >= 600.0),
    }
}

/// The size of the attribute of `font`.
fn font_size(value: &str) -> Option<f64> {
    let number: i32 = value.trim_start_matches('+').parse().ok()?;
    let index = if value.starts_with(['+', '-']) {
        number.saturating_add(3)
    } else {
        number
    };
    Some(match index {
        ..=1 => 7.5,
        2 => 10.0,
        3 => 12.0,
        4 => 13.5,
        5 => 18.0,
        6 => 24.0,
        _ => 36.0,
    })
}

fn alignment(value: &str) -> Option<Align> {
    Some(match &*value.trim().to_ascii_lowercase() {
        "left" | "-webkit-left" => Align::Left,
        "right" | "-webkit-right" => Align::Right,
        "center" | "middle" | "-webkit-center" | "-moz-center" => Align::Center,
        "justify" | "justify-all" => Align::Justify,
        "start" | "-webkit-auto" | "auto" => Align::Start,
        "end" => Align::End,
        _ => return None,
    })
}

fn vertical_alignment(value: &str) -> Option<VerticalAlign> {
    Some(match &*value.trim().to_ascii_lowercase() {
        "top" | "baseline" | "text-top" => VerticalAlign::Top,
        "middle" | "center" => VerticalAlign::Center,
        "bottom" | "text-bottom" => VerticalAlign::Bottom,
        _ => return None,
    })
}

fn underline_kind(value: &str) -> Option<UnderlineKind> {
    Some(match value {
        "double" => UnderlineKind::Double,
        "dotted" => UnderlineKind::Dotted,
        "dashed" => UnderlineKind::Dash,
        "wavy" => UnderlineKind::Wave,
        "thick" => UnderlineKind::Thick,
        "solid" | "single" => UnderlineKind::Single,
        _ => return None,
    })
}

fn emphasis(value: &str) -> Option<Emphasis> {
    Some(match value {
        "none" => Emphasis::None,
        _ if value.contains("sesame") => Emphasis::Comma,
        _ if value.contains("circle") => Emphasis::Circle,
        _ if value.contains("dot") => Emphasis::Dot,
        _ => return None,
    })
}

fn highlight_name(value: &str) -> Option<Highlight> {
    Highlight::ALL
        .iter()
        .copied()
        .find(|known| known.name().eq_ignore_ascii_case(value))
}

pub(super) fn highlight_of(rgb: [u8; 3]) -> Option<Highlight> {
    Highlight::ALL
        .iter()
        .copied()
        .find(|known| known.rgb() == Some(rgb))
}

fn size(value: &str, units: Units) -> Option<Size> {
    let value = value.trim();
    match value.strip_suffix('%') {
        Some(share) => {
            let share: f64 = share.trim().parse().ok()?;
            (share.is_finite() && share >= 0.0).then_some(Size::Percent(share))
        }
        None => length(value, units)
            .filter(|size| *size >= 0.0)
            .map(Size::Points),
    }
}

fn break_kind(value: &str) -> Option<BreakKind> {
    match value {
        "always" | "page" | "left" | "right" | "recto" | "verso" | "all" => Some(BreakKind::Page),
        "column" => Some(BreakKind::Column),
        _ => None,
    }
}

/// `.5in left dotted 3.0in right lined 6.0in`
fn tabs(value: &str, units: Units) -> Vec<Tab> {
    let mut tabs: Vec<Tab> = Vec::new();
    let mut next = (TabKind::Start, TabLeader::None);
    for word in words(value) {
        if let Some((count, unit)) = word.strip_prefix("list").and_then(number) {
            // `list .5in` without the space.
            let _ = (count, unit);
            continue;
        }
        match word {
            "left" | "list" => next.0 = TabKind::Start,
            "center" => next.0 = TabKind::Center,
            "right" => next.0 = TabKind::End,
            "decimal" => next.0 = TabKind::Decimal,
            "bar" => next.0 = TabKind::Bar,
            "clear" => next.0 = TabKind::Clear,
            "dotted" => next.1 = TabLeader::Dot,
            "dashed" => next.1 = TabLeader::Hyphen,
            "lined" => next.1 = TabLeader::Underscore,
            "thick" => next.1 = TabLeader::Heavy,
            "middot" => next.1 = TabLeader::MiddleDot,
            _ => {
                if let (Some(points), true) = (length(word, units), tabs.len() < 64) {
                    let position = twips(points);
                    tabs.retain(|tab| tab.position != position);
                    tabs.push(Tab {
                        position,
                        kind: next.0,
                        leader: next.1,
                    });
                }
                next = (TabKind::Start, TabLeader::None);
            }
        }
    }
    tabs.sort_by_key(|tab| tab.position);
    tabs
}

/// The marker of the attribute `type`.
fn old_marker(value: &str) -> Option<Marker> {
    Some(match value {
        "1" => Marker::Number(NumberFormat::Decimal),
        "a" => Marker::Number(NumberFormat::LowerLetter),
        "A" => Marker::Number(NumberFormat::UpperLetter),
        "i" => Marker::Number(NumberFormat::LowerRoman),
        "I" => Marker::Number(NumberFormat::UpperRoman),
        _ => return marker(value),
    })
}

/// The marker in `list-style` or `list-style-type`.
pub(super) fn marker(value: &str) -> Option<Marker> {
    use NumberFormat::{
        AiueoFullWidth, ArabicAbjad, ChineseCountingThousand, Chosung, Decimal, DecimalZero,
        Ganada, Hebrew1, HindiNumbers, IdeographDigital, IdeographTraditional, IdeographZodiac,
        IrohaFullWidth, JapaneseCounting, JapaneseLegal, KoreanCounting, LowerLetter, LowerRoman,
        ThaiNumbers, UpperLetter, UpperRoman,
    };
    for word in words(value) {
        if word.starts_with(['"', '\'']) {
            return Some(Marker::Text((&*unquoted(word)).into()));
        }
        let word = word.to_ascii_lowercase();
        return Some(match &*word {
            "none" => Marker::None,
            "disc" => Marker::Bullet("\u{F0B7}", "Symbol"),
            "circle" => Marker::Bullet("o", "Courier New"),
            "square" => Marker::Bullet("\u{F0A7}", "Wingdings"),
            "disclosure-closed" => Marker::Text("\u{25B8} ".into()),
            "disclosure-open" => Marker::Text("\u{25BE} ".into()),
            "decimal" | "arabic-numbers" => Marker::Number(Decimal),
            "decimal-leading-zero" => Marker::Number(DecimalZero),
            "lower-alpha" | "lower-latin" => Marker::Number(LowerLetter),
            "upper-alpha" | "upper-latin" => Marker::Number(UpperLetter),
            "lower-roman" => Marker::Number(LowerRoman),
            "upper-roman" => Marker::Number(UpperRoman),
            "hebrew" => Marker::Number(Hebrew1),
            "arabic-indic" => Marker::Number(ArabicAbjad),
            "thai" => Marker::Number(ThaiNumbers),
            "hindi" | "devanagari" => Marker::Number(HindiNumbers),
            "cjk-decimal" => Marker::Number(IdeographDigital),
            "cjk-ideographic" | "trad-chinese-informal" | "simp-chinese-informal" => {
                Marker::Number(ChineseCountingThousand)
            }
            "japanese-informal" => Marker::Number(JapaneseCounting),
            "japanese-formal" => Marker::Number(JapaneseLegal),
            "katakana" | "hiragana" => Marker::Number(AiueoFullWidth),
            "katakana-iroha" | "hiragana-iroha" => Marker::Number(IrohaFullWidth),
            "hangul" => Marker::Number(Ganada),
            "hangul-consonant" => Marker::Number(Chosung),
            "korean-hangul-formal" => Marker::Number(KoreanCounting),
            "cjk-earthly-branch" => Marker::Number(IdeographZodiac),
            "cjk-heavenly-stem" => Marker::Number(IdeographTraditional),
            _ => continue,
        });
    }
    None
}
