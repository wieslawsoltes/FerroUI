//! The links of a page: their rectangles and where they go.

use crate::convert::page_transform;
use ferroui_base::{Point, Rect};
use ferroui_pdfium_sys as sys;
use std::ffi::c_void;

/// Where a link goes.
#[derive(Clone, Debug, PartialEq)]
pub enum PdfLinkTarget {
    /// A page of the same document, and the point of it to show when the link names one, in
    /// points from that page's top left corner.
    Page { index: usize, point: Option<Point> },
    /// An address (`URI` action). The control never opens it: the application decides.
    Uri(String),
    /// Another kind of action (remote or embedded go-to, launch), which the control does not follow.
    Other,
}

/// A link of a page.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfLink {
    /// The index of the page the link is on.
    pub page_index: usize,
    /// The area of the link, in points from the page's top left corner.
    pub bounds: Rect,
    /// Where it goes.
    pub target: PdfLinkTarget,
}

/// Reads the links of a loaded page.
pub(crate) fn read_links(document: sys::FPDF_DOCUMENT, page: sys::FPDF_PAGE, page_index: usize) -> Vec<PdfLink> {
    let (to_top_left, _) = page_transform(page);
    let mut links = Vec::new();
    let mut position = 0;
    let mut link: sys::FPDF_LINK = std::ptr::null_mut();
    // SAFETY: valid page; `position` and `link` are written by the call.
    while unsafe { sys::FPDFLink_Enumerate(page, &mut position, &mut link) } != 0 {
        let mut rect = sys::FS_RECTF::default();
        // SAFETY: `link` is the link the enumeration returned.
        if unsafe { sys::FPDFLink_GetAnnotRect(link, &mut rect) } == 0 {
            continue;
        }
        let corners = Rect::new(
            rect.left.min(rect.right) as f64,
            rect.bottom.min(rect.top) as f64,
            (rect.right - rect.left).abs() as f64,
            (rect.top - rect.bottom).abs() as f64,
        );
        let bounds = corners.transform_to_aabb(to_top_left);
        links.push(PdfLink { page_index, bounds, target: link_target(document, link) });
    }
    links
}

fn link_target(document: sys::FPDF_DOCUMENT, link: sys::FPDF_LINK) -> PdfLinkTarget {
    // SAFETY: valid document and link; the returned handles are owned by the document.
    unsafe { resolve_target(document, sys::FPDFLink_GetDest(document, link), sys::FPDFLink_GetAction(link)) }
}

/// Resolves a destination or action (shared by links and outline bookmarks).
pub(crate) fn resolve_target(
    document: sys::FPDF_DOCUMENT,
    mut destination: sys::FPDF_DEST,
    action: sys::FPDF_ACTION,
) -> PdfLinkTarget {
    // SAFETY: valid document; destination/action may be null and are checked before use.
    unsafe {
        if destination.is_null() && !action.is_null() {
            match sys::FPDFAction_GetType(action) {
                sys::PDFACTION_GOTO => destination = sys::FPDFAction_GetDest(document, action),
                sys::PDFACTION_URI => return uri(document, action).map_or(PdfLinkTarget::Other, PdfLinkTarget::Uri),
                _ => return PdfLinkTarget::Other,
            }
        }
        if destination.is_null() {
            return PdfLinkTarget::Other;
        }
        let index = sys::FPDFDest_GetDestPageIndex(document, destination);
        if index < 0 {
            return PdfLinkTarget::Other;
        }
        let (mut has_x, mut has_y, mut has_zoom) = (0, 0, 0);
        let (mut x, mut y, mut zoom) = (0.0f32, 0.0f32, 0.0f32);
        let located =
            sys::FPDFDest_GetLocationInPage(destination, &mut has_x, &mut has_y, &mut has_zoom, &mut x, &mut y, &mut zoom) != 0;
        // The point is in the PDF coordinates of the target page; it is converted with that page's
        // transform (`page_transform`).
        let point = (located && (has_x != 0 || has_y != 0))
            .then(|| Point::new(x as f64, y as f64))
            .and_then(|point| document_point(document, index, point));
        PdfLinkTarget::Page { index: index as usize, point }
    }
}

/// A point of a page in PDF coordinates, in points from the page's top left corner.
fn document_point(document: sys::FPDF_DOCUMENT, index: i32, point: Point) -> Option<Point> {
    // SAFETY: valid document; the page is closed before returning.
    unsafe {
        let page = sys::FPDF_LoadPage(document, index);
        if page.is_null() {
            return None;
        }
        let (to_top_left, _) = page_transform(page);
        sys::FPDF_ClosePage(page);
        Some(to_top_left.transform(point))
    }
}

fn uri(document: sys::FPDF_DOCUMENT, action: sys::FPDF_ACTION) -> Option<String> {
    // SAFETY: a null buffer asks for the length; the second call fills a buffer of that length.
    unsafe {
        let length = sys::FPDFAction_GetURIPath(document, action, std::ptr::null_mut(), 0);
        if length == 0 {
            return None;
        }
        let mut buffer = vec![0u8; length as usize];
        sys::FPDFAction_GetURIPath(document, action, buffer.as_mut_ptr() as *mut c_void, length);
        // The address is 7-bit ASCII ending in a zero.
        let end = buffer.iter().position(|byte| *byte == 0).unwrap_or(buffer.len());
        String::from_utf8(buffer[..end].to_vec()).ok()
    }
}
