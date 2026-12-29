//! Printing on Android (#1890): the `IPrintProvider` of a top level whose context is an activity,
//! on `PrintManager` with a `PrintDocumentAdapter` (`FerroPrintAdapter` of the Java layer).

use ferroui_base::Thickness;
use ferroui_printing::{
    Duplexing, OutputColor, PageCount, PageMediaSize, PageOrientation, PageRange, PageResolution, PrintCapabilities,
    PrintError, PrintJobResult, PrintTicket, DIPS_PER_INCH,
};

/// The Java adapter.
#[cfg(target_os = "android")]
pub(crate) const FERRO_PRINT_ADAPTER: &str = "org/ferroui/android/FerroPrintAdapter";

/// `FerroPrintAdapter.KIND_LAYOUT`.
#[cfg(target_os = "android")]
pub(crate) const KIND_LAYOUT: i32 = 1;
/// `FerroPrintAdapter.KIND_WRITE`.
#[cfg(target_os = "android")]
pub(crate) const KIND_WRITE: i32 = 2;
/// `FerroPrintAdapter.KIND_FINISH`.
#[cfg(target_os = "android")]
pub(crate) const KIND_FINISH: i32 = 3;

/// `PrintDocumentInfo.PAGE_COUNT_UNKNOWN`.
pub(crate) const PAGE_COUNT_UNKNOWN: i32 = -1;

/// `PrintAttributes.COLOR_MODE_MONOCHROME`.
pub(crate) const COLOR_MODE_MONOCHROME: i32 = 1;
/// `PrintAttributes.COLOR_MODE_COLOR`.
pub(crate) const COLOR_MODE_COLOR: i32 = 2;
/// `PrintAttributes.DUPLEX_MODE_NONE`.
pub(crate) const DUPLEX_MODE_NONE: i32 = 1;
/// `PrintAttributes.DUPLEX_MODE_LONG_EDGE`.
pub(crate) const DUPLEX_MODE_LONG_EDGE: i32 = 2;
/// `PrintAttributes.DUPLEX_MODE_SHORT_EDGE`.
pub(crate) const DUPLEX_MODE_SHORT_EDGE: i32 = 4;

/// `PrintJobInfo.STATE_QUEUED`.
pub(crate) const STATE_QUEUED: i32 = 2;
/// `PrintJobInfo.STATE_STARTED`.
pub(crate) const STATE_STARTED: i32 = 3;
/// `PrintJobInfo.STATE_BLOCKED`.
pub(crate) const STATE_BLOCKED: i32 = 4;
/// `PrintJobInfo.STATE_COMPLETED`.
pub(crate) const STATE_COMPLETED: i32 = 5;
/// `PrintJobInfo.STATE_FAILED`.
pub(crate) const STATE_FAILED: i32 = 6;

/// A 0-based page index from the system at or above this is the open end of `PageRange.ALL_PAGES`.
const OPEN_END: i64 = i32::MAX as i64 - 1;

/// Thousandths of an inch, the unit of the media sizes and margins of the system.
const MILS_PER_INCH: f64 = 1000.0;

fn mils_to_dips(mils: i32) -> f64 {
    f64::from(mils) * DIPS_PER_INCH / MILS_PER_INCH
}

fn dips_to_mils(dips: f64) -> i32 {
    (dips * MILS_PER_INCH / DIPS_PER_INCH).round() as i32
}

/// The `PrintAttributes` the system laid the document out for, as `FerroPrintAdapter.describe`
/// writes them: `width height portrait left top right bottom hdpi vdpi color duplex`, sizes in
/// mils, 0 for what the attributes do not have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AndroidPrintAttributes {
    /// The media size as the system has it (a landscape media size is wider than high).
    pub width_mils: i32,
    pub height_mils: i32,
    /// `MediaSize.isPortrait()`.
    pub portrait: bool,
    /// The printer's minimum margins, left, top, right, bottom, in mils, for the media upright.
    pub min_margins_mils: [i32; 4],
    pub horizontal_dpi: i32,
    pub vertical_dpi: i32,
    pub color_mode: i32,
    pub duplex_mode: i32,
}

impl AndroidPrintAttributes {
    /// Reads what `FerroPrintAdapter.describe` wrote; `None` for anything else.
    pub fn parse(text: &str) -> Option<Self> {
        let values: Vec<i32> = text.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
        let [width, height, portrait, left, top, right, bottom, hdpi, vdpi, color, duplex] = values[..] else {
            return None;
        };
        Some(Self {
            width_mils: width,
            height_mils: height,
            portrait: portrait != 0,
            min_margins_mils: [left, top, right, bottom],
            horizontal_dpi: hdpi,
            vertical_dpi: vdpi,
            color_mode: color,
            duplex_mode: duplex,
        })
    }

    /// The attributes a print starts with, from the ticket of the job: the media size upright in
    /// mils, whether it is turned, the color mode and the duplex mode (0 for none).
    pub fn initial(ticket: &PrintTicket) -> (i32, i32, bool, i32, i32) {
        let media = ticket.page_media_size;
        let (width, height) =
            if media.is_valid() { (dips_to_mils(media.width), dips_to_mils(media.height)) } else { (0, 0) };
        let color = match ticket.output_color {
            OutputColor::Color => COLOR_MODE_COLOR,
            OutputColor::Grayscale | OutputColor::Monochrome => COLOR_MODE_MONOCHROME,
        };
        let duplex = match ticket.duplexing {
            Duplexing::OneSided => DUPLEX_MODE_NONE,
            Duplexing::TwoSidedLongEdge => DUPLEX_MODE_LONG_EDGE,
            Duplexing::TwoSidedShortEdge => DUPLEX_MODE_SHORT_EDGE,
        };
        (width.min(height), width.max(height), ticket.page_orientation.is_landscape(), color, duplex)
    }
}

/// The ticket the document is laid out with for the attributes the user chose.
pub fn ticket_for_attributes(base: &PrintTicket, attributes: &AndroidPrintAttributes) -> PrintTicket {
    let mut ticket = base.clone();
    ticket.page_ranges.clear();
    if attributes.width_mils > 0 && attributes.height_mils > 0 {
        let short = attributes.width_mils.min(attributes.height_mils);
        let long = attributes.width_mils.max(attributes.height_mils);
        let size = PageMediaSize::custom(mils_to_dips(short), mils_to_dips(long));
        if !ticket.page_media_size.same_size(&size) {
            ticket.page_media_size = size;
        }
        let landscape = !attributes.portrait;
        if ticket.page_orientation.is_landscape() != landscape {
            ticket.page_orientation = if landscape { PageOrientation::Landscape } else { PageOrientation::Portrait };
        }
    }
    if attributes.horizontal_dpi > 0 && attributes.vertical_dpi > 0 {
        ticket.page_resolution = PageResolution::new(attributes.horizontal_dpi as u32, attributes.vertical_dpi as u32);
    }
    match attributes.color_mode {
        COLOR_MODE_COLOR => ticket.output_color = OutputColor::Color,
        COLOR_MODE_MONOCHROME if ticket.output_color == OutputColor::Color => ticket.output_color = OutputColor::Grayscale,
        _ => {}
    }
    match attributes.duplex_mode {
        DUPLEX_MODE_NONE => ticket.duplexing = Duplexing::OneSided,
        DUPLEX_MODE_LONG_EDGE => ticket.duplexing = Duplexing::TwoSidedLongEdge,
        DUPLEX_MODE_SHORT_EDGE => ticket.duplexing = Duplexing::TwoSidedShortEdge,
        _ => {}
    }
    ticket.copy_count = 1;
    let [left, top, right, bottom] = attributes.min_margins_mils;
    let capabilities = PrintCapabilities {
        minimum_margins: Thickness::new(mils_to_dips(left), mils_to_dips(top), mils_to_dips(right), mils_to_dips(bottom)),
        ..PrintCapabilities::default()
    };
    capabilities.validate(&ticket).validated_print_ticket
}

/// The page count `onLayout` reports.
pub fn layout_page_count(count: PageCount) -> i32 {
    match count {
        PageCount::Final(count) => i32::try_from(count).unwrap_or(i32::MAX),
        PageCount::Intermediate(_) => PAGE_COUNT_UNKNOWN,
    }
}

/// The page ranges of a ticket for the pages the system asks for in `onWrite`.
pub fn parse_requested_pages(text: &str) -> Vec<PageRange> {
    let mut ranges = Vec::new();
    for part in text.split(',').map(str::trim).filter(|part| !part.is_empty()) {
        let Some((start, end)) = part.split_once('-') else { return Vec::new() };
        let (Ok(start), Ok(end)) = (start.trim().parse::<i64>(), end.trim().parse::<i64>()) else {
            return Vec::new();
        };
        if start < 0 || end < start {
            return Vec::new();
        }
        if start == 0 && end >= OPEN_END {
            return Vec::new();
        }
        let from = (start + 1) as usize;
        ranges.push(if end >= OPEN_END { PageRange::from_page(from) } else { PageRange::new(from, (end + 1) as usize) });
    }
    ranges
}

/// The pages written, 1-based and in order, as `start-end` pairs of 0-based pages.
pub fn format_written_pages(pages: &[usize]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut iter = pages.iter().copied().filter(|page| *page > 0).peekable();
    while let Some(start) = iter.next() {
        let mut end = start;
        while iter.peek() == Some(&(end + 1)) {
            end += 1;
            iter.next();
        }
        parts.push(format!("{}-{}", start - 1, end - 1));
    }
    parts.join(",")
}

/// How a job ended, from the state of the system's print job when the adapter finished.
pub fn finish_result(state: i32, pages_written: usize, cancellation_requested: bool) -> PrintJobResult {
    match state {
        STATE_QUEUED | STATE_STARTED | STATE_BLOCKED | STATE_COMPLETED => {
            PrintJobResult::Submitted { page_count: pages_written }
        }
        STATE_FAILED => {
            PrintJobResult::Failed(PrintError::Printer("the print service reported the job as failed".to_string()))
        }
        _ if cancellation_requested => PrintJobResult::Canceled,
        _ => PrintJobResult::Abandoned,
    }
}

#[cfg(target_os = "android")]
pub use imp::{register_android_print_provider, AndroidPrintProvider};

#[cfg(target_os = "android")]
mod imp {
    use super::{
        finish_result, format_written_pages, layout_page_count, parse_requested_pages, ticket_for_attributes,
        AndroidPrintAttributes, FERRO_PRINT_ADAPTER, KIND_FINISH, KIND_LAYOUT, KIND_WRITE,
    };
    use ferroui_android::interop::java::{call_static_object, call_void, is_instance_of, JavaClass, JavaObject, JavaValue};
    use ferroui_android::interop::java_callback::{JavaCallback, JavaCallbackArgs};
    use ferroui_android::platform::TopLevelImpl;
    use ferroui_android::register_android_extra_feature_provider;
    use ferroui_base::input::LocalBoxFuture;
    use ferroui_printing::{
        record_page, IPrintProvider, PageSetupOptions, PdfDocumentWriter, PdfOptions, PrintCapabilities,
        PrintDialogOptions, PrintError, PrintJob, PrintJobResult, PrintSettings, PrintTicket, PrinterInfo,
    };
    use ferroui_system::task::oneshot;
    use std::any::TypeId;
    use std::cell::{Cell, RefCell};
    use std::fs::File;
    use std::io::{self, Write};
    use std::os::fd::FromRawFd;
    use std::rc::Rc;

    /// Registers [`AndroidPrintProvider`] on [`TopLevelImpl`] via the standalone extra-feature hook.
    pub fn register_android_print_provider() {
        register_android_extra_feature_provider(Rc::new(|top_level: &TopLevelImpl, feature_type: TypeId| {
            if feature_type != TypeId::of::<dyn IPrintProvider>() {
                return None;
            }
            if !is_instance_of(top_level.context(), "android/app/Activity") {
                return None;
            }
            let provider: Rc<dyn IPrintProvider> = Rc::new(AndroidPrintProvider::new(top_level.context().clone()));
            Some(Rc::new(provider))
        }));
    }

    /// The print service of the system for the activity of a top level.
    pub struct AndroidPrintProvider {
        activity: JavaObject,
    }

    impl AndroidPrintProvider {
        pub fn new(activity: JavaObject) -> Self {
            Self { activity }
        }
    }

    impl IPrintProvider for AndroidPrintProvider {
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
            Box::pin(std::future::ready(Ok(Vec::new())))
        }

        fn get_capabilities_async(&self, _printer: Option<&PrinterInfo>) -> LocalBoxFuture<io::Result<PrintCapabilities>> {
            Box::pin(std::future::ready(Ok(PrintCapabilities::default())))
        }

        fn show_print_dialog_async(&self, _options: PrintDialogOptions) -> LocalBoxFuture<io::Result<Option<PrintSettings>>> {
            Box::pin(std::future::ready(Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "the Android print UI opens with print_async",
            ))))
        }

        fn show_page_setup_async(&self, _options: PageSetupOptions) -> LocalBoxFuture<io::Result<Option<PrintTicket>>> {
            Box::pin(std::future::ready(Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Android has no page setup dialog; the print UI sets the page up",
            ))))
        }

        fn print_async(&self, job: PrintJob) -> LocalBoxFuture<PrintJobResult> {
            if job.is_cancellation_requested() {
                return Box::pin(std::future::ready(job.complete(PrintJobResult::Canceled)));
            }
            let ticket = job.settings().ticket;
            let name = if job.name().trim().is_empty() { "Document".to_string() } else { job.name().trim().to_string() };
            let (sender, receiver) = oneshot::channel::<PrintJobResult>();
            let session = Rc::new(PrintSession {
                job: job.clone(),
                name: name.clone(),
                base_ticket: ticket.clone(),
                ticket: RefCell::new(None),
                pages_written: Cell::new(0),
                adapter: RefCell::new(None),
                sender: RefCell::new(Some(sender)),
            });
            let callback = JavaCallback::new({
                let session = session.clone();
                move |args| {
                    session.handle(args);
                    true
                }
            });
            let (width, height, landscape, color, duplex) = AndroidPrintAttributes::initial(&ticket);
            let adapter = call_static_object(
                &JavaClass::find(FERRO_PRINT_ADAPTER),
                "print",
                "(Landroid/app/Activity;Ljava/lang/String;JIIZII)Lorg/ferroui/android/FerroPrintAdapter;",
                &[
                    JavaValue::Object(Some(&self.activity)),
                    JavaValue::String(&name),
                    JavaValue::Long(callback.handle()),
                    JavaValue::Int(width),
                    JavaValue::Int(height),
                    JavaValue::Boolean(landscape),
                    JavaValue::Int(color),
                    JavaValue::Int(duplex),
                ],
            );
            let Some(adapter) = adapter else {
                return Box::pin(std::future::ready(job.complete(PrintJobResult::Failed(PrintError::NotSupported(
                    "the system has no print service for this activity".to_string(),
                )))));
            };
            *session.adapter.borrow_mut() = Some(adapter.to_global());
            Box::pin(async move {
                let callback = callback;
                let result = receiver.await.unwrap_or(PrintJobResult::Abandoned);
                drop(callback);
                job.complete(result)
            })
        }
    }

    struct PrintSession {
        job: PrintJob,
        name: String,
        base_ticket: PrintTicket,
        ticket: RefCell<Option<PrintTicket>>,
        pages_written: Cell<usize>,
        adapter: RefCell<Option<JavaObject>>,
        sender: RefCell<Option<oneshot::Sender<PrintJobResult>>>,
    }

    impl PrintSession {
        fn adapter(&self) -> Option<JavaObject> {
            self.adapter.borrow().clone()
        }

        fn handle(&self, args: JavaCallbackArgs) {
            match args.kind {
                KIND_LAYOUT => self.layout(args.first_text.as_deref().unwrap_or("")),
                KIND_WRITE => self.write(args.first_text.as_deref().unwrap_or(""), args.value),
                KIND_FINISH => self.finish(args.value),
                _ => {}
            }
        }

        fn layout(&self, attributes: &str) {
            let Some(adapter) = self.adapter() else { return };
            if self.job.is_cancellation_requested() {
                call_void(&adapter, "layoutCancelled", "()V", &[]);
                call_void(&adapter, "cancelJob", "()V", &[]);
                return;
            }
            let Some(attributes) = AndroidPrintAttributes::parse(attributes) else {
                call_void(
                    &adapter,
                    "layoutFailed",
                    "(Ljava/lang/String;)V",
                    &[JavaValue::String("unreadable print attributes")],
                );
                return;
            };
            let ticket = ticket_for_attributes(&self.base_ticket, &attributes);
            let changed = self.ticket.borrow().as_ref() != Some(&ticket);
            let count = self.job.document().paginate(&ticket);
            *self.ticket.borrow_mut() = Some(ticket);
            call_void(
                &adapter,
                "layoutFinished",
                "(IZ)V",
                &[JavaValue::Int(layout_page_count(count)), JavaValue::Boolean(changed)],
            );
        }

        fn write(&self, requested: &str, fd: i32) {
            // SAFETY: the adapter passes a descriptor it duplicated and detached for this call.
            let file = unsafe { File::from_raw_fd(fd) };
            let Some(adapter) = self.adapter() else { return };
            if self.job.is_cancellation_requested() {
                call_void(&adapter, "writeCancelled", "()V", &[]);
                call_void(&adapter, "cancelJob", "()V", &[]);
                return;
            }
            let mut ticket = self.ticket.borrow().clone().unwrap_or_else(|| self.base_ticket.clone());
            ticket.page_ranges = parse_requested_pages(requested);
            match self.write_pdf(&ticket, file) {
                Ok(pages) => {
                    self.pages_written.set(pages.len());
                    call_void(
                        &adapter,
                        "writeFinished",
                        "(Ljava/lang/String;)V",
                        &[JavaValue::String(&format_written_pages(&pages))],
                    );
                }
                Err(PrintJobResult::Canceled) => {
                    call_void(&adapter, "writeCancelled", "()V", &[]);
                    call_void(&adapter, "cancelJob", "()V", &[]);
                }
                Err(PrintJobResult::Failed(error)) => {
                    call_void(&adapter, "writeFailed", "(Ljava/lang/String;)V", &[JavaValue::String(&error.to_string())]);
                }
                Err(other) => {
                    call_void(
                        &adapter,
                        "writeFailed",
                        "(Ljava/lang/String;)V",
                        &[JavaValue::String(&format!("the document was not written: {other:?}"))],
                    );
                }
            }
        }

        fn write_pdf(&self, ticket: &PrintTicket, mut file: File) -> Result<Vec<usize>, PrintJobResult> {
            let mut writer = PdfDocumentWriter::new(PdfOptions {
                title: Some(self.name.clone()),
                output_color: ticket.output_color,
                ..PdfOptions::default()
            });
            let mut written = Vec::new();
            self.job.spool_pages(ticket, |number, page| {
                writer.add_page(&record_page(page, ticket));
                written.push(number);
                Ok(())
            })?;
            let bytes = writer.finish();
            file.write_all(&bytes)
                .and_then(|()| file.flush())
                .map_err(|error| PrintJobResult::Failed(PrintError::from(error)))?;
            Ok(written)
        }

        fn finish(&self, state: i32) {
            let result = finish_result(state, self.pages_written.get(), self.job.is_cancellation_requested());
            let sender = self.sender.borrow_mut().take();
            if let Some(sender) = sender {
                let _ = sender.send(result);
            }
            self.adapter.borrow_mut().take();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_printing::PageMediaSizeName;

    fn letter_portrait() -> AndroidPrintAttributes {
        AndroidPrintAttributes {
            width_mils: 8500,
            height_mils: 11000,
            portrait: true,
            min_margins_mils: [250, 250, 250, 250],
            horizontal_dpi: 300,
            vertical_dpi: 300,
            color_mode: COLOR_MODE_COLOR,
            duplex_mode: DUPLEX_MODE_NONE,
        }
    }

    #[test]
    fn attributes_are_read_from_their_description() {
        let attributes = AndroidPrintAttributes::parse("8500 11000 1 250 250 250 250 300 300 2 1").unwrap();
        assert_eq!(attributes, letter_portrait());
        assert_eq!(AndroidPrintAttributes::parse("8500 11000 1"), None);
        assert_eq!(AndroidPrintAttributes::parse("a b c d e f g h i j k"), None);
    }

    #[test]
    fn the_ticket_follows_the_media_and_keeps_its_margins_above_the_printer_border() {
        let base = PrintTicket::new().with_page_margins(Thickness::uniform(10.0));
        let ticket = ticket_for_attributes(&base, &letter_portrait());
        assert_eq!(ticket.page_media_size.name, Some(PageMediaSizeName::NorthAmericaLetter));
        assert_eq!(ticket.page_orientation, PageOrientation::Portrait);
        assert_eq!(ticket.page_margins, Thickness::uniform(24.0));
        assert_eq!(ticket.page_resolution, PageResolution::new(300, 300));
        assert_eq!(ticket.copy_count, 1);
    }

    #[test]
    fn a_landscape_media_turns_the_ticket() {
        let mut attributes = letter_portrait();
        attributes.width_mils = 11000;
        attributes.height_mils = 8500;
        attributes.portrait = false;
        attributes.min_margins_mils = [0, 0, 0, 500];
        let ticket = ticket_for_attributes(&PrintTicket::new().with_page_margins(Thickness::uniform(0.0)), &attributes);
        assert_eq!(ticket.page_orientation, PageOrientation::Landscape);
        assert_eq!(ticket.page_size().width, mils_to_dips(11000));
        assert_eq!(ticket.page_margins, Thickness::new(0.0, 0.0, 48.0, 0.0));

        let reversed = PrintTicket::new().with_page_orientation(PageOrientation::ReverseLandscape);
        assert_eq!(ticket_for_attributes(&reversed, &attributes).page_orientation, PageOrientation::ReverseLandscape);
    }

    #[test]
    fn color_and_duplex_follow_the_attributes() {
        let mut attributes = letter_portrait();
        attributes.color_mode = COLOR_MODE_MONOCHROME;
        attributes.duplex_mode = DUPLEX_MODE_SHORT_EDGE;
        let ticket = ticket_for_attributes(&PrintTicket::new(), &attributes);
        assert_eq!(ticket.output_color, OutputColor::Grayscale);
        assert_eq!(ticket.duplexing, Duplexing::TwoSidedShortEdge);

        let mut monochrome = PrintTicket::new();
        monochrome.output_color = OutputColor::Monochrome;
        assert_eq!(ticket_for_attributes(&monochrome, &attributes).output_color, OutputColor::Monochrome);

        attributes.color_mode = 0;
        attributes.duplex_mode = 0;
        let mut duplex = PrintTicket::new();
        duplex.duplexing = Duplexing::TwoSidedLongEdge;
        assert_eq!(ticket_for_attributes(&duplex, &attributes).duplexing, Duplexing::TwoSidedLongEdge);
    }

    #[test]
    fn the_initial_attributes_come_from_the_ticket() {
        let mut ticket = PrintTicket::new()
            .with_page_media_size(PageMediaSizeName::NorthAmericaLetter)
            .with_page_orientation(PageOrientation::Landscape);
        ticket.duplexing = Duplexing::TwoSidedLongEdge;
        ticket.output_color = OutputColor::Grayscale;
        assert_eq!(
            AndroidPrintAttributes::initial(&ticket),
            (8500, 11000, true, COLOR_MODE_MONOCHROME, DUPLEX_MODE_LONG_EDGE)
        );
    }

    #[test]
    fn page_ranges_go_both_ways() {
        assert_eq!(parse_requested_pages("0-2147483647"), Vec::new());
        assert_eq!(parse_requested_pages("0-2,4-4"), vec![PageRange::new(1, 3), PageRange::single(5)]);
        assert_eq!(parse_requested_pages("3-2147483647"), vec![PageRange::from_page(4)]);
        assert_eq!(parse_requested_pages("x"), Vec::new());
        assert_eq!(parse_requested_pages("2-1"), Vec::new());
        assert_eq!(format_written_pages(&[1, 2, 3, 5, 7, 8]), "0-2,4-4,6-7");
        assert_eq!(format_written_pages(&[]), "");
    }

    #[test]
    fn page_counts_and_job_states() {
        assert_eq!(layout_page_count(PageCount::Final(12)), 12);
        assert_eq!(layout_page_count(PageCount::Intermediate(3)), PAGE_COUNT_UNKNOWN);
        assert_eq!(finish_result(STATE_QUEUED, 4, false), PrintJobResult::Submitted { page_count: 4 });
        assert_eq!(finish_result(STATE_COMPLETED, 2, true), PrintJobResult::Submitted { page_count: 2 });
        assert!(matches!(finish_result(STATE_FAILED, 0, false), PrintJobResult::Failed(PrintError::Printer(_))));
        assert_eq!(finish_result(7, 3, false), PrintJobResult::Abandoned);
        assert_eq!(finish_result(1, 0, true), PrintJobResult::Canceled);
    }
}
