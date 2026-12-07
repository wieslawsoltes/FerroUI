//! The print provider of a Windows top level (#1887): the system's own print dialogs.
//!
//! - `print_async` of a job that names no printer shows the system print UI of Windows 10 and
//!   later for the window (`win32_print_ui.rs`: `IPrintManagerInterop`, with preview pages drawn
//!   on the GPU and the pages written as XPS to the package target the system gives). Where the
//!   system print UI cannot be shown, the classic print dialog asks for the printer and the job
//!   goes to the spooler.
//! - `show_print_dialog_async` is the classic print dialog (`PrintDlgEx`): it returns the printer
//!   and the settings without printing, which the system print UI cannot.
//! - `show_page_setup_async` is the classic page setup dialog (`PageSetupDlg`).
//! - Printers, capabilities and jobs with a printer are those of the managed provider over the
//!   Windows spooler (#1895): XPS documents through the XPS print path, with print to PDF.
//!
//! The classic dialogs are modal to the window and run on a thread of their own (with a
//! single-threaded apartment), as the file dialogs do; their result is read there into plain
//! values and turned into settings on the UI thread.

use crate::i_print_provider::IPrintProvider;
use crate::managed_print_provider::ManagedPrintProvider;
use crate::print_capabilities::PrintCapabilities;
use crate::print_job::{PrintError, PrintJob, PrintJobResult};
use crate::print_settings::{PageSetupOptions, PrintDialogOptions, PrintSettings};
use crate::print_ticket::PrintTicket;
use crate::printer_info::PrinterInfo;
use crate::win32_print_mapping::print_dialog_flags::*;
use crate::win32_print_mapping::{
    dialog_page_ranges, dips_to_thousandths, ticket_from_page_setup, ticket_from_print_dialog, PrintDialogResult,
    MAX_DIALOG_PAGE_RANGES, DIALOG_MAX_PAGE,
};
use crate::windows_mapping::{devmode_settings, DevModeSettings};
use ferroui_base::input::LocalBoxFuture;
use ferroui_base::{Ref, WeakRef};
use ferroui_controls::TopLevel;
use std::io;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use windows_sys::Win32::Foundation::{GlobalFree, HGLOBAL, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::DEVMODEW;
use windows_sys::Win32::Graphics::Printing::{ClosePrinter, DocumentPropertiesW, GetDefaultPrinterW, OpenPrinterW, PRINTER_HANDLE};
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::UI::Controls::Dialogs::{
    PageSetupDlgW, PrintDlgExW, DEVNAMES, PAGESETUPDLGW, PRINTDLGEXW, PRINTPAGERANGE, PSD_INTHOUSANDTHSOFINCHES,
    PSD_MARGINS,
};

/// `DocumentProperties` modes.
const DM_IN_BUFFER: u32 = 8;
const DM_OUT_BUFFER: u32 = 2;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The string of `units` up to its first NUL.
fn from_wide(units: &[u16]) -> String {
    let end = units.iter().position(|&unit| unit == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

/// The window handle of a top level, 0 without one.
pub(crate) fn hwnd_of(top_level: &TopLevel) -> isize {
    top_level.try_get_platform_handle().map_or(0, |handle| handle.handle())
}

/// A global memory block the dialogs exchange, freed when dropped.
struct Global(HGLOBAL);

impl Global {
    fn null() -> Self {
        Self(null_mut())
    }

    /// A block with `bytes` copied in.
    fn with_bytes(bytes: &[u8]) -> Option<Self> {
        // SAFETY: a plain allocation of the size asked for.
        let handle = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) };
        if handle.is_null() {
            return None;
        }
        let block = Self(handle);
        // SAFETY: the block holds `bytes.len()` bytes while it is locked.
        unsafe {
            let target = GlobalLock(block.0).cast::<u8>();
            if target.is_null() {
                return None;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), target, bytes.len());
            GlobalUnlock(block.0);
        }
        Some(block)
    }

    /// Runs `read` with the locked block; `None` for a null block.
    fn read<T>(&self, read: impl FnOnce(*const u8) -> T) -> Option<T> {
        if self.0.is_null() {
            return None;
        }
        // SAFETY: a movable block of the dialogs, locked while it is read.
        unsafe {
            let data = GlobalLock(self.0).cast::<u8>().cast_const();
            if data.is_null() {
                return None;
            }
            let value = read(data);
            GlobalUnlock(self.0);
            Some(value)
        }
    }
}

impl Drop for Global {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: a block this side allocated or the dialog returned.
            unsafe { GlobalFree(self.0) };
        }
    }
}

/// COM on the thread of a dialog, ended when the thread is done.
struct Apartment(bool);

impl Apartment {
    fn enter() -> Self {
        // SAFETY: the thread of the dialog has no apartment yet.
        Self(unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) } >= 0)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balanced with the successful `CoInitializeEx`.
            unsafe { CoUninitialize() };
        }
    }
}

/// The name of the default printer of the user.
fn default_printer() -> Option<String> {
    let mut length = 0u32;
    // SAFETY: a null buffer asks for the length.
    unsafe { GetDefaultPrinterW(null_mut(), &mut length) };
    if length == 0 {
        return None;
    }
    let mut buffer = vec![0u16; length as usize];
    // SAFETY: the buffer holds `length` units.
    if unsafe { GetDefaultPrinterW(buffer.as_mut_ptr(), &mut length) } == 0 {
        return None;
    }
    Some(from_wide(&buffer)).filter(|name| !name.is_empty())
}

/// The `DEVNAMES` block that selects `printer` in a dialog.
fn devnames(printer: &str) -> Option<Global> {
    // The strings follow the header; the offsets count UTF-16 units from the start.
    let header_units = std::mem::size_of::<DEVNAMES>() / 2;
    let driver = wide("winspool");
    let device = wide(printer);
    let output = wide("");
    let driver_offset = header_units;
    let device_offset = driver_offset + driver.len();
    let output_offset = device_offset + device.len();
    let header = DEVNAMES {
        wDriverOffset: driver_offset as u16,
        wDeviceOffset: device_offset as u16,
        wOutputOffset: output_offset as u16,
        wDefault: 0,
    };
    let mut bytes = Vec::with_capacity((output_offset + output.len()) * 2);
    for unit in [header.wDriverOffset, header.wDeviceOffset, header.wOutputOffset, header.wDefault] {
        bytes.extend_from_slice(&unit.to_ne_bytes());
    }
    for unit in driver.iter().chain(&device).chain(&output) {
        bytes.extend_from_slice(&unit.to_ne_bytes());
    }
    Global::with_bytes(&bytes)
}

/// The printer a `DEVNAMES` block names.
fn printer_of_devnames(block: &Global) -> Option<String> {
    block
        .read(|data| {
            // SAFETY: the block starts with a DEVNAMES header and holds the strings it points to.
            unsafe {
                let header = &*data.cast::<DEVNAMES>();
                let start = data.cast::<u16>().add(header.wDeviceOffset as usize);
                let mut length = 0;
                while *start.add(length) != 0 {
                    length += 1;
                }
                String::from_utf16_lossy(std::slice::from_raw_parts(start, length))
            }
        })
        .filter(|name| !name.is_empty())
}

/// The printer fields of the `DEVMODE` in a block.
fn devmode_of(block: &Global) -> Option<DevModeSettings> {
    block.read(|data| {
        // SAFETY: the block holds a DEVMODEW the driver filled; the printer fields are its union.
        unsafe {
            let mode = &*data.cast::<DEVMODEW>();
            DevModeSettings {
                fields: mode.dmFields,
                orientation: mode.Anonymous1.Anonymous1.dmOrientation,
                paper_size: mode.Anonymous1.Anonymous1.dmPaperSize,
                paper_length: mode.Anonymous1.Anonymous1.dmPaperLength,
                paper_width: mode.Anonymous1.Anonymous1.dmPaperWidth,
                copies: mode.Anonymous1.Anonymous1.dmCopies,
                print_quality: mode.Anonymous1.Anonymous1.dmPrintQuality,
                collate: mode.dmCollate,
                duplex: mode.dmDuplex,
                color: mode.dmColor,
                y_resolution: mode.dmYResolution,
            }
        }
    })
}

/// The `DEVMODE` block of `printer` with the fields of `ticket`, merged by its driver.
fn devmode_block(printer: &str, ticket: &PrintTicket) -> Option<Global> {
    let name = wide(printer);
    let mut handle = PRINTER_HANDLE { Value: null_mut() };
    // SAFETY: the name is NUL-terminated; the handle is written by the call.
    if unsafe { OpenPrinterW(name.as_ptr(), &mut handle, null()) } == 0 {
        return None;
    }
    let result = (|| {
        // SAFETY: null buffers ask for the size of the DEVMODE.
        let size = unsafe { DocumentPropertiesW(null_mut(), handle, name.as_ptr(), null_mut(), null(), 0) };
        if size <= 0 {
            return None;
        }
        let block = Global::with_bytes(&vec![0u8; size as usize])?;
        // SAFETY: the block holds the size the driver asked for and stays locked during the calls.
        unsafe {
            let devmode = GlobalLock(block.0).cast::<DEVMODEW>();
            if devmode.is_null() {
                return None;
            }
            let filled = DocumentPropertiesW(null_mut(), handle, name.as_ptr(), devmode, null(), DM_OUT_BUFFER) >= 0;
            if filled {
                let settings = devmode_settings(ticket);
                let mode = &mut *devmode;
                mode.dmFields |= settings.fields;
                mode.Anonymous1.Anonymous1.dmOrientation = settings.orientation;
                mode.Anonymous1.Anonymous1.dmPaperSize = settings.paper_size;
                mode.Anonymous1.Anonymous1.dmPaperLength = settings.paper_length;
                mode.Anonymous1.Anonymous1.dmPaperWidth = settings.paper_width;
                mode.Anonymous1.Anonymous1.dmCopies = settings.copies;
                mode.dmCollate = settings.collate;
                mode.dmDuplex = settings.duplex;
                mode.dmColor = settings.color;
                DocumentPropertiesW(null_mut(), handle, name.as_ptr(), devmode, devmode, DM_IN_BUFFER | DM_OUT_BUFFER);
            }
            GlobalUnlock(block.0);
            filled.then_some(block)
        }
    })();
    // SAFETY: opened above.
    unsafe { ClosePrinter(handle) };
    result
}

/// What the print dialog starts with.
struct PrintDialogRequest {
    owner: isize,
    printer: Option<String>,
    ticket: PrintTicket,
    page_count: Option<usize>,
    has_current_page: bool,
}

/// Shows the classic print dialog on this thread; `Ok(None)` when the user canceled it.
fn run_print_dialog(request: &PrintDialogRequest) -> io::Result<Option<PrintDialogResult>> {
    let _apartment = Apartment::enter();
    let printer = request.printer.clone().or_else(default_printer);
    let mut dev_names = printer.as_deref().and_then(devnames).unwrap_or_else(Global::null);
    let mut dev_mode = printer.as_deref().and_then(|printer| devmode_block(printer, &request.ticket)).unwrap_or_else(Global::null);

    let initial = dialog_page_ranges(&request.ticket.page_ranges, request.page_count);
    let mut ranges = vec![PRINTPAGERANGE { nFromPage: 0, nToPage: 0 }; MAX_DIALOG_PAGE_RANGES];
    for (slot, (from, to)) in ranges.iter_mut().zip(&initial) {
        *slot = PRINTPAGERANGE { nFromPage: *from, nToPage: *to };
    }
    let mut flags = PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE | PD_HIDEPRINTTOFILE;
    flags |= if request.has_current_page { 0 } else { PD_NOCURRENTPAGE };
    if !initial.is_empty() {
        flags |= PD_PAGENUMS;
    }
    if request.ticket.collation == crate::print_ticket::Collation::Collated {
        flags |= PD_COLLATE;
    }
    // SAFETY: a plain structure of the dialog, filled below.
    let mut dialog: PRINTDLGEXW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = std::mem::size_of::<PRINTDLGEXW>() as u32;
    dialog.hwndOwner = request.owner as HWND;
    dialog.hDevMode = dev_mode.0;
    dialog.hDevNames = dev_names.0;
    dialog.Flags = flags;
    dialog.nPageRanges = initial.len() as u32;
    dialog.nMaxPageRanges = ranges.len() as u32;
    dialog.lpPageRanges = ranges.as_mut_ptr();
    dialog.nMinPage = 1;
    dialog.nMaxPage = request.page_count.map_or(DIALOG_MAX_PAGE, |count| count.clamp(1, DIALOG_MAX_PAGE as usize) as u32);
    dialog.nCopies = request.ticket.copy_count.max(1);
    dialog.nStartPage = START_PAGE_GENERAL;
    // SAFETY: the structure and the buffers it points to live through the call.
    let hresult = unsafe { PrintDlgExW(&mut dialog) };
    // The dialog may have replaced the blocks; they are ours to free.
    dev_mode.0 = dialog.hDevMode;
    dev_names.0 = dialog.hDevNames;
    if hresult < 0 {
        return Err(io::Error::other(format!("the print dialog failed (HRESULT 0x{:08X})", hresult as u32)));
    }
    if dialog.dwResultAction == PD_RESULT_CANCEL {
        return Ok(None);
    }
    let count = (dialog.nPageRanges as usize).min(ranges.len());
    Ok(Some(PrintDialogResult {
        printer: printer_of_devnames(&dev_names).or(printer),
        devmode: devmode_of(&dev_mode),
        flags: dialog.Flags,
        copies: dialog.nCopies,
        ranges: ranges[..count].iter().map(|range| (range.nFromPage, range.nToPage)).collect(),
        action: dialog.dwResultAction,
    }))
}

/// What the page setup dialog returned: the paper size and the margins in thousandths of an
/// inch, and the driver's fields.
struct PageSetupResult {
    paper_size: (i32, i32),
    margins: (i32, i32, i32, i32),
    devmode: Option<DevModeSettings>,
}

/// Shows the classic page setup dialog on this thread; `Ok(None)` when the user canceled it.
fn run_page_setup(owner: isize, printer: Option<String>, ticket: &PrintTicket) -> io::Result<Option<PageSetupResult>> {
    let _apartment = Apartment::enter();
    let printer = printer.or_else(default_printer);
    let mut dev_names = printer.as_deref().and_then(devnames).unwrap_or_else(Global::null);
    let mut dev_mode = printer.as_deref().and_then(|printer| devmode_block(printer, ticket)).unwrap_or_else(Global::null);
    // SAFETY: a plain structure of the dialog, filled below.
    let mut dialog: PAGESETUPDLGW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = std::mem::size_of::<PAGESETUPDLGW>() as u32;
    dialog.hwndOwner = owner as HWND;
    dialog.hDevMode = dev_mode.0;
    dialog.hDevNames = dev_names.0;
    dialog.Flags = PSD_INTHOUSANDTHSOFINCHES | PSD_MARGINS;
    let margins = ticket.page_margins;
    dialog.rtMargin = RECT {
        left: dips_to_thousandths(margins.left),
        top: dips_to_thousandths(margins.top),
        right: dips_to_thousandths(margins.right),
        bottom: dips_to_thousandths(margins.bottom),
    };
    // SAFETY: the structure lives through the call.
    let accepted = unsafe { PageSetupDlgW(&mut dialog) } != 0;
    dev_mode.0 = dialog.hDevMode;
    dev_names.0 = dialog.hDevNames;
    if !accepted {
        // Canceled, or failed: the extended error says which; a cancel is no error.
        return Ok(None);
    }
    let POINT { x, y } = dialog.ptPaperSize;
    let RECT { left, top, right, bottom } = dialog.rtMargin;
    Ok(Some(PageSetupResult {
        paper_size: (x, y),
        margins: (left, top, right, bottom),
        devmode: devmode_of(&dev_mode),
    }))
}

/// Runs `dialog` on a thread of its own; the future resolves on the thread that awaits it.
fn on_dialog_thread<T: Send + 'static>(dialog: impl FnOnce() -> io::Result<T> + Send + 'static) -> LocalBoxFuture<io::Result<T>> {
    let (sender, receiver) = ferroui_system::task::oneshot::channel();
    let spawned = std::thread::Builder::new().name("FerroUI print dialog".into()).spawn(move || {
        // Boundary (#567): the top of the thread of the dialog; its failures are values.
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(dialog))
            .unwrap_or_else(|_| Err(io::Error::other("the print dialog panicked")));
        let _ = sender.send(outcome);
    });
    Box::pin(async move {
        spawned?;
        receiver.await.unwrap_or_else(|_| Err(io::Error::other("the print dialog ended without a result")))
    })
}

/// The print provider of a Windows top level: see the module.
pub(crate) struct Win32PrintProvider {
    parent: WeakRef<TopLevel>,
    managed: ManagedPrintProvider,
}

impl Win32PrintProvider {
    pub(crate) fn new(parent: &Ref<TopLevel>) -> Self {
        Self { parent: parent.downgrade(), managed: ManagedPrintProvider::new(Some(parent)) }
    }

    fn owner(&self) -> isize {
        self.parent.upgrade().map_or(0, |parent| hwnd_of(&parent))
    }

    /// The printer of the spooler named `name`, or one made from the name.
    fn printer_named(&self, name: &str) -> PrinterInfo {
        self.managed
            .all_printers()
            .into_iter()
            .find(|printer| printer.id == name)
            .unwrap_or_else(|| PrinterInfo::new(name, name))
    }

    /// The classic print dialog as settings.
    fn print_dialog(&self, options: PrintDialogOptions) -> LocalBoxFuture<io::Result<Option<PrintSettings>>> {
        let initial = options.initial_settings.clone();
        let request = PrintDialogRequest {
            owner: self.owner(),
            printer: initial.printer.as_ref().filter(|printer| !printer.is_save_as_pdf()).map(|printer| printer.id.clone()),
            ticket: initial.ticket.clone(),
            page_count: options.page_count,
            has_current_page: options.current_page.is_some(),
        };
        let current_page = options.current_page;
        let pending = on_dialog_thread(move || run_print_dialog(&request));
        let provider = Self { parent: self.parent.clone(), managed: self.managed.clone() };
        Box::pin(async move {
            let Some(result) = pending.await? else {
                return Ok(None);
            };
            let ticket = ticket_from_print_dialog(&initial.ticket, &result, current_page);
            let printer = result.printer.as_deref().map(|name| provider.printer_named(name));
            let mut settings = PrintSettings::new(printer, ticket);
            settings.output_file = initial.output_file;
            Ok(Some(settings))
        })
    }

    /// Prints a job that names no printer: the system print UI, or the classic dialog where it
    /// cannot be shown.
    async fn print_with_dialog(self, job: PrintJob) -> PrintJobResult {
        if let Some(parent) = self.parent.upgrade() {
            match crate::win32_print_ui::show_print_ui(&parent, job.clone()) {
                Ok(pending) => return pending.await,
                // Before Windows 10, or a window the system print UI does not take: the classic
                // dialog.
                Err(_) => {}
            }
        }
        let settings = job.settings();
        let options = PrintDialogOptions::new().with_job_name(job.name()).with_initial_settings(settings);
        match self.print_dialog(options).await {
            Ok(Some(settings)) => {
                job.set_settings(settings);
                self.managed.print_async(job).await
            }
            Ok(None) => job.complete(PrintJobResult::Abandoned),
            Err(error) => job.complete(PrintJobResult::Failed(PrintError::from(error))),
        }
    }
}

impl IPrintProvider for Win32PrintProvider {
    fn can_print(&self) -> bool {
        true
    }

    fn can_show_print_dialog(&self) -> bool {
        true
    }

    fn can_show_page_setup(&self) -> bool {
        true
    }

    fn get_printers_async(&self) -> LocalBoxFuture<io::Result<Vec<PrinterInfo>>> {
        self.managed.get_printers_async()
    }

    fn get_capabilities_async(&self, printer: Option<&PrinterInfo>) -> LocalBoxFuture<io::Result<PrintCapabilities>> {
        self.managed.get_capabilities_async(printer)
    }

    fn show_print_dialog_async(&self, options: PrintDialogOptions) -> LocalBoxFuture<io::Result<Option<PrintSettings>>> {
        self.print_dialog(options)
    }

    fn show_page_setup_async(&self, options: PageSetupOptions) -> LocalBoxFuture<io::Result<Option<PrintTicket>>> {
        let owner = self.owner();
        let printer = options.printer.as_ref().filter(|printer| !printer.is_save_as_pdf()).map(|printer| printer.id.clone());
        let base = options.initial_ticket.clone();
        let dialog_ticket = base.clone();
        let pending = on_dialog_thread(move || run_page_setup(owner, printer, &dialog_ticket));
        Box::pin(async move {
            Ok(pending.await?.map(|result| {
                ticket_from_page_setup(&base, result.paper_size, result.margins, result.devmode.as_ref())
            }))
        })
    }

    fn print_async(&self, job: PrintJob) -> LocalBoxFuture<PrintJobResult> {
        if job.settings().printer.is_some() {
            // A printer was chosen (a dialog, or the application): the spooler or print to PDF.
            return self.managed.print_async(job);
        }
        let provider = Self { parent: self.parent.clone(), managed: self.managed.clone() };
        Box::pin(provider.print_with_dialog(job))
    }
}

/// The provider of a Windows top level, made on first use by `TopLevelPrintExtensions`.
pub(crate) fn create(top_level: &Ref<TopLevel>) -> Rc<dyn IPrintProvider> {
    Rc::new(Win32PrintProvider::new(top_level))
}
