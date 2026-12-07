//! The print provider of a Linux desktop top level (#1891): the desktop's print dialog through the
//! print portal (`org.freedesktop.portal.Print`), over the D-Bus support of this crate. With the
//! feature `printing` (`ferroui-printing`), so an application that does not print links none of
//! it; the X11 and Wayland windows register it (their features `printing`).
//!
//! - `print_async` of a job that names no printer calls `PreparePrint` with the job's ticket as
//!   print settings and a page setup: the desktop shows its print dialog over the window (GNOME's
//!   and KDE's portals, inside a sandbox and outside it). The settings it returns become the
//!   ticket; the document is written as PDF (the crate's writer, vector) into an unlinked
//!   temporary file, and `Print` hands its descriptor to the portal with the token of the prepared
//!   print, so the dialog is not shown again.
//! - `show_print_dialog_async` is `PreparePrint` alone: the settings, and a printer whose id keeps
//!   the token (`portal_printer`), which a later `print_async` prints with.
//! - Printers, capabilities, page setup and jobs with another printer are those of the managed
//!   provider (print to PDF, and the printers of its spooler).
//! - Without the portal (no session bus, no portal service) every call goes to the managed
//!   provider: its dialogs, drawn by FerroUI.

use crate::dbus_system_dialog::RequestProxy;
use crate::i_portal_parent_lease::{IPortalParentLease, IPortalParentWindow};
use crate::portal_print_mapping::{
    portal_page_setup, portal_printer, portal_settings, portal_token, ticket_from_portal, PortalResponse, PortalValue,
};
use crate::DBusHelper;
use ferroui_base::input::LocalBoxFuture;
use ferroui_base::{Ref, WeakRef};
use ferroui_controls::TopLevel;
use ferroui_printing::{
    record_page, IPrintProvider, ManagedPrintProvider, PageSetupOptions, PdfDocumentWriter, PdfOptions, PrintCapabilities,
    PrintDialogOptions, PrintError, PrintJob, PrintJobResult, PrintSettings, PrintTicket, PrinterInfo,
};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::io::{self, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use zbus::proxy::CacheProperties;
use zbus::{Connection, Fd, OwnedObjectPath, OwnedVariant, Variant};

/// Writes `job` as one PDF for `ticket` (vector, text with embedded fonts): its bytes and the
/// number of pages, or how the job ended early. Each page is recorded as it is produced and written
/// at once, as the other platform providers do.
fn write_pdf(job: &PrintJob, ticket: &PrintTicket) -> Result<(Vec<u8>, usize), PrintJobResult> {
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

const PORTAL_NAME: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";

/// `org.freedesktop.portal.Print`, with the members that are called.
#[zbus::proxy(interface = "org.freedesktop.portal.Print", assume_defaults = false)]
trait Print {
    fn prepare_print(
        &self,
        parent_window: &str,
        title: &str,
        settings: HashMap<&str, Variant<'_>>,
        page_setup: HashMap<&str, Variant<'_>>,
        options: HashMap<&str, Variant<'_>>,
    ) -> zbus::Result<OwnedObjectPath>;

    fn print(
        &self,
        parent_window: &str,
        title: &str,
        fd: Fd<'_>,
        options: HashMap<&str, Variant<'_>>,
    ) -> zbus::Result<OwnedObjectPath>;

    #[zbus(property, name = "version")]
    fn version(&self) -> zbus::Result<u32>;
}

static TOKEN_COUNTER: AtomicU64 = AtomicU64::new(0);
static FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn dbus_failure(error: zbus::Error) -> io::Error {
    io::Error::other(error.to_string())
}

/// The handle token of a call and the path of the request object the portal answers through.
fn request_token(connection: &Connection) -> (String, String) {
    let sender = connection
        .unique_name()
        .map(|name| name.as_str().trim_start_matches(':').replace('.', "_"))
        .unwrap_or_default();
    let token = format!("FerroUI_print_{}_{}", std::process::id(), TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed));
    let path = if sender.is_empty() {
        format!("/org/freedesktop/portal/desktop/request/{token}")
    } else {
        format!("/org/freedesktop/portal/desktop/request/{sender}/{token}")
    };
    (path, token)
}

/// A value of a response, unwrapped from the variants around it.
fn unwrap<'a, 'v>(mut value: &'a Variant<'v>) -> &'a Variant<'v> {
    while let Variant::Variant(inner) = value {
        value = inner;
    }
    value
}

/// A dictionary of a response (`a{sv}`).
fn dictionary(results: &HashMap<String, OwnedVariant>, key: &str) -> HashMap<String, OwnedVariant> {
    results
        .get(key)
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| HashMap::<String, OwnedVariant>::try_from(value).ok())
        .unwrap_or_default()
}

/// The print settings of a response: every value is a string.
fn settings_of(results: &HashMap<String, OwnedVariant>) -> HashMap<String, String> {
    dictionary(results, "settings")
        .into_iter()
        .filter_map(|(key, value)| match unwrap(&value) {
            Variant::Str(text) => Some((key, text.as_str().to_string())),
            _ => None,
        })
        .collect()
}

/// The page setup of a response: strings and numbers.
fn page_setup_of(results: &HashMap<String, OwnedVariant>) -> HashMap<String, PortalValue> {
    dictionary(results, "page-setup")
        .into_iter()
        .filter_map(|(key, value)| match unwrap(&value) {
            Variant::Str(text) => Some((key, PortalValue::Str(text.as_str().to_string()))),
            Variant::F64(number) => Some((key, PortalValue::Double(*number))),
            Variant::I32(number) => Some((key, PortalValue::Double(f64::from(*number)))),
            Variant::U32(number) => Some((key, PortalValue::Double(f64::from(*number)))),
            _ => None,
        })
        .collect()
}

fn token_of(results: &HashMap<String, OwnedVariant>) -> Option<u32> {
    match unwrap(results.get("token")?) {
        Variant::U32(token) => Some(*token),
        _ => None,
    }
}

/// The PDF of a job in an unlinked temporary file, read from its start: the descriptor `Print`
/// takes. Only this process can open it, and it is gone when the descriptors are closed.
fn pdf_file(bytes: &[u8]) -> io::Result<std::fs::File> {
    let path = std::env::temp_dir().join(format!(
        "ferroui-print-{}-{}.pdf",
        std::process::id(),
        FILE_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = std::fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&path)?;
    let _ = std::fs::remove_file(&path);
    file.write_all(bytes)?;
    file.flush()?;
    file.seek(SeekFrom::Start(0))?;
    Ok(file)
}

/// A call of the print portal with its arguments (the options aside).
enum PortalCall {
    PreparePrint {
        parent: String,
        title: String,
        settings: HashMap<&'static str, Variant<'static>>,
        page_setup: HashMap<&'static str, Variant<'static>>,
    },
    Print {
        parent: String,
        title: String,
        descriptor: std::os::fd::OwnedFd,
    },
}

/// The print portal of the session bus.
struct Portal {
    connection: Connection,
    proxy: PrintProxy<'static>,
}

/// What `PreparePrint` returned: the ticket of its settings, its token, the printer it chose.
struct Prepared {
    ticket: PrintTicket,
    token: u32,
    printer: PrinterInfo,
}

impl Portal {
    /// The portal, or `None` without a session bus or a print portal.
    async fn connect() -> Option<Portal> {
        let connection = DBusHelper::default_connection()?;
        let proxy = PrintProxy::builder(&connection)
            .destination(PORTAL_NAME)
            .path(PORTAL_PATH)
            .cache_properties(CacheProperties::No)
            .build()
            .await
            .ok()?;
        // The property answers only when a portal implements the interface.
        proxy.version().await.ok()?;
        Some(Portal { connection, proxy })
    }

    /// Calls the portal and waits for the response of its request: the request object is
    /// listened to before the call, and the call must answer with its path.
    async fn call(&self, call: PortalCall, mut options: HashMap<&'static str, Variant<'static>>) -> io::Result<(PortalResponse, HashMap<String, OwnedVariant>)> {
        let (expected_path, token) = request_token(&self.connection);
        options.insert("handle_token", Variant::from(token));
        let request = RequestProxy::builder(&self.connection)
            .destination(PORTAL_NAME)
            .path(expected_path.clone())
            .cache_properties(CacheProperties::No)
            .build()
            .await
            .map_err(dbus_failure)?;
        let mut responses = request.receive_response().await.map_err(dbus_failure)?;
        let actual_path = match call {
            PortalCall::PreparePrint { parent, title, settings, page_setup } => {
                self.proxy.prepare_print(&parent, &title, settings, page_setup, options).await
            }
            PortalCall::Print { parent, title, descriptor } => {
                self.proxy.print(&parent, &title, Fd::from(descriptor), options).await
            }
        }
        .map_err(dbus_failure)?;
        if actual_path.as_str() != expected_path {
            return Err(io::Error::other(format!(
                "the print portal answered with the request '{}', not '{expected_path}'",
                actual_path.as_str()
            )));
        }
        let response = responses
            .next()
            .await
            .ok_or_else(|| io::Error::other("the connection to the print portal closed before it answered"))?;
        let args = response.args().map_err(dbus_failure)?;
        Ok((PortalResponse::of(args.response), args.results))
    }

    /// Shows the desktop's print dialog; `None` when the user canceled it.
    async fn prepare_print(&self, parent: &str, title: &str, ticket: &PrintTicket) -> io::Result<Option<Prepared>> {
        let settings: HashMap<&'static str, Variant<'static>> =
            portal_settings(ticket).into_iter().map(|(key, value)| (key, Variant::from(value))).collect();
        let page_setup: HashMap<&'static str, Variant<'static>> = portal_page_setup(ticket)
            .into_iter()
            .map(|(key, value)| {
                let value = match value {
                    PortalValue::Str(text) => Variant::from(text),
                    PortalValue::Double(number) => Variant::from(number),
                };
                (key, value)
            })
            .collect();
        let options = HashMap::from([("modal", Variant::from(true))]);
        let call = PortalCall::PreparePrint { parent: parent.to_string(), title: title.to_string(), settings, page_setup };
        let (response, results) = self.call(call, options).await?;
        match response {
            PortalResponse::Success => {}
            PortalResponse::Canceled => return Ok(None),
            PortalResponse::Failed => return Err(io::Error::other("the print portal failed to show its dialog")),
        }
        let settings = settings_of(&results);
        let page_setup = page_setup_of(&results);
        let token = token_of(&results).ok_or_else(|| io::Error::other("the print portal returned no token"))?;
        Ok(Some(Prepared {
            ticket: ticket_from_portal(ticket, &settings, &page_setup),
            token,
            printer: portal_printer(token, &settings),
        }))
    }

    /// Prints the PDF `bytes` with the settings of the prepared print `token`.
    async fn print(&self, parent: &str, title: &str, bytes: &[u8], token: u32) -> io::Result<PortalResponse> {
        let file = pdf_file(bytes)?;
        let options = HashMap::from([("modal", Variant::from(true)), ("token", Variant::from(token))]);
        let call = PortalCall::Print {
            parent: parent.to_string(),
            title: title.to_string(),
            descriptor: std::os::fd::OwnedFd::from(file),
        };
        let (response, _) = self.call(call, options).await?;
        Ok(response)
    }
}

/// The print provider of a Linux desktop top level: see the module.
pub struct PortalPrintProvider {
    parent: WeakRef<TopLevel>,
    window: Rc<dyn IPortalParentWindow>,
    managed: ManagedPrintProvider,
}

impl Clone for PortalPrintProvider {
    fn clone(&self) -> Self {
        Self { parent: self.parent.clone(), window: self.window.clone(), managed: self.managed.clone() }
    }
}

impl PortalPrintProvider {
    /// The provider of `parent`, whose portal dialogs `window` parents.
    pub fn new(parent: &Ref<TopLevel>, window: Rc<dyn IPortalParentWindow>) -> Self {
        Self { parent: parent.downgrade(), window, managed: ManagedPrintProvider::new(Some(parent)) }
    }

    /// The parent window of a dialog, and the lease that keeps its handle valid until the call
    /// ends.
    async fn parent_window(&self) -> (String, Option<Rc<dyn IPortalParentLease>>) {
        match self.window.acquire_portal_parent_lease().await {
            Some(lease) => (lease.handle(), Some(lease)),
            // A dialog without a parent, as the portal specifies.
            None => (String::new(), None),
        }
    }

    async fn release(lease: Option<Rc<dyn IPortalParentLease>>) {
        if let Some(lease) = lease {
            lease.dispose_async().await;
        }
    }

    /// The print dialog of the desktop as settings; the managed one without the portal.
    async fn print_dialog(self, options: PrintDialogOptions) -> io::Result<Option<PrintSettings>> {
        let Some(portal) = Portal::connect().await else {
            return self.managed.show_print_dialog_async(options).await;
        };
        let title = options.title.clone().unwrap_or_else(|| options.job_name.clone());
        let initial = options.initial_settings;
        let (parent, lease) = self.parent_window().await;
        let prepared = portal.prepare_print(&parent, &title, &initial.ticket).await;
        Self::release(lease).await;
        Ok(prepared?.map(|prepared| {
            let mut settings = PrintSettings::new(Some(prepared.printer), prepared.ticket);
            settings.output_file = initial.output_file;
            settings
        }))
    }

    /// Prints through the portal with the token of a prepared print, or asks for one first.
    async fn print(self, job: PrintJob) -> PrintJobResult {
        let mut settings = job.settings();
        let token = settings.printer.as_ref().and_then(portal_token);
        if settings.printer.is_some() && token.is_none() {
            // Print to PDF, or a printer of the managed spooler.
            return self.managed.print_async(job).await;
        }
        let Some(portal) = Portal::connect().await else {
            return self.managed.print_async(job).await;
        };
        let title = if job.name().trim().is_empty() { "Document".to_string() } else { job.name().to_string() };
        let (parent, lease) = self.parent_window().await;
        let result = async {
            let (ticket, token) = match token {
                Some(token) => (settings.ticket.clone(), token),
                None => match portal.prepare_print(&parent, &title, &settings.ticket).await {
                    Ok(Some(prepared)) => {
                        settings.printer = Some(prepared.printer);
                        (prepared.ticket, prepared.token)
                    }
                    Ok(None) => return PrintJobResult::Abandoned,
                    Err(error) => return PrintJobResult::Failed(PrintError::Printer(error.to_string())),
                },
            };
            // The portal prints PDF: the ticket within what PDF can hold.
            let ticket = PrintCapabilities::pdf().validate(&ticket).validated_print_ticket;
            settings.ticket = ticket.clone();
            job.set_settings(settings.clone());
            if job.is_cancellation_requested() {
                return PrintJobResult::Canceled;
            }
            let (bytes, page_count) = match write_pdf(&job, &ticket) {
                Ok(output) => output,
                Err(result) => return result,
            };
            if job.is_cancellation_requested() {
                return PrintJobResult::Canceled;
            }
            match portal.print(&parent, &title, &bytes, token).await {
                Ok(PortalResponse::Success) => PrintJobResult::Submitted { page_count },
                Ok(PortalResponse::Canceled) => PrintJobResult::Canceled,
                Ok(PortalResponse::Failed) => {
                    PrintJobResult::Failed(PrintError::Printer("the print portal did not print the document".to_string()))
                }
                Err(error) => PrintJobResult::Failed(PrintError::Printer(error.to_string())),
            }
        }
        .await;
        Self::release(lease).await;
        job.complete(result)
    }
}

impl IPrintProvider for PortalPrintProvider {
    fn can_print(&self) -> bool {
        true
    }

    fn can_show_print_dialog(&self) -> bool {
        true
    }

    fn can_show_page_setup(&self) -> bool {
        // The portal's dialog has its page setup inside it: a page setup alone is the managed one.
        self.managed.can_show_page_setup()
    }

    fn get_printers_async(&self) -> LocalBoxFuture<io::Result<Vec<PrinterInfo>>> {
        self.managed.get_printers_async()
    }

    fn get_capabilities_async(&self, printer: Option<&PrinterInfo>) -> LocalBoxFuture<io::Result<PrintCapabilities>> {
        if printer.and_then(portal_token).is_some() {
            // The portal prints PDF; the desktop's dialog applies the printer's own limits.
            return Box::pin(std::future::ready(Ok(PrintCapabilities::pdf())));
        }
        self.managed.get_capabilities_async(printer)
    }

    fn show_print_dialog_async(&self, options: PrintDialogOptions) -> LocalBoxFuture<io::Result<Option<PrintSettings>>> {
        Box::pin(self.clone().print_dialog(options))
    }

    fn show_page_setup_async(&self, options: PageSetupOptions) -> LocalBoxFuture<io::Result<Option<PrintTicket>>> {
        self.managed.show_page_setup_async(options)
    }

    fn print_async(&self, job: PrintJob) -> LocalBoxFuture<PrintJobResult> {
        Box::pin(self.clone().print(job))
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn the_pdf_file_is_unlinked_and_readable_from_its_start() {
        let mut file = pdf_file(b"%PDF-1.7 test").unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, b"%PDF-1.7 test");
    }
}
