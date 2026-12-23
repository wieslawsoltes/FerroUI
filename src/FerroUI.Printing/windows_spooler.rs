//! The Windows spooler of the managed print provider: the printers of the print spooler
//! (`EnumPrintersW`), their capabilities (`DeviceCapabilitiesW` and the information context of
//! the device), and jobs.
//!
//! A job goes to the printer as an XPS document (the `XPS_PASS` data type of the XPS print path,
//! with the ticket in the Print Schema), which every XPS and version 4 driver takes, Microsoft
//! Print to PDF and the XPS Document Writer among them; a printer whose driver does not take it
//! gets the pages through a printer device context, drawn on the GPU in bands at the printer's
//! resolution, with the ticket as a `DEVMODE`.

use crate::page_rasterizer::{PageBand, PageRasterizer};
use crate::page_recording::record_page;
use crate::print_capabilities::PrintCapabilities;
use crate::print_job::{PrintError, PrintJob, PrintJobResult};
use crate::print_ticket::{PageResolution, PrintTicket};
use crate::printer_info::PrinterInfo;
use crate::spooler::IPrintSpooler;
use crate::windows_mapping::{capabilities_of, devmode_settings, minimum_margins, printer_status, DeviceReport};
use crate::xps::{XpsDocumentWriter, XpsOptions};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Graphics::Gdi::{
    CreateDCW, CreateICW, DeleteDC, GetDeviceCaps, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, DEVMODEW, HDC,
};
use windows_sys::Win32::Graphics::Printing::{
    AbortPrinter, ClosePrinter, DocumentPropertiesW, EndDocPrinter, EnumPrintersW, GetDefaultPrinterW, OpenPrinterW,
    StartDocPrinterW, WritePrinter, DOC_INFO_1W, PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL, PRINTER_HANDLE,
    PRINTER_INFO_2W,
};
use windows_sys::Win32::Storage::Xps::{
    AbortDoc, DeviceCapabilitiesW, EndDoc, EndPage, StartDocW, StartPage, DC_COLLATE, DC_COLORDEVICE, DC_COPIES,
    DC_DUPLEX, DC_ENUMRESOLUTIONS, DC_ORIENTATION, DC_PAPERS, DC_PAPERSIZE, DOCINFOW,
};

/// `GetDeviceCaps` indexes.
const HORZRES: i32 = 8;
const VERTRES: i32 = 10;
const LOGPIXELSX: i32 = 88;
const LOGPIXELSY: i32 = 90;
const PHYSICALWIDTH: i32 = 110;
const PHYSICALHEIGHT: i32 = 111;
const PHYSICALOFFSETX: i32 = 112;
const PHYSICALOFFSETY: i32 = 113;
/// `DocumentProperties` modes.
const DM_IN_BUFFER: u32 = 8;
const DM_OUT_BUFFER: u32 = 2;

/// A NUL-terminated UTF-16 string.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The string at `pointer`, up to its NUL.
///
/// # Safety
///
/// `pointer` is null or a NUL-terminated UTF-16 string.
unsafe fn from_wide(pointer: *const u16) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    let mut length = 0;
    // SAFETY: the string is NUL-terminated.
    while unsafe { *pointer.add(length) } != 0 {
        length += 1;
    }
    // SAFETY: `length` units were read above.
    let units = unsafe { std::slice::from_raw_parts(pointer, length) };
    Some(String::from_utf16_lossy(units)).filter(|text| !text.is_empty())
}

/// An open printer, closed when dropped.
struct Printer(PRINTER_HANDLE);

impl Printer {
    fn open(name: &str) -> io::Result<Self> {
        let name = wide(name);
        let mut handle = PRINTER_HANDLE { Value: null_mut() };
        // SAFETY: the name is NUL-terminated and the handle is written by the call.
        if unsafe { OpenPrinterW(name.as_ptr(), &mut handle, null()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(handle))
    }
}

impl Drop for Printer {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by `OpenPrinterW`.
        unsafe { ClosePrinter(self.0) };
    }
}

/// A device context, deleted when dropped.
struct DeviceContext(HDC);

impl Drop for DeviceContext {
    fn drop(&mut self) {
        // SAFETY: the context was created by `CreateDCW` or `CreateICW`.
        unsafe { DeleteDC(self.0) };
    }
}

/// The spooler: see the module.
pub(crate) struct WindowsSpooler {
    /// The port of each printer, as `EnumPrintersW` gave it, for `DeviceCapabilitiesW`.
    ports: RefCell<HashMap<String, Vec<u16>>>,
}

impl WindowsSpooler {
    pub(crate) fn new() -> Self {
        Self { ports: RefCell::new(HashMap::new()) }
    }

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
        // SAFETY: the buffer is NUL-terminated.
        unsafe { from_wide(buffer.as_ptr()) }
    }

    fn port(&self, printer: &str) -> Vec<u16> {
        self.ports.borrow().get(printer).cloned().unwrap_or_else(|| vec![0])
    }

    /// The port argument of `DeviceCapabilitiesW`: null when the port is not known.
    fn port_pointer(port: &[u16]) -> *const u16 {
        if port.len() <= 1 {
            null()
        } else {
            port.as_ptr()
        }
    }

    /// `DeviceCapabilitiesW` for an array of `T`: the number of entries first, then the entries.
    fn device_array<T: Copy + Default>(name: &[u16], port: &[u16], capability: u16, per_entry: usize) -> Vec<T> {
        let port = Self::port_pointer(port);
        // SAFETY: a null output asks for the count.
        let count = unsafe { DeviceCapabilitiesW(name.as_ptr(), port, capability, null_mut(), null()) };
        if count <= 0 {
            return Vec::new();
        }
        let mut values = vec![T::default(); count as usize * per_entry];
        // SAFETY: the buffer holds `count` entries of the capability.
        unsafe { DeviceCapabilitiesW(name.as_ptr(), port, capability, values.as_mut_ptr().cast(), null()) };
        values
    }

    fn device_value(name: &[u16], port: &[u16], capability: u16) -> i32 {
        // SAFETY: the capability is a single value.
        unsafe { DeviceCapabilitiesW(name.as_ptr(), Self::port_pointer(port), capability, null_mut(), null()) }
    }

    /// The `DEVMODE` of a printer with the fields of `ticket`, merged by the driver.
    fn devmode(printer: &Printer, name: &[u16], ticket: &PrintTicket) -> io::Result<Vec<u64>> {
        // SAFETY: null buffers ask for the size of the DEVMODE.
        let size = unsafe { DocumentPropertiesW(null_mut(), printer.0, name.as_ptr(), null_mut(), null(), 0) };
        if size <= 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let devmode = buffer.as_mut_ptr().cast::<DEVMODEW>();
        // SAFETY: the buffer holds the size the driver asked for.
        if unsafe { DocumentPropertiesW(null_mut(), printer.0, name.as_ptr(), devmode, null(), DM_OUT_BUFFER) } < 0 {
            return Err(io::Error::last_os_error());
        }
        let settings = devmode_settings(ticket);
        // SAFETY: the buffer holds a DEVMODEW the driver filled; the printer fields are its union.
        unsafe {
            let mode = &mut *devmode;
            mode.dmFields |= settings.fields;
            mode.Anonymous1.Anonymous1.dmOrientation = settings.orientation;
            mode.Anonymous1.Anonymous1.dmPaperSize = settings.paper_size;
            mode.Anonymous1.Anonymous1.dmPaperLength = settings.paper_length;
            mode.Anonymous1.Anonymous1.dmPaperWidth = settings.paper_width;
            mode.Anonymous1.Anonymous1.dmCopies = settings.copies;
            mode.Anonymous1.Anonymous1.dmPrintQuality = settings.print_quality;
            mode.dmCollate = settings.collate;
            mode.dmDuplex = settings.duplex;
            mode.dmColor = settings.color;
            mode.dmYResolution = settings.y_resolution;
        }
        // SAFETY: the DEVMODE is both the input and the output, as the documentation allows.
        if unsafe { DocumentPropertiesW(null_mut(), printer.0, name.as_ptr(), devmode, devmode, DM_IN_BUFFER | DM_OUT_BUFFER) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(buffer)
    }

    /// Prints the job as an XPS document; `Ok(None)` when the driver does not take XPS.
    fn print_xps(&self, job: &PrintJob, printer: &PrinterInfo, ticket: &PrintTicket) -> io::Result<Option<PrintJobResult>> {
        let handle = Printer::open(&printer.id)?;
        let mut document_name = wide(job.name());
        let mut data_type = wide("XPS_PASS");
        let info = DOC_INFO_1W { pDocName: document_name.as_mut_ptr(), pOutputFile: null_mut(), pDatatype: data_type.as_mut_ptr() };
        // SAFETY: the strings outlive the call.
        if unsafe { StartDocPrinterW(handle.0, 1, &info) } == 0 {
            return Ok(None);
        }
        let mut writer = XpsDocumentWriter::new(XpsOptions { ticket: Some(ticket.clone()) });
        let spooled = job.spool_pages(ticket, |_, page| {
            writer.add_page(&record_page(page, ticket));
            Ok(())
        });
        let page_count = match spooled {
            Ok(count) => count,
            Err(result) => {
                // SAFETY: the document was started on this handle.
                unsafe { AbortPrinter(handle.0) };
                return Ok(Some(result));
            }
        };
        let package = writer.finish();
        let mut offset = 0;
        while offset < package.len() {
            let chunk = &package[offset..package.len().min(offset + (1 << 20))];
            let mut written = 0u32;
            // SAFETY: the chunk is valid for its length.
            if unsafe { WritePrinter(handle.0, chunk.as_ptr().cast(), chunk.len() as u32, &mut written) } == 0 || written == 0 {
                let error = io::Error::last_os_error();
                // SAFETY: the document was started on this handle.
                unsafe { AbortPrinter(handle.0) };
                return Ok(Some(PrintJobResult::Failed(error.into())));
            }
            offset += written as usize;
        }
        // SAFETY: the document was started on this handle.
        if unsafe { EndDocPrinter(handle.0) } == 0 {
            return Ok(Some(PrintJobResult::Failed(io::Error::last_os_error().into())));
        }
        Ok(Some(PrintJobResult::Submitted { page_count }))
    }

    /// Prints the job through a printer device context, the pages drawn on the GPU.
    fn print_gdi(&self, job: &PrintJob, printer: &PrinterInfo, ticket: &PrintTicket, rasterizer: &PageRasterizer) -> io::Result<PrintJobResult> {
        let handle = Printer::open(&printer.id)?;
        let name = wide(&printer.id);
        let devmode = Self::devmode(&handle, &name, ticket)?;
        let driver = wide("WINSPOOL");
        // SAFETY: the strings and the DEVMODE outlive the call.
        let hdc = unsafe { CreateDCW(driver.as_ptr(), name.as_ptr(), null(), devmode.as_ptr().cast()) };
        if hdc.is_null() {
            return Err(io::Error::last_os_error());
        }
        let context = DeviceContext(hdc);
        // SAFETY: the context is a printer context.
        let caps = |index: i32| unsafe { GetDeviceCaps(context.0, index) };
        let dpi = (caps(LOGPIXELSX).max(1), caps(LOGPIXELSY).max(1));
        let offset = (caps(PHYSICALOFFSETX), caps(PHYSICALOFFSETY));
        let document_name = wide(job.name());
        let info = DOCINFOW {
            cbSize: std::mem::size_of::<DOCINFOW>() as i32,
            lpszDocName: document_name.as_ptr(),
            lpszOutput: null(),
            lpszDatatype: null(),
            fwType: 0,
        };
        // SAFETY: the name outlives the call.
        if unsafe { StartDocW(context.0, &info) } <= 0 {
            return Err(io::Error::last_os_error());
        }
        let mut device_ticket = ticket.clone();
        device_ticket.page_resolution = PageResolution::new(dpi.0 as u32, dpi.1 as u32);
        let spooled = job.spool_pages(ticket, |_, page| {
            // SAFETY: a document was started on the context.
            if unsafe { StartPage(context.0) } <= 0 {
                return Err(io::Error::last_os_error().into());
            }
            rasterizer.render_page(page, &device_ticket, &mut |band: &PageBand<'_>| {
                let pixels = band.to_bgra();
                let mut info = BITMAPINFO::default();
                info.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: band.rect.width as i32,
                    // Negative: the rows go from the top.
                    biHeight: -(band.rect.height as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: 0,
                    ..BITMAPINFOHEADER::default()
                };
                // SAFETY: the pixels hold the band's rows of 32-bit BGRA pixels.
                let lines = unsafe {
                    StretchDIBits(
                        context.0,
                        band.rect.x as i32 - offset.0,
                        band.rect.y as i32 - offset.1,
                        band.rect.width as i32,
                        band.rect.height as i32,
                        0,
                        0,
                        band.rect.width as i32,
                        band.rect.height as i32,
                        pixels.as_ptr().cast(),
                        &info,
                        0,
                        0x00CC_0020,
                    )
                };
                if lines == 0 {
                    return Err(io::Error::last_os_error().into());
                }
                Ok(())
            })?;
            // SAFETY: a page was started on the context.
            if unsafe { EndPage(context.0) } <= 0 {
                return Err(io::Error::last_os_error().into());
            }
            Ok(())
        });
        match spooled {
            Ok(page_count) => {
                // SAFETY: a document was started on the context.
                if unsafe { EndDoc(context.0) } <= 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(PrintJobResult::Submitted { page_count })
            }
            Err(result) => {
                // SAFETY: a document was started on the context.
                unsafe { AbortDoc(context.0) };
                Ok(result)
            }
        }
    }
}

impl IPrintSpooler for WindowsSpooler {
    fn printers(&self) -> io::Result<Vec<PrinterInfo>> {
        let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
        let (mut needed, mut returned) = (0u32, 0u32);
        // SAFETY: a null buffer asks for the size.
        unsafe { EnumPrintersW(flags, null(), 2, null_mut(), 0, &mut needed, &mut returned) };
        if needed == 0 {
            return Ok(Vec::new());
        }
        let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
        // SAFETY: the buffer holds `needed` bytes, aligned for the structures.
        if unsafe { EnumPrintersW(flags, null(), 2, buffer.as_mut_ptr().cast(), needed, &mut needed, &mut returned) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let default = Self::default_printer();
        // SAFETY: the call wrote `returned` structures at the start of the buffer.
        let infos = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<PRINTER_INFO_2W>(), returned as usize) };
        let mut printers = Vec::with_capacity(infos.len());
        let mut ports = self.ports.borrow_mut();
        for info in infos {
            // SAFETY: the strings of the structures are in the buffer.
            let (name, port, comment, location, driver) = unsafe {
                (
                    from_wide(info.pPrinterName),
                    from_wide(info.pPortName),
                    from_wide(info.pComment),
                    from_wide(info.pLocation),
                    from_wide(info.pDriverName),
                )
            };
            let Some(name) = name else { continue };
            ports.insert(name.clone(), wide(port.as_deref().unwrap_or("")));
            let mut printer = PrinterInfo::new(name.clone(), name.clone());
            printer.comment = comment;
            printer.location = location;
            printer.model = driver.clone();
            printer.status = printer_status(info.Status);
            printer.is_default = default.as_deref() == Some(name.as_str());
            printer.is_virtual = port.as_deref().is_some_and(|port| port.eq_ignore_ascii_case("PORTPROMPT:") || port.eq_ignore_ascii_case("FILE:"));
            printers.push(printer);
        }
        Ok(printers)
    }

    fn capabilities(&self, printer: &PrinterInfo) -> io::Result<PrintCapabilities> {
        let name = wide(&printer.id);
        let port = self.port(&printer.id);
        let ids: Vec<u16> = Self::device_array(&name, &port, DC_PAPERS, 1);
        let sizes: Vec<i32> = Self::device_array(&name, &port, DC_PAPERSIZE, 2);
        let resolutions: Vec<i32> = Self::device_array(&name, &port, DC_ENUMRESOLUTIONS, 2);
        let mut report = DeviceReport {
            papers: ids
                .iter()
                .enumerate()
                .map(|(i, id)| (*id as i16, (sizes.get(i * 2).copied().unwrap_or(0), sizes.get(i * 2 + 1).copied().unwrap_or(0))))
                .collect(),
            landscape: Self::device_value(&name, &port, DC_ORIENTATION) > 0,
            duplex: Self::device_value(&name, &port, DC_DUPLEX) == 1,
            color: Self::device_value(&name, &port, DC_COLORDEVICE) == 1,
            max_copies: Self::device_value(&name, &port, DC_COPIES).max(1) as u32,
            collate: Self::device_value(&name, &port, DC_COLLATE) == 1,
            resolutions: resolutions.chunks_exact(2).map(|pair| (pair[0], pair[1])).collect(),
            ..DeviceReport::default()
        };
        let driver = wide("WINSPOOL");
        // SAFETY: the strings outlive the call; an information context draws nothing.
        let ic = unsafe { CreateICW(driver.as_ptr(), name.as_ptr(), null(), null()) };
        if !ic.is_null() {
            let context = DeviceContext(ic);
            // SAFETY: the context is valid until dropped.
            let caps = |index: i32| unsafe { GetDeviceCaps(context.0, index) };
            report.minimum_margins = minimum_margins(
                (caps(PHYSICALOFFSETX), caps(PHYSICALOFFSETY)),
                (caps(PHYSICALWIDTH), caps(PHYSICALHEIGHT)),
                (caps(HORZRES), caps(VERTRES)),
                (caps(LOGPIXELSX), caps(LOGPIXELSY)),
            );
        }
        if report.papers.is_empty() {
            return Err(io::Error::new(io::ErrorKind::NotFound, format!("the printer '{}' reports no paper", printer.display_name)));
        }
        Ok(capabilities_of(&report))
    }

    fn print(&self, job: &PrintJob, printer: &PrinterInfo, ticket: &PrintTicket, rasterizer: &PageRasterizer) -> PrintJobResult {
        match self.print_xps(job, printer, ticket) {
            Ok(Some(result)) => result,
            Ok(None) => match self.print_gdi(job, printer, ticket, rasterizer) {
                Ok(result) => result,
                Err(error) => PrintJobResult::Failed(PrintError::Printer(error.to_string())),
            },
            Err(error) => PrintJobResult::Failed(PrintError::Printer(error.to_string())),
        }
    }
}
