//! The mappings of the native Windows print provider (#1887), kept apart from its calls so that
//! every host tests them: what the classic print and page setup dialogs return (`PRINTDLGEX`,
//! `DEVMODE`, `PAGESETUPDLG`) and what the system print UI describes (`PrintTaskOptions`, a page
//! description), as tickets and page ranges.

#![cfg_attr(not(windows), allow(dead_code))]

use crate::print_ticket::{
    Collation, Duplexing, OutputColor, PageMediaSize, PageMediaSizeName, PageOrientation, PageRange, PageResolution,
    PrintTicket, DIPS_PER_INCH, DIPS_PER_MILLIMETER,
};
use crate::windows_mapping::{
    media_of_paper, DevModeSettings, DM_COLLATE, DM_COLOR, DM_COPIES, DM_DUPLEX, DM_ORIENTATION, DM_PAPERLENGTH,
    DM_PAPERSIZE, DM_PAPERWIDTH, DM_PRINTQUALITY, DM_YRESOLUTION,
};
use ferroui_base::{Rect, Size, Thickness};

/// The `PD_*` flags of `PRINTDLGEX` the provider sets and reads.
pub(crate) mod print_dialog_flags {
    pub(crate) const PD_SELECTION: u32 = 0x1;
    pub(crate) const PD_PAGENUMS: u32 = 0x2;
    pub(crate) const PD_NOSELECTION: u32 = 0x4;
    pub(crate) const PD_COLLATE: u32 = 0x10;
    pub(crate) const PD_HIDEPRINTTOFILE: u32 = 0x10_0000;
    pub(crate) const PD_USEDEVMODECOPIESANDCOLLATE: u32 = 0x4_0000;
    pub(crate) const PD_CURRENTPAGE: u32 = 0x40_0000;
    pub(crate) const PD_NOCURRENTPAGE: u32 = 0x80_0000;
    /// `dwResultAction`: the user pressed Print, Apply or Cancel.
    pub(crate) const PD_RESULT_CANCEL: u32 = 0;
    pub(crate) const PD_RESULT_PRINT: u32 = 1;
    pub(crate) const PD_RESULT_APPLY: u32 = 2;
    /// `nStartPage`: the General page.
    pub(crate) const START_PAGE_GENERAL: u32 = 0xFFFF_FFFF;
}

/// The most page ranges the dialog takes.
pub(crate) const MAX_DIALOG_PAGE_RANGES: usize = 32;

/// The last page a range without an end runs to in the dialog.
pub(crate) const DIALOG_MAX_PAGE: u32 = 9999;

/// What the classic print dialog returned, read from its structures.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PrintDialogResult {
    /// The printer the user chose (`DEVNAMES`), when the dialog named one.
    pub printer: Option<String>,
    /// The printer fields of the `DEVMODE` the driver filled.
    pub devmode: Option<DevModeSettings>,
    /// `Flags` after the dialog.
    pub flags: u32,
    /// `nCopies` (when the driver does not keep the copies in its `DEVMODE`).
    pub copies: u32,
    /// The ranges the user typed (`PRINTPAGERANGE`), 1-based and inclusive.
    pub ranges: Vec<(u32, u32)>,
    /// `dwResultAction`.
    pub action: u32,
}

/// The ticket of a `DEVMODE` the driver filled: each field it carries replaces the one of
/// `base`; the rest of `base` is kept.
pub(crate) fn ticket_from_devmode(base: &PrintTicket, devmode: &DevModeSettings) -> PrintTicket {
    let mut ticket = base.clone();
    let fields = devmode.fields;
    if fields & DM_PAPERSIZE != 0 && devmode.paper_size > 0 {
        if let Some(name) = media_of_paper(devmode.paper_size) {
            ticket.page_media_size = PageMediaSize::new(name);
        } else if devmode.paper_width > 0 && devmode.paper_length > 0 {
            ticket.page_media_size = PageMediaSize::from_millimeters(
                f64::from(devmode.paper_width) / 10.0,
                f64::from(devmode.paper_length) / 10.0,
            );
        }
    } else if fields & (DM_PAPERWIDTH | DM_PAPERLENGTH) == DM_PAPERWIDTH | DM_PAPERLENGTH
        && devmode.paper_width > 0
        && devmode.paper_length > 0
    {
        ticket.page_media_size = PageMediaSize::from_millimeters(
            f64::from(devmode.paper_width) / 10.0,
            f64::from(devmode.paper_length) / 10.0,
        );
    }
    if fields & DM_ORIENTATION != 0 {
        ticket.page_orientation = if devmode.orientation == 2 { PageOrientation::Landscape } else { PageOrientation::Portrait };
    }
    if fields & DM_COPIES != 0 && devmode.copies > 0 {
        ticket.copy_count = devmode.copies as u32;
    }
    if fields & DM_COLLATE != 0 {
        ticket.collation = if devmode.collate == 1 { Collation::Collated } else { Collation::Uncollated };
    }
    if fields & DM_DUPLEX != 0 {
        ticket.duplexing = match devmode.duplex {
            2 => Duplexing::TwoSidedLongEdge,
            3 => Duplexing::TwoSidedShortEdge,
            _ => Duplexing::OneSided,
        };
    }
    if fields & DM_COLOR != 0 {
        ticket.output_color = if devmode.color == 2 { OutputColor::Color } else { OutputColor::Grayscale };
    }
    // A positive print quality is the horizontal resolution in dots per inch; the negative ones
    // (draft, low, medium, high) name no resolution.
    if fields & DM_PRINTQUALITY != 0 && devmode.print_quality > 0 {
        let y = if fields & DM_YRESOLUTION != 0 && devmode.y_resolution > 0 { devmode.y_resolution } else { devmode.print_quality };
        ticket.page_resolution = PageResolution::new(devmode.print_quality as u32, y as u32);
    }
    ticket
}

/// The page ranges of the ticket as the dialog shows them: closed ranges, an open end running to
/// the last page of the document (or [`DIALOG_MAX_PAGE`]), at most [`MAX_DIALOG_PAGE_RANGES`].
pub(crate) fn dialog_page_ranges(ranges: &[PageRange], page_count: Option<usize>) -> Vec<(u32, u32)> {
    let last = page_count.map_or(DIALOG_MAX_PAGE, |count| count.clamp(1, DIALOG_MAX_PAGE as usize) as u32);
    ranges
        .iter()
        .filter(|range| range.page_from >= 1)
        .map(|range| {
            let from = (range.page_from as u32).min(DIALOG_MAX_PAGE);
            let to = range.page_to.map_or(last, |to| (to as u32).min(DIALOG_MAX_PAGE)).max(from);
            (from, to)
        })
        .take(MAX_DIALOG_PAGE_RANGES)
        .collect()
}

/// The page ranges of the ticket from the choice the user made in the dialog: all pages (none),
/// the current page, or the ranges typed. A selection is not offered (`PD_NOSELECTION`).
pub(crate) fn page_ranges_from_dialog(flags: u32, ranges: &[(u32, u32)], current_page: Option<usize>) -> Vec<PageRange> {
    use print_dialog_flags::{PD_CURRENTPAGE, PD_PAGENUMS};
    if flags & PD_CURRENTPAGE != 0 {
        return current_page.map(|page| vec![PageRange::single(page.max(1))]).unwrap_or_default();
    }
    if flags & PD_PAGENUMS != 0 {
        return ranges
            .iter()
            .filter(|(from, _)| *from >= 1)
            .map(|&(from, to)| PageRange::new(from as usize, to.max(from) as usize))
            .collect();
    }
    Vec::new()
}

/// The ticket of what the classic print dialog returned: the driver's `DEVMODE`, the copies and
/// collation of the dialog when the driver does not keep them, and the page ranges.
pub(crate) fn ticket_from_print_dialog(base: &PrintTicket, result: &PrintDialogResult, current_page: Option<usize>) -> PrintTicket {
    use print_dialog_flags::{PD_COLLATE, PD_USEDEVMODECOPIESANDCOLLATE};
    let mut ticket = match &result.devmode {
        Some(devmode) => ticket_from_devmode(base, devmode),
        None => base.clone(),
    };
    if result.flags & PD_USEDEVMODECOPIESANDCOLLATE == 0 || result.devmode.is_none() {
        ticket.copy_count = result.copies.max(1);
        ticket.collation = if result.flags & PD_COLLATE != 0 { Collation::Collated } else { Collation::Uncollated };
    }
    ticket.page_ranges = page_ranges_from_dialog(result.flags, &result.ranges, current_page);
    ticket
}

/// Thousandths of an inch to DIPs.
pub(crate) fn thousandths_to_dips(value: i32) -> f64 {
    f64::from(value) * DIPS_PER_INCH / 1000.0
}

/// DIPs to thousandths of an inch.
pub(crate) fn dips_to_thousandths(value: f64) -> i32 {
    (value * 1000.0 / DIPS_PER_INCH).round().clamp(0.0, f64::from(i32::MAX)) as i32
}

/// The ticket of what the page setup dialog returned: the paper size and the margins in
/// thousandths of an inch (`PSD_INTHOUSANDTHSOFINCHES`, in the orientation the user chose) and
/// the driver's `DEVMODE`.
pub(crate) fn ticket_from_page_setup(
    base: &PrintTicket,
    paper_size: (i32, i32),
    margins: (i32, i32, i32, i32),
    devmode: Option<&DevModeSettings>,
) -> PrintTicket {
    let mut ticket = match devmode {
        Some(devmode) => ticket_from_devmode(base, devmode),
        None => base.clone(),
    };
    let (width, height) = (thousandths_to_dips(paper_size.0), thousandths_to_dips(paper_size.1));
    if width > 0.0 && height > 0.0 {
        // The paper size is given in the orientation chosen; the media is kept upright.
        let (short, long) = if width <= height { (width, height) } else { (height, width) };
        let landscape = width > height;
        let media = PageMediaSize::custom(short, long);
        if !ticket.page_media_size.same_size(&media) {
            ticket.page_media_size = media;
        }
        if devmode.is_none() {
            ticket.page_orientation = if landscape { PageOrientation::Landscape } else { PageOrientation::Portrait };
        }
    }
    ticket.page_margins = Thickness::new(
        thousandths_to_dips(margins.0),
        thousandths_to_dips(margins.1),
        thousandths_to_dips(margins.2),
        thousandths_to_dips(margins.3),
    );
    ticket
}

/// What the system print UI chose that the ticket keeps, read from `PrintTaskOptions` (each
/// `None` when the UI does not show the option).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PrintTaskValues {
    pub copies: Option<u32>,
    pub collation: Option<Collation>,
    pub duplexing: Option<Duplexing>,
    pub output_color: Option<OutputColor>,
    /// The custom page ranges, 1-based and inclusive; empty for all pages.
    pub ranges: Vec<(i32, i32)>,
}

/// The ticket of a page the system print UI describes (`PrintPageDescription`: the page size and
/// its imageable area in DIPs, and the resolution) with the options the user chose. The media is
/// named when its size is a standard one; the margins are at least the border outside the
/// imageable area.
pub(crate) fn ticket_from_print_task(
    base: &PrintTicket,
    page_size: Size,
    imageable: Rect,
    dpi: (u32, u32),
    values: &PrintTaskValues,
) -> PrintTicket {
    let mut ticket = base.clone();
    if page_size.width > 0.0 && page_size.height > 0.0 {
        let landscape = page_size.width > page_size.height;
        let (short, long) =
            if landscape { (page_size.height, page_size.width) } else { (page_size.width, page_size.height) };
        let media = match PageMediaSizeName::from_size(Size::new(short, long)) {
            Some(name) => PageMediaSize::new(name),
            None => PageMediaSize::custom(short, long),
        };
        if !ticket.page_media_size.same_size(&media) {
            ticket.page_media_size = media;
        }
        ticket.page_orientation = if landscape { PageOrientation::Landscape } else { PageOrientation::Portrait };
        if imageable.width > 0.0 && imageable.height > 0.0 {
            let border = Thickness::new(
                imageable.x.max(0.0),
                imageable.y.max(0.0),
                (page_size.width - imageable.x - imageable.width).max(0.0),
                (page_size.height - imageable.y - imageable.height).max(0.0),
            );
            let margins = ticket.page_margins;
            ticket.page_margins = Thickness::new(
                margins.left.max(border.left),
                margins.top.max(border.top),
                margins.right.max(border.right),
                margins.bottom.max(border.bottom),
            );
        }
    }
    if dpi.0 > 0 && dpi.1 > 0 {
        ticket.page_resolution = PageResolution::new(dpi.0, dpi.1);
    }
    if let Some(copies) = values.copies {
        ticket.copy_count = copies.max(1);
    }
    if let Some(collation) = values.collation {
        ticket.collation = collation;
    }
    if let Some(duplexing) = values.duplexing {
        ticket.duplexing = duplexing;
    }
    if let Some(output_color) = values.output_color {
        ticket.output_color = output_color;
    }
    ticket.page_ranges = values
        .ranges
        .iter()
        .filter(|(from, _)| *from >= 1)
        .map(|&(from, to)| {
            if to < from {
                PageRange::from_page(from as usize)
            } else {
                PageRange::new(from as usize, to as usize)
            }
        })
        .collect();
    ticket
}

/// The resolution a preview page is drawn at so that it is `width` pixels wide: the preview pane
/// asks for pages of its own size.
pub(crate) fn preview_dpi(page_width: f64, width: f32) -> f64 {
    if page_width <= 0.0 || !(width > 0.0) {
        return DIPS_PER_INCH;
    }
    (DIPS_PER_INCH * f64::from(width) / page_width).clamp(24.0, 300.0)
}

/// The size of a custom paper in tenths of a millimetre, from DIPs (the `DEVMODE` unit).
pub(crate) fn dips_to_tenth_millimeters(value: f64) -> i32 {
    (value / DIPS_PER_MILLIMETER * 10.0).round() as i32
}

#[cfg(test)]
mod tests {
    use super::print_dialog_flags::*;
    use super::*;
    use crate::print_ticket::millimeters_to_dips;

    fn letter_devmode() -> DevModeSettings {
        DevModeSettings {
            fields: DM_PAPERSIZE | DM_ORIENTATION | DM_COPIES | DM_COLLATE | DM_DUPLEX | DM_COLOR | DM_PRINTQUALITY,
            orientation: 2,
            paper_size: 1,
            copies: 3,
            collate: 1,
            duplex: 2,
            color: 1,
            print_quality: 600,
            ..DevModeSettings::default()
        }
    }

    #[test]
    fn devmode_fields_replace_those_of_the_ticket() {
        let ticket = ticket_from_devmode(&PrintTicket::default(), &letter_devmode());
        assert_eq!(ticket.page_media_size.name, Some(PageMediaSizeName::NorthAmericaLetter));
        assert_eq!(ticket.page_orientation, PageOrientation::Landscape);
        assert_eq!(ticket.copy_count, 3);
        assert_eq!(ticket.collation, Collation::Collated);
        assert_eq!(ticket.duplexing, Duplexing::TwoSidedLongEdge);
        assert_eq!(ticket.output_color, OutputColor::Grayscale);
        assert_eq!(ticket.page_resolution, PageResolution::uniform(600));

        // A field the driver does not carry keeps the ticket's value; a draft quality names no
        // resolution.
        let base = PrintTicket::default().with_copy_count(5);
        let partial = DevModeSettings { fields: DM_PRINTQUALITY, print_quality: -1, ..DevModeSettings::default() };
        let ticket = ticket_from_devmode(&base, &partial);
        assert_eq!(ticket, base);

        // A custom paper in tenths of a millimetre.
        let custom = DevModeSettings {
            fields: DM_PAPERWIDTH | DM_PAPERLENGTH,
            paper_width: 1000,
            paper_length: 1500,
            ..DevModeSettings::default()
        };
        let ticket = ticket_from_devmode(&PrintTicket::default(), &custom);
        assert!((ticket.page_media_size.width - millimeters_to_dips(100.0)).abs() < 0.01);
        assert!((ticket.page_media_size.height - millimeters_to_dips(150.0)).abs() < 0.01);
    }

    #[test]
    fn a_devmode_round_trips_through_the_spooler_mapping() {
        let ticket = PrintTicket::default()
            .with_page_media_size(PageMediaSizeName::IsoA4)
            .with_page_orientation(PageOrientation::Landscape)
            .with_copy_count(2);
        let devmode = crate::windows_mapping::devmode_settings(&ticket);
        let back = ticket_from_devmode(&PrintTicket::default(), &devmode);
        assert_eq!(back.page_media_size, ticket.page_media_size);
        assert_eq!(back.page_orientation, ticket.page_orientation);
        assert_eq!(back.copy_count, 2);
        assert_eq!(back.duplexing, ticket.duplexing);
    }

    #[test]
    fn page_ranges_to_and_from_the_dialog() {
        let ranges = vec![PageRange::new(1, 3), PageRange::single(5), PageRange::from_page(8)];
        assert_eq!(dialog_page_ranges(&ranges, Some(12)), [(1, 3), (5, 5), (8, 12)]);
        assert_eq!(dialog_page_ranges(&ranges, None), [(1, 3), (5, 5), (8, DIALOG_MAX_PAGE)]);
        let many: Vec<PageRange> = (1..100).map(PageRange::single).collect();
        assert_eq!(dialog_page_ranges(&many, None).len(), MAX_DIALOG_PAGE_RANGES);

        assert!(page_ranges_from_dialog(0, &[(1, 2)], Some(4)).is_empty());
        assert_eq!(page_ranges_from_dialog(PD_PAGENUMS, &[(1, 2), (4, 3)], None), [PageRange::new(1, 2), PageRange::single(4)]);
        assert_eq!(page_ranges_from_dialog(PD_CURRENTPAGE, &[], Some(4)), [PageRange::single(4)]);
        assert!(page_ranges_from_dialog(PD_CURRENTPAGE, &[], None).is_empty());
    }

    #[test]
    fn the_print_dialog_result() {
        let result = PrintDialogResult {
            printer: Some("Office".into()),
            devmode: Some(letter_devmode()),
            flags: PD_PAGENUMS | PD_COLLATE,
            copies: 7,
            ranges: vec![(2, 4)],
            action: PD_RESULT_PRINT,
        };
        // Without PD_USEDEVMODECOPIESANDCOLLATE the dialog's copies count.
        let ticket = ticket_from_print_dialog(&PrintTicket::default(), &result, None);
        assert_eq!(ticket.copy_count, 7);
        assert_eq!(ticket.collation, Collation::Collated);
        assert_eq!(ticket.page_ranges, [PageRange::new(2, 4)]);
        // With it the driver's do.
        let result = PrintDialogResult { flags: PD_USEDEVMODECOPIESANDCOLLATE, ..result };
        let ticket = ticket_from_print_dialog(&PrintTicket::default(), &result, None);
        assert_eq!(ticket.copy_count, 3);
        assert!(ticket.page_ranges.is_empty());
    }

    #[test]
    fn the_page_setup_result() {
        // Letter in landscape, with one-inch margins.
        let ticket = ticket_from_page_setup(&PrintTicket::default(), (11_000, 8_500), (1000, 1000, 1000, 500), None);
        assert_eq!(ticket.page_media_size.name, Some(PageMediaSizeName::NorthAmericaLetter));
        assert_eq!(ticket.page_orientation, PageOrientation::Landscape);
        assert_eq!(ticket.page_margins, Thickness::new(96.0, 96.0, 96.0, 48.0));
        assert_eq!(dips_to_thousandths(96.0), 1000);
        assert_eq!(dips_to_thousandths(-3.0), 0);
    }

    #[test]
    fn the_page_description_of_the_print_ui() {
        // A4 landscape with a 5 mm border at 600 dpi, two collated copies of pages 2 to 3.
        let a4 = PageMediaSizeName::IsoA4.size();
        let page = Size::new(a4.height, a4.width);
        let border = millimeters_to_dips(5.0);
        let imageable = Rect::new(border, border, page.width - 2.0 * border, page.height - 2.0 * border);
        let values = PrintTaskValues {
            copies: Some(2),
            collation: Some(Collation::Collated),
            duplexing: Some(Duplexing::OneSided),
            output_color: Some(OutputColor::Monochrome),
            ranges: vec![(2, 3), (6, 0)],
        };
        let base = PrintTicket::default().with_page_margins(Thickness::uniform(2.0));
        let ticket = ticket_from_print_task(&base, page, imageable, (600, 600), &values);
        assert_eq!(ticket.page_media_size.name, Some(PageMediaSizeName::IsoA4));
        assert_eq!(ticket.page_orientation, PageOrientation::Landscape);
        assert!((ticket.page_margins.left - border).abs() < 1e-9);
        assert!((ticket.page_margins.bottom - border).abs() < 1e-9);
        assert_eq!(ticket.page_resolution, PageResolution::uniform(600));
        assert_eq!(ticket.copy_count, 2);
        assert_eq!(ticket.output_color, OutputColor::Monochrome);
        assert_eq!(ticket.page_ranges, [PageRange::new(2, 3), PageRange::from_page(6)]);

        // Wider margins of the ticket are kept; an unknown size is custom.
        let wide = PrintTicket::default().with_page_margins(Thickness::uniform(96.0));
        let ticket = ticket_from_print_task(&wide, Size::new(300.0, 500.0), Rect::new(0.0, 0.0, 300.0, 500.0), (0, 0), &PrintTaskValues::default());
        assert_eq!(ticket.page_margins, Thickness::uniform(96.0));
        assert_eq!(ticket.page_media_size.name, None);
        assert_eq!(ticket.page_resolution, wide.page_resolution);
    }

    #[test]
    fn preview_resolutions() {
        assert_eq!(preview_dpi(816.0, 408.0), 48.0);
        assert_eq!(preview_dpi(816.0, 1.0), 24.0);
        assert_eq!(preview_dpi(816.0, 100_000.0), 300.0);
        assert_eq!(preview_dpi(0.0, 400.0), DIPS_PER_INCH);
        assert_eq!(dips_to_tenth_millimeters(millimeters_to_dips(210.0)), 2100);
    }
}
