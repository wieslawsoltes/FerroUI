//! Outlines: the titles of slides and the points below them, from plain text, from RTF and from the
//! headings of a Word document, and written as RTF or plain text.

use super::Presentation;
use ferroui_drawingml::text::TextBody;
use ferroui_openxml::{rel, Element, Error, Ns, Package, Result};
use rustc_hash::FxHashMap;
use std::fmt::Write;

/// How deep an outline goes: a title, and nine levels of points.
const LEVELS: usize = 10;
/// How many slides a file may make. A long text is hardly an outline.
const MAX_SLIDES: usize = 5_000;
/// How many elements of a document may be in each other.
const MAX_DEPTH: usize = 64;

/// A slide of an outline.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutlineSlide {
    pub title: String,
    /// The points, each with as many tabs before it as its level is deep.
    pub points: Vec<String>,
}

/// The titles and the points of slides.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outline {
    pub slides: Vec<OutlineSlide>,
}

/// The text of a list, where each paragraph begins with as many tabs as its level is deep.
pub(crate) fn outline_of(body: &TextBody) -> String {
    let lines = body.paragraphs.iter().map(|paragraph| {
        let level = usize::from(paragraph.properties.level.unwrap_or(0));
        format!("{}{}", "\t".repeat(level), paragraph.text())
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// A paragraph of a file, with its level when it is a heading.
type Line = (Option<usize>, String);

impl Outline {
    /// Reads an outline from a file with text, in RTF or from a Word document. In plain text, a line
    /// without a tab is the title of a slide, and the tabs before others are their levels. In the
    /// other files the headings are the outline; when there are none, they are read like plain text.
    pub fn read(data: &[u8]) -> Result<Self> {
        let lines = if data.starts_with(b"PK") {
            word_lines(data)?
        } else if data.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
            return Err(Error::CompoundFile);
        } else if data.starts_with(b"{\\rtf") {
            RtfReader::new(data).read()
        } else {
            plain_text(data).lines().map(|line| (None, line.to_owned())).collect()
        };
        Self::of_lines(&lines)
    }

    fn of_lines(lines: &[Line]) -> Result<Self> {
        let is_blank = |text: &str| text.trim().is_empty();
        let highest = lines.iter().filter(|(_, text)| !is_blank(text)).filter_map(|(level, _)| *level).min();
        let mut slides: Vec<OutlineSlide> = Vec::new();
        for (level, text) in lines.iter().filter(|(_, text)| !is_blank(text)) {
            let level = match (highest, level) {
                (Some(highest), Some(level)) => level - highest,
                // Text between headings is no part of an outline.
                (Some(_), None) => continue,
                (None, _) => text.len() - text.trim_start_matches('\t').len(),
            };
            let level = level.min(LEVELS - 1);
            let text = text.trim();
            if level == 0 || slides.is_empty() {
                if slides.len() == MAX_SLIDES {
                    return Err(Error::Limit("the slides of an outline"));
                }
                slides.push(OutlineSlide::default());
            }
            let Some(slide) = slides.last_mut() else { continue };
            if level == 0 {
                slide.title = text.to_owned();
            } else {
                slide.points.push(format!("{}{text}", "\t".repeat(level - 1)));
            }
        }
        Ok(Self { slides })
    }

    /// The outline of a presentation: the texts in the placeholders of its slides.
    pub fn of(presentation: &Presentation) -> Self {
        let slides = (0..presentation.slide_count()).map(|index| {
            let mut slide = OutlineSlide::default();
            for shape in &presentation.slide(index).shapes {
                let (Some(placeholder), Some(text)) = (&shape.placeholder, &shape.text) else { continue };
                if placeholder.kind.is_title() {
                    slide.title = text.text();
                } else if placeholder.kind.is_body() && !text.is_empty() {
                    slide.points.extend(outline_of(text).split('\n').map(str::to_owned));
                }
            }
            slide
        });
        Self { slides: slides.collect() }
    }

    /// The lines of all slides with their levels. What is in one paragraph is in one line.
    fn lines(&self) -> impl Iterator<Item = (usize, &str)> {
        self.slides.iter().flat_map(|slide| {
            let points = slide.points.iter().map(|point| {
                let text = point.trim_start_matches('\t');
                ((point.len() - text.len() + 1).min(LEVELS - 1), text)
            });
            std::iter::once((0, slide.title.as_str())).chain(points)
        })
    }

    /// The outline as plain text, which [`Outline::read`] reads again.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for (level, text) in self.lines() {
            let text = text.replace(['\n', '\u{B}', '\t'], " ");
            let _ = writeln!(out, "{}{text}", "\t".repeat(level));
        }
        out
    }

    /// The outline as RTF, with a heading for each line.
    pub fn to_rtf(&self) -> String {
        let mut out =
            String::from("{\\rtf1\\ansi\\ansicpg1252\\deff0\\uc1{\\fonttbl{\\f0\\fswiss Arial;}}\n{\\stylesheet");
        // Word has nine headings.
        let form = |level: usize| {
            let size = [32, 28, 24][level.min(2)];
            format!("\\s{}\\outlinelevel{level}\\li{}\\f0\\fs{size}", level + 1, level * 360)
        };
        for level in 0..LEVELS - 1 {
            let _ = write!(out, "{{{} heading {};}}", form(level), level + 1);
        }
        out.push_str("}\n");
        for (level, text) in self.lines() {
            let _ = write!(out, "\\pard{} ", form(level.min(LEVELS - 2)));
            for character in text.chars() {
                match character {
                    '\\' | '{' | '}' => out.extend(['\\', character]),
                    '\t' => out.push_str("\\tab "),
                    '\n' | '\u{B}' => out.push_str("\\line "),
                    ' '..='~' => out.push(character),
                    _ => {
                        for unit in character.encode_utf16(&mut [0; 2]) {
                            // The number has a sign, and the question mark is for readers without Unicode.
                            let _ = write!(out, "\\u{}?", *unit as i16);
                        }
                    }
                }
            }
            out.push_str("\\par\n");
        }
        out.push('}');
        out
    }
}

/// A character of the code page 1252.
fn latin(byte: u8) -> char {
    const UPPER: [u16; 32] = [
        0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D,
        0x017D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A,
        0x0153, 0x9D, 0x017E, 0x0178,
    ];
    let code = match byte {
        0x80..=0x9F => u32::from(UPPER[usize::from(byte - 0x80)]),
        _ => u32::from(byte),
    };
    char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER)
}

/// Text in UTF-8, in UTF-16 with its mark, or else in the code page of Windows.
fn plain_text(data: &[u8]) -> String {
    let units = |rest: &[u8], of: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.as_chunks().0.iter().map(|pair| of(*pair)).collect();
        String::from_utf16_lossy(&units)
    };
    match data {
        [0xFF, 0xFE, rest @ ..] => units(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => units(rest, u16::from_be_bytes),
        _ => {
            let data = data.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(data);
            let text = std::str::from_utf8(data).map(str::to_owned);
            text.unwrap_or_else(|_| data.iter().map(|byte| latin(*byte)).collect())
        }
    }
    .replace('\r', "\n")
}

/// The level of the outline that properties of a paragraph give. Nine stands for none.
fn level_in(properties: &Element) -> Option<usize> {
    properties.child_val(Ns::W, "outlineLvl")?.parse().ok()
}

/// The levels of the styles of a document, each of which has what the one it is based on has.
fn style_levels(styles: &Element) -> FxHashMap<&str, usize> {
    let all: FxHashMap<&str, &Element> = styles
        .children_named(Ns::W, "style")
        .filter_map(|style| Some((style.attr_ns(Ns::W, "styleId")?, style)))
        .collect();
    let level = |id: &str| {
        let mut style = *all.get(id)?;
        for _ in 0..MAX_DEPTH {
            if let Some(level) = style.child(Ns::W, "pPr").and_then(level_in) {
                return Some(level);
            }
            style = all.get(style.child_val(Ns::W, "basedOn")?)?;
        }
        None
    };
    all.keys().filter_map(|id| Some((*id, level(id)?))).collect()
}

/// The paragraphs of a Word document.
fn word_lines(data: &[u8]) -> Result<Vec<Line>> {
    let package = Package::open(data)?;
    let uri = package.main_document().ok_or_else(|| Error::MissingPart("/word/document.xml".into()))?;
    let part = |uri: &str| package.part(uri).ok_or_else(|| Error::MissingPart(uri.into()))?.element();
    let document = part(&uri)?;
    let body = document.child(Ns::W, "body").ok_or_else(|| Error::MissingPart(uri.clone()))?;
    let styles = package.related(&uri, rel::STYLE_DEFINITIONS).and_then(|uri| part(&uri).ok()).unwrap_or_default();
    let levels = style_levels(&styles);
    let mut lines = Vec::new();
    add_paragraphs(body, &levels, MAX_DEPTH, &mut lines);
    Ok(lines)
}

fn add_paragraphs(parent: &Element, levels: &FxHashMap<&str, usize>, depth: usize, lines: &mut Vec<Line>) {
    for element in parent.elements().filter(|element| element.ns == Ns::W) {
        if &*element.local == "p" {
            let properties = element.child(Ns::W, "pPr");
            let style = properties.and_then(|properties| properties.child_val(Ns::W, "pStyle"));
            let level = properties.and_then(level_in).or_else(|| levels.get(style?).copied());
            let mut text = String::new();
            add_text(element, MAX_DEPTH, &mut text);
            lines.push((level.filter(|level| *level < LEVELS - 1), text));
        } else if depth > 0 {
            add_paragraphs(element, levels, depth - 1, lines);
        }
    }
}

/// The text of a paragraph, without what was deleted and what is not seen.
fn add_text(parent: &Element, depth: usize, out: &mut String) {
    for element in parent.elements().filter(|element| element.ns == Ns::W) {
        match &*element.local {
            "t" => out.push_str(&element.text()),
            "tab" | "ptab" => out.push('\t'),
            "br" if matches!(element.attr_ns(Ns::W, "type"), Some("page" | "column")) => {}
            "br" | "cr" => out.push('\u{B}'),
            "noBreakHyphen" => out.push('\u{2011}'),
            "pPr" | "rPr" | "del" | "moveFrom" | "delText" | "instrText" | "drawing" | "pict" | "object" => {}
            "r" if element
                .path(Ns::W, &["rPr", "vanish"])
                .is_some_and(|hidden| !matches!(hidden.attr_ns(Ns::W, "val"), Some("0" | "false" | "off"))) => {}
            _ if depth > 0 => add_text(element, depth - 1, out),
            _ => {}
        }
    }
}

/// What a group of RTF has, which ends with the group.
#[derive(Clone, Copy, Default)]
struct RtfState {
    level: Option<usize>,
    style: i32,
    /// How many characters follow the number of a character in Unicode, for readers without it.
    fallback: usize,
    is_hidden: bool,
    /// Nothing in the group is text of the document.
    is_skipped: bool,
    is_style: bool,
}

/// Reads the paragraphs of RTF with their levels, and nothing else.
struct RtfReader<'a> {
    data: &'a [u8],
    at: usize,
    state: RtfState,
    groups: Vec<RtfState>,
    styles: FxHashMap<i32, usize>,
    units: Vec<u16>,
    lines: Vec<Line>,
    /// The characters that are left out behind a character in Unicode.
    left_out: usize,
}

/// The groups with something other than the text of the document.
const RTF_OTHERS: [&str; 20] = [
    "fonttbl",
    "colortbl",
    "info",
    "pict",
    "object",
    "header",
    "headerl",
    "headerr",
    "headerf",
    "footer",
    "footerl",
    "footerr",
    "footerf",
    "footnote",
    "annotation",
    "fldinst",
    "listtable",
    "listoverridetable",
    "revtbl",
    "nonshppict",
];

impl<'a> RtfReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        let state = RtfState { fallback: 1, ..RtfState::default() };
        let (groups, styles, units, lines) = Default::default();
        Self { data, at: 0, state, groups, styles, units, lines, left_out: 0 }
    }

    fn read(mut self) -> Vec<Line> {
        while let Some(byte) = self.next() {
            match byte {
                b'{' => {
                    self.groups.push(self.state);
                    self.left_out = 0;
                }
                b'}' => {
                    if self.state.is_style {
                        self.end_style();
                    }
                    self.left_out = 0;
                    // The end of the document; what follows is none of it.
                    let Some(state) = self.groups.pop() else { break };
                    self.state = state;
                }
                b'\\' => self.control(),
                b'\r' | b'\n' => {}
                _ => self.put(latin(byte)),
            }
        }
        if !self.units.is_empty() {
            self.end_paragraph();
        }
        self.lines
    }

    fn next(&mut self) -> Option<u8> {
        let byte = self.data.get(self.at).copied();
        self.at += 1;
        byte
    }

    fn put(&mut self, character: char) {
        if self.left_out > 0 {
            self.left_out -= 1;
        } else if !self.state.is_skipped && !self.state.is_hidden {
            self.units.extend_from_slice(character.encode_utf16(&mut [0; 2]));
        }
    }

    fn control(&mut self) {
        let Some(byte) = self.next() else { return };
        if !byte.is_ascii_alphabetic() {
            match byte {
                b'\'' => {
                    let digit = |byte: Option<u8>| char::from(byte.unwrap_or(b'?')).to_digit(16);
                    let code = digit(self.next()).zip(digit(self.next())).map(|(one, two)| (one * 16 + two) as u8);
                    self.put(code.map_or('?', latin));
                }
                b'~' => self.put('\u{A0}'),
                b'_' => self.put('\u{2011}'),
                b'*' => self.state.is_skipped = true,
                b'\\' | b'{' | b'}' => self.put(char::from(byte)),
                b'\r' | b'\n' => self.end_paragraph(),
                _ => {}
            }
            return;
        }
        let start = self.at - 1;
        let data = self.data;
        let length =
            |from: usize, is_part: fn(&u8) -> bool| data[from..].iter().take_while(|byte| is_part(byte)).count();
        let end = start + length(start, u8::is_ascii_alphabetic);
        let digits = end + usize::from(data.get(end) == Some(&b'-'));
        let number_end = digits + length(digits, u8::is_ascii_digit);
        let word = std::str::from_utf8(&data[start..end]).unwrap_or_default();
        let number = (number_end > digits)
            .then(|| std::str::from_utf8(&data[end..number_end]).ok()?.parse::<i32>().ok())
            .flatten();
        self.at = if number_end > digits { number_end } else { end };
        if data.get(self.at) == Some(&b' ') {
            self.at += 1;
        }
        self.word(word, number);
    }

    fn word(&mut self, word: &str, number: Option<i32>) {
        match word {
            "par" | "sect" | "cell" | "row" => self.end_paragraph(),
            "pard" => (self.state.level, self.state.style) = (None, 0),
            "s" => self.state.style = number.unwrap_or(0),
            "outlinelevel" => self.state.level = number.and_then(|number| usize::try_from(number).ok()),
            "plain" => self.state.is_hidden = false,
            "v" => self.state.is_hidden = number != Some(0),
            "uc" => self.state.fallback = number.and_then(|number| usize::try_from(number).ok()).unwrap_or(1),
            "u" => {
                if !self.state.is_skipped && !self.state.is_hidden {
                    self.units.extend(number.map(|number| number as u16));
                }
                self.left_out = self.state.fallback;
            }
            "bin" => {
                self.at = self.at.saturating_add(number.and_then(|number| usize::try_from(number).ok()).unwrap_or(0))
            }
            "tab" => self.put('\t'),
            "line" => self.put('\u{B}'),
            "emdash" => self.put('—'),
            "endash" => self.put('–'),
            "bullet" => self.put('•'),
            "lquote" => self.put('‘'),
            "rquote" => self.put('’'),
            "ldblquote" => self.put('“'),
            "rdblquote" => self.put('”'),
            "stylesheet" => self.state.is_style = true,
            _ if RTF_OTHERS.contains(&word) => self.state.is_skipped = true,
            _ => {}
        }
    }

    /// A style has its name as its text, and the name of a heading has its level.
    fn end_style(&mut self) {
        let name = String::from_utf16_lossy(&std::mem::take(&mut self.units)).trim().to_ascii_lowercase();
        let of_name = || name.strip_prefix("heading ")?.trim_end_matches(';').parse::<usize>().ok()?.checked_sub(1);
        if let Some(level) = self.state.level.or_else(of_name) {
            self.styles.insert(self.state.style, level);
        }
    }

    fn end_paragraph(&mut self) {
        if self.state.is_skipped || self.state.is_style {
            return;
        }
        let level = self.state.level.or_else(|| self.styles.get(&self.state.style).copied());
        let text = String::from_utf16_lossy(&std::mem::take(&mut self.units));
        self.lines.push((level.filter(|level| *level < LEVELS - 1), text));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slide(title: &str, points: &[&str]) -> OutlineSlide {
        OutlineSlide { title: title.into(), points: points.iter().map(|point| (*point).to_owned()).collect() }
    }

    #[test]
    fn tabs_of_plain_text_are_levels() {
        let text = "One\r\n\tfirst\r\n\t\tdeeper\r\n\r\nTwo\r\n";
        let slides = [slide("One", &["first", "\tdeeper"]), slide("Two", &[])];
        assert_eq!(Outline::read(text.as_bytes()).unwrap().slides, slides);
        let wide: Vec<u8> = [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(Outline::read(&wide).unwrap().slides, slides);
        // What is before the first title has a slide without one.
        assert_eq!(Outline::read(b"\tcaf\xE9 \x96").unwrap().slides, [slide("", &["café –"])]);
        assert!(Outline::read(b" \n\t\n").unwrap().slides.is_empty());
        assert!(matches!(Outline::read("a\n".repeat(MAX_SLIDES + 1).as_bytes()), Err(Error::Limit(_))));
        assert!(matches!(Outline::read(&[0xD0, 0xCF, 0x11, 0xE0]), Err(Error::CompoundFile)));
    }

    #[test]
    fn rtf_has_headings_or_tabs() {
        let rtf = br"{\rtf1\ansi{\fonttbl{\f0 Arial;}}{\stylesheet{\s0 Normal;}{\s3\b heading 2;}{\*\cs9 x;}{\s7\outlinelevel2 Deep;}}
{\info{\title No}}\pard\s3 A {\b title} \u8364?\'e9\par\pard Some text\par\pard\s7 Point \{1\}\line two{\v hidden}\par
\pard\outlinelevel1 Last\emdash\uc2\u-10179??\u-8704??\par{\*\unknown gone}}";
        let slides = [slide("A title €é", &["Point {1}\u{B}two"]), slide("Last—😀", &[])];
        assert_eq!(Outline::read(rtf).unwrap().slides, slides);
        let plain = br"{\rtf1 One\par\tab Point\par}";
        assert_eq!(Outline::read(plain).unwrap().slides, [slide("One", &["Point"])]);
        // A file that ends too soon, or that has more ends than beginnings.
        for cut in 0..rtf.len() {
            let _ = RtfReader::new(&rtf[..cut]).read();
        }
        assert_eq!(Outline::read(br"{\rtf1 One}}} Two").unwrap().slides, [slide("One", &[])]);
        assert!(Outline::read(br"{\rtf1\bin99999999 a").unwrap().slides.is_empty());
    }

    #[test]
    fn an_outline_is_written_and_read_again() {
        let own = Outline {
            slides: vec![
                slide("Plans {2027} \\ 😀", &["été", "\tdeeper", "\t\t\tdeepest"]),
                slide("No points", &[]),
                slide("Last", &["A"]),
            ],
        };
        assert_eq!(Outline::read(own.to_rtf().as_bytes()).unwrap(), own);
        assert_eq!(Outline::read(own.to_text().as_bytes()).unwrap(), own);
    }

    /// A Word document with these paragraphs.
    fn document(body: &str) -> Vec<u8> {
        let word = |name: &str, content: &str| {
            let ns = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
            format!(r#"<w:{name} xmlns:w="{ns}">{content}</w:{name}>"#).into_bytes()
        };
        let styles = r#"<w:style w:type="paragraph" w:styleId="H1"><w:pPr><w:outlineLvl w:val="0"/></w:pPr></w:style>
            <w:style w:type="paragraph" w:styleId="H2"><w:pPr><w:outlineLvl w:val="1"/></w:pPr></w:style>
            <w:style w:type="paragraph" w:styleId="Own"><w:basedOn w:val="H2"/></w:style>
            <w:style w:type="paragraph" w:styleId="Round"><w:basedOn w:val="Round"/></w:style>"#;
        let mut package = Package::new();
        let content_type = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
        package.add_part("/word/document.xml", content_type, word("document", &format!("<w:body>{body}</w:body>")));
        package.rels_mut("/").add(rel::OFFICE_DOCUMENT, "word/document.xml", false);
        package.add_part("/word/styles.xml", "application/xml", word("styles", styles));
        package.rels_mut("/word/document.xml").add(rel::STYLE_DEFINITIONS, "styles.xml", false);
        package.save().unwrap()
    }

    #[test]
    fn headings_of_a_word_document_are_slides() {
        let p = |style: &str, runs: &str| format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr>{runs}</w:p>"#);
        let body = [
            p("H1", "<w:r><w:t>First</w:t></w:r><w:del><w:r><w:delText>gone</w:delText></w:r></w:del>"),
            p("Round", "<w:r><w:t>Text that is no heading</w:t></w:r>"),
            format!(
                "<w:tbl><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>",
                p("Own", "<w:r><w:t>Point</w:t><w:br/><w:t>on</w:t></w:r>")
            ),
            p("H1", "<w:ins><w:r><w:t>Second</w:t></w:r></w:ins><w:r><w:rPr><w:vanish/></w:rPr><w:t>x</w:t></w:r>"),
        ];
        let read = Outline::read(&document(&body.concat())).unwrap();
        assert_eq!(read.slides, [slide("First", &["Point\u{B}on"]), slide("Second", &[])]);
        let plain = "<w:p><w:r><w:t>One</w:t></w:r></w:p><w:p><w:r><w:tab/><w:t>Point</w:t></w:r></w:p>";
        assert_eq!(Outline::read(&document(plain)).unwrap().slides, [slide("One", &["Point"])]);
        assert!(Outline::read(b"PK nothing").is_err());
    }
}
