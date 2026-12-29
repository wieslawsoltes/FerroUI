//! The mappings of the print portal provider (#1891), kept apart from its D-Bus calls so that
//! every host tests them: a ticket as the print settings and page setup that
//! `org.freedesktop.portal.Print.PreparePrint` takes (the keys of `GtkPrintSettings` and
//! `GtkPageSetup`), and back from what its response returns.

#![cfg_attr(not(all(unix, not(target_os = "macos"), not(target_os = "ios"))), allow(dead_code))]

use ferroui_printing::{
    Collation, Duplexing, OutputColor, PageMediaSize, PageOrientation, PageRange, PageResolution, PrintTicket,
    PrinterInfo, DIPS_PER_MILLIMETER,
};
use ferroui_base::Thickness;
use std::collections::HashMap;

/// The prefix of the id of the printer the portal's dialog chose: the token of the prepared
/// print follows it, so that `Print` prints with the dialog's choice without showing it again.
pub(crate) const PORTAL_PRINTER_PREFIX: &str = "ferroui:portal:";

/// A value of the page setup of the portal: a string or a number.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PortalValue {
    Str(String),
    Double(f64),
}

impl PortalValue {
    fn as_str(&self) -> Option<&str> {
        match self {
            PortalValue::Str(text) => Some(text),
            PortalValue::Double(_) => None,
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            PortalValue::Double(value) => Some(*value),
            PortalValue::Str(text) => text.trim().parse().ok(),
        }
    }
}

fn millimeters(dips: f64) -> f64 {
    (dips / DIPS_PER_MILLIMETER * 100.0).round() / 100.0
}

fn dips(millimeters: f64) -> f64 {
    millimeters * DIPS_PER_MILLIMETER
}

/// The name of an orientation in the settings and the page setup.
pub(crate) fn orientation_name(orientation: PageOrientation) -> &'static str {
    match orientation {
        PageOrientation::Portrait => "portrait",
        PageOrientation::Landscape => "landscape",
        PageOrientation::ReversePortrait => "reverse_portrait",
        PageOrientation::ReverseLandscape => "reverse_landscape",
    }
}

fn orientation_of(name: &str) -> Option<PageOrientation> {
    match name {
        "portrait" => Some(PageOrientation::Portrait),
        "landscape" => Some(PageOrientation::Landscape),
        "reverse_portrait" => Some(PageOrientation::ReversePortrait),
        "reverse_landscape" => Some(PageOrientation::ReverseLandscape),
        _ => None,
    }
}

/// The paper name of a media in the portal's settings: the PWG name without its dimensions
/// (`iso_a4`, `na_letter`), or `custom` for a size of no name.
pub(crate) fn paper_name(media: &PageMediaSize) -> String {
    match media.name {
        Some(name) => {
            let full = name.pwg_name();
            match full.rfind('_') {
                Some(index) if full[index + 1..].contains('x') => full[..index].to_string(),
                _ => full.to_string(),
            }
        }
        None => "custom".to_string(),
    }
}

fn yes_no(value: bool) -> String {
    if value { "true" } else { "false" }.to_string()
}

/// The print settings of a ticket (`GtkPrintSettings` keys, every value a string).
pub(crate) fn portal_settings(ticket: &PrintTicket) -> Vec<(&'static str, String)> {
    let media = &ticket.page_media_size;
    let mut settings = vec![
        ("orientation", orientation_name(ticket.page_orientation).to_string()),
        ("paper-format", paper_name(media)),
        ("paper-width", millimeters(media.width).to_string()),
        ("paper-height", millimeters(media.height).to_string()),
        ("n-copies", ticket.copy_count.max(1).to_string()),
        ("collate", yes_no(ticket.collation == Collation::Collated)),
        ("use-color", yes_no(ticket.output_color == OutputColor::Color)),
        (
            "duplex",
            match ticket.duplexing {
                Duplexing::OneSided => "simplex",
                Duplexing::TwoSidedLongEdge => "horizontal",
                Duplexing::TwoSidedShortEdge => "vertical",
            }
            .to_string(),
        ),
        ("resolution", ticket.page_resolution.x.to_string()),
        ("resolution-x", ticket.page_resolution.x.to_string()),
        ("resolution-y", ticket.page_resolution.y.to_string()),
        ("number-up", ticket.pages_per_sheet.max(1).to_string()),
    ];
    if ticket.page_ranges.is_empty() {
        settings.push(("print-pages", "all".to_string()));
    } else {
        settings.push(("print-pages", "ranges".to_string()));
        settings.push(("page-ranges", page_ranges_text(&ticket.page_ranges)));
    }
    settings
}

/// The page setup of a ticket (`GtkPageSetup` keys: the paper in millimetres in portrait, the
/// margins in millimetres, the orientation).
pub(crate) fn portal_page_setup(ticket: &PrintTicket) -> Vec<(&'static str, PortalValue)> {
    let media = &ticket.page_media_size;
    let name = paper_name(media);
    let margins = ticket.page_margins;
    vec![
        ("PPDName", PortalValue::Str(name.clone())),
        ("Name", PortalValue::Str(name)),
        ("DisplayName", PortalValue::Str(media.display_name())),
        ("Width", PortalValue::Double(millimeters(media.width))),
        ("Height", PortalValue::Double(millimeters(media.height))),
        ("MarginTop", PortalValue::Double(millimeters(margins.top))),
        ("MarginBottom", PortalValue::Double(millimeters(margins.bottom))),
        ("MarginLeft", PortalValue::Double(millimeters(margins.left))),
        ("MarginRight", PortalValue::Double(millimeters(margins.right))),
        ("Orientation", PortalValue::Str(orientation_name(ticket.page_orientation).to_string())),
    ]
}

/// Page ranges as the settings write them: 0-based, `0-2,4,7-` (an open end has no last page).
pub(crate) fn page_ranges_text(ranges: &[PageRange]) -> String {
    ranges
        .iter()
        .filter(|range| range.page_from >= 1)
        .map(|range| match range.page_to {
            Some(to) if to == range.page_from => format!("{}", range.page_from - 1),
            Some(to) => format!("{}-{}", range.page_from - 1, to.max(range.page_from) - 1),
            None => format!("{}-", range.page_from - 1),
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// The 1-based page ranges of the 0-based ranges of the settings; parts that are not ranges are
/// left out.
pub(crate) fn page_ranges_of(text: &str) -> Vec<PageRange> {
    let mut ranges = Vec::new();
    for part in text.split(',').map(str::trim).filter(|part| !part.is_empty()) {
        let range = match part.split_once('-') {
            None => part.parse::<usize>().ok().map(|page| PageRange::single(page + 1)),
            Some((from, to)) => {
                let Ok(from) = from.trim().parse::<usize>() else { continue };
                let to = to.trim();
                if to.is_empty() {
                    Some(PageRange::from_page(from + 1))
                } else {
                    to.parse::<usize>().ok().map(|to| PageRange::new(from + 1, to.max(from) + 1))
                }
            }
        };
        ranges.extend(range);
    }
    ranges
}

/// The ticket of what `PreparePrint` returned: each setting the dialog reports replaces the one
/// of `base`.
pub(crate) fn ticket_from_portal(
    base: &PrintTicket,
    settings: &HashMap<String, String>,
    page_setup: &HashMap<String, PortalValue>,
) -> PrintTicket {
    let mut ticket = base.clone();
    let setting = |key: &str| settings.get(key).map(|value| value.trim());
    let setup_number = |key: &str| page_setup.get(key).and_then(PortalValue::as_f64);
    let setting_number = |key: &str| setting(key).and_then(|value| value.parse::<f64>().ok());

    // The paper: the page setup's size (portrait, in millimetres), else the settings'.
    let size = match (setup_number("Width"), setup_number("Height")) {
        (Some(width), Some(height)) if width > 0.0 && height > 0.0 => Some((width, height)),
        _ => match (setting_number("paper-width"), setting_number("paper-height")) {
            (Some(width), Some(height)) if width > 0.0 && height > 0.0 => Some((width, height)),
            _ => None,
        },
    };
    if let Some((width, height)) = size {
        let media = PageMediaSize::custom(dips(width.min(height)), dips(width.max(height)));
        if !ticket.page_media_size.same_size(&media) {
            ticket.page_media_size = media;
        }
    }
    let orientation =
        page_setup.get("Orientation").and_then(PortalValue::as_str).or(setting("orientation")).and_then(orientation_of);
    if let Some(orientation) = orientation {
        ticket.page_orientation = orientation;
    }
    if let (Some(top), Some(bottom), Some(left), Some(right)) =
        (setup_number("MarginTop"), setup_number("MarginBottom"), setup_number("MarginLeft"), setup_number("MarginRight"))
    {
        ticket.page_margins = Thickness::new(dips(left.max(0.0)), dips(top.max(0.0)), dips(right.max(0.0)), dips(bottom.max(0.0)));
    }
    if let Some(copies) = setting("n-copies").and_then(|value| value.parse::<u32>().ok()) {
        ticket.copy_count = copies.max(1);
    }
    if let Some(collate) = setting("collate") {
        ticket.collation = if collate == "true" { Collation::Collated } else { Collation::Uncollated };
    }
    if let Some(color) = setting("use-color") {
        ticket.output_color = if color == "true" { OutputColor::Color } else { OutputColor::Grayscale };
    }
    match setting("duplex") {
        Some("simplex") => ticket.duplexing = Duplexing::OneSided,
        Some("horizontal") => ticket.duplexing = Duplexing::TwoSidedLongEdge,
        Some("vertical") => ticket.duplexing = Duplexing::TwoSidedShortEdge,
        _ => {}
    }
    let resolution = |key: &str| setting(key).and_then(|value| value.parse::<u32>().ok()).filter(|dpi| *dpi > 0);
    if let Some(x) = resolution("resolution-x").or(resolution("resolution")) {
        ticket.page_resolution = PageResolution::new(x, resolution("resolution-y").unwrap_or(x));
    }
    if let Some(number_up) = setting("number-up").and_then(|value| value.parse::<u32>().ok()).filter(|n| *n > 0) {
        ticket.pages_per_sheet = number_up;
    }
    match setting("print-pages") {
        Some("ranges") => ticket.page_ranges = setting("page-ranges").map(page_ranges_of).unwrap_or_default(),
        Some("all") => ticket.page_ranges.clear(),
        // The current page and a selection are the application's: the portal leaves them to it.
        _ => {}
    }
    ticket
}

/// The printer the portal's dialog chose: the token of the prepared print in its id, and the
/// name of the printer of the settings.
pub(crate) fn portal_printer(token: u32, settings: &HashMap<String, String>) -> PrinterInfo {
    let name = settings.get("printer").map(|name| name.trim()).filter(|name| !name.is_empty()).unwrap_or("System printer");
    PrinterInfo::new(format!("{PORTAL_PRINTER_PREFIX}{token}"), name)
}

/// The token of a printer the portal's dialog chose.
pub(crate) fn portal_token(printer: &PrinterInfo) -> Option<u32> {
    printer.id.strip_prefix(PORTAL_PRINTER_PREFIX)?.parse().ok()
}

/// How a portal request ended: its `response` code (0 success, 1 canceled, 2 other).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PortalResponse {
    Success,
    Canceled,
    Failed,
}

impl PortalResponse {
    pub(crate) fn of(code: u32) -> Self {
        match code {
            0 => PortalResponse::Success,
            1 => PortalResponse::Canceled,
            _ => PortalResponse::Failed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_printing::{millimeters_to_dips, PageMediaSizeName};

    fn map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect()
    }

    #[test]
    fn settings_and_page_setup_of_a_ticket() {
        let ticket = PrintTicket::default()
            .with_page_media_size(PageMediaSizeName::IsoA4)
            .with_page_orientation(PageOrientation::Landscape)
            .with_copy_count(2)
            .with_page_ranges(vec![PageRange::new(1, 3), PageRange::single(5), PageRange::from_page(8)])
            .with_page_margins(Thickness::uniform(millimeters_to_dips(10.0)));
        let settings: HashMap<&str, String> = portal_settings(&ticket).into_iter().collect();
        assert_eq!(settings["orientation"], "landscape");
        assert_eq!(settings["paper-format"], "iso_a4");
        assert_eq!(settings["paper-width"], "210");
        assert_eq!(settings["paper-height"], "297");
        assert_eq!(settings["n-copies"], "2");
        assert_eq!(settings["print-pages"], "ranges");
        assert_eq!(settings["page-ranges"], "0-2,4,7-");
        let page_setup: HashMap<&str, PortalValue> = portal_page_setup(&ticket).into_iter().collect();
        assert_eq!(page_setup["Name"], PortalValue::Str("iso_a4".into()));
        assert_eq!(page_setup["DisplayName"], PortalValue::Str("A4".into()));
        assert_eq!(page_setup["MarginLeft"], PortalValue::Double(10.0));
        assert_eq!(page_setup["Orientation"], PortalValue::Str("landscape".into()));

        assert_eq!(paper_name(&PageMediaSize::new(PageMediaSizeName::NorthAmericaLetter)), "na_letter");
        assert_eq!(paper_name(&PageMediaSize::custom(100.0, 200.0)), "custom");
        let all = portal_settings(&PrintTicket::default());
        assert!(all.contains(&("print-pages", "all".to_string())));
        assert!(!all.iter().any(|(key, _)| *key == "page-ranges"));
    }

    #[test]
    fn page_ranges_both_ways() {
        let ranges = vec![PageRange::new(1, 3), PageRange::single(5), PageRange::from_page(8)];
        assert_eq!(page_ranges_of(&page_ranges_text(&ranges)), ranges);
        assert_eq!(page_ranges_of(" 1 , 3-4, x, 6-5"), [PageRange::single(2), PageRange::new(4, 5), PageRange::single(7)]);
        assert!(page_ranges_of("").is_empty());
    }

    #[test]
    fn a_ticket_from_the_response() {
        let settings = map(&[
            ("n-copies", "3"),
            ("collate", "true"),
            ("use-color", "false"),
            ("duplex", "vertical"),
            ("resolution", "600"),
            ("number-up", "2"),
            ("print-pages", "ranges"),
            ("page-ranges", "1-2"),
            ("printer", "Office"),
        ]);
        let page_setup: HashMap<String, PortalValue> = [
            ("Width", PortalValue::Double(215.9)),
            ("Height", PortalValue::Double(279.4)),
            ("MarginTop", PortalValue::Double(5.0)),
            ("MarginBottom", PortalValue::Str("5".into())),
            ("MarginLeft", PortalValue::Double(5.0)),
            ("MarginRight", PortalValue::Double(5.0)),
            ("Orientation", PortalValue::Str("reverse_landscape".into())),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect();
        let ticket = ticket_from_portal(&PrintTicket::default(), &settings, &page_setup);
        assert_eq!(ticket.page_media_size.name, Some(PageMediaSizeName::NorthAmericaLetter));
        assert_eq!(ticket.page_orientation, PageOrientation::ReverseLandscape);
        assert!((ticket.page_margins.bottom - millimeters_to_dips(5.0)).abs() < 1e-9);
        assert_eq!(ticket.copy_count, 3);
        assert_eq!(ticket.collation, Collation::Collated);
        assert_eq!(ticket.output_color, OutputColor::Grayscale);
        assert_eq!(ticket.duplexing, Duplexing::TwoSidedShortEdge);
        assert_eq!(ticket.page_resolution, PageResolution::uniform(600));
        assert_eq!(ticket.pages_per_sheet, 2);
        assert_eq!(ticket.page_ranges, [PageRange::new(2, 3)]);

        let printer = portal_printer(42, &settings);
        assert_eq!((printer.id.as_str(), printer.display_name.as_str()), ("ferroui:portal:42", "Office"));
        assert_eq!(portal_token(&printer), Some(42));
        assert_eq!(portal_token(&PrinterInfo::save_as_pdf()), None);

        // Nothing reported keeps the ticket.
        let base = PrintTicket::default().with_copy_count(4);
        assert_eq!(ticket_from_portal(&base, &HashMap::new(), &HashMap::new()), base);
    }

    #[test]
    fn response_codes() {
        assert_eq!(PortalResponse::of(0), PortalResponse::Success);
        assert_eq!(PortalResponse::of(1), PortalResponse::Canceled);
        assert_eq!(PortalResponse::of(2), PortalResponse::Failed);
    }
}
