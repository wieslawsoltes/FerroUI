//! `BrowserPrintProvider`: the print provider of the browser (#1892).

use crate::browser_svg_page::{write_svg_page, SvgResources};
use ferroui_base::input::LocalBoxFuture;
use ferroui_base::media::imaging::{Bitmap, BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::media::text_formatting::GlyphInfo;
use ferroui_base::media::{GeometryPath, GlyphInfoList, GlyphRun, GlyphRunGeometryExt};
use ferroui_base::platform::{AlphaFormat, IPlatformGraphics, PixelFormats};
use ferroui_base::utilities::ReadOnlyMemory;
use ferroui_base::{PixelSize, Vector};
use ferroui_browser::{register_browser_extra_feature_provider, BrowserTopLevelImpl};
use ferroui_printing::{
    record_page, Collation, Duplexing, IPrintProvider, OutputColor, PageGlyphRun, PageImageData, PageRasterizer,
    PageResolution, PageSetupOptions, PdfDocumentWriter, PdfOptions, PrintCapabilities, PrintDialogOptions,
    PrintError, PrintJob, PrintJobResult, PrintPage, PrintSettings, PrintTicket, PrinterInfo, PrinterStatus,
    DIPS_PER_INCH,
};
use std::any::TypeId;
use std::io::{self, Write};
use std::rc::Rc;
use std::sync::Arc;

/// Registers [`BrowserPrintProvider`] as the `dyn IPrintProvider` feature on [`BrowserTopLevelImpl`].
pub fn register_browser_print_provider() {
    register_browser_extra_feature_provider(Rc::new(|top_level: &BrowserTopLevelImpl, feature_type: TypeId| {
        if feature_type != TypeId::of::<dyn IPrintProvider>() {
            return None;
        }
        let graphics = top_level.surface().map(|surface| surface.platform_graphics());
        let provider: Rc<dyn IPrintProvider> = Rc::new(BrowserPrintProvider::new(graphics));
        Some(Rc::new(provider))
    }));
}

/// The identifier of the printer that is the browser's print dialog.
pub const BROWSER_PRINTER_ID: &str = "ferroui:browser";

const RASTER_DPI: [f64; 2] = [300.0, 150.0];

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PrintedPage {
    Svg { svg: String, width_in: f64, height_in: f64 },
    Png { png: Vec<u8>, width_in: f64, height_in: f64 },
}

/// The print provider of the browser: the browser's print dialog, and print to PDF as a download.
#[derive(Clone)]
pub struct BrowserPrintProvider {
    graphics: Option<Arc<dyn IPlatformGraphics>>,
}

impl BrowserPrintProvider {
    pub fn new(graphics: Option<Arc<dyn IPlatformGraphics>>) -> Self {
        Self { graphics }
    }

    pub fn browser_printer() -> PrinterInfo {
        PrinterInfo {
            id: BROWSER_PRINTER_ID.to_string(),
            display_name: "Browser print dialog".to_string(),
            model: None,
            location: None,
            comment: None,
            is_default: true,
            is_virtual: false,
            status: PrinterStatus::Unknown,
        }
    }

    pub fn capabilities() -> PrintCapabilities {
        let mut capabilities = PrintCapabilities::pdf();
        capabilities.collation_capability = vec![Collation::Collated];
        capabilities.duplexing_capability = vec![Duplexing::OneSided];
        capabilities.output_color_capability = vec![OutputColor::Color, OutputColor::Grayscale];
        capabilities.page_resolution_capability = vec![PageResolution::uniform(RASTER_DPI[0] as u32)];
        capabilities.max_copy_count = Some(1);
        capabilities
    }

    async fn print(self, job: PrintJob) -> PrintJobResult {
        let settings = job.settings();
        if settings.printer.as_ref().is_some_and(PrinterInfo::is_save_as_pdf) {
            return self.save_pdf(job, settings).await;
        }
        if let Some(printer) = settings.printer.as_ref().filter(|printer| printer.id != BROWSER_PRINTER_ID) {
            return job.complete(PrintJobResult::Failed(PrintError::Printer(format!(
                "the browser prints through its own dialog, not to '{}'",
                printer.display_name
            ))));
        }
        let ticket = Self::capabilities().validate(&settings.ticket).validated_print_ticket;
        let mut pages = Vec::new();
        let page_count = match job.spool_pages(&ticket, |_, page| {
            pages.push(self.printed_page(page, &ticket));
            Ok(())
        }) {
            Ok(count) => count,
            Err(result) => return job.complete(result),
        };
        if job.is_cancellation_requested() {
            return job.complete(PrintJobResult::Canceled);
        }
        match print_in_page(
            &pages,
            matches!(ticket.output_color, OutputColor::Grayscale | OutputColor::Monochrome),
        )
        .await
        {
            Ok(()) => job.complete(PrintJobResult::Submitted { page_count }),
            Err(error) => job.complete(PrintJobResult::Failed(error)),
        }
    }

    fn printed_page(&self, page: &PrintPage, ticket: &PrintTicket) -> PrintedPage {
        let width_in = page.page_size.width / DIPS_PER_INCH;
        let height_in = page.page_size.height / DIPS_PER_INCH;
        let recorded = record_page(page, ticket);
        let strict = SvgResources { glyph_outline: &glyph_outline, encode_png: &encode_png, lenient: false };
        if let Ok(svg) = write_svg_page(&recorded, &strict) {
            return PrintedPage::Svg { svg, width_in, height_in };
        }
        if let Some(png) = self.render_png(page, ticket) {
            return PrintedPage::Png { png, width_in, height_in };
        }
        let lenient = SvgResources { lenient: true, ..strict };
        let svg = write_svg_page(&recorded, &lenient).unwrap_or_default();
        PrintedPage::Svg { svg, width_in, height_in }
    }

    fn render_png(&self, page: &PrintPage, ticket: &PrintTicket) -> Option<Vec<u8>> {
        let rasterizer = match &self.graphics {
            Some(graphics) => PageRasterizer::new().with_graphics(graphics.clone()),
            None => PageRasterizer::new(),
        };
        for dpi in RASTER_DPI {
            match rasterizer.render_page_image(page, ticket, dpi) {
                Ok(bitmap) => return encode_bitmap(&bitmap),
                Err(PrintError::NotSupported(_)) => continue,
                Err(_) => return None,
            }
        }
        None
    }

    async fn save_pdf(self, job: PrintJob, settings: PrintSettings) -> PrintJobResult {
        let ticket = PrintCapabilities::pdf().validate(&settings.ticket).validated_print_ticket;
        let mut writer = PdfDocumentWriter::new(PdfOptions {
            title: (!job.name().trim().is_empty()).then(|| job.name().to_string()),
            output_color: ticket.output_color,
            ..PdfOptions::default()
        });
        let page_count = match job.spool_pages(&ticket, |_, page| {
            writer.add_page(&record_page(page, &ticket));
            Ok(())
        }) {
            Ok(count) => count,
            Err(result) => return job.complete(result),
        };
        let bytes = writer.finish();
        if job.is_cancellation_requested() {
            return job.complete(PrintJobResult::Canceled);
        }
        if let Some(file) = settings.output_file.clone() {
            let written = file
                .write_with_async(Box::new(move |stream: &mut dyn Write| {
                    stream.write_all(&bytes)?;
                    stream.flush()
                }))
                .await;
            return match written {
                Ok(()) => job.complete(PrintJobResult::Submitted { page_count }),
                Err(error) => job.complete(PrintJobResult::Failed(error.into())),
            };
        }
        match download_pdf(&bytes, &pdf_file_name(job.name())) {
            Ok(()) => job.complete(PrintJobResult::Submitted { page_count }),
            Err(error) => job.complete(PrintJobResult::Failed(error)),
        }
    }
}

impl IPrintProvider for BrowserPrintProvider {
    fn can_print(&self) -> bool {
        true
    }

    fn can_show_print_dialog(&self) -> bool {
        false
    }

    fn can_show_page_setup(&self) -> bool {
        false
    }

    fn get_printers_async(&self) -> LocalBoxFuture<io::Result<Vec<PrinterInfo>>> {
        Box::pin(std::future::ready(Ok(vec![Self::browser_printer(), PrinterInfo::save_as_pdf()])))
    }

    fn get_capabilities_async(&self, printer: Option<&PrinterInfo>) -> LocalBoxFuture<io::Result<PrintCapabilities>> {
        let result = match printer {
            None => Ok(Self::capabilities()),
            Some(printer) if printer.id == BROWSER_PRINTER_ID => Ok(Self::capabilities()),
            Some(printer) if printer.is_save_as_pdf() => Ok(PrintCapabilities::pdf()),
            Some(printer) => Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("the browser has no printer '{}'", printer.display_name),
            )),
        };
        Box::pin(std::future::ready(result))
    }

    fn show_print_dialog_async(
        &self,
        _options: PrintDialogOptions,
    ) -> LocalBoxFuture<io::Result<Option<PrintSettings>>> {
        Box::pin(std::future::ready(Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the browser shows its print dialog when a job prints",
        ))))
    }

    fn show_page_setup_async(&self, _options: PageSetupOptions) -> LocalBoxFuture<io::Result<Option<PrintTicket>>> {
        Box::pin(std::future::ready(Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the browser has no page setup dialog",
        ))))
    }

    fn print_async(&self, job: PrintJob) -> LocalBoxFuture<PrintJobResult> {
        Box::pin(self.clone().print(job))
    }
}

pub(crate) fn pdf_file_name(job_name: &str) -> String {
    let name: String = job_name
        .trim()
        .chars()
        .map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .collect();
    let name = if name.is_empty() { "Document".to_string() } else { name };
    if name.to_ascii_lowercase().ends_with(".pdf") {
        name
    } else {
        format!("{name}.pdf")
    }
}

fn glyph_outline(run: &PageGlyphRun) -> Option<GeometryPath> {
    let mut characters: Vec<u16> = Vec::new();
    let mut infos = Vec::with_capacity(run.glyphs.len());
    let mut cluster = 0i32;
    for glyph in &run.glyphs {
        if !glyph.text.is_empty() || infos.is_empty() {
            cluster = characters.len() as i32;
        }
        characters.extend(glyph.text.encode_utf16());
        infos.push(GlyphInfo::with_offset(glyph.id, cluster, 0.0, glyph.offset));
    }
    let glyph_run = GlyphRun::new(
        run.font.typeface.clone(),
        run.em_size,
        ReadOnlyMemory::from_vec(characters),
        GlyphInfoList::from(infos),
        Some(run.origin),
        0,
    );
    let geometry = glyph_run.try_build_geometry()?;
    geometry.try_get_path_data()?.fill
}

fn encode_png(image: &PageImageData) -> Option<Vec<u8>> {
    let size = PixelSize::new(i32::try_from(image.width).ok()?, i32::try_from(image.height).ok()?);
    let stride = i32::try_from(image.width).ok()?.checked_mul(4)?;
    let bitmap =
        Bitmap::from_pixels(PixelFormats::RGBA8888, AlphaFormat::Unpremul, &image.rgba, size, Vector::new(96.0, 96.0), stride);
    encode_bitmap(&bitmap)
}

fn encode_bitmap(bitmap: &Bitmap) -> Option<Vec<u8>> {
    let mut png = Vec::new();
    bitmap.save(&mut png, &BitmapEncoderOptions::Png(PngBitmapEncoderOptions::DEFAULT)).ok()?;
    Some(png)
}

#[cfg(target_arch = "wasm32")]
async fn print_in_page(pages: &[PrintedPage], grayscale: bool) -> Result<(), PrintError> {
    use ferroui_browser::interop::printing_helper as page;

    let document = page::begin(grayscale);
    for printed in pages {
        match printed {
            PrintedPage::Svg { svg, width_in, height_in } => page::add_svg_page(&document, svg, *width_in, *height_in),
            PrintedPage::Png { png, width_in, height_in } => page::add_image_page(&document, png, *width_in, *height_in),
        }
    }
    page::print(&document)
        .await
        .map(|_| ())
        .map_err(|rejection| PrintError::NotSupported(format!("the browser did not print: {rejection}")))
}

#[cfg(not(target_arch = "wasm32"))]
async fn print_in_page(_pages: &[PrintedPage], _grayscale: bool) -> Result<(), PrintError> {
    Err(PrintError::NotSupported("there is no page to print in".to_string()))
}

#[cfg(target_arch = "wasm32")]
fn download_pdf(bytes: &[u8], file_name: &str) -> Result<(), PrintError> {
    ferroui_browser::interop::printing_helper::download(bytes, file_name, "application/pdf");
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn download_pdf(_bytes: &[u8], _file_name: &str) -> Result<(), PrintError> {
    Err(PrintError::NotSupported("there is no page to download in".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browser_dialog_is_the_default_printer() {
        let printer = BrowserPrintProvider::browser_printer();
        assert!(printer.is_default);
        assert!(!printer.is_save_as_pdf());
        let provider = BrowserPrintProvider::new(None);
        assert!(provider.can_print());
        assert!(!provider.can_show_print_dialog());
        assert!(!provider.can_show_page_setup());
    }

    #[test]
    fn the_browser_takes_one_copy_of_any_media() {
        let capabilities = BrowserPrintProvider::capabilities();
        assert_eq!(Some(1), capabilities.max_copy_count);
        assert!(capabilities.custom_page_media_size_capability);
        assert!(!capabilities.page_media_size_capability.is_empty());
        let mut ticket = PrintTicket::default();
        ticket.copy_count = 3;
        let validated = capabilities.validate(&ticket).validated_print_ticket;
        assert_eq!(1, validated.copy_count);
    }

    #[test]
    fn pdf_file_names_are_safe() {
        assert_eq!("Report.pdf", pdf_file_name("Report"));
        assert_eq!("Document.pdf", pdf_file_name("  "));
        assert_eq!("a_b_c.pdf", pdf_file_name("a/b:c"));
        assert_eq!("Invoice.PDF", pdf_file_name("Invoice.PDF"));
    }
}
