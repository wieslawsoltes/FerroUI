//! Printing on iPhone and iPad (#1889, docs/porting/printing.md): the `IPrintProvider` of a top
//! level over `UIPrintInteractionController` (AirPrint). Enabled via the `ios-printing` feature of
//! `ferroui-platform-integration`, so standalone `ferroui-ios` and applications that do not print
//! link none of it.
//!
//! `print_async` lays the document out for the job's ticket, records the selected pages and writes
//! them as one PDF with the PDF writer of `ferroui-printing` (vector, text with embedded fonts),
//! and hands the PDF data to the shared print interaction controller as its printing item, with a
//! `UIPrintInfo` of the job's name, color, orientation and duplex. The system's sheet (a popover
//! from the top level's view on iPad) is the dialog and the job in one: it chooses the printer, the
//! copies and the pages, and shows its own preview. The job ends with the sheet: printed (handed to
//! the printer), failed with the system's error, or abandoned when the user closed it (canceled when
//! the application asked).

#![cfg_attr(not(target_os = "ios"), allow(dead_code))]

use ferroui_printing::{Duplexing, OutputColor, PrintError, PrintJobResult, PrintTicket};

/// `UIPrintInfoOutputType`: general, grayscale.
pub(crate) const OUTPUT_GENERAL: isize = 0;
pub(crate) const OUTPUT_GRAYSCALE: isize = 2;
/// `UIPrintInfoOrientation`.
pub(crate) const ORIENTATION_PORTRAIT: isize = 0;
pub(crate) const ORIENTATION_LANDSCAPE: isize = 1;
/// `UIPrintInfoDuplex`.
pub(crate) const DUPLEX_NONE: isize = 0;
pub(crate) const DUPLEX_LONG_EDGE: isize = 1;
pub(crate) const DUPLEX_SHORT_EDGE: isize = 2;

/// The `UIPrintInfo` of a ticket: output type, orientation and duplex.
pub(crate) fn print_info_values(ticket: &PrintTicket) -> (isize, isize, isize) {
    let output = match ticket.output_color {
        OutputColor::Color => OUTPUT_GENERAL,
        OutputColor::Grayscale | OutputColor::Monochrome => OUTPUT_GRAYSCALE,
    };
    let orientation = if ticket.page_orientation.is_landscape() { ORIENTATION_LANDSCAPE } else { ORIENTATION_PORTRAIT };
    let duplex = match ticket.duplexing {
        Duplexing::OneSided => DUPLEX_NONE,
        Duplexing::TwoSidedLongEdge => DUPLEX_LONG_EDGE,
        Duplexing::TwoSidedShortEdge => DUPLEX_SHORT_EDGE,
    };
    (output, orientation, duplex)
}

/// How a job ends with the sheet: `completed` and the error of the completion handler.
pub(crate) fn interaction_result(
    completed: bool,
    error: Option<String>,
    pages: usize,
    cancellation_requested: bool,
) -> PrintJobResult {
    match (completed, error) {
        (_, Some(error)) => PrintJobResult::Failed(PrintError::Printer(error)),
        (true, None) => PrintJobResult::Submitted { page_count: pages },
        (false, None) if cancellation_requested => PrintJobResult::Canceled,
        // The user closed the sheet.
        (false, None) => PrintJobResult::Abandoned,
    }
}

/// The name of a job as the sheet shows it.
pub(crate) fn job_name(name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        "Document".to_string()
    } else {
        name.to_string()
    }
}

#[cfg(target_os = "ios")]
pub use uikit::{register_ios_print_provider, IosPrintProvider, IosPrintProviderFactory};

#[cfg(target_os = "ios")]
mod uikit {
    use super::{interaction_result, job_name, print_info_values};
    use block2::RcBlock;
    use ferroui_base::input::LocalBoxFuture;
    use ferroui_base::Ref;
    use ferroui_controls::TopLevel;
    use ferroui_ios::{register_ios_extra_feature_provider, top_level_of, FerroView, TopLevelImpl};
    use ferroui_printing::{
        record_page, IPrintProvider, IPrintProviderFactory, ManagedPrintProvider, PageSetupOptions, PdfDocumentWriter,
        PdfOptions, PrintCapabilities, PrintDialogOptions, PrintError, PrintJob, PrintJobResult, PrintSettings,
        PrintTicket, PrinterInfo,
    };
    use ferroui_system::task::oneshot;
    use objc2::rc::Weak;
    use objc2::runtime::Bool;
    use objc2::MainThreadMarker;
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_foundation::{NSData, NSError, NSString};
    use objc2_ui_kit::{
        UIDevice, UIPrintInfo, UIPrintInfoDuplex, UIPrintInfoOrientation, UIPrintInfoOutputType,
        UIPrintInteractionController, UIUserInterfaceIdiom,
    };
    use std::any::TypeId;
    use std::cell::RefCell;
    use std::io;
    use std::ptr::NonNull;
    use std::rc::Rc;

    /// The print service of the system for the view of a top level.
    pub struct IosPrintProvider {
        view: Weak<FerroView>,
    }

    impl IosPrintProvider {
        pub fn new(view: Weak<FerroView>) -> Self {
            Self { view }
        }
    }

    /// Factory creating [`IosPrintProvider`] instances for iOS top-levels.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct IosPrintProviderFactory;

    impl IPrintProviderFactory for IosPrintProviderFactory {
        fn create_provider(&self, top_level: &Ref<TopLevel>) -> Rc<dyn IPrintProvider> {
            let native = top_level
                .platform_impl()
                .and_then(|platform_impl| top_level_of(&*platform_impl)?.view())
                .map(|view| IosPrintProvider::new(Weak::from_retained(&view)));
            match native {
                Some(provider) => Rc::new(provider),
                None => Rc::new(ManagedPrintProvider::new(Some(top_level))),
            }
        }
    }

    /// Registers AirPrint printing on iOS as an extra top-level feature provider on [`TopLevelImpl`].
    pub fn register_ios_print_provider() {
        register_ios_extra_feature_provider(Rc::new(|top_level: &TopLevelImpl, feature_type: TypeId| {
            if feature_type == TypeId::of::<dyn IPrintProvider>() {
                let view = top_level.view()?;
                let provider: Rc<dyn IPrintProvider> = Rc::new(IosPrintProvider::new(Weak::from_retained(&view)));
                return Some(Rc::new(provider));
            }
            None
        }));
    }

    /// The selected pages of the job for `ticket` as one PDF, and how many there are.
    fn write_pdf(job: &PrintJob, ticket: &PrintTicket, name: &str) -> Result<(Vec<u8>, usize), PrintJobResult> {
        let mut writer = PdfDocumentWriter::new(PdfOptions {
            title: Some(name.to_string()),
            output_color: ticket.output_color,
            ..PdfOptions::default()
        });
        let pages = job.spool_pages(ticket, |_, page| {
            writer.add_page(&record_page(page, ticket));
            Ok(())
        })?;
        Ok((writer.finish(), pages))
    }

    impl IPrintProvider for IosPrintProvider {
        fn can_print(&self) -> bool {
            MainThreadMarker::new().is_some_and(UIPrintInteractionController::isPrintingAvailable)
        }

        /// The sheet of the system opens with [`print_async`](Self::print_async): it is the dialog
        /// and the job in one, and gives no settings back to the application.
        fn can_show_print_dialog(&self) -> bool {
            false
        }

        fn can_show_page_setup(&self) -> bool {
            false
        }

        /// The sheet chooses the printer and does not list the printers to the application.
        fn get_printers_async(&self) -> LocalBoxFuture<io::Result<Vec<PrinterInfo>>> {
            Box::pin(std::future::ready(Ok(Vec::new())))
        }

        /// The system does not tell the capabilities of a printer before the sheet: capabilities
        /// that report nothing.
        fn get_capabilities_async(&self, _printer: Option<&PrinterInfo>) -> LocalBoxFuture<io::Result<PrintCapabilities>> {
            Box::pin(std::future::ready(Ok(PrintCapabilities::default())))
        }

        fn show_print_dialog_async(&self, _options: PrintDialogOptions) -> LocalBoxFuture<io::Result<Option<PrintSettings>>> {
            Box::pin(std::future::ready(Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "the iOS print sheet opens with print_async",
            ))))
        }

        fn show_page_setup_async(&self, _options: PageSetupOptions) -> LocalBoxFuture<io::Result<Option<PrintTicket>>> {
            Box::pin(std::future::ready(Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "iOS has no page setup dialog; the print sheet chooses the paper",
            ))))
        }

        fn print_async(&self, job: PrintJob) -> LocalBoxFuture<PrintJobResult> {
            let Some(mtm) = MainThreadMarker::new() else {
                let error = PrintError::NotSupported("printing starts on the main thread".to_string());
                return Box::pin(std::future::ready(job.complete(PrintJobResult::Failed(error))));
            };
            if job.is_cancellation_requested() {
                return Box::pin(std::future::ready(job.complete(PrintJobResult::Canceled)));
            }
            if !UIPrintInteractionController::isPrintingAvailable(mtm) {
                let error = PrintError::NotSupported("printing is not available on this device".to_string());
                return Box::pin(std::future::ready(job.complete(PrintJobResult::Failed(error))));
            }
            let Some(view) = self.view.load() else {
                let error = PrintError::NotSupported("the view of the top level is gone".to_string());
                return Box::pin(std::future::ready(job.complete(PrintJobResult::Failed(error))));
            };
            let ticket = job.settings().ticket;
            let name = job_name(job.name());
            let (pdf, pages) = match write_pdf(&job, &ticket, &name) {
                Ok(written) => written,
                Err(result) => return Box::pin(std::future::ready(job.complete(result))),
            };

            let controller = UIPrintInteractionController::sharedPrintController(mtm);
            let info = UIPrintInfo::printInfo(mtm);
            let (output, orientation, duplex) = print_info_values(&ticket);
            info.setJobName(&NSString::from_str(&name));
            info.setOutputType(UIPrintInfoOutputType(output));
            info.setOrientation(UIPrintInfoOrientation(orientation));
            info.setDuplex(UIPrintInfoDuplex(duplex));
            controller.setPrintInfo(Some(&info));
            controller.setShowsNumberOfCopies(true);
            #[allow(deprecated)]
            controller.setShowsPageRange(true);
            // The pages are laid out for the ticket's paper and orientation already.
            controller.setShowsPaperOrientation(false);
            let data = NSData::with_bytes(&pdf);
            // SAFETY: PDF data is a printing item the controller takes (`canPrintData:`).
            unsafe { controller.setPrintingItem(Some(&data)) };

            let (sender, receiver) = oneshot::channel::<(bool, Option<String>)>();
            let sender = RefCell::new(Some(sender));
            let block = RcBlock::new(
                move |_controller: NonNull<UIPrintInteractionController>, completed: Bool, error: *mut NSError| {
                    // SAFETY: the error of the completion handler, null or an `NSError` that lives
                    // for the call.
                    let error = unsafe { error.as_ref() }.map(|error| error.localizedDescription().to_string());
                    if let Some(sender) = sender.borrow_mut().take() {
                        // A job whose wait was dropped does not want the outcome.
                        let _ = sender.send((completed.as_bool(), error));
                    }
                },
            );
            let on_pad = UIDevice::currentDevice(mtm).userInterfaceIdiom() == UIUserInterfaceIdiom::Pad;
            // SAFETY: the completion handler is a block of the declared type that UIKit copies; the
            // view is in a window while its top level prints.
            let presented = unsafe {
                if on_pad {
                    // A popover from the middle of the top of the view.
                    let bounds = view.bounds();
                    let anchor = CGRect::new(
                        CGPoint::new(bounds.origin.x + bounds.size.width / 2.0, bounds.origin.y),
                        CGSize::new(1.0, 1.0),
                    );
                    controller.presentFromRect_inView_animated_completionHandler(
                        anchor,
                        &view,
                        true,
                        RcBlock::as_ptr(&block),
                    )
                } else {
                    controller.presentAnimated_completionHandler(true, RcBlock::as_ptr(&block))
                }
            };
            if !presented {
                let error = PrintError::Printer("the print sheet could not be shown".to_string());
                return Box::pin(std::future::ready(job.complete(PrintJobResult::Failed(error))));
            }
            Box::pin(async move {
                // The block lives as long as the job is waited for.
                let block = block;
                let outcome = receiver.await;
                drop(block);
                let result = match outcome {
                    Ok((completed, error)) => interaction_result(completed, error, pages, job.is_cancellation_requested()),
                    Err(_) => PrintJobResult::Abandoned,
                };
                job.complete(result)
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_printing::PageOrientation;

    #[test]
    fn the_print_info_follows_the_ticket() {
        let ticket = PrintTicket::new();
        assert_eq!(print_info_values(&ticket), (OUTPUT_GENERAL, ORIENTATION_PORTRAIT, DUPLEX_NONE));
        let mut ticket = PrintTicket::new().with_page_orientation(PageOrientation::Landscape);
        ticket.output_color = OutputColor::Monochrome;
        ticket.duplexing = Duplexing::TwoSidedShortEdge;
        assert_eq!(print_info_values(&ticket), (OUTPUT_GRAYSCALE, ORIENTATION_LANDSCAPE, DUPLEX_SHORT_EDGE));
        ticket.page_orientation = PageOrientation::ReverseLandscape;
        ticket.duplexing = Duplexing::TwoSidedLongEdge;
        ticket.output_color = OutputColor::Grayscale;
        assert_eq!(print_info_values(&ticket), (OUTPUT_GRAYSCALE, ORIENTATION_LANDSCAPE, DUPLEX_LONG_EDGE));
    }

    #[test]
    fn the_sheet_ends_the_job() {
        assert_eq!(interaction_result(true, None, 3, false), PrintJobResult::Submitted { page_count: 3 });
        assert_eq!(interaction_result(false, None, 3, false), PrintJobResult::Abandoned);
        assert_eq!(interaction_result(false, None, 3, true), PrintJobResult::Canceled);
        assert_eq!(
            interaction_result(false, Some("offline".into()), 3, false),
            PrintJobResult::Failed(PrintError::Printer("offline".into()))
        );
    }

    #[test]
    fn jobs_have_a_name() {
        assert_eq!(job_name("  Report "), "Report");
        assert_eq!(job_name(" "), "Document");
    }
}
