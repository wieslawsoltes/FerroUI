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
use ferroui_base::platform::storage::{
    FilePickerFileType, FilePickerFileTypes, FilePickerSaveOptions, FolderPickerOpenOptions, IStorageFile, IStorageFolder,
};
use ferroui_base::{Ref, WeakRef};
use ferroui_controls::TopLevel;
use std::io::{self, Write};
use std::rc::Rc;

/// The print provider that FerroUI implements itself, on every platform: the fallback where a
/// platform has no print service, and the provider of every top level with
/// `use_managed_system_dialogs` or [`use_managed_print_provider`].
///
/// Its printers are the file printers, [`PrinterInfo::save_as_pdf`], [`PrinterInfo::save_as_xps`]
/// and [`PrinterInfo::save_as_png`], which write a file (or a folder of images) the user picks with
/// the storage provider of the top level (or [`PrintSettings::output_file`] and
/// [`PrintSettings::output_folder`]), and the printers of the platform's spooler ([`IPrintSpooler`]: the Windows print spooler, CUPS and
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

    /// Every printer: the file printers (PDF, XPS, PNG images) and the printers of the spooler.
    /// The spooler's default printer is the default; print to PDF when it has none.
    pub fn all_printers(&self) -> Vec<PrinterInfo> {
        let mut spooled = self.spooler.as_ref().and_then(|spooler| spooler.printers().ok()).unwrap_or_default();
        spooled.retain(|printer| !printer.is_file_printer());
        let mut pdf = PrinterInfo::save_as_pdf();
        pdf.is_default = !spooled.iter().any(|printer| printer.is_default);
        let mut printers = vec![pdf, PrinterInfo::save_as_xps(), PrinterInfo::save_as_png()];
        printers.extend(spooled);
        printers
    }

    /// The printer a job prints on: the one of the settings, found among the printers by its
    /// identifier or by the name a dialog shows (a saved name prints without a dialog), else the
    /// default printer.
    pub fn resolve_printer(&self, wanted: Option<&PrinterInfo>) -> Option<PrinterInfo> {
        let printers = self.all_printers();
        match wanted {
            Some(wanted) => printers
                .iter()
                .find(|printer| printer.id == wanted.id)
                .or_else(|| printers.iter().find(|printer| printer.display_name.eq_ignore_ascii_case(&wanted.display_name)))
                .or_else(|| printers.iter().find(|printer| printer.display_name.eq_ignore_ascii_case(&wanted.id)))
                .cloned(),
            None => printers.into_iter().find(|printer| printer.is_default),
        }
    }

    /// The capabilities of a printer: a file printer's, or the spooler's.
    pub fn capabilities_of(&self, printer: &PrinterInfo) -> io::Result<PrintCapabilities> {
        if printer.is_file_printer() {
            let mut capabilities = PrintCapabilities::pdf();
            if printer.id == crate::SAVE_AS_PNG_PRINTER_ID {
                capabilities.page_resolution_capability =
                    [96, 150, 300, 600].into_iter().map(crate::PageResolution::uniform).collect();
            }
            return Ok(capabilities);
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

    /// Asks the user where to save the file of `job` (`extension`: `pdf` or `xps`), with the save
    /// picker of the top level.
    async fn pick_output_file(&self, job: &PrintJob, extension: &str) -> Result<Option<Rc<dyn IStorageFile>>, PrintError> {
        let Some(parent) = self.parent() else {
            return Err(PrintError::NotSupported(
                "print to a file needs a top level to ask for the file, or an output file in the settings".to_string(),
            ));
        };
        let storage = parent.storage_provider();
        if !storage.can_save() {
            return Err(PrintError::NotSupported("the top level has no save file picker".to_string()));
        }
        let mut options = FilePickerSaveOptions::new();
        let name = if job.name().trim().is_empty() { "Document" } else { job.name().trim() };
        let file_type = if extension == "xps" {
            FilePickerFileType::new(Some("XPS document"))
                .with_patterns(&["*.xps"])
                .with_mime_types(&["application/vnd.ms-xpsdocument"])
        } else {
            FilePickerFileTypes::pdf()
        };
        options.set_title(Some(format!("Save as {}", extension.to_ascii_uppercase())));
        options.set_suggested_file_name(Some(format!("{name}.{extension}")));
        options.set_default_extension(Some(extension.to_string()));
        options.set_file_type_choices(Some(vec![file_type]));
        options.set_show_overwrite_prompt(Some(true));
        storage.save_file_picker_async(options).await.map_err(PrintError::from)
    }

    /// Asks the user for the folder of the images of `job`.
    async fn pick_output_folder(&self) -> Result<Option<Rc<dyn IStorageFolder>>, PrintError> {
        let Some(parent) = self.parent() else {
            return Err(PrintError::NotSupported(
                "print to images needs a top level to ask for the folder, or an output folder in the settings".to_string(),
            ));
        };
        let storage = parent.storage_provider();
        if !storage.can_pick_folder() {
            return Err(PrintError::NotSupported("the top level has no folder picker".to_string()));
        }
        let mut options = FolderPickerOpenOptions::new();
        options.set_title(Some("Save as images".to_string()));
        let folders = storage.open_folder_picker_async(options).await.map_err(PrintError::from)?;
        Ok(folders.into_iter().next())
    }

    async fn print(self, job: PrintJob) -> PrintJobResult {
        let mut settings = job.settings();
        let Some(printer) = self.resolve_printer(settings.printer.as_ref()) else {
            let name = settings.printer.as_ref().map_or_else(String::new, |printer| printer.display_name.clone());
            return job.complete(PrintJobResult::Failed(PrintError::Printer(format!(
                "the managed print provider has no printer '{name}'"
            ))));
        };
        let capabilities = match self.capabilities_of(&printer) {
            Ok(capabilities) => capabilities,
            Err(error) => return job.complete(PrintJobResult::Failed(PrintError::Printer(error.to_string()))),
        };
        let ticket = capabilities.validate(&settings.ticket).validated_print_ticket;
        settings.printer = Some(printer.clone());
        settings.ticket = ticket.clone();
        job.set_settings(settings.clone());
        if job.is_cancellation_requested() {
            return job.complete(PrintJobResult::Canceled);
        }

        if !printer.is_file_printer() {
            let Some(spooler) = self.spooler.clone() else {
                return job.complete(PrintJobResult::Failed(PrintError::Printer(format!(
                    "the managed print provider has no printer '{}'",
                    printer.display_name
                ))));
            };
            let result = spooler.print(&job, &printer, &ticket, &self.rasterizer());
            return job.complete(result);
        }

        if printer.id == crate::SAVE_AS_PNG_PRINTER_ID {
            let folder = match settings.output_folder.clone() {
                Some(folder) => folder,
                None => match self.pick_output_folder().await {
                    Ok(Some(folder)) => folder,
                    Ok(None) => return job.complete(PrintJobResult::Abandoned),
                    Err(error) => return job.complete(PrintJobResult::Failed(error)),
                },
            };
            let images = match crate::managed_output::write_png_pages(&job, &ticket, &self.rasterizer()) {
                Ok(images) => images,
                Err(result) => return job.complete(result),
            };
            let page_count = images.len();
            let base = if job.name().trim().is_empty() { "Page".to_string() } else { job.name().trim().to_string() };
            for (number, png) in images {
                let name = format!("{base} {number}.png");
                let file = match folder.create_file_async(&name).await {
                    Ok(Some(file)) => file,
                    Ok(None) => return job.complete(PrintJobResult::Failed(PrintError::Io(format!("'{name}' cannot be created")))),
                    Err(error) => return job.complete(PrintJobResult::Failed(error.into())),
                };
                if let Err(error) = write_bytes(&file, png).await {
                    return job.complete(PrintJobResult::Failed(error.into()));
                }
            }
            return job.complete(PrintJobResult::Submitted { page_count });
        }

        let xps = printer.id == crate::SAVE_AS_XPS_PRINTER_ID;
        let file = match settings.output_file.clone() {
            Some(file) => file,
            None => match self.pick_output_file(&job, if xps { "xps" } else { "pdf" }).await {
                Ok(Some(file)) => file,
                Ok(None) => return job.complete(PrintJobResult::Abandoned),
                Err(error) => return job.complete(PrintJobResult::Failed(error)),
            },
        };
        settings.output_file = Some(file.clone());
        job.set_settings(settings);

        let written = if xps { crate::managed_output::write_xps(&job, &ticket) } else { crate::managed_output::write_pdf(&job, &ticket) };
        let (bytes, page_count) = match written {
            Ok(output) => output,
            Err(result) => return job.complete(result),
        };
        if job.is_cancellation_requested() {
            return job.complete(PrintJobResult::Canceled);
        }
        match write_bytes(&file, bytes).await {
            Ok(()) => job.complete(PrintJobResult::Submitted { page_count }),
            Err(error) => job.complete(PrintJobResult::Failed(error.into())),
        }
    }
}

/// Writes `bytes` to `file` through its storage provider.
async fn write_bytes(file: &Rc<dyn IStorageFile>, bytes: Vec<u8>) -> io::Result<()> {
    file.write_with_async(Box::new(move |stream: &mut dyn Write| {
        stream.write_all(&bytes)?;
        stream.flush()
    }))
    .await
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
        let result = match self.resolve_printer(printer) {
            Some(printer) => self.capabilities_of(&printer),
            None => Err(io::Error::new(io::ErrorKind::NotFound, "the managed print provider has no such printer")),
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
