//! Text extraction, character hit-testing, text selection ranges, and search over PDFium's
//! `FPDFText_*` API.

use crate::convert::page_transform;
use ferroui_base::{Point, Rect};
use ferroui_pdfium_sys as sys;

/// Upper bound on matches collected from a single page to prevent unbounded allocations on
/// degenerate repeated-character searches.
const MAX_MATCHES_PER_PAGE: usize = 10_000;

/// Options for [`PdfDocument::search`](crate::PdfDocument::search) and
/// [`PdfView::search`](crate::PdfView::search).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PdfSearchOptions {
    /// Require exact character casing (`FPDF_MATCHCASE`).
    pub case_sensitive: bool,
    /// Match whole words only (`FPDF_MATCHWHOLEWORD`).
    pub whole_word: bool,
}

impl PdfSearchOptions {
    /// Converts the options into PDFium's `FPDFText_FindStart` flag bitmask.
    pub(crate) fn flags(self) -> std::ffi::c_ulong {
        let mut flags = 0;
        if self.case_sensitive {
            flags |= sys::FPDF_MATCHCASE;
        }
        if self.whole_word {
            flags |= sys::FPDF_MATCHWHOLEWORD;
        }
        flags
    }
}

/// A search match on a page of a PDF document.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfSearchMatch {
    /// Zero-based page index containing the match.
    pub page_index: usize,
    /// Zero-based character index within the page's text stream.
    pub char_index: usize,
    /// Number of characters in the match.
    pub char_count: usize,
    /// Highlight rectangles in points from the page's top-left corner (rotation applied).
    pub bounds: Vec<Rect>,
}

/// A normalized character range selected on a single page (`start_char <= end_char`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PdfTextSelection {
    /// Zero-based page index containing the selection.
    pub page_index: usize,
    /// Inclusive starting character index.
    pub start_char: usize,
    /// Exclusive ending character index (`end_char >= start_char`).
    pub end_char: usize,
}

impl PdfTextSelection {
    /// Creates a normalized selection where `start_char <= end_char`.
    pub fn normalized(page_index: usize, anchor: usize, focus: usize) -> Self {
        let (start_char, end_char) = if anchor <= focus { (anchor, focus) } else { (focus, anchor) };
        Self { page_index, start_char, end_char }
    }

    /// Number of selected characters (`end_char - start_char`).
    pub fn len(&self) -> usize {
        self.end_char.saturating_sub(self.start_char)
    }

    /// Whether the selection spans zero characters.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Decodes a UTF-16 slice returned by PDFium, stripping any trailing NUL terminators.
pub(crate) fn decode_utf16_units(units: &[u16]) -> String {
    let end = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

/// Decodes a UTF-16LE byte buffer returned by PDFium (`FPDFBookmark_GetTitle`, `FPDF_GetMetaText`,
/// `FPDF_GetPageLabel`), stripping any trailing NUL terminator.
pub(crate) fn decode_utf16le_bytes(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
    decode_utf16_units(&units)
}

/// Encodes a Rust string as a NUL-terminated UTF-16 vector for `FPDFText_FindStart`.
pub(crate) fn encode_utf16_nul(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Runs `f` with a loaded `FPDF_TEXTPAGE`, closing it unconditionally afterward.
fn with_text_page<R>(page: sys::FPDF_PAGE, f: impl FnOnce(sys::FPDF_TEXTPAGE) -> R) -> Option<R> {
    // SAFETY: valid loaded page; closed before returning.
    let text_page = unsafe { sys::FPDFText_LoadPage(page) };
    if text_page.is_null() {
        return None;
    }
    let result = f(text_page);
    // SAFETY: loaded above and not used after this.
    unsafe { sys::FPDFText_ClosePage(text_page) };
    Some(result)
}

/// Extracts all text from a loaded page.
pub(crate) fn extract_page_text(page: sys::FPDF_PAGE) -> String {
    with_text_page(page, |text_page| {
        // SAFETY: valid text page.
        let count = unsafe { sys::FPDFText_CountChars(text_page) };
        if count <= 0 {
            return String::new();
        }
        read_text_slice(text_page, 0, count as usize)
    })
    .unwrap_or_default()
}

/// Extracts `char_count` characters starting at `start_char` from a loaded page.
pub(crate) fn extract_text_range(page: sys::FPDF_PAGE, start_char: usize, char_count: usize) -> String {
    if char_count == 0 {
        return String::new();
    }
    with_text_page(page, |text_page| {
        // SAFETY: valid text page.
        let total = unsafe { sys::FPDFText_CountChars(text_page) }.max(0) as usize;
        let start = start_char.min(total);
        let clamped = char_count.min(total.saturating_sub(start));
        if clamped == 0 {
            return String::new();
        }
        read_text_slice(text_page, start, clamped)
    })
    .unwrap_or_default()
}

fn read_text_slice(text_page: sys::FPDF_TEXTPAGE, start: usize, count: usize) -> String {
    let (Ok(start_i32), Ok(count_i32)) = (i32::try_from(start), i32::try_from(count)) else {
        return String::new();
    };
    let mut buffer = vec![0u16; count + 1];
    // SAFETY: valid text page; `buffer` holds `count + 1` UTF-16 units including NUL.
    let written = unsafe { sys::FPDFText_GetText(text_page, start_i32, count_i32, buffer.as_mut_ptr()) };
    if written <= 0 {
        return String::new();
    }
    let used = (written as usize).min(buffer.len());
    decode_utf16_units(&buffer[..used])
}

/// Highlight rectangles for `[start_char, start_char + char_count)` in points from top-left.
pub(crate) fn page_text_rects(page: sys::FPDF_PAGE, start_char: usize, char_count: usize) -> Vec<Rect> {
    if char_count == 0 {
        return Vec::new();
    }
    let (to_top_left, _) = page_transform(page);
    with_text_page(page, |text_page| read_rects(text_page, to_top_left, start_char, char_count)).unwrap_or_default()
}

fn read_rects(
    text_page: sys::FPDF_TEXTPAGE,
    to_top_left: ferroui_base::Matrix,
    start_char: usize,
    char_count: usize,
) -> Vec<Rect> {
    let (Ok(start), Ok(count)) = (i32::try_from(start_char), i32::try_from(char_count)) else {
        return Vec::new();
    };
    if count <= 0 {
        return Vec::new();
    }
    // SAFETY: valid text page.
    let rect_count = unsafe { sys::FPDFText_CountRects(text_page, start, count) };
    if rect_count <= 0 {
        return Vec::new();
    }
    let mut rects = Vec::with_capacity(rect_count as usize);
    for index in 0..rect_count {
        let (mut left, mut top, mut right, mut bottom) = (0.0, 0.0, 0.0, 0.0);
        // SAFETY: valid text page and rect index within 0..rect_count.
        if unsafe { sys::FPDFText_GetRect(text_page, index, &mut left, &mut top, &mut right, &mut bottom) } == 0 {
            continue;
        }
        let pdf_rect = Rect::new(left.min(right), bottom.min(top), (right - left).abs(), (top - bottom).abs());
        let transformed = pdf_rect.transform_to_aabb(to_top_left);
        if transformed.width > 0.0 && transformed.height > 0.0 {
            rects.push(transformed);
        }
    }
    rects
}

/// Finds the character index nearest `point` (in points from the page's top-left corner) within
/// `tolerance` points.
pub(crate) fn page_char_index_at(page: sys::FPDF_PAGE, point: Point, tolerance: f64) -> Option<usize> {
    let (to_top_left, _) = page_transform(page);
    let inverse = to_top_left.try_invert()?;
    let pdf_point = inverse.transform(point);
    let tol = if tolerance.is_finite() && tolerance >= 0.0 { tolerance } else { 4.0 };
    with_text_page(page, |text_page| {
        // SAFETY: valid text page.
        let index = unsafe { sys::FPDFText_GetCharIndexAtPos(text_page, pdf_point.x, pdf_point.y, tol, tol) };
        usize::try_from(index).ok()
    })
    .flatten()
}

/// Searches a loaded page for `query` with `options`, returning all matches with their highlight
/// rectangles in points from the page's top-left corner.
pub(crate) fn search_page(
    page: sys::FPDF_PAGE,
    page_index: usize,
    query: &str,
    options: PdfSearchOptions,
) -> Vec<PdfSearchMatch> {
    if query.is_empty() {
        return Vec::new();
    }
    let (to_top_left, _) = page_transform(page);
    let wide = encode_utf16_nul(query);
    let flags = options.flags();
    with_text_page(page, |text_page| {
        // SAFETY: valid text page; `wide` is NUL-terminated UTF-16 alive for the search.
        let handle = unsafe { sys::FPDFText_FindStart(text_page, wide.as_ptr(), flags, 0) };
        if handle.is_null() {
            return Vec::new();
        }
        let mut matches = Vec::new();
        while matches.len() < MAX_MATCHES_PER_PAGE {
            // SAFETY: valid search handle.
            if unsafe { sys::FPDFText_FindNext(handle) } == 0 {
                break;
            }
            // SAFETY: valid search handle after successful FindNext.
            let raw_index = unsafe { sys::FPDFText_GetSchResultIndex(handle) };
            let raw_count = unsafe { sys::FPDFText_GetSchCount(handle) };
            if let (Ok(char_index), Ok(char_count)) = (usize::try_from(raw_index), usize::try_from(raw_count)) {
                if char_count > 0 {
                    let bounds = read_rects(text_page, to_top_left, char_index, char_count);
                    matches.push(PdfSearchMatch { page_index, char_index, char_count, bounds });
                }
            }
        }
        // SAFETY: opened above, not used after this.
        unsafe { sys::FPDFText_FindClose(handle) };
        matches
    })
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_selection_normalizes_reverse_order() {
        let forward = PdfTextSelection::normalized(2, 4, 10);
        let reverse = PdfTextSelection::normalized(2, 10, 4);
        assert_eq!(forward, reverse);
        assert_eq!(6, forward.len());
        assert!(!forward.is_empty());
        assert!(PdfTextSelection::normalized(0, 5, 5).is_empty());
    }

    #[test]
    fn utf16_helpers_roundtrip_and_strip_trailing_nuls() {
        let encoded = encode_utf16_nul("FerroUI PDF");
        assert_eq!(Some(&0u16), encoded.last());
        assert_eq!("FerroUI PDF", decode_utf16_units(&encoded));

        let mut le_bytes = Vec::new();
        for unit in &encoded {
            le_bytes.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!("FerroUI PDF", decode_utf16le_bytes(&le_bytes));
        assert_eq!("", decode_utf16le_bytes(&[0, 0]));
        assert_eq!("", decode_utf16le_bytes(&[]));
    }

    #[test]
    fn search_option_flags_map_to_pdfium_bits() {
        assert_eq!(0, PdfSearchOptions::default().flags());
        assert_eq!(sys::FPDF_MATCHCASE, PdfSearchOptions { case_sensitive: true, whole_word: false }.flags());
        assert_eq!(sys::FPDF_MATCHWHOLEWORD, PdfSearchOptions { case_sensitive: false, whole_word: true }.flags());
        assert_eq!(
            sys::FPDF_MATCHCASE | sys::FPDF_MATCHWHOLEWORD,
            PdfSearchOptions { case_sensitive: true, whole_word: true }.flags()
        );
    }
}
