//! `PrintTicket`: the settings of one print job, shaped like WPF's `System.Printing.PrintTicket`.
//!
//! Lengths are device-independent pixels (DIPs, 96 per inch), as WPF's ticket and FerroUI's
//! layout use. Page numbers are 1-based, as the ranges a user types.

use ferroui_base::{Rect, Size, Thickness};
use std::fmt;

/// The number of DIPs in an inch.
pub const DIPS_PER_INCH: f64 = 96.0;

/// The number of DIPs in a millimetre.
pub const DIPS_PER_MILLIMETER: f64 = DIPS_PER_INCH / 25.4;

/// Converts millimetres to DIPs.
#[inline]
pub fn millimeters_to_dips(millimeters: f64) -> f64 {
    millimeters * DIPS_PER_MILLIMETER
}

/// Converts inches to DIPs.
#[inline]
pub fn inches_to_dips(inches: f64) -> f64 {
    inches * DIPS_PER_INCH
}

/// The unit a media size is defined in: what its name says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MediaUnit {
    Millimeters,
    Inches,
}

/// A standard paper or envelope size (WPF's `PageMediaSizeName`): the ISO A, B and C series, the
/// JIS B series and the North American sizes.
///
/// Each name has the PWG self-describing name (PWG 5101.1) that IPP, CUPS and the Linux print
/// portal use ([`pwg_name`](Self::pwg_name)) and its size in portrait orientation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PageMediaSizeName {
    IsoA0,
    IsoA1,
    IsoA2,
    IsoA3,
    IsoA4,
    IsoA5,
    IsoA6,
    IsoA7,
    IsoA8,
    IsoA9,
    IsoA10,
    IsoB4,
    IsoB5,
    JisB4,
    JisB5,
    IsoC4Envelope,
    IsoC5Envelope,
    IsoC6Envelope,
    IsoDLEnvelope,
    NorthAmericaLetter,
    NorthAmericaLegal,
    NorthAmericaExecutive,
    NorthAmericaStatement,
    NorthAmericaTabloid,
    NorthAmericaGovernmentLetter,
    NorthAmericaNumber10Envelope,
    NorthAmericaIndex3x5,
    NorthAmericaIndex4x6,
    NorthAmerica5x7,
}

/// Every standard name, in the order a media list shows them.
const ALL_MEDIA: &[PageMediaSizeName] = &[
    PageMediaSizeName::IsoA4,
    PageMediaSizeName::NorthAmericaLetter,
    PageMediaSizeName::NorthAmericaLegal,
    PageMediaSizeName::IsoA3,
    PageMediaSizeName::IsoA5,
    PageMediaSizeName::IsoA6,
    PageMediaSizeName::NorthAmericaTabloid,
    PageMediaSizeName::NorthAmericaExecutive,
    PageMediaSizeName::NorthAmericaStatement,
    PageMediaSizeName::NorthAmericaGovernmentLetter,
    PageMediaSizeName::IsoB4,
    PageMediaSizeName::IsoB5,
    PageMediaSizeName::JisB4,
    PageMediaSizeName::JisB5,
    PageMediaSizeName::IsoA0,
    PageMediaSizeName::IsoA1,
    PageMediaSizeName::IsoA2,
    PageMediaSizeName::IsoA7,
    PageMediaSizeName::IsoA8,
    PageMediaSizeName::IsoA9,
    PageMediaSizeName::IsoA10,
    PageMediaSizeName::IsoC4Envelope,
    PageMediaSizeName::IsoC5Envelope,
    PageMediaSizeName::IsoC6Envelope,
    PageMediaSizeName::IsoDLEnvelope,
    PageMediaSizeName::NorthAmericaNumber10Envelope,
    PageMediaSizeName::NorthAmericaIndex3x5,
    PageMediaSizeName::NorthAmericaIndex4x6,
    PageMediaSizeName::NorthAmerica5x7,
];

impl PageMediaSizeName {
    /// Every standard name: the common office sizes first.
    pub fn all() -> &'static [PageMediaSizeName] {
        ALL_MEDIA
    }

    /// The size in portrait orientation, in its own unit.
    fn definition(self) -> (f64, f64, MediaUnit) {
        use MediaUnit::{Inches, Millimeters};
        use PageMediaSizeName::*;
        match self {
            IsoA0 => (841.0, 1189.0, Millimeters),
            IsoA1 => (594.0, 841.0, Millimeters),
            IsoA2 => (420.0, 594.0, Millimeters),
            IsoA3 => (297.0, 420.0, Millimeters),
            IsoA4 => (210.0, 297.0, Millimeters),
            IsoA5 => (148.0, 210.0, Millimeters),
            IsoA6 => (105.0, 148.0, Millimeters),
            IsoA7 => (74.0, 105.0, Millimeters),
            IsoA8 => (52.0, 74.0, Millimeters),
            IsoA9 => (37.0, 52.0, Millimeters),
            IsoA10 => (26.0, 37.0, Millimeters),
            IsoB4 => (250.0, 353.0, Millimeters),
            IsoB5 => (176.0, 250.0, Millimeters),
            JisB4 => (257.0, 364.0, Millimeters),
            JisB5 => (182.0, 257.0, Millimeters),
            IsoC4Envelope => (229.0, 324.0, Millimeters),
            IsoC5Envelope => (162.0, 229.0, Millimeters),
            IsoC6Envelope => (114.0, 162.0, Millimeters),
            IsoDLEnvelope => (110.0, 220.0, Millimeters),
            NorthAmericaLetter => (8.5, 11.0, Inches),
            NorthAmericaLegal => (8.5, 14.0, Inches),
            NorthAmericaExecutive => (7.25, 10.5, Inches),
            NorthAmericaStatement => (5.5, 8.5, Inches),
            NorthAmericaTabloid => (11.0, 17.0, Inches),
            NorthAmericaGovernmentLetter => (8.0, 10.0, Inches),
            NorthAmericaNumber10Envelope => (4.125, 9.5, Inches),
            NorthAmericaIndex3x5 => (3.0, 5.0, Inches),
            NorthAmericaIndex4x6 => (4.0, 6.0, Inches),
            NorthAmerica5x7 => (5.0, 7.0, Inches),
        }
    }

    /// The size in portrait orientation, in DIPs.
    pub fn size(self) -> Size {
        let (width, height, unit) = self.definition();
        match unit {
            MediaUnit::Millimeters => Size::new(millimeters_to_dips(width), millimeters_to_dips(height)),
            MediaUnit::Inches => Size::new(inches_to_dips(width), inches_to_dips(height)),
        }
    }

    /// The PWG self-describing media name (PWG 5101.1), as IPP, CUPS and the print portal name
    /// the size: `iso_a4_210x297mm`, `na_letter_8.5x11in`.
    pub fn pwg_name(self) -> &'static str {
        use PageMediaSizeName::*;
        match self {
            IsoA0 => "iso_a0_841x1189mm",
            IsoA1 => "iso_a1_594x841mm",
            IsoA2 => "iso_a2_420x594mm",
            IsoA3 => "iso_a3_297x420mm",
            IsoA4 => "iso_a4_210x297mm",
            IsoA5 => "iso_a5_148x210mm",
            IsoA6 => "iso_a6_105x148mm",
            IsoA7 => "iso_a7_74x105mm",
            IsoA8 => "iso_a8_52x74mm",
            IsoA9 => "iso_a9_37x52mm",
            IsoA10 => "iso_a10_26x37mm",
            IsoB4 => "iso_b4_250x353mm",
            IsoB5 => "iso_b5_176x250mm",
            JisB4 => "jis_b4_257x364mm",
            JisB5 => "jis_b5_182x257mm",
            IsoC4Envelope => "iso_c4_229x324mm",
            IsoC5Envelope => "iso_c5_162x229mm",
            IsoC6Envelope => "iso_c6_114x162mm",
            IsoDLEnvelope => "iso_dl_110x220mm",
            NorthAmericaLetter => "na_letter_8.5x11in",
            NorthAmericaLegal => "na_legal_8.5x14in",
            NorthAmericaExecutive => "na_executive_7.25x10.5in",
            NorthAmericaStatement => "na_invoice_5.5x8.5in",
            NorthAmericaTabloid => "na_ledger_11x17in",
            NorthAmericaGovernmentLetter => "na_govt-letter_8x10in",
            NorthAmericaNumber10Envelope => "na_number-10_4.125x9.5in",
            NorthAmericaIndex3x5 => "na_index-3x5_3x5in",
            NorthAmericaIndex4x6 => "na_index-4x6_4x6in",
            NorthAmerica5x7 => "na_5x7_5x7in",
        }
    }

    /// The name a print dialog shows.
    pub fn display_name(self) -> &'static str {
        use PageMediaSizeName::*;
        match self {
            IsoA0 => "A0",
            IsoA1 => "A1",
            IsoA2 => "A2",
            IsoA3 => "A3",
            IsoA4 => "A4",
            IsoA5 => "A5",
            IsoA6 => "A6",
            IsoA7 => "A7",
            IsoA8 => "A8",
            IsoA9 => "A9",
            IsoA10 => "A10",
            IsoB4 => "B4 (ISO)",
            IsoB5 => "B5 (ISO)",
            JisB4 => "B4 (JIS)",
            JisB5 => "B5 (JIS)",
            IsoC4Envelope => "Envelope C4",
            IsoC5Envelope => "Envelope C5",
            IsoC6Envelope => "Envelope C6",
            IsoDLEnvelope => "Envelope DL",
            NorthAmericaLetter => "Letter",
            NorthAmericaLegal => "Legal",
            NorthAmericaExecutive => "Executive",
            NorthAmericaStatement => "Statement",
            NorthAmericaTabloid => "Tabloid",
            NorthAmericaGovernmentLetter => "Government Letter",
            NorthAmericaNumber10Envelope => "Envelope #10",
            NorthAmericaIndex3x5 => "Index Card 3 x 5",
            NorthAmericaIndex4x6 => "Index Card 4 x 6",
            NorthAmerica5x7 => "5 x 7",
        }
    }

    /// The name of a PWG self-describing media name, if it is one of the standard names.
    pub fn from_pwg_name(name: &str) -> Option<PageMediaSizeName> {
        ALL_MEDIA.iter().copied().find(|media| media.pwg_name().eq_ignore_ascii_case(name))
    }

    /// The standard name whose portrait size is `size` (in either orientation) within half a
    /// millimetre: what a platform that reports sizes only is matched by.
    pub fn from_size(size: Size) -> Option<PageMediaSizeName> {
        let tolerance = millimeters_to_dips(0.5);
        let (short, long) = if size.width <= size.height { (size.width, size.height) } else { (size.height, size.width) };
        ALL_MEDIA.iter().copied().find(|media| {
            let media_size = media.size();
            (media_size.width - short).abs() <= tolerance && (media_size.height - long).abs() <= tolerance
        })
    }
}

impl fmt::Display for PageMediaSizeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// The size of the media (WPF's `PageMediaSize`): a standard name and its size, or a custom size.
/// The size is in portrait orientation, in DIPs; the ticket's orientation turns it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageMediaSize {
    /// The standard name, `None` for a custom size.
    pub name: Option<PageMediaSizeName>,
    /// The width, in DIPs.
    pub width: f64,
    /// The height, in DIPs.
    pub height: f64,
}

impl PageMediaSize {
    /// A standard size.
    pub fn new(name: PageMediaSizeName) -> Self {
        let size = name.size();
        Self { name: Some(name), width: size.width, height: size.height }
    }

    /// A custom size, in DIPs. A size that matches a standard size gets its name.
    pub fn custom(width: f64, height: f64) -> Self {
        let name = PageMediaSizeName::from_size(Size::new(width, height));
        Self { name, width, height }
    }

    /// A custom size, in millimetres.
    pub fn from_millimeters(width: f64, height: f64) -> Self {
        Self::custom(millimeters_to_dips(width), millimeters_to_dips(height))
    }

    /// The size, in DIPs.
    pub fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }

    /// Whether the size is valid: finite and positive on both axes.
    pub fn is_valid(&self) -> bool {
        self.width.is_finite() && self.height.is_finite() && self.width > 0.0 && self.height > 0.0
    }

    /// The PWG media name: the standard one, or a custom one (`custom_100x150mm_100x150mm`).
    pub fn pwg_name(&self) -> String {
        match self.name {
            Some(name) => name.pwg_name().to_string(),
            None => {
                let width = (self.width / DIPS_PER_MILLIMETER * 100.0).round() / 100.0;
                let height = (self.height / DIPS_PER_MILLIMETER * 100.0).round() / 100.0;
                format!("custom_{width}x{height}mm_{width}x{height}mm")
            }
        }
    }

    /// The name a print dialog shows: the standard name, or the size in millimetres.
    pub fn display_name(&self) -> String {
        match self.name {
            Some(name) => name.display_name().to_string(),
            None => format!(
                "{:.0} x {:.0} mm",
                self.width / DIPS_PER_MILLIMETER,
                self.height / DIPS_PER_MILLIMETER
            ),
        }
    }

    /// Whether `other` is the same size within half a millimetre.
    pub fn same_size(&self, other: &PageMediaSize) -> bool {
        let tolerance = millimeters_to_dips(0.5);
        (self.width - other.width).abs() <= tolerance && (self.height - other.height).abs() <= tolerance
    }
}

impl Default for PageMediaSize {
    /// A4: the default of most of the world. A platform provider fills the default of its
    /// printer (Letter in North America).
    fn default() -> Self {
        Self::new(PageMediaSizeName::IsoA4)
    }
}

impl From<PageMediaSizeName> for PageMediaSize {
    fn from(name: PageMediaSizeName) -> Self {
        Self::new(name)
    }
}

/// The orientation of the content on the media (WPF's `PageOrientation`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PageOrientation {
    #[default]
    Portrait,
    Landscape,
    /// Portrait, upside down.
    ReversePortrait,
    /// Landscape, turned the other way.
    ReverseLandscape,
}

impl PageOrientation {
    /// Whether the long edge of the media is horizontal.
    pub fn is_landscape(self) -> bool {
        matches!(self, PageOrientation::Landscape | PageOrientation::ReverseLandscape)
    }
}

/// Whether the copies of a document are collated (WPF's `Collation`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Collation {
    /// Each copy is printed whole before the next: 1, 2, 3, 1, 2, 3.
    #[default]
    Collated,
    /// The copies of each page are printed together: 1, 1, 2, 2, 3, 3.
    Uncollated,
}

/// Whether the sheets are printed on one side or both (WPF's `Duplexing`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Duplexing {
    #[default]
    OneSided,
    /// Both sides, turned on the long edge (books in portrait).
    TwoSidedLongEdge,
    /// Both sides, turned on the short edge (calendars in portrait).
    TwoSidedShortEdge,
}

/// The color of the output (WPF's `OutputColor`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OutputColor {
    #[default]
    Color,
    /// Shades of gray.
    Grayscale,
    /// Black and white only.
    Monochrome,
}

/// The resolution of the output, in dots per inch (WPF's `PageResolution`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PageResolution {
    /// Dots per inch, horizontally.
    pub x: u32,
    /// Dots per inch, vertically.
    pub y: u32,
}

impl PageResolution {
    /// A resolution of `x` by `y` dots per inch.
    pub const fn new(x: u32, y: u32) -> Self {
        Self { x, y }
    }

    /// The same resolution on both axes.
    pub const fn uniform(dpi: u32) -> Self {
        Self { x: dpi, y: dpi }
    }
}

impl Default for PageResolution {
    /// 600 dots per inch: the common resolution of office printers.
    fn default() -> Self {
        Self::uniform(600)
    }
}

/// How the pages are scaled onto the printable area of the media (WPF's `PageScalingFactor` and
/// WinUI's scaling option).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PageScaling {
    /// The pages are printed at their size.
    #[default]
    None,
    /// A page larger than the printable area is shrunk to fit it; a smaller one keeps its size.
    ShrinkToFit,
    /// Every page is scaled to fill the printable area, keeping its aspect ratio.
    FitToPage,
    /// The pages are scaled by a percentage (100 is their size).
    Custom(f64),
}

impl PageScaling {
    /// The scale of a page of `content` size in a printable area of `printable` size.
    pub fn scale_for(self, content: Size, printable: Size) -> f64 {
        let fit = || {
            if content.width <= 0.0 || content.height <= 0.0 {
                1.0
            } else {
                (printable.width / content.width).min(printable.height / content.height)
            }
        };
        match self {
            PageScaling::None => 1.0,
            PageScaling::ShrinkToFit => fit().min(1.0),
            PageScaling::FitToPage => fit(),
            PageScaling::Custom(percent) if percent.is_finite() && percent > 0.0 => percent / 100.0,
            PageScaling::Custom(_) => 1.0,
        }
    }
}

/// A range of pages, 1-based and inclusive (WPF's `PageRange`). An open range runs to the end of
/// the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PageRange {
    /// The first page.
    pub page_from: usize,
    /// The last page, `None` for the end of the document.
    pub page_to: Option<usize>,
}

/// An error of [`PageRange::parse_list`]: the text and where it is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRangeParseError {
    /// The part of the text that is not a page or a range.
    pub part: String,
}

impl fmt::Display for PageRangeParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "'{}' is not a page or a range of pages", self.part)
    }
}

impl std::error::Error for PageRangeParseError {}

impl PageRange {
    /// The pages `page_from` to `page_to`.
    pub const fn new(page_from: usize, page_to: usize) -> Self {
        Self { page_from, page_to: Some(page_to) }
    }

    /// One page.
    pub const fn single(page: usize) -> Self {
        Self { page_from: page, page_to: Some(page) }
    }

    /// The pages from `page_from` to the end of the document.
    pub const fn from_page(page_from: usize) -> Self {
        Self { page_from, page_to: None }
    }

    /// Whether `page` is in the range.
    pub fn contains(&self, page: usize) -> bool {
        page >= self.page_from && self.page_to.is_none_or(|to| page <= to)
    }

    /// Reads the ranges a user types: pages and ranges separated by commas or semicolons,
    /// `1-3, 5, 8-` (an open range runs to the end). Whitespace is ignored; an empty text is
    /// no range (every page). Page numbers start at 1 and a range does not run backwards.
    pub fn parse_list(text: &str) -> Result<Vec<PageRange>, PageRangeParseError> {
        let mut ranges = Vec::new();
        for part in text.split([',', ';']) {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            let error = || PageRangeParseError { part: trimmed.to_string() };
            let page = |value: &str| -> Result<usize, PageRangeParseError> {
                match value.trim().parse::<usize>() {
                    Ok(page) if page > 0 => Ok(page),
                    _ => Err(error()),
                }
            };
            let range = match trimmed.split_once(['-', '\u{2013}']) {
                Some((from, to)) => {
                    let from = page(from)?;
                    if to.trim().is_empty() {
                        PageRange::from_page(from)
                    } else {
                        let to = page(to)?;
                        if to < from {
                            return Err(error());
                        }
                        PageRange::new(from, to)
                    }
                }
                None => PageRange::single(page(trimmed)?),
            };
            ranges.push(range);
        }
        Ok(ranges)
    }

    /// The ranges as a user types them: `1-3, 5, 8-`.
    pub fn format_list(ranges: &[PageRange]) -> String {
        ranges.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
    }
}

impl fmt::Display for PageRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.page_to {
            Some(to) if to == self.page_from => write!(f, "{}", self.page_from),
            Some(to) => write!(f, "{}-{}", self.page_from, to),
            None => write!(f, "{}-", self.page_from),
        }
    }
}

/// The settings of a print job (WPF's `PrintTicket`): the media and its orientation, the margins,
/// the copies, collation, duplexing, color, resolution, the pages and how they are scaled and
/// laid out on the sheets.
///
/// A ticket is plain data: a print dialog edits it, [`PrintCapabilities::validate`] makes it fit
/// a printer, and the document is paginated for it.
///
/// [`PrintCapabilities::validate`]: crate::PrintCapabilities::validate
#[derive(Clone, Debug, PartialEq)]
pub struct PrintTicket {
    /// The size of the media.
    pub page_media_size: PageMediaSize,
    /// The orientation of the content on the media.
    pub page_orientation: PageOrientation,
    /// The margins around the printable area, in DIPs, in the orientation of the content.
    pub page_margins: Thickness,
    /// The number of copies, at least 1.
    pub copy_count: u32,
    /// Whether copies are collated.
    pub collation: Collation,
    /// One-sided or two-sided printing.
    pub duplexing: Duplexing,
    /// The color of the output.
    pub output_color: OutputColor,
    /// The resolution of raster output.
    pub page_resolution: PageResolution,
    /// The pages to print; empty for every page.
    pub page_ranges: Vec<PageRange>,
    /// How the pages are scaled onto the printable area.
    pub page_scaling: PageScaling,
    /// The number of pages on one side of a sheet: 1, 2, 4, 6, 9 or 16.
    pub pages_per_sheet: u32,
}

/// The margins of a new ticket: half an inch.
pub const DEFAULT_PAGE_MARGIN: f64 = DIPS_PER_INCH / 2.0;

impl Default for PrintTicket {
    fn default() -> Self {
        Self {
            page_media_size: PageMediaSize::default(),
            page_orientation: PageOrientation::Portrait,
            page_margins: Thickness::uniform(DEFAULT_PAGE_MARGIN),
            copy_count: 1,
            collation: Collation::Collated,
            duplexing: Duplexing::OneSided,
            output_color: OutputColor::Color,
            page_resolution: PageResolution::default(),
            page_ranges: Vec::new(),
            page_scaling: PageScaling::None,
            pages_per_sheet: 1,
        }
    }
}

impl PrintTicket {
    /// A ticket with the defaults: A4 portrait, half-inch margins, one copy.
    pub fn new() -> Self {
        Self::default()
    }

    /// The ticket with another media size.
    pub fn with_page_media_size(mut self, value: impl Into<PageMediaSize>) -> Self {
        self.page_media_size = value.into();
        self
    }

    /// The ticket with another orientation.
    pub fn with_page_orientation(mut self, value: PageOrientation) -> Self {
        self.page_orientation = value;
        self
    }

    /// The ticket with other margins, in DIPs.
    pub fn with_page_margins(mut self, value: Thickness) -> Self {
        self.page_margins = value;
        self
    }

    /// The ticket with another number of copies.
    pub fn with_copy_count(mut self, value: u32) -> Self {
        self.copy_count = value;
        self
    }

    /// The ticket with other page ranges.
    pub fn with_page_ranges(mut self, value: Vec<PageRange>) -> Self {
        self.page_ranges = value;
        self
    }

    /// The ticket with another scaling.
    pub fn with_page_scaling(mut self, value: PageScaling) -> Self {
        self.page_scaling = value;
        self
    }

    /// The size of a page in the orientation of the content, in DIPs: the media size, turned
    /// for a landscape orientation.
    pub fn page_size(&self) -> Size {
        let media = self.page_media_size.size();
        if self.page_orientation.is_landscape() {
            Size::new(media.height, media.width)
        } else {
            media
        }
    }

    /// The printable area of a page: the page without its margins, in DIPs, in the orientation
    /// of the content. Margins that leave no room give an empty area at the middle of the page.
    pub fn printable_area(&self) -> Rect {
        let page = self.page_size();
        let margins = self.page_margins;
        let width = (page.width - margins.left - margins.right).max(0.0);
        let height = (page.height - margins.top - margins.bottom).max(0.0);
        let x = if width > 0.0 { margins.left } else { page.width / 2.0 };
        let y = if height > 0.0 { margins.top } else { page.height / 2.0 };
        Rect::new(x, y, width, height)
    }

    /// The size, in device pixels, of a page at the ticket's resolution.
    pub fn page_pixel_size(&self) -> (u32, u32) {
        let page = self.page_size();
        let width = (page.width * f64::from(self.page_resolution.x) / DIPS_PER_INCH).ceil();
        let height = (page.height * f64::from(self.page_resolution.y) / DIPS_PER_INCH).ceil();
        (width.max(1.0) as u32, height.max(1.0) as u32)
    }

    /// Whether page `page` (1-based) is selected by the page ranges.
    pub fn includes_page(&self, page: usize) -> bool {
        self.page_ranges.is_empty() || self.page_ranges.iter().any(|range| range.contains(page))
    }

    /// The pages of a document of `page_count` pages to print, 1-based, in the order of the
    /// ranges (a page in two ranges is printed twice, as the user asked). Pages past the end of
    /// the document are left out.
    pub fn selected_pages(&self, page_count: usize) -> Vec<usize> {
        if self.page_ranges.is_empty() {
            return (1..=page_count).collect();
        }
        let mut pages = Vec::new();
        for range in &self.page_ranges {
            let to = range.page_to.unwrap_or(page_count).min(page_count);
            if range.page_from <= to {
                pages.extend(range.page_from..=to);
            }
        }
        pages
    }

    /// The pages in the order they are output for every copy, 1-based: the selected pages
    /// repeated [`copy_count`](Self::copy_count) times, whole copies one after the other when
    /// collated, the copies of each page together when not. For a spooler that makes the copies
    /// itself.
    pub fn output_sequence(&self, page_count: usize) -> Vec<usize> {
        let pages = self.selected_pages(page_count);
        let copies = self.copy_count.max(1) as usize;
        let mut sequence = Vec::with_capacity(pages.len() * copies);
        match self.collation {
            Collation::Collated => {
                for _ in 0..copies {
                    sequence.extend_from_slice(&pages);
                }
            }
            Collation::Uncollated => {
                for &page in &pages {
                    sequence.extend(std::iter::repeat_n(page, copies));
                }
            }
        }
        sequence
    }

    /// The grid of pages on one side of a sheet for [`pages_per_sheet`](Self::pages_per_sheet):
    /// columns and rows, more columns on a landscape sheet. A count that is not a standard one
    /// is one page per sheet.
    pub fn pages_per_sheet_grid(&self) -> (u32, u32) {
        let (a, b) = match self.pages_per_sheet {
            2 => (1, 2),
            4 => (2, 2),
            6 => (2, 3),
            9 => (3, 3),
            16 => (4, 4),
            _ => (1, 1),
        };
        // `a` columns by `b` rows on a portrait sheet; a landscape sheet turns the grid.
        if self.page_orientation.is_landscape() {
            (b, a)
        } else {
            (a, b)
        }
    }
}

impl PrintTicket {
    /// The ticket in the Print Schema of Windows (WPF's `PrintTicket` XML), to save and to hand
    /// to Windows' print path; FerroUI's own settings (margins, scaling, pages per sheet, page
    /// ranges) are parameters of its namespace, which other readers ignore.
    pub fn to_print_schema(&self) -> String {
        crate::print_schema::to_print_schema(self)
    }

    /// Reads a ticket saved with [`to_print_schema`](Self::to_print_schema), or written by WPF or
    /// Windows (the features a `PrintTicket` has).
    pub fn from_print_schema(xml: &str) -> Result<PrintTicket, crate::PrintTicketParseError> {
        crate::print_schema::from_print_schema(xml)
    }
}

