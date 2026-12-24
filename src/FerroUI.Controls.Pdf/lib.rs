//! ferroui-controls-pdf
//!
//! [`PdfView`] shows the pages of a PDF document in a scrolling column. [PDFium] parses the
//! document and interprets its content streams; the control reads the page objects (paths, text,
//! images, shadings, form XObjects, clips, blend modes, soft masks and annotation appearances)
//! through PDFium's API and FerroUI's read-only PDFium getters (`ferroui-pdfium-sys`) and draws
//! them through the FerroUI drawing context, so the render backend of the application draws every
//! page on its GPU. PDFium's own rasterizer is never used for display.
//!
//! ```xml
//! <PdfView Source="ferres://MyApp/Assets/manual.pdf" ZoomFactor="1.25" />
//! ```
//!
//! The control theme is part of this crate, one document for each theme of FerroUI; an
//! application includes the one of its theme:
//!
//! ```xml
//! <StyleInclude Source="ferres://FerroUI.Controls.Pdf/Themes/Fluent/Fluent.xaml" />
//! ```
//!
//! or, in code, `styles.add(PdfViewFluentTheme::new().as_style())` ([`PdfViewFluentTheme`],
//! [`PdfViewSimpleTheme`], [`PdfViewWinUITheme`], [`PdfViewMacOSTheme`], [`PdfViewMaterialTheme`]).
//!
//! Only the pages near the viewport have visuals; each page's drawing commands are built once and
//! kept for the recently shown pages, and the compositor keeps what a page visual recorded. A page
//! with many drawing commands is drawn into GPU textures of the render backend once and scrolled
//! and zoomed as textures, within a budget of bytes ([`PdfView::is_page_cache_enabled`]). A click
//! on a link raises [`PdfView::link_clicked`]; the view follows links to its own pages and never
//! opens an address by itself. Text extraction, pointer drag selection with clipboard copy,
//! document search with match highlights, outlines (bookmarks), document metadata, fit-to-width /
//! fit-to-page zoom helpers, and UI automation (`PdfViewAutomationPeer`) are built on PDFium's
//! standard APIs (`docs/pdf.md`).
//!
//! A build without a linked PDFium compiles and runs: [`PdfDocument::load_from_bytes`] then fails
//! with [`PdfError::NotLinked`]. An application that does not use the control links none of this
//! crate.
//!
//! [PDFium]: https://pdfium.googlesource.com/pdfium/

// The markup of other crates and the compiled markup of this one name the types of this crate by
// the name of the crate.
extern crate self as ferroui_controls_pdf;

// `compiled_xaml` (the compiled markup of the theme documents) and `compiled_markup` (the loader
// table of the crate and `register()`), which the build script generates.
ferroui_markup_xaml::include_compiled_xaml!();

#[cfg(any(test, feature = "document-assets"))]
mod assets;
mod automation;
mod convert;
mod document;
mod image_cache;
mod links;
mod outline;
mod page_cache;
mod pdf_view;
mod presenter;
mod register_types;
mod rust_paths;
mod scene;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
mod text;
mod themes;

pub use automation::PdfViewAutomationPeer;
pub use document::{PdfDocument, PdfError, PdfPage};
pub use links::{PdfLink, PdfLinkTarget};
pub use outline::{PdfBookmark, PdfMetadata};
pub use page_cache::DEFAULT_PAGE_CACHE_BUDGET;
pub use pdf_view::{PdfLinkClickedEventArgs, PdfView, MAX_ZOOM_FACTOR, MIN_ZOOM_FACTOR};
pub use presenter::{PdfPageVisual, PdfPagesPresenter};
pub use register_types::{register_classes, register_types, ASSEMBLY};
pub use text::{PdfSearchMatch, PdfSearchOptions, PdfTextSelection};
pub use themes::{PdfViewFluentTheme, PdfViewMacOSTheme, PdfViewMaterialTheme, PdfViewSimpleTheme, PdfViewWinUITheme};

/// Whether this build can open documents: `ferroui-pdfium-sys` linked a PDFium.
pub const fn is_pdfium_linked() -> bool {
    ferroui_pdfium_sys::is_linked()
}

/// What the comparison harness needs of the scenes, which are otherwise internal.
#[cfg(feature = "testing")]
pub mod scene_access {
    use crate::PdfDocument;
    use ferroui_base::media::DrawingContext;
    use ferroui_base::Size;

    /// Draws a page of a document as the control draws it, in points from its top left corner,
    /// and returns the page's size and what the conversion approximated; `None` for a page that
    /// cannot be loaded.
    pub fn draw_page(
        document: &PdfDocument,
        index: usize,
        context: &mut DrawingContext,
    ) -> Option<(Size, Vec<&'static str>)> {
        let scene = document.scene(index)?;
        scene.draw(context);
        Some((scene.size, scene.approximations.clone()))
    }
}

#[cfg(test)]
mod tests;
