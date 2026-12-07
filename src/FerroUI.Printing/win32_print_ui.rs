//! The system print UI of Windows 10 and later for a desktop window (#1887): `PrintManager`
//! through `IPrintManagerInterop`, with the preview and the output of a FerroUI document.
//!
//! `show_print_ui` registers a `PrintTaskRequested` handler on the print manager of the window
//! and shows the UI (`ShowPrintUIForWindowAsync`). The handler creates the print task with its
//! options (copies, orientation, media size, page ranges, collation, duplex, color) and a
//! document source (`DocumentSource`, which is `IPrintDocumentSource` and
//! `IPrintDocumentPageSource`):
//!
//! - **Preview.** `IPrintPreviewPageCollection::Paginate` reads the options of the UI into a
//!   ticket (`ticket_from_print_task`) and paginates the document for it; `MakePage` draws a
//!   page at the resolution of the preview pane with the page rasterizer on the GPU
//!   (`render_page_image`), and hands it to the preview target as a Direct3D 11 texture
//!   (`IPrintPreviewDxgiPackageTarget::DrawPage`). Nothing is drawn on the CPU.
//! - **Output.** `MakeDocument` writes the document as XPS with the writer of the crate
//!   (`XpsDocumentWriter`: vector paths, gradients, images and text with embedded fonts, from the
//!   recorded pages) and adds its pages to the XPS package writer of the package target the
//!   system gives (`ID_DOCUMENTPACKAGETARGET_MSXPS`). The system applies the job settings the
//!   user chose; the Direct2D backend's print control is not needed for vector output.
//!
//! The print system calls the document source on its own threads; the document and its visuals
//! belong to the UI thread, so each call does its FerroUI part there (`on_ui`) and waits for it.
//! The job completes when the print task does (`PrintTaskCompletion`).

use crate::page_rasterizer::PageRasterizer;
use crate::page_recording::record_page;
use crate::print_document_source::PageCount;
use crate::print_job::{PrintError, PrintJob, PrintJobResult};
use crate::print_settings::PrintSettings;
use crate::print_ticket::{Collation, Duplexing, OutputColor, PrintTicket};
use crate::win32_print_mapping::{preview_dpi, ticket_from_print_task, PrintTaskValues};
use crate::win32_print_provider::hwnd_of;
use crate::xps::{XpsDocumentWriter, XpsOptions};
use ferroui_base::input::LocalBoxFuture;
use ferroui_base::platform::PixelFormat;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{PixelRect, Rect, Ref, Size};
use ferroui_controls::TopLevel;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use windows::core::{implement, w, Error as ComError, IInspectable, Interface, Ref as ComRef, Result as ComResult, HSTRING, PCWSTR};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Printing::{
    IPrintDocumentSource, IPrintDocumentSource_Impl, PrintCollation, PrintColorMode, PrintDuplex, PrintManager,
    PrintOrientation, PrintTask, PrintTaskCompletedEventArgs, PrintTaskCompletion, PrintTaskOptions,
    PrintTaskRequestedEventArgs, PrintTaskSourceRequestedArgs, PrintTaskSourceRequestedHandler,
    StandardPrintTaskOptions,
};
use windows::Win32::Foundation::{E_FAIL, HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11Texture2D, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_SDK_VERSION, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{IDXGIAdapter, IDXGISurface};
use windows::Win32::Graphics::Printing::{FinalPageCount, IPrintPreviewDxgiPackageTarget, IntermediatePageCount};
use windows::Win32::Storage::Packaging::Opc::IOpcPartUri;
use windows::Win32::Storage::Xps::Printing::{IPrintDocumentPackageTarget, ID_DOCUMENTPACKAGETARGET_MSXPS};
use windows::Win32::Storage::Xps::{
    IXpsDocumentPackageTarget, IXpsOMDocumentStructureResource, IXpsOMImageResource, IXpsOMPartUriCollection,
    IXpsOMPrintTicketResource, IXpsOMSignatureBlockResourceCollection, IXpsOMStoryFragmentsResource,
};
use windows::Win32::System::WinRT::Printing::{
    IPrintDocumentPageSource, IPrintDocumentPageSource_Impl, IPrintManagerInterop, IPrintPreviewPageCollection,
    IPrintPreviewPageCollection_Impl,
};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows_future::{AsyncOperationCompletedHandler, AsyncStatus, IAsyncOperation};

/// The page number the print system passes when the application chooses the page to show.
const JOB_PAGE_APPLICATION_DEFINED: u32 = 0xFFFF_FFFF;

/// The state of a print UI on the UI thread.
struct UiSession {
    job: PrintJob,
    rasterizer: Rc<PageRasterizer>,
    manager: PrintManager,
    requested_token: i64,
    sender: Option<ferroui_system::task::oneshot::Sender<PrintJobResult>>,
}

ferroui_base::ferro_thread_local! {
    /// The print UIs of the UI thread, by session.
    static SESSIONS: RefCell<HashMap<u64, UiSession>> = RefCell::new(HashMap::new());
}

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

/// What the threads of the print system share about a session: its id (the key of the UI
/// thread's state) and the ticket the application started with.
struct Shared {
    id: u64,
    base_ticket: PrintTicket,
}

fn failure(message: impl AsRef<str>) -> ComError {
    ComError::new(E_FAIL, message)
}

/// Runs `work` on the UI thread and waits for it: at once when called there.
fn on_ui<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let dispatcher = Dispatcher::ui_thread();
    if dispatcher.check_access() {
        return Some(work());
    }
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    dispatcher.post(
        move || {
            let _ = sender.send(work());
        },
        DispatcherPriority::NORMAL,
    );
    receiver.recv().ok()
}

/// The job and the rasterizer of a session, cloned out so that no borrow is held while the
/// document runs.
fn session_parts(id: u64) -> Option<(PrintJob, Rc<PageRasterizer>)> {
    SESSIONS.with(|sessions| sessions.borrow().get(&id).map(|session| (session.job.clone(), session.rasterizer.clone())))
}

/// Ends a session on the UI thread: the job completes with `result` and the future resolves.
fn complete(id: u64, result: PrintJobResult) {
    let Some(mut session) = SESSIONS.with(|sessions| sessions.borrow_mut().remove(&id)) else {
        return;
    };
    let _ = session.manager.RemovePrintTaskRequested(session.requested_token);
    let result = session.job.complete(result);
    if let Some(sender) = session.sender.take() {
        let _ = sender.send(result);
    }
}

/// The values of the options the user chose in the UI.
fn task_values(options: &PrintTaskOptions) -> PrintTaskValues {
    let mut values = PrintTaskValues { copies: options.NumberOfCopies().ok(), ..PrintTaskValues::default() };
    values.collation = options.Collation().ok().and_then(|collation| match collation {
        PrintCollation::Collated => Some(Collation::Collated),
        PrintCollation::Uncollated => Some(Collation::Uncollated),
        _ => None,
    });
    values.duplexing = options.Duplex().ok().and_then(|duplex| match duplex {
        PrintDuplex::OneSided => Some(Duplexing::OneSided),
        PrintDuplex::TwoSidedLongEdge => Some(Duplexing::TwoSidedLongEdge),
        PrintDuplex::TwoSidedShortEdge => Some(Duplexing::TwoSidedShortEdge),
        _ => None,
    });
    values.output_color = options.ColorMode().ok().and_then(|mode| match mode {
        PrintColorMode::Color => Some(OutputColor::Color),
        PrintColorMode::Grayscale => Some(OutputColor::Grayscale),
        PrintColorMode::Monochrome => Some(OutputColor::Monochrome),
        _ => None,
    });
    // Custom page ranges: Windows 10 1809 and later.
    if let Ok(ranges) = options.CustomPageRanges() {
        let count = ranges.Size().unwrap_or(0);
        for index in 0..count {
            if let Ok(range) = ranges.GetAt(index) {
                if let (Ok(first), Ok(last)) = (range.FirstPageNumber(), range.LastPageNumber()) {
                    values.ranges.push((first, last));
                }
            }
        }
    }
    values
}

/// The ticket of the options of the UI for the page `page` (its size, imageable area and
/// resolution).
fn ticket_of(base: &PrintTicket, options: &PrintTaskOptions, page: u32) -> PrintTicket {
    let values = task_values(options);
    match options.GetPageDescription(page.max(1)) {
        Ok(description) => ticket_from_print_task(
            base,
            Size::new(f64::from(description.PageSize.Width), f64::from(description.PageSize.Height)),
            Rect::new(
                f64::from(description.ImageableRect.X),
                f64::from(description.ImageableRect.Y),
                f64::from(description.ImageableRect.Width),
                f64::from(description.ImageableRect.Height),
            ),
            (description.DpiX, description.DpiY),
            &values,
        ),
        Err(_) => ticket_from_print_task(base, Size::new(0.0, 0.0), Rect::default(), (0, 0), &values),
    }
}

/// Paginates the document of a session for `ticket`, on the UI thread.
fn paginate(id: u64, ticket: PrintTicket) -> Option<PageCount> {
    let (job, _) = session_parts(id)?;
    Some(job.document().paginate(&ticket))
}

/// A page of the preview as BGRA pixels at `dpi`, on the UI thread: the pixels, their size.
fn preview_pixels(id: u64, page_number: usize, ticket: PrintTicket, dpi: f64) -> Result<(Vec<u8>, u32, u32), String> {
    let (job, rasterizer) = session_parts(id).ok_or("the print job is gone")?;
    let page = job.document().get_preview_page(page_number, &ticket).ok_or("the document has no such page")?;
    let bitmap = rasterizer.render_page_image(&page, &ticket, dpi).map_err(|error| error.to_string())?;
    let format = bitmap.format().ok_or("the preview page cannot be read")?;
    let size = bitmap.pixel_size();
    let (width, height) = (size.width.max(0) as u32, size.height.max(0) as u32);
    let stride = width as usize * 4;
    let mut pixels = vec![0u8; stride * height as usize];
    bitmap.copy_pixels(PixelRect::new(0, 0, width as i32, height as i32), &mut pixels, stride as i32);
    if format == PixelFormat::RGBA8888 {
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
    } else if format != PixelFormat::BGRA8888 {
        return Err("the preview page has a pixel format the preview cannot show".to_string());
    }
    Ok((pixels, width, height))
}

/// The XPS document of a session for `ticket`, on the UI thread: its bytes and page count, or
/// how the job ended.
fn document_bytes(id: u64, ticket: PrintTicket) -> Result<(Vec<u8>, usize), PrintJobResult> {
    let (job, _) = session_parts(id).ok_or(PrintJobResult::Abandoned)?;
    let mut settings: PrintSettings = job.settings();
    settings.ticket = ticket.clone();
    job.set_settings(settings);
    let mut writer = XpsDocumentWriter::new(XpsOptions { ticket: Some(ticket.clone()) });
    let page_count = job.spool_pages(&ticket, |_, page| {
        writer.add_page(&record_page(page, &ticket));
        Ok(())
    })?;
    Ok((writer.finish(), page_count))
}

/// Adds the pages of the XPS package `bytes` to the XPS package writer of `target`.
fn write_document(target: &IPrintDocumentPackageTarget, bytes: &[u8]) -> ComResult<()> {
    // SAFETY: COM calls on live interfaces; the optional arguments are null.
    unsafe {
        let xps: IXpsDocumentPackageTarget = target.GetPackageTarget(&ID_DOCUMENTPACKAGETARGET_MSXPS)?;
        let factory = xps.GetXpsOMFactory()?;
        let stream = SHCreateMemStream(Some(bytes)).ok_or_else(|| failure("the XPS document could not be read"))?;
        let package = factory.CreatePackageFromStream(&stream, false)?;
        let sequence_part = factory.CreatePartUri(w!("/FixedDocumentSequence.fdseq"))?;
        let writer = xps.GetXpsOMPackageWriter(&sequence_part, None::<&IOpcPartUri>)?;
        let documents = package.GetDocumentSequence()?.GetDocuments()?;
        for document_index in 0..documents.GetCount()? {
            let document = documents.GetAt(document_index)?;
            let document_name: Vec<u16> =
                format!("/Documents/{}/FixedDocument.fdoc", document_index + 1).encode_utf16().chain(Some(0)).collect();
            let document_part = factory.CreatePartUri(PCWSTR(document_name.as_ptr()))?;
            writer.StartNewDocument(
                &document_part,
                None::<&IXpsOMPrintTicketResource>,
                None::<&IXpsOMDocumentStructureResource>,
                None::<&IXpsOMSignatureBlockResourceCollection>,
                None::<&IXpsOMPartUriCollection>,
            )?;
            let references = document.GetPageReferences()?;
            for page_index in 0..references.GetCount()? {
                let reference = references.GetAt(page_index)?;
                // A page of the loaded package belongs to its reference: the writer gets a copy.
                let page = reference.GetPage()?.Clone()?;
                let dimensions = page.GetPageDimensions()?;
                writer.AddPage(
                    &page,
                    &dimensions,
                    None::<&IXpsOMPartUriCollection>,
                    None::<&IXpsOMStoryFragmentsResource>,
                    None::<&IXpsOMPrintTicketResource>,
                    None::<&IXpsOMImageResource>,
                )?;
            }
        }
        writer.Close()
    }
}

/// The document source of a print task: see the module.
#[implement(IPrintDocumentSource, IPrintDocumentPageSource)]
struct DocumentSource {
    shared: Arc<Shared>,
}

impl IPrintDocumentSource_Impl for DocumentSource_Impl {}

impl IPrintDocumentPageSource_Impl for DocumentSource_Impl {
    fn GetPreviewPageCollection(&self, target: ComRef<IPrintDocumentPackageTarget>) -> ComResult<IPrintPreviewPageCollection> {
        let target = target.ok()?;
        // SAFETY: a COM call on a live interface.
        let preview: IPrintPreviewDxgiPackageTarget = unsafe { target.GetPackageTarget(&IPrintPreviewDxgiPackageTarget::IID)? };
        Ok(PreviewPages { shared: self.shared.clone(), preview, state: Mutex::new(PreviewState::default()) }.into())
    }

    fn MakeDocument(&self, options: ComRef<IInspectable>, target: ComRef<IPrintDocumentPackageTarget>) -> ComResult<()> {
        let options: PrintTaskOptions = options.ok()?.cast()?;
        let ticket = ticket_of(&self.shared.base_ticket, &options, 1);
        let id = self.shared.id;
        let written = on_ui(move || document_bytes(id, ticket)).ok_or_else(|| failure("the UI thread is gone"))?;
        match written {
            Ok((bytes, _)) => write_document(target.ok()?, &bytes),
            Err(result) => Err(failure(format!("the document was not printed: {result:?}"))),
        }
    }
}

/// What the preview keeps between the calls of the print system.
#[derive(Default)]
struct PreviewState {
    ticket: Option<PrintTicket>,
    page_count: usize,
    device: Option<ID3D11Device>,
}

/// The preview pages of a print task: see the module.
#[implement(IPrintPreviewPageCollection)]
struct PreviewPages {
    shared: Arc<Shared>,
    preview: IPrintPreviewDxgiPackageTarget,
    state: Mutex<PreviewState>,
}

impl PreviewPages {
    /// The Direct3D device the preview textures are made on, made on first use.
    fn device(&self) -> ComResult<ID3D11Device> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(device) = &state.device {
            return Ok(device.clone());
        }
        let mut device = None;
        // SAFETY: a hardware device with BGRA support; the out pointer lives through the call.
        unsafe {
            D3D11CreateDevice(
                None::<&IDXGIAdapter>,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
        }
        let device = device.ok_or_else(|| failure("Direct3D 11 made no device for the preview"))?;
        state.device = Some(device.clone());
        Ok(device)
    }

    /// A texture with the pixels of a preview page, as the DXGI surface the preview takes.
    fn surface(&self, pixels: &[u8], width: u32, height: u32) -> ComResult<IDXGISurface> {
        let device = self.device()?;
        let description = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let data = D3D11_SUBRESOURCE_DATA { pSysMem: pixels.as_ptr().cast(), SysMemPitch: width * 4, SysMemSlicePitch: 0 };
        let mut texture: Option<ID3D11Texture2D> = None;
        // SAFETY: the pixels hold `height` rows of `width * 4` bytes and live through the call.
        unsafe { device.CreateTexture2D(&description, Some(&data), Some(&mut texture))? };
        texture.ok_or_else(|| failure("Direct3D 11 made no preview texture"))?.cast()
    }
}

impl IPrintPreviewPageCollection_Impl for PreviewPages_Impl {
    fn Paginate(&self, current_job_page: u32, options: ComRef<IInspectable>) -> ComResult<()> {
        let options: PrintTaskOptions = options.ok()?.cast()?;
        let page = if current_job_page == JOB_PAGE_APPLICATION_DEFINED { 1 } else { current_job_page };
        let ticket = ticket_of(&self.shared.base_ticket, &options, page);
        let id = self.shared.id;
        let paginate_ticket = ticket.clone();
        let count = on_ui(move || paginate(id, paginate_ticket)).flatten().ok_or_else(|| failure("the print job is gone"))?;
        {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.ticket = Some(ticket);
            state.page_count = count.count();
        }
        let kind = if count.is_final() { FinalPageCount } else { IntermediatePageCount };
        // SAFETY: a COM call on a live interface.
        unsafe { self.preview.SetJobPageCount(kind, count.count() as u32) }
    }

    fn MakePage(&self, desired_job_page: u32, width: f32, _height: f32) -> ComResult<()> {
        let page = if desired_job_page == JOB_PAGE_APPLICATION_DEFINED { 1 } else { desired_job_page.max(1) };
        let ticket = {
            let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.ticket.clone().unwrap_or_else(|| self.shared.base_ticket.clone())
        };
        let dpi = preview_dpi(ticket.page_size().width, width);
        let id = self.shared.id;
        let (pixels, pixel_width, pixel_height) = on_ui(move || preview_pixels(id, page as usize, ticket, dpi))
            .ok_or_else(|| failure("the UI thread is gone"))?
            .map_err(failure)?;
        let surface = self.surface(&pixels, pixel_width, pixel_height)?;
        // SAFETY: a COM call on live interfaces.
        unsafe { self.preview.DrawPage(page, &surface, dpi as f32, dpi as f32) }
    }
}

/// The result of a print task; `pages` were written.
fn result_of(completion: PrintTaskCompletion, pages: usize) -> PrintJobResult {
    match completion {
        PrintTaskCompletion::Submitted => PrintJobResult::Submitted { page_count: pages },
        PrintTaskCompletion::Canceled => PrintJobResult::Canceled,
        PrintTaskCompletion::Failed => PrintJobResult::Failed(PrintError::Printer("the system print UI failed to print".to_string())),
        _ => PrintJobResult::Abandoned,
    }
}

/// The options the UI shows, and the initial values of the job's ticket.
fn configure_task(task: &PrintTask, ticket: &PrintTicket) -> ComResult<()> {
    let options = task.Options()?;
    let displayed = options.DisplayedOptions()?;
    displayed.Clear()?;
    for option in [
        StandardPrintTaskOptions::Copies()?,
        StandardPrintTaskOptions::Orientation()?,
        StandardPrintTaskOptions::MediaSize()?,
        StandardPrintTaskOptions::Collation()?,
        StandardPrintTaskOptions::Duplex()?,
        StandardPrintTaskOptions::ColorMode()?,
    ] {
        displayed.Append(&option)?;
    }
    // Custom page ranges: Windows 10 1809 and later.
    if let (Ok(name), Ok(ranges)) = (StandardPrintTaskOptions::CustomPageRanges(), options.PageRangeOptions()) {
        displayed.Append(&name)?;
        let _ = ranges.SetAllowAllPages(true);
        let _ = ranges.SetAllowCurrentPage(false);
        let _ = ranges.SetAllowCustomSetOfPages(true);
    }
    let _ = options.SetNumberOfCopies(ticket.copy_count.max(1));
    let _ = options.SetOrientation(if ticket.page_orientation.is_landscape() {
        PrintOrientation::Landscape
    } else {
        PrintOrientation::Portrait
    });
    Ok(())
}

/// Shows the system print UI for `job` over the window of `top_level`, and resolves to how the
/// job ended. `Err` when the UI cannot be shown (before Windows 10, a top level without a window,
/// another print UI open): the caller falls back to the classic dialog.
pub(crate) fn show_print_ui(top_level: &Ref<TopLevel>, job: PrintJob) -> Result<LocalBoxFuture<PrintJobResult>, String> {
    let hwnd = HWND(hwnd_of(top_level) as *mut core::ffi::c_void);
    if hwnd.0.is_null() {
        return Err("the top level has no window".to_string());
    }
    if SESSIONS.with(|sessions| !sessions.borrow().is_empty()) {
        return Err("a print UI is already open".to_string());
    }
    let interop = windows::core::factory::<PrintManager, IPrintManagerInterop>().map_err(|error| error.to_string())?;
    // SAFETY: a window of this thread.
    let manager: PrintManager = unsafe { interop.GetForWindow(hwnd) }.map_err(|error| error.to_string())?;

    let id = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
    let ticket = job.settings().ticket;
    let shared = Arc::new(Shared { id, base_ticket: ticket.clone() });
    let title = if job.name().trim().is_empty() { "Document".to_string() } else { job.name().to_string() };
    let requested = TypedEventHandler::<PrintManager, PrintTaskRequestedEventArgs>::new(move |_, args| {
        let request = args.ok()?.Request()?;
        let source_shared = shared.clone();
        let source_handler = PrintTaskSourceRequestedHandler::new(move |source_args: ComRef<PrintTaskSourceRequestedArgs>| {
            let source: IPrintDocumentSource = DocumentSource { shared: source_shared.clone() }.into();
            source_args.ok()?.SetSource(&source)
        });
        let task = request.CreatePrintTask(&HSTRING::from(title.as_str()), &source_handler)?;
        configure_task(&task, &shared.base_ticket)?;
        task.Completed(&TypedEventHandler::<PrintTask, PrintTaskCompletedEventArgs>::new(move |_, args| {
            let completion = args.ok()?.Completion()?;
            Dispatcher::ui_thread().post(
                move || {
                    let pages = SESSIONS
                        .with(|sessions| sessions.borrow().get(&id).map(|session| session.job.progress().pages_spooled))
                        .unwrap_or(0);
                    complete(id, result_of(completion, pages));
                },
                DispatcherPriority::NORMAL,
            );
            Ok(())
        }))?;
        Ok(())
    });
    let requested_token = manager.PrintTaskRequested(&requested).map_err(|error| error.to_string())?;

    let (sender, receiver) = ferroui_system::task::oneshot::channel();
    let rasterizer = Rc::new(PageRasterizer::new().for_top_level(top_level));
    SESSIONS.with(|sessions| {
        sessions.borrow_mut().insert(
            id,
            UiSession { job: job.clone(), rasterizer, manager: manager.clone(), requested_token, sender: Some(sender) },
        )
    });

    // SAFETY: a window of this thread.
    let shown: Result<IAsyncOperation<bool>, _> = unsafe { interop.ShowPrintUIForWindowAsync(hwnd) };
    match shown {
        Ok(operation) => {
            // The UI was not shown (no printer, the window not ready): the job is abandoned.
            let _ = operation.SetCompleted(&AsyncOperationCompletedHandler::new(move |operation, status| {
                let shown = status == AsyncStatus::Completed
                    && operation.ok().and_then(|operation| operation.GetResults()).unwrap_or(false);
                if !shown {
                    Dispatcher::ui_thread().post(move || complete(id, PrintJobResult::Abandoned), DispatcherPriority::NORMAL);
                }
                Ok(())
            }));
        }
        Err(error) => {
            SESSIONS.with(|sessions| sessions.borrow_mut().remove(&id));
            let _ = manager.RemovePrintTaskRequested(requested_token);
            return Err(error.to_string());
        }
    }

    let future: LocalBoxFuture<PrintJobResult> = Box::pin(async move {
        match receiver.await {
            Ok(result) => result,
            Err(_) => job.complete(PrintJobResult::Abandoned),
        }
    });
    Ok(future)
}
