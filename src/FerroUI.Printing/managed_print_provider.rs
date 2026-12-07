//! `ManagedPrintProvider`: the cross-platform print provider and the fallback.
//!
//! It prints to PDF through the storage provider of its top level (the PDF writer of the crate),
//! with the print and page setup dialogs FerroUI draws ([`ManagedPrintDialog`]), and to the
//! printers of the system through the spooler of the platform ([`IPrintSpooler`]).

use crate::i_print_provider::IPrintProvider;
use crate::managed_print_dialog::ManagedPrintDialog;
use crate::print_capabilities::PrintCapabilities;
use crate::print_dialog_model::PrintDialogModel;
use crate::print_job::{PrintError, PrintJob, PrintJobResult};
use crate::print_settings::{PageSetupOptions, PrintDialogOptions, PrintSettings};
use crate::print_ticket::PrintTicket;
use crate::page_rasterizer::PageRasterizer;
use crate::printer_info::PrinterInfo;
use crate::spooler::IPrintSpooler;
use ferroui_base::input::LocalBoxFuture;
use ferroui_base::platform::storage::{FilePickerFileTypes, FilePickerSaveOptions, IStorageFile};
use ferroui_base::{Ref, WeakRef};
use ferroui_controls::TopLevel;
use std::io::{self, Write};
use std::rc::Rc;

/// The print provider that FerroUI implements itself, on every platform: the fallback where a
/// platform has no print service, and the provider of every top level with
/// `use_managed_system_dialogs` or [`use_managed_print_provider`].
///
/// Its printers are [`PrinterInfo::save_as_pdf`], a job written as a PDF file that the user
/// picks with the storage provider of the top level (or [`PrintSettings::output_file`]), and the
/// printers of the platform's spooler ([`IPrintSpooler`]: the Windows print spooler, CUPS and
/// IPP Everywhere printers on macOS and Linux).
///
/// The top level is held weakly: the provider is usually the print provider of that top level.
///
/// [`use_managed_print_provider`]: crate::PrintingAppBuilderExtensions::use_managed_print_provider
#[derive(Clone)]
pub struct ManagedPrintProvider {
    parent: Option<WeakRef<TopLevel>>,
    spooler: Option<Rc<dyn IPrintSpooler>>,
}

impl ManagedPrintProvider {
    /// The provider of `parent`, with the spooler of the platform; without a parent, a PDF job
    /// needs its [`output_file`](PrintSettings::output_file).
    pub fn new(parent: Option<&Ref<TopLevel>>) -> Self {
        Self { parent: parent.map(Ref::downgrade), spooler: crate::spooler::platform_spooler() }
    }

    /// The provider of `parent` printing through `spooler` (`None` for print to PDF alone).
    pub fn with_spooler(parent: Option<&Ref<TopLevel>>, spooler: Option<Rc<dyn IPrintSpooler>>) -> Self {
        Self { parent: parent.map(Ref::downgrade), spooler }
    }

    fn parent(&self) -> Option<Ref<TopLevel>> {
        self.parent.as_ref().and_then(WeakRef::upgrade)
    }

    /// The printers of the managed provider: print to PDF.
    pub fn printers() -> Vec<PrinterInfo> {
        let mut pdf = PrinterInfo::save_as_pdf();
        pdf.is_default = true;
        vec![pdf]
    }

    /// Every printer: print to PDF and the printers of the spooler, the default one first among
    /// them. Print to PDF is the default when the spooler has none.
    pub fn all_printers(&self) -> Vec<PrinterInfo> {
        let mut spooled = self.spooler.as_ref().and_then(|spooler| spooler.printers().ok()).unwrap_or_default();
        spooled.retain(|printer| !printer.is_save_as_pdf());
        let mut pdf = PrinterInfo::save_as_pdf();
        pdf.is_default = !spooled.iter().any(|printer| printer.is_default);
        let mut printers = vec![pdf];
        printers.extend(spooled);
        printers
    }

    /// The capabilities of a printer: print to PDF's, or the spooler's.
    pub fn capabilities_of(&self, printer: &PrinterInfo) -> io::Result<PrintCapabilities> {
        if printer.is_save_as_pdf() {
            return Ok(PrintCapabilities::pdf());
        }
        match &self.spooler {
            Some(spooler) => spooler.capabilities(printer),
            None => Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("the managed print provider has no printer '{}'", printer.display_name),
            )),
        }
    }

    /// The printers with their capabilities, as the dialogs offer them; a printer whose
    /// capabilities cannot be read is offered with none (its ticket is left as it is).
    fn printers_with_capabilities(&self) -> Vec<(PrinterInfo, PrintCapabilities)> {
        self.all_printers()
            .into_iter()
            .map(|printer| {
                let capabilities = self.capabilities_of(&printer).unwrap_or_default();
                (printer, capabilities)
            })
            .collect()
    }

    /// The rasterizer of the spoolers: the GPU of the top level's window.
    fn rasterizer(&self) -> PageRasterizer {
        match self.parent() {
            Some(parent) => PageRasterizer::new().for_top_level(&parent),
            None => PageRasterizer::new(),
        }
    }

    /// Asks the user where to save the PDF of `job`, with the save picker of the top level.
    async fn pick_output_file(&self, job: &PrintJob) -> Result<Option<Rc<dyn IStorageFile>>, PrintError> {
        let Some(parent) = self.parent() else {
            return Err(PrintError::NotSupported(
                "print to PDF needs a top level to ask for the file, or an output file in the settings".to_string(),
            ));
        };
        let storage = parent.storage_provider();
        if !storage.can_save() {
            return Err(PrintError::NotSupported("the top level has no save file picker".to_string()));
        }
        let mut options = FilePickerSaveOptions::new();
        let name = if job.name().trim().is_empty() { "Document" } else { job.name().trim() };
        options.set_title(Some("Save as PDF".to_string()));
        options.set_suggested_file_name(Some(format!("{name}.pdf")));
        options.set_default_extension(Some("pdf".to_string()));
        options.set_file_type_choices(Some(vec![FilePickerFileTypes::pdf()]));
        options.set_show_overwrite_prompt(Some(true));
        storage.save_file_picker_async(options).await.map_err(PrintError::from)
    }

    async fn print(self, job: PrintJob) -> PrintJobResult {
        let mut settings = job.settings();
        let printer = match settings.printer.clone() {
            Some(printer) => printer,
            None => self.all_printers().into_iter().find(|printer| printer.is_default).unwrap_or_else(PrinterInfo::save_as_pdf),
        };
        if !printer.is_save_as_pdf() {
            let Some(spooler) = self.spooler.clone() else {
                return job.complete(PrintJobResult::Failed(PrintError::Printer(format!(
                    "the managed print provider has no printer '{}'",
                    printer.display_name
                ))));
            };
            let capabilities = match spooler.capabilities(&printer) {
                Ok(capabilities) => capabilities,
                Err(error) => return job.complete(PrintJobResult::Failed(PrintError::Printer(error.to_string()))),
            };
            let ticket = capabilities.validate(&settings.ticket).validated_print_ticket;
            settings.printer = Some(printer.clone());
            settings.ticket = ticket.clone();
            job.set_settings(settings);
            if job.is_cancellation_requested() {
                return job.complete(PrintJobResult::Canceled);
            }
            let result = spooler.print(&job, &printer, &ticket, &self.rasterizer());
            return job.complete(result);
        }
        let ticket = PrintCapabilities::pdf().validate(&settings.ticket).validated_print_ticket;
        if job.is_cancellation_requested() {
            return job.complete(PrintJobResult::Canceled);
        }

        let file = match settings.output_file.clone() {
            Some(file) => file,
            None => match self.pick_output_file(&job).await {
                Ok(Some(file)) => file,
                Ok(None) => return job.complete(PrintJobResult::Abandoned),
                Err(error) => return job.complete(PrintJobResult::Failed(error)),
            },
        };
        settings.printer = Some(printer);
        settings.ticket = ticket.clone();
        settings.output_file = Some(file.clone());
        job.set_settings(settings);

        let (bytes, page_count) = match crate::managed_output::write_pdf(&job, &ticket) {
            Ok(output) => output,
            Err(result) => return job.complete(result),
        };
        if job.is_cancellation_requested() {
            return job.complete(PrintJobResult::Canceled);
        }
        let written = file
            .write_with_async(Box::new(move |stream: &mut dyn Write| {
                stream.write_all(&bytes)?;
                stream.flush()
            }))
            .await;
        match written {
            Ok(()) => job.complete(PrintJobResult::Submitted { page_count }),
            Err(error) => job.complete(PrintJobResult::Failed(error.into())),
        }
    }
}

impl IPrintProvider for ManagedPrintProvider {
    fn can_print(&self) -> bool {
        true
    }

    /// The managed print dialog ([`ManagedPrintDialog`](crate::ManagedPrintDialog)).
    fn can_show_print_dialog(&self) -> bool {
        true
    }

    fn can_show_page_setup(&self) -> bool {
        true
    }

    fn get_printers_async(&self) -> LocalBoxFuture<io::Result<Vec<PrinterInfo>>> {
        Box::pin(std::future::ready(Ok(self.all_printers())))
    }

    fn get_capabilities_async(&self, printer: Option<&PrinterInfo>) -> LocalBoxFuture<io::Result<PrintCapabilities>> {
        let result = match printer {
            Some(printer) => self.capabilities_of(printer),
            None => match self.all_printers().into_iter().find(|printer| printer.is_default) {
                Some(printer) => self.capabilities_of(&printer),
                None => Ok(PrintCapabilities::pdf()),
            },
        };
        Box::pin(std::future::ready(result))
    }

    fn show_print_dialog_async(&self, options: PrintDialogOptions) -> LocalBoxFuture<io::Result<Option<PrintSettings>>> {
        let parent = self.parent();
        let printers = self.printers_with_capabilities();
        Box::pin(async move {
            let model = PrintDialogModel::new(printers, &options);
            let dialog = ManagedPrintDialog::with_model(model, options.document.clone());
            if let Some(title) = &options.title {
                dialog.set_title(title.clone());
            }
            crate::dialog_host::show_print_dialog(parent, dialog).await
        })
    }

    fn show_page_setup_async(&self, options: PageSetupOptions) -> LocalBoxFuture<io::Result<Option<PrintTicket>>> {
        let parent = self.parent();
        let printers = self.printers_with_capabilities();
        Box::pin(async move {
            let printer = options
                .printer
                .as_ref()
                .and_then(|wanted| printers.iter().find(|(printer, _)| printer.id == wanted.id).cloned())
                .or_else(|| printers.first().cloned())
                .unwrap_or_else(|| (PrinterInfo::save_as_pdf(), PrintCapabilities::pdf()));
            let model = PrintDialogModel::page_setup(printer, &options);
            let dialog = ManagedPrintDialog::with_model(model, None);
            if let Some(title) = &options.title {
                dialog.set_title(title.clone());
            }
            let settings = crate::dialog_host::show_print_dialog(parent, dialog).await?;
            Ok(settings.map(|settings| settings.ticket))
        })
    }

    fn print_async(&self, job: PrintJob) -> LocalBoxFuture<PrintJobResult> {
        Box::pin(self.clone().print(job))
    }
}
