//! `PrintTicket` and its parts.

use crate::{
    Collation, PageMediaSize, PageMediaSizeName, PageOrientation, PageRange, PageScaling, PrintTicket, DIPS_PER_INCH,
};
use ferroui_base::{Rect, Size, Thickness};

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn standard_sizes_are_in_dips() {
    let a4 = PageMediaSizeName::IsoA4.size();
    assert!(close(a4.width, 210.0 / 25.4 * 96.0), "{a4:?}");
    assert!(close(a4.height, 297.0 / 25.4 * 96.0), "{a4:?}");
    assert_eq!(Size::new(816.0, 1056.0), PageMediaSizeName::NorthAmericaLetter.size());
    assert_eq!(Size::new(816.0, 1344.0), PageMediaSizeName::NorthAmericaLegal.size());
}

#[test]
fn every_standard_name_has_a_pwg_name_that_finds_it_again() {
    for &name in PageMediaSizeName::all() {
        assert_eq!(Some(name), PageMediaSizeName::from_pwg_name(name.pwg_name()), "{name:?}");
        let size = name.size();
        assert!(size.width > 0.0 && size.width <= size.height, "{name:?} is portrait");
    }
    assert_eq!(Some(PageMediaSizeName::IsoA4), PageMediaSizeName::from_pwg_name("ISO_A4_210X297MM"));
    assert_eq!(None, PageMediaSizeName::from_pwg_name("iso_a4"));
}

#[test]
fn a_custom_size_of_a_standard_size_gets_its_name() {
    assert_eq!(Some(PageMediaSizeName::IsoA4), PageMediaSize::from_millimeters(210.2, 296.8).name);
    // Either orientation.
    assert_eq!(Some(PageMediaSizeName::NorthAmericaLetter), PageMediaSize::custom(1056.0, 816.0).name);
    let custom = PageMediaSize::from_millimeters(100.0, 150.0);
    assert_eq!(None, custom.name);
    assert_eq!("custom_100x150mm_100x150mm", custom.pwg_name());
    assert_eq!("100 x 150 mm", custom.display_name());
    assert_eq!("iso_a4_210x297mm", PageMediaSize::default().pwg_name());
}

#[test]
fn landscape_turns_the_page_and_the_margins_make_the_printable_area() {
    let ticket = PrintTicket::new()
        .with_page_media_size(PageMediaSizeName::NorthAmericaLetter)
        .with_page_margins(Thickness::new(10.0, 20.0, 30.0, 40.0));
    assert_eq!(Size::new(816.0, 1056.0), ticket.page_size());
    assert_eq!(Rect::new(10.0, 20.0, 776.0, 996.0), ticket.printable_area());

    let landscape = ticket.clone().with_page_orientation(PageOrientation::Landscape);
    assert_eq!(Size::new(1056.0, 816.0), landscape.page_size());
    assert_eq!(Rect::new(10.0, 20.0, 1016.0, 756.0), landscape.printable_area());

    // Margins that leave no room give an empty area.
    let full = ticket.with_page_margins(Thickness::uniform(600.0));
    assert_eq!(0.0, full.printable_area().width);
    assert_eq!(0.0, full.printable_area().height);
}

#[test]
fn the_pixel_size_follows_the_resolution() {
    let mut ticket = PrintTicket::new().with_page_media_size(PageMediaSizeName::NorthAmericaLetter);
    ticket.page_resolution = crate::PageResolution::uniform(600);
    assert_eq!((5100, 6600), ticket.page_pixel_size());
    ticket.page_resolution = crate::PageResolution::new(300, 1200);
    assert_eq!((2550, 13200), ticket.page_pixel_size());
}

#[test]
fn page_ranges_parse_and_format_as_a_user_types_them() {
    let ranges = PageRange::parse_list(" 1-3, 5;8- ").unwrap();
    assert_eq!(vec![PageRange::new(1, 3), PageRange::single(5), PageRange::from_page(8)], ranges);
    assert_eq!("1-3, 5, 8-", PageRange::format_list(&ranges));
    assert_eq!(Vec::<PageRange>::new(), PageRange::parse_list("  ").unwrap());
    assert_eq!("0", PageRange::parse_list("0").unwrap_err().part);
    assert_eq!("5-3", PageRange::parse_list("1, 5-3").unwrap_err().part);
    assert_eq!("a", PageRange::parse_list("a").unwrap_err().part);
    assert!(PageRange::from_page(4).contains(1000));
    assert!(!PageRange::new(2, 3).contains(4));
}

#[test]
fn the_selected_pages_follow_the_ranges_and_the_end_of_the_document() {
    let ticket = PrintTicket::new();
    assert_eq!(vec![1, 2, 3], ticket.selected_pages(3));
    assert!(ticket.includes_page(99));

    let ticket = ticket.with_page_ranges(vec![PageRange::new(2, 3), PageRange::from_page(5), PageRange::new(9, 12)]);
    assert_eq!(vec![2, 3, 5, 6], ticket.selected_pages(6));
    assert!(ticket.includes_page(3) && !ticket.includes_page(4) && ticket.includes_page(11));
}

#[test]
fn copies_are_collated_or_kept_together() {
    let mut ticket = PrintTicket::new().with_copy_count(2);
    assert_eq!(vec![1, 2, 3, 1, 2, 3], ticket.output_sequence(3));
    ticket.collation = Collation::Uncollated;
    assert_eq!(vec![1, 1, 2, 2, 3, 3], ticket.output_sequence(3));
    ticket.copy_count = 0;
    assert_eq!(vec![1, 2, 3], ticket.output_sequence(3), "no copies is one copy");
}

#[test]
fn scaling_fits_shrinks_or_keeps_the_size() {
    let printable = Size::new(500.0, 1000.0);
    assert_eq!(1.0, PageScaling::None.scale_for(Size::new(1000.0, 1000.0), printable));
    assert_eq!(0.5, PageScaling::ShrinkToFit.scale_for(Size::new(1000.0, 1000.0), printable));
    assert_eq!(1.0, PageScaling::ShrinkToFit.scale_for(Size::new(100.0, 100.0), printable));
    assert_eq!(5.0, PageScaling::FitToPage.scale_for(Size::new(100.0, 100.0), printable));
    assert_eq!(0.75, PageScaling::Custom(75.0).scale_for(Size::new(100.0, 100.0), printable));
    assert_eq!(1.0, PageScaling::Custom(f64::NAN).scale_for(Size::new(100.0, 100.0), printable));
    assert_eq!(1.0, PageScaling::FitToPage.scale_for(Size::new(0.0, 100.0), printable));
}

#[test]
fn pages_per_sheet_make_a_grid_turned_with_the_sheet() {
    let mut ticket = PrintTicket::new();
    for (count, grid) in [(1, (1, 1)), (2, (1, 2)), (4, (2, 2)), (6, (2, 3)), (9, (3, 3)), (16, (4, 4)), (5, (1, 1))] {
        ticket.pages_per_sheet = count;
        assert_eq!(grid, ticket.pages_per_sheet_grid(), "{count}");
    }
    ticket.pages_per_sheet = 6;
    ticket.page_orientation = PageOrientation::Landscape;
    assert_eq!((3, 2), ticket.pages_per_sheet_grid());
}

#[test]
fn the_default_ticket_is_a4_portrait_with_half_inch_margins() {
    let ticket = PrintTicket::default();
    assert_eq!(Some(PageMediaSizeName::IsoA4), ticket.page_media_size.name);
    assert_eq!(Thickness::uniform(DIPS_PER_INCH / 2.0), ticket.page_margins);
    assert_eq!(1, ticket.copy_count);
    assert!(ticket.page_ranges.is_empty());
}
