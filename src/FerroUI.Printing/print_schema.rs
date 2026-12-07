//! `PrintTicket` in the Print Schema of Windows (the XML of WPF's `PrintTicket` and of the job
//! ticket of an XPS document): the features a ticket has, with the keywords of the schema.

use crate::print_ticket::{
    Collation, Duplexing, OutputColor, PageMediaSize, PageMediaSizeName, PageOrientation, PrintTicket,
    DIPS_PER_MILLIMETER,
};
use std::fmt::Write as _;

/// The namespace of the framework of the Print Schema.
pub(crate) const PSF: &str = "http://schemas.microsoft.com/windows/2003/08/printing/printschemaframework";
/// The namespace of the keywords of the Print Schema.
pub(crate) const PSK: &str = "http://schemas.microsoft.com/windows/2003/08/printing/printschemakeywords";

/// The Print Schema keyword of a standard media size; `None` for a size the schema has no
/// keyword of (written as a custom size).
pub(crate) fn media_keyword(name: PageMediaSizeName) -> Option<&'static str> {
    use PageMediaSizeName::*;
    Some(match name {
        IsoA0 => "ISOA0",
        IsoA1 => "ISOA1",
        IsoA2 => "ISOA2",
        IsoA3 => "ISOA3",
        IsoA4 => "ISOA4",
        IsoA5 => "ISOA5",
        IsoA6 => "ISOA6",
        IsoA7 => "ISOA7",
        IsoA8 => "ISOA8",
        IsoA9 => "ISOA9",
        IsoA10 => "ISOA10",
        IsoB4 => "ISOB4",
        IsoB5 => "ISOB5Envelope",
        JisB4 => "JISB4",
        JisB5 => "JISB5",
        IsoC4Envelope => "ISOC4Envelope",
        IsoC5Envelope => "ISOC5Envelope",
        IsoC6Envelope => "ISOC6Envelope",
        IsoDLEnvelope => "ISODLEnvelope",
        NorthAmericaLetter => "NorthAmericaLetter",
        NorthAmericaLegal => "NorthAmericaLegal",
        NorthAmericaExecutive => "NorthAmericaExecutive",
        NorthAmericaStatement => "NorthAmericaStatement",
        NorthAmericaTabloid => "NorthAmericaTabloid",
        NorthAmericaGovernmentLetter => "NorthAmerica8x10",
        NorthAmericaNumber10Envelope => "NorthAmericaNumber10Envelope",
        NorthAmericaIndex3x5 => return None,
        NorthAmericaIndex4x6 => "NorthAmerica4x6",
        NorthAmerica5x7 => "NorthAmerica5x7",
    })
}

/// The standard media size of a Print Schema keyword.
#[allow(dead_code)] // The reader of saved tickets (#1897) uses it.
pub(crate) fn media_of_keyword(keyword: &str) -> Option<PageMediaSizeName> {
    PageMediaSizeName::all().iter().copied().find(|name| media_keyword(*name) == Some(keyword))
}

/// Microns, the unit of lengths of the Print Schema.
pub(crate) fn dips_to_microns(dips: f64) -> i64 {
    (dips / DIPS_PER_MILLIMETER * 1000.0).round() as i64
}

#[allow(dead_code)] // The reader of saved tickets (#1897) uses it.
pub(crate) fn microns_to_dips(microns: i64) -> f64 {
    microns as f64 / 1000.0 * DIPS_PER_MILLIMETER
}

fn feature(out: &mut String, name: &str, option: &str) {
    let _ = write!(out, "  <psf:Feature name=\"psk:{name}\">\n    <psf:Option name=\"psk:{option}\" />\n  </psf:Feature>\n");
}

fn integer(value: i64) -> String {
    format!("<psf:Value xsi:type=\"xsd:integer\">{value}</psf:Value>")
}

/// The ticket as a Print Schema print ticket: media size, orientation, copies, collation,
/// duplexing, output color and resolution. Margins, page ranges, scaling and pages per sheet are
/// applied by FerroUI and have no feature of their own here; they are kept in a namespace of
/// FerroUI that print schema readers ignore.
pub fn to_print_schema(ticket: &PrintTicket) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        out,
        "<psf:PrintTicket xmlns:psf=\"{PSF}\" xmlns:psk=\"{PSK}\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" xmlns:ferroui=\"https://github.com/ferroui/printing\" version=\"1\">"
    );

    let media: &PageMediaSize = &ticket.page_media_size;
    let option = match media.name.and_then(media_keyword) {
        Some(keyword) => format!("<psf:Option name=\"psk:{keyword}\">"),
        None => "<psf:Option name=\"ferroui:CustomMediaSize\">".to_string(),
    };
    let _ = write!(
        out,
        "  <psf:Feature name=\"psk:PageMediaSize\">\n    {option}\n      <psf:ScoredProperty name=\"psk:MediaSizeWidth\">{}</psf:ScoredProperty>\n      <psf:ScoredProperty name=\"psk:MediaSizeHeight\">{}</psf:ScoredProperty>\n    </psf:Option>\n  </psf:Feature>\n",
        integer(dips_to_microns(media.width)),
        integer(dips_to_microns(media.height))
    );

    let orientation = match ticket.page_orientation {
        PageOrientation::Portrait => "Portrait",
        PageOrientation::Landscape => "Landscape",
        PageOrientation::ReversePortrait => "ReversePortrait",
        PageOrientation::ReverseLandscape => "ReverseLandscape",
    };
    feature(&mut out, "PageOrientation", orientation);
    let _ = writeln!(
        out,
        "  <psf:ParameterInit name=\"psk:JobCopiesAllDocuments\">{}</psf:ParameterInit>",
        integer(i64::from(ticket.copy_count.max(1)))
    );
    feature(
        &mut out,
        "DocumentCollate",
        match ticket.collation {
            Collation::Collated => "Collated",
            Collation::Uncollated => "Uncollated",
        },
    );
    feature(
        &mut out,
        "JobDuplexAllDocumentsContiguously",
        match ticket.duplexing {
            Duplexing::OneSided => "OneSided",
            Duplexing::TwoSidedLongEdge => "TwoSidedLongEdge",
            Duplexing::TwoSidedShortEdge => "TwoSidedShortEdge",
        },
    );
    feature(
        &mut out,
        "PageOutputColor",
        match ticket.output_color {
            OutputColor::Color => "Color",
            OutputColor::Grayscale => "Grayscale",
            OutputColor::Monochrome => "Monochrome",
        },
    );
    let _ = write!(
        out,
        "  <psf:Feature name=\"psk:PageResolution\">\n    <psf:Option>\n      <psf:ScoredProperty name=\"psk:ResolutionX\">{}</psf:ScoredProperty>\n      <psf:ScoredProperty name=\"psk:ResolutionY\">{}</psf:ScoredProperty>\n    </psf:Option>\n  </psf:Feature>\n",
        integer(i64::from(ticket.page_resolution.x)),
        integer(i64::from(ticket.page_resolution.y))
    );
    out.push_str(&ferroui_parameters(ticket));
    out.push_str("</psf:PrintTicket>\n");
    out
}

/// The settings of a ticket FerroUI applies itself, as parameters of its own namespace.
pub(crate) fn ferroui_parameters(ticket: &PrintTicket) -> String {
    let margins = ticket.page_margins;
    let mut out = String::new();
    for (name, value) in [
        ("PageMarginLeft", margins.left),
        ("PageMarginTop", margins.top),
        ("PageMarginRight", margins.right),
        ("PageMarginBottom", margins.bottom),
    ] {
        let _ = writeln!(out, "  <psf:ParameterInit name=\"ferroui:{name}\">{}</psf:ParameterInit>", integer(dips_to_microns(value)));
    }
    let _ = writeln!(
        out,
        "  <psf:ParameterInit name=\"ferroui:PagesPerSheet\">{}</psf:ParameterInit>",
        integer(i64::from(ticket.pages_per_sheet))
    );
    let scaling = match ticket.page_scaling {
        crate::PageScaling::None => "None".to_string(),
        crate::PageScaling::ShrinkToFit => "ShrinkToFit".to_string(),
        crate::PageScaling::FitToPage => "FitToPage".to_string(),
        crate::PageScaling::Custom(percent) => format!("Custom:{percent}"),
    };
    let _ = writeln!(
        out,
        "  <psf:ParameterInit name=\"ferroui:PageScaling\"><psf:Value xsi:type=\"xsd:string\">{scaling}</psf:Value></psf:ParameterInit>"
    );
    if !ticket.page_ranges.is_empty() {
        let _ = writeln!(
            out,
            "  <psf:ParameterInit name=\"ferroui:PageRanges\"><psf:Value xsi:type=\"xsd:string\">{}</psf:Value></psf:ParameterInit>",
            crate::PageRange::format_list(&ticket.page_ranges)
        );
    }
    out
}
