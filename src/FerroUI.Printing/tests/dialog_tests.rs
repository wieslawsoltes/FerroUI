//! The managed print and page setup dialogs: the model that edits a ticket against the
//! capabilities of a printer, the dialog control and how it is shown.

use super::preview_tests::start;
use super::support::PlainDocument;
use crate::{
    Duplexing, IPrintDocumentSource, ManagedPrintDialog, PageMediaSize, PageMediaSizeName, PageOrientation,
    PageRange, PageSetupOptions, PrintCapabilities, PrintDialogError, PrintDialogModel, PrintDialogOptions,
    PrintPageRangeMode, PrintPreview, PrintSettings, PrintTicket, PrinterInfo, DIPS_PER_MILLIMETER,
};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::{ComboBox, Control, Panel, TextBlock, Window};
use std::cell::RefCell;
use std::rc::Rc;

fn office() -> (PrinterInfo, PrintCapabilities) {
    let mut printer = PrinterInfo::new("office", "Office");
    printer.is_default = true;
    let capabilities = PrintCapabilities {
        page_media_size_capability: vec![
            PageMediaSize::new(PageMediaSizeName::NorthAmericaLetter),
            PageMediaSize::new(PageMediaSizeName::IsoA4),
        ],
        custom_page_media_size_capability: false,
        duplexing_capability: vec![Duplexing::OneSided, Duplexing::TwoSidedLongEdge],
        max_copy_count: Some(9),
        minimum_margins: Thickness::uniform(10.0),
        ..PrintCapabilities::default()
    };
    (printer, capabilities)
}

fn pdf() -> (PrinterInfo, PrintCapabilities) {
    (PrinterInfo::save_as_pdf(), PrintCapabilities::pdf())
}

#[test]
fn the_dialog_starts_with_the_printer_of_the_settings_or_the_default_one() {
    let model = PrintDialogModel::new(vec![pdf(), office()], &PrintDialogOptions::new());
    assert_eq!("office", model.selected_printer().unwrap().id, "the default printer");

    let settings = PrintSettings::new(Some(PrinterInfo::save_as_pdf()), PrintTicket::new());
    let model = PrintDialogModel::new(vec![pdf(), office()], &PrintDialogOptions::new().with_initial_settings(settings));
    assert_eq!(0, model.selected_printer_index());

    let empty = PrintDialogModel::new(Vec::new(), &PrintDialogOptions::new());
    assert_eq!(Err(PrintDialogError::NoPrinter), empty.settings().map(|_| ()));
}

#[test]
fn the_ticket_stays_valid_for_the_chosen_printer() {
    let mut ticket = PrintTicket::new().with_page_media_size(PageMediaSize::from_millimeters(100.0, 150.0));
    ticket.duplexing = Duplexing::TwoSidedShortEdge;
    let options = PrintDialogOptions::new().with_initial_settings(PrintSettings::new(None, ticket));
    let mut model = PrintDialogModel::new(vec![pdf(), office()], &options);

    // The office printer takes neither the custom size nor short-edge duplexing.
    assert_eq!(Some(PageMediaSizeName::NorthAmericaLetter), model.ticket().page_media_size.name);
    assert_eq!(Duplexing::OneSided, model.ticket().duplexing);
    assert_eq!(vec![Duplexing::OneSided, Duplexing::TwoSidedLongEdge], model.duplexing_choices());
    assert_eq!(2, model.media_choices().len());

    model.set_copy_count(50);
    assert_eq!(9, model.ticket().copy_count);
    model.set_margin_millimeters(1.0);
    assert!((model.ticket().page_margins.left - 10.0).abs() < 1e-9, "the unprintable border is the least");
    model.set_margin_millimeters(20.0);
    assert!((model.margin_millimeters() - 20.0).abs() < 0.05);
    assert!((model.ticket().page_margins.top - 20.0 * DIPS_PER_MILLIMETER).abs() < 1e-9);

    model.set_page_orientation(PageOrientation::Landscape);
    model.select_printer(0);
    assert_eq!(PageOrientation::Landscape, model.ticket().page_orientation);
    assert!(model.media_choices().len() > 20, "the PDF printer takes every size");
}

#[test]
fn the_pages_are_all_the_current_one_or_a_range() {
    let options = PrintDialogOptions { page_count: Some(10), current_page: Some(4), ..PrintDialogOptions::new() };
    let mut model = PrintDialogModel::new(vec![pdf()], &options);
    assert_eq!(PrintPageRangeMode::AllPages, model.range_mode());
    assert_eq!(Ok(Vec::new()), model.page_ranges());

    model.set_range_mode(PrintPageRangeMode::CurrentPage);
    assert_eq!(Ok(vec![PageRange::single(4)]), model.page_ranges());

    model.set_custom_range("2-3, 9-");
    assert_eq!(PrintPageRangeMode::CustomRange, model.range_mode());
    let settings = model.settings().unwrap();
    assert_eq!(vec![PageRange::new(2, 3), PageRange::from_page(9)], settings.ticket.page_ranges);
    assert!(settings.printer.unwrap().is_save_as_pdf());

    model.set_custom_range("2-x");
    assert_eq!(Err(PrintDialogError::InvalidPageRange("2-x".to_string())), model.page_ranges());
    model.set_custom_range("12");
    assert_eq!(Err(PrintDialogError::PageOutOfRange { page: 12, page_count: 10 }), model.page_ranges());

    // Without a current page the choice is not offered.
    let mut model = PrintDialogModel::new(vec![pdf()], &PrintDialogOptions::new());
    model.set_range_mode(PrintPageRangeMode::CurrentPage);
    assert_eq!(PrintPageRangeMode::AllPages, model.range_mode());

    // Initial ranges start as a custom range.
    let ticket = PrintTicket::new().with_page_ranges(vec![PageRange::new(1, 2)]);
    let model = PrintDialogModel::new(vec![pdf()], &PrintDialogOptions::new().with_initial_settings(PrintSettings::new(None, ticket)));
    assert_eq!("1-2", model.custom_range());
}

#[test]
fn page_setup_edits_the_page_alone() {
    let options = PageSetupOptions { initial_ticket: PrintTicket::new().with_page_ranges(vec![PageRange::single(3)]), ..Default::default() };
    let mut model = PrintDialogModel::page_setup(office(), &options);
    assert!(model.is_page_setup());
    model.set_page_orientation(PageOrientation::Landscape);
    let ticket = model.settings().unwrap().ticket;
    assert_eq!(PageOrientation::Landscape, ticket.page_orientation);
    assert_eq!(vec![PageRange::single(3)], ticket.page_ranges, "the ranges of the ticket are kept");
}

fn hosted(dialog: &Ref<ManagedPrintDialog>) -> Ref<Window> {
    let window = Window::new();
    window.set_width(960.0);
    window.set_height(680.0);
    window.set_content(Some(Control::boxed(dialog)));
    window.show();
    window.update_layout();
    window
}

fn options_panel(dialog: &Ref<ManagedPrintDialog>) -> Ref<Panel> {
    dialog
        .get_visual_descendants()
        .filter(|visual| visual.name().as_deref() == Some("PART_Options"))
        .find_map(|visual| visual.cast::<Panel>())
        .expect("the options panel")
}

fn document(pages: usize) -> Rc<dyn IPrintDocumentSource> {
    PlainDocument::new(pages)
}

#[test]
fn the_dialog_shows_the_options_of_the_printer_and_a_preview() {
    let _app = start();
    let options = PrintDialogOptions { page_count: Some(3), ..PrintDialogOptions::new() };
    let model = PrintDialogModel::new(vec![pdf(), office()], &options);
    let dialog = ManagedPrintDialog::with_model(model, Some(document(3)));
    let _window = hosted(&dialog);

    assert_eq!("Print", dialog.title());
    let preview = dialog.get_visual_descendants().find_map(|visual| visual.cast::<PrintPreview>()).expect("a preview");
    assert_eq!(3, preview.page_count());

    // The first option is the printer; choosing the PDF printer offers its choices.
    let combos: Vec<Ref<ComboBox>> =
        options_panel(&dialog).get_visual_descendants().filter_map(|visual| visual.cast::<ComboBox>()).collect();
    assert!(combos.len() >= 4, "printer, pages, orientation, paper size and more");
    combos[0].set_selected_index(0);
    assert!(dialog.model().selected_printer().unwrap().is_save_as_pdf());

    // A landscape ticket reaches the preview.
    dialog.edit(|model| model.set_page_orientation(PageOrientation::Landscape));
    assert_eq!(PageOrientation::Landscape, preview.print_ticket().page_orientation);
}

#[test]
fn the_dialog_completes_with_the_settings_or_shows_why_it_cannot() {
    let _app = start();
    let options = PrintDialogOptions { page_count: Some(3), ..PrintDialogOptions::new() };
    let dialog = ManagedPrintDialog::with_model(PrintDialogModel::new(vec![pdf()], &options), Some(document(3)));
    let _window = hosted(&dialog);
    let results = Rc::new(RefCell::new(Vec::new()));
    let log = results.clone();
    let _subscription = dialog.completed(move |settings| log.borrow_mut().push(settings.cloned()));

    dialog.edit(|model| model.set_custom_range("7"));
    dialog.accept();
    assert!(results.borrow().is_empty(), "an invalid range does not complete the dialog");
    let error = dialog
        .get_visual_descendants()
        .filter(|visual| visual.name().as_deref() == Some("PART_ErrorText"))
        .find_map(|visual| visual.cast::<TextBlock>())
        .expect("the error text");
    assert!(error.is_visible());
    assert_eq!(Some("Page 7 is past the end of the document (3 pages)".to_string()), error.text());

    dialog.edit(|model| model.set_custom_range("2"));
    assert!(!error.is_visible());
    dialog.accept();
    dialog.cancel();
    let results = results.borrow();
    assert_eq!(1, results.len(), "a dialog completes once");
    assert_eq!(vec![PageRange::single(2)], results[0].as_ref().unwrap().ticket.page_ranges);
}

#[test]
fn the_page_setup_dialog_offers_the_page_alone() {
    let _app = start();
    let dialog = ManagedPrintDialog::with_model(PrintDialogModel::page_setup(office(), &PageSetupOptions::default()), None);
    let _window = hosted(&dialog);
    assert_eq!("Page setup", dialog.title());
    let combos = options_panel(&dialog).get_visual_descendants().filter_map(|visual| visual.cast::<ComboBox>()).count();
    assert_eq!(2, combos, "orientation and paper size");
}

#[test]
fn a_dialog_shown_in_a_window_answers_when_it_completes() {
    let _app = start();
    let dialog = ManagedPrintDialog::with_model(PrintDialogModel::new(vec![pdf()], &PrintDialogOptions::new()), None);
    let result = Rc::new(RefCell::new(None));
    let sink = result.clone();
    let shown = dialog.clone();
    Dispatcher::ui_thread().spawn_local(async move {
        *sink.borrow_mut() = Some(crate::dialog_host::show_print_dialog(None, shown).await);
    });
    Dispatcher::ui_thread().run_jobs(None);
    assert!(result.borrow().is_none(), "the dialog is open");
    assert!(dialog.is_attached_to_visual_tree(), "in a window");

    dialog.accept();
    Dispatcher::ui_thread().run_jobs(None);
    let answer = result.borrow_mut().take().expect("answered").expect("no error");
    assert!(answer.expect("accepted").printer.unwrap().is_save_as_pdf());
}

#[test]
fn every_string_has_a_default() {
    for (key, text) in crate::MANAGED_PRINT_DIALOG_STRINGS {
        assert!(key.starts_with("StringManagedPrintDialog") && !text.is_empty(), "{key}");
    }
}
