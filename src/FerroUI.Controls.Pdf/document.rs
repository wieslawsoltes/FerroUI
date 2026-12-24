//! A PDF document opened with PDFium: its pages, their sizes and links, and the scenes the pages
//! are drawn from.
//!
//! The names follow `Windows.Data.Pdf` (`PdfDocument`, `PdfPage`, `PageCount`, `GetPage`), the PDF
//! API of the Windows platform; the types are Rust's.
//!
//! PDFium is not thread-safe. A document and everything made from it stay on the thread that
//! opened it (the types are neither `Send` nor `Sync`), which is the UI thread for the control.

use crate::convert::DocumentImages;
use crate::image_cache::{ImageCache, IMAGE_CACHE_BUDGET};
use crate::links::{read_links, PdfLink};
use crate::outline::{read_bookmarks, read_metadata, read_page_label, PdfBookmark, PdfMetadata};
use crate::scene::PageScene;
use crate::text::{
    extract_page_text, extract_text_range, page_char_index_at, page_text_rects, search_page, PdfSearchMatch,
    PdfSearchOptions,
};
use ferroui_base::{Point, Rect, Size};
use ferroui_pdfium_sys as sys;
use std::cell::RefCell;
use std::ffi::CString;
use std::fmt;
use std::path::Path;
use std::rc::Rc;

/// How many page scenes a document keeps: the pages on the screen and a few around them.
const SCENE_CACHE: usize = 12;

/// Why a document could not be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PdfError {
    /// This build of the control has no PDFium (`ferroui-pdfium-sys`'s build script found none).
    NotLinked,
    /// The linked PDFium was built with another version of FerroUI's patch.
    PatchVersion { expected: i32, found: i32 },
    /// The file could not be read.
    Io(String),
    /// The data is not a PDF document, or it is damaged beyond repair.
    Format,
    /// The document needs a password, or the password is wrong.
    Password,
    /// The document uses a security handler PDFium does not support.
    Security,
    /// PDFium failed without a more specific reason.
    Unknown,
}

impl fmt::Display for PdfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotLinked => f.write_str("this build has no PDFium (see ferroui-pdfium-sys)"),
            Self::PatchVersion { expected, found } => {
                write!(f, "the linked PDFium has FerroUI patch version {found}, the control needs {expected}")
            }
            Self::Io(message) => write!(f, "the document could not be read: {message}"),
            Self::Format => f.write_str("the data is not a readable PDF document"),
            Self::Password => f.write_str("the document needs a password, or the password is wrong"),
            Self::Security => f.write_str("the document uses an unsupported security handler"),
            Self::Unknown => f.write_str("PDFium could not open the document"),
        }
    }
}

impl std::error::Error for PdfError {}

/// Initialises PDFium once for the process, and checks the version of FerroUI's patch.
pub(crate) fn ensure_library() -> Result<(), PdfError> {
    if !sys::is_linked() {
        return Err(PdfError::NotLinked);
    }
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        let config = sys::FPDF_LIBRARY_CONFIG::default();
        // SAFETY: the configuration is valid for the call; PDFium copies what it keeps.
        unsafe { sys::FPDF_InitLibraryWithConfig(&config) };
    });
    // SAFETY: no arguments; the library is initialised.
    let found = unsafe { sys::FPDFFerroUI_GetVersion() };
    if found != sys::FPDF_FERROUI_VERSION {
        return Err(PdfError::PatchVersion { expected: sys::FPDF_FERROUI_VERSION, found });
    }
    Ok(())
}

/// A PDF document.
pub struct PdfDocument {
    handle: sys::FPDF_DOCUMENT,
    /// PDFium reads the document from this buffer for as long as the document is open.
    _data: Box<[u8]>,
    /// The size of each page in points (1/72 inch), with its rotation applied.
    page_sizes: Vec<Size>,
    scenes: RefCell<Vec<(usize, Rc<PageScene>)>>,
    /// One bitmap per decoded image, shared by the scenes of every page (`image_cache.rs`).
    images: DocumentImages,
}

impl PdfDocument {
    /// Opens a document from its bytes. `password` opens an encrypted document.
    pub fn load_from_bytes(data: impl Into<Box<[u8]>>, password: Option<&str>) -> Result<Rc<Self>, PdfError> {
        ensure_library()?;
        let data: Box<[u8]> = data.into();
        let password = password.map(|text| CString::new(text).map_err(|_| PdfError::Password)).transpose()?;
        let password_ptr = password.as_ref().map_or(std::ptr::null(), |text| text.as_ptr());
        // SAFETY: the buffer lives as long as the document (it moves into it below), the password
        // lives through the call.
        let handle = unsafe { sys::FPDF_LoadMemDocument64(data.as_ptr().cast(), data.len(), password_ptr) };
        if handle.is_null() {
            // SAFETY: no arguments.
            return Err(match unsafe { sys::FPDF_GetLastError() } {
                2 => PdfError::Io("PDFium could not read the data".to_owned()),
                3 => PdfError::Format,
                4 => PdfError::Password,
                5 => PdfError::Security,
                _ => PdfError::Unknown,
            });
        }
        // SAFETY: the handle is a valid open document.
        let count = unsafe { sys::FPDF_GetPageCount(handle) }.max(0);
        let page_sizes = (0..count)
            .map(|index| {
                let mut size = sys::FS_SIZEF::default();
                // SAFETY: valid document and index; `size` is written.
                if unsafe { sys::FPDF_GetPageSizeByIndexF(handle, index, &mut size) } != 0 {
                    Size::new(size.width as f64, size.height as f64)
                } else {
                    // US Letter, for a page PDFium cannot size.
                    Size::new(612.0, 792.0)
                }
            })
            .collect();
        Ok(Rc::new(Self {
            handle,
            _data: data,
            page_sizes,
            scenes: RefCell::new(Vec::new()),
            images: Rc::new(RefCell::new(ImageCache::new(IMAGE_CACHE_BUDGET))),
        }))
    }

    /// Opens a document from a file.
    pub fn load_from_file(path: impl AsRef<Path>, password: Option<&str>) -> Result<Rc<Self>, PdfError> {
        let data = std::fs::read(path.as_ref()).map_err(|error| PdfError::Io(error.to_string()))?;
        Self::load_from_bytes(data, password)
    }

    /// The number of pages.
    pub fn page_count(&self) -> usize {
        self.page_sizes.len()
    }

    /// The page at `index`, or `None` past the last page.
    pub fn get_page(self: &Rc<Self>, index: usize) -> Option<PdfPage> {
        (index < self.page_count()).then(|| PdfPage { document: self.clone(), index })
    }

    /// The size of a page in points (1/72 inch), with its rotation applied.
    pub fn page_size(&self, index: usize) -> Option<Size> {
        self.page_sizes.get(index).copied()
    }

    /// Standard `/Info` metadata of the document (`Title`, `Author`, `Subject`, etc.).
    pub fn metadata(&self) -> PdfMetadata {
        read_metadata(self.handle)
    }

    /// The document's outline (table of contents / bookmarks), guarded against cyclic or
    /// pathologically deep outline trees.
    pub fn bookmarks(&self) -> Vec<PdfBookmark> {
        read_bookmarks(self.handle)
    }

    /// The authored page label of page `index` (such as `"iv"` or `"A-1"`), when the document
    /// defines page labels.
    pub fn page_label(&self, index: usize) -> Option<String> {
        (index < self.page_count()).then(|| read_page_label(self.handle, index)).flatten()
    }

    /// Searches every page in order for `query` and returns all matches with their highlight
    /// rectangles in points from each page's top-left corner.
    pub fn search(&self, query: &str, options: PdfSearchOptions) -> Vec<PdfSearchMatch> {
        if query.is_empty() {
            return Vec::new();
        }
        let mut matches = Vec::new();
        for index in 0..self.page_count() {
            if let Some(page_matches) = self.with_page(index, |page| search_page(page, index, query, options)) {
                matches.extend(page_matches);
            }
        }
        matches
    }

    pub(crate) fn handle(&self) -> sys::FPDF_DOCUMENT {
        self.handle
    }

    /// Loads a page for the duration of `f`.
    pub(crate) fn with_page<R>(&self, index: usize, f: impl FnOnce(sys::FPDF_PAGE) -> R) -> Option<R> {
        let index = i32::try_from(index).ok().filter(|index| (*index as usize) < self.page_count())?;
        // SAFETY: valid document and index.
        let page = unsafe { sys::FPDF_LoadPage(self.handle, index) };
        if page.is_null() {
            return None;
        }
        let result = f(page);
        // SAFETY: the page was loaded above and is not used after this.
        unsafe { sys::FPDF_ClosePage(page) };
        Some(result)
    }

    /// How many images the scenes built so far made, and how many times an image was drawn from
    /// one made before: an image is made, and uploaded by the render backend, once per decoded
    /// image while the document keeps it.
    #[cfg(test)]
    pub(crate) fn image_counts(&self) -> (u64, u64) {
        let images = self.images.borrow();
        (images.created(), images.reused())
    }

    /// The scene of a page: its objects as drawing commands, built once and kept for the most
    /// recently used pages.
    pub(crate) fn scene(&self, index: usize) -> Option<Rc<PageScene>> {
        {
            let mut scenes = self.scenes.borrow_mut();
            if let Some(position) = scenes.iter().position(|(page, _)| *page == index) {
                let entry = scenes.remove(position);
                let scene = entry.1.clone();
                scenes.push(entry);
                return Some(scene);
            }
        }
        let scene = Rc::new(self.with_page(index, |page| crate::convert::build_scene(page, &self.images))?);
        let mut scenes = self.scenes.borrow_mut();
        if scenes.len() >= SCENE_CACHE {
            scenes.remove(0);
        }
        scenes.push((index, scene.clone()));
        Some(scene)
    }
}

impl Drop for PdfDocument {
    fn drop(&mut self) {
        // The scenes and the images hold no PDFium handles, but drop them first anyway.
        self.scenes.borrow_mut().clear();
        self.images.borrow_mut().clear();
        // SAFETY: the document is open and nothing uses it after this.
        unsafe { sys::FPDF_CloseDocument(self.handle) };
    }
}

impl fmt::Debug for PdfDocument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PdfDocument").field("page_count", &self.page_count()).finish()
    }
}

/// A page of a [`PdfDocument`].
#[derive(Clone)]
pub struct PdfPage {
    document: Rc<PdfDocument>,
    index: usize,
}

impl PdfPage {
    /// The index of the page in its document.
    pub fn index(&self) -> usize {
        self.index
    }

    /// The size of the page in points (1/72 inch), with its rotation applied.
    pub fn size(&self) -> Size {
        self.document.page_size(self.index).unwrap_or_default()
    }

    /// The links of the page, in the page's coordinates in points from its top left corner.
    pub fn links(&self) -> Vec<PdfLink> {
        self.document.with_page(self.index, |page| read_links(self.document.handle(), page, self.index)).unwrap_or_default()
    }

    /// The authored page label (such as `"iv"` or `"A-1"`), if the document specifies one.
    pub fn label(&self) -> Option<String> {
        self.document.page_label(self.index)
    }

    /// Extracts all Unicode text on the page.
    pub fn extract_text(&self) -> String {
        self.document.with_page(self.index, extract_page_text).unwrap_or_default()
    }

    /// Extracts `char_count` characters starting at `start_char` from the page's text stream.
    pub fn extract_text_range(&self, start_char: usize, char_count: usize) -> String {
        self.document
            .with_page(self.index, |page| extract_text_range(page, start_char, char_count))
            .unwrap_or_default()
    }

    /// Returns highlight rectangles in points from the page's top-left corner (rotation applied)
    /// for `[start_char, start_char + char_count)`.
    pub fn text_rects(&self, start_char: usize, char_count: usize) -> Vec<Rect> {
        self.document
            .with_page(self.index, |page| page_text_rects(page, start_char, char_count))
            .unwrap_or_default()
    }

    /// Returns the character index nearest `point` (in points from the page's top-left corner)
    /// within `tolerance` points.
    pub fn char_index_at(&self, point: Point, tolerance: f64) -> Option<usize> {
        self.document.with_page(self.index, |page| page_char_index_at(page, point, tolerance)).flatten()
    }

    /// Searches this page for `query` with `options`.
    pub fn search(&self, query: &str, options: PdfSearchOptions) -> Vec<PdfSearchMatch> {
        self.document
            .with_page(self.index, |page| search_page(page, self.index, query, options))
            .unwrap_or_default()
    }

    /// The document of the page.
    pub fn document(&self) -> &Rc<PdfDocument> {
        &self.document
    }
}

impl fmt::Debug for PdfPage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PdfPage").field("index", &self.index).field("size", &self.size()).finish()
    }
}
