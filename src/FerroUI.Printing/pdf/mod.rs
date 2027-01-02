//! The PDF writer: recorded pages to PDF 1.7 (ISO 32000-1), vector all the way.
//!
//! - Paths are PDF paths (quadratic curves become cubics), filled with the fill rule of the
//!   path or stroked with the pen's width, caps, joins, miter limit and dashes.
//! - Solid colors are DeviceRGB (DeviceGray for grayscale and monochrome output); alpha goes
//!   into graphics states (`ca`, `CA`).
//! - Linear and radial gradients are axial and radial shadings painted inside the shape's clip
//!   (elliptical radii through a scale), with stitching functions for their stops.
//! - A group with an opacity below one is a transparency group (a form XObject).
//! - Text is drawn with CID-keyed Type0 fonts embedded from the font data FerroUI loaded: a
//!   TrueType subset (the outlines of the glyphs used, ids kept, `FontFile2`) or the CFF outlines
//!   of an OpenType font (`FontFile3`), with widths and a ToUnicode map so the text can be
//!   selected, searched and extracted. Simulated bold and oblique are a stroke and a slant.
//! - Images are FlateDecode image XObjects with a soft mask for their alpha.
//! - Links are annotations of their pages, and headings the outline of the document.
//! - A document with a [structure](structure::PdfStructure) is a tagged one: what the pages draw is marked with the
//!   part it belongs to.
//! - A document that is kept for a long time is PDF/A-2 (ISO 19005-2), which needs nothing from outside of the file.
//!
//! The output is deterministic (no dates), so the same document gives the same bytes.

mod drawn_glyphs;
pub(crate) mod metadata;
pub(crate) mod navigation;
pub(crate) mod sfnt;
pub(crate) mod structure;

use crate::page_recording::{
    PageBrush, PageCommand, PageFont, PageGlyph, PageGlyphRun, PageGradientStop, PageGroup, PageImageData, PageImageKey, PagePen,
    RecordedPage,
};
use crate::print_ticket::OutputColor;
use drawn_glyphs::Drawn;
use ferroui_base::media::fonts::OpenTypeTag;
use ferroui_base::media::{Color, FillRule, FontSimulations, GeometryPath, GeometryPathSegment, GradientSpreadMethod, PenLineCap, PenLineJoin};
use ferroui_base::{Matrix, Point, Rect};
use navigation::{Page, PdfNavigation};
use sfnt::{FontMetrics, FontTables};
use structure::{Mark, Marking, Owned, Structure};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::io::{Read, Write};


/// The PDF points in a DIP: 72 points and 96 DIPs make an inch.
const POINTS_PER_DIP: f64 = 0.75;

/// The slant of simulated oblique text (about 11 degrees).
const OBLIQUE_SLANT: f64 = 0.2;

/// The options of a PDF document.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfOptions {
    /// The title of the document (its information dictionary).
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    /// The language of the text, as in `en-US`, for programs that read it aloud.
    pub language: Option<String>,
    /// The color of the output: grayscale and monochrome are written in DeviceGray.
    pub output_color: OutputColor,
    /// Whether streams are compressed (FlateDecode). On by default.
    pub compress: bool,
    /// Whether the document is written for archives, as PDF/A-2: with its colors and its description. It is of the level
    /// for documents that can be read aloud (A) when it has a structure, a language and the text of all its letters, and
    /// of the one that keeps the look (B) otherwise. Text in a font that cannot be embedded is not shown in any document.
    pub is_archival: bool,
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            title: None,
            author: None,
            subject: None,
            keywords: None,
            language: None,
            output_color: OutputColor::Color,
            compress: true,
            is_archival: false,
        }
    }
}

/// The objects of a PDF file and their offsets.
struct Objects {
    out: Vec<u8>,
    offsets: Vec<Option<usize>>,
}

impl Objects {
    fn new() -> Self {
        let mut out = Vec::new();
        // A binary comment, so that transfer programs treat the file as binary.
        out.extend_from_slice(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n");
        Self { out, offsets: Vec::new() }
    }

    /// The number of a new object, written later.
    fn reserve(&mut self) -> u32 {
        self.offsets.push(None);
        self.offsets.len() as u32
    }

    fn write(&mut self, id: u32, body: &str) {
        self.offsets[id as usize - 1] = Some(self.out.len());
        let _ = write!(self.out, "{id} 0 obj\n{body}\nendobj\n");
    }

    fn write_stream(&mut self, id: u32, entries: &str, data: &[u8], compress: bool) {
        let compressed;
        let (data, filter) = if compress {
            compressed = deflate(data);
            (compressed.as_slice(), "/Filter /FlateDecode ")
        } else {
            (data, "")
        };
        self.offsets[id as usize - 1] = Some(self.out.len());
        let separator = if entries.is_empty() { "" } else { " " };
        let _ = write!(self.out, "{id} 0 obj\n<< {entries}{separator}{filter}/Length {} >>\nstream\n", data.len());
        self.out.extend_from_slice(data);
        self.out.extend_from_slice(b"\nendstream\nendobj\n");
    }

    /// The bytes of the file. `has_identifier` says whether it gets a number of its own.
    fn finish(mut self, root: u32, info: u32, has_identifier: bool) -> Vec<u8> {
        let identifier = if has_identifier { metadata::identifier(&self.out) } else { String::new() };
        let xref = self.out.len();
        let count = self.offsets.len() + 1;
        let _ = write!(self.out, "xref\n0 {count}\n0000000000 65535 f \n");
        for offset in &self.offsets {
            match offset {
                Some(offset) => {
                    let _ = write!(self.out, "{offset:010} 00000 n \n");
                }
                None => self.out.extend_from_slice(b"0000000000 65535 f \n"),
            }
        }
        let _ = write!(
            self.out,
            "trailer\n<< /Size {count} /Root {root} 0 R /Info {info} 0 R{identifier} >>\nstartxref\n{xref}\n%%EOF\n"
        );
        self.out
    }
}

fn deflate(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    // Writing to a vector does not fail.
    let _ = encoder.write_all(data);
    encoder.finish().unwrap_or_default()
}

/// A number as PDF writes it: at most four decimals, no exponent.
pub(crate) fn num(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let text = format!("{:.4}", value);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" || text.is_empty() {
        "0".to_string()
    } else {
        text.to_string()
    }
}

/// A text string of PDF: literal for ASCII, UTF-16BE with a byte order mark otherwise.
fn text_string(text: &str) -> String {
    if text.chars().all(|c| (' '..='~').contains(&c)) {
        let mut out = String::from("(");
        for c in text.chars() {
            if matches!(c, '(' | ')' | '\\') {
                out.push('\\');
            }
            out.push(c);
        }
        out.push(')');
        out
    } else {
        let mut out = String::from("<FEFF");
        for unit in text.encode_utf16() {
            let _ = write!(out, "{unit:04X}");
        }
        out.push('>');
        out
    }
}

/// A PDF name made of the letters and digits of `text`.
fn name_of(text: &str) -> String {
    let name: String = text.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if name.is_empty() {
        "Font".to_string()
    } else {
        name
    }
}

/// How a font is embedded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FontKind {
    TrueType,
    Cff,
    /// No outlines PDF can embed (CFF2, bitmaps, no font data): the text is drawn, and written invisible so that it can
    /// still be selected and searched.
    NotEmbedded,
}

/// A font used by the document and the glyphs used of it.
struct FontUse {
    font: PageFont,
    tables: Option<FontTables>,
    metrics: Option<FontMetrics>,
    kind: FontKind,
    /// The text of each glyph used.
    glyphs: BTreeMap<u16, String>,
}

impl FontUse {
    fn new(font: PageFont) -> Self {
        let tables = load_font_tables(&font);
        let metrics = tables.as_ref().and_then(FontTables::metrics);
        let kind = match &tables {
            Some(tables) if metrics.is_some() && tables.has_truetype_outlines() => FontKind::TrueType,
            Some(tables) if metrics.is_some() && tables.has_cff_outlines() => FontKind::Cff,
            _ => FontKind::NotEmbedded,
        };
        Self { font, tables, metrics, kind, glyphs: BTreeMap::new() }
    }
}

/// The tags of the tables the writer reads.
const FONT_TABLES: [&[u8; 4]; 14] = [
    b"head", b"hhea", b"hmtx", b"maxp", b"loca", b"glyf", b"cvt ", b"fpgm", b"prep", b"CFF ", b"cmap", b"OS/2", b"name",
    b"post",
];

/// The tables of the font of a text run: from the backend's table access (always the face of
/// the typeface, also in a collection), else from its font data, choosing the face of a
/// collection by glyph count and family name.
pub(crate) fn load_font_tables(font: &PageFont) -> Option<FontTables> {
    let platform = font.typeface.platform_typeface();
    let tables: Vec<([u8; 4], Vec<u8>)> = FONT_TABLES
        .iter()
        .filter_map(|tag| {
            let memory = platform.try_get_table(OpenTypeTag::from_bytes(tag[0], tag[1], tag[2], tag[3]))?;
            Some((**tag, memory.span().to_vec()))
        })
        .collect();
    let from_tables = FontTables::from_tables(tables);
    if from_tables.get(b"head").is_some()
        && from_tables.get(b"maxp").is_some()
        && (from_tables.has_truetype_outlines() || from_tables.has_cff_outlines())
    {
        return Some(from_tables);
    }

    let mut data = Vec::new();
    platform.try_get_stream()?.read_to_end(&mut data).ok()?;
    let faces = FontTables::faces(&data);
    let glyph_count = font.typeface.glyph_count();
    let family = font.typeface.family_name().to_string();
    let same_count = |face: &&FontTables| face.glyph_count().is_some_and(|count| i32::from(count) == glyph_count);
    let chosen = faces
        .iter()
        .find(|face| same_count(face) && face.family_name().is_some_and(|name| name == family))
        .or_else(|| faces.iter().find(same_count))
        .or_else(|| faces.first())?;
    Some(chosen.clone())
}

/// What the pages of a document share: one resource dictionary for every page and form.
#[derive(Default)]
struct Resources {
    fonts: Vec<FontUse>,
    font_index: HashMap<usize, usize>,
    graphics_states: Vec<(u32, u32, Option<&'static str>)>,
    shadings: Vec<String>,
    /// The images and the object of each.
    images: Vec<(PageImageKey, u32)>,
    forms: Vec<u32>,
}

impl Resources {
    fn font(&mut self, font: &PageFont) -> usize {
        if let Some(&index) = self.font_index.get(&font.id()) {
            return index;
        }
        let index = self.fonts.len();
        self.fonts.push(FontUse::new(font.clone()));
        self.font_index.insert(font.id(), index);
        index
    }

    /// The graphics state of a fill and a stroke alpha, in thousandths, and of a way to mix colors.
    fn graphics_state(&mut self, fill: f64, stroke: f64, blend: Option<&'static str>) -> usize {
        let thousandths = |alpha: f64| (alpha.clamp(0.0, 1.0) * 1000.0).round() as u32;
        let key = (thousandths(fill), thousandths(stroke), blend);
        if let Some(index) = self.graphics_states.iter().position(|state| *state == key) {
            return index;
        }
        self.graphics_states.push(key);
        self.graphics_states.len() - 1
    }

    fn dictionary(&self, font_ids: &[u32]) -> String {
        let mut out = String::from("<< /ProcSet [/PDF /Text /ImageB /ImageC]");
        if !font_ids.is_empty() {
            out.push_str(" /Font <<");
            for (index, id) in font_ids.iter().enumerate() {
                let _ = write!(out, " /F{index} {id} 0 R");
            }
            out.push_str(" >>");
        }
        if !self.graphics_states.is_empty() {
            out.push_str(" /ExtGState <<");
            for (index, (fill, stroke, blend)) in self.graphics_states.iter().enumerate() {
                let blend = blend.map(|blend| format!(" /BM /{blend}")).unwrap_or_default();
                let _ = write!(
                    out,
                    " /GS{index} << /Type /ExtGState /ca {} /CA {}{blend} >>",
                    num(f64::from(*fill) / 1000.0),
                    num(f64::from(*stroke) / 1000.0)
                );
            }
            out.push_str(" >>");
        }
        if !self.shadings.is_empty() {
            out.push_str(" /Shading <<");
            for (index, shading) in self.shadings.iter().enumerate() {
                let _ = write!(out, " /Sh{index} {shading}");
            }
            out.push_str(" >>");
        }
        if !self.images.is_empty() || !self.forms.is_empty() {
            out.push_str(" /XObject <<");
            for (index, (_, id)) in self.images.iter().enumerate() {
                let _ = write!(out, " /Im{index} {id} 0 R");
            }
            for (index, id) in self.forms.iter().enumerate() {
                let _ = write!(out, " /Fm{index} {id} 0 R");
            }
            out.push_str(" >>");
        }
        out.push_str(" >>");
        out
    }
}

/// Writes the content stream of a page or a form.
struct Content<'a> {
    out: String,
    resources: &'a mut Resources,
    objects: &'a mut Objects,
    options: &'a PdfOptions,
    resources_id: u32,
    unsupported: &'a mut Vec<&'static str>,
    /// What marks the parts of a tagged document, where the commands are not in a marked sequence already.
    marking: Option<Marking<'a>>,
}

impl Content<'_> {
    fn note(&mut self, what: &'static str) {
        if !self.unsupported.contains(&what) {
            self.unsupported.push(what);
        }
    }

    fn gray(&self) -> bool {
        self.options.output_color != OutputColor::Color
    }

    /// The color components of the output color space.
    fn components(&self, color: Color) -> String {
        let (r, g, b) = (f64::from(color.r) / 255.0, f64::from(color.g) / 255.0, f64::from(color.b) / 255.0);
        if self.gray() {
            let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let luminance = if self.options.output_color == OutputColor::Monochrome {
                if luminance >= 0.5 { 1.0 } else { 0.0 }
            } else {
                luminance
            };
            num(luminance)
        } else {
            format!("{} {} {}", num(r), num(g), num(b))
        }
    }

    fn color_space(&self) -> &'static str {
        if self.gray() {
            "/DeviceGray"
        } else {
            "/DeviceRGB"
        }
    }

    fn set_fill_color(&mut self, color: Color) {
        let operator = if self.gray() { "g" } else { "rg" };
        let components = self.components(color);
        let _ = writeln!(self.out, "{components} {operator}");
    }

    fn set_stroke_color(&mut self, color: Color) {
        let operator = if self.gray() { "G" } else { "RG" };
        let components = self.components(color);
        let _ = writeln!(self.out, "{components} {operator}");
    }

    fn set_alpha(&mut self, fill: f64, stroke: f64) {
        let index = self.resources.graphics_state(fill, stroke, None);
        let _ = writeln!(self.out, "/GS{index} gs");
    }

    fn path(&mut self, path: &GeometryPath) {
        let mut current = Point::new(0.0, 0.0);
        let mut start = current;
        for segment in &path.segments {
            match *segment {
                GeometryPathSegment::MoveTo(point) => {
                    let _ = writeln!(self.out, "{} {} m", num(point.x), num(point.y));
                    current = point;
                    start = point;
                }
                GeometryPathSegment::LineTo(point) => {
                    let _ = writeln!(self.out, "{} {} l", num(point.x), num(point.y));
                    current = point;
                }
                GeometryPathSegment::QuadraticTo { control, point } => {
                    let c1 = Point::new(current.x + 2.0 / 3.0 * (control.x - current.x), current.y + 2.0 / 3.0 * (control.y - current.y));
                    let c2 = Point::new(point.x + 2.0 / 3.0 * (control.x - point.x), point.y + 2.0 / 3.0 * (control.y - point.y));
                    let _ = writeln!(
                        self.out,
                        "{} {} {} {} {} {} c",
                        num(c1.x),
                        num(c1.y),
                        num(c2.x),
                        num(c2.y),
                        num(point.x),
                        num(point.y)
                    );
                    current = point;
                }
                GeometryPathSegment::CubicTo { control1, control2, point } => {
                    let _ = writeln!(
                        self.out,
                        "{} {} {} {} {} {} c",
                        num(control1.x),
                        num(control1.y),
                        num(control2.x),
                        num(control2.y),
                        num(point.x),
                        num(point.y)
                    );
                    current = point;
                }
                GeometryPathSegment::Close => {
                    self.out.push_str("h\n");
                    current = start;
                }
            }
        }
    }

    fn clip(&mut self, path: &GeometryPath) {
        self.path(path);
        self.out.push_str(if path.fill_rule == FillRule::EvenOdd { "W* n\n" } else { "W n\n" });
    }

    fn transform(&mut self, matrix: &Matrix) {
        if *matrix != Matrix::IDENTITY {
            if matrix.m13 != 0.0 || matrix.m23 != 0.0 {
                self.note("perspective transform");
            }
            let _ = writeln!(
                self.out,
                "{} {} {} {} {} {} cm",
                num(matrix.m11),
                num(matrix.m12),
                num(matrix.m21),
                num(matrix.m22),
                num(matrix.m31),
                num(matrix.m32)
            );
        }
    }

    fn commands(&mut self, commands: &[PageCommand]) {
        for command in commands {
            let owned = self.marking.as_mut().map(|marking| marking.owned(command));
            match owned {
                None => self.command(command),
                Some(Owned::Nothing) => {}
                Some(Owned::One(mark)) => self.marked(mark, |content| content.command(command)),
                Some(Owned::Several) => match command {
                    PageCommand::Group(group) => self.group_of_parts(group),
                    PageCommand::Glyphs(run) => self.glyphs_of_parts(run),
                    _ => self.command(command),
                },
            }
        }
    }

    fn command(&mut self, command: &PageCommand) {
        match command {
            PageCommand::Group(group) => self.group(group),
            PageCommand::Fill { path, brush } => self.fill(path, brush),
            PageCommand::Stroke { path, pen } => self.stroke(path, pen),
            PageCommand::Glyphs(run) => self.glyphs(run),
            PageCommand::Image { image, opacity, source_rect, dest_rect } => {
                self.image(image, *opacity, *source_rect, *dest_rect)
            }
        }
    }

    /// Writes something that belongs to one part as a whole.
    fn marked(&mut self, mark: Mark, write: impl FnOnce(&mut Self)) {
        let mut marking = self.marking.take();
        if let Some(marking) = &mut marking {
            marking.begin(&mut self.out, mark);
        }
        write(self);
        self.marking = marking;
    }

    fn end_mark(&mut self) {
        if let Some(marking) = &mut self.marking {
            marking.end(&mut self.out);
        }
    }

    /// A group with content of several parts. The marked sequences begin and end inside of it.
    fn group_of_parts(&mut self, group: &PageGroup) {
        self.end_mark();
        let around = self.marking.as_ref().map_or(Matrix::IDENTITY, |marking| marking.matrix);
        let move_to = |content: &mut Self, matrix: Matrix| {
            if let Some(marking) = &mut content.marking {
                marking.matrix = matrix;
            }
        };
        move_to(self, group.transform * around);
        self.group(group);
        move_to(self, around);
    }

    /// A run of text with the glyphs of several parts, such as a link and the words before it.
    fn glyphs_of_parts(&mut self, run: &PageGlyphRun) {
        let Some(marking) = &self.marking else {
            return self.glyphs(run);
        };
        let marks: Vec<Mark> = run.glyphs.iter().map(|glyph| marking.glyph(run, glyph)).collect();
        let mut from = 0;
        for same in marks.chunk_by(|one, other| one == other) {
            let glyphs = run.glyphs[from..from + same.len()].to_vec();
            from += same.len();
            let part = PageGlyphRun { glyphs, font: run.font.clone(), brush: run.brush.clone(), ..*run };
            self.marked(same[0], |content| content.glyphs(&part));
        }
    }

    fn group(&mut self, group: &PageGroup) {
        let mut opacity = group.opacity;
        match &group.opacity_mask {
            Some((PageBrush::Solid(color), _)) => opacity *= f64::from(color.a) / 255.0,
            Some(_) => self.note("gradient opacity mask"),
            None => {}
        }
        if opacity <= 0.0 {
            return;
        }
        self.out.push_str("q\n");
        self.transform(&group.transform);
        if let Some(clip) = &group.clip {
            self.clip(&clip.path);
        }
        let blend = group.blend_name();
        if opacity < 1.0 || blend.is_some() {
            let form = self.form(&group.children);
            let state = self.resources.graphics_state(opacity, opacity, blend);
            let _ = writeln!(self.out, "/GS{state} gs\n/Fm{form} Do");
        } else {
            self.commands(&group.children);
            self.end_mark();
        }
        self.out.push_str("Q\n");
    }

    /// A transparency group of `children`: a form XObject drawn in the current space.
    fn form(&mut self, children: &[PageCommand]) -> usize {
        let mut inner = Content {
            out: String::new(),
            resources: &mut *self.resources,
            objects: &mut *self.objects,
            options: self.options,
            resources_id: self.resources_id,
            unsupported: &mut *self.unsupported,
            marking: None,
        };
        inner.commands(children);
        let data = inner.out;
        let id = self.objects.reserve();
        let entries = format!(
            "/Type /XObject /Subtype /Form /BBox [-100000 -100000 100000 100000] /Group << /S /Transparency /CS {} >> /Resources {} 0 R",
            self.color_space(),
            self.resources_id
        );
        self.objects.write_stream(id, &entries, data.as_bytes(), self.options.compress);
        self.resources.forms.push(id);
        self.resources.forms.len() - 1
    }

    fn fill(&mut self, path: &GeometryPath, brush: &PageBrush) {
        match brush {
            PageBrush::Solid(color) => {
                self.out.push_str("q\n");
                if color.a < 255 {
                    self.set_alpha(f64::from(color.a) / 255.0, 1.0);
                }
                self.set_fill_color(*color);
                self.path(path);
                self.out.push_str(if path.fill_rule == FillRule::EvenOdd { "f*\n" } else { "f\n" });
                self.out.push_str("Q\n");
            }
            PageBrush::LinearGradient { .. } | PageBrush::RadialGradient { .. } => {
                self.out.push_str("q\n");
                self.clip(path);
                self.gradient(brush);
                self.out.push_str("Q\n");
            }
        }
    }

    /// The color a stroke or text of `brush` is drawn in: gradients give their first stop.
    fn plain_color(&mut self, brush: &PageBrush, what: &'static str) -> Color {
        match brush {
            PageBrush::Solid(color) => *color,
            PageBrush::LinearGradient { stops, .. } | PageBrush::RadialGradient { stops, .. } => {
                self.note(what);
                stops.first().map_or(Color::from_rgb(0, 0, 0), |stop| stop.color)
            }
        }
    }

    fn stroke(&mut self, path: &GeometryPath, pen: &PagePen) {
        let color = self.plain_color(&pen.brush, "gradient stroke");
        self.out.push_str("q\n");
        if color.a < 255 {
            self.set_alpha(1.0, f64::from(color.a) / 255.0);
        }
        self.set_stroke_color(color);
        let cap = match pen.line_cap {
            PenLineCap::Flat => 0,
            PenLineCap::Round => 1,
            PenLineCap::Square => 2,
        };
        let join = match pen.line_join {
            PenLineJoin::Miter => 0,
            PenLineJoin::Round => 1,
            PenLineJoin::Bevel => 2,
        };
        let _ = writeln!(self.out, "{} w {cap} J {join} j {} M", num(pen.thickness), num(pen.miter_limit.max(1.0)));
        if let Some(dashes) = &pen.dashes {
            let lengths: Vec<String> = dashes.iter().map(|dash| num((dash * pen.thickness).max(0.0))).collect();
            let _ = writeln!(self.out, "[{}] {} d", lengths.join(" "), num(pen.dash_offset * pen.thickness));
        }
        self.path(path);
        self.out.push_str("S\nQ\n");
    }

    /// The shading function of `stops`: a stop at 0 and at 1, stitched linear pieces between.
    fn function(&self, stops: &[PageGradientStop]) -> String {
        let mut stops = stops.to_vec();
        if let Some(first) = stops.first().copied() {
            if first.offset > 0.0 {
                stops.insert(0, PageGradientStop { offset: 0.0, color: first.color });
            }
        }
        if let Some(last) = stops.last().copied() {
            if last.offset < 1.0 {
                stops.push(PageGradientStop { offset: 1.0, color: last.color });
            }
        }
        if stops.len() == 1 {
            stops.push(stops[0]);
        }
        let piece = |a: &PageGradientStop, b: &PageGradientStop| {
            format!(
                "<< /FunctionType 2 /Domain [0 1] /C0 [{}] /C1 [{}] /N 1 >>",
                self.components(a.color),
                self.components(b.color)
            )
        };
        if stops.len() == 2 {
            return piece(&stops[0], &stops[1]);
        }
        let functions: Vec<String> = stops.windows(2).map(|pair| piece(&pair[0], &pair[1])).collect();
        let bounds: Vec<String> = stops[1..stops.len() - 1].iter().map(|stop| num(stop.offset)).collect();
        let encode = vec!["0 1"; functions.len()].join(" ");
        format!(
            "<< /FunctionType 3 /Domain [0 1] /Functions [{}] /Bounds [{}] /Encode [{}] >>",
            functions.join(" "),
            bounds.join(" "),
            encode
        )
    }

    /// Paints a gradient over the current clip.
    fn gradient(&mut self, brush: &PageBrush) {
        let (stops, spread) = match brush {
            PageBrush::LinearGradient { stops, spread, .. } | PageBrush::RadialGradient { stops, spread, .. } => (stops, *spread),
            PageBrush::Solid(_) => return,
        };
        if spread != GradientSpreadMethod::Pad {
            self.note("gradient spread");
        }
        let alphas: Vec<u8> = stops.iter().map(|stop| stop.color.a).collect();
        let (min, max) = (alphas.iter().copied().min().unwrap_or(255), alphas.iter().copied().max().unwrap_or(255));
        if min != max {
            self.note("gradient with varying transparency");
        }
        let average = alphas.iter().map(|&a| f64::from(a)).sum::<f64>() / alphas.len().max(1) as f64 / 255.0;
        if average < 1.0 {
            self.set_alpha(average, average);
        }
        let function = self.function(stops);
        let shading = match brush {
            PageBrush::LinearGradient { start, end, .. } => format!(
                "<< /ShadingType 2 /ColorSpace {} /Coords [{} {} {} {}] /Function {} /Extend [true true] >>",
                self.color_space(),
                num(start.x),
                num(start.y),
                num(end.x),
                num(end.y),
                function
            ),
            PageBrush::RadialGradient { center, origin, radius_x, radius_y, .. } => {
                if !(*radius_x > 0.0 && *radius_y > 0.0) {
                    return;
                }
                // An ellipse is a circle of radius `radius_x` scaled vertically around the center.
                let k = radius_y / radius_x;
                let _ = writeln!(self.out, "1 0 0 {} 0 {} cm", num(k), num(center.y - k * center.y));
                let origin_y = (origin.y - center.y) / k + center.y;
                format!(
                    "<< /ShadingType 3 /ColorSpace {} /Coords [{} {} 0 {} {} {}] /Function {} /Extend [true true] >>",
                    self.color_space(),
                    num(origin.x),
                    num(origin_y),
                    num(center.x),
                    num(center.y),
                    num(*radius_x),
                    function
                )
            }
            PageBrush::Solid(_) => return,
        };
        self.resources.shadings.push(shading);
        let _ = writeln!(self.out, "/Sh{} sh", self.resources.shadings.len() - 1);
    }

    /// Draws a letter that cannot be written with its font. `has_text` says whether its text is written too.
    fn drawn_glyph(&mut self, run: &PageGlyphRun, glyph: &PageGlyph, has_text: bool) {
        let Some(drawn) = drawn_glyphs::draw(run, glyph) else {
            return;
        };
        if !has_text {
            let _ = writeln!(self.out, "/Span << /ActualText {} >> BDC", text_string(&glyph.text));
        }
        match drawn {
            Drawn::Shape(path) => self.fill(&path, &run.brush),
            Drawn::Picture(image, place) => {
                let source = Rect::new(0.0, 0.0, f64::from(image.width), f64::from(image.height));
                self.image(&image, 1.0, source, place);
            }
        }
        if !has_text {
            self.out.push_str("EMC\n");
        }
    }

    fn glyphs(&mut self, run: &PageGlyphRun) {
        if !(run.em_size > 0.0) {
            return;
        }
        // The first glyph of a font is the sign for a letter that it does not have.
        for glyphs in run.glyphs.chunk_by(|one, other| (one.id == 0) == (other.id == 0)) {
            if glyphs[0].id == 0 {
                glyphs.iter().for_each(|glyph| self.drawn_glyph(run, glyph, false));
            } else {
                self.written_glyphs(run, glyphs);
            }
        }
    }

    fn written_glyphs(&mut self, run: &PageGlyphRun, glyphs: &[PageGlyph]) {
        let index = self.resources.font(&run.font);
        let kind = self.resources.fonts[index].kind;
        {
            let used = &mut self.resources.fonts[index].glyphs;
            for glyph in glyphs {
                let text = used.entry(glyph.id).or_default();
                if text.is_empty() && !glyph.text.is_empty() {
                    text.clone_from(&glyph.text);
                }
            }
        }
        if kind == FontKind::NotEmbedded {
            self.note("font without embeddable outlines");
            glyphs.iter().for_each(|glyph| self.drawn_glyph(run, glyph, true));
        }
        let simulations = run.font.simulations();
        let bold = simulations.contains(FontSimulations::Bold);
        let slant = if simulations.contains(FontSimulations::Oblique) { OBLIQUE_SLANT } else { 0.0 };
        let color = self.plain_color(&run.brush, "gradient text");

        self.out.push_str("q\n");
        if color.a < 255 {
            let alpha = f64::from(color.a) / 255.0;
            self.set_alpha(alpha, alpha);
        }
        self.set_fill_color(color);
        let mode = if kind == FontKind::NotEmbedded {
            3
        } else if bold {
            self.set_stroke_color(color);
            let _ = writeln!(self.out, "{} w", num(run.em_size / 30.0));
            2
        } else {
            0
        };
        let _ = writeln!(self.out, "BT\n/F{index} {} Tf\n{mode} Tr", num(run.em_size));
        for glyph in glyphs {
            let x = run.origin.x + glyph.offset.x;
            let y = run.origin.y + glyph.offset.y;
            let _ = writeln!(self.out, "1 0 {} -1 {} {} Tm <{:04X}> Tj", num(slant), num(x), num(y), glyph.id);
        }
        self.out.push_str("ET\nQ\n");
    }

    /// The image object of `image`, written once per image.
    fn image_object(&mut self, image: &PageImageData) -> usize {
        let key = image.key();
        if let Some(index) = self.resources.images.iter().position(|(k, _)| *k == key) {
            return index;
        }
        let pixels = image.width as usize * image.height as usize;
        let gray = self.gray();
        let mut color = Vec::with_capacity(pixels * if gray { 1 } else { 3 });
        let mut alpha = Vec::with_capacity(pixels);
        for pixel in image.rgba.chunks_exact(4) {
            if gray {
                let luminance = 0.2126 * f64::from(pixel[0]) + 0.7152 * f64::from(pixel[1]) + 0.0722 * f64::from(pixel[2]);
                color.push(luminance.round().clamp(0.0, 255.0) as u8);
            } else {
                color.extend_from_slice(&pixel[..3]);
            }
            alpha.push(pixel[3]);
        }
        let mask = if image.is_opaque() {
            String::new()
        } else {
            let id = self.objects.reserve();
            let entries = format!(
                "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8",
                image.width, image.height
            );
            self.objects.write_stream(id, &entries, &alpha, self.options.compress);
            format!(" /SMask {id} 0 R")
        };
        let id = self.objects.reserve();
        let entries = format!(
            "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {} /BitsPerComponent 8{mask}",
            image.width,
            image.height,
            self.color_space()
        );
        self.objects.write_stream(id, &entries, &color, self.options.compress);
        self.resources.images.push((key, id));
        self.resources.images.len() - 1
    }

    fn image(&mut self, image: &PageImageData, opacity: f64, source: Rect, dest: Rect) {
        if image.width == 0 || image.height == 0 || source.width <= 0.0 || source.height <= 0.0 || dest.width <= 0.0 || dest.height <= 0.0 || opacity <= 0.0 {
            return;
        }
        let index = self.image_object(image);
        let scale_x = dest.width / source.width;
        let scale_y = dest.height / source.height;
        let full = Rect::new(
            dest.x - source.x * scale_x,
            dest.y - source.y * scale_y,
            f64::from(image.width) * scale_x,
            f64::from(image.height) * scale_y,
        );
        self.out.push_str("q\n");
        let _ = writeln!(self.out, "{} {} {} {} re W n", num(dest.x), num(dest.y), num(dest.width), num(dest.height));
        if opacity < 1.0 {
            self.set_alpha(opacity, opacity);
        }
        // The unit square of the image, top row first, onto the rectangle (y grows downwards).
        let _ = writeln!(
            self.out,
            "{} 0 0 {} {} {} cm\n/Im{index} Do\nQ",
            num(full.width),
            num(-full.height),
            num(full.x),
            num(full.y + full.height)
        );
    }
}

/// Writes recorded pages as a PDF document.
pub struct PdfDocumentWriter {
    objects: Objects,
    resources: Resources,
    resources_id: u32,
    pages_id: u32,
    pages: Vec<Page>,
    navigation: PdfNavigation,
    structure: Option<Structure>,
    options: PdfOptions,
    unsupported: Vec<&'static str>,
}

impl PdfDocumentWriter {
    /// A document with no page yet.
    pub fn new(options: PdfOptions) -> Self {
        let mut objects = Objects::new();
        let pages_id = objects.reserve();
        let resources_id = objects.reserve();
        Self {
            objects,
            resources: Resources::default(),
            resources_id,
            pages_id,
            pages: Vec::new(),
            navigation: PdfNavigation::default(),
            structure: None,
            options,
            unsupported: Vec::new(),
        }
    }

    /// Gives the document links and an outline. Those for pages that are not there are left out. A structure is used
    /// when it comes before the first page, because the content of the pages is marked with it.
    pub fn set_navigation(&mut self, mut navigation: PdfNavigation) {
        let structure = navigation.structure.take().filter(|_| self.pages.is_empty());
        self.structure = structure.map(|structure| Structure::new(structure, &mut self.objects));
        self.navigation = navigation;
    }

    /// The number of pages written.
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// What the pages had that PDF does not get: the items the recordings left out, and what the
    /// writer approximates (a gradient stroke drawn in its first color).
    pub fn unsupported(&self) -> &[&'static str] {
        &self.unsupported
    }

    /// Adds a page.
    pub fn add_page(&mut self, page: &RecordedPage) {
        for what in &page.unsupported {
            if !self.unsupported.contains(what) {
                self.unsupported.push(what);
            }
        }
        let width = page.page_size.width * POINTS_PER_DIP;
        let height = page.page_size.height * POINTS_PER_DIP;
        let mut content = Content {
            out: String::new(),
            resources: &mut self.resources,
            objects: &mut self.objects,
            options: &self.options,
            resources_id: self.resources_id,
            unsupported: &mut self.unsupported,
            marking: self.structure.as_ref().map(|structure| structure.marking(self.pages.len())),
        };
        // DIPs from the top left: PDF's points grow upwards from the bottom left.
        let _ = writeln!(content.out, "{} 0 0 {} 0 {} cm", num(POINTS_PER_DIP), num(-POINTS_PER_DIP), num(height));
        content.commands(&page.commands);
        content.end_mark();
        let data = content.out;
        let marks = content.marking.map(Marking::into_marks);
        if let (Some(structure), Some(marks)) = (&mut self.structure, marks) {
            structure.add_marks(self.pages.len(), marks);
        }

        let contents_id = self.objects.reserve();
        self.objects.write_stream(contents_id, "", data.as_bytes(), self.options.compress);
        let id = self.objects.reserve();
        self.pages.push(Page { id, contents: contents_id, width, height });
    }

    /// The bytes of the document.
    pub fn finish(mut self) -> Vec<u8> {
        let fonts = std::mem::take(&mut self.resources.fonts);
        let font_ids: Vec<u32> =
            fonts.iter().enumerate().map(|(index, font)| self.write_font(index, font)).collect();
        let dictionary = self.resources.dictionary(&font_ids);
        self.objects.write(self.resources_id, &dictionary);

        // The object and the page of each link.
        let mut written = vec![None; self.navigation.links.len()];
        for (index, page) in self.pages.iter().enumerate() {
            let structure = self.structure.as_ref();
            let mut more =
                self.navigation.write_links(&mut self.objects, &self.pages, index, structure, &mut written);
            if structure.is_some() {
                let _ = write!(more, " /StructParents {index} /Tabs /S");
            }
            self.objects.write(
                page.id,
                &format!(
                    "<< /Type /Page /Parent {} 0 R /MediaBox [0 0 {} {}] /Resources {} 0 R /Contents {} 0 R{more} >>",
                    self.pages_id,
                    num(page.width),
                    num(page.height),
                    self.resources_id,
                    page.contents
                ),
            );
        }
        let kids: Vec<String> = self.pages.iter().map(|page| format!("{} 0 R", page.id)).collect();
        self.objects.write(
            self.pages_id,
            &format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), self.pages.len()),
        );
        let mut more = self.navigation.write_outline(&mut self.objects, &self.pages);
        if let Some(structure) = &self.structure {
            more.push_str(&structure.write(&mut self.objects, &self.pages, &written));
            more.push_str(" /ViewerPreferences << /DisplayDocTitle true >>");
        }
        let conformance = self.options.is_archival.then(|| self.conformance(&fonts));
        if self.structure.is_some() || conformance.is_some() {
            more.push_str(&metadata::write_description(&mut self.objects, &self.options, conformance));
        }
        if conformance.is_some() {
            more.push_str(&metadata::write_colors(&mut self.objects, self.options.compress));
        }
        if let Some(language) = &self.options.language {
            let _ = write!(more, " /Lang {}", text_string(language));
        }
        let catalog = self.objects.reserve();
        self.objects.write(catalog, &format!("<< /Type /Catalog /Pages {} 0 R{more} >>", self.pages_id));
        let info = self.objects.reserve();
        let mut entries = format!("<< /Producer ({})", metadata::PRODUCER);
        let PdfOptions { title, author, subject, keywords, .. } = &self.options;
        for (name, text) in [("Title", title), ("Author", author), ("Subject", subject), ("Keywords", keywords)] {
            if let Some(text) = text {
                let _ = write!(entries, " /{name} {}", text_string(text));
            }
        }
        entries.push_str(" >>");
        self.objects.write(info, &entries);
        self.objects.finish(catalog, info, conformance.is_some())
    }

    /// The level of PDF/A-2 that the document has.
    fn conformance(&self, fonts: &[FontUse]) -> char {
        // Letters of the private area have no meaning that others know.
        let is_known = |text: &String| !text.is_empty() && !text.chars().any(|c| matches!(c, '\u{E000}'..='\u{F8FF}'));
        let is_text = fonts.iter().all(|font| font.glyphs.values().all(is_known));
        match self.structure.is_some() && self.options.language.is_some() && is_text {
            true => 'A',
            false => 'B',
        }
    }

    /// Writes the objects of a font and returns its Type0 font.
    fn write_font(&mut self, index: usize, font: &FontUse) -> u32 {
        // A subset tag of six capitals, from the index of the font.
        let mut tag = String::new();
        let mut value = index;
        for _ in 0..6 {
            tag.insert(0, (b'A' + (value % 26) as u8) as char);
            value /= 26;
        }
        let family = font.tables.as_ref().and_then(FontTables::family_name).unwrap_or_else(|| font.font.typeface.family_name().to_string());
        let base_name = format!("{tag}+{}", name_of(&family));
        let simulations = font.font.simulations();
        let compress = self.options.compress;

        // Widths, in thousandths of an em.
        let mut widths = String::new();
        if let Some(metrics) = &font.metrics {
            let mut run: Vec<String> = Vec::new();
            let mut run_start: Option<u16> = None;
            let mut previous: Option<u16> = None;
            for &glyph in font.glyphs.keys() {
                let width = metrics.advances.get(glyph as usize).map_or(0.0, |&advance| metrics.to_glyph_space(f64::from(advance)));
                if previous.is_some_and(|p| p + 1 == glyph) {
                    run.push(num(width.round()));
                } else {
                    if let Some(start) = run_start {
                        let _ = write!(widths, "{start} [{}] ", run.join(" "));
                    }
                    run = vec![num(width.round())];
                    run_start = Some(glyph);
                }
                previous = Some(glyph);
            }
            if let Some(start) = run_start {
                let _ = write!(widths, "{start} [{}]", run.join(" "));
            }
        }

        // The font program.
        let program = match (font.kind, &font.tables) {
            (FontKind::TrueType, Some(tables)) => {
                let used: BTreeSet<u16> = font.glyphs.keys().copied().collect();
                tables.subset_truetype(&used).map(|data| {
                    let id = self.objects.reserve();
                    self.objects.write_stream(id, &format!("/Length1 {}", data.len()), &data, compress);
                    format!(" /FontFile2 {id} 0 R")
                })
            }
            (FontKind::Cff, Some(tables)) => tables.opentype_cff().map(|data| {
                let id = self.objects.reserve();
                self.objects.write_stream(id, "/Subtype /OpenType", &data, compress);
                format!(" /FontFile3 {id} 0 R")
            }),
            _ => None,
        };

        // The descriptor.
        let descriptor_id = self.objects.reserve();
        let (bbox, ascent, descent, cap_height, italic_angle, fixed) = match &font.metrics {
            Some(metrics) => {
                let scale = |value: i16| num(metrics.to_glyph_space(f64::from(value)).round());
                (
                    format!("[{} {} {} {}]", scale(metrics.bbox[0]), scale(metrics.bbox[1]), scale(metrics.bbox[2]), scale(metrics.bbox[3])),
                    scale(metrics.ascent),
                    scale(metrics.descent),
                    scale(metrics.cap_height),
                    metrics.italic_angle,
                    metrics.is_fixed_pitch,
                )
            }
            None => ("[0 -250 1000 1000]".to_string(), "800".to_string(), "-200".to_string(), "700".to_string(), 0.0, false),
        };
        let italic = italic_angle != 0.0 || simulations.contains(FontSimulations::Oblique);
        let flags = 4 | if fixed { 1 } else { 0 } | if italic { 64 } else { 0 };
        let italic_angle = if italic_angle == 0.0 && simulations.contains(FontSimulations::Oblique) { -11.3 } else { italic_angle };
        let stem = if simulations.contains(FontSimulations::Bold) { 120 } else { 80 };
        self.objects.write(
            descriptor_id,
            &format!(
                "<< /Type /FontDescriptor /FontName /{base_name} /Flags {flags} /FontBBox {bbox} /ItalicAngle {} /Ascent {ascent} /Descent {descent} /CapHeight {cap_height} /StemV {stem}{} >>",
                num(italic_angle),
                program.as_deref().unwrap_or("")
            ),
        );

        // The CID font, its ToUnicode map and the Type0 font.
        let cid_id = self.objects.reserve();
        let subtype = if font.kind == FontKind::Cff { "CIDFontType0" } else { "CIDFontType2" };
        let cid_to_gid = if font.kind == FontKind::Cff { "" } else { " /CIDToGIDMap /Identity" };
        self.objects.write(
            cid_id,
            &format!(
                "<< /Type /Font /Subtype /{subtype} /BaseFont /{base_name} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor_id} 0 R /W [{widths}]{cid_to_gid} >>"
            ),
        );
        let to_unicode_id = self.objects.reserve();
        let cmap = to_unicode_cmap(&font.glyphs);
        self.objects.write_stream(to_unicode_id, "", cmap.as_bytes(), compress);
        let font_id = self.objects.reserve();
        self.objects.write(
            font_id,
            &format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /{base_name} /Encoding /Identity-H /DescendantFonts [{cid_id} 0 R] /ToUnicode {to_unicode_id} 0 R >>"
            ),
        );
        font_id
    }
}

/// The ToUnicode CMap of the glyphs of a font: each glyph id to the characters it stands for.
fn to_unicode_cmap(glyphs: &BTreeMap<u16, String>) -> String {
    let mut out = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let mapped: Vec<(&u16, &String)> = glyphs.iter().filter(|(_, text)| !text.is_empty()).collect();
    for chunk in mapped.chunks(100) {
        let _ = writeln!(out, "{} beginbfchar", chunk.len());
        for (glyph, text) in chunk {
            let mut hex = String::new();
            for unit in text.encode_utf16() {
                let _ = write!(hex, "{unit:04X}");
            }
            let _ = writeln!(out, "<{glyph:04X}> <{hex}>");
        }
        out.push_str("endbfchar\n");
    }
    out.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    out
}

/// Writes `pages` as a PDF document.
pub fn write_pdf_document(pages: &[RecordedPage], options: PdfOptions) -> Vec<u8> {
    let mut writer = PdfDocumentWriter::new(options);
    for page in pages {
        writer.add_page(page);
    }
    writer.finish()
}
