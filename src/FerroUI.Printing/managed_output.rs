//! The output of the managed print provider: print to PDF, XPS or PNG images, the file printers
//! of every platform.

use crate::page_recording::record_page;
use crate::pdf::navigation::PdfNavigation;
use crate::pdf::{PdfDocumentWriter, PdfOptions};
use crate::page_rasterizer::{PageBand, PageRasterizer};
use crate::print_document_source::{IPrintDocumentSource, PrintPage};
use crate::xps::{XpsDocumentWriter, XpsOptions};
use crate::print_job::{PrintError, PrintJob, PrintJobResult};
use crate::print_settings::PrintSettings;
use crate::print_ticket::PrintTicket;
use std::rc::Rc;

/// Produces the PDF of `job` for `ticket`: its bytes and the number of pages, or how the job
/// ended early. Each page is recorded as it is produced and written at once, so a page's
/// visual is not kept.
pub(crate) fn write_pdf(job: &PrintJob, ticket: &PrintTicket) -> Result<(Vec<u8>, usize), PrintJobResult> {
    let mut writer = PdfDocumentWriter::new(PdfOptions {
        title: (!job.name().trim().is_empty()).then(|| job.name().to_string()),
        output_color: ticket.output_color,
        ..PdfOptions::default()
    });
    let page_count = job.spool_pages(ticket, |_, page| {
        writer.add_page(&record_page(page, ticket));
        Ok(())
    })?;
    Ok((writer.finish(), page_count))
}

/// Produces the XPS document of `job` for `ticket`: its bytes and the number of pages.
pub(crate) fn write_xps(job: &PrintJob, ticket: &PrintTicket) -> Result<(Vec<u8>, usize), PrintJobResult> {
    let mut writer = XpsDocumentWriter::new(XpsOptions { ticket: Some(ticket.clone()) });
    let page_count = job.spool_pages(ticket, |_, page| {
        writer.add_page(&record_page(page, ticket));
        Ok(())
    })?;
    Ok((writer.finish(), page_count))
}

/// Produces a PNG image of each page of `job` at the resolution of `ticket`, drawn on the GPU
/// by `rasterizer`: the page numbers and the images.
pub(crate) fn write_png_pages(
    job: &PrintJob,
    ticket: &PrintTicket,
    rasterizer: &PageRasterizer,
) -> Result<Vec<(usize, Vec<u8>)>, PrintJobResult> {
    let mut images = Vec::new();
    job.spool_pages(ticket, |number, page| {
        images.push((number, page_png(page, ticket, rasterizer)?));
        Ok(())
    })?;
    Ok(images)
}

/// A page as a PNG image at the resolution of `ticket`, drawn on the GPU in bands.
pub fn page_png(page: &PrintPage, ticket: &PrintTicket, rasterizer: &PageRasterizer) -> Result<Vec<u8>, PrintError> {
    let (width, height) = PageRasterizer::page_pixel_size(page, ticket);
    let row = width as usize * 4;
    let mut rgba = vec![255u8; row * height as usize];
    rasterizer.render_page(page, ticket, &mut |band: &PageBand<'_>| {
        let bgra = band.to_bgra();
        let band_row = band.rect.width as usize * 4;
        for line in 0..band.rect.height as usize {
            let target = (band.rect.y as usize + line) * row + band.rect.x as usize * 4;
            for (column, pixel) in bgra[line * band_row..(line + 1) * band_row].chunks_exact(4).enumerate() {
                let at = target + column * 4;
                // The page is painted white: the pixels are opaque.
                rgba[at..at + 4].copy_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
            }
        }
        Ok(())
    })?;
    Ok(crate::xps::package::encode_png_rgba(width, height, &rgba))
}

/// The format of [`print_to_file`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrintFileFormat {
    /// One PDF document.
    Pdf,
    /// One XPS document.
    Xps,
    /// A PNG image for each page.
    Png,
}

/// Prints `document` to files without a dialog, on every platform: one PDF or XPS document, or a
/// PNG image of each page (drawn on the GPU by `rasterizer`). The pages of the ticket's ranges
/// are written, one copy.
///
/// # Errors
///
/// When the document has no page in the ranges, or an image cannot be drawn (no GPU device).
pub fn print_to_file(
    document: Rc<dyn IPrintDocumentSource>,
    ticket: &PrintTicket,
    format: PrintFileFormat,
    rasterizer: &PageRasterizer,
) -> Result<Vec<Vec<u8>>, PrintError> {
    let job = PrintJob::new("", document, PrintSettings::new(None, ticket.clone()));
    let result = match format {
        PrintFileFormat::Pdf => write_pdf(&job, ticket).map(|(bytes, _)| vec![bytes]),
        PrintFileFormat::Xps => write_xps(&job, ticket).map(|(bytes, _)| vec![bytes]),
        PrintFileFormat::Png => write_png_pages(&job, ticket, rasterizer).map(|images| images.into_iter().map(|(_, png)| png).collect()),
    };
    match result {
        Ok(files) => Ok(files),
        Err(PrintJobResult::Failed(error)) => Err(error),
        Err(other) => Err(PrintError::Document(format!("the document was not printed: {other:?}"))),
    }
}

/// Prints `document` to PDF with `ticket`, without a dialog or a file: the bytes of the PDF.
/// The pages of the ticket's page ranges are written, one copy; `title` goes into the document
/// information.
///
/// # Errors
///
/// When the document has no page in the ranges.
pub fn print_to_pdf(
    document: Rc<dyn IPrintDocumentSource>,
    ticket: &PrintTicket,
    title: Option<&str>,
) -> Result<Vec<u8>, PrintError> {
    let job = PrintJob::new(title.unwrap_or_default(), document, PrintSettings::new(None, ticket.clone()));
    complete_pdf(&job, write_pdf(&job, ticket))
}

/// The same with all options of the PDF document, and with what its readers can follow: `navigation`
/// is asked for the links, the outline and the structure once the document knows its pages, before the
/// first of them is written. The color of the output is the one of `ticket`.
///
/// # Errors
///
/// When the document has no page in the ranges.
pub fn print_to_pdf_with(
    document: Rc<dyn IPrintDocumentSource>,
    ticket: &PrintTicket,
    options: PdfOptions,
    navigation: impl FnOnce() -> PdfNavigation,
) -> Result<Vec<u8>, PrintError> {
    let name = options.title.clone().unwrap_or_default();
    let job = PrintJob::new(&name, document, PrintSettings::new(None, ticket.clone()));
    let mut writer = PdfDocumentWriter::new(PdfOptions { output_color: ticket.output_color, ..options });
    let mut navigation = Some(navigation);
    let result = job.spool_pages(ticket, |_, page| {
        if let Some(navigation) = navigation.take() {
            writer.set_navigation(navigation());
        }
        writer.add_page(&record_page(page, ticket));
        Ok(())
    });
    let result = result.map(|page_count| (writer.finish(), page_count));
    complete_pdf(&job, result)
}

fn complete_pdf(job: &PrintJob, result: Result<(Vec<u8>, usize), PrintJobResult>) -> Result<Vec<u8>, PrintError> {
    match result {
        Ok((bytes, page_count)) => {
            job.complete(PrintJobResult::Submitted { page_count });
            Ok(bytes)
        }
        Err(PrintJobResult::Failed(error)) => Err(error),
        Err(other) => Err(PrintError::Document(format!("the document was not printed: {other:?}"))),
    }
}
