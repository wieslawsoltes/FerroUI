//! `IPrintSpooler`: the printers of the system for the managed print provider, and their jobs.

use crate::page_rasterizer::PageRasterizer;
use crate::print_capabilities::PrintCapabilities;
use crate::print_job::{PrintJob, PrintJobResult};
use crate::print_ticket::PrintTicket;
use crate::printer_info::PrinterInfo;
use std::io;
use std::rc::Rc;

/// A spooler the managed print provider prints to real printers through: the printers of the
/// system, their capabilities and their jobs. Windows has one over its print spooler (#1895),
/// macOS and Linux one over IPP to CUPS and IPP Everywhere printers (#1896).
///
/// The calls are made on the UI thread.
pub trait IPrintSpooler {
    /// The printers.
    fn printers(&self) -> io::Result<Vec<PrinterInfo>>;

    /// The capabilities of a printer.
    fn capabilities(&self, printer: &PrinterInfo) -> io::Result<PrintCapabilities>;

    /// Prints `job` on `printer` with `ticket` (valid for the printer): produces the pages with
    /// [`PrintJob::spool_pages`], sends them as the printer takes them (vector documents, or
    /// pages drawn by `rasterizer` on the GPU) and returns how the job ended. The job is
    /// completed by the caller.
    fn print(&self, job: &PrintJob, printer: &PrinterInfo, ticket: &PrintTicket, rasterizer: &PageRasterizer) -> PrintJobResult;
}

/// The spooler of the platform, if it has one the managed provider can use.
#[allow(unreachable_code)]
pub(crate) fn platform_spooler() -> Option<Rc<dyn IPrintSpooler>> {
    #[cfg(windows)]
    {
        return Some(Rc::new(crate::windows_spooler::WindowsSpooler::new()));
    }
    #[cfg(all(unix, not(any(target_os = "android", target_os = "ios"))))]
    {
        return Some(Rc::new(crate::ipp::spooler::IppSpooler::new()));
    }
    None
}
