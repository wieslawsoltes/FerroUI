//! Printing on macOS (#1888, docs/porting/printing.md): the `IPrintProvider` of a top level over
//! `IFrnPrinting` of the native library (FrnPrinting.mm), an optional extension of the native
//! factory. With the feature `printing` of the crate (`ferroui-printing`), so an application that
//! does not print links none of it.
//!
//! - `show_page_setup_async`: `NSPageLayout` as a sheet on the window (the paper and its
//!   orientation; the margins of the ticket are kept).
//! - `show_print_dialog_async`: `NSPrintPanel` as a sheet: the printer, the copies and the range.
//! - `print_async`: the document is laid out for the job's ticket and its pages written as one PDF
//!   with the PDF writer of `ferroui-printing` (vector, embedded fonts); an `NSPrintOperation`
//!   whose view draws those pages into the printer's graphics context prints them, after the print
//!   panel (with its preview and PDF menu) unless the job's settings name a printer chosen in the
//!   print dialog.

#[cfg(any(target_os = "macos", test))]
use ferroui_base::Thickness;
#[cfg(any(target_os = "macos", test))]
use ferroui_printing::{Collation, Duplexing, PageMediaSize, PageOrientation, PageRange, PrintJobResult, PrintTicket, DIPS_PER_INCH};

/// Points (1/72 inch), the unit of AppKit's paper and margins.
#[cfg(any(target_os = "macos", test))]
const POINTS_PER_INCH: f64 = 72.0;

#[cfg(any(target_os = "macos", test))]
pub(crate) fn points_to_dips(points: f64) -> f64 {
    points * DIPS_PER_INCH / POINTS_PER_INCH
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn dips_to_points(dips: f64) -> f64 {
    dips * POINTS_PER_INCH / DIPS_PER_INCH
}

/// The print settings of AppKit as the native library takes them (`FrnPrintSettings`), in points.
#[cfg(any(target_os = "macos", test))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NativePrintSettings {
    /// The paper upright.
    pub paper_width: f64,
    pub paper_height: f64,
    pub landscape: bool,
    /// Left, top, right, bottom.
    pub margins: [f64; 4],
    pub copies: i32,
    pub collate: bool,
    pub all_pages: bool,
    pub first_page: i32,
    pub last_page: i32,
    /// 0 one-sided, 1 long edge, 2 short edge.
    pub duplex: i32,
}

#[cfg(any(target_os = "macos", test))]
impl NativePrintSettings {
    /// The settings of a ticket. AppKit has one page range: a ticket with one range sets it, any
    /// other prints all pages.
    pub(crate) fn from_ticket(ticket: &PrintTicket) -> Self {
        let media = ticket.page_media_size;
        let (width, height) = if media.is_valid() {
            (dips_to_points(media.width.min(media.height)), dips_to_points(media.width.max(media.height)))
        } else {
            (0.0, 0.0)
        };
        let margins = ticket.page_margins;
        let (all_pages, first_page, last_page) = match ticket.page_ranges.as_slice() {
            [range] => match range.page_to {
                Some(to) => (false, range.page_from as i32, to as i32),
                None => (false, range.page_from as i32, i32::MAX),
            },
            _ => (true, 0, 0),
        };
        Self {
            paper_width: width,
            paper_height: height,
            landscape: ticket.page_orientation.is_landscape(),
            margins: [
                dips_to_points(margins.left),
                dips_to_points(margins.top),
                dips_to_points(margins.right),
                dips_to_points(margins.bottom),
            ],
            copies: ticket.copy_count.clamp(1, i32::MAX as u32) as i32,
            collate: ticket.collation == Collation::Collated,
            all_pages,
            first_page,
            last_page,
            duplex: match ticket.duplexing {
                Duplexing::OneSided => 0,
                Duplexing::TwoSidedLongEdge => 1,
                Duplexing::TwoSidedShortEdge => 2,
            },
        }
    }

    /// `base` with what the dialog set: the paper and orientation (the size of the ticket is kept,
    /// with its name, when it is the same), the margins when the dialog has them, the copies, the
    /// collation, the range and the duplex.
    pub(crate) fn apply_to(&self, base: &PrintTicket, with_margins: bool) -> PrintTicket {
        let mut ticket = base.clone();
        if self.paper_width > 0.0 && self.paper_height > 0.0 {
            let size = PageMediaSize::custom(points_to_dips(self.paper_width), points_to_dips(self.paper_height));
            if !ticket.page_media_size.same_size(&size) {
                ticket.page_media_size = size;
            }
        }
        if ticket.page_orientation.is_landscape() != self.landscape {
            ticket.page_orientation = if self.landscape { PageOrientation::Landscape } else { PageOrientation::Portrait };
        }
        if with_margins {
            let [left, top, right, bottom] = self.margins.map(points_to_dips);
            ticket.page_margins = Thickness::new(left, top, right, bottom);
        }
        ticket.copy_count = self.copies.max(1) as u32;
        ticket.collation = if self.collate { Collation::Collated } else { Collation::Uncollated };
        ticket.page_ranges = if self.all_pages || self.first_page < 1 {
            Vec::new()
        } else if self.last_page == i32::MAX {
            vec![PageRange::from_page(self.first_page as usize)]
        } else {
            vec![PageRange::new(self.first_page as usize, self.last_page.max(self.first_page) as usize)]
        };
        ticket.duplexing = match self.duplex {
            1 => Duplexing::TwoSidedLongEdge,
            2 => Duplexing::TwoSidedShortEdge,
            _ => Duplexing::OneSided,
        };
        ticket
    }
}

/// How an operation ends: whether it printed, and the pages of the range it printed of the
/// document's `pages`.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn operation_result(
    success: bool,
    first_page: i32,
    last_page: i32,
    pages: usize,
    cancellation_requested: bool,
) -> PrintJobResult {
    if success {
        let first = first_page.max(1) as usize;
        let last = (last_page.max(0) as usize).min(pages);
        return PrintJobResult::Submitted { page_count: last.saturating_sub(first) + usize::from(last >= first) };
    }
    if cancellation_requested {
        PrintJobResult::Canceled
    } else {
        // The user closed the panel.
        PrintJobResult::Abandoned
    }
}

#[cfg(target_os = "macos")]
pub use imp::{register_macos_print_provider, MacPrintProvider, MacPrintProviderFactory};

#[cfg(target_os = "macos")]
mod imp {
    use super::{operation_result, NativePrintSettings};
    use ferroui_base::input::LocalBoxFuture;
    use ferroui_base::{FerroLocator, LocatorExtensions, Ref};
    use ferroui_controls::TopLevel;
    use ferroui_microcom::ComPtr;
    use ferroui_native::interop::*;
    use ferroui_native::{
        frn_string_array_to_vec, guard_native_callback, register_extra_feature_provider, to_c_string, top_level_of,
        TopLevelImpl,
    };
    use ferroui_printing::{
        record_page, IPrintProvider, IPrintProviderFactory, ManagedPrintProvider, PageSetupOptions, PdfDocumentWriter,
        PdfOptions, PrintCapabilities, PrintDialogOptions, PrintError, PrintJob, PrintJobResult, PrintSettings,
        PrintTicket, PrinterInfo,
    };
    use std::any::TypeId;
    use std::cell::RefCell;
    use std::ffi::CStr;
    use std::future::Future;
    use std::io;
    use std::pin::Pin;
    use std::rc::Rc;
    use std::task::{Context, Poll, Waker};

    impl From<NativePrintSettings> for FrnPrintSettings {
        fn from(settings: NativePrintSettings) -> Self {
            let [margin_left, margin_top, margin_right, margin_bottom] = settings.margins;
            FrnPrintSettings {
                paper_width: settings.paper_width,
                paper_height: settings.paper_height,
                landscape: settings.landscape,
                margin_left,
                margin_top,
                margin_right,
                margin_bottom,
                copies: settings.copies,
                collate: settings.collate,
                all_pages: settings.all_pages,
                first_page: settings.first_page,
                last_page: settings.last_page,
                duplex: settings.duplex,
            }
        }
    }

    impl From<FrnPrintSettings> for NativePrintSettings {
        fn from(settings: FrnPrintSettings) -> Self {
            NativePrintSettings {
                paper_width: settings.paper_width,
                paper_height: settings.paper_height,
                landscape: settings.landscape,
                margins: [settings.margin_left, settings.margin_top, settings.margin_right, settings.margin_bottom],
                copies: settings.copies,
                collate: settings.collate,
                all_pages: settings.all_pages,
                first_page: settings.first_page,
                last_page: settings.last_page,
                duplex: settings.duplex,
            }
        }
    }

    /// What a dialog or an operation reported.
    enum Report {
        Dialog { accepted: bool, settings: NativePrintSettings, printer: Option<String> },
        Operation { success: bool, first_page: i32, last_page: i32 },
    }

    #[derive(Default)]
    struct Completion {
        report: Option<Report>,
        waker: Option<Waker>,
    }

    /// Receives the report of one dialog or operation on the main thread.
    struct PrintEvents {
        completion: Rc<RefCell<Completion>>,
    }

    impl PrintEvents {
        fn finish(&self, report: Report) {
            let waker = {
                let mut completion = self.completion.borrow_mut();
                if completion.report.is_some() {
                    return;
                }
                completion.report = Some(report);
                completion.waker.take()
            };
            if let Some(waker) = waker {
                waker.wake();
            }
        }
    }

    impl IFrnPrintEventsImpl for PrintEvents {
        fn dialog_closed(&self, accepted: bool, settings: FrnPrintSettings, printer_name: Option<&CStr>) {
            guard_native_callback((), || {
                let printer = printer_name.map(|name| name.to_string_lossy().into_owned());
                self.finish(Report::Dialog { accepted, settings: settings.into(), printer });
            })
        }

        fn operation_ended(&self, success: bool, first_page: i32, last_page: i32, _copies: i32) {
            guard_native_callback((), || self.finish(Report::Operation { success, first_page, last_page }))
        }
    }

    /// Waits for the report; `None` when the native side never reported (released its events).
    struct Pending(Rc<RefCell<Completion>>);

    impl Future for Pending {
        type Output = Report;

        fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Report> {
            let mut completion = self.0.borrow_mut();
            match completion.report.take() {
                Some(report) => Poll::Ready(report),
                None => {
                    completion.waker = Some(context.waker().clone());
                    Poll::Pending
                }
            }
        }
    }

    fn events() -> (ComPtr<IFrnPrintEvents>, Pending) {
        let completion = Rc::new(RefCell::new(Completion::default()));
        (IFrnPrintEvents::from_impl(PrintEvents { completion: completion.clone() }), Pending(completion))
    }

    fn failed<T: 'static>(message: &str) -> LocalBoxFuture<io::Result<T>> {
        let error = io::Error::other(message.to_string());
        Box::pin(std::future::ready(Err(error)))
    }

    /// The print service of AppKit for a top level.
    pub struct MacPrintProvider {
        printing: ComPtr<IFrnPrinting>,
        top_level: ComPtr<IFrnTopLevel>,
    }

    impl MacPrintProvider {
        /// The provider of the native top level `top_level`; `None` for a native library without
        /// printing.
        pub fn new(factory: &ComPtr<IFerroNativeFactory>, top_level: ComPtr<IFrnTopLevel>) -> Option<Self> {
            Some(Self { printing: factory.cast::<IFrnPrinting>().ok()?, top_level })
        }

        fn printer_names(&self) -> Vec<String> {
            match self.printing.get_printer_names() {
                Ok(Some(names)) => frn_string_array_to_vec(&names),
                _ => Vec::new(),
            }
        }
    }

    /// Factory creating [`MacPrintProvider`] instances for macOS top-levels.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct MacPrintProviderFactory;

    impl IPrintProviderFactory for MacPrintProviderFactory {
        fn create_provider(&self, top_level: &Ref<TopLevel>) -> Rc<dyn IPrintProvider> {
            let native = FerroLocator::current()
                .get_service::<ComPtr<IFerroNativeFactory>>()
                .and_then(|factory| {
                    let platform_impl = top_level.platform_impl()?;
                    let native_top_level = top_level_of(&*platform_impl)?.native()?;
                    MacPrintProvider::new(&factory, native_top_level)
                });
            match native {
                Some(provider) => Rc::new(provider),
                None => Rc::new(ManagedPrintProvider::new(Some(top_level))),
            }
        }
    }

    /// Registers AppKit printing on macOS as an extra top-level feature provider on [`TopLevelImpl`].
    pub fn register_macos_print_provider() {
        register_extra_feature_provider(Rc::new(|top_level: &TopLevelImpl, feature_type: TypeId| {
            if feature_type == TypeId::of::<dyn IPrintProvider>() {
                let factory = FerroLocator::current().get_service::<ComPtr<IFerroNativeFactory>>()?;
                let provider: Rc<dyn IPrintProvider> =
                    Rc::new(MacPrintProvider::new(&factory, top_level.native()?)?);
                return Some(Rc::new(provider));
            }
            None
        }));
    }

    /// The pages of the job for `ticket` as one PDF, and how many there are.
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

    impl IPrintProvider for MacPrintProvider {
        fn can_print(&self) -> bool {
            true
        }

        fn can_show_print_dialog(&self) -> bool {
            true
        }

        fn can_show_page_setup(&self) -> bool {
            true
        }

        /// The printers of the system, the default printer first.
        fn get_printers_async(&self) -> LocalBoxFuture<io::Result<Vec<PrinterInfo>>> {
            let printers = self
                .printer_names()
                .into_iter()
                .enumerate()
                .map(|(index, name)| {
                    let mut printer = PrinterInfo::new(name.clone(), name);
                    printer.is_default = index == 0;
                    printer
                })
                .collect();
            Box::pin(std::future::ready(Ok(printers)))
        }

        /// AppKit tells the capabilities of a printer to its panel, not to the application:
        /// capabilities that report nothing.
        fn get_capabilities_async(&self, _printer: Option<&PrinterInfo>) -> LocalBoxFuture<io::Result<PrintCapabilities>> {
            Box::pin(std::future::ready(Ok(PrintCapabilities::default())))
        }

        fn show_print_dialog_async(&self, options: PrintDialogOptions) -> LocalBoxFuture<io::Result<Option<PrintSettings>>> {
            let initial = options.initial_settings.clone();
            let settings = NativePrintSettings::from_ticket(&initial.ticket);
            let printer = initial.printer.as_ref().map(|printer| to_c_string(&printer.id));
            let job_name = to_c_string(&options.job_name);
            let page_count = options.page_count.map_or(0, |count| i32::try_from(count).unwrap_or(i32::MAX));
            let (events, pending) = events();
            let shown = self.printing.show_print_panel(
                Some(&self.top_level),
                settings.into(),
                printer.as_deref(),
                Some(job_name.as_c_str()),
                page_count,
                Some(&events),
            );
            if shown.is_err() {
                return failed("the print panel could not be shown");
            }
            Box::pin(async move {
                match pending.await {
                    Report::Dialog { accepted: true, settings, printer } => {
                        let ticket = settings.apply_to(&initial.ticket, false);
                        let printer = printer.map(|name| PrinterInfo::new(name.clone(), name));
                        Ok(Some(PrintSettings {
                            printer,
                            ticket,
                            output_file: initial.output_file,
                            output_folder: initial.output_folder,
                        }))
                    }
                    _ => Ok(None),
                }
            })
        }

        fn show_page_setup_async(&self, options: PageSetupOptions) -> LocalBoxFuture<io::Result<Option<PrintTicket>>> {
            let initial = options.initial_ticket.clone();
            let (events, pending) = events();
            let shown = self.printing.show_page_layout(
                Some(&self.top_level),
                NativePrintSettings::from_ticket(&initial).into(),
                Some(&events),
            );
            if shown.is_err() {
                return failed("the page layout could not be shown");
            }
            Box::pin(async move {
                match pending.await {
                    // The page layout of AppKit sets the paper and its orientation; the ticket keeps
                    // its margins.
                    Report::Dialog { accepted: true, settings, .. } => Ok(Some(settings.apply_to(&initial, false))),
                    _ => Ok(None),
                }
            })
        }

        fn print_async(&self, job: PrintJob) -> LocalBoxFuture<PrintJobResult> {
            if job.is_cancellation_requested() {
                return Box::pin(std::future::ready(job.complete(PrintJobResult::Canceled)));
            }
            let settings = job.settings();
            // A printer chosen in the print dialog prints at once; otherwise the panel asks first,
            // and chooses the range from every page.
            let show_panel = settings.printer.is_none();
            let mut ticket = settings.ticket.clone();
            let mut native = NativePrintSettings::from_ticket(&ticket);
            if show_panel {
                ticket.page_ranges.clear();
            } else {
                // The PDF has the selected pages only.
                native.all_pages = true;
            }
            let name = if job.name().trim().is_empty() { "Document".to_string() } else { job.name().trim().to_string() };
            let (pdf, pages) = match write_pdf(&job, &ticket, &name) {
                Ok(written) => written,
                Err(result) => return Box::pin(std::future::ready(job.complete(result))),
            };
            let Ok(length) = i32::try_from(pdf.len()) else {
                let error = PrintError::Document("the document is too large to print".to_string());
                return Box::pin(std::future::ready(job.complete(PrintJobResult::Failed(error))));
            };
            let printer = settings.printer.as_ref().map(|printer| to_c_string(&printer.id));
            let job_name = to_c_string(&name);
            let (events, pending) = events();
            // SAFETY: the PDF is valid for the call; the native side copies it.
            let started = unsafe {
                self.printing.run_print_operation(
                    Some(&self.top_level),
                    pdf.as_ptr().cast(),
                    length,
                    native.into(),
                    printer.as_deref(),
                    Some(job_name.as_c_str()),
                    show_panel,
                    Some(&events),
                )
            };
            if started.is_err() {
                let error = PrintError::Printer("the print operation could not start".to_string());
                return Box::pin(std::future::ready(job.complete(PrintJobResult::Failed(error))));
            }
            Box::pin(async move {
                let result = match pending.await {
                    Report::Operation { success, first_page, last_page } => {
                        operation_result(success, first_page, last_page, pages, job.is_cancellation_requested())
                    }
                    Report::Dialog { .. } => PrintJobResult::Abandoned,
                };
                job.complete(result)
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_printing::PageMediaSizeName;

    #[test]
    fn a_ticket_maps_to_points() {
        let mut ticket = PrintTicket::new()
            .with_page_media_size(PageMediaSizeName::NorthAmericaLetter)
            .with_page_orientation(PageOrientation::Landscape)
            .with_page_margins(Thickness::uniform(48.0))
            .with_copy_count(2)
            .with_page_ranges(vec![PageRange::new(2, 4)]);
        ticket.duplexing = Duplexing::TwoSidedLongEdge;
        let settings = NativePrintSettings::from_ticket(&ticket);
        assert_eq!((settings.paper_width, settings.paper_height), (612.0, 792.0));
        assert!(settings.landscape);
        assert_eq!(settings.margins, [36.0; 4]);
        assert_eq!((settings.copies, settings.collate), (2, true));
        assert_eq!((settings.all_pages, settings.first_page, settings.last_page), (false, 2, 4));
        assert_eq!(settings.duplex, 1);

        let two_ranges = PrintTicket::new().with_page_ranges(vec![PageRange::single(1), PageRange::single(3)]);
        assert!(NativePrintSettings::from_ticket(&two_ranges).all_pages);
        let open = PrintTicket::new().with_page_ranges(vec![PageRange::from_page(3)]);
        assert_eq!(NativePrintSettings::from_ticket(&open).last_page, i32::MAX);
    }

    #[test]
    fn dialog_settings_come_back_to_the_ticket() {
        let base = PrintTicket::new()
            .with_page_media_size(PageMediaSizeName::IsoA4)
            .with_page_margins(Thickness::uniform(24.0));
        let mut settings = NativePrintSettings::from_ticket(&base);
        // The same paper keeps its name; the ticket keeps its margins.
        let same = settings.apply_to(&base, false);
        assert_eq!(same.page_media_size, base.page_media_size);
        assert_eq!(same.page_margins, base.page_margins);
        assert!(same.page_ranges.is_empty());

        settings.paper_width = 612.0;
        settings.paper_height = 792.0;
        settings.landscape = true;
        settings.copies = 3;
        settings.collate = false;
        settings.all_pages = false;
        settings.first_page = 2;
        settings.last_page = 5;
        settings.duplex = 2;
        let ticket = settings.apply_to(&base, false);
        assert_eq!(ticket.page_media_size.name, Some(PageMediaSizeName::NorthAmericaLetter));
        assert_eq!(ticket.page_orientation, PageOrientation::Landscape);
        assert_eq!(ticket.copy_count, 3);
        assert_eq!(ticket.collation, Collation::Uncollated);
        assert_eq!(ticket.page_ranges, vec![PageRange::new(2, 5)]);
        assert_eq!(ticket.duplexing, Duplexing::TwoSidedShortEdge);
    }

    #[test]
    fn operations_end_the_job() {
        assert_eq!(operation_result(true, 1, 4, 4, false), PrintJobResult::Submitted { page_count: 4 });
        assert_eq!(operation_result(true, 2, 9, 4, false), PrintJobResult::Submitted { page_count: 3 });
        assert_eq!(operation_result(false, 1, 4, 4, false), PrintJobResult::Abandoned);
        assert_eq!(operation_result(false, 1, 4, 4, true), PrintJobResult::Canceled);
    }
}
