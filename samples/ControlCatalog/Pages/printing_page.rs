//! Not from upstream: the page of printing (ferroui-printing, docs/printing.md), the class of
//! `Pages/PrintingPage.xaml`. Three documents (a visual, a report across pages, rich text across
//! pages) are previewed, printed and set up with the provider of the platform and with the
//! managed provider side by side.

use crate::markup::{content_page_class, xaml_class};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{ferro_class_info, instantiate, Ref, Visual, WeakRef};
use ferroui_controls::documents::Paragraph;
use ferroui_controls::{Border, Button, ComboBox, ContentPage, RichTextBlock, TextBlock, TopLevel};
use ferroui_printing::{
    IPrintDocumentSource, IPrintProvider, ManagedPrintProvider, PageSetupOptions, PaginatorDocumentSource,
    PrintDialogOptions, PrintJob, PrintJobResult, PrintPageTemplate, PrintPreview, PrintSettings, PrintTicket,
    PrintVisual, PrintVisualMode, PrinterInfo, RichTextPaginator, TopLevelPrintExtensions, DIPS_PER_MILLIMETER,
};
use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;

#[repr(C)]
pub struct PrintingPage {
    base: ContentPage,
}

content_page_class!(PrintingPage);
ferro_class_info!(PrintingPage { new: PrintingPage::new });
xaml_class!(PrintingPage, "/Pages/PrintingPage.xaml");

/// The name of the jobs of the page.
const JOB_NAME: &str = "Catalog printing";

/// The text the rich text document flows across pages.
const STORY: &[&str] = &[
    "Printing lays a document out on pages of the size the ticket asks for, with the styles and resources of the application, away from the window.",
    "A visual prints as it is laid out on screen, scaled to fit the page or tiled across several pages. A report builds each page itself and repeats its column headers. Rich text flows from page to page through overflow blocks, so a paragraph that does not fit continues on the next page.",
    "The page template adds a header and a footer to every page; the footer here shows the page number and the page count, which is known once the whole document is paginated.",
    "Print to PDF writes vector pages: paths, gradients, images and text with its fonts embedded as subsets and a map back to Unicode, so the text of the PDF can be searched and copied.",
    "The managed provider prints to the printers of the system without the dialogs of the platform: on Windows through the print spooler, on macOS and Linux over IPP to CUPS. Pages that a printer takes as images are drawn on the GPU at the resolution of the printer.",
];

/// The documents of the page, in the order of the `DocumentChoice` box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DocumentKind {
    Visual,
    Report,
    RichText,
}

impl DocumentKind {
    fn from_index(index: i32) -> Self {
        match index {
            1 => DocumentKind::Report,
            2 => DocumentKind::RichText,
            _ => DocumentKind::Visual,
        }
    }
}

/// How a job ended, as the status line shows it.
fn describe(result: &PrintJobResult) -> String {
    match result {
        PrintJobResult::Submitted { page_count } => format!("Printed {page_count} page(s)."),
        PrintJobResult::Canceled => "The job was canceled.".to_string(),
        PrintJobResult::Abandoned => "Nothing was printed.".to_string(),
        PrintJobResult::Failed(error) => format!("The job failed: {error}"),
    }
}

/// The ticket as the page shows it.
fn describe_ticket(ticket: &PrintTicket) -> String {
    let margins = ticket.page_margins;
    let smallest = margins.left.min(margins.top).min(margins.right).min(margins.bottom);
    format!(
        "Pages: {}, {:?}, margins {:.1} mm.",
        ticket.page_media_size.display_name(),
        ticket.page_orientation,
        smallest / DIPS_PER_MILLIMETER
    )
}

/// Runs a command of the page on the UI thread; the page keeps working while it waits for a
/// dialog or a job.
fn run<F: Future<Output = ()> + 'static>(state: &Rc<PrintingState>, command: impl FnOnce(Rc<PrintingState>) -> F) {
    drop(Dispatcher::ui_thread().spawn_local(command(state.clone())));
}

/// What the commands of the page work with.
struct PrintingState {
    page: WeakRef<PrintingPage>,
    card: Ref<Border>,
    preview: Ref<PrintPreview>,
    ticket_text: Ref<TextBlock>,
    status: Ref<TextBlock>,
    kind: RefCell<DocumentKind>,
    document: RefCell<Option<Rc<dyn IPrintDocumentSource>>>,
}

impl PrintingState {
    fn set_status(&self, value: &str) {
        self.status.set_text(Some(value));
    }

    fn ticket(&self) -> PrintTicket {
        self.preview.print_ticket()
    }

    fn set_ticket(&self, ticket: PrintTicket) {
        self.ticket_text.set_text(Some(&describe_ticket(&ticket)));
        self.preview.set_print_ticket(ticket);
    }

    /// A new document of `kind`: each print lays its own pages out.
    fn create_document(&self, kind: DocumentKind) -> Rc<dyn IPrintDocumentSource> {
        match kind {
            DocumentKind::Visual => PaginatorDocumentSource::new(PrintVisual::with_mode(
                self.card.clone().upcast(),
                PrintVisualMode::ScaleToFit,
            )),
            DocumentKind::Report => {
                print_report::ReportPaginator::document(print_report::sales_report(&print_report::sample_sales(80)))
            }
            DocumentKind::RichText => {
                // A block of its own: the paginator moves it onto its pages.
                let block = RichTextBlock::new();
                for text in STORY.iter().cycle().take(STORY.len() * 6) {
                    block.blocks().add(Paragraph::with_text(text));
                }
                PaginatorDocumentSource::new(RichTextPaginator::with_template(block, PrintPageTemplate::page_numbers()))
            }
        }
    }

    /// Shows the document of `kind` in the preview.
    fn select(&self, kind: DocumentKind) {
        let document = self.create_document(kind);
        *self.kind.borrow_mut() = kind;
        *self.document.borrow_mut() = Some(document.clone());
        self.preview.set_document_source(Some(document));
    }

    fn document(&self) -> Rc<dyn IPrintDocumentSource> {
        let kind = *self.kind.borrow();
        self.document.borrow().clone().unwrap_or_else(|| self.create_document(kind))
    }

    fn top_level(&self) -> Option<Ref<TopLevel>> {
        let page = self.page.upgrade()?;
        let visual: &Visual = &page;
        TopLevel::get_top_level(Some(visual))
    }

    /// The provider of the platform (the print provider of the window) or the managed one.
    fn provider(&self, managed: bool) -> Option<Rc<dyn IPrintProvider>> {
        let top_level = self.top_level()?;
        let provider: Rc<dyn IPrintProvider> =
            if managed { Rc::new(ManagedPrintProvider::new(Some(&top_level))) } else { top_level.print_provider() };
        Some(provider)
    }

    /// What a provider can do and the printers it has.
    async fn describe_provider(self: Rc<Self>, managed: bool, info: Ref<TextBlock>) {
        let Some(provider) = self.provider(managed) else { return };
        let yes_no = |value: bool| if value { "yes" } else { "no" };
        let mut text = format!(
            "Prints: {}. Print dialog: {}. Page setup: {}.",
            yes_no(provider.can_print()),
            yes_no(provider.can_show_print_dialog()),
            yes_no(provider.can_show_page_setup())
        );
        match provider.get_printers_async().await {
            Ok(printers) if printers.is_empty() => text.push_str(" The dialog chooses the printer."),
            Ok(printers) => {
                let names: Vec<String> = printers
                    .iter()
                    .map(|printer| {
                        if printer.is_default {
                            format!("{} (default)", printer.display_name)
                        } else {
                            printer.display_name.clone()
                        }
                    })
                    .collect();
                text.push_str(&format!(" Printers: {}.", names.join(", ")));
            }
            Err(error) => text.push_str(&format!(" The printers could not be listed: {error}.")),
        }
        info.set_text(Some(&text));
    }

    /// The print dialog of a provider, then the job with the settings chosen.
    async fn print(self: Rc<Self>, managed: bool) {
        let Some(provider) = self.provider(managed) else { return };
        let document = self.document();
        let mut options = PrintDialogOptions::new()
            .with_job_name(JOB_NAME)
            .with_initial_settings(PrintSettings::new(None, self.ticket()))
            .with_document(document.clone());
        options.page_count = usize::try_from(self.preview.page_count()).ok().filter(|count| *count > 0);
        options.current_page = usize::try_from(self.preview.current_page()).ok().filter(|page| *page > 0);
        let settings = match provider.show_print_dialog_async(options).await {
            Ok(Some(settings)) => settings,
            Ok(None) => return self.set_status("Printing was canceled."),
            Err(error) => return self.set_status(&format!("The print dialog failed: {error}")),
        };
        self.set_ticket(settings.ticket.clone());
        self.set_status("Printing...");
        let job = PrintJob::new(JOB_NAME, document, settings);
        let result = provider.print_async(job).await;
        self.set_status(&describe(&result));
    }

    /// The page setup dialog of a provider: the preview lays the document out again.
    async fn page_setup(self: Rc<Self>, managed: bool) {
        let Some(provider) = self.provider(managed) else { return };
        let options = PageSetupOptions { initial_ticket: self.ticket(), ..PageSetupOptions::default() };
        match provider.show_page_setup_async(options).await {
            Ok(Some(ticket)) => self.set_ticket(ticket),
            Ok(None) => {}
            Err(error) => self.set_status(&format!("The page setup dialog failed: {error}")),
        }
    }

    /// Print to PDF with the managed provider, without a dialog: it asks for the file.
    async fn save_as_pdf(self: Rc<Self>) {
        let Some(provider) = self.provider(true) else { return };
        let settings = PrintSettings::new(Some(PrinterInfo::save_as_pdf()), self.ticket());
        let result = provider.print_async(PrintJob::new(JOB_NAME, self.document(), settings)).await;
        self.set_status(&describe(&result));
    }
}

impl PrintingPage {
    pub fn construct() -> Self {
        Self { base: ContentPage::construct() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.initialize_component();

        let state = Rc::new(PrintingState {
            page: this.downgrade(),
            card: this.get_control::<Border>("VisualCard"),
            preview: this.get_control::<PrintPreview>("Preview"),
            ticket_text: this.get_control::<TextBlock>("TicketText"),
            status: this.get_control::<TextBlock>("StatusText"),
            kind: RefCell::new(DocumentKind::Visual),
            document: RefCell::new(None),
        });
        state.set_ticket(PrintTicket::new());
        state.select(DocumentKind::Visual);

        let choice = this.get_control::<ComboBox>("DocumentChoice");
        {
            let (state, choice_box) = (state.clone(), choice.clone());
            choice.selection_changed(move |_, _| state.select(DocumentKind::from_index(choice_box.selected_index())));
        }
        for (name, managed) in [("PlatformPrintButton", false), ("ManagedPrintButton", true)] {
            let state = state.clone();
            this.get_control::<Button>(name).click(move |_, _| run(&state, move |state| state.print(managed)));
        }
        for (name, managed) in [("PlatformPageSetupButton", false), ("ManagedPageSetupButton", true)] {
            let state = state.clone();
            this.get_control::<Button>(name).click(move |_, _| run(&state, move |state| state.page_setup(managed)));
        }
        {
            let state = state.clone();
            this.get_control::<Button>("SavePdfButton").click(move |_, _| run(&state, PrintingState::save_as_pdf));
        }
        // The providers need the window: they are described once the page is in it.
        let (platform_info, managed_info) =
            (this.get_control::<TextBlock>("PlatformInfo"), this.get_control::<TextBlock>("ManagedInfo"));
        this.loaded(move |_, _| {
            let info = platform_info.clone();
            run(&state, move |state| state.describe_provider(false, info));
            let info = managed_info.clone();
            run(&state, move |state| state.describe_provider(true, info));
        });
        this
    }
}
