//! The XPS writer: recorded pages to an XPS document (the XML Paper Specification, ECMA-388),
//! the vector format of Windows' print pipeline, as WPF writes it with `XpsDocumentWriter`.
//!
//! XPS pages are in DIPs from the top left, as the recordings are: groups are canvases with a
//! render transform, a clip and an opacity; fills and strokes are paths with solid, linear and
//! radial gradient brushes; text is `Glyphs` with the font embedded (a TrueType subset, the glyph
//! ids kept, or CFF outlines whole) and the characters when each glyph has one; images are PNG
//! parts. The document carries the job's print ticket in the Print Schema. The output is
//! deterministic.

pub(crate) mod package;

use crate::page_recording::{PageBrush, PageCommand, PageFont, PageGlyphRun, PageGroup, PageImageData, PageImageKey, PagePen, RecordedPage};
use crate::pdf::num;
use crate::pdf::sfnt::{FontMetrics, FontTables};
use crate::print_ticket::PrintTicket;
use ferroui_base::media::{Color, FillRule, FontSimulations, GeometryPath, GeometryPathSegment, GradientSpreadMethod, PenLineCap, PenLineJoin};
use ferroui_base::{Matrix, Rect};
use package::{encode_png_rgba, ZipWriter};
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

/// The options of an XPS document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct XpsOptions {
    /// The ticket of the job, written as the job's Print Schema ticket.
    pub ticket: Option<PrintTicket>,
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' && c != '\r' => {}
            c => out.push(c),
        }
    }
    out
}

fn color(color: Color) -> String {
    format!("#{:02X}{:02X}{:02X}{:02X}", color.a, color.r, color.g, color.b)
}

fn point(x: f64, y: f64) -> String {
    format!("{},{}", num(x), num(y))
}

/// The abbreviated geometry syntax of a path, with its fill rule (`F0` even-odd, `F1` nonzero).
fn path_data(path: &GeometryPath) -> String {
    let mut out = String::from(if path.fill_rule == FillRule::EvenOdd { "F0" } else { "F1" });
    for segment in &path.segments {
        match *segment {
            GeometryPathSegment::MoveTo(p) => {
                let _ = write!(out, " M {}", point(p.x, p.y));
            }
            GeometryPathSegment::LineTo(p) => {
                let _ = write!(out, " L {}", point(p.x, p.y));
            }
            GeometryPathSegment::QuadraticTo { control, point: p } => {
                let _ = write!(out, " Q {} {}", point(control.x, control.y), point(p.x, p.y));
            }
            GeometryPathSegment::CubicTo { control1, control2, point: p } => {
                let _ = write!(
                    out,
                    " C {} {} {}",
                    point(control1.x, control1.y),
                    point(control2.x, control2.y),
                    point(p.x, p.y)
                );
            }
            GeometryPathSegment::Close => out.push_str(" Z"),
        }
    }
    out
}

fn spread(value: GradientSpreadMethod) -> &'static str {
    match value {
        GradientSpreadMethod::Pad => "Pad",
        GradientSpreadMethod::Reflect => "Reflect",
        GradientSpreadMethod::Repeat => "Repeat",
    }
}

/// A brush as an attribute value (a solid color) or as a property element of `owner.property`.
enum BrushMarkup {
    Attribute(String),
    Element(String),
}

fn brush_markup(brush: &PageBrush, owner: &str, property: &str) -> BrushMarkup {
    let stops = |stops: &[crate::PageGradientStop], kind: &str| -> String {
        let mut stops = stops.to_vec();
        if stops.len() == 1 {
            stops.push(stops[0]);
        }
        let mut out = format!("<{kind}.GradientStops>");
        for stop in stops {
            let _ = write!(out, "<GradientStop Color=\"{}\" Offset=\"{}\" />", color(stop.color), num(stop.offset));
        }
        let _ = write!(out, "</{kind}.GradientStops>");
        out
    };
    match brush {
        PageBrush::Solid(c) => BrushMarkup::Attribute(color(*c)),
        PageBrush::LinearGradient { start, end, stops: s, spread: m } => BrushMarkup::Element(format!(
            "<{owner}.{property}><LinearGradientBrush MappingMode=\"Absolute\" StartPoint=\"{}\" EndPoint=\"{}\" SpreadMethod=\"{}\">{}</LinearGradientBrush></{owner}.{property}>",
            point(start.x, start.y),
            point(end.x, end.y),
            spread(*m),
            stops(s, "LinearGradientBrush")
        )),
        PageBrush::RadialGradient { center, origin, radius_x, radius_y, stops: s, spread: m } => BrushMarkup::Element(format!(
            "<{owner}.{property}><RadialGradientBrush MappingMode=\"Absolute\" Center=\"{}\" GradientOrigin=\"{}\" RadiusX=\"{}\" RadiusY=\"{}\" SpreadMethod=\"{}\">{}</RadialGradientBrush></{owner}.{property}>",
            point(center.x, center.y),
            point(origin.x, origin.y),
            num(*radius_x),
            num(*radius_y),
            spread(*m),
            stops(s, "RadialGradientBrush")
        )),
    }
}

/// A font used by the document.
struct XpsFont {
    tables: Option<FontTables>,
    metrics: Option<FontMetrics>,
    glyphs: BTreeSet<u16>,
    simulations: FontSimulations,
}

/// The parts the pages share: fonts and images.
#[derive(Default)]
struct Resources {
    fonts: Vec<XpsFont>,
    font_index: HashMap<usize, usize>,
    images: Vec<(PageImageKey, Vec<u8>)>,
}

impl Resources {
    fn font(&mut self, font: &PageFont) -> usize {
        if let Some(&index) = self.font_index.get(&font.id()) {
            return index;
        }
        let tables = crate::pdf::load_font_tables(font);
        let metrics = tables.as_ref().and_then(FontTables::metrics);
        self.fonts.push(XpsFont { tables, metrics, glyphs: BTreeSet::new(), simulations: font.simulations() });
        self.font_index.insert(font.id(), self.fonts.len() - 1);
        self.fonts.len() - 1
    }

    fn embeddable(&self, index: usize) -> bool {
        let font = &self.fonts[index];
        font.metrics.is_some()
            && font.tables.as_ref().is_some_and(|tables| tables.has_truetype_outlines() || tables.has_cff_outlines())
    }

    fn image(&mut self, image: &PageImageData) -> usize {
        let key = image.key();
        if let Some(index) = self.images.iter().position(|(k, _)| *k == key) {
            return index;
        }
        self.images.push((key, encode_png_rgba(image.width, image.height, &image.rgba)));
        self.images.len() - 1
    }
}

fn font_part(index: usize) -> String {
    format!("/Resources/Fonts/{index}.ttf")
}

fn image_part(index: usize) -> String {
    format!("/Resources/Images/{index}.png")
}

/// Writes the markup of one page.
struct Page<'a> {
    out: String,
    resources: &'a mut Resources,
    used_fonts: BTreeSet<usize>,
    used_images: BTreeSet<usize>,
    unsupported: &'a mut Vec<&'static str>,
}

impl Page<'_> {
    fn note(&mut self, what: &'static str) {
        if !self.unsupported.contains(&what) {
            self.unsupported.push(what);
        }
    }

    fn commands(&mut self, commands: &[PageCommand]) {
        for command in commands {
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
    }

    fn group(&mut self, group: &PageGroup) {
        let mut opacity = group.opacity;
        match &group.opacity_mask {
            Some((PageBrush::Solid(c), _)) => opacity *= f64::from(c.a) / 255.0,
            Some(_) => self.note("gradient opacity mask"),
            None => {}
        }
        if group.blend_name().is_some() {
            // XPS can only cover what is below: then that stays readable.
            self.note("blending");
            opacity *= 0.5;
        }
        if opacity <= 0.0 {
            return;
        }
        self.out.push_str("<Canvas");
        let m: Matrix = group.transform;
        if m != Matrix::IDENTITY {
            let _ = write!(
                self.out,
                " RenderTransform=\"{},{},{},{},{},{}\"",
                num(m.m11),
                num(m.m12),
                num(m.m21),
                num(m.m22),
                num(m.m31),
                num(m.m32)
            );
        }
        if let Some(clip) = &group.clip {
            let _ = write!(self.out, " Clip=\"{}\"", path_data(&clip.path));
        }
        if opacity < 1.0 {
            let _ = write!(self.out, " Opacity=\"{}\"", num(opacity));
        }
        self.out.push('>');
        self.commands(&group.children);
        self.out.push_str("</Canvas>");
    }

    fn fill(&mut self, path: &GeometryPath, brush: &PageBrush) {
        match brush_markup(brush, "Path", "Fill") {
            BrushMarkup::Attribute(value) => {
                let _ = write!(self.out, "<Path Data=\"{}\" Fill=\"{value}\" />", path_data(path));
            }
            BrushMarkup::Element(element) => {
                let _ = write!(self.out, "<Path Data=\"{}\">{element}</Path>", path_data(path));
            }
        }
    }

    fn stroke(&mut self, path: &GeometryPath, pen: &PagePen) {
        let cap = match pen.line_cap {
            PenLineCap::Flat => "Flat",
            PenLineCap::Round => "Round",
            PenLineCap::Square => "Square",
        };
        let join = match pen.line_join {
            PenLineJoin::Miter => "Miter",
            PenLineJoin::Round => "Round",
            PenLineJoin::Bevel => "Bevel",
        };
        let mut attributes = format!(
            " StrokeThickness=\"{}\" StrokeStartLineCap=\"{cap}\" StrokeEndLineCap=\"{cap}\" StrokeDashCap=\"{cap}\" StrokeLineJoin=\"{join}\" StrokeMiterLimit=\"{}\"",
            num(pen.thickness),
            num(pen.miter_limit.max(1.0))
        );
        if let Some(dashes) = &pen.dashes {
            let values: Vec<String> = dashes.iter().map(|dash| num(dash.max(0.0))).collect();
            let _ = write!(attributes, " StrokeDashArray=\"{}\" StrokeDashOffset=\"{}\"", values.join(" "), num(pen.dash_offset));
        }
        match brush_markup(&pen.brush, "Path", "Stroke") {
            BrushMarkup::Attribute(value) => {
                let _ = write!(self.out, "<Path Data=\"{}\" Stroke=\"{value}\"{attributes} />", path_data(path));
            }
            BrushMarkup::Element(element) => {
                let _ = write!(self.out, "<Path Data=\"{}\"{attributes}>{element}</Path>", path_data(path));
            }
        }
    }

    fn glyphs(&mut self, run: &PageGlyphRun) {
        if run.glyphs.is_empty() || !(run.em_size > 0.0) {
            return;
        }
        let index = self.resources.font(&run.font);
        if !self.resources.embeddable(index) {
            self.note("font without embeddable outlines");
            return;
        }
        self.used_fonts.insert(index);
        let font = &mut self.resources.fonts[index];
        font.glyphs.extend(run.glyphs.iter().map(|glyph| glyph.id));
        let metrics = font.metrics.as_ref().expect("an embeddable font has metrics");
        let simulations = font.simulations;

        // Advances in hundredths of an em, from the positions of the glyphs; the last glyph keeps
        // the advance of the font.
        let em = run.em_size;
        let mut indices = Vec::with_capacity(run.glyphs.len());
        for (i, glyph) in run.glyphs.iter().enumerate() {
            let advance = match run.glyphs.get(i + 1) {
                Some(next) => (next.offset.x - glyph.offset.x) / em * 100.0,
                None => metrics.advances.get(glyph.id as usize).map_or(0.0, |&a| f64::from(a) * 100.0 / f64::from(metrics.units_per_em)),
            };
            let v_offset = -(glyph.offset.y - run.glyphs[0].offset.y) / em * 100.0;
            if v_offset.abs() > 1e-6 {
                indices.push(format!("{},{},0,{}", glyph.id, num(advance), num(v_offset)));
            } else {
                indices.push(format!("{},{}", glyph.id, num(advance)));
            }
        }
        // The characters, when each glyph stands for one: readers extract them.
        let one_each = run.glyphs.iter().all(|glyph| glyph.text.encode_utf16().count() == 1);
        let unicode = if one_each {
            let text: String = run.glyphs.iter().map(|glyph| glyph.text.as_str()).collect();
            let text = if text.starts_with('{') { format!("{{}}{text}") } else { text };
            format!(" UnicodeString=\"{}\"", escape(&text))
        } else {
            self.note("text whose glyphs are not one character each");
            String::new()
        };
        let simulation = match (simulations.contains(FontSimulations::Bold), simulations.contains(FontSimulations::Oblique)) {
            (true, true) => " StyleSimulations=\"BoldItalicSimulation\"",
            (true, false) => " StyleSimulations=\"BoldSimulation\"",
            (false, true) => " StyleSimulations=\"ItalicSimulation\"",
            (false, false) => "",
        };
        let fill = match &run.brush {
            PageBrush::Solid(c) => color(*c),
            PageBrush::LinearGradient { stops, .. } | PageBrush::RadialGradient { stops, .. } => {
                self.note("gradient text");
                color(stops.first().map_or(Color::from_rgb(0, 0, 0), |stop| stop.color))
            }
        };
        let _ = write!(
            self.out,
            "<Glyphs FontUri=\"{}\" FontRenderingEmSize=\"{}\" OriginX=\"{}\" OriginY=\"{}\" Indices=\"{}\"{unicode}{simulation} Fill=\"{fill}\" />",
            font_part(index),
            num(em),
            num(run.origin.x + run.glyphs[0].offset.x),
            num(run.origin.y + run.glyphs[0].offset.y),
            indices.join(";")
        );
    }

    fn image(&mut self, image: &PageImageData, opacity: f64, source: Rect, dest: Rect) {
        if image.width == 0 || image.height == 0 || source.width <= 0.0 || source.height <= 0.0 || dest.width <= 0.0 || dest.height <= 0.0 || opacity <= 0.0 {
            return;
        }
        let index = self.resources.image(image);
        self.used_images.insert(index);
        let opacity = if opacity < 1.0 { format!(" Opacity=\"{}\"", num(opacity)) } else { String::new() };
        let _ = write!(
            self.out,
            "<Path Data=\"M {} L {} L {} L {} Z\"{opacity}><Path.Fill><ImageBrush ImageSource=\"{}\" Viewbox=\"{},{},{},{}\" ViewboxUnits=\"Absolute\" Viewport=\"{},{},{},{}\" ViewportUnits=\"Absolute\" TileMode=\"None\" /></Path.Fill></Path>",
            point(dest.x, dest.y),
            point(dest.x + dest.width, dest.y),
            point(dest.x + dest.width, dest.y + dest.height),
            point(dest.x, dest.y + dest.height),
            image_part(index),
            num(source.x),
            num(source.y),
            num(source.width),
            num(source.height),
            num(dest.x),
            num(dest.y),
            num(dest.width),
            num(dest.height)
        );
    }
}

/// Writes recorded pages as an XPS document.
#[derive(Default)]
pub struct XpsDocumentWriter {
    pages: Vec<(String, BTreeSet<usize>, BTreeSet<usize>)>,
    resources: Resources,
    options: XpsOptions,
    unsupported: Vec<&'static str>,
}

impl XpsDocumentWriter {
    /// A document with no page yet.
    pub fn new(options: XpsOptions) -> Self {
        Self { options, ..Self::default() }
    }

    /// The number of pages written.
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// What the pages had that the XPS document does not get.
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
        let mut writer = Page {
            out: String::new(),
            resources: &mut self.resources,
            used_fonts: BTreeSet::new(),
            used_images: BTreeSet::new(),
            unsupported: &mut self.unsupported,
        };
        let _ = write!(
            writer.out,
            "<FixedPage Width=\"{}\" Height=\"{}\" xmlns=\"http://schemas.microsoft.com/xps/2005/06\" xml:lang=\"und\">",
            num(page.page_size.width),
            num(page.page_size.height)
        );
        writer.commands(&page.commands);
        writer.out.push_str("</FixedPage>");
        let Page { out, used_fonts, used_images, .. } = writer;
        self.pages.push((out, used_fonts, used_images));
    }

    /// The bytes of the document (a ZIP package).
    pub fn finish(self) -> Vec<u8> {
        const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
        const REQUIRED: &str = "http://schemas.microsoft.com/xps/2005/06/required-resource";
        let mut zip = ZipWriter::new();
        zip.add(
            "[Content_Types].xml",
            concat!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
                "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">",
                "<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\" />",
                "<Default Extension=\"fdseq\" ContentType=\"application/vnd.ms-package.xps-fixeddocumentsequence+xml\" />",
                "<Default Extension=\"fdoc\" ContentType=\"application/vnd.ms-package.xps-fixeddocument+xml\" />",
                "<Default Extension=\"fpage\" ContentType=\"application/vnd.ms-package.xps-fixedpage+xml\" />",
                "<Default Extension=\"ttf\" ContentType=\"application/vnd.ms-opentype\" />",
                "<Default Extension=\"png\" ContentType=\"image/png\" />",
                "<Default Extension=\"xml\" ContentType=\"application/vnd.ms-printing.printticket+xml\" />",
                "</Types>"
            )
            .as_bytes(),
            true,
        );
        zip.add(
            "_rels/.rels",
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"{RELATIONSHIPS}\"><Relationship Id=\"R0\" Type=\"http://schemas.microsoft.com/xps/2005/06/fixedrepresentation\" Target=\"/FixedDocumentSequence.fdseq\" /></Relationships>"
            )
            .as_bytes(),
            true,
        );
        zip.add(
            "FixedDocumentSequence.fdseq",
            b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<FixedDocumentSequence xmlns=\"http://schemas.microsoft.com/xps/2005/06\"><DocumentReference Source=\"/Documents/1/FixedDocument.fdoc\" /></FixedDocumentSequence>",
            true,
        );
        if let Some(ticket) = &self.options.ticket {
            zip.add(
                "_rels/FixedDocumentSequence.fdseq.rels",
                format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"{RELATIONSHIPS}\"><Relationship Id=\"R0\" Type=\"http://schemas.microsoft.com/xps/2005/06/printticket\" Target=\"/Metadata/Job_PT.xml\" /></Relationships>"
                )
                .as_bytes(),
                true,
            );
            zip.add("Metadata/Job_PT.xml", crate::print_schema::to_print_schema(ticket).as_bytes(), true);
        }
        let mut document = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<FixedDocument xmlns=\"http://schemas.microsoft.com/xps/2005/06\">",
        );
        for number in 1..=self.pages.len() {
            let _ = write!(document, "<PageContent Source=\"Pages/{number}.fpage\" />");
        }
        document.push_str("</FixedDocument>");
        zip.add("Documents/1/FixedDocument.fdoc", document.as_bytes(), true);

        for (index, (markup, fonts, images)) in self.pages.iter().enumerate() {
            let number = index + 1;
            zip.add(&format!("Documents/1/Pages/{number}.fpage"), markup.as_bytes(), true);
            let mut rels = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"{RELATIONSHIPS}\">");
            let mut id = 0;
            for font in fonts {
                let _ = write!(rels, "<Relationship Id=\"R{id}\" Type=\"{REQUIRED}\" Target=\"{}\" />", font_part(*font));
                id += 1;
            }
            for image in images {
                let _ = write!(rels, "<Relationship Id=\"R{id}\" Type=\"{REQUIRED}\" Target=\"{}\" />", image_part(*image));
                id += 1;
            }
            rels.push_str("</Relationships>");
            zip.add(&format!("Documents/1/Pages/_rels/{number}.fpage.rels"), rels.as_bytes(), true);
        }

        for (index, font) in self.resources.fonts.iter().enumerate() {
            let program = font.tables.as_ref().and_then(|tables| {
                if tables.has_truetype_outlines() {
                    tables.subset_truetype(&font.glyphs)
                } else {
                    tables.opentype_cff()
                }
            });
            if let Some(program) = program {
                zip.add(&font_part(index), &program, true);
            }
        }
        for (index, (_, png)) in self.resources.images.iter().enumerate() {
            // A PNG is compressed already.
            zip.add(&image_part(index), png, false);
        }
        zip.finish()
    }
}

/// Writes `pages` as an XPS document.
pub fn write_xps_document(pages: &[RecordedPage], options: XpsOptions) -> Vec<u8> {
    let mut writer = XpsDocumentWriter::new(options);
    for page in pages {
        writer.add_page(page);
    }
    writer.finish()
}

/// The text of the pages of an XPS document as `Glyphs` carry it (for tests).
#[cfg(test)]
pub(crate) fn glyph_texts(markup: &str) -> Vec<String> {
    let mut texts = Vec::new();
    let mut rest = markup;
    while let Some(at) = rest.find("UnicodeString=\"") {
        let after = &rest[at + 15..];
        let end = after.find('"').unwrap_or(after.len());
        texts.push(after[..end].to_string());
        rest = &after[end..];
    }
    texts
}
