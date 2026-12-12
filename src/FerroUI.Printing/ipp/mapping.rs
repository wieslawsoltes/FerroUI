//! IPP printer attributes to FerroUI's printers and capabilities, and tickets to job attributes
//! (RFC 8011, PWG 5100.x).

#![allow(dead_code)]

use super::message::{IppGroup, IppValue, TAG_KEYWORD, TAG_URI};
use crate::print_capabilities::PrintCapabilities;
use crate::print_ticket::{
    Collation, Duplexing, OutputColor, PageMediaSize, PageMediaSizeName, PageOrientation, PageResolution, PrintTicket,
};
use crate::printer_info::{PrinterInfo, PrinterStatus};
use ferroui_base::Thickness;

/// The attributes the spooler asks a printer for.
pub(crate) const PRINTER_ATTRIBUTES: &[&str] = &[
    "printer-name",
    "printer-uri-supported",
    "printer-info",
    "printer-location",
    "printer-make-and-model",
    "printer-state",
    "printer-state-reasons",
    "media-supported",
    "media-default",
    "media-bottom-margin-supported",
    "media-left-margin-supported",
    "media-right-margin-supported",
    "media-top-margin-supported",
    "sides-supported",
    "print-color-mode-supported",
    "orientation-requested-supported",
    "copies-supported",
    "printer-resolution-supported",
    "multiple-document-handling-supported",
    "number-up-supported",
    "document-format-supported",
];

/// The size of a PWG self-describing media name: a standard one, else the dimensions its last
/// part gives (`custom_name_100x150mm`, `na_foo_4x6in`).
pub(crate) fn media_of_pwg_name(name: &str) -> Option<PageMediaSize> {
    if let Some(standard) = PageMediaSizeName::from_pwg_name(name) {
        return Some(PageMediaSize::new(standard));
    }
    let dimensions = name.rsplit('_').next()?;
    let (value, millimeters) = if let Some(value) = dimensions.strip_suffix("mm") {
        (value, true)
    } else {
        (dimensions.strip_suffix("in")?, false)
    };
    let (width, height) = value.split_once('x')?;
    let (width, height): (f64, f64) = (width.parse().ok()?, height.parse().ok()?);
    if !(width > 0.0 && height > 0.0) {
        return None;
    }
    Some(if millimeters {
        PageMediaSize::from_millimeters(width, height)
    } else {
        PageMediaSize::custom(crate::inches_to_dips(width), crate::inches_to_dips(height))
    })
}

/// The URI of a printer among its `printer-uri-supported`: `ipp` before `ipps`.
pub(crate) fn printer_uri(group: &IppGroup) -> Option<String> {
    let uris = group.texts("printer-uri-supported");
    uris.iter().find(|uri| uri.starts_with("ipp://")).or_else(|| uris.first()).map(|uri| uri.to_string())
}

/// A printer of a `printer-attributes` group; `default` is the name of the default printer.
pub(crate) fn printer_of(group: &IppGroup, default: Option<&str>) -> Option<PrinterInfo> {
    let name = group.text("printer-name")?.to_string();
    let uri = printer_uri(group)?;
    let display = group.text("printer-info").filter(|info| !info.is_empty()).unwrap_or(&name).to_string();
    let mut printer = PrinterInfo::new(uri, display);
    printer.location = group.text("printer-location").filter(|text| !text.is_empty()).map(str::to_string);
    printer.model = group.text("printer-make-and-model").map(str::to_string);
    printer.comment = Some(name.clone());
    printer.is_default = default == Some(name.as_str());
    let reasons = group.texts("printer-state-reasons");
    printer.status = if reasons.iter().any(|reason| reason.starts_with("offline")) {
        PrinterStatus::Offline
    } else {
        match group.integer("printer-state") {
            Some(3) => PrinterStatus::Idle,
            Some(4) => PrinterStatus::Printing,
            Some(5) if reasons.iter().any(|reason| reason.starts_with("paused")) => PrinterStatus::Paused,
            Some(5) => PrinterStatus::Error,
            _ => PrinterStatus::Unknown,
        }
    };
    printer.is_virtual = printer.model.as_deref().is_some_and(|model| model.to_ascii_lowercase().contains("pdf"));
    Some(printer)
}

fn smallest(group: &IppGroup, name: &str) -> f64 {
    let hundredths = group.get(name).and_then(|values| values.iter().filter_map(IppValue::as_integer).min()).unwrap_or(0);
    f64::from(hundredths.max(0)) / 100.0 * crate::DIPS_PER_MILLIMETER
}

/// The capabilities of a printer from its attributes.
pub(crate) fn capabilities_of(group: &IppGroup) -> PrintCapabilities {
    let names = group.texts("media-supported");
    let mut media: Vec<PageMediaSize> = Vec::new();
    for name in &names {
        if name.starts_with("custom_min_") || name.starts_with("custom_max_") {
            continue;
        }
        if let Some(size) = media_of_pwg_name(name) {
            if !media.iter().any(|known| known.same_size(&size)) {
                media.push(size);
            }
        }
    }
    let sides = group.texts("sides-supported");
    let mut duplexing = vec![Duplexing::OneSided];
    if sides.contains(&"two-sided-long-edge") {
        duplexing.push(Duplexing::TwoSidedLongEdge);
    }
    if sides.contains(&"two-sided-short-edge") {
        duplexing.push(Duplexing::TwoSidedShortEdge);
    }
    let modes = group.texts("print-color-mode-supported");
    let mut colors = Vec::new();
    if modes.contains(&"color") {
        colors.push(OutputColor::Color);
    }
    if modes.contains(&"monochrome") || modes.contains(&"auto-monochrome") {
        colors.push(OutputColor::Grayscale);
    }
    if modes.contains(&"bi-level") {
        colors.push(OutputColor::Monochrome);
    }
    let orientations: Vec<PageOrientation> = group
        .get("orientation-requested-supported")
        .map(|values| {
            values
                .iter()
                .filter_map(IppValue::as_integer)
                .filter_map(|value| match value {
                    3 => Some(PageOrientation::Portrait),
                    4 => Some(PageOrientation::Landscape),
                    5 => Some(PageOrientation::ReverseLandscape),
                    6 => Some(PageOrientation::ReversePortrait),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    // The pages are laid out in their orientation and the server turns them onto the media:
    // portrait and landscape are always offered.
    let mut orientation_capability = vec![PageOrientation::Portrait, PageOrientation::Landscape];
    for orientation in orientations {
        if !orientation_capability.contains(&orientation) {
            orientation_capability.push(orientation);
        }
    }
    let max_copies = group.get("copies-supported").and_then(|values| match values.first() {
        Some(IppValue::Range(_, high)) => Some((*high).max(1) as u32),
        Some(IppValue::Integer(value)) => Some((*value).max(1) as u32),
        _ => None,
    });
    let resolutions: Vec<PageResolution> = group
        .get("printer-resolution-supported")
        .map(|values| {
            values
                .iter()
                .filter_map(|value| match value {
                    IppValue::Resolution(x, y, 3) if *x > 0 && *y > 0 => Some(PageResolution::new(*x as u32, *y as u32)),
                    IppValue::Resolution(x, y, 4) if *x > 0 && *y > 0 => {
                        Some(PageResolution::new((f64::from(*x) * 2.54).round() as u32, (f64::from(*y) * 2.54).round() as u32))
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let handling = group.texts("multiple-document-handling-supported");
    let collation = if handling.contains(&"separate-documents-uncollated-copies") {
        vec![Collation::Collated, Collation::Uncollated]
    } else {
        vec![Collation::Collated]
    };
    let pages_per_sheet: Vec<u32> = match group.get("number-up-supported") {
        Some(values) => {
            let mut supported = Vec::new();
            for value in values {
                match value {
                    IppValue::Integer(n) => supported.push(*n as u32),
                    IppValue::Range(low, high) => supported.extend((*low.max(&1)..=*high.min(&16)).map(|n| n as u32)),
                    _ => {}
                }
            }
            let standard: Vec<u32> = [1, 2, 4, 6, 9, 16].into_iter().filter(|n| supported.contains(n)).collect();
            if standard.is_empty() { vec![1] } else { standard }
        }
        None => vec![1],
    };
    PrintCapabilities {
        page_media_size_capability: media,
        custom_page_media_size_capability: names.iter().any(|name| name.starts_with("custom_min_")),
        page_orientation_capability: orientation_capability,
        collation_capability: collation,
        duplexing_capability: duplexing,
        output_color_capability: if colors.is_empty() { vec![OutputColor::Color] } else { colors },
        page_resolution_capability: resolutions,
        pages_per_sheet_capability: pages_per_sheet,
        max_copy_count: max_copies,
        minimum_margins: Thickness::new(
            smallest(group, "media-left-margin-supported"),
            smallest(group, "media-top-margin-supported"),
            smallest(group, "media-right-margin-supported"),
            smallest(group, "media-bottom-margin-supported"),
        ),
    }
}

/// The format a job is sent in: PDF where the printer takes it, else PWG raster.
pub(crate) fn document_format(group: &IppGroup) -> Option<&'static str> {
    let formats = group.texts("document-format-supported");
    if formats.contains(&"application/pdf") {
        Some("application/pdf")
    } else if formats.contains(&"image/pwg-raster") {
        Some("image/pwg-raster")
    } else {
        None
    }
}

/// The job attributes of a ticket. The page ranges are applied by FerroUI (the job carries the
/// selected pages); the orientation is the pages' own, which the server turns onto the media.
pub(crate) fn job_attributes(ticket: &PrintTicket) -> Vec<(&'static str, Vec<IppValue>)> {
    let mut media = ticket.page_media_size;
    // The media is named in portrait.
    if media.width > media.height {
        std::mem::swap(&mut media.width, &mut media.height);
    }
    vec![
        ("copies", vec![IppValue::Integer(ticket.copy_count.max(1).min(i32::MAX as u32) as i32)]),
        ("media", vec![IppValue::Text(TAG_KEYWORD, media.pwg_name())]),
        (
            "sides",
            vec![IppValue::keyword(match ticket.duplexing {
                Duplexing::OneSided => "one-sided",
                Duplexing::TwoSidedLongEdge => "two-sided-long-edge",
                Duplexing::TwoSidedShortEdge => "two-sided-short-edge",
            })],
        ),
        (
            "print-color-mode",
            vec![IppValue::keyword(match ticket.output_color {
                OutputColor::Color => "color",
                OutputColor::Grayscale => "monochrome",
                OutputColor::Monochrome => "bi-level",
            })],
        ),
        (
            "multiple-document-handling",
            vec![IppValue::keyword(match ticket.collation {
                Collation::Collated => "separate-documents-collated-copies",
                Collation::Uncollated => "separate-documents-uncollated-copies",
            })],
        ),
        (
            "printer-resolution",
            vec![IppValue::Resolution(ticket.page_resolution.x as i32, ticket.page_resolution.y as i32, 3)],
        ),
        ("number-up", vec![IppValue::Integer(ticket.pages_per_sheet.max(1) as i32)]),
    ]
}

/// Whether a URI is the local CUPS server's.
pub(crate) fn is_local(uri: &str) -> bool {
    let host = uri.split("://").nth(1).and_then(|rest| rest.split(['/', ':']).next()).unwrap_or("");
    matches!(host, "localhost" | "127.0.0.1") || uri.contains("://[::1]")
}

/// A URI value.
pub(crate) fn uri(value: &str) -> IppValue {
    IppValue::Text(TAG_URI, value.to_string())
}
