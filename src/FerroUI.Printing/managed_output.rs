//! The output of the managed print provider.

use crate::print_job::{PrintError, PrintJob, PrintJobResult};
use crate::print_ticket::PrintTicket;

/// Produces the PDF of `job` for `ticket`: its bytes and the number of pages, or how the job
/// ended early.
///
/// The PDF writer (#1884) is not part of the crate yet: the pages are produced, so that the
/// document, its pagination and the progress of the job are exercised, and the job then fails
/// as not supported.
pub(crate) fn write_pdf(job: &PrintJob, ticket: &PrintTicket) -> Result<(Vec<u8>, usize), PrintJobResult> {
    job.spool_pages(ticket, |_, _| Ok(()))?;
    Err(PrintJobResult::Failed(PrintError::NotSupported("PDF output is not available yet".to_string())))
}
