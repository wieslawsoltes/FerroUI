//! The pixel comparison of the PDF control with PDFium's own raster (#285, docs/pdf.md, section 9).
//!
//! Every page of the corpus is drawn twice: by PDFium's rasterizer (`FPDF_RenderPageBitmap`,
//! the reference, never used for display) and by the PDF control's scene through the drawing
//! context of a render backend into a render target bitmap of the same size. The pixels are
//! compared as the backend harness compares its backends: the share of pixels of which a channel
//! differs by more than a tolerance, so that two anti-aliasing methods agree on an edge while a
//! missing shape, a wrong colour or a moved object does not.
//!
//! The corpus is the generated documents of `ferroui_controls_pdf::testing` (no download) and, when
//! `FERROUI_PDF_CORPUS` names a folder, every `.pdf` file in it: the external corpus that is
//! fetched only with the owner's agreement (docs/pdf.md, section 9.2).
//!
//! `FERROUI_PDF_COMPARISON_OUT` names a folder that receives both images of every page as PPM
//! files and a `report.md` with the table, for looking at the differences.

use ferroui_pdfium_sys as sys;
use std::path::{Path, PathBuf};

/// The pixels of a page: premultiplied RGBA, four bytes a pixel, rows without padding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixels {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// How far two renderings of a page are apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Difference {
    /// The share of pixels of which a channel differs by more than [`TOLERANCE`], in percent.
    pub share: f64,
    /// The largest difference of a channel, of 255.
    pub largest: u8,
    /// The mean difference of the channels, of 255.
    pub mean: f64,
}

/// The difference of a channel up to which two pixels count as the same: an eighth of the range,
/// as in the backend harness.
pub const TOLERANCE: u8 = 32;

/// The share of differing pixels a page may have by default, in percent: text edges, hairlines
/// and image filtering differ between PDFium's rasterizer and the GPU renderers by a little.
pub const DEFAULT_BOUND: f64 = 3.0;

/// Bounds of documents of the generated corpus that need more than [`DEFAULT_BOUND`], with the
/// reason. Raised only with a reason; lowered as the conversion improves.
pub const BOUNDS: &[(&str, f64, &str)] = &[
    ("text", 6.0, "glyph edges: PDFium's hinted FreeType raster against unhinted outlines on the GPU"),
    ("text-clip", 6.0, "glyph edges of the clip"),
    ("shading-patterns", 6.0, "glyph edges of the shaded text"),
    ("blend-modes", 4.0, "half-pixel rectangle edges: PDFium AGG snaps axis-aligned fills while Skia and Vello anti-alias at 50 % coverage"),
    ("many-pages", 5.0, "glyph edges of the page numbers"),
];

/// The bound of a document.
pub fn bound(document: &str) -> f64 {
    BOUNDS.iter().find(|(name, _, _)| *name == document).map_or(DEFAULT_BOUND, |(_, bound, _)| *bound)
}

/// Compares two renderings of the same size.
pub fn compare(a: &Pixels, b: &Pixels) -> Difference {
    assert_eq!((a.width, a.height), (b.width, b.height), "the renderings have the same size");
    let (mut differing, mut largest, mut sum) = (0usize, 0u8, 0u64);
    for (pixel_a, pixel_b) in a.rgba.chunks_exact(4).zip(b.rgba.chunks_exact(4)) {
        let mut pixel_largest = 0u8;
        for (channel_a, channel_b) in pixel_a.iter().zip(pixel_b) {
            let difference = channel_a.abs_diff(*channel_b);
            pixel_largest = pixel_largest.max(difference);
            sum += difference as u64;
        }
        if pixel_largest > TOLERANCE {
            differing += 1;
        }
        largest = largest.max(pixel_largest);
    }
    let pixel_count = (a.width * a.height).max(1);
    Difference { share: 100.0 * differing as f64 / pixel_count as f64, largest, mean: sum as f64 / (pixel_count * 4) as f64 }
}

/// The documents of the comparison: the generated corpus, then the `.pdf` files of
/// `FERROUI_PDF_CORPUS` in name order.
pub fn corpus() -> Vec<(String, Vec<u8>)> {
    let mut documents: Vec<(String, Vec<u8>)> =
        ferroui_controls_pdf::testing::corpus().into_iter().map(|(name, pdf)| (name.to_owned(), pdf)).collect();
    if let Some(folder) = std::env::var_os("FERROUI_PDF_CORPUS") {
        documents.extend(external_corpus(Path::new(&folder)));
    }
    documents
}

/// The `.pdf` files of a folder and its subfolders, by their path below it.
pub fn external_corpus(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    collect(folder, folder, &mut files);
    files.sort();
    files
        .into_iter()
        .filter_map(|(name, path)| std::fs::read(&path).ok().map(|data| (name, data)))
        .collect()
}

fn collect(root: &Path, folder: &Path, found: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(root, &path, found);
        } else if path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("pdf")) {
            let name = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            found.push((name, path));
        }
    }
}

/// The pixel size of a page drawn at `scale` pixels a point.
pub fn pixel_size(page_size_points: (f64, f64), scale: f64) -> (usize, usize) {
    ((page_size_points.0 * scale).round().max(1.0) as usize, (page_size_points.1 * scale).round().max(1.0) as usize)
}

/// PDFium's own raster of a page on white, with its annotations, at `scale` pixels a point: the
/// reference of the comparison. `None` without PDFium or for a page that does not load.
pub fn reference_raster(pdf: &[u8], index: usize, scale: f64) -> Option<Pixels> {
    if !sys::is_linked() {
        return None;
    }
    // The control initialises the library; opening a document through it does that once.
    let document = ferroui_controls_pdf::PdfDocument::load_from_bytes(pdf.to_vec(), None).ok()?;
    let size = document.page_size(index)?;
    let (width, height) = pixel_size((size.width, size.height), scale);
    // SAFETY: PDFium is initialised; a second handle of the same bytes is opened here so that the
    // reference does not share state with the control's document; every handle is closed.
    unsafe {
        let handle = sys::FPDF_LoadMemDocument64(pdf.as_ptr().cast(), pdf.len(), std::ptr::null());
        if handle.is_null() {
            return None;
        }
        let page = sys::FPDF_LoadPage(handle, index as i32);
        if page.is_null() {
            sys::FPDF_CloseDocument(handle);
            return None;
        }
        let bitmap = sys::FPDFBitmap_CreateEx(width as i32, height as i32, sys::FPDFBitmap_BGRA, std::ptr::null_mut(), 0);
        sys::FPDFBitmap_FillRect(bitmap, 0, 0, width as i32, height as i32, 0xFFFF_FFFF);
        sys::FPDF_RenderPageBitmap(bitmap, page, 0, 0, width as i32, height as i32, 0, sys::FPDF_ANNOT);
        let stride = sys::FPDFBitmap_GetStride(bitmap) as usize;
        let buffer = std::slice::from_raw_parts(sys::FPDFBitmap_GetBuffer(bitmap) as *const u8, stride * height);
        let mut rgba = Vec::with_capacity(width * height * 4);
        for row in buffer.chunks_exact(stride) {
            for pixel in row[..width * 4].chunks_exact(4) {
                // BGRA on an opaque white page: premultiplied and straight are the same.
                rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
            }
        }
        sys::FPDFBitmap_Destroy(bitmap);
        sys::FPDF_ClosePage(page);
        sys::FPDF_CloseDocument(handle);
        Some(Pixels { width, height, rgba })
    }
}

/// Writes pixels as a binary PPM file (on white), for looking at a comparison.
pub fn write_ppm(path: &Path, pixels: &Pixels) -> std::io::Result<()> {
    let mut data = format!("P6\n{} {}\n255\n", pixels.width, pixels.height).into_bytes();
    for pixel in pixels.rgba.chunks_exact(4) {
        // Premultiplied over white.
        let inverse = 255 - pixel[3] as u32;
        data.extend(pixel[..3].iter().map(|channel| (*channel as u32 + inverse).min(255) as u8));
    }
    std::fs::write(path, data)
}

/// One row of the comparison.
#[derive(Clone, Debug)]
pub struct PageComparison {
    pub document: String,
    pub page: usize,
    pub backend: &'static str,
    pub difference: Difference,
    pub bound: f64,
    /// What the conversion drew in a simpler way on this page.
    pub approximations: Vec<&'static str>,
}

impl PageComparison {
    pub fn passes(&self) -> bool {
        self.difference.share <= self.bound
    }
}

/// The comparison as a Markdown table.
pub fn report(rows: &[PageComparison]) -> String {
    let mut text = String::from(
        "| Document | Page | Backend | Differing pixels | Bound | Largest | Mean | Approximations |\n|---|---|---|---|---|---|---|---|\n",
    );
    for row in rows {
        text.push_str(&format!(
            "| {} | {} | {} | {:.2} % | {:.1} % | {} | {:.2} | {} |\n",
            row.document,
            row.page + 1,
            row.backend,
            row.difference.share,
            row.bound,
            row.difference.largest,
            row.difference.mean,
            if row.approximations.is_empty() { "-".to_owned() } else { row.approximations.join("; ") }
        ));
    }
    text
}

#[cfg(feature = "backends")]
pub mod backends;

#[cfg(test)]
mod tests;
