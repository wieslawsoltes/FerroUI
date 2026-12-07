//! The mappings of the Windows spooler, kept apart from its calls so that every host tests them:
//! paper ids of `DEVMODE` and media sizes, printer status bits, the fields of a `DEVMODE` for a
//! ticket, and the capabilities of a device.

#![cfg_attr(not(windows), allow(dead_code))]

use crate::print_capabilities::PrintCapabilities;
use crate::print_ticket::{
    Collation, Duplexing, OutputColor, PageMediaSize, PageMediaSizeName, PageOrientation, PageResolution,
    PrintTicket, DIPS_PER_MILLIMETER,
};
use crate::printer_info::PrinterStatus;
use ferroui_base::Thickness;

/// The `DMPAPER_*` ids of the standard media sizes.
const PAPERS: &[(i16, PageMediaSizeName)] = &[
    (1, PageMediaSizeName::NorthAmericaLetter),
    (3, PageMediaSizeName::NorthAmericaTabloid),
    (5, PageMediaSizeName::NorthAmericaLegal),
    (6, PageMediaSizeName::NorthAmericaStatement),
    (7, PageMediaSizeName::NorthAmericaExecutive),
    (8, PageMediaSizeName::IsoA3),
    (9, PageMediaSizeName::IsoA4),
    (11, PageMediaSizeName::IsoA5),
    (12, PageMediaSizeName::JisB4),
    (13, PageMediaSizeName::JisB5),
    (20, PageMediaSizeName::NorthAmericaNumber10Envelope),
    (27, PageMediaSizeName::IsoDLEnvelope),
    (28, PageMediaSizeName::IsoC5Envelope),
    (30, PageMediaSizeName::IsoC4Envelope),
    (31, PageMediaSizeName::IsoC6Envelope),
    (34, PageMediaSizeName::IsoB5),
    (42, PageMediaSizeName::IsoB4),
    (66, PageMediaSizeName::IsoA2),
    (70, PageMediaSizeName::IsoA6),
];

/// The `DM_*` field flags of a `DEVMODE`.
pub(crate) const DM_ORIENTATION: u32 = 0x1;
pub(crate) const DM_PAPERSIZE: u32 = 0x2;
pub(crate) const DM_PAPERLENGTH: u32 = 0x4;
pub(crate) const DM_PAPERWIDTH: u32 = 0x8;
pub(crate) const DM_COPIES: u32 = 0x100;
pub(crate) const DM_PRINTQUALITY: u32 = 0x400;
pub(crate) const DM_COLOR: u32 = 0x800;
pub(crate) const DM_DUPLEX: u32 = 0x1000;
pub(crate) const DM_YRESOLUTION: u32 = 0x2000;
pub(crate) const DM_COLLATE: u32 = 0x8000;

/// The media size of a `DMPAPER_*` id.
pub(crate) fn media_of_paper(id: i16) -> Option<PageMediaSizeName> {
    PAPERS.iter().find(|(paper, _)| *paper == id).map(|(_, name)| *name)
}

/// The `DMPAPER_*` id of a media size.
pub(crate) fn paper_of_media(name: PageMediaSizeName) -> Option<i16> {
    PAPERS.iter().find(|(_, media)| *media == name).map(|(paper, _)| *paper)
}

/// The state of a printer from the status bits of `PRINTER_INFO_2`.
pub(crate) fn printer_status(bits: u32) -> PrinterStatus {
    const PAUSED: u32 = 0x1;
    const ERROR: u32 = 0x2 | 0x8 | 0x10 | 0x4_0000 | 0x10_0000 | 0x40_0000;
    const OFFLINE: u32 = 0x80 | 0x1000 | 0x200_0000;
    const PRINTING: u32 = 0x400;
    if bits & OFFLINE != 0 {
        PrinterStatus::Offline
    } else if bits & ERROR != 0 {
        PrinterStatus::Error
    } else if bits & PAUSED != 0 {
        PrinterStatus::Paused
    } else if bits & PRINTING != 0 {
        PrinterStatus::Printing
    } else {
        PrinterStatus::Idle
    }
}

/// The printer fields of a `DEVMODE` for a ticket.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DevModeSettings {
    pub fields: u32,
    pub orientation: i16,
    pub paper_size: i16,
    /// Tenths of a millimetre, for a custom size.
    pub paper_length: i16,
    pub paper_width: i16,
    pub copies: i16,
    pub collate: i16,
    pub duplex: i16,
    pub color: i16,
    pub print_quality: i16,
    pub y_resolution: i16,
}

/// The `DEVMODE` fields of `ticket`.
pub(crate) fn devmode_settings(ticket: &PrintTicket) -> DevModeSettings {
    let mut settings = DevModeSettings {
        fields: DM_ORIENTATION | DM_COPIES | DM_COLLATE | DM_DUPLEX | DM_COLOR | DM_PRINTQUALITY | DM_YRESOLUTION,
        // DMORIENT_PORTRAIT and DMORIENT_LANDSCAPE: the reversed orientations are turned by the
        // driver.
        orientation: if ticket.page_orientation.is_landscape() { 2 } else { 1 },
        copies: ticket.copy_count.clamp(1, i16::MAX as u32) as i16,
        collate: if ticket.collation == Collation::Collated { 1 } else { 0 },
        duplex: match ticket.duplexing {
            Duplexing::OneSided => 1,
            Duplexing::TwoSidedLongEdge => 2,
            Duplexing::TwoSidedShortEdge => 3,
        },
        color: if ticket.output_color == OutputColor::Color { 2 } else { 1 },
        print_quality: ticket.page_resolution.x.min(i16::MAX as u32) as i16,
        y_resolution: ticket.page_resolution.y.min(i16::MAX as u32) as i16,
        ..DevModeSettings::default()
    };
    match ticket.page_media_size.name.and_then(paper_of_media) {
        Some(paper) => {
            settings.fields |= DM_PAPERSIZE;
            settings.paper_size = paper;
        }
        None => {
            settings.fields |= DM_PAPERLENGTH | DM_PAPERWIDTH;
            let tenths = |dips: f64| (dips / DIPS_PER_MILLIMETER * 10.0).round().clamp(1.0, f64::from(i16::MAX)) as i16;
            settings.paper_width = tenths(ticket.page_media_size.width);
            settings.paper_length = tenths(ticket.page_media_size.height);
        }
    }
    settings
}

/// What `DeviceCapabilities` and the information context of a device report.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DeviceReport {
    /// The papers: their `DMPAPER_*` ids and sizes in tenths of a millimetre.
    pub papers: Vec<(i16, (i32, i32))>,
    pub landscape: bool,
    pub duplex: bool,
    pub color: bool,
    pub max_copies: u32,
    pub collate: bool,
    /// The resolutions, in dots per inch.
    pub resolutions: Vec<(i32, i32)>,
    /// The unprintable border, in DIPs.
    pub minimum_margins: Thickness,
}

/// The capabilities of a device.
pub(crate) fn capabilities_of(report: &DeviceReport) -> PrintCapabilities {
    let mut media: Vec<PageMediaSize> = Vec::new();
    for (id, (width, height)) in &report.papers {
        let size = match media_of_paper(*id) {
            Some(name) => PageMediaSize::new(name),
            None if *width > 0 && *height > 0 => {
                PageMediaSize::from_millimeters(f64::from(*width) / 10.0, f64::from(*height) / 10.0)
            }
            None => continue,
        };
        if !media.iter().any(|known| known.same_size(&size)) {
            media.push(size);
        }
    }
    let mut orientations = vec![PageOrientation::Portrait];
    if report.landscape {
        orientations.push(PageOrientation::Landscape);
    }
    let mut resolutions: Vec<PageResolution> = report
        .resolutions
        .iter()
        .filter(|(x, y)| *x > 0 && *y > 0)
        .map(|(x, y)| PageResolution::new(*x as u32, *y as u32))
        .collect();
    resolutions.dedup();
    PrintCapabilities {
        page_media_size_capability: media,
        custom_page_media_size_capability: false,
        page_orientation_capability: orientations,
        collation_capability: if report.collate { vec![Collation::Collated, Collation::Uncollated] } else { vec![Collation::Uncollated] },
        duplexing_capability: if report.duplex {
            vec![Duplexing::OneSided, Duplexing::TwoSidedLongEdge, Duplexing::TwoSidedShortEdge]
        } else {
            vec![Duplexing::OneSided]
        },
        output_color_capability: if report.color {
            vec![OutputColor::Color, OutputColor::Grayscale]
        } else {
            vec![OutputColor::Grayscale]
        },
        page_resolution_capability: resolutions,
        pages_per_sheet_capability: vec![1],
        max_copy_count: Some(report.max_copies.max(1)),
        minimum_margins: report.minimum_margins,
    }
}

/// The unprintable border of a device from `GetDeviceCaps`: the offsets of the printable area,
/// the physical size and the printable size, in device pixels, at its resolution.
pub(crate) fn minimum_margins(
    offset: (i32, i32),
    physical: (i32, i32),
    printable: (i32, i32),
    dpi: (i32, i32),
) -> Thickness {
    if dpi.0 <= 0 || dpi.1 <= 0 {
        return Thickness::uniform(0.0);
    }
    let x = |pixels: i32| f64::from(pixels.max(0)) * 96.0 / f64::from(dpi.0);
    let y = |pixels: i32| f64::from(pixels.max(0)) * 96.0 / f64::from(dpi.1);
    Thickness::new(
        x(offset.0),
        y(offset.1),
        x(physical.0 - offset.0 - printable.0),
        y(physical.1 - offset.1 - printable.1),
    )
}
