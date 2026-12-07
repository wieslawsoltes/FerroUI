//! Managed spooling: the provider with a spooler, and the mappings of the Windows spooler.

use super::support::{ready, PlainDocument};
use crate::windows_mapping::{
    capabilities_of, devmode_settings, media_of_paper, minimum_margins, paper_of_media, printer_status, DeviceReport,
    DM_PAPERLENGTH, DM_PAPERSIZE,
};
use crate::{
    Duplexing, IPrintProvider, IPrintSpooler, ManagedPrintProvider, OutputColor, PageBand, PageMediaSize,
    PageMediaSizeName, PageOrientation, PageRasterizer, PrintCapabilities, PrintError, PrintJob, PrintJobResult,
    PrintSettings, PrintTicket, PrinterInfo, PrinterStatus, BandRect,
};
use ferroui_base::platform::{AlphaFormat, PixelFormats};
use ferroui_base::Thickness;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use std::cell::RefCell;
use std::io;
use std::rc::Rc;

/// A spooler with one printer that takes Letter and A4, and records what it prints.
pub(crate) struct FakeSpooler {
    pub(crate) printed: RefCell<Vec<(String, PrintTicket, usize)>>,
}

impl IPrintSpooler for FakeSpooler {
    fn printers(&self) -> io::Result<Vec<PrinterInfo>> {
        let mut office = PrinterInfo::new("office", "Office");
        office.is_default = true;
        Ok(vec![office])
    }

    fn capabilities(&self, printer: &PrinterInfo) -> io::Result<PrintCapabilities> {
        if printer.id != "office" {
            return Err(io::Error::new(io::ErrorKind::NotFound, "no such printer"));
        }
        Ok(PrintCapabilities {
            page_media_size_capability: vec![
                PageMediaSize::new(PageMediaSizeName::NorthAmericaLetter),
                PageMediaSize::new(PageMediaSizeName::IsoA4),
            ],
            custom_page_media_size_capability: false,
            ..PrintCapabilities::default()
        })
    }

    fn print(&self, job: &PrintJob, printer: &PrinterInfo, ticket: &PrintTicket, _rasterizer: &PageRasterizer) -> PrintJobResult {
        match job.spool_pages(ticket, |_, _| Ok(())) {
            Ok(count) => {
                self.printed.borrow_mut().push((printer.id.clone(), ticket.clone(), count));
                PrintJobResult::Submitted { page_count: count }
            }
            Err(result) => result,
        }
    }
}

#[test]
fn the_managed_provider_prints_to_the_printers_of_its_spooler() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let spooler = Rc::new(FakeSpooler { printed: RefCell::new(Vec::new()) });
    let provider = ManagedPrintProvider::with_spooler(None, Some(spooler.clone()));

    let printers = ready(provider.get_printers_async()).unwrap();
    assert_eq!(
        vec!["ferroui:save-as-pdf", "ferroui:save-as-xps", "ferroui:save-as-png", "office"],
        printers.iter().map(|p| p.id.as_str()).collect::<Vec<_>>()
    );
    assert!(!printers[0].is_default && printers[3].is_default, "the spooler's default printer is the default");
    let capabilities = ready(provider.get_capabilities_async(None)).unwrap();
    assert_eq!(2, capabilities.page_media_size_capability.len(), "the default printer's");

    // A job without a printer goes to the default printer, its ticket made valid for it.
    let ticket = PrintTicket::new().with_page_media_size(PageMediaSizeName::IsoA3);
    let job = PrintJob::new("Report", PlainDocument::new(3), PrintSettings::new(None, ticket));
    assert_eq!(PrintJobResult::Submitted { page_count: 3 }, ready(provider.print_async(job.clone())));
    let printed = spooler.printed.borrow();
    assert_eq!("office", printed[0].0);
    assert_eq!(Some(PageMediaSizeName::IsoA4), printed[0].1.page_media_size.name, "A3 is nearest to A4");
    assert_eq!(Some("office".to_string()), job.settings().printer.map(|p| p.id));
    drop(printed);

    // A printer the spooler does not know fails.
    let unknown = PrintSettings::new(Some(PrinterInfo::new("gone", "Gone")), PrintTicket::new());
    let job = PrintJob::new("Report", PlainDocument::new(1), unknown);
    assert!(matches!(ready(provider.print_async(job)), PrintJobResult::Failed(PrintError::Printer(_))));
}

#[test]
fn paper_ids_map_to_media_sizes_and_back() {
    assert_eq!(Some(PageMediaSizeName::IsoA4), media_of_paper(9));
    assert_eq!(Some(PageMediaSizeName::NorthAmericaLetter), media_of_paper(1));
    assert_eq!(None, media_of_paper(999));
    for id in [1, 3, 5, 6, 7, 8, 9, 11, 12, 13, 20, 27, 28, 30, 31, 34, 42, 66, 70] {
        assert_eq!(Some(id), paper_of_media(media_of_paper(id).unwrap()), "{id}");
    }
}

#[test]
fn a_ticket_becomes_the_fields_of_a_devmode() {
    let mut ticket = PrintTicket::new()
        .with_page_media_size(PageMediaSizeName::IsoA4)
        .with_page_orientation(PageOrientation::Landscape)
        .with_copy_count(3);
    ticket.duplexing = Duplexing::TwoSidedShortEdge;
    ticket.output_color = OutputColor::Monochrome;
    let settings = devmode_settings(&ticket);
    assert_eq!((2, 9, 3, 1, 3, 1, 600), (
        settings.orientation,
        settings.paper_size,
        settings.copies,
        settings.collate,
        settings.duplex,
        settings.color,
        settings.print_quality
    ));
    assert_ne!(0, settings.fields & DM_PAPERSIZE);

    let custom = devmode_settings(&PrintTicket::new().with_page_media_size(PageMediaSize::from_millimeters(100.0, 150.0)));
    assert_ne!(0, custom.fields & DM_PAPERLENGTH);
    assert_eq!((1000, 1500), (custom.paper_width, custom.paper_length));
}

#[test]
fn a_device_report_becomes_capabilities() {
    let report = DeviceReport {
        papers: vec![(9, (2100, 2970)), (1, (2159, 2794)), (256, (1000, 1500)), (9, (2100, 2970))],
        landscape: true,
        duplex: true,
        color: false,
        max_copies: 99,
        collate: true,
        resolutions: vec![(600, 600), (1200, 1200)],
        minimum_margins: Thickness::uniform(16.0),
    };
    let capabilities = capabilities_of(&report);
    assert_eq!(3, capabilities.page_media_size_capability.len(), "the custom paper is kept, the repeated one once");
    assert_eq!(vec![PageOrientation::Portrait, PageOrientation::Landscape], capabilities.page_orientation_capability);
    assert_eq!(3, capabilities.duplexing_capability.len());
    assert_eq!(vec![OutputColor::Grayscale], capabilities.output_color_capability);
    assert_eq!(Some(99), capabilities.max_copy_count);
    assert_eq!(2, capabilities.page_resolution_capability.len());

    // 0.25 inch at 600 DPI is 24 DIPs.
    let margins = minimum_margins((150, 150), (5100, 6600), (4800, 6300), (600, 600));
    assert_eq!(Thickness::uniform(24.0), margins);
    assert_eq!(Thickness::uniform(0.0), minimum_margins((1, 1), (1, 1), (1, 1), (0, 0)));
}

#[test]
fn printer_status_bits_become_a_state() {
    assert_eq!(PrinterStatus::Idle, printer_status(0));
    assert_eq!(PrinterStatus::Paused, printer_status(0x1));
    assert_eq!(PrinterStatus::Error, printer_status(0x10));
    assert_eq!(PrinterStatus::Offline, printer_status(0x80 | 0x2));
    assert_eq!(PrinterStatus::Printing, printer_status(0x400));
}

#[test]
fn a_band_converts_to_device_pixels() {
    let pixels = [1u8, 2, 3, 255, 4, 5, 6, 255, 0, 0, 0, 0];
    let band = PageBand {
        rect: BandRect { x: 0, y: 0, width: 2, height: 1 },
        row_bytes: 12,
        format: PixelFormats::RGBA8888,
        alpha_format: AlphaFormat::Premul,
        pixels: &pixels,
    };
    assert_eq!(vec![3, 2, 1, 255, 6, 5, 4, 255], band.to_bgra());
    assert_eq!(vec![1, 2, 3, 4, 5, 6], band.to_rgb());
}
