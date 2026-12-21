//! The output of the managed print provider: print to PDF.

use crate::page_recording::record_page;
use crate::pdf::{PdfDocumentWriter, PdfOptions};
use crate::print_document_source::IPrintDocumentSource;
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
    match write_pdf(&job, ticket) {
        Ok((bytes, page_count)) => {
            job.complete(PrintJobResult::Submitted { page_count });
            Ok(bytes)
        }
        Err(PrintJobResult::Failed(error)) => Err(error),
        Err(other) => Err(PrintError::Document(format!("the document was not printed: {other:?}"))),
    }
}
