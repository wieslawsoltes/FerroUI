//! ferroui-pdfium-sys
//!
//! Hand-written declarations of the parts of PDFium's C API that the PDF control of FerroUI uses
//! (`ferroui-controls-pdf`, #285), and of the read-only getters FerroUI's patch adds to PDFium
//! (`FPDFFerroUI_*`, `external/pdfium/README.md`):
//!
//! * documents and pages: loading from memory, page count, sizes, rotation;
//! * page objects: type, matrix, bounds, colours, the stroke, paths and their segments, images,
//!   text objects and fonts, form XObjects, clip paths;
//! * through the patch: blend modes, alpha, soft masks, shadings, positioned glyphs with their
//!   outlines, the fill rule and the text of clip paths, image masks and annotation appearances;
//! * links and their actions and destinations, annotations for display;
//! * bitmaps and `FPDF_RenderPageBitmap`, which only the tests use, as their reference image.
//!
//! The build script links a static PDFium built by FerroUI's CI (see `build.rs` for where it looks).
//! A build without one still compiles: every function is then a stub that returns a null handle,
//! zero or `false`, and [`is_linked`] says so. Callers check it once and show that PDF is not
//! available instead of failing to link.
//!
//! PDFium is not thread-safe: all calls must come from one thread at a time, which the control
//! ensures by making them on the UI thread.

#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void};

/// Whether this build links PDFium. Without it, every function is a stub.
pub const fn is_linked() -> bool {
    cfg!(ferroui_pdfium_linked)
}

/// The version of FerroUI's patch this crate declares (`FPDF_FERROUI_VERSION`). A linked library
/// whose [`FPDFFerroUI_GetVersion`] differs is refused by the control.
pub const FPDF_FERROUI_VERSION: c_int = 1;

macro_rules! opaque_handles {
    ($($(#[$meta:meta])* $name:ident => $inner:ident;)*) => {
        $(
            #[doc(hidden)]
            #[repr(C)]
            pub struct $inner {
                _private: [u8; 0],
            }
            $(#[$meta])*
            pub type $name = *mut $inner;
        )*
    };
}

opaque_handles! {
    /// A document.
    FPDF_DOCUMENT => fpdf_document_t__;
    /// A loaded page.
    FPDF_PAGE => fpdf_page_t__;
    /// A page object: text, path, image, shading or form XObject.
    FPDF_PAGEOBJECT => fpdf_pageobject_t__;
    /// A segment of a path, a clip path or a glyph outline.
    FPDF_PATHSEGMENT => fpdf_pathsegment_t;
    /// A clip path.
    FPDF_CLIPPATH => fpdf_clippath_t__;
    /// A font.
    FPDF_FONT => fpdf_font_t__;
    /// A glyph outline.
    FPDF_GLYPHPATH => fpdf_glyphpath_t__;
    /// A bitmap.
    FPDF_BITMAP => fpdf_bitmap_t__;
    /// A link annotation.
    FPDF_LINK => fpdf_link_t__;
    /// An action.
    FPDF_ACTION => fpdf_action_t__;
    /// A destination.
    FPDF_DEST => fpdf_dest_t__;
    /// An annotation.
    FPDF_ANNOTATION => fpdf_annotation_t__;
    /// A bookmark (outline item).
    FPDF_BOOKMARK => fpdf_bookmark_t__;
    /// The text of a page.
    FPDF_TEXTPAGE => fpdf_textpage_t__;
    /// A search context on a text page.
    FPDF_SCHHANDLE => fpdf_schhandle_t__;
    /// An open soft mask (patch).
    FPDF_FERROUI_SOFTMASK => fpdf_ferroui_softmask_t__;
    /// A shading, borrowed from its page object (patch).
    FPDF_FERROUI_SHADING => fpdf_ferroui_shading_t__;
    /// The positioned glyphs of a text object (patch).
    FPDF_FERROUI_GLYPHS => fpdf_ferroui_glyphs_t__;
    /// An open annotation appearance (patch).
    FPDF_FERROUI_APPEARANCE => fpdf_ferroui_appearance_t__;
}

pub type FPDF_BOOL = c_int;
pub type FPDF_DWORD = c_ulong;
pub type FPDF_BYTESTRING = *const c_char;
/// UTF-16LE NUL-terminated string (`FPDF_WIDESTRING`).
pub type FPDF_WIDESTRING = *const u16;

/// `FS_MATRIX`: `[a b c d e f]`, mapping `(x, y)` to `(a x + c y + e, b x + d y + f)`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FS_MATRIX {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

impl FS_MATRIX {
    /// The identity.
    pub const IDENTITY: Self = Self { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };
}

/// `FS_RECTF`, in PDF coordinates (`top` above `bottom`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FS_RECTF {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// `FS_SIZEF`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FS_SIZEF {
    pub width: f32,
    pub height: f32,
}

/// `FPDF_LIBRARY_CONFIG` (version 2 and later).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FPDF_LIBRARY_CONFIG {
    pub version: c_int,
    pub m_pUserFontPaths: *const *const c_char,
    pub m_pIsolate: *mut c_void,
    pub m_v8EmbedderSlot: c_uint,
    pub m_pPlatform: *mut c_void,
    /// `FPDF_RENDERER_TYPE`: 0 AGG, 1 Skia (version 3 and later).
    pub m_RendererType: c_int,
}

impl Default for FPDF_LIBRARY_CONFIG {
    fn default() -> Self {
        Self {
            version: 2,
            m_pUserFontPaths: std::ptr::null(),
            m_pIsolate: std::ptr::null_mut(),
            m_v8EmbedderSlot: 0,
            m_pPlatform: std::ptr::null_mut(),
            m_RendererType: 0,
        }
    }
}

// Page object types (`FPDFPageObj_GetType`).
pub const FPDF_PAGEOBJ_UNKNOWN: c_int = 0;
pub const FPDF_PAGEOBJ_TEXT: c_int = 1;
pub const FPDF_PAGEOBJ_PATH: c_int = 2;
pub const FPDF_PAGEOBJ_IMAGE: c_int = 3;
pub const FPDF_PAGEOBJ_SHADING: c_int = 4;
pub const FPDF_PAGEOBJ_FORM: c_int = 5;

// Path segment types.
pub const FPDF_SEGMENT_UNKNOWN: c_int = -1;
pub const FPDF_SEGMENT_LINETO: c_int = 0;
pub const FPDF_SEGMENT_BEZIERTO: c_int = 1;
pub const FPDF_SEGMENT_MOVETO: c_int = 2;

// Fill modes of a path.
pub const FPDF_FILLMODE_NONE: c_int = 0;
pub const FPDF_FILLMODE_ALTERNATE: c_int = 1;
pub const FPDF_FILLMODE_WINDING: c_int = 2;

// Line caps and joins.
pub const FPDF_LINECAP_BUTT: c_int = 0;
pub const FPDF_LINECAP_ROUND: c_int = 1;
pub const FPDF_LINECAP_PROJECTING_SQUARE: c_int = 2;
pub const FPDF_LINEJOIN_MITER: c_int = 0;
pub const FPDF_LINEJOIN_ROUND: c_int = 1;
pub const FPDF_LINEJOIN_BEVEL: c_int = 2;

// Text render modes (`FPDF_TEXT_RENDERMODE`).
pub const FPDF_TEXTRENDERMODE_UNKNOWN: c_int = -1;
pub const FPDF_TEXTRENDERMODE_FILL: c_int = 0;
pub const FPDF_TEXTRENDERMODE_STROKE: c_int = 1;
pub const FPDF_TEXTRENDERMODE_FILL_STROKE: c_int = 2;
pub const FPDF_TEXTRENDERMODE_INVISIBLE: c_int = 3;
pub const FPDF_TEXTRENDERMODE_FILL_CLIP: c_int = 4;
pub const FPDF_TEXTRENDERMODE_STROKE_CLIP: c_int = 5;
pub const FPDF_TEXTRENDERMODE_FILL_STROKE_CLIP: c_int = 6;
pub const FPDF_TEXTRENDERMODE_CLIP: c_int = 7;

// Bitmap formats.
pub const FPDFBitmap_Unknown: c_int = 0;
pub const FPDFBitmap_Gray: c_int = 1;
pub const FPDFBitmap_BGR: c_int = 2;
pub const FPDFBitmap_BGRx: c_int = 3;
pub const FPDFBitmap_BGRA: c_int = 4;
pub const FPDFBitmap_BGRA_Premul: c_int = 5;

// Render flags (`FPDF_RenderPageBitmap`).
pub const FPDF_ANNOT: c_int = 0x01;
pub const FPDF_LCD_TEXT: c_int = 0x02;
pub const FPDF_REVERSE_BYTE_ORDER: c_int = 0x10;
pub const FPDF_PRINTING: c_int = 0x800;

// Action types.
pub const PDFACTION_UNSUPPORTED: c_ulong = 0;
pub const PDFACTION_GOTO: c_ulong = 1;
pub const PDFACTION_REMOTEGOTO: c_ulong = 2;
pub const PDFACTION_URI: c_ulong = 3;
pub const PDFACTION_LAUNCH: c_ulong = 4;
pub const PDFACTION_EMBEDDEDGOTO: c_ulong = 5;

// Annotation subtypes and flags that matter for display.
pub const FPDF_ANNOT_LINK: c_int = 2;
pub const FPDF_ANNOT_POPUP: c_int = 16;
pub const FPDF_ANNOT_WIDGET: c_int = 20;
pub const FPDF_ANNOT_FLAG_INVISIBLE: c_int = 1 << 0;
pub const FPDF_ANNOT_FLAG_HIDDEN: c_int = 1 << 1;
pub const FPDF_ANNOT_FLAG_NOVIEW: c_int = 1 << 5;
pub const FPDF_ANNOT_APPEARANCEMODE_NORMAL: c_int = 0;

// Text search flags (`FPDFText_FindStart`).
pub const FPDF_MATCHCASE: c_ulong = 0x0000_0001;
pub const FPDF_MATCHWHOLEWORD: c_ulong = 0x0000_0002;
pub const FPDF_CONSECUTIVE: c_ulong = 0x0000_0004;

// The patch's constants (`public/fpdf_ferroui.h`).
pub const FPDF_FERROUI_BLEND_NORMAL: c_int = 0;
pub const FPDF_FERROUI_BLEND_MULTIPLY: c_int = 1;
pub const FPDF_FERROUI_BLEND_SCREEN: c_int = 2;
pub const FPDF_FERROUI_BLEND_OVERLAY: c_int = 3;
pub const FPDF_FERROUI_BLEND_DARKEN: c_int = 4;
pub const FPDF_FERROUI_BLEND_LIGHTEN: c_int = 5;
pub const FPDF_FERROUI_BLEND_COLORDODGE: c_int = 6;
pub const FPDF_FERROUI_BLEND_COLORBURN: c_int = 7;
pub const FPDF_FERROUI_BLEND_HARDLIGHT: c_int = 8;
pub const FPDF_FERROUI_BLEND_SOFTLIGHT: c_int = 9;
pub const FPDF_FERROUI_BLEND_DIFFERENCE: c_int = 10;
pub const FPDF_FERROUI_BLEND_EXCLUSION: c_int = 11;
pub const FPDF_FERROUI_BLEND_HUE: c_int = 12;
pub const FPDF_FERROUI_BLEND_SATURATION: c_int = 13;
pub const FPDF_FERROUI_BLEND_COLOR: c_int = 14;
pub const FPDF_FERROUI_BLEND_LUMINOSITY: c_int = 15;
pub const FPDF_FERROUI_SOFTMASK_ALPHA: c_int = 0;
pub const FPDF_FERROUI_SOFTMASK_LUMINOSITY: c_int = 1;
pub const FPDF_FERROUI_SHADING_OBJECT: c_int = 0;
pub const FPDF_FERROUI_SHADING_FILL: c_int = 1;
pub const FPDF_FERROUI_SHADING_STROKE: c_int = 2;

/// Declares the functions: as `extern "C"` when PDFium is linked, as stubs that return a zeroed
/// value (a null handle, zero, `false`) when it is not.
macro_rules! pdfium_functions {
    ($(pub fn $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)?;)*) => {
        #[cfg(ferroui_pdfium_linked)]
        extern "C" {
            $(pub fn $name($($arg: $ty),*) $(-> $ret)?;)*
        }

        #[cfg(not(ferroui_pdfium_linked))]
        mod stubs {
            #[allow(unused_imports)]
            use super::*;
            $(
                #[allow(unused_variables)]
                pub unsafe extern "C" fn $name($($arg: $ty),*) $(-> $ret)? {
                    // SAFETY: every return type is a pointer, an integer, a float or `()`, for
                    // which all-zero bytes are a valid value.
                    unsafe { std::mem::zeroed() }
                }
            )*
        }

        #[cfg(not(ferroui_pdfium_linked))]
        pub use stubs::*;
    };
}

pdfium_functions! {
    // Library and documents (fpdfview.h).
    pub fn FPDF_InitLibraryWithConfig(config: *const FPDF_LIBRARY_CONFIG);
    pub fn FPDF_DestroyLibrary();
    pub fn FPDF_GetLastError() -> c_ulong;
    pub fn FPDF_LoadMemDocument64(data_buf: *const c_void, size: usize, password: FPDF_BYTESTRING) -> FPDF_DOCUMENT;
    pub fn FPDF_CloseDocument(document: FPDF_DOCUMENT);
    pub fn FPDF_GetPageCount(document: FPDF_DOCUMENT) -> c_int;
    pub fn FPDF_GetPageSizeByIndexF(document: FPDF_DOCUMENT, page_index: c_int, size: *mut FS_SIZEF) -> FPDF_BOOL;
    pub fn FPDF_LoadPage(document: FPDF_DOCUMENT, page_index: c_int) -> FPDF_PAGE;
    pub fn FPDF_ClosePage(page: FPDF_PAGE);
    pub fn FPDF_GetPageWidthF(page: FPDF_PAGE) -> f32;
    pub fn FPDF_GetPageHeightF(page: FPDF_PAGE) -> f32;
    pub fn FPDF_GetPageBoundingBox(page: FPDF_PAGE, rect: *mut FS_RECTF) -> FPDF_BOOL;

    // Bitmaps and PDFium's own raster, the reference of the tests (fpdfview.h).
    pub fn FPDFBitmap_CreateEx(width: c_int, height: c_int, format: c_int, first_scan: *mut c_void, stride: c_int) -> FPDF_BITMAP;
    pub fn FPDFBitmap_FillRect(bitmap: FPDF_BITMAP, left: c_int, top: c_int, width: c_int, height: c_int, color: FPDF_DWORD) -> FPDF_BOOL;
    pub fn FPDFBitmap_GetBuffer(bitmap: FPDF_BITMAP) -> *mut c_void;
    pub fn FPDFBitmap_GetWidth(bitmap: FPDF_BITMAP) -> c_int;
    pub fn FPDFBitmap_GetHeight(bitmap: FPDF_BITMAP) -> c_int;
    pub fn FPDFBitmap_GetStride(bitmap: FPDF_BITMAP) -> c_int;
    pub fn FPDFBitmap_GetFormat(bitmap: FPDF_BITMAP) -> c_int;
    pub fn FPDFBitmap_Destroy(bitmap: FPDF_BITMAP);
    pub fn FPDF_RenderPageBitmap(bitmap: FPDF_BITMAP, page: FPDF_PAGE, start_x: c_int, start_y: c_int, size_x: c_int, size_y: c_int, rotate: c_int, flags: c_int);
    pub fn FPDF_RenderPageBitmapWithMatrix(bitmap: FPDF_BITMAP, page: FPDF_PAGE, matrix: *const FS_MATRIX, clipping: *const FS_RECTF, flags: c_int);

    // Page objects (fpdf_edit.h).
    pub fn FPDFPage_GetRotation(page: FPDF_PAGE) -> c_int;
    pub fn FPDFPage_CountObjects(page: FPDF_PAGE) -> c_int;
    pub fn FPDFPage_GetObject(page: FPDF_PAGE, index: c_int) -> FPDF_PAGEOBJECT;
    pub fn FPDFPageObj_GetType(page_object: FPDF_PAGEOBJECT) -> c_int;
    pub fn FPDFPageObj_GetMatrix(page_object: FPDF_PAGEOBJECT, matrix: *mut FS_MATRIX) -> FPDF_BOOL;
    pub fn FPDFPageObj_GetBounds(page_object: FPDF_PAGEOBJECT, left: *mut f32, bottom: *mut f32, right: *mut f32, top: *mut f32) -> FPDF_BOOL;
    pub fn FPDFPageObj_GetFillColor(page_object: FPDF_PAGEOBJECT, r: *mut c_uint, g: *mut c_uint, b: *mut c_uint, a: *mut c_uint) -> FPDF_BOOL;
    pub fn FPDFPageObj_GetStrokeColor(page_object: FPDF_PAGEOBJECT, r: *mut c_uint, g: *mut c_uint, b: *mut c_uint, a: *mut c_uint) -> FPDF_BOOL;
    pub fn FPDFPageObj_GetStrokeWidth(page_object: FPDF_PAGEOBJECT, width: *mut f32) -> FPDF_BOOL;
    pub fn FPDFPageObj_GetLineJoin(page_object: FPDF_PAGEOBJECT) -> c_int;
    pub fn FPDFPageObj_GetLineCap(page_object: FPDF_PAGEOBJECT) -> c_int;
    pub fn FPDFPageObj_GetDashCount(page_object: FPDF_PAGEOBJECT) -> c_int;
    pub fn FPDFPageObj_GetDashArray(page_object: FPDF_PAGEOBJECT, dash_array: *mut f32, dash_count: usize) -> FPDF_BOOL;
    pub fn FPDFPageObj_GetDashPhase(page_object: FPDF_PAGEOBJECT, phase: *mut f32) -> FPDF_BOOL;
    pub fn FPDFPath_CountSegments(path: FPDF_PAGEOBJECT) -> c_int;
    pub fn FPDFPath_GetPathSegment(path: FPDF_PAGEOBJECT, index: c_int) -> FPDF_PATHSEGMENT;
    pub fn FPDFPath_GetDrawMode(path: FPDF_PAGEOBJECT, fillmode: *mut c_int, stroke: *mut FPDF_BOOL) -> FPDF_BOOL;
    pub fn FPDFPathSegment_GetPoint(segment: FPDF_PATHSEGMENT, x: *mut f32, y: *mut f32) -> FPDF_BOOL;
    pub fn FPDFPathSegment_GetType(segment: FPDF_PATHSEGMENT) -> c_int;
    pub fn FPDFPathSegment_GetClose(segment: FPDF_PATHSEGMENT) -> FPDF_BOOL;
    pub fn FPDFImageObj_GetBitmap(image_object: FPDF_PAGEOBJECT) -> FPDF_BITMAP;
    pub fn FPDFTextObj_GetFont(text: FPDF_PAGEOBJECT) -> FPDF_FONT;
    pub fn FPDFTextObj_GetFontSize(text: FPDF_PAGEOBJECT, size: *mut f32) -> FPDF_BOOL;
    pub fn FPDFTextObj_GetTextRenderMode(text: FPDF_PAGEOBJECT) -> c_int;
    pub fn FPDFFont_GetFontData(font: FPDF_FONT, buffer: *mut u8, buflen: usize, out_buflen: *mut usize) -> FPDF_BOOL;
    pub fn FPDFFont_GetIsEmbedded(font: FPDF_FONT) -> c_int;
    pub fn FPDFGlyphPath_CountGlyphSegments(glyphpath: FPDF_GLYPHPATH) -> c_int;
    pub fn FPDFGlyphPath_GetGlyphPathSegment(glyphpath: FPDF_GLYPHPATH, index: c_int) -> FPDF_PATHSEGMENT;
    pub fn FPDFFormObj_CountObjects(form_object: FPDF_PAGEOBJECT) -> c_int;
    pub fn FPDFFormObj_GetObject(form_object: FPDF_PAGEOBJECT, index: c_ulong) -> FPDF_PAGEOBJECT;

    // Clip paths (fpdf_transformpage.h).
    pub fn FPDFPageObj_GetClipPath(page_object: FPDF_PAGEOBJECT) -> FPDF_CLIPPATH;
    pub fn FPDFClipPath_CountPaths(clip_path: FPDF_CLIPPATH) -> c_int;
    pub fn FPDFClipPath_CountPathSegments(clip_path: FPDF_CLIPPATH, path_index: c_int) -> c_int;
    pub fn FPDFClipPath_GetPathSegment(clip_path: FPDF_CLIPPATH, path_index: c_int, segment_index: c_int) -> FPDF_PATHSEGMENT;

    // Links, actions, destinations, bookmarks, metadata and page labels (fpdf_doc.h).
    pub fn FPDFLink_Enumerate(page: FPDF_PAGE, start_pos: *mut c_int, link_annot: *mut FPDF_LINK) -> FPDF_BOOL;
    pub fn FPDFLink_GetAnnotRect(link_annot: FPDF_LINK, rect: *mut FS_RECTF) -> FPDF_BOOL;
    pub fn FPDFLink_GetAction(link: FPDF_LINK) -> FPDF_ACTION;
    pub fn FPDFLink_GetDest(document: FPDF_DOCUMENT, link: FPDF_LINK) -> FPDF_DEST;
    pub fn FPDFAction_GetType(action: FPDF_ACTION) -> c_ulong;
    pub fn FPDFAction_GetURIPath(document: FPDF_DOCUMENT, action: FPDF_ACTION, buffer: *mut c_void, buflen: c_ulong) -> c_ulong;
    pub fn FPDFAction_GetDest(document: FPDF_DOCUMENT, action: FPDF_ACTION) -> FPDF_DEST;
    pub fn FPDFDest_GetDestPageIndex(document: FPDF_DOCUMENT, dest: FPDF_DEST) -> c_int;
    pub fn FPDFDest_GetLocationInPage(dest: FPDF_DEST, has_x: *mut FPDF_BOOL, has_y: *mut FPDF_BOOL, has_zoom: *mut FPDF_BOOL, x: *mut f32, y: *mut f32, zoom: *mut f32) -> FPDF_BOOL;
    pub fn FPDFBookmark_GetFirstChild(document: FPDF_DOCUMENT, bookmark: FPDF_BOOKMARK) -> FPDF_BOOKMARK;
    pub fn FPDFBookmark_GetNextSibling(document: FPDF_DOCUMENT, bookmark: FPDF_BOOKMARK) -> FPDF_BOOKMARK;
    pub fn FPDFBookmark_GetTitle(bookmark: FPDF_BOOKMARK, buffer: *mut c_void, buflen: c_ulong) -> c_ulong;
    pub fn FPDFBookmark_GetCount(bookmark: FPDF_BOOKMARK) -> c_int;
    pub fn FPDFBookmark_GetDest(document: FPDF_DOCUMENT, bookmark: FPDF_BOOKMARK) -> FPDF_DEST;
    pub fn FPDFBookmark_GetAction(bookmark: FPDF_BOOKMARK) -> FPDF_ACTION;
    pub fn FPDF_GetMetaText(document: FPDF_DOCUMENT, tag: FPDF_BYTESTRING, buffer: *mut c_void, buflen: c_ulong) -> c_ulong;
    pub fn FPDF_GetPageLabel(document: FPDF_DOCUMENT, page_index: c_int, buffer: *mut c_void, buflen: c_ulong) -> c_ulong;

    // Annotations for display (fpdf_annot.h).
    pub fn FPDFPage_GetAnnotCount(page: FPDF_PAGE) -> c_int;
    pub fn FPDFPage_GetAnnot(page: FPDF_PAGE, index: c_int) -> FPDF_ANNOTATION;
    pub fn FPDFPage_CloseAnnot(annot: FPDF_ANNOTATION);
    pub fn FPDFAnnot_GetSubtype(annot: FPDF_ANNOTATION) -> c_int;
    pub fn FPDFAnnot_GetFlags(annot: FPDF_ANNOTATION) -> c_int;
    pub fn FPDFAnnot_GetRect(annot: FPDF_ANNOTATION, rect: *mut FS_RECTF) -> FPDF_BOOL;

    // Text extraction, hit-testing and search (fpdf_text.h).
    pub fn FPDFText_LoadPage(page: FPDF_PAGE) -> FPDF_TEXTPAGE;
    pub fn FPDFText_ClosePage(text_page: FPDF_TEXTPAGE);
    pub fn FPDFText_CountChars(text_page: FPDF_TEXTPAGE) -> c_int;
    pub fn FPDFText_GetText(text_page: FPDF_TEXTPAGE, start_index: c_int, count: c_int, result: *mut u16) -> c_int;
    pub fn FPDFText_GetCharBox(text_page: FPDF_TEXTPAGE, index: c_int, left: *mut f64, right: *mut f64, bottom: *mut f64, top: *mut f64) -> FPDF_BOOL;
    pub fn FPDFText_GetLooseCharBox(text_page: FPDF_TEXTPAGE, index: c_int, rect: *mut FS_RECTF) -> FPDF_BOOL;
    pub fn FPDFText_GetCharIndexAtPos(text_page: FPDF_TEXTPAGE, x: f64, y: f64, x_tolerance: f64, y_tolerance: f64) -> c_int;
    pub fn FPDFText_CountRects(text_page: FPDF_TEXTPAGE, start_index: c_int, count: c_int) -> c_int;
    pub fn FPDFText_GetRect(text_page: FPDF_TEXTPAGE, rect_index: c_int, left: *mut f64, top: *mut f64, right: *mut f64, bottom: *mut f64) -> FPDF_BOOL;
    pub fn FPDFText_FindStart(text_page: FPDF_TEXTPAGE, findwhat: FPDF_WIDESTRING, flags: c_ulong, start_index: c_int) -> FPDF_SCHHANDLE;
    pub fn FPDFText_FindNext(handle: FPDF_SCHHANDLE) -> FPDF_BOOL;
    pub fn FPDFText_FindPrev(handle: FPDF_SCHHANDLE) -> FPDF_BOOL;
    pub fn FPDFText_GetSchResultIndex(handle: FPDF_SCHHANDLE) -> c_int;
    pub fn FPDFText_GetSchCount(handle: FPDF_SCHHANDLE) -> c_int;
    pub fn FPDFText_FindClose(handle: FPDF_SCHHANDLE);

    // FerroUI's read-only getters (public/fpdf_ferroui.h of the patch).
    pub fn FPDFFerroUI_GetVersion() -> c_int;
    pub fn FPDFFerroUI_PageObj_GetBlendMode(page_object: FPDF_PAGEOBJECT) -> c_int;
    pub fn FPDFFerroUI_PageObj_GetAlpha(page_object: FPDF_PAGEOBJECT, fill_alpha: *mut f32, stroke_alpha: *mut f32) -> FPDF_BOOL;
    pub fn FPDFFerroUI_PageObj_OpenSoftMask(page: FPDF_PAGE, page_object: FPDF_PAGEOBJECT) -> FPDF_FERROUI_SOFTMASK;
    pub fn FPDFFerroUI_SoftMask_GetSubtype(mask: FPDF_FERROUI_SOFTMASK) -> c_int;
    pub fn FPDFFerroUI_SoftMask_GetMatrix(mask: FPDF_FERROUI_SOFTMASK, matrix: *mut FS_MATRIX) -> FPDF_BOOL;
    pub fn FPDFFerroUI_SoftMask_GetBackdrop(mask: FPDF_FERROUI_SOFTMASK, rgb: *mut f32) -> FPDF_BOOL;
    pub fn FPDFFerroUI_SoftMask_GetTransfer(mask: FPDF_FERROUI_SOFTMASK, table: *mut u8) -> FPDF_BOOL;
    pub fn FPDFFerroUI_SoftMask_CountObjects(mask: FPDF_FERROUI_SOFTMASK) -> c_int;
    pub fn FPDFFerroUI_SoftMask_GetObject(mask: FPDF_FERROUI_SOFTMASK, index: c_int) -> FPDF_PAGEOBJECT;
    pub fn FPDFFerroUI_SoftMask_Close(mask: FPDF_FERROUI_SOFTMASK);
    pub fn FPDFFerroUI_PageObj_GetShading(page_object: FPDF_PAGEOBJECT, which: c_int) -> FPDF_FERROUI_SHADING;
    pub fn FPDFFerroUI_PageObj_GetShadingMatrix(page_object: FPDF_PAGEOBJECT, which: c_int, matrix: *mut FS_MATRIX) -> FPDF_BOOL;
    pub fn FPDFFerroUI_Shading_GetType(shading: FPDF_FERROUI_SHADING) -> c_int;
    pub fn FPDFFerroUI_Shading_GetCoords(shading: FPDF_FERROUI_SHADING, coords: *mut f32, count: c_int) -> c_int;
    pub fn FPDFFerroUI_Shading_GetDomain(shading: FPDF_FERROUI_SHADING, t0: *mut f32, t1: *mut f32) -> FPDF_BOOL;
    pub fn FPDFFerroUI_Shading_GetExtend(shading: FPDF_FERROUI_SHADING, extend_start: *mut FPDF_BOOL, extend_end: *mut FPDF_BOOL) -> FPDF_BOOL;
    pub fn FPDFFerroUI_Shading_GetBackground(shading: FPDF_FERROUI_SHADING, rgb: *mut f32) -> FPDF_BOOL;
    pub fn FPDFFerroUI_Shading_SampleColors(shading: FPDF_FERROUI_SHADING, count: c_int, rgb: *mut f32) -> FPDF_BOOL;
    pub fn FPDFFerroUI_TextObj_OpenGlyphs(text_object: FPDF_PAGEOBJECT) -> FPDF_FERROUI_GLYPHS;
    pub fn FPDFFerroUI_Glyphs_Count(glyphs: FPDF_FERROUI_GLYPHS) -> c_int;
    pub fn FPDFFerroUI_Glyphs_Get(glyphs: FPDF_FERROUI_GLYPHS, index: c_int, matrix: *mut FS_MATRIX, glyph_index: *mut u32, char_code: *mut u32, from_font_program: *mut FPDF_BOOL) -> FPDF_BOOL;
    pub fn FPDFFerroUI_Glyphs_GetPath(glyphs: FPDF_FERROUI_GLYPHS, index: c_int) -> FPDF_GLYPHPATH;
    pub fn FPDFFerroUI_Glyphs_Close(glyphs: FPDF_FERROUI_GLYPHS);
    pub fn FPDFFerroUI_ClipPath_GetFillMode(clip_path: FPDF_CLIPPATH, path_index: c_int) -> c_int;
    pub fn FPDFFerroUI_ClipPath_CountTexts(clip_path: FPDF_CLIPPATH) -> c_int;
    pub fn FPDFFerroUI_ClipPath_GetText(clip_path: FPDF_CLIPPATH, index: c_int) -> FPDF_PAGEOBJECT;
    pub fn FPDFFerroUI_ImageObj_IsStencilMask(image_object: FPDF_PAGEOBJECT) -> FPDF_BOOL;
    pub fn FPDFFerroUI_ImageObj_GetMaskBitmap(image_object: FPDF_PAGEOBJECT) -> FPDF_BITMAP;
    pub fn FPDFFerroUI_Annot_OpenAppearance(page: FPDF_PAGE, annot: FPDF_ANNOTATION, appearance_mode: c_int) -> FPDF_FERROUI_APPEARANCE;
    pub fn FPDFFerroUI_Appearance_GetMatrix(appearance: FPDF_FERROUI_APPEARANCE, matrix: *mut FS_MATRIX) -> FPDF_BOOL;
    pub fn FPDFFerroUI_Appearance_CountObjects(appearance: FPDF_FERROUI_APPEARANCE) -> c_int;
    pub fn FPDFFerroUI_Appearance_GetObject(appearance: FPDF_FERROUI_APPEARANCE, index: c_int) -> FPDF_PAGEOBJECT;
    pub fn FPDFFerroUI_Appearance_Close(appearance: FPDF_FERROUI_APPEARANCE);
}

#[cfg(test)]
mod tests;
