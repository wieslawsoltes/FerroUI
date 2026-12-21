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
pub(crate) fn media_of_keyword(keyword: &str) -> Option<PageMediaSizeName> {
    PageMediaSizeName::all().iter().copied().find(|name| media_keyword(*name) == Some(keyword))
}

/// Microns, the unit of lengths of the Print Schema.
pub(crate) fn dips_to_microns(dips: f64) -> i64 {
    (dips / DIPS_PER_MILLIMETER * 1000.0).round() as i64
}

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

/// Why a Print Schema ticket cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrintTicketParseError {
    pub message: String,
}

impl std::fmt::Display for PrintTicketParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the print ticket cannot be read: {}", self.message)
    }
}

impl std::error::Error for PrintTicketParseError {}

fn parse_error(message: impl Into<String>) -> PrintTicketParseError {
    PrintTicketParseError { message: message.into() }
}

/// The local part of a qualified name (`psk:ISOA4` is `ISOA4`).
fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// What a Print Schema document says: the option of each feature with its scored properties,
/// and the value of each parameter, by local names.
#[derive(Default, Debug)]
pub(crate) struct SchemaValues {
    pub options: Vec<(String, String, Vec<(String, String)>)>,
    pub parameters: Vec<(String, String)>,
}

impl SchemaValues {
    pub(crate) fn option(&self, feature: &str) -> Option<&(String, String, Vec<(String, String)>)> {
        self.options.iter().find(|(name, _, _)| name == feature)
    }

    pub(crate) fn parameter(&self, name: &str) -> Option<&str> {
        self.parameters.iter().find(|(n, _)| n == name).map(|(_, value)| value.as_str())
    }
}

/// Reads the features, options, scored properties and parameters of a Print Schema document,
/// whatever its prefixes. Only the structure the schema uses is read: elements, their `name`
/// attributes and the text of `Value` elements.
pub(crate) fn read_schema(xml: &str) -> Result<SchemaValues, PrintTicketParseError> {
    let mut values = SchemaValues::default();
    // The open elements: their local names and `name` attributes.
    let mut stack: Vec<(String, String)> = Vec::new();
    let mut rest = xml;
    let mut saw_ticket = false;
    while let Some(start) = rest.find('<') {
        let text = &rest[..start];
        if !text.trim().is_empty() && stack.last().is_some_and(|(element, _)| element == "Value") {
            let value = unescape(text.trim());
            // The value of a scored property, or of a parameter.
            let property = stack.iter().rev().find(|(element, _)| element == "ScoredProperty").map(|(_, name)| name.clone());
            let parameter = stack.iter().rev().find(|(element, _)| element == "ParameterInit").map(|(_, name)| name.clone());
            if let Some(property) = property {
                if let Some(option) = values.options.last_mut() {
                    option.2.push((property, value));
                }
            } else if let Some(parameter) = parameter {
                values.parameters.push((parameter, value));
            }
        }
        rest = &rest[start..];
        let end = rest.find('>').ok_or_else(|| parse_error("an unclosed tag"))?;
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if let Some(closing) = tag.strip_prefix('/') {
            let name = local(closing.trim());
            match stack.pop() {
                Some((open, _)) if open == name => {}
                _ => return Err(parse_error(format!("a closing tag of '{name}' without its opening tag"))),
            }
            continue;
        }
        let self_closing = tag.ends_with('/');
        let tag = tag.trim_end_matches('/');
        let element = local(tag.split_whitespace().next().unwrap_or("")).to_string();
        let name = tag
            .find("name=\"")
            .and_then(|at| tag[at + 6..].split('"').next())
            .map(|value| local(value).to_string())
            .unwrap_or_default();
        if element == "PrintTicket" {
            saw_ticket = true;
        }
        if element == "Option" {
            let feature = stack.iter().rev().find(|(e, _)| e == "Feature").map(|(_, n)| n.clone()).unwrap_or_default();
            values.options.push((feature, name.clone(), Vec::new()));
        }
        if !self_closing {
            stack.push((element, name));
        }
    }
    if !stack.is_empty() {
        return Err(parse_error("unclosed elements"));
    }
    if !saw_ticket {
        return Err(parse_error("no PrintTicket element"));
    }
    Ok(values)
}

/// Reads a ticket from the Print Schema (as `to_print_schema` writes it, and as WPF and Windows
/// write the features it has). A feature the document does not have keeps its default.
pub fn from_print_schema(xml: &str) -> Result<PrintTicket, PrintTicketParseError> {
    let values = read_schema(xml)?;
    let mut ticket = PrintTicket::default();
    let integer = |text: &str| text.trim().parse::<i64>().ok();

    if let Some((_, option, properties)) = values.option("PageMediaSize") {
        let property = |name: &str| properties.iter().find(|(n, _)| n == name).and_then(|(_, v)| integer(v));
        ticket.page_media_size = match (media_of_keyword(option), property("MediaSizeWidth"), property("MediaSizeHeight")) {
            (Some(name), _, _) => PageMediaSize::new(name),
            (None, Some(width), Some(height)) if width > 0 && height > 0 => {
                PageMediaSize::custom(microns_to_dips(width), microns_to_dips(height))
            }
            _ => return Err(parse_error(format!("the media size '{option}' has no dimensions"))),
        };
    }
    if let Some((_, option, _)) = values.option("PageOrientation") {
        ticket.page_orientation = match option.as_str() {
            "Landscape" => PageOrientation::Landscape,
            "ReversePortrait" => PageOrientation::ReversePortrait,
            "ReverseLandscape" => PageOrientation::ReverseLandscape,
            _ => PageOrientation::Portrait,
        };
    }
    if let Some(copies) = values.parameter("JobCopiesAllDocuments").or_else(|| values.parameter("DocumentCopiesAllPages")).and_then(integer) {
        ticket.copy_count = copies.clamp(1, i64::from(u32::MAX)) as u32;
    }
    if let Some((_, option, _)) = values.option("DocumentCollate").or_else(|| values.option("JobCollateAllDocuments")) {
        ticket.collation = if option == "Uncollated" { Collation::Uncollated } else { Collation::Collated };
    }
    if let Some((_, option, _)) = values.option("JobDuplexAllDocumentsContiguously").or_else(|| values.option("DocumentDuplex")) {
        ticket.duplexing = match option.as_str() {
            "TwoSidedLongEdge" => Duplexing::TwoSidedLongEdge,
            "TwoSidedShortEdge" => Duplexing::TwoSidedShortEdge,
            _ => Duplexing::OneSided,
        };
    }
    if let Some((_, option, _)) = values.option("PageOutputColor") {
        ticket.output_color = match option.as_str() {
            "Grayscale" => OutputColor::Grayscale,
            "Monochrome" => OutputColor::Monochrome,
            _ => OutputColor::Color,
        };
    }
    if let Some((_, _, properties)) = values.option("PageResolution") {
        let property = |name: &str| properties.iter().find(|(n, _)| n == name).and_then(|(_, v)| integer(v));
        if let (Some(x), Some(y)) = (property("ResolutionX"), property("ResolutionY")) {
            if x > 0 && y > 0 {
                ticket.page_resolution = crate::PageResolution::new(x as u32, y as u32);
            }
        }
    }
    let margin = |name: &str, default: f64| values.parameter(name).and_then(integer).map_or(default, microns_to_dips);
    let margins = ticket.page_margins;
    ticket.page_margins = ferroui_base::Thickness::new(
        margin("PageMarginLeft", margins.left),
        margin("PageMarginTop", margins.top),
        margin("PageMarginRight", margins.right),
        margin("PageMarginBottom", margins.bottom),
    );
    if let Some(pages) = values.parameter("PagesPerSheet").and_then(integer) {
        ticket.pages_per_sheet = pages.clamp(1, 16) as u32;
    }
    if let Some(scaling) = values.parameter("PageScaling") {
        ticket.page_scaling = match scaling {
            "ShrinkToFit" => crate::PageScaling::ShrinkToFit,
            "FitToPage" => crate::PageScaling::FitToPage,
            other => match other.strip_prefix("Custom:").and_then(|percent| percent.parse::<f64>().ok()) {
                Some(percent) => crate::PageScaling::Custom(percent),
                None => crate::PageScaling::None,
            },
        };
    }
    if let Some(ranges) = values.parameter("PageRanges") {
        ticket.page_ranges = crate::PageRange::parse_list(ranges).map_err(|error| parse_error(error.to_string()))?;
    }
    Ok(ticket)
}

fn escape_text(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Settings as a Print Schema ticket: the ticket and the printer (FerroUI's parameters
/// `PrinterId` and `PrinterName`).
pub(crate) fn settings_to_print_schema(settings: &crate::PrintSettings) -> String {
    let mut xml = to_print_schema(&settings.ticket);
    if let Some(printer) = &settings.printer {
        let parameters = format!(
            "  <psf:ParameterInit name=\"ferroui:PrinterId\"><psf:Value xsi:type=\"xsd:string\">{}</psf:Value></psf:ParameterInit>\n  <psf:ParameterInit name=\"ferroui:PrinterName\"><psf:Value xsi:type=\"xsd:string\">{}</psf:Value></psf:ParameterInit>\n",
            escape_text(&printer.id),
            escape_text(&printer.display_name)
        );
        let end = xml.rfind("</psf:PrintTicket>").unwrap_or(xml.len());
        xml.insert_str(end, &parameters);
    }
    xml
}

/// Settings from a Print Schema ticket written by [`settings_to_print_schema`].
pub(crate) fn settings_from_print_schema(xml: &str) -> Result<crate::PrintSettings, PrintTicketParseError> {
    let ticket = from_print_schema(xml)?;
    let values = read_schema(xml)?;
    let printer = values.parameter("PrinterId").map(|id| {
        let name = values.parameter("PrinterName").unwrap_or(id);
        crate::PrinterInfo::new(id, name)
    });
    Ok(crate::PrintSettings::new(printer, ticket))
}
