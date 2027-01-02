//! Glyphs of cells, collected by font and color so that a tile with hundreds of cells draws a few
//! long glyph runs.

use crate::cache::{Appearance, Cache, CellFont};
use crate::canvas::Canvas;
use ferroui_document_text::{Alignment, Line, LineOptions, ParagraphSource, Run, RunContent, ShapedParagraph};
use ferroui_geometry::{Point, Rect};
use ferroui_rendering_contracts::media::text_formatting::GlyphInfo;
use ferroui_rendering_contracts::media::GlyphTypeface;
use ferroui_spreadsheet_core::style::Underline;
use ferroui_spreadsheet_core::TextRun;
use std::rc::Rc;

/// Glyphs of one font, size and color on one baseline. Backends measure a run by the places of its
/// pen and leave out the offsets of glyphs, so each baseline has a run of its own.
struct Batch {
    typeface: Rc<GlyphTypeface>,
    size: f64,
    color: u32,
    baseline: f64,
    /// Where the first glyph is, and where the last one.
    start: f64,
    last: f64,
    glyphs: Vec<GlyphInfo>,
}

impl Batch {
    /// Adds a glyph with its pen at `x`.
    fn push(&mut self, x: f64, mut glyph: GlyphInfo) {
        match self.glyphs.last_mut() {
            Some(before) => before.glyph_advance = x - self.last,
            None => self.start = x,
        }
        self.last = x;
        glyph.glyph_cluster = 0;
        self.glyphs.push(glyph);
    }
}

/// Glyphs, and the lines under and through them.
#[derive(Default)]
pub(crate) struct Glyphs {
    batches: Vec<Batch>,
    marks: Vec<(u32, Rect)>,
}

impl Glyphs {
    fn batch(&mut self, typeface: &Rc<GlyphTypeface>, size: f64, color: u32, baseline: f64) -> &mut Batch {
        let is_same = |batch: &Batch| {
            batch.color == color
                && batch.baseline == baseline
                && batch.size == size
                && Rc::ptr_eq(&batch.typeface, typeface)
        };
        // The cells of a row come one after the other.
        let recent = self.batches.len().saturating_sub(8);
        let at = match self.batches[recent..].iter().rposition(is_same) {
            Some(at) => recent + at,
            None => {
                let (typeface, glyphs) = (typeface.clone(), Vec::new());
                self.batches.push(Batch { typeface, size, color, baseline, start: 0.0, last: 0.0, glyphs });
                self.batches.len() - 1
            }
        };
        &mut self.batches[at]
    }

    pub fn is_empty(&self) -> bool {
        self.batches.is_empty() && self.marks.is_empty()
    }

    pub fn draw(&self, cache: &Cache, canvas: &mut dyn Canvas) {
        for batch in self.batches.iter().filter(|batch| !batch.glyphs.is_empty()) {
            let origin = Point::new(batch.start, batch.baseline);
            canvas.glyphs(&cache.brush(batch.color), &batch.typeface, batch.size, origin, &batch.glyphs);
        }
        for (color, area) in &self.marks {
            canvas.fill(&cache.brush(*color), *area);
        }
    }

    /// Adds an ASCII text with its left edge at `x`.
    pub fn add_plain(&mut self, font: &CellFont, color: u32, text: &str, mut x: f64, baseline: f64) {
        let Some(table) = &font.ascii else { return };
        let batch = self.batch(&font.face.typeface, font.size, color, baseline - font.rise);
        for byte in text.bytes() {
            let Some(&(glyph, advance)) = table.get(usize::from(byte.wrapping_sub(0x20))) else { continue };
            if byte != b' ' {
                batch.push(x, GlyphInfo::new(glyph, 0, advance));
            }
            x += advance;
        }
    }

    /// The lines under and through a text between two places.
    fn add_marks(&mut self, part: &Part, left: f64, right: f64, baseline: f64, unit: f64) {
        let (face, size) = (&part.font.face, part.font.size);
        let whole = |length: f64| (length / unit).round() * unit;
        let thickness = whole(face.underline_thickness * size).max(unit);
        let mut add = |y: f64| self.marks.push((part.color, Rect::new(left, whole(y), (right - left).max(0.0), thickness)));
        match part.underline {
            Underline::None => {}
            Underline::Single => add(baseline + (face.underline_position * size).max(unit)),
            Underline::Double => {
                add(baseline + unit);
                add(baseline + unit + 2.0 * thickness);
            }
            Underline::SingleAccounting => add(baseline + face.descent * size),
            Underline::DoubleAccounting => {
                add(baseline + face.descent * size - 2.0 * thickness);
                add(baseline + face.descent * size);
            }
        }
        if part.strikethrough {
            add(baseline - part.font.rise - face.strike_position * size);
        }
    }
}

/// The width of a line that is not broken.
const UNLIMITED: f64 = 1.0e9;

/// How a run of a text looks.
pub(crate) struct Part {
    pub font: Rc<CellFont>,
    pub color: u32,
    pub underline: Underline,
    pub strikethrough: bool,
}

impl Part {
    fn of_cell(look: &Appearance, color: u32) -> Self {
        Self { font: look.font.clone(), color, underline: look.underline, strikethrough: look.strikethrough }
    }
}

/// The lines of a text with their heights.
pub(crate) struct TextBlock {
    paragraph: ShapedParagraph,
    lines: Vec<(Line, i32, i32)>,
    right_to_left: bool,
    parts: Vec<Part>,
    /// The width of the longest line on the canvas.
    pub width: f64,
    /// In device pixels.
    pub height: i32,
}

/// The text of a cell, measured.
pub(crate) enum CellText {
    /// One line with one font.
    Plain { text: String, part: Part, width: f64 },
    Block(Box<TextBlock>),
}

/// What a text is laid out for.
#[derive(Clone, Copy, Default)]
pub(crate) struct TextOptions<'a> {
    pub runs: Option<&'a [TextRun]>,
    /// The width on the canvas that lines are broken in.
    pub width: Option<f64>,
    /// Both edges of the lines are straight.
    pub is_justified: bool,
    /// The last line as well.
    pub justifies_last: bool,
    pub right_to_left: Option<bool>,
    /// One character in each line.
    pub is_stacked: bool,
}

/// Whether the first letter of a text is of a script that reads from right to left.
pub(crate) fn reads_from_right(text: &str) -> bool {
    text.chars()
        .find_map(|character| match character as u32 {
            0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x1_0800..=0x1_0FFF | 0x1_E800..=0x1_EFFF => Some(true),
            _ if character.is_alphabetic() => Some(false),
            _ => None,
        })
        .unwrap_or(false)
}

impl Cache {
    /// The width of a text of printable ASCII characters in one font.
    pub(crate) fn plain_width(&self, font: &CellFont, text: &str) -> Option<f64> {
        let table = font.ascii.as_ref()?;
        let mut width = 0.0;
        for byte in text.bytes() {
            width += table.get(usize::from(byte.wrapping_sub(0x20)))?.1;
        }
        Some(width)
    }

    pub(crate) fn text(&self, text: &str, look: &Appearance, color: u32, options: TextOptions<'_>) -> CellText {
        let is_simple = options.runs.is_none() && options.width.is_none() && !options.is_stacked;
        if let Some(width) = is_simple.then(|| self.plain_width(&look.font, text)).flatten() {
            return CellText::Plain { text: text.to_owned(), part: Part::of_cell(look, color), width };
        }
        CellText::Block(Box::new(self.block(text, look, color, options)))
    }

    fn block(&self, text: &str, look: &Appearance, color: u32, options: TextOptions<'_>) -> TextBlock {
        let keeps_breaks = options.width.is_some() || options.is_stacked;
        let mut units: Vec<u16> = Vec::with_capacity(text.len());
        let (mut parts, mut runs): (Vec<Part>, Vec<Run>) = (Vec::new(), Vec::new());
        let mut add = |piece: &str, part: Part| {
            let before = units.len();
            for character in piece.chars() {
                match character {
                    '\r' => {}
                    // Without wrapping a line break is not seen.
                    '\n' if !keeps_breaks => {}
                    '\n' => units.push(0x0A),
                    '\t' => units.push(0x20),
                    _ => {
                        let mut buffer = [0; 2];
                        units.extend_from_slice(character.encode_utf16(&mut buffer));
                        if options.is_stacked {
                            units.push(0x0A);
                        }
                    }
                }
            }
            runs.push(Run { length: units.len() - before, style: part.font.text.clone(), content: RunContent::Text });
            parts.push(part);
        };
        match options.runs {
            None => add(text, Part::of_cell(look, color)),
            Some(pieces) => {
                let mut rest = text;
                for run in pieces {
                    let length = (0..=(run.length as usize).min(rest.len())).rev().find(|&at| rest.is_char_boundary(at));
                    let (piece, other) = rest.split_at(length.unwrap_or(0));
                    rest = other;
                    let part = match &run.font {
                        None => Part::of_cell(look, color),
                        Some(font) => Part {
                            font: self.font(font),
                            color: self.color(font.color, self.colors.ink),
                            underline: font.underline,
                            strikethrough: font.strikethrough,
                        },
                    };
                    add(piece, part);
                }
                if !rest.is_empty() {
                    add(rest, Part::of_cell(look, color));
                }
            }
        }
        if options.is_stacked && units.last() == Some(&0x0A) {
            units.pop();
            if let Some(run) = runs.last_mut() {
                run.length -= 1;
            }
        }
        let mut source = ParagraphSource::new(&units, &runs, look.font.text.clone());
        source.right_to_left = options.right_to_left.unwrap_or_else(|| reads_from_right(text));
        let right_to_left = source.right_to_left;
        let paragraph = self.context.shape(&source);
        let mut line_options = LineOptions::new(options.width.unwrap_or(UNLIMITED));
        line_options.force = true;
        if options.is_justified {
            line_options.alignment = Alignment::Justify;
            line_options.justify_breaks = options.justifies_last;
        }
        let broken = paragraph.break_lines(&self.context, &line_options);
        let mut lines = Vec::with_capacity(broken.len());
        let (mut width, mut height) = (0.0_f64, 0);
        for line in broken {
            let (mut ascent, mut below) = (0, 0);
            for run in paragraph.visual_runs(&line) {
                let font = &parts[run.run].font;
                // A font that stands in for a character may be higher.
                let pixels = font.size / self.unit();
                let rises = [(run.face.ascent * pixels).round() as i32, (run.face.descent * pixels).round() as i32];
                ascent = ascent.max(font.ascent).max(rises[0]);
                below = below.max(font.line - font.ascent).max(rises[1] + (font.line - font.ascent - font.descent));
            }
            if ascent == 0 {
                (ascent, below) = (look.font.ascent, look.font.line - look.font.ascent);
            }
            width = width.max(line.width);
            height += ascent + below;
            lines.push((line, ascent, ascent + below));
        }
        TextBlock { paragraph, lines, right_to_left, parts, width, height }
    }
}

/// Where the lines of a text are between the edges of their cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Center,
    Right,
}

impl CellText {
    pub fn width(&self) -> f64 {
        match self {
            Self::Plain { width, .. } => *width,
            Self::Block(block) => block.width,
        }
    }

    /// In device pixels.
    pub fn height(&self) -> i32 {
        match self {
            Self::Plain { part, .. } => part.font.line,
            Self::Block(block) => block.height,
        }
    }

    pub fn line_count(&self) -> usize {
        match self {
            Self::Plain { .. } => 1,
            Self::Block(block) => block.lines.len(),
        }
    }

    /// Adds the glyphs. `left` and `width` are the room for the lines, `top` is the first device
    /// pixel of the text, and `stretch` is added between lines.
    pub fn place(&self, glyphs: &mut Glyphs, side: Side, (left, width): (f64, f64), top: f64, stretch: f64, unit: f64) {
        let start = |own: f64| match side {
            Side::Left => left,
            Side::Center => left + (width - own) / 2.0,
            Side::Right => left + width - own,
        };
        match self {
            Self::Plain { text, part, width: own } => {
                let x = start(*own);
                // The pixel above the text is a part of the line.
                let above = f64::from(part.font.line - part.font.ascent - part.font.descent) / 2.0;
                let baseline = (top + above.ceil() + f64::from(part.font.ascent)) * unit;
                glyphs.add_plain(&part.font, part.color, text, x, baseline);
                if part.underline != Underline::None || part.strikethrough {
                    glyphs.add_marks(part, x, x + own, baseline, unit);
                }
            }
            Self::Block(block) => {
                let mut y = top;
                for (line, ascent, height) in &block.lines {
                    // The left edge of the text in the room that the line was made for.
                    let own = if block.right_to_left { line.available - line.offset - line.width } else { line.offset };
                    let x = start(line.width) - own;
                    let font = &block.parts.first().map(|part| part.font.clone());
                    let above = font.as_ref().map_or(0.0, |font| f64::from(font.line - font.ascent - font.descent) / 2.0);
                    let baseline = (y + above.ceil() + f64::from(*ascent)) * unit;
                    for run in block.paragraph.visual_runs(line) {
                        let part = &block.parts[run.run];
                        if let Some(shaped) = run.glyph_run(0.0) {
                            let (typeface, size) = (shaped.glyph_typeface(), shaped.font_rendering_em_size());
                            let batch = glyphs.batch(typeface, size, part.color, baseline - part.font.rise);
                            let mut pen = x + run.x;
                            for glyph in shaped.glyph_list() {
                                let advance = glyph.glyph_advance;
                                batch.push(pen, glyph);
                                pen += advance;
                            }
                        }
                        if part.underline != Underline::None || part.strikethrough {
                            glyphs.add_marks(part, x + run.x, x + run.x + run.width, baseline, unit);
                        }
                    }
                    y += f64::from(*height) + stretch;
                }
            }
        }
    }
}
