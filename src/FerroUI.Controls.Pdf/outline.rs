//! Document outline (bookmarks), Info metadata, and page labels via PDFium's `fpdf_doc.h` API.

use crate::links::{resolve_target, PdfLinkTarget};
use crate::text::decode_utf16le_bytes;
use ferroui_pdfium_sys as sys;
use std::collections::HashSet;
use std::ffi::{c_void, CStr};

/// Maximum bookmark nesting depth accepted while walking a PDF outline tree.
pub(crate) const MAX_BOOKMARK_DEPTH: usize = 64;
/// Maximum total bookmarks collected from a single document to guard against malformed cyclic outlines.
pub(crate) const MAX_BOOKMARK_COUNT: usize = 10_000;

/// An entry in a PDF document's outline (table of contents / bookmarks).
#[derive(Clone, Debug, PartialEq)]
pub struct PdfBookmark {
    /// Display title of the bookmark.
    pub title: String,
    /// Destination or action the bookmark points to.
    pub target: PdfLinkTarget,
    /// Nested child bookmarks in document order.
    pub children: Vec<PdfBookmark>,
}

/// Standard document metadata from the PDF `/Info` dictionary (`FPDF_GetMetaText`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PdfMetadata {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub creator: Option<String>,
    pub producer: Option<String>,
    pub creation_date: Option<String>,
    pub modification_date: Option<String>,
}

/// Reads the outline tree of an open document, guarding against cyclic or overly deep outlines.
pub(crate) fn read_bookmarks(document: sys::FPDF_DOCUMENT) -> Vec<PdfBookmark> {
    let mut visited = HashSet::new();
    let mut remaining = MAX_BOOKMARK_COUNT;
    collect_bookmarks(document, std::ptr::null_mut(), 0, &mut visited, &mut remaining)
}

fn collect_bookmarks(
    document: sys::FPDF_DOCUMENT,
    parent: sys::FPDF_BOOKMARK,
    depth: usize,
    visited: &mut HashSet<usize>,
    remaining: &mut usize,
) -> Vec<PdfBookmark> {
    if depth >= MAX_BOOKMARK_DEPTH || *remaining == 0 {
        return Vec::new();
    }
    let mut items = Vec::new();
    // SAFETY: valid document; `parent` is null for root children or a live bookmark handle.
    let mut current = unsafe { sys::FPDFBookmark_GetFirstChild(document, parent) };
    while !current.is_null() && *remaining > 0 {
        if !visited.insert(current as usize) {
            break;
        }
        *remaining -= 1;
        let title = read_bookmark_title(current);
        // SAFETY: valid document and live bookmark handle.
        let target = unsafe {
            resolve_target(document, sys::FPDFBookmark_GetDest(document, current), sys::FPDFBookmark_GetAction(current))
        };
        let children = collect_bookmarks(document, current, depth + 1, visited, remaining);
        items.push(PdfBookmark { title, target, children });
        // SAFETY: valid document and live bookmark handle.
        current = unsafe { sys::FPDFBookmark_GetNextSibling(document, current) };
    }
    items
}

fn read_bookmark_title(bookmark: sys::FPDF_BOOKMARK) -> String {
    // SAFETY: null buffer queries byte length; second call fills buffer of that length.
    unsafe {
        let len = sys::FPDFBookmark_GetTitle(bookmark, std::ptr::null_mut(), 0);
        if len <= 2 {
            return String::new();
        }
        let mut buffer = vec![0u8; len as usize];
        let written = sys::FPDFBookmark_GetTitle(bookmark, buffer.as_mut_ptr() as *mut c_void, len);
        let used = (written as usize).min(buffer.len());
        decode_utf16le_bytes(&buffer[..used])
    }
}

/// Reads standard `/Info` metadata fields from an open document.
pub(crate) fn read_metadata(document: sys::FPDF_DOCUMENT) -> PdfMetadata {
    PdfMetadata {
        title: read_meta_field(document, c"Title"),
        author: read_meta_field(document, c"Author"),
        subject: read_meta_field(document, c"Subject"),
        keywords: read_meta_field(document, c"Keywords"),
        creator: read_meta_field(document, c"Creator"),
        producer: read_meta_field(document, c"Producer"),
        creation_date: read_meta_field(document, c"CreationDate"),
        modification_date: read_meta_field(document, c"ModDate"),
    }
}

fn read_meta_field(document: sys::FPDF_DOCUMENT, tag: &CStr) -> Option<String> {
    // SAFETY: valid document and NUL-terminated ASCII tag; null buffer queries byte length.
    unsafe {
        let len = sys::FPDF_GetMetaText(document, tag.as_ptr(), std::ptr::null_mut(), 0);
        if len <= 2 {
            return None;
        }
        let mut buffer = vec![0u8; len as usize];
        let written = sys::FPDF_GetMetaText(document, tag.as_ptr(), buffer.as_mut_ptr() as *mut c_void, len);
        let used = (written as usize).min(buffer.len());
        let text = decode_utf16le_bytes(&buffer[..used]);
        (!text.is_empty()).then_some(text)
    }
}

/// Reads the authored page label of `page_index` (for example `"iv"` or `"A-1"`), if present.
pub(crate) fn read_page_label(document: sys::FPDF_DOCUMENT, page_index: usize) -> Option<String> {
    let index = i32::try_from(page_index).ok()?;
    // SAFETY: valid document; null buffer queries byte length.
    unsafe {
        let len = sys::FPDF_GetPageLabel(document, index, std::ptr::null_mut(), 0);
        if len <= 2 {
            return None;
        }
        let mut buffer = vec![0u8; len as usize];
        let written = sys::FPDF_GetPageLabel(document, index, buffer.as_mut_ptr() as *mut c_void, len);
        let used = (written as usize).min(buffer.len());
        let text = decode_utf16le_bytes(&buffer[..used]);
        (!text.is_empty()).then_some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_default_is_all_none() {
        let meta = PdfMetadata::default();
        assert_eq!(None, meta.title);
        assert_eq!(None, meta.author);
        assert_eq!(None, meta.subject);
        assert_eq!(None, meta.keywords);
        assert_eq!(None, meta.creator);
        assert_eq!(None, meta.producer);
        assert_eq!(None, meta.creation_date);
        assert_eq!(None, meta.modification_date);
    }
}
