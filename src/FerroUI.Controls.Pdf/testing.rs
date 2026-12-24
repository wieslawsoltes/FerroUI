//! Small PDF documents written in code: the tests of this crate and the pixel comparison harness
//! (`tests/FerroUI.Controls.Pdf.Comparison`) use them, so that no test downloads a document.
//!
//! Each document exercises one feature the conversion maps onto the drawing context; together
//! they are the generated part of the test corpus (docs/pdf.md, "Test corpus").

use std::fmt::Write as _;

/// Serialises the tests that use PDFium. PDFium is not thread-safe and keeps process-wide state (its
/// font mapper and caches): the control uses it from the UI thread only, while the test harness runs
/// tests on parallel threads, so every test that opens a document holds this lock while it does.
pub fn pdfium_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Writes a PDF file object by object, with a correct cross-reference table.
#[derive(Default)]
pub struct PdfWriter {
    objects: Vec<Option<Vec<u8>>>,
}

impl PdfWriter {
    /// An empty file.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reserves an object number, to refer to an object before it is written.
    pub fn reserve(&mut self) -> u32 {
        self.objects.push(None);
        self.objects.len() as u32
    }

    /// Writes the body of a reserved object.
    pub fn set(&mut self, number: u32, body: impl Into<Vec<u8>>) {
        self.objects[number as usize - 1] = Some(body.into());
    }

    /// Adds an object and returns its number.
    pub fn add(&mut self, body: impl Into<Vec<u8>>) -> u32 {
        let number = self.reserve();
        self.set(number, body);
        number
    }

    /// Adds a stream with the entries of `dictionary` (without `Length`) and returns its number.
    pub fn add_stream(&mut self, dictionary: &str, data: &[u8]) -> u32 {
        let mut body = format!("<< {dictionary} /Length {} >>\nstream\n", data.len()).into_bytes();
        body.extend_from_slice(data);
        body.extend_from_slice(b"\nendstream");
        self.add(body)
    }

    /// The file, with `catalog` as its root.
    ///
    /// # Panics
    /// Panics if a reserved object was not written.
    pub fn finish(self, catalog: u32) -> Vec<u8> {
        let mut pdf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets = Vec::with_capacity(self.objects.len());
        for (index, body) in self.objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
            pdf.extend_from_slice(body.as_ref().unwrap_or_else(|| panic!("object {} was not written", index + 1)));
            pdf.extend_from_slice(b"\nendobj\n");
        }
        let xref = pdf.len();
        let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", self.objects.len() + 1);
        for offset in offsets {
            writeln!(table, "{offset:010} 00000 n ").expect("write to a string");
        }
        write!(table, "trailer\n<< /Size {} /Root {catalog} 0 R >>\nstartxref\n{xref}\n%%EOF\n", self.objects.len() + 1)
            .expect("write to a string");
        pdf.extend_from_slice(table.as_bytes());
        pdf
    }
}

/// A page of a generated document.
pub struct TestPage {
    /// The media box's width and height in points.
    pub size: (f64, f64),
    /// The content stream.
    pub content: String,
    /// The entries of the resource dictionary, with references made by [`PdfWriter`].
    pub resources: String,
    /// Extra entries of the page dictionary (`/Rotate 90`, `/Annots [...]`).
    pub extra: String,
}

impl TestPage {
    /// A page of `width` x `height` points drawing `content` without resources.
    pub fn new(width: f64, height: f64, content: impl Into<String>) -> Self {
        Self { size: (width, height), content: content.into(), resources: String::new(), extra: String::new() }
    }
}

/// Writes a document with `pages` into `writer` (which may already hold the pages' resources).
pub fn write_document(mut writer: PdfWriter, pages: Vec<TestPage>) -> Vec<u8> {
    let catalog = writer.reserve();
    let tree = writer.reserve();
    let mut kids = String::new();
    for page in pages {
        let contents = writer.add_stream("", page.content.as_bytes());
        let number = writer.add(format!(
            "<< /Type /Page /Parent {tree} 0 R /MediaBox [0 0 {} {}] /Contents {contents} 0 R /Resources << {} >> {} >>",
            page.size.0, page.size.1, page.resources, page.extra
        ));
        write!(kids, "{number} 0 R ").expect("write to a string");
    }
    let count = kids.split_whitespace().count() / 3;
    writer.set(tree, format!("<< /Type /Pages /Kids [{kids}] /Count {count} >>"));
    writer.set(catalog, format!("<< /Type /Catalog /Pages {tree} 0 R >>"));
    writer.finish(catalog)
}

/// A one-page document.
pub fn single_page(width: f64, height: f64, content: &str) -> Vec<u8> {
    write_document(PdfWriter::new(), vec![TestPage::new(width, height, content)])
}

/// The generated corpus: every document, by name. Each page is 200 x 200 points.
pub fn corpus() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("paths", paths()),
        ("strokes", strokes()),
        ("clips", clips()),
        ("axial-shadings", axial_shadings()),
        ("radial-shadings", radial_shadings()),
        ("shading-patterns", shading_patterns()),
        ("blend-modes", blend_modes()),
        ("alpha-and-groups", alpha_and_groups()),
        ("soft-mask-alpha", soft_mask(false)),
        ("soft-mask-luminosity", soft_mask(true)),
        ("images", images()),
        ("text", text()),
        ("text-clip", text_clip()),
        ("forms", forms()),
        ("rotated", rotated()),
        ("annotations", annotations()),
        ("outlined-document", outlined_document()),
        ("many-pages", many_pages(40)),
    ]
}

/// Filled shapes: nonzero and even-odd rules, curves, an open path filled as closed.
pub fn paths() -> Vec<u8> {
    single_page(
        200.0,
        200.0,
        "1 0 0 rg 10 10 80 80 re f \
         0 0 1 rg 110 10 m 190 10 l 150 90 l h f \
         0 0.5 0 rg 10 110 m 90 110 l 90 190 l 10 190 l h 30 130 m 70 130 l 70 170 l 30 170 l h f* \
         0.5 0 0.5 rg 150 110 m 190 110 190 190 150 190 c 110 190 110 110 150 110 c f \
         0 0 0 rg 100 100 m 110 120 l 120 100 l f",
    )
}

/// Strokes: widths, caps, joins, dashes, a hairline, and a stroke under a scaling matrix.
pub fn strokes() -> Vec<u8> {
    single_page(
        200.0,
        200.0,
        "0 0 0 RG 10 w 0 J 20 180 m 80 180 l S 1 J 20 155 m 80 155 l S 2 J 20 130 m 80 130 l S \
         0 J 8 w 0 j 110 120 m 140 180 l 170 120 l S 1 j 110 70 m 140 110 l 170 70 l S \
         2 j 110 20 m 140 60 l 170 20 l S \
         1 0 0 RG 3 w [6 3] 0 d 20 100 m 90 100 l S [2 2 8 2] 4 d 20 85 m 90 85 l S [] 0 d \
         0 w 20 70 m 90 70 l S \
         q 2 0 0 0.5 0 0 cm 0 0 1 RG 4 w 10 60 m 45 60 l S Q",
    )
}

/// Clips: a rectangle, an even-odd ring and nested clips.
pub fn clips() -> Vec<u8> {
    single_page(
        200.0,
        200.0,
        "q 20 20 60 60 re W n 1 0 0 rg 0 0 100 100 re f Q \
         q 110 10 m 190 10 l 190 90 l 110 90 l h 130 30 m 170 30 l 170 70 l 130 70 l h W* n \
         0 0 1 rg 100 0 100 100 re f Q \
         q 10 110 m 90 110 l 50 190 l h W n q 30 120 40 70 re W n 0 0.6 0 rg 0 100 100 100 re f Q Q \
         q 150 150 m 190 150 190 190 150 190 c 110 190 110 150 150 150 c W n 0.6 0.3 0 rg 100 100 100 100 re f Q",
    )
}

fn axial_shading(extend: &str) -> String {
    format!(
        "<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [20 0 80 0] /Extend {extend} \
         /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >> >>"
    )
}

/// Axial shadings with each combination of extension, painted with `sh` in a clip.
pub fn axial_shadings() -> Vec<u8> {
    let mut writer = PdfWriter::new();
    let none = writer.add(axial_shading("[false false]"));
    let start = writer.add(axial_shading("[true false]"));
    let end = writer.add(axial_shading("[false true]"));
    let both = writer.add(axial_shading("[true true]"));
    let mut page = TestPage::new(
        200.0,
        200.0,
        "q 0 100 100 100 re W n 1 0 0 1 0 100 cm /S0 sh Q q 100 100 100 100 re W n 1 0 0 1 100 100 cm /S1 sh Q \
         q 0 0 100 100 re W n /S2 sh Q q 100 0 100 100 re W n 1 0 0 1 100 0 cm /S3 sh Q",
    );
    page.resources = format!("/Shading << /S0 {none} 0 R /S1 {start} 0 R /S2 {end} 0 R /S3 {both} 0 R >>");
    write_document(writer, vec![page])
}

/// Radial shadings: from a point, between concentric circles, and with a stitched function.
pub fn radial_shadings() -> Vec<u8> {
    let mut writer = PdfWriter::new();
    let point = writer.add(
        "<< /ShadingType 3 /ColorSpace /DeviceRGB /Coords [50 50 0 50 50 40] /Extend [false false] \
         /Function << /FunctionType 2 /Domain [0 1] /C0 [1 1 0] /C1 [0 0.5 0] /N 1 >> >>",
    );
    let ring = writer.add(
        "<< /ShadingType 3 /ColorSpace /DeviceRGB /Coords [150 50 15 150 50 45] /Extend [true true] \
         /Function << /FunctionType 2 /Domain [0 1] /C0 [0 0 1] /C1 [1 1 1] /N 2 >> >>",
    );
    let stitched = writer.add(
        "<< /ShadingType 3 /ColorSpace /DeviceGray /Coords [100 150 0 100 150 45] /Extend [false true] \
         /Function << /FunctionType 3 /Domain [0 1] /Bounds [0.5] /Encode [0 1 0 1] /Functions [ \
         << /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [1] /N 1 >> << /FunctionType 2 /Domain [0 1] /C0 [1] /C1 [0.2] /N 1 >> ] >> >>",
    );
    let mut page = TestPage::new(200.0, 200.0, "/S0 sh q 100 0 100 100 re W n /S1 sh Q q 0 100 200 100 re W n /S2 sh Q");
    page.resources = format!("/Shading << /S0 {point} 0 R /S1 {ring} 0 R /S2 {stitched} 0 R >>");
    write_document(writer, vec![page])
}

/// A path and text filled with a shading pattern whose matrix moves it.
pub fn shading_patterns() -> Vec<u8> {
    let mut writer = PdfWriter::new();
    let shading = writer.add(axial_shading("[true true]"));
    let pattern = writer.add(format!("<< /PatternType 2 /Shading {shading} 0 R /Matrix [1 0 0 1 40 20] >>"));
    let font = writer.add("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>");
    let mut page = TestPage::new(
        200.0,
        200.0,
        "/Pattern cs /P0 scn 20 20 160 60 re f q 100 0 0 100 0 0 cm 0.2 0.9 m 0.8 0.9 l 0.5 0.4 l h f Q \
         BT /F1 36 Tf 20 100 Td (Grad) Tj ET",
    );
    page.resources = format!("/Pattern << /P0 {pattern} 0 R >> /Font << /F1 {font} 0 R >>");
    write_document(writer, vec![page])
}

/// Every blend mode over a striped backdrop, one cell each.
pub fn blend_modes() -> Vec<u8> {
    const MODES: [&str; 16] = [
        "Normal", "Multiply", "Screen", "Overlay", "Darken", "Lighten", "ColorDodge", "ColorBurn", "HardLight", "SoftLight",
        "Difference", "Exclusion", "Hue", "Saturation", "Color", "Luminosity",
    ];
    let mut writer = PdfWriter::new();
    let mut states = String::new();
    let mut content = String::from("0.2 0.6 0.9 rg 0 0 200 100 re f 0.9 0.7 0.1 rg 0 100 200 100 re f ");
    for (index, mode) in MODES.iter().enumerate() {
        let state = writer.add(format!("<< /Type /ExtGState /BM /{mode} >>"));
        write!(states, "/G{index} {state} 0 R ").expect("write to a string");
        let (x, y) = ((index % 4) as f64 * 50.0 + 5.0, (index / 4) as f64 * 50.0 + 5.0);
        write!(content, "q /G{index} gs 0.8 0.2 0.5 rg {x} {y} 40 40 re f Q ").expect("write to a string");
    }
    let mut page = TestPage::new(200.0, 200.0, content);
    page.resources = format!("/ExtGState << {states}>>");
    write_document(writer, vec![page])
}

/// Constant alpha of fills and strokes, and of a transparency group (overlapping shapes in a
/// form drawn at half opacity: the overlap is not darker).
pub fn alpha_and_groups() -> Vec<u8> {
    let mut writer = PdfWriter::new();
    let half = writer.add("<< /Type /ExtGState /ca 0.5 /CA 0.5 >>");
    let form = writer.add_stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 100] /Group << /S /Transparency >>",
        b"1 0 0 rg 10 10 50 50 re f 0 0 1 rg 40 40 50 50 re f",
    );
    let mut page = TestPage::new(
        200.0,
        200.0,
        "q /A gs 1 0 0 rg 10 110 50 50 re f 0 0 1 rg 40 140 50 50 re f 0 0.5 0 RG 6 w 110 120 m 190 180 l S Q \
         q /A gs 1 0 0 1 100 0 cm /Fm0 Do Q",
    );
    page.resources = format!("/ExtGState << /A {half} 0 R >> /XObject << /Fm0 {form} 0 R >>");
    write_document(writer, vec![page])
}

/// A soft mask from a group: an axial shading (luminosity) or a half-transparent ellipse
/// (alpha), masking a filled rectangle and a form.
pub fn soft_mask(luminosity: bool) -> Vec<u8> {
    let mut writer = PdfWriter::new();
    let shading = writer.add(axial_shading("[true true]"));
    let mask_content: &[u8] = if luminosity {
        b"/Sh sh"
    } else {
        b"/A gs 0 0 0 rg 100 20 m 180 20 180 180 100 180 c 20 180 20 20 100 20 c f"
    };
    let half = writer.add("<< /Type /ExtGState /ca 0.6 >>");
    let group = writer.add_stream(
        &format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 200 200] /Group << /S /Transparency /CS /DeviceRGB >> \
             /Resources << /Shading << /Sh {shading} 0 R >> /ExtGState << /A {half} 0 R >> >> /Matrix [2 0 0 1 0 0]"
        ),
        mask_content,
    );
    let subtype = if luminosity { "Luminosity /BC [0 0 0]" } else { "Alpha" };
    let state = writer.add(format!("<< /Type /ExtGState /SMask << /Type /Mask /S /{subtype} /G {group} 0 R >> >>"));
    let mut page = TestPage::new(200.0, 200.0, "0.9 0.9 0.2 rg 0 0 200 200 re f q /M gs 0.1 0.3 0.8 rg 10 10 180 180 re f Q");
    page.resources = format!("/ExtGState << /M {state} 0 R >>");
    write_document(writer, vec![page])
}

/// Images: RGB with a soft mask, gray, a stencil mask painted in the fill colour, and a rotated
/// and skewed placement.
pub fn images() -> Vec<u8> {
    let mut writer = PdfWriter::new();
    let rgb: Vec<u8> = (0..16u8).flat_map(|i| [i * 16, 255 - i * 16, (i % 4) * 80]).collect();
    let alpha: Vec<u8> = (0..16u8).map(|i| if i % 2 == 0 { 255 } else { 64 }).collect();
    let mask = writer.add_stream("/Type /XObject /Subtype /Image /Width 4 /Height 4 /ColorSpace /DeviceGray /BitsPerComponent 8", &alpha);
    let color = writer.add_stream(
        &format!("/Type /XObject /Subtype /Image /Width 4 /Height 4 /ColorSpace /DeviceRGB /BitsPerComponent 8 /SMask {mask} 0 R"),
        &rgb,
    );
    let gray: Vec<u8> = (0..64u8).map(|i| i * 4).collect();
    let gray = writer.add_stream("/Type /XObject /Subtype /Image /Width 8 /Height 8 /ColorSpace /DeviceGray /BitsPerComponent 8", &gray);
    // An 8 x 8 checkerboard, one bit a pixel, one byte a row.
    let stencil: Vec<u8> = (0..8).map(|row| if row % 2 == 0 { 0b1010_1010 } else { 0b0101_0101 }).collect();
    let stencil =
        writer.add_stream("/Type /XObject /Subtype /Image /Width 8 /Height 8 /ImageMask true /BitsPerComponent 1", &stencil);
    let mut page = TestPage::new(
        200.0,
        200.0,
        "q 80 0 0 80 10 110 cm /Im0 Do Q q 80 0 0 80 110 110 cm /Im1 Do Q \
         q 0 0.5 0 rg 80 0 0 80 10 10 cm /Im2 Do Q q 40 30 -30 40 140 20 cm /Im0 Do Q",
    );
    page.resources = format!("/XObject << /Im0 {color} 0 R /Im1 {gray} 0 R /Im2 {stencil} 0 R >>");
    write_document(writer, vec![page])
}

/// Text of the standard fonts: fill, stroke, fill and stroke, scaling, rise and spacing.
pub fn text() -> Vec<u8> {
    let mut writer = PdfWriter::new();
    let helvetica = writer.add("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>");
    let times = writer.add("<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman /Encoding /WinAnsiEncoding >>");
    let mut page = TestPage::new(
        200.0,
        200.0,
        "BT /F1 18 Tf 10 170 Td (Hello, PDF.) Tj ET \
         BT /F2 24 Tf 1 Tr 0 0 1 RG 0.5 w 10 135 Td (Stroked) Tj ET \
         BT /F2 24 Tf 2 Tr 1 0.8 0 rg 0 0 0 RG 0.5 w 10 100 Td (Both) Tj ET \
         BT /F1 12 Tf 150 Tz 2 Tc 10 75 Td (Scaled) Tj 5 Ts ( raised) Tj ET \
         BT /F1 14 Tf 0.7 0.7 -0.7 0.7 100 20 Tm (Turned) Tj ET",
    );
    page.resources = format!("/Font << /F1 {helvetica} 0 R /F2 {times} 0 R >>");
    write_document(writer, vec![page])
}

/// Text as a clip (render mode 7) for a shading.
pub fn text_clip() -> Vec<u8> {
    let mut writer = PdfWriter::new();
    let font = writer.add("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>");
    let shading = writer.add(axial_shading("[true true]"));
    let mut page = TestPage::new(200.0, 200.0, "q BT /F1 60 Tf 7 Tr 10 80 Td (Clip) Tj ET 2.5 0 0 1 0 0 cm /Sh sh Q");
    page.resources = format!("/Font << /F1 {font} 0 R >> /Shading << /Sh {shading} 0 R >>");
    write_document(writer, vec![page])
}

/// Nested form XObjects with their own matrices and resources.
pub fn forms() -> Vec<u8> {
    let mut writer = PdfWriter::new();
    let inner = writer.add_stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 50 50] /Matrix [1 0 0 1 5 5]",
        b"0 0 1 rg 0 0 40 40 re f 1 1 1 rg 10 10 20 20 re f",
    );
    let outer = writer.add_stream(
        &format!("/Type /XObject /Subtype /Form /BBox [0 0 100 100] /Resources << /XObject << /In {inner} 0 R >> >>"),
        b"1 0 0 rg 0 0 100 100 re f q 0.5 0 0 0.5 0 0 cm /In Do Q q 0.7 0.7 -0.7 0.7 70 30 cm /In Do Q",
    );
    let mut page = TestPage::new(200.0, 200.0, "q /Out Do Q q 0.8 0 0 0.8 100 100 cm /Out Do Q");
    page.resources = format!("/XObject << /Out {outer} 0 R >>");
    write_document(writer, vec![page])
}

/// A page rotated by 90 degrees and one by 270, with a mark in the corner of each.
pub fn rotated() -> Vec<u8> {
    let content = "1 0 0 rg 0 0 40 20 re f 0 0 1 rg 260 160 40 40 re f";
    let mut first = TestPage::new(300.0, 200.0, content);
    first.extra = "/Rotate 90".to_owned();
    let mut second = TestPage::new(300.0, 200.0, content);
    second.extra = "/Rotate 270".to_owned();
    write_document(PdfWriter::new(), vec![first, second])
}

/// A square annotation with an appearance stream, a hidden one, a link to an address and a link
/// to the second page.
pub fn annotations() -> Vec<u8> {
    let mut writer = PdfWriter::new();
    let appearance = writer.add_stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 50 30] /Matrix [1 0 0 1 0 0]",
        b"0 0.6 0 RG 4 w 2 2 46 26 re S",
    );
    let square = writer.add(format!(
        "<< /Type /Annot /Subtype /Square /Rect [20 150 120 190] /AP << /N {appearance} 0 R >> >>"
    ));
    let hidden = writer.add(format!(
        "<< /Type /Annot /Subtype /Square /F 2 /Rect [130 150 180 190] /AP << /N {appearance} 0 R >> >>"
    ));
    let web = writer.add("<< /Type /Annot /Subtype /Link /Rect [20 80 120 110] /Border [0 0 0] /A << /S /URI /URI (https://example.com/) >> >>");
    let second_page = writer.reserve();
    let goto = writer.add(format!(
        "<< /Type /Annot /Subtype /Link /Rect [20 20 120 50] /Border [0 0 0] /Dest [{second_page} 0 R /XYZ 0 100 null] >>"
    ));
    // The destination names the second page by its object, so the page tree is written here
    // rather than by `write_document`.
    let catalog = writer.reserve();
    let tree = writer.reserve();
    let first_contents = writer.add_stream("", b"0 0 1 rg 20 80 100 30 re f 1 0 0 rg 20 20 100 30 re f");
    let second_contents = writer.add_stream("", b"0.5 0.5 0.5 rg 50 50 100 100 re f");
    let first_page = writer.add(format!(
        "<< /Type /Page /Parent {tree} 0 R /MediaBox [0 0 200 200] /Contents {first_contents} 0 R /Resources << >> \
         /Annots [{square} 0 R {hidden} 0 R {web} 0 R {goto} 0 R] >>"
    ));
    writer.set(
        second_page,
        format!("<< /Type /Page /Parent {tree} 0 R /MediaBox [0 0 200 200] /Contents {second_contents} 0 R /Resources << >> >>"),
    );
    writer.set(tree, format!("<< /Type /Pages /Kids [{first_page} 0 R {second_page} 0 R] /Count 2 >>"));
    writer.set(catalog, format!("<< /Type /Catalog /Pages {tree} 0 R >>"));
    writer.finish(catalog)
}

/// A long document of numbered pages, for virtualization.
pub fn many_pages(count: usize) -> Vec<u8> {
    let mut writer = PdfWriter::new();
    let font = writer.add("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>");
    let pages = (0..count)
        .map(|index| {
            let shade = (index % 10) as f64 / 10.0;
            let mut page = TestPage::new(
                200.0,
                200.0,
                format!("{shade} 0.5 {} rg 20 20 160 160 re f BT /F1 40 Tf 60 90 Td ({}) Tj ET", 1.0 - shade, index + 1),
            );
            page.resources = format!("/Font << /F1 {font} 0 R >>");
            page
        })
        .collect();
    write_document(writer, pages)
}

/// A small deterministic generator for the heavy pages: the same document on every machine.
struct Lcg(u64);

impl Lcg {
    /// A number from 0 to 1.
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A number from `low` to `high`, with one decimal.
    fn range(&mut self, low: f64, high: f64) -> f64 {
        ((low + self.next() * (high - low)) * 10.0).round() / 10.0
    }
}

/// The width and height of a heavy page in points (US Letter).
pub const HEAVY_PAGE_SIZE: (f64, f64) = (612.0, 792.0);

/// Heavy pages, for the GPU page textures and their benchmark (docs/pdf.md, section 4): `count`
/// pages that are in turn
///
/// - a map: 2,400 filled polygons of many colours with their outlines,
/// - a drawing: 3,000 hairlines, dashed construction lines and 240 dimension labels,
/// - a scanned page: one 850 x 1100 grey image (the same image object on every scanned page)
///   under a layer of 160 lines of invisible text, as optical character recognition leaves it.
pub fn heavy_pages(count: usize) -> Vec<u8> {
    let (width, height) = HEAVY_PAGE_SIZE;
    let mut writer = PdfWriter::new();
    let font = writer.add("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>");
    let (scan_width, scan_height) = (850usize, 1100usize);
    let mut random = Lcg(0x5EED);
    let scan: Vec<u8> = (0..scan_width * scan_height)
        .map(|index| {
            let (x, y) = (index % scan_width, index / scan_width);
            // Paper with a little noise, and dark bands where the lines of text are.
            let line = (y / 6) % 3 == 0 && x > 60 && x < scan_width - 60 && y > 80 && y < scan_height - 80;
            let base = if line { 70.0 } else { 236.0 };
            (base + random.next() * 18.0) as u8
        })
        .collect();
    let scan = writer.add_stream(
        &format!("/Type /XObject /Subtype /Image /Width {scan_width} /Height {scan_height} /ColorSpace /DeviceGray /BitsPerComponent 8"),
        &scan,
    );
    let pages = (0..count)
        .map(|index| {
            let mut random = Lcg(index as u64 + 1);
            let mut content = String::new();
            let resources = match index % 3 {
                0 => {
                    content.push_str("0.25 w 0.2 0.2 0.25 RG ");
                    for _ in 0..2400 {
                        let (x, y) = (random.range(0.0, width), random.range(0.0, height));
                        let (r, g, b) = (random.range(0.3, 1.0), random.range(0.4, 1.0), random.range(0.2, 0.9));
                        write!(content, "{r} {g} {b} rg {x} {y} m").expect("write to a string");
                        for _ in 0..4 {
                            write!(content, " {} {} l", random.range(x - 24.0, x + 24.0), random.range(y - 24.0, y + 24.0))
                                .expect("write to a string");
                        }
                        content.push_str(" h B ");
                    }
                    String::new()
                }
                1 => {
                    content.push_str("0 w 0 0 0.4 RG ");
                    for line in 0..3000 {
                        let (x, y) = (random.range(20.0, width - 20.0), random.range(20.0, height - 20.0));
                        let (dx, dy) = if line % 2 == 0 { (random.range(-80.0, 80.0), 0.0) } else { (0.0, random.range(-80.0, 80.0)) };
                        write!(content, "{x} {y} m {} {} l S ", x + dx, y + dy).expect("write to a string");
                    }
                    content.push_str("[3 2] 0 d 0.5 0 0 RG ");
                    for row in 0..20 {
                        let y = 30.0 + f64::from(row) * 37.0;
                        write!(content, "10 {y} m {} {y} l S ", width - 10.0).expect("write to a string");
                    }
                    content.push_str("[] 0 d 0 g ");
                    for label in 0..240 {
                        let (x, y) = (random.range(20.0, width - 60.0), random.range(20.0, height - 20.0));
                        write!(content, "BT /F1 5 Tf {x} {y} Td (D{label} = {:.1}) Tj ET ", random.range(1.0, 999.0))
                            .expect("write to a string");
                    }
                    format!("/Font << /F1 {font} 0 R >>")
                }
                _ => {
                    write!(content, "q {width} 0 0 {height} 0 0 cm /Scan Do Q 3 Tr ").expect("write to a string");
                    for line in 0..160 {
                        let y = height - 40.0 - f64::from(line) * 4.5;
                        write!(content, "BT /F1 4 Tf 30 {y} Td (Line {line} of the recognised text of a scanned page) Tj ET ")
                            .expect("write to a string");
                    }
                    format!("/Font << /F1 {font} 0 R >> /XObject << /Scan {scan} 0 R >>")
                }
            };
            let mut page = TestPage::new(width, height, content);
            page.resources = resources;
            page
        })
        .collect();
    write_document(writer, pages)
}

/// One image placed twice on each of `pages` pages, and on the last page a second image object
/// with the same pixels: the document makes one bitmap of them, which the render backend uploads
/// once (#1758).
pub fn repeated_image(pages: usize) -> Vec<u8> {
    let mut writer = PdfWriter::new();
    let rgb: Vec<u8> = (0..16u8).flat_map(|y| (0..16u8).flat_map(move |x| [x * 16, y * 16, 128])).collect();
    let dictionary = "/Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceRGB /BitsPerComponent 8";
    let image = writer.add_stream(dictionary, &rgb);
    let copy = writer.add_stream(dictionary, &rgb);
    let pages = (0..pages)
        .map(|index| {
            let last = index + 1 == pages;
            let mut content = String::from("q 80 0 0 80 10 110 cm /Im0 Do Q q 60 0 0 60 120 20 cm /Im0 Do Q");
            if last {
                content.push_str(" q 40 0 0 40 20 20 cm /Im1 Do Q");
            }
            let mut page = TestPage::new(200.0, 200.0, content);
            page.resources = format!("/XObject << /Im0 {image} 0 R /Im1 {copy} 0 R >>");
            page
        })
        .collect();
    write_document(writer, pages)
}

/// Two-page document with `/Info` metadata, a nested `/Outlines` bookmark tree, `/PageLabels`,
/// and searchable multi-line text across both pages.
pub fn outlined_document() -> Vec<u8> {
    let mut writer = PdfWriter::new();
    let catalog = writer.reserve();
    let tree = writer.reserve();
    let font = writer.add("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>");
    let c1 = writer.add_stream(
        "",
        b"BT /F1 16 Tf 20 165 Td (Chapter One: FerroUI PDF) Tj 0 -24 Td (Searchable vector text on page one.) Tj ET",
    );
    let c2 = writer.add_stream(
        "",
        b"BT /F1 16 Tf 20 165 Td (Chapter Two: Outlines) Tj 0 -24 Td (FerroUI renders PDF on the GPU.) Tj ET",
    );
    let p1 = writer.add(format!(
        "<< /Type /Page /Parent {tree} 0 R /MediaBox [0 0 260 200] /Contents {c1} 0 R /Resources << /Font << /F1 {font} 0 R >> >> >>"
    ));
    let p2 = writer.add(format!(
        "<< /Type /Page /Parent {tree} 0 R /MediaBox [0 0 260 200] /Contents {c2} 0 R /Resources << /Font << /F1 {font} 0 R >> >> >>"
    ));
    let outlines = writer.reserve();
    let b1 = writer.reserve();
    let b1_child = writer.reserve();
    let b2 = writer.reserve();
    writer.set(
        b1_child,
        format!("<< /Title (Section 1.1) /Parent {b1} 0 R /Dest [{p1} 0 R /XYZ 20 140 0] >>"),
    );
    writer.set(
        b1,
        format!(
            "<< /Title (Chapter 1) /Parent {outlines} 0 R /Next {b2} 0 R /First {b1_child} 0 R /Last {b1_child} 0 R /Count 1 /Dest [{p1} 0 R /XYZ 0 200 0] >>"
        ),
    );
    writer.set(
        b2,
        format!("<< /Title (Chapter 2) /Parent {outlines} 0 R /Prev {b1} 0 R /Dest [{p2} 0 R /XYZ 0 200 0] >>"),
    );
    writer.set(outlines, format!("<< /Type /Outlines /First {b1} 0 R /Last {b2} 0 R /Count 3 >>"));
    let info = writer.add(
        "<< /Title (FerroUI PDF Guide) /Author (FerroUI) /Subject (PDF Control) /Keywords (pdf,gpu,ferroui) /Creator (FerroUI Tests) /Producer (FerroUI Writer) >>",
    );
    writer.set(tree, format!("<< /Type /Pages /Kids [{p1} 0 R {p2} 0 R] /Count 2 >>"));
    writer.set(
        catalog,
        format!(
            "<< /Type /Catalog /Pages {tree} 0 R /Outlines {outlines} 0 R /PageLabels << /Nums [0 << /S /r >> 1 << /P (P-) /S /D >>] >> >>"
        ),
    );

    let mut pdf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::with_capacity(writer.objects.len());
    for (index, body) in writer.objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        pdf.extend_from_slice(body.as_ref().unwrap_or_else(|| panic!("object {} was not written", index + 1)));
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let xref = pdf.len();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", writer.objects.len() + 1);
    for offset in offsets {
        writeln!(table, "{offset:010} 00000 n ").expect("write to a string");
    }
    write!(
        table,
        "trailer\n<< /Size {} /Root {catalog} 0 R /Info {info} 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        writer.objects.len() + 1
    )
    .expect("write to a string");
    pdf.extend_from_slice(table.as_bytes());
    pdf
}
