//! The main window of the sample: the preview of the report and the commands that print it, set
//! up its pages and save it as PDF.

use crate::report::{sales_report, sample_sales, ReportPaginator};
use ferroui_base::layout::{Orientation, VerticalAlignment};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::{Button, Control, Dock, DockPanel, StackPanel, TextBlock, TopLevel, Window};
use ferroui_printing::{
    IPrintDocumentSource, IPrintProvider, ManagedPrintProvider, PageSetupOptions, PrintDialogOptions, PrintJob,
    PrintJobResult, PrintPreview, PrintSettings, PrinterInfo, TopLevelPrintExtensions,
};
use std::future::Future;
use std::rc::Rc;

/// The name of the print jobs of the sample, which print to PDF suggests as the file name.
pub const JOB_NAME: &str = "Sales report";

/// The number of sales of the report.
pub const SALE_COUNT: usize = 120;

/// How a job ended, as the status line shows it.
pub fn describe(result: &PrintJobResult) -> String {
    match result {
        PrintJobResult::Submitted { page_count: 1 } => "Printed 1 page.".to_string(),
        PrintJobResult::Submitted { page_count } => format!("Printed {page_count} pages."),
        PrintJobResult::Canceled => "The job was canceled.".to_string(),
        PrintJobResult::Abandoned => "Nothing was printed.".to_string(),
        PrintJobResult::Failed(error) => format!("The job failed: {error}"),
    }
}

fn text(value: &str) -> Ref<TextBlock> {
    let block = TextBlock::new();
    block.set_text(Some(value));
    block
}

fn button(label: &str) -> Ref<Button> {
    let button = Button::new();
    button.set_content(Some(Control::boxed(&text(label))));
    button
}

/// What the commands of the window work with.
#[derive(Clone)]
struct Report {
    window: Ref<Window>,
    preview: Ref<PrintPreview>,
    document: Rc<dyn IPrintDocumentSource>,
    status: Ref<TextBlock>,
}

impl Report {
    fn set_status(&self, value: &str) {
        self.status.set_text(Some(value));
    }

    /// Runs a command on the UI thread; the window keeps running while it waits for a dialog or
    /// a job.
    fn run<F: Future<Output = ()> + 'static>(&self, command: impl FnOnce(Report) -> F) {
        drop(Dispatcher::ui_thread().spawn_local(command(self.clone())));
    }

    /// The print dialog of the window's print provider, then the job with the settings chosen.
    async fn print(self) {
        let provider = self.window.print_provider();
        let mut options = PrintDialogOptions::new()
            .with_job_name(JOB_NAME)
            .with_initial_settings(PrintSettings::new(None, self.preview.print_ticket()))
            .with_document(self.document.clone());
        options.page_count = usize::try_from(self.preview.page_count()).ok().filter(|count| *count > 0);
        options.current_page = usize::try_from(self.preview.current_page()).ok().filter(|page| *page > 0);
        let settings = match provider.show_print_dialog_async(options).await {
            Ok(Some(settings)) => settings,
            Ok(None) => return self.set_status("Printing was canceled."),
            Err(error) => return self.set_status(&format!("The print dialog failed: {error}")),
        };
        self.preview.set_print_ticket(settings.ticket.clone());
        self.set_status("Printing...");
        let result = provider.print_async(PrintJob::new(JOB_NAME, self.document.clone(), settings)).await;
        self.set_status(&describe(&result));
    }

    /// The page setup dialog: the preview lays the report out again on the pages chosen.
    async fn page_setup(self) {
        let provider = self.window.print_provider();
        let options = PageSetupOptions { initial_ticket: self.preview.print_ticket(), ..PageSetupOptions::default() };
        match provider.show_page_setup_async(options).await {
            Ok(Some(ticket)) => {
                self.preview.set_print_ticket(ticket);
                self.set_status("");
            }
            Ok(None) => {}
            Err(error) => self.set_status(&format!("The page setup dialog failed: {error}")),
        }
    }

    /// Print to PDF without a dialog: the managed provider asks for the file with the storage
    /// provider of the window and writes the pages as they are in the preview.
    async fn save_as_pdf(self) {
        let top_level: Ref<TopLevel> = self.window.clone().upcast();
        let provider = ManagedPrintProvider::new(Some(&top_level));
        let settings = PrintSettings::new(Some(PrinterInfo::save_as_pdf()), self.preview.print_ticket());
        let result = provider.print_async(PrintJob::new(JOB_NAME, self.document.clone(), settings)).await;
        self.set_status(&describe(&result));
    }
}

/// The main window: the commands above the preview of the sales report.
pub fn main_window() -> Ref<Window> {
    let window = Window::new();
    window.set_title(Some("Print report".to_string()));
    window.set_width(1000.0);
    window.set_height(760.0);

    let document: Rc<dyn IPrintDocumentSource> = ReportPaginator::document(sales_report(&sample_sales(SALE_COUNT)));
    let preview = PrintPreview::new();
    preview.set_show_thumbnails(true);
    preview.set_document_source(Some(document.clone()));

    let status = text("");
    status.set_vertical_alignment(VerticalAlignment::Center);
    let report = Report { window: window.clone(), preview: preview.clone(), document, status: status.clone() };

    let commands = StackPanel::new();
    commands.set_orientation(Orientation::Horizontal);
    commands.set_spacing(8.0);
    commands.set_margin(Thickness::new(12.0, 12.0, 12.0, 8.0));
    let print = button("Print...");
    {
        let report = report.clone();
        print.click(move |_, _| report.run(Report::print));
    }
    let page_setup = button("Page setup...");
    {
        let report = report.clone();
        page_setup.click(move |_, _| report.run(Report::page_setup));
    }
    let save = button("Save as PDF...");
    save.click(move |_, _| report.run(Report::save_as_pdf));
    commands.children().add(print);
    commands.children().add(page_setup);
    commands.children().add(save);
    commands.children().add(status);

    let root = DockPanel::new();
    DockPanel::set_dock(&commands, Dock::Top);
    root.children().add(commands);
    root.children().add(preview);
    window.set_content(Some(Control::boxed(&root)));
    window
}
