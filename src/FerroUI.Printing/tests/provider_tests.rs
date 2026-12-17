//! The print provider of a top level and the managed provider.

use super::support::{ready, FakePrintProvider, PlainDocument};
use crate::{
    IPrintProvider, IPrintProviderFactory, ManagedPrintProvider, PageSetupOptions, PrintCapabilities,
    PrintDialogOptions, PrintError, PrintJob, PrintJobResult, PrintSettings, PrintTicket, PrinterInfo,
    PrintingAppBuilderExtensions, TopLevelPrintExtensions,
};
use ferroui_base::{FerroLocator, LocatorExtensions, Ref};
use ferroui_controls::platform::ManagedSystemDialogsPreference;
use ferroui_controls::testing::{MockWindowingPlatform, TestServices, UnitTestApplication};
use ferroui_controls::{AppBuilder, Application, TopLevel, Window};
use std::cell::RefCell;
use std::rc::Rc;

fn same(a: &Rc<dyn IPrintProvider>, b: &Rc<dyn IPrintProvider>) -> bool {
    std::ptr::addr_eq(Rc::as_ptr(a), Rc::as_ptr(b))
}

fn is_managed(provider: &Rc<dyn IPrintProvider>) -> bool {
    // The managed provider is the one that cannot show a dialog yet and prints to PDF.
    provider.can_print()
        && !provider.can_show_print_dialog()
        && ready(provider.get_printers_async()).unwrap().iter().any(PrinterInfo::is_save_as_pdf)
}

struct Factory {
    provider: Rc<dyn IPrintProvider>,
    top_levels: RefCell<Vec<Ref<TopLevel>>>,
}

impl IPrintProviderFactory for Factory {
    fn create_provider(&self, top_level: &Ref<TopLevel>) -> Rc<dyn IPrintProvider> {
        self.top_levels.borrow_mut().push(top_level.clone());
        self.provider.clone()
    }
}

#[test]
fn without_a_platform_provider_a_top_level_prints_with_the_managed_provider() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let window = Window::with_impl(MockWindowingPlatform::create_window_mock());
    let provider = window.print_provider();
    assert!(is_managed(&provider));
    // Created once and kept.
    assert!(same(&provider, &window.print_provider()));
    // Each top level has its own.
    let other = Window::with_impl(MockWindowingPlatform::create_window_mock());
    assert!(!same(&provider, &other.print_provider()));
}

#[test]
fn the_provider_comes_from_the_platform_implementation() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let window_impl = MockWindowingPlatform::create_window_mock();
    let platform: Rc<dyn IPrintProvider> = FakePrintProvider::new();
    window_impl.setup_feature::<dyn IPrintProvider>(platform.clone());
    let window = Window::with_impl(window_impl.clone());

    assert!(same(&platform, &window.print_provider()));
    // Kept, whatever the platform says later.
    window_impl.remove_feature::<dyn IPrintProvider>();
    assert!(same(&platform, &window.print_provider()));
}

#[test]
fn the_managed_system_dialogs_choose_the_managed_provider() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    FerroLocator::current_mutable()
        .bind::<ManagedSystemDialogsPreference>()
        .to_constant(Rc::new(ManagedSystemDialogsPreference));
    let window_impl = MockWindowingPlatform::create_window_mock();
    window_impl.setup_feature::<dyn IPrintProvider>(FakePrintProvider::new() as Rc<dyn IPrintProvider>);
    let window = Window::with_impl(window_impl);
    assert!(is_managed(&window.print_provider()));
}

#[test]
fn a_registered_factory_takes_precedence() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let factory = Rc::new(Factory { provider: FakePrintProvider::new(), top_levels: RefCell::new(Vec::new()) });
    FerroLocator::current_mutable()
        .bind::<dyn IPrintProviderFactory>()
        .to_constant(factory.clone() as Rc<dyn IPrintProviderFactory>);
    FerroLocator::current_mutable()
        .bind::<ManagedSystemDialogsPreference>()
        .to_constant(Rc::new(ManagedSystemDialogsPreference));
    let window_impl = MockWindowingPlatform::create_window_mock();
    window_impl.setup_feature::<dyn IPrintProvider>(FakePrintProvider::new() as Rc<dyn IPrintProvider>);
    let window = Window::with_impl(window_impl);

    assert!(same(&factory.provider, &window.print_provider()));
    assert!(same(&factory.provider, &window.print_provider()));
    let top_levels = factory.top_levels.borrow();
    assert_eq!(1, top_levels.len());
    assert!(top_levels[0] == window.clone().upcast::<TopLevel>());
}

#[test]
fn use_managed_print_provider_registers_the_managed_factory_after_setup() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let builder = AppBuilder::configure::<Application>().use_managed_print_provider();
    assert!(FerroLocator::current().get_service::<dyn IPrintProviderFactory>().is_none());
    (builder.after_setup_callback())(&builder);
    assert!(FerroLocator::current().get_service::<dyn IPrintProviderFactory>().is_some());

    let window_impl = MockWindowingPlatform::create_window_mock();
    window_impl.setup_feature::<dyn IPrintProvider>(FakePrintProvider::new() as Rc<dyn IPrintProvider>);
    let window = Window::with_impl(window_impl);
    assert!(is_managed(&window.print_provider()));
}

#[test]
fn the_managed_provider_has_the_pdf_printer_and_its_capabilities() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let provider = ManagedPrintProvider::new(None);
    let printers = ready(provider.get_printers_async()).unwrap();
    assert_eq!(1, printers.len());
    assert!(printers[0].is_save_as_pdf() && printers[0].is_virtual && printers[0].is_default);
    assert_eq!(PrintCapabilities::pdf(), ready(provider.get_capabilities_async(None)).unwrap());
    assert_eq!(PrintCapabilities::pdf(), ready(provider.get_capabilities_async(Some(&printers[0]))).unwrap());
    let other = PrinterInfo::new("queue", "Office");
    assert_eq!(std::io::ErrorKind::NotFound, ready(provider.get_capabilities_async(Some(&other))).unwrap_err().kind());

    assert!(!provider.can_show_print_dialog() && !provider.can_show_page_setup());
    let error = ready(provider.show_print_dialog_async(PrintDialogOptions::new())).unwrap_err();
    assert_eq!(std::io::ErrorKind::Unsupported, error.kind());
    let error = ready(provider.show_page_setup_async(PageSetupOptions::default())).unwrap_err();
    assert_eq!(std::io::ErrorKind::Unsupported, error.kind());
}

#[test]
fn the_managed_provider_prints_to_pdf_only() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let provider = ManagedPrintProvider::new(None);
    let settings = PrintSettings::new(Some(PrinterInfo::new("queue", "Office")), PrintTicket::new());
    let job = PrintJob::new("Report", PlainDocument::new(1), settings);
    assert!(matches!(ready(provider.print_async(job)), PrintJobResult::Failed(PrintError::Printer(_))));
}

#[test]
fn the_managed_provider_without_a_top_level_or_a_file_cannot_ask_where_to_save() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let provider = ManagedPrintProvider::new(None);
    let document = PlainDocument::new(2);
    let job = PrintJob::new("Report", document.clone(), PrintSettings::default());
    let result = ready(provider.print_async(job.clone()));
    assert!(matches!(result, PrintJobResult::Failed(PrintError::NotSupported(_))), "{result:?}");
    assert_eq!(Some(result), job.result());
    assert_eq!(0, document.produced.get(), "no page is produced without a destination");

    // A top level without a save picker cannot either.
    let window = Window::with_impl(MockWindowingPlatform::create_window_mock());
    let top_level: Ref<TopLevel> = window.upcast();
    let provider = ManagedPrintProvider::new(Some(&top_level));
    let job = PrintJob::new("Report", document.clone(), PrintSettings::default());
    assert!(matches!(ready(provider.print_async(job)), PrintJobResult::Failed(PrintError::NotSupported(_))));

    // A job canceled before it starts is canceled.
    let job = PrintJob::new("Report", document, PrintSettings::default());
    job.cancel();
    assert_eq!(PrintJobResult::Canceled, ready(provider.print_async(job)));
}
