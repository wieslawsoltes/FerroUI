//! `PrintCapabilities` and the validation of tickets.

use crate::{
    ConflictStatus, Duplexing, OutputColor, PageMediaSize, PageMediaSizeName, PageOrientation, PageRange,
    PageResolution, PrintCapabilities, PrintTicket, PrintTicketSetting,
};
use ferroui_base::Thickness;

fn office_printer() -> PrintCapabilities {
    PrintCapabilities {
        page_media_size_capability: vec![
            PageMediaSize::new(PageMediaSizeName::NorthAmericaLetter),
            PageMediaSize::new(PageMediaSizeName::NorthAmericaLegal),
            PageMediaSize::new(PageMediaSizeName::IsoA4),
        ],
        custom_page_media_size_capability: false,
        page_orientation_capability: vec![PageOrientation::Portrait, PageOrientation::Landscape],
        duplexing_capability: vec![Duplexing::OneSided, Duplexing::TwoSidedLongEdge],
        output_color_capability: vec![OutputColor::Monochrome],
        page_resolution_capability: vec![PageResolution::uniform(300), PageResolution::uniform(1200)],
        pages_per_sheet_capability: vec![1, 2, 4],
        max_copy_count: Some(99),
        minimum_margins: Thickness::new(12.0, 13.0, 14.0, 15.0),
        ..PrintCapabilities::default()
    }
}

#[test]
fn a_ticket_the_printer_can_do_is_kept() {
    let ticket = PrintTicket::new().with_page_margins(Thickness::uniform(48.0));
    let mut capabilities = office_printer();
    capabilities.output_color_capability.push(ticket.output_color);
    capabilities.page_resolution_capability.push(ticket.page_resolution);
    let result = capabilities.validate(&ticket);
    assert_eq!(ConflictStatus::NoConflict, result.conflict_status);
    assert!(result.changed_settings.is_empty());
    assert_eq!(ticket, result.validated_print_ticket);
}

#[test]
fn the_pdf_printer_takes_the_default_ticket_and_custom_sizes() {
    let ticket = PrintTicket::new().with_page_media_size(PageMediaSize::from_millimeters(100.0, 150.0));
    let result = PrintCapabilities::pdf().validate(&ticket);
    assert_eq!(ConflictStatus::NoConflict, result.conflict_status, "{:?}", result.changed_settings);
    assert_eq!(PrintCapabilities::pdf().validate(&PrintTicket::new()).conflict_status, ConflictStatus::NoConflict);
}

#[test]
fn settings_the_printer_cannot_do_become_the_nearest_it_can() {
    let mut ticket = PrintTicket::new()
        .with_page_media_size(PageMediaSizeName::IsoA3)
        .with_page_orientation(PageOrientation::ReverseLandscape)
        .with_copy_count(500)
        .with_page_margins(Thickness::new(0.0, 48.0, f64::NAN, -5.0))
        .with_page_ranges(vec![PageRange::new(1, 2), PageRange { page_from: 0, page_to: Some(3) }, PageRange { page_from: 5, page_to: Some(4) }]);
    ticket.duplexing = Duplexing::TwoSidedShortEdge;
    ticket.output_color = OutputColor::Grayscale;
    ticket.page_resolution = PageResolution::uniform(1000);
    ticket.pages_per_sheet = 16;

    let result = office_printer().validate(&ticket);
    let validated = result.validated_print_ticket;
    assert_eq!(ConflictStatus::ConflictResolved, result.conflict_status);
    // A3 is nearest to Legal by area among the sizes of the printer.
    assert_eq!(Some(PageMediaSizeName::NorthAmericaLegal), validated.page_media_size.name);
    assert_eq!(PageOrientation::Portrait, validated.page_orientation);
    assert_eq!(Duplexing::OneSided, validated.duplexing);
    // Grayscale falls back to monochrome.
    assert_eq!(OutputColor::Monochrome, validated.output_color);
    assert_eq!(PageResolution::uniform(1200), validated.page_resolution);
    assert_eq!(1, validated.pages_per_sheet);
    assert_eq!(99, validated.copy_count);
    assert_eq!(Thickness::new(12.0, 48.0, 14.0, 15.0), validated.page_margins);
    assert_eq!(vec![PageRange::new(1, 2)], validated.page_ranges);
    for setting in [
        PrintTicketSetting::PageMediaSize,
        PrintTicketSetting::PageOrientation,
        PrintTicketSetting::Duplexing,
        PrintTicketSetting::OutputColor,
        PrintTicketSetting::PageResolution,
        PrintTicketSetting::PagesPerSheet,
        PrintTicketSetting::CopyCount,
        PrintTicketSetting::PageMargins,
        PrintTicketSetting::PageRanges,
    ] {
        assert!(result.changed_settings.contains(&setting), "{setting:?}");
    }
}

#[test]
fn the_unprintable_border_turns_with_the_content() {
    let capabilities = office_printer();
    let landscape = capabilities.oriented_minimum_margins(PageOrientation::Landscape);
    assert_eq!(Thickness::new(13.0, 14.0, 15.0, 12.0), landscape);
    let ticket = PrintTicket::new()
        .with_page_media_size(PageMediaSizeName::NorthAmericaLetter)
        .with_page_orientation(PageOrientation::Landscape)
        .with_page_margins(Thickness::uniform(0.0));
    assert_eq!(landscape, capabilities.validate(&ticket).validated_print_ticket.page_margins);
}

#[test]
fn capabilities_that_report_nothing_fix_only_impossible_values() {
    let mut ticket = PrintTicket::new().with_copy_count(0);
    ticket.duplexing = Duplexing::TwoSidedLongEdge;
    let result = PrintCapabilities::default().validate(&ticket);
    assert_eq!(1, result.validated_print_ticket.copy_count);
    assert_eq!(Duplexing::TwoSidedLongEdge, result.validated_print_ticket.duplexing);
    assert_eq!(vec![PrintTicketSetting::CopyCount], result.changed_settings);
}
