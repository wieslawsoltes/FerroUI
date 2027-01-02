//! The layout of a text body: where its lines and bullets are, and where a caret goes.

use super::{
    Autofit, BodyProperties, Bullet, BulletFont, BulletSize, CharacterProperties, Field, ListStyle, ObjectInput,
    Paragraph, ParagraphProperties, RunContent, TabAlignment, TextAlignment, TextAnchor, TextBody, TextCaps,
    TextObject, TextObjects, TextOverflow, TextPosition, TextRange, TextSpacing, VerticalText, WarpReference,
};
use crate::theme::FontScheme;
use ferroui_document_text::{
    Alignment, Caps, FontSpec, ItemKind, Line, LineEnd, LineOptions, ParagraphSource, Run as TextRun,
    RunContent as TextRunContent, RunStyle, ShapedParagraph, TabAlign, TabStop, TextContext, TextStyle,
};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_openxml::units::emu_to_pixels;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

/// How far lines are from each other, for letters of size 1: the same for all fonts. Measured in
/// pictures that PowerPoint made, and in the heights of shapes that fit their text.
const LINE_HEIGHT: f64 = 1.2;

/// The part of what wider lines add that is below the letters, measured there too.
const MORE_BELOW: f64 = 0.3;

/// Pixels in a hundredth of a point.
const PIXELS: f64 = 96.0 / 7_200.0;
/// The size of raised and lowered text, of its full size.
const SCRIPT_SIZE: f64 = 2.0 / 3.0;
/// A width that no line reaches.
const UNLIMITED: f64 = 1e6;
/// How much longer than its room a line can be in a shape that has the size of its text.
const SLACK: f64 = 0.01;

/// Whether a character is one of a font for symbols, which are in the private use area.
fn is_symbol(character: char) -> bool {
    ('\u{F000}'..='\u{F0FF}').contains(&character)
}

fn is_symbol_unit(unit: u16) -> bool {
    (0xF000..=0xF0FF).contains(&unit)
}

/// How much smaller a text is than it says, to fit into its shape. Both values are thousandths of a
/// percent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FitStep {
    pub font_scale: i32,
    pub line_reduction: i32,
}

impl Default for FitStep {
    fn default() -> Self {
        Self::FULL
    }
}

impl FitStep {
    pub const FULL: Self = Self { font_scale: 100_000, line_reduction: 0 };

    /// The steps of a body text, from the full size to the smallest one.
    pub fn steps() -> impl ExactSizeIterator<Item = Self> + Clone {
        const STEPS: [(i32, i32); 13] = [
            (100_000, 0),
            (100_000, 10_000),
            (92_500, 10_000),
            (92_500, 20_000),
            (85_000, 20_000),
            (77_500, 20_000),
            (70_000, 20_000),
            (62_500, 20_000),
            (55_000, 20_000),
            (47_500, 20_000),
            (40_000, 20_000),
            (32_500, 20_000),
            (25_000, 20_000),
        ];
        STEPS
            .iter()
            .map(|(font_scale, line_reduction)| Self { font_scale: *font_scale, line_reduction: *line_reduction })
    }

    pub fn autofit(self) -> Autofit {
        Autofit::Shrink { font_scale: self.font_scale, line_reduction: self.line_reduction }
    }
}

/// A text to lay out.
#[derive(Clone, Copy)]
pub struct TextInput<'a> {
    pub body: &'a TextBody,
    /// The properties of the body with everything it inherits.
    pub properties: &'a BodyProperties,
    /// What the levels inherit beside the list style of the body itself.
    pub styles: &'a ListStyle,
    pub fonts: &'a FontScheme,
    /// The rectangle for the text in the shape, its margins included.
    pub area: Rect,
    /// The text of a field that is not the one that was saved, such as the number of the slide.
    pub field: &'a dyn Fn(&Field) -> Option<String>,
}

/// A paragraph with everything it inherits.
pub struct LaidParagraph {
    pub shaped: ShapedParagraph,
    pub properties: ParagraphProperties,
    /// The properties of each run of `shaped`, which are those of the document in their order.
    pub runs: Vec<Arc<CharacterProperties>>,
    pub bullet: Option<LaidBullet>,
    /// The sizes of the characters in pixels, each with the end of its run. An object has none.
    sizes: Vec<(usize, f64)>,
    /// The objects in the text, with the indices of their runs.
    objects: Vec<(usize, Rc<dyn TextObject>)>,
    /// The offsets in the document and on the screen where they differ: a field shows another text
    /// than the one it was saved with.
    fields: Vec<FieldSpan>,
}

#[derive(Clone, Debug)]
struct FieldSpan {
    saved: Range<usize>,
    shown: Range<usize>,
}

/// What stands in front of a paragraph.
pub struct LaidBullet {
    /// The text of the bullet; `None` for a picture.
    pub text: Option<(ShapedParagraph, Line)>,
    /// The left edge and the size.
    pub x: f64,
    pub width: f64,
    pub size: f64,
    /// The properties of the text it takes its look from.
    pub characters: Arc<CharacterProperties>,
}

/// An object in a text, and where it is.
#[derive(Clone)]
pub struct LaidObject {
    pub position: TextPosition,
    pub object: Rc<dyn TextObject>,
    /// Its left edge on the baseline, in the coordinates of the text.
    pub origin: Point,
}

impl LaidParagraph {
    /// The room above and below the baseline of a line. Lines are as far from each other as the
    /// size of their letters asks, whatever the font wants: only where the baseline is between
    /// them comes from the font.
    fn room(&self, line: &Line) -> (f64, f64) {
        let (start, end) = (line.start as usize, line.end as usize);
        let mut from = 0;
        let mut size: f64 = 0.0;
        let mut objects: Option<(f64, f64)> = None;
        for (run, &(to, own)) in self.sizes.iter().enumerate() {
            let is_on_line = if start == end { from <= start && start <= to } else { from < end && start < to };
            from = to;
            if !is_on_line {
                continue;
            }
            size = size.max(own);
            if let Some((_, object)) = self.objects.iter().find(|(index, _)| *index == run) {
                let room = object.room();
                let (above, below) = objects.unwrap_or_default();
                objects = Some((above.max(room.ascent), below.max(room.descent)));
            }
        }
        let (above, below) = (f64::from(line.ascent), f64::from(line.descent));
        let part = if objects.is_some() || above + below <= 0.0 { 0.22 } else { below / (above + below) };
        let whole = size * LINE_HEIGHT;
        let (above, below) = objects.unwrap_or_default();
        (above.max(whole * (1.0 - part)), below.max(whole * part))
    }
}

/// A line with its place in the coordinates of the text, which [`TextLayout::transform`] takes to
/// the shape.
pub struct LaidLine {
    pub paragraph: usize,
    pub line: Line,
    /// The left edge of the room of the line.
    pub x: f64,
    pub top: f64,
    /// From the top to the top of the next line.
    pub height: f64,
    pub baseline: f64,
    pub ascent: f64,
    pub descent: f64,
    /// The first line of its paragraph, which has the bullet.
    pub is_first: bool,
    /// The column of a letter of a stacked text: how far it begins before `x`, and its width.
    column: Option<(f64, f64)>,
}

/// A text in lines.
#[derive(Default)]
pub struct TextLayout {
    pub paragraphs: Vec<LaidParagraph>,
    pub lines: Vec<LaidLine>,
    /// From the coordinates of the text, whose lines go from left to right and follow each other
    /// downward, to those of the shape.
    pub transform: Matrix,
    /// The room for the text in its own coordinates.
    pub room: Size,
    /// What the text takes of it.
    pub size: Size,
    pub vertical: VerticalText,
    pub step: FitStep,
    /// The form the text is bent into when it is drawn. Carets and hits are those of the lines as
    /// they are here, which is how a text looks while it is edited.
    pub warp: Option<Arc<WarpReference>>,
    /// Whether what is below the room is not seen.
    pub is_cut: bool,
}

impl LaidParagraph {
    /// The object of a run.
    pub(super) fn object(&self, run: usize) -> Option<&Rc<dyn TextObject>> {
        self.objects.iter().find(|(index, _)| *index == run).map(|(_, object)| object)
    }
}

impl FieldSpan {
    fn to_shown(spans: &[FieldSpan], offset: usize) -> usize {
        let mut shift = 0isize;
        for span in spans {
            if offset <= span.saved.start {
                break;
            }
            if offset < span.saved.end {
                return span.shown.start;
            }
            shift = span.shown.end as isize - span.saved.end as isize;
        }
        (offset as isize + shift) as usize
    }

    fn to_saved(spans: &[FieldSpan], offset: usize) -> usize {
        let mut shift = 0isize;
        for span in spans {
            if offset <= span.shown.start {
                break;
            }
            if offset < span.shown.end {
                // The nearer side of the field.
                let is_behind = offset - span.shown.start > span.shown.len() / 2;
                return if is_behind { span.saved.end } else { span.saved.start };
            }
            shift = span.saved.end as isize - span.shown.end as isize;
        }
        (offset as isize + shift) as usize
    }
}

struct Builder<'a> {
    context: &'a TextContext,
    input: TextInput<'a>,
    objects: Option<&'a dyn TextObjects>,
    step: FitStep,
    list: ListStyle,
    /// The number of each level, with the scheme and the start it counts with.
    numbers: [Option<(super::AutoNumber, u32, u32)>; 9],
    /// The width of a column.
    width: f64,
}

impl Builder<'_> {
    /// Whether the lines end at the edge of the room.
    fn wraps(&self) -> bool {
        let properties = self.input.properties;
        properties.wraps() && properties.bent().is_none()
    }

    fn font_scale(&self) -> f64 {
        f64::from(self.step.font_scale) / 100_000.0
    }

    /// The size of characters in pixels, before they are raised or lowered. Text that was made
    /// smaller for its shape has whole points.
    fn size(&self, properties: &CharacterProperties) -> f64 {
        let size = properties.points();
        let size = if self.step.font_scale < 100_000 { (size * self.font_scale()).round().max(1.0) } else { size };
        size * 100.0 * PIXELS
    }

    /// The fonts and the size of characters.
    fn style(&self, properties: &CharacterProperties, text: &str) -> Rc<TextStyle> {
        let baseline = f64::from(properties.baseline.unwrap_or(0)) / 100_000.0;
        let full = self.size(properties);
        let size = if baseline == 0.0 { full } else { full * SCRIPT_SIZE };
        let language = properties.language.as_deref();
        let latin = properties.latin.as_ref().map_or("+mn-lt", |font| &font.typeface);
        let latin = self.input.fonts.resolve(latin, None).unwrap_or("Calibri");
        let latin = match &properties.symbol {
            Some(symbol) if text.starts_with(is_symbol) => &*symbol.typeface,
            _ => latin,
        };
        let other = |font: &Option<super::TextFont>, fallback: &'static str, script: Option<&str>| -> Arc<str> {
            let typeface = font.as_ref().map_or(fallback, |font| &font.typeface);
            self.input.fonts.resolve(typeface, script).unwrap_or(latin).into()
        };
        let east_asian_script = match language.and_then(|language| language.split('-').next()) {
            Some("ja") => Some("Jpan"),
            Some("ko") => Some("Hang"),
            Some("zh") if language.is_some_and(|tag| tag.ends_with("TW") || tag.ends_with("HK")) => Some("Hant"),
            Some("zh") => Some("Hans"),
            _ => None,
        };
        let weight = if properties.bold == Some(true) { 700 } else { 400 };
        let font =
            |family: Arc<str>| FontSpec { family, size: size as f32, weight, italic: properties.italic == Some(true) };
        let latin_font = font(latin.into());
        let style = RunStyle {
            fonts: [
                latin_font.clone(),
                latin_font,
                font(other(&properties.east_asian, "+mn-ea", east_asian_script)),
                font(other(&properties.complex, "+mn-cs", None)),
            ],
            east_asian_hint: east_asian_script.is_some(),
            complex: false,
            right_to_left: false,
            caps: match properties.caps {
                Some(TextCaps::All) => Caps::All,
                Some(TextCaps::Small) => Caps::Small,
                _ => Caps::None,
            },
            spacing: (f64::from(properties.spacing.unwrap_or(0)) * PIXELS * self.font_scale()) as f32,
            scale: 1.0,
            rise: (baseline * full) as f32,
            kerning: properties.kerning.is_none_or(|from| properties.size.unwrap_or(1_800) >= from),
            // Presentations show letters without ligatures; scripts that need them have them.
            ligatures: false,
            contextual: false,
            features: Vec::new(),
            language: language.map(Arc::from),
        };
        self.context.style(&style)
    }

    fn paragraph(&mut self, paragraph: &Paragraph) -> LaidParagraph {
        let mut properties = ParagraphProperties::clone(&paragraph.properties);
        // The characters that a paragraph itself names have no effect in Office.
        properties.characters = None;
        let level = properties.level();
        if let Some(inherited) = self.list.level(level) {
            properties.inherit(inherited);
        }
        let base = properties.characters.take().unwrap_or_default();
        let resolve = |own: &Arc<CharacterProperties>| -> Arc<CharacterProperties> {
            if **own == CharacterProperties::default() {
                return Arc::clone(&base);
            }
            let mut own = CharacterProperties::clone(own);
            own.inherit(&base);
            Arc::new(own)
        };

        let mut text: Vec<u16> = Vec::new();
        let (mut runs, mut resolved, mut fields) = (Vec::new(), Vec::new(), Vec::new());
        let mut objects = Vec::new();
        let edges = emu_to_pixels(properties.margin_start.unwrap_or(0) + properties.margin_end.unwrap_or(0));
        let room = if self.wraps() { (self.width - edges).max(1.0) } else { f64::INFINITY };
        let mut saved = 0;
        for run in &paragraph.runs {
            let start = text.len();
            let mut shown = None;
            let mut content = TextRunContent::Text;
            match &run.content {
                RunContent::Text => text.extend(run.text.encode_utf16()),
                RunContent::Break => text.push(0xB),
                RunContent::Field(field) => {
                    let replaced = (self.input.field)(field);
                    shown = Some(text.len());
                    text.extend(replaced.as_deref().unwrap_or(&run.text).encode_utf16());
                }
                RunContent::Other(element) => {
                    let input = ObjectInput {
                        element,
                        properties: &base,
                        fonts: self.input.fonts,
                        scale: self.font_scale(),
                        width: room,
                    };
                    if let Some(object) = self.objects.and_then(|objects| objects.lay_out(&input)) {
                        text.push(0xFFFC);
                        content = TextRunContent::Object(object.room());
                        objects.push((runs.len(), object));
                    } else {
                        shown = Some(text.len());
                        // The letters of an object that nobody lays out.
                        let mut letters = String::new();
                        element.visit(&mut |child| {
                            if child.local == "t" {
                                letters.push_str(&child.text());
                            }
                        });
                        text.extend(letters.encode_utf16());
                    }
                }
            }
            let length = run.len();
            if let Some(shown) = shown.filter(|_| text.len() - start != length) {
                fields.push(FieldSpan { saved: saved..saved + length, shown: shown..text.len() });
            }
            saved += length;
            let properties = resolve(&run.properties);
            let changes = |pair: &[u16]| is_symbol_unit(pair[0]) != is_symbol_unit(pair[1]);
            if properties.symbol.is_some() && text[start..].windows(2).any(changes) {
                // Symbols have another font than the characters around them.
                for part in text[start..].chunk_by(|one, next| is_symbol_unit(*one) == is_symbol_unit(*next)) {
                    let style = self.style(&properties, &String::from_utf16_lossy(part));
                    runs.push(TextRun { length: part.len(), style, content: TextRunContent::Text });
                    resolved.push(Arc::clone(&properties));
                }
                continue;
            }
            runs.push(TextRun { length: text.len() - start, style: self.style(&properties, &run.text), content });
            resolved.push(properties);
        }
        let end = resolve(paragraph.end.as_ref().unwrap_or(&Arc::default()));
        // An empty paragraph is as high as what is typed there; other lines only as their text.
        let mark = match runs.last() {
            Some(last) if !text.is_empty() => Rc::clone(&last.style),
            _ => self.style(&end, ""),
        };
        let mut source = ParagraphSource::new(&text, &runs, mark);
        source.right_to_left = properties.right_to_left == Some(true);
        let shaped = self.context.shape(&source);
        let bullet = self.bullet(&properties, level, resolved.first().filter(|_| !text.is_empty()));
        let mut at = 0;
        let mut sizes: Vec<(usize, f64)> = Vec::with_capacity(runs.len().max(1));
        for (run, properties) in runs.iter().zip(&resolved) {
            at += run.length;
            sizes.push((at, self.size(properties)));
        }
        for (run, _) in &objects {
            sizes[*run].1 = 0.0;
        }
        if text.is_empty() {
            sizes = vec![(0, self.size(&end))];
        }
        properties.characters = Some(base);
        LaidParagraph { shaped, properties, runs: resolved, bullet, sizes, objects, fields }
    }

    /// The bullet of a paragraph, which has one only with text.
    fn bullet(
        &mut self,
        properties: &ParagraphProperties,
        level: usize,
        characters: Option<&Arc<CharacterProperties>>,
    ) -> Option<LaidBullet> {
        let characters = characters?;
        // A paragraph ends the numbers of the levels below it, and its own ones when it has none.
        for number in &mut self.numbers[level + 1..] {
            *number = None;
        }
        let text: String = match properties.bullet.as_ref() {
            Some(Bullet::Auto { scheme, start }) => {
                let start = start.unwrap_or(1);
                let number = match self.numbers[level] {
                    Some((known, from, number)) if known == *scheme && from == start => number + 1,
                    _ => start,
                };
                self.numbers[level] = Some((*scheme, start, number));
                scheme.format(number)
            }
            other => {
                self.numbers[level] = None;
                match other? {
                    // Only the first one counts: the drawings of SmartArt have it twice.
                    Bullet::Character(character) => character.chars().take(1).collect(),
                    Bullet::Picture(_) => String::new(),
                    _ => return None,
                }
            }
        };
        let mut own = CharacterProperties::clone(characters);
        own.underline = None;
        own.strike = None;
        own.baseline = None;
        own.caps = None;
        own.symbol = None;
        match properties.bullet_size {
            Some(BulletSize::Percent(part)) => {
                let size = f64::from(own.size.unwrap_or(1_800)) * f64::from(part) / 100_000.0;
                own.size = Some(size.round() as i32);
            }
            Some(BulletSize::Points(size)) => own.size = Some(size),
            _ => {}
        }
        if let Some(BulletFont::Own(font)) = &properties.bullet_font {
            own.latin = Some(font.clone());
            own.east_asian = Some(font.clone());
            own.complex = Some(font.clone());
        }
        let size = self.size(&own);
        let characters = Arc::clone(characters);
        if text.is_empty() {
            // A picture is as high as a capital letter.
            let size = size * 0.7;
            return Some(LaidBullet { text: None, x: 0.0, width: size, size, characters });
        }
        let units: Vec<u16> = text.encode_utf16().collect();
        let style = self.style(&own, &text);
        let runs = [TextRun { length: units.len(), style: Rc::clone(&style), content: TextRunContent::Text }];
        let shaped = self.context.shape(&ParagraphSource::new(&units, &runs, style));
        let line = shaped.break_line(self.context, 0, &LineOptions::new(UNLIMITED))?;
        Some(LaidBullet { width: line.width, text: Some((shaped, line)), x: 0.0, size, characters })
    }

    fn lines(&self, index: usize, paragraph: &LaidParagraph, width: f64) -> Vec<LaidLine> {
        let properties = &paragraph.properties;
        let length = |value: Option<i64>| emu_to_pixels(value.unwrap_or(0));
        let is_rtl = properties.right_to_left == Some(true);
        let margin = length(properties.margin_start);
        let end_margin = length(properties.margin_end);
        let mut first = (margin + length(properties.indent)).max(0.0);
        if let Some(bullet) = &paragraph.bullet {
            first = (first + bullet.width).max(margin);
        }
        let alignment = match (properties.alignment.unwrap_or(TextAlignment::Left), is_rtl) {
            (TextAlignment::Left, false) | (TextAlignment::Right, true) => Alignment::Start,
            (TextAlignment::Left, true) | (TextAlignment::Right, false) => Alignment::End,
            (TextAlignment::Center, _) => Alignment::Center,
            (TextAlignment::Justify | TextAlignment::JustifyLow, _) => Alignment::Justify,
            (TextAlignment::Distribute | TextAlignment::ThaiDistribute, _) => Alignment::Distribute,
        };
        let mut tabs: Vec<TabStop> = properties
            .tabs
            .iter()
            .flat_map(|tabs| tabs.iter())
            .map(|tab| TabStop {
                position: emu_to_pixels(tab.position),
                align: match tab.alignment {
                    TabAlignment::Left => TabAlign::Left,
                    TabAlignment::Center => TabAlign::Center,
                    TabAlignment::Right => TabAlign::Right,
                    TabAlignment::Decimal => TabAlign::Decimal,
                },
                leader: 0,
            })
            .collect();
        if first < margin {
            // A tab before the place where the other lines start goes to that place.
            let after = tabs.iter().position(|tab| tab.position > margin).unwrap_or(tabs.len());
            tabs.insert(after, TabStop { position: margin, align: TabAlign::Left, leader: 0 });
        }
        let is_stacked =
            matches!(self.input.properties.vertical(), VerticalText::Stacked | VerticalText::StackedRightToLeft);
        let mut options = LineOptions {
            alignment: if is_stacked { Alignment::Center } else { alignment },
            tabs: &tabs,
            default_tab: properties.default_tab.map_or(96.0, emu_to_pixels),
            justify_breaks: false,
            hang_punctuation: properties.hanging_punctuation == Some(true),
            ..LineOptions::new(width)
        };
        let mut lines = Vec::new();
        let mut start = 0;
        loop {
            let is_first = start == 0;
            let edge = if is_first { first } else { margin };
            options.origin = edge;
            // Letters that stand under each other are lines of one letter.
            options.width = if is_stacked { 0.1 } else { (width - edge - end_margin).max(0.1) };
            let Some(line) = paragraph.shaped.break_line(self.context, start, &options) else { break };
            start = line.end as usize;
            let is_last = line.ends == LineEnd::Paragraph;
            let (ascent, descent) = paragraph.room(&line);
            let natural = ascent + descent;
            let height = match properties.line_spacing {
                Some(TextSpacing::Percent(part)) => {
                    natural * (f64::from(part - self.step.line_reduction) / 100_000.0).max(0.1)
                }
                Some(TextSpacing::Points(points)) => f64::from(points) * PIXELS,
                None => natural * (1.0 - f64::from(self.step.line_reduction) / 100_000.0),
            };
            lines.push(LaidLine {
                paragraph: index,
                x: if is_rtl { end_margin } else { edge },
                top: 0.0,
                height,
                // What is left out is above the letters, and the larger part of what is added.
                baseline: height - descent - (height - natural).max(0.0) * MORE_BELOW,
                ascent,
                descent,
                is_first,
                column: None,
                line,
            });
            if is_last {
                break;
            }
        }
        lines
    }

    fn space(&self, spacing: Option<TextSpacing>, line: &LaidLine) -> f64 {
        match spacing {
            Some(TextSpacing::Percent(part)) => {
                let part = f64::from(part) / 100_000.0 * (1.0 - f64::from(self.step.line_reduction) / 100_000.0);
                (line.ascent + line.descent) * part
            }
            Some(TextSpacing::Points(points)) => f64::from(points) * PIXELS,
            None => 0.0,
        }
    }
}

impl TextLayout {
    /// Lays out a text at the size that was saved with it.
    pub fn new(context: &TextContext, input: TextInput<'_>) -> Self {
        Self::with_objects(context, input, None)
    }

    /// Lays out a text with what is no text in it, at the size that was saved with it.
    pub fn with_objects(context: &TextContext, input: TextInput<'_>, objects: Option<&dyn TextObjects>) -> Self {
        let step = match input.properties.autofit {
            Some(Autofit::Shrink { font_scale, line_reduction }) => FitStep {
                font_scale: font_scale.clamp(1_000, 100_000),
                line_reduction: line_reduction.clamp(0, 90_000),
            },
            _ => FitStep::FULL,
        };
        Self::at_with_objects(context, input, objects, step)
    }

    /// Lays out a text at the largest step where it fits into its room, for a text that shrinks.
    pub fn fit(context: &TextContext, input: TextInput<'_>) -> Self {
        Self::fit_with_objects(context, input, None)
    }

    /// The same with what is no text in it.
    pub fn fit_with_objects(context: &TextContext, input: TextInput<'_>, objects: Option<&dyn TextObjects>) -> Self {
        let steps: Vec<FitStep> = FitStep::steps().collect();
        let at = |step| Self::at_with_objects(context, input, objects, step);
        let full = at(steps[0]);
        if full.fits() {
            return full;
        }
        // The text gets smaller with every step: the first one where it fits is looked for.
        let (mut low, mut high) = (1, steps.len() - 1);
        let mut best = None;
        while low < high {
            let middle = (low + high) / 2;
            let layout = at(steps[middle]);
            if layout.fits() {
                best = Some(layout);
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        match best {
            Some(best) if best.step == steps[high] => best,
            _ => at(steps[high]),
        }
    }

    fn fits(&self) -> bool {
        self.size.height <= self.room.height + 0.5
    }

    /// Lays out a text at a step.
    pub fn at(context: &TextContext, input: TextInput<'_>, step: FitStep) -> Self {
        Self::at_with_objects(context, input, None, step)
    }

    fn at_with_objects(
        context: &TextContext,
        input: TextInput<'_>,
        objects: Option<&dyn TextObjects>,
        step: FitStep,
    ) -> Self {
        let layout = Self::with_slack(context, input, objects, step, 0.0);
        // A shape of the size of its text has room for all lines. A line too many comes from
        // fonts that were a little narrower where the shape got its size.
        if input.properties.autofit == Some(Autofit::Shape) && input.properties.wraps() && layout.lines.len() > 1 {
            let least = layout.lines.iter().map(|line| line.height).fold(f64::INFINITY, f64::min);
            if layout.size.height > layout.room.height + least / 2.0 {
                let wider = Self::with_slack(context, input, objects, step, SLACK);
                if wider.fits() {
                    return wider;
                }
            }
        }
        layout
    }

    /// Lays out a text whose lines can be longer than the room by a part of it.
    fn with_slack(
        context: &TextContext,
        input: TextInput<'_>,
        objects: Option<&dyn TextObjects>,
        step: FitStep,
        slack: f64,
    ) -> Self {
        let properties = input.properties;
        let vertical = properties.vertical();
        let inset = |value: Option<i64>, default| emu_to_pixels(value.unwrap_or(default));
        let (left, top) =
            (inset(properties.left, BodyProperties::INSETS.0), inset(properties.top, BodyProperties::INSETS.1));
        let (right, bottom) =
            (inset(properties.right, BodyProperties::INSETS.0), inset(properties.bottom, BodyProperties::INSETS.1));
        // Where there is less than nothing left, the text stands in the middle between both edges.
        let rest = |size: f64, before: f64, after: f64| {
            let rest = size - before - after;
            (before + rest.min(0.0) / 2.0, rest.max(0.0))
        };
        let ((x, width), (y, height)) = (rest(input.area.width, left, right), rest(input.area.height, top, bottom));
        let area = Rect::new(input.area.x + x, input.area.y + y, width, height);
        let is_turned = matches!(
            vertical,
            VerticalText::Rotated90 | VerticalText::Rotated270 | VerticalText::EastAsian | VerticalText::Mongolian
        );
        let room = if is_turned { Size::new(area.height, area.width) } else { area.size() };
        let is_stacked = matches!(vertical, VerticalText::Stacked | VerticalText::StackedRightToLeft);
        let columns = if is_stacked { 1 } else { properties.columns.unwrap_or(1).clamp(1, 16) };
        let gap = emu_to_pixels(properties.column_spacing.unwrap_or(0));
        let column_width = ((room.width - gap * f64::from(columns - 1)) / f64::from(columns)).max(1.0) * (1.0 + slack);

        let mut list = ListStyle::clone(&input.body.list_style);
        list.inherit(input.styles);
        let mut builder = Builder { context, input, objects, step, list, numbers: [None; 9], width: column_width };
        let paragraphs: Vec<LaidParagraph> =
            input.body.paragraphs.iter().map(|paragraph| builder.paragraph(paragraph)).collect();

        // A text that does not wrap is as wide as its widest line.
        let mut shift = (slack > 0.0 && columns == 1).then_some(room.width - column_width);
        // Nothing can be told to fit into a shape without a width.
        let wraps = properties.wraps() && (if is_turned { input.area.height } else { input.area.width }) > 0.0;
        if !is_stacked && (!wraps || properties.bent().is_some()) {
            let mut widest = 0.0_f64;
            for (index, paragraph) in paragraphs.iter().enumerate() {
                for line in builder.lines(index, paragraph, UNLIMITED) {
                    widest = widest.max(UNLIMITED - line.line.available + line.line.width);
                }
            }
            builder.width = widest.ceil().max(1.0);
            shift = Some(room.width - builder.width);
        }
        let width = builder.width;

        let mut lines: Vec<LaidLine> = Vec::new();
        let (mut y, mut column, mut lowest) = (0.0_f64, 0, 0.0_f64);
        let count = paragraphs.len();
        for (index, paragraph) in paragraphs.iter().enumerate() {
            let laid = builder.lines(index, paragraph, width);
            let (Some(first), Some(last)) = (laid.first(), laid.last()) else { continue };
            let outer = properties.outer_spacing == Some(true);
            if index > 0 || outer {
                y += builder.space(paragraph.properties.space_before, first);
            }
            let after = builder.space(paragraph.properties.space_after, last);
            for mut line in laid {
                if column + 1 < columns && y > 0.0 && y + line.height > room.height + 0.5 {
                    column += 1;
                    y = 0.0;
                }
                let place = if properties.right_to_left_columns == Some(true) { columns - 1 - column } else { column };
                line.x += f64::from(place) * (column_width + gap);
                if let Some(shift) = shift {
                    line.x += match paragraph.properties.alignment {
                        Some(TextAlignment::Center) => shift / 2.0,
                        Some(TextAlignment::Right) => shift,
                        _ => 0.0,
                    };
                }
                line.top = y;
                line.baseline += y;
                y += line.height;
                lowest = lowest.max(y);
                lines.push(line);
            }
            if index + 1 < count || outer {
                y += after;
                if outer {
                    lowest = lowest.max(y);
                }
            }
        }
        let mut layout = TextLayout {
            paragraphs,
            lines,
            transform: Matrix::IDENTITY,
            room,
            size: Size::new(width, lowest),
            vertical,
            step,
            warp: properties.bent().cloned().filter(|_| !is_turned && !is_stacked),
            is_cut: properties.vertical_overflow == Some(TextOverflow::Clip)
                && !is_stacked
                && lowest > room.height + 0.5,
        };
        if is_stacked {
            layout.stack(vertical == VerticalText::StackedRightToLeft);
        }
        layout.place_bullets();
        layout.anchor(properties, is_stacked);
        layout.transform = text_transform(vertical, area, properties);
        // A camera of its own turns the text in its shape: about the center of what is written.
        let bounds = layout.bounds();
        if let Some(turn) = properties.scene.as_ref().and_then(|scene| scene.turn(bounds)) {
            layout.transform *= turn;
        }
        layout
    }

    /// The bullets follow the first line of their paragraph: into its column, and with the text of
    /// a paragraph that is not at the left edge.
    fn place_bullets(&mut self) {
        for line in self.lines.iter().filter(|line| line.is_first) {
            let paragraph = &mut self.paragraphs[line.paragraph];
            let Some(bullet) = &mut paragraph.bullet else { continue };
            let is_rtl = paragraph.properties.right_to_left == Some(true);
            let edge = emu_to_pixels(paragraph.properties.margin_start.unwrap_or(0));
            let indent = emu_to_pixels(paragraph.properties.indent.unwrap_or(0));
            let first = (edge + indent).max(0.0);
            // How far the text starts behind the bullet.
            let behind = (first + bullet.width).max(edge) - first;
            bullet.x = if is_rtl {
                line.x + line.line.available - line.line.offset + behind - bullet.width
            } else {
                line.x + line.line.offset - behind
            };
        }
    }

    /// Puts lines of one letter under each other, a column for each paragraph.
    fn stack(&mut self, is_right_to_left: bool) {
        let mut columns: Vec<(usize, f64, f64)> = Vec::new();
        let mut places = Vec::with_capacity(self.lines.len());
        for line in &self.lines {
            let width = line.line.width.max(line.ascent + line.descent);
            let goes_on = columns
                .last()
                .is_some_and(|(paragraph, _, y)| *paragraph == line.paragraph && y + line.height <= self.room.height);
            if !goes_on {
                columns.push((line.paragraph, 0.0, 0.0));
            }
            let index = columns.len() - 1;
            let column = &mut columns[index];
            column.1 = column.1.max(width);
            places.push((index, column.2));
            column.2 += line.height;
        }
        let total: f64 = columns.iter().map(|column| column.1).sum();
        let height = columns.iter().map(|column| column.2).fold(0.0, f64::max);
        for (line, (index, top)) in self.lines.iter_mut().zip(places) {
            let before: f64 = columns[..index].iter().map(|column| column.1).sum();
            let width = columns[index].1;
            let left = if is_right_to_left { total - before - width } else { before };
            line.x = left + (width - line.line.width) / 2.0 - line.line.offset;
            line.column = Some((line.x - left, width));
            line.baseline += top - line.top;
            line.top = top;
        }
        self.size = Size::new(total, height);
    }

    /// Moves the text between the top and the bottom of its room, and its widest line into the
    /// middle.
    fn anchor(&mut self, properties: &BodyProperties, is_stacked: bool) {
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for line in &self.lines {
            let left = line.x
                + if self.paragraphs[line.paragraph].shaped.is_right_to_left() {
                    line.line.available - line.line.offset - line.line.width
                } else {
                    line.line.offset
                };
            let bullet = self.paragraphs[line.paragraph].bullet.as_ref().filter(|_| line.is_first);
            low = low.min(bullet.map_or(left, |bullet| bullet.x.min(left)));
            high = high.max(
                bullet.map_or(left + line.line.width, |bullet| (left + line.line.width).max(bullet.x + bullet.width)),
            );
        }
        if low > high {
            return;
        }
        if !is_stacked {
            self.size.width = high - low;
        }
        let mut dx = 0.0;
        if properties.is_centered == Some(true) {
            dx = (self.room.width - (high - low)) / 2.0 - low;
        }
        let part = match properties.anchor() {
            // Of a text that is cut the beginning is seen.
            _ if self.is_cut => 0.0,
            TextAnchor::Top | TextAnchor::Justify | TextAnchor::Distribute => 0.0,
            TextAnchor::Center => 0.5,
            TextAnchor::Bottom => 1.0,
        };
        let free = self.room.height - self.size.height;
        let mut dy = free * part;
        if is_stacked {
            // The columns go across: they are placed between the sides, and the alignment of the
            // text is the one between the top and the bottom.
            dx = (self.room.width - self.size.width) * part;
            dy = match self.paragraphs.first().and_then(|paragraph| paragraph.properties.alignment) {
                Some(TextAlignment::Center) => free / 2.0,
                Some(TextAlignment::Right) => free,
                _ => 0.0,
            };
        }
        for line in &mut self.lines {
            line.x += dx;
            line.top += dy;
            line.baseline += dy;
        }
        for bullet in self.paragraphs.iter_mut().filter_map(|paragraph| paragraph.bullet.as_mut()) {
            bullet.x += dx;
        }
        let mirrored = self.vertical == VerticalText::Mongolian;
        let between = match properties.anchor() {
            TextAnchor::Justify | TextAnchor::Distribute if free > 0.0 && self.lines.len() > 1 && !is_stacked => {
                free / (self.lines.len() - 1) as f64
            }
            _ => 0.0,
        };
        for (index, line) in self.lines.iter_mut().enumerate() {
            let mut shift = between * index as f64;
            if mirrored {
                // The next line is to the right, which is upward before the text is turned.
                shift += self.room.height - 2.0 * line.top - line.height;
            }
            line.top += shift;
            line.baseline += shift;
        }
    }

    /// The height a shape needs for its text, with the margins, when the shape is as high as its
    /// text. The width of a text that runs from top to bottom.
    pub fn needed(&self, properties: &BodyProperties) -> f64 {
        let inset = |value: Option<i64>, default| emu_to_pixels(value.unwrap_or(default));
        let insets = match self.vertical {
            VerticalText::Horizontal | VerticalText::Stacked | VerticalText::StackedRightToLeft => {
                inset(properties.top, BodyProperties::INSETS.1) + inset(properties.bottom, BodyProperties::INSETS.1)
            }
            _ => inset(properties.left, BodyProperties::INSETS.0) + inset(properties.right, BodyProperties::INSETS.0),
        };
        self.size.height + insets
    }

    /// Whether the lines of the text run from top to bottom or from bottom to top.
    pub fn is_turned(&self) -> bool {
        use VerticalText as V;
        !matches!(self.vertical, V::Horizontal | V::Stacked | V::StackedRightToLeft)
    }

    /// The size a shape needs for its text, with the margins: as wide as the longest line when the
    /// text does not wrap, and else as wide as the room was.
    pub fn needed_size(&self, properties: &BodyProperties) -> Size {
        let inset = |value: Option<i64>, default| emu_to_pixels(value.unwrap_or(default));
        let across =
            inset(properties.left, BodyProperties::INSETS.0) + inset(properties.right, BodyProperties::INSETS.0);
        let along =
            inset(properties.top, BodyProperties::INSETS.1) + inset(properties.bottom, BodyProperties::INSETS.1);
        match self.is_turned() {
            true => Size::new(self.size.height + across, self.size.width + along),
            false => Size::new(self.size.width + across, self.size.height + along),
        }
    }

    /// The line a place is on. At the end of a line that wraps, `trailing` is that line and not the
    /// next one.
    pub fn line_of(&self, position: TextPosition, trailing: bool) -> Option<usize> {
        let paragraph = self.paragraphs.get(position.paragraph)?;
        let offset = FieldSpan::to_shown(&paragraph.fields, position.offset);
        let first = self.lines.partition_point(|line| line.paragraph < position.paragraph);
        let count = self.lines[first..].iter().take_while(|line| line.paragraph == position.paragraph).count();
        let lines = &self.lines[first..first + count];
        let index = lines.iter().position(|line| {
            let end = line.line.end as usize;
            offset < end || (offset == end && (trailing || line.line.ends == LineEnd::Paragraph))
        });
        Some(first + index.unwrap_or(count.checked_sub(1)?))
    }

    /// The ends of the caret at a place, in the shape.
    pub fn caret(&self, position: TextPosition, trailing: bool) -> Option<(Point, Point)> {
        let line = &self.lines[self.line_of(position, trailing)?];
        let paragraph = &self.paragraphs[line.paragraph];
        let offset = FieldSpan::to_shown(&paragraph.fields, position.offset);
        let x = line.x + paragraph.shaped.position(&line.line, offset, trailing);
        let (top, bottom) = (line.baseline - line.ascent, line.baseline + line.descent);
        Some((Point::new(x, top) * self.transform, Point::new(x, bottom) * self.transform))
    }

    /// The objects of the text, in the order of the lines.
    pub fn objects(&self) -> impl Iterator<Item = LaidObject> + '_ {
        let lines = self.lines.iter().filter(|line| !self.paragraphs[line.paragraph].objects.is_empty());
        lines.flat_map(|line| {
            let paragraph = &self.paragraphs[line.paragraph];
            paragraph.shaped.visual_runs(&line.line).filter_map(move |run| {
                let object = paragraph.object(run.run).filter(|_| matches!(run.kind, ItemKind::Object(_)))?;
                Some(LaidObject {
                    position: TextPosition::new(line.paragraph, FieldSpan::to_saved(&paragraph.fields, run.start)),
                    object: Rc::clone(object),
                    origin: Point::new(line.x + run.x, line.baseline),
                })
            })
        })
    }

    /// The object behind a place.
    pub fn object_at(&self, position: TextPosition) -> Option<LaidObject> {
        self.objects().find(|object| object.position == position)
    }

    /// The object at a point of the shape, and the point as the object sees it.
    pub fn hit_object(&self, point: Point) -> Option<(LaidObject, Point)> {
        let point = self.to_text(point);
        let object = self.objects().find(|object| {
            let room = object.object.room();
            let (x, y) = (object.origin.x, object.origin.y);
            (x..x + room.width).contains(&point.x) && (y - room.ascent..y + room.descent).contains(&point.y)
        })?;
        let point = Point::new(point.x - object.origin.x, point.y - object.origin.y);
        Some((object, point))
    }

    /// A point of the shape in the coordinates of the text.
    fn to_text(&self, point: Point) -> Point {
        self.transform.try_invert().map_or(point, |inverse| point * inverse)
    }

    /// The line at a point of the text.
    fn line_at(&self, point: Point) -> Option<usize> {
        let distance = |line: &LaidLine| {
            let vertical = (line.top - point.y).max(point.y - line.top - line.height).max(0.0);
            // A narrow letter of a stacked text has the whole width of its column.
            let (before, width) = line.column.unwrap_or((0.0, line.line.available.max(line.line.width)));
            let (left, right) = (line.x - before, line.x - before + width);
            let horizontal = (left - point.x).max(point.x - right).max(0.0);
            // A column beside the point is further than any line of its own column.
            (horizontal, vertical)
        };
        self.lines
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                let (a, b) = (distance(a), distance(b));
                a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
            })
            .map(|(index, _)| index)
    }

    /// The place nearest to a point of the shape, whether the caret belongs to the character before
    /// it, and whether the point is on the text.
    pub fn hit(&self, point: Point) -> Option<(TextPosition, bool, bool)> {
        let point = self.to_text(point);
        let index = self.line_at(point)?;
        let (position, trailing, inside) = self.hit_line(index, point.x);
        let line = &self.lines[index];
        Some((position, trailing, inside && (line.top..line.top + line.height).contains(&point.y)))
    }

    fn hit_line(&self, index: usize, x: f64) -> (TextPosition, bool, bool) {
        let line = &self.lines[index];
        let paragraph = &self.paragraphs[line.paragraph];
        let hit = paragraph.shaped.hit(&line.line, x - line.x);
        let offset = FieldSpan::to_saved(&paragraph.fields, hit.offset);
        (TextPosition::new(line.paragraph, offset), hit.trailing, hit.inside)
    }

    /// The distance of a place from the start of its line, which the caret keeps when it goes up or
    /// down.
    pub fn column(&self, position: TextPosition, trailing: bool) -> f64 {
        self.caret(position, trailing).map_or(0.0, |(top, _)| self.to_text(top).x)
    }

    /// The place some lines further down, or up when `lines` is negative. `None` when there is no
    /// such line.
    pub fn line_down(
        &self,
        position: TextPosition,
        trailing: bool,
        column: f64,
        lines: isize,
    ) -> Option<(TextPosition, bool)> {
        let target = self.line_of(position, trailing)?.checked_add_signed(lines)?;
        if target >= self.lines.len() {
            return None;
        }
        let (position, trailing, _) = self.hit_line(target, column);
        Some((position, trailing))
    }

    /// The start or the end of the line of a place.
    pub fn line_edge(&self, position: TextPosition, trailing: bool, end: bool) -> Option<(TextPosition, bool)> {
        let line = &self.lines[self.line_of(position, trailing)?];
        let fields = &self.paragraphs[line.paragraph].fields;
        let offset = match (end, line.line.ends) {
            (false, _) => line.line.start,
            (true, LineEnd::Break(_)) => line.line.end - 1,
            (true, _) => line.line.end,
        };
        let offset = FieldSpan::to_saved(fields, offset as usize);
        Some((TextPosition::new(line.paragraph, offset), end))
    }

    /// The rectangles of a range, in the shape.
    pub fn selection(&self, range: TextRange) -> Vec<Rect> {
        let mut rects = Vec::new();
        for line in &self.lines {
            if line.paragraph < range.start.paragraph || line.paragraph > range.end.paragraph {
                continue;
            }
            let paragraph = &self.paragraphs[line.paragraph];
            let offset = |position: TextPosition| FieldSpan::to_shown(&paragraph.fields, position.offset);
            let start = if line.paragraph == range.start.paragraph { offset(range.start) } else { 0 };
            let (end, goes_on) =
                if line.paragraph == range.end.paragraph { (offset(range.end), false) } else { (usize::MAX, true) };
            let mut add = |x: f64, width: f64| {
                let rect = Rect::new(line.x + x, line.top, width, line.height);
                rects.push(rect.transform_to_aabb(self.transform));
            };
            for (x, width) in paragraph.shaped.selection(&line.line, start, end) {
                add(x, width);
            }
            if goes_on && line.line.ends == LineEnd::Paragraph && start <= line.line.end as usize {
                // The end of the paragraph is selected with it.
                let width = (line.ascent + line.descent) / 4.0;
                let x = paragraph.shaped.position(&line.line, line.line.end as usize, true);
                add(if paragraph.shaped.is_right_to_left() { x - width } else { x }, width);
            }
        }
        rects
    }

    /// The box of the text itself, in the shape.
    pub fn bounds(&self) -> Rect {
        self.lines
            .iter()
            .map(|line| {
                let left = if self.paragraphs[line.paragraph].shaped.is_right_to_left() {
                    line.line.available - line.line.offset - line.line.width
                } else {
                    line.line.offset
                };
                Rect::new(line.x + left, line.top, line.line.width, line.height)
            })
            .reduce(|a, b| a.union(b))
            .unwrap_or_default()
            .transform_to_aabb(self.transform)
    }

    /// The properties of the text at a point of the shape, for a link.
    pub fn characters_at(&self, point: Point) -> Option<&Arc<CharacterProperties>> {
        let point = self.to_text(point);
        let line = &self.lines[self.line_at(point)?];
        if !(line.top..line.top + line.height).contains(&point.y) {
            return None;
        }
        let paragraph = &self.paragraphs[line.paragraph];
        let run = paragraph
            .shaped
            .visual_runs(&line.line)
            .find(|run| (run.x..run.x + run.width).contains(&(point.x - line.x)))?
            .run;
        paragraph.runs.get(run)
    }
}

/// From the coordinates of a text to those of its shape.
fn text_transform(vertical: VerticalText, area: Rect, properties: &BodyProperties) -> Matrix {
    let base = match vertical {
        VerticalText::Horizontal | VerticalText::Stacked | VerticalText::StackedRightToLeft => {
            Matrix::create_translation(area.x, area.y)
        }
        VerticalText::Rotated90 | VerticalText::EastAsian | VerticalText::Mongolian => {
            Matrix::new(0.0, 1.0, -1.0, 0.0, area.right(), area.y)
        }
        VerticalText::Rotated270 => Matrix::new(0.0, -1.0, 1.0, 0.0, area.x, area.bottom()),
    };
    match properties.rotation {
        Some(angle) if angle != 0 => {
            let center = area.center();
            base * Matrix::create_translation(-center.x, -center.y)
                * Matrix::create_rotation((f64::from(angle) / 60_000.0).to_radians())
                * Matrix::create_translation(center.x, center.y)
        }
        _ => base,
    }
}
