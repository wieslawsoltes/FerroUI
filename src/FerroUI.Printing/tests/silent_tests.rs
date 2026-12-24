//! Silent printing, saved tickets and settings, and print to file.

use super::raster_tests::register_test_graphics;
use super::spooler_tests::FakeSpooler;
use super::support::{ready, MemoryFile, MemoryFolder, PlainDocument};
use super::xps_tests::unzip;
use crate::{
    print_to_file, Collation, Duplexing, IPrintDocumentSource, IPrintProvider, ManagedPrintProvider, OutputColor,
    PageMediaSize, PageMediaSizeName, PageOrientation, PageRange, PageResolution, PageScaling, PrintError,
    PrintFileFormat, PrintJob, PrintJobResult, PrintSettings, PrintTicket, PrinterInfo, PageRasterizer,
    SAVE_AS_PNG_PRINTER_ID, SAVE_AS_XPS_PRINTER_ID,
};
use ferroui_base::Thickness;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use std::cell::RefCell;
use std::rc::Rc;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}

fn full_ticket() -> PrintTicket {
    let mut ticket = PrintTicket::new()
        .with_page_media_size(PageMediaSizeName::NorthAmericaLegal)
        .with_page_orientation(PageOrientation::ReverseLandscape)
        .with_copy_count(4)
        .with_page_margins(Thickness::new(10.0, 20.0, 30.0, 40.0))
        .with_page_ranges(vec![PageRange::new(2, 5), PageRange::from_page(9)])
        .with_page_scaling(PageScaling::Custom(80.0));
    ticket.collation = Collation::Uncollated;
    ticket.duplexing = Duplexing::TwoSidedShortEdge;
    ticket.output_color = OutputColor::Monochrome;
    ticket.page_resolution = PageResolution::new(300, 600);
    ticket.pages_per_sheet = 4;
    ticket
}

#[test]
fn a_ticket_saves_and_loads_in_the_print_schema() {
    let ticket = full_ticket();
    let loaded = PrintTicket::from_print_schema(&ticket.to_print_schema()).unwrap();
    assert_eq!(ticket.page_media_size.name, loaded.page_media_size.name);
    assert!(ticket.page_media_size.same_size(&loaded.page_media_size));
    let margins = loaded.page_margins;
    assert!(close(10.0, margins.left) && close(20.0, margins.top) && close(30.0, margins.right) && close(40.0, margins.bottom));
    let mut expected = ticket.clone();
    expected.page_media_size = loaded.page_media_size;
    expected.page_margins = loaded.page_margins;
    assert_eq!(expected, loaded);

    // A custom size, and the defaults.
    let custom = PrintTicket::new().with_page_media_size(PageMediaSize::from_millimeters(100.0, 150.0));
    let loaded = PrintTicket::from_print_schema(&custom.to_print_schema()).unwrap();
    assert!(loaded.page_media_size.same_size(&custom.page_media_size));
    assert_eq!(None, loaded.page_media_size.name);
    let default = PrintTicket::from_print_schema(&PrintTicket::new().to_print_schema()).unwrap();
    assert_eq!(PrintTicket::new().copy_count, default.copy_count);
}

#[test]
fn a_ticket_of_windows_is_read_whatever_its_prefixes() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<ns0000:PrintTicket xmlns:ns0000="http://schemas.microsoft.com/windows/2003/08/printing/printschemaframework" xmlns:ns0001="http://schemas.microsoft.com/windows/2003/08/printing/printschemakeywords" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:xsd="http://www.w3.org/2001/XMLSchema" version="1">
  <ns0000:Feature name="ns0001:PageMediaSize">
    <ns0000:Option name="ns0001:ISOA3">
      <ns0000:ScoredProperty name="ns0001:MediaSizeWidth"><ns0000:Value xsi:type="xsd:integer">297000</ns0000:Value></ns0000:ScoredProperty>
      <ns0000:ScoredProperty name="ns0001:MediaSizeHeight"><ns0000:Value xsi:type="xsd:integer">420000</ns0000:Value></ns0000:ScoredProperty>
    </ns0000:Option>
  </ns0000:Feature>
  <ns0000:Feature name="ns0001:PageOrientation"><ns0000:Option name="ns0001:Landscape" /></ns0000:Feature>
  <ns0000:Feature name="ns0001:DocumentDuplex"><ns0000:Option name="ns0001:TwoSidedLongEdge" /></ns0000:Feature>
  <ns0000:Feature name="ns0001:PageOutputColor"><ns0000:Option name="ns0001:Grayscale" /></ns0000:Feature>
  <ns0000:ParameterInit name="ns0001:JobCopiesAllDocuments"><ns0000:Value xsi:type="xsd:integer">2</ns0000:Value></ns0000:ParameterInit>
  <!-- A feature FerroUI has no setting for. -->
  <ns0000:Feature name="ns0001:JobInputBin"><ns0000:Option name="ns0001:AutoSelect" /></ns0000:Feature>
</ns0000:PrintTicket>"#;
    let ticket = PrintTicket::from_print_schema(xml).unwrap();
    assert_eq!(Some(PageMediaSizeName::IsoA3), ticket.page_media_size.name);
    assert_eq!(PageOrientation::Landscape, ticket.page_orientation);
    assert_eq!(Duplexing::TwoSidedLongEdge, ticket.duplexing);
    assert_eq!(OutputColor::Grayscale, ticket.output_color);
    assert_eq!(2, ticket.copy_count);
    assert_eq!(PrintTicket::new().page_margins, ticket.page_margins, "FerroUI's own settings keep their defaults");
}

#[test]
fn a_document_that_is_not_a_ticket_is_refused() {
    assert!(PrintTicket::from_print_schema("<psf:PrintTicket><psf:Feature name=\"a\">").is_err());
    assert!(PrintTicket::from_print_schema("<other />").is_err());
    assert!(PrintTicket::from_print_schema("<psf:PrintTicket").is_err());
    let custom = "<psf:PrintTicket><psf:Feature name=\"psk:PageMediaSize\"><psf:Option name=\"psk:Mystery\" /></psf:Feature></psf:PrintTicket>";
    assert!(PrintTicket::from_print_schema(custom).is_err(), "a size without dimensions");
}

#[test]
fn settings_save_the_printer_with_the_ticket() {
    let settings = PrintSettings::new(Some(PrinterInfo::new("ipp://localhost/printers/A&B", "A & B")), full_ticket());
    let loaded = PrintSettings::from_print_schema(&settings.to_print_schema()).unwrap();
    let printer = loaded.printer.unwrap();
    assert_eq!("ipp://localhost/printers/A&B", printer.id);
    assert_eq!("A & B", printer.display_name);
    assert_eq!(4, loaded.ticket.copy_count);

    let without = PrintSettings::from_print_schema(&PrintSettings::default().to_print_schema()).unwrap();
    assert!(without.printer.is_none());
}

#[test]
fn a_job_prints_silently_on_a_printer_named_in_its_settings() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let spooler = Rc::new(FakeSpooler { printed: RefCell::new(Vec::new()) });
    let provider = ManagedPrintProvider::with_spooler(None, Some(spooler.clone()));
    let settings = PrintSettings::for_printer_named("office", PrintTicket::new().with_copy_count(2));
    let job = PrintJob::new("Saved", PlainDocument::new(2), settings);
    assert_eq!(PrintJobResult::Submitted { page_count: 2 }, ready(provider.print_async(job)));
    assert_eq!("office", spooler.printed.borrow()[0].0);

    // By the name a dialog shows, whatever its case.
    let settings = PrintSettings::for_printer_named("OFFICE", PrintTicket::new());
    let job = PrintJob::new("Saved", PlainDocument::new(1), settings);
    assert!(ready(provider.print_async(job)).is_submitted());
}

#[test]
fn the_file_printers_write_xps_and_images() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let provider = ManagedPrintProvider::with_spooler(None, None);

    let file = MemoryFile::new("report.xps");
    let settings = PrintSettings::new(Some(PrinterInfo::save_as_xps()), PrintTicket::new()).with_output_file(file.clone());
    let job = PrintJob::new("Report", PlainDocument::new(2), settings);
    assert_eq!(PrintJobResult::Submitted { page_count: 2 }, ready(provider.print_async(job)));
    let entries = unzip(&file.bytes.borrow());
    assert!(entries.contains_key("Documents/1/Pages/2.fpage"));
    assert!(entries.contains_key("Metadata/Job_PT.xml"));

    // Images need the GPU: without a device the job fails, nothing drawn on the CPU.
    let folder = MemoryFolder::new();
    let mut ticket = PrintTicket::new().with_page_media_size(PageMediaSize::custom(96.0, 48.0));
    ticket.page_resolution = PageResolution::uniform(96);
    let settings = PrintSettings::new(Some(PrinterInfo::new(SAVE_AS_PNG_PRINTER_ID, "Save as images")), ticket.clone())
        .with_output_folder(folder.clone());
    let job = PrintJob::new("Report", PlainDocument::new(2), settings.clone());
    assert_eq!(PrintJobResult::Failed(PrintError::NoGpuDevice), ready(provider.print_async(job)));

    register_test_graphics();
    let job = PrintJob::new("Report", PlainDocument::new(2), settings);
    assert_eq!(PrintJobResult::Submitted { page_count: 2 }, ready(provider.print_async(job)));
    let files = folder.files.borrow();
    assert_eq!(vec!["Report 1.png", "Report 2.png"], files.iter().map(|file| file.name.as_str()).collect::<Vec<_>>());
    assert!(files[0].bytes.borrow().starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(SAVE_AS_XPS_PRINTER_ID, PrinterInfo::save_as_xps().id);
}

#[test]
fn print_to_file_works_without_a_dialog() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let document: Rc<dyn IPrintDocumentSource> = PlainDocument::new(3);
    let ticket = PrintTicket::new().with_page_ranges(vec![PageRange::new(1, 2)]);
    let pdf = print_to_file(document.clone(), &ticket, PrintFileFormat::Pdf, &PageRasterizer::new()).unwrap();
    assert_eq!(1, pdf.len());
    assert_eq!(2, super::pdf_reader::PdfFile::parse(pdf[0].clone()).pages().len());
    let xps = print_to_file(document.clone(), &ticket, PrintFileFormat::Xps, &PageRasterizer::new()).unwrap();
    assert!(unzip(&xps[0]).contains_key("Documents/1/Pages/2.fpage"));
    assert_eq!(
        Err(PrintError::NoGpuDevice),
        print_to_file(document.clone(), &ticket, PrintFileFormat::Png, &PageRasterizer::new())
    );
    register_test_graphics();
    let mut small = ticket.with_page_media_size(PageMediaSize::custom(96.0, 96.0));
    small.page_resolution = PageResolution::uniform(96);
    let images = print_to_file(document, &small, PrintFileFormat::Png, &PageRasterizer::new()).unwrap();
    assert_eq!(2, images.len());
}
