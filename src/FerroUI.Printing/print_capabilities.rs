//! `PrintCapabilities`: what a printer can do, shaped like WPF's `System.Printing.PrintCapabilities`,
//! and the validation of a ticket against it (WPF's `PrintQueue.MergeAndValidatePrintTicket`).

use crate::print_ticket::{
    Collation, Duplexing, OutputColor, PageMediaSize, PageMediaSizeName, PageOrientation, PageResolution, PrintTicket,
};
use ferroui_base::Thickness;

/// What a printer can do: the values each setting of a [`PrintTicket`] can take on it.
///
/// An empty list means that the printer does not report the setting; validation then leaves it
/// as the ticket has it.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintCapabilities {
    /// The media sizes.
    pub page_media_size_capability: Vec<PageMediaSize>,
    /// Whether the printer takes media of a size not in the list (a PDF, a roll printer).
    pub custom_page_media_size_capability: bool,
    /// The orientations.
    pub page_orientation_capability: Vec<PageOrientation>,
    /// Collated and uncollated copies.
    pub collation_capability: Vec<Collation>,
    /// One- and two-sided printing.
    pub duplexing_capability: Vec<Duplexing>,
    /// The colors of the output.
    pub output_color_capability: Vec<OutputColor>,
    /// The resolutions.
    pub page_resolution_capability: Vec<PageResolution>,
    /// The numbers of pages on one side of a sheet.
    pub pages_per_sheet_capability: Vec<u32>,
    /// The largest number of copies, `None` when the printer reports none.
    pub max_copy_count: Option<u32>,
    /// The smallest margins: the parts of the media the printer cannot print on (the imageable
    /// area of WPF's `PageImageableArea`), in DIPs, in portrait orientation.
    pub minimum_margins: Thickness,
}

impl Default for PrintCapabilities {
    /// Capabilities that report nothing: validation changes nothing but the impossible values
    /// (no copies, margins below zero).
    fn default() -> Self {
        Self {
            page_media_size_capability: Vec::new(),
            custom_page_media_size_capability: true,
            page_orientation_capability: Vec::new(),
            collation_capability: Vec::new(),
            duplexing_capability: Vec::new(),
            output_color_capability: Vec::new(),
            page_resolution_capability: Vec::new(),
            pages_per_sheet_capability: Vec::new(),
            max_copy_count: None,
            minimum_margins: Thickness::uniform(0.0),
        }
    }
}

/// A setting of a ticket that validation changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrintTicketSetting {
    PageMediaSize,
    PageOrientation,
    PageMargins,
    CopyCount,
    Collation,
    Duplexing,
    OutputColor,
    PageResolution,
    PageRanges,
    PageScaling,
    PagesPerSheet,
}

/// Whether validation had to change the ticket (WPF's `ConflictStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConflictStatus {
    /// The ticket fits the printer as it is.
    NoConflict,
    /// Settings the printer cannot do were changed to ones it can.
    ConflictResolved,
}

/// The result of [`PrintCapabilities::validate`] (WPF's `ValidationResult`).
#[derive(Clone, Debug, PartialEq)]
pub struct ValidationResult {
    /// The ticket, with every setting the printer can do.
    pub validated_print_ticket: PrintTicket,
    /// Whether settings were changed.
    pub conflict_status: ConflictStatus,
    /// The settings that were changed.
    pub changed_settings: Vec<PrintTicketSetting>,
}

impl PrintCapabilities {
    /// The capabilities of a printer that writes PDF: every standard media size and custom ones,
    /// both orientations, color and grayscale, any number of copies of one-sided pages, and no
    /// margins it cannot print on.
    pub fn pdf() -> Self {
        Self {
            page_media_size_capability: PageMediaSizeName::all().iter().copied().map(PageMediaSize::new).collect(),
            custom_page_media_size_capability: true,
            page_orientation_capability: vec![
                PageOrientation::Portrait,
                PageOrientation::Landscape,
                PageOrientation::ReversePortrait,
                PageOrientation::ReverseLandscape,
            ],
            collation_capability: vec![Collation::Collated, Collation::Uncollated],
            duplexing_capability: vec![Duplexing::OneSided],
            output_color_capability: vec![OutputColor::Color, OutputColor::Grayscale],
            page_resolution_capability: vec![PageResolution::uniform(300), PageResolution::uniform(600)],
            // A PDF has one page a sheet; a viewer prints several on a sheet itself.
            pages_per_sheet_capability: vec![1],
            max_copy_count: Some(999),
            minimum_margins: Thickness::uniform(0.0),
        }
    }

    /// Makes `ticket` fit the printer: each setting the printer cannot do becomes the closest one
    /// it can (the first of its list for an enumeration, the media of the nearest size, the
    /// nearest resolution, at most the largest number of copies, at least the smallest margins).
    ///
    /// Settings the printer does not report are kept; page ranges and scaling are applied by
    /// FerroUI and need no printer support. A custom size is kept where custom media is taken.
    pub fn validate(&self, ticket: &PrintTicket) -> ValidationResult {
        let mut validated = ticket.clone();
        let mut changed = Vec::new();

        // Media size.
        let media = &ticket.page_media_size;
        if !media.is_valid() {
            validated.page_media_size = self.page_media_size_capability.first().copied().unwrap_or_default();
            changed.push(PrintTicketSetting::PageMediaSize);
        } else if !self.page_media_size_capability.is_empty()
            && !self.page_media_size_capability.iter().any(|candidate| candidate.same_size(media))
            && !(media.name.is_none() && self.custom_page_media_size_capability)
        {
            let area = media.width * media.height;
            let nearest = self
                .page_media_size_capability
                .iter()
                .min_by(|a, b| {
                    let da = (a.width * a.height - area).abs();
                    let db = (b.width * b.height - area).abs();
                    da.total_cmp(&db)
                })
                .copied()
                .expect("the list is not empty");
            validated.page_media_size = nearest;
            changed.push(PrintTicketSetting::PageMediaSize);
        }

        fn pick<T: Copy + PartialEq>(list: &[T], value: T) -> Option<T> {
            if list.is_empty() || list.contains(&value) {
                None
            } else {
                Some(list[0])
            }
        }

        if let Some(value) = pick(&self.page_orientation_capability, ticket.page_orientation) {
            validated.page_orientation = value;
            changed.push(PrintTicketSetting::PageOrientation);
        }
        if let Some(value) = pick(&self.collation_capability, ticket.collation) {
            validated.collation = value;
            changed.push(PrintTicketSetting::Collation);
        }
        if let Some(value) = pick(&self.duplexing_capability, ticket.duplexing) {
            validated.duplexing = value;
            changed.push(PrintTicketSetting::Duplexing);
        }
        if let Some(value) = pick(&self.output_color_capability, ticket.output_color) {
            // Grayscale is the nearest to monochrome and the other way round.
            validated.output_color = match ticket.output_color {
                OutputColor::Monochrome if self.output_color_capability.contains(&OutputColor::Grayscale) => {
                    OutputColor::Grayscale
                }
                OutputColor::Grayscale if self.output_color_capability.contains(&OutputColor::Monochrome) => {
                    OutputColor::Monochrome
                }
                _ => value,
            };
            changed.push(PrintTicketSetting::OutputColor);
        }
        if !self.page_resolution_capability.is_empty()
            && !self.page_resolution_capability.contains(&ticket.page_resolution)
        {
            let wanted = ticket.page_resolution;
            let distance = |r: &PageResolution| {
                (i64::from(r.x) - i64::from(wanted.x)).abs() + (i64::from(r.y) - i64::from(wanted.y)).abs()
            };
            validated.page_resolution =
                *self.page_resolution_capability.iter().min_by_key(|r| distance(r)).expect("the list is not empty");
            changed.push(PrintTicketSetting::PageResolution);
        }
        if let Some(value) = pick(&self.pages_per_sheet_capability, ticket.pages_per_sheet) {
            validated.pages_per_sheet = value;
            changed.push(PrintTicketSetting::PagesPerSheet);
        }

        // Copies.
        let max_copies = self.max_copy_count.unwrap_or(u32::MAX).max(1);
        let copies = ticket.copy_count.clamp(1, max_copies);
        if copies != ticket.copy_count {
            validated.copy_count = copies;
            changed.push(PrintTicketSetting::CopyCount);
        }

        // Margins: at least the unprintable border, turned with the content, and never below
        // zero or not finite.
        let minimum = self.oriented_minimum_margins(validated.page_orientation);
        let fix = |value: f64, minimum: f64| if value.is_finite() { value.max(minimum).max(0.0) } else { minimum.max(0.0) };
        let margins = ticket.page_margins;
        let fixed = Thickness::new(
            fix(margins.left, minimum.left),
            fix(margins.top, minimum.top),
            fix(margins.right, minimum.right),
            fix(margins.bottom, minimum.bottom),
        );
        if fixed != margins {
            validated.page_margins = fixed;
            changed.push(PrintTicketSetting::PageMargins);
        }

        // Page ranges: an empty or backward range selects nothing and is dropped.
        let ranges: Vec<_> = ticket
            .page_ranges
            .iter()
            .copied()
            .filter(|range| range.page_from > 0 && range.page_to.is_none_or(|to| to >= range.page_from))
            .collect();
        if ranges != ticket.page_ranges {
            validated.page_ranges = ranges;
            changed.push(PrintTicketSetting::PageRanges);
        }

        let conflict_status = if changed.is_empty() { ConflictStatus::NoConflict } else { ConflictStatus::ConflictResolved };
        ValidationResult { validated_print_ticket: validated, conflict_status, changed_settings: changed }
    }

    /// The smallest margins in the orientation of the content: the unprintable border of the
    /// media is fixed to the media, so a landscape page has it turned.
    pub fn oriented_minimum_margins(&self, orientation: PageOrientation) -> Thickness {
        let m = self.minimum_margins;
        match orientation {
            PageOrientation::Portrait => m,
            // Turned a quarter counterclockwise: the left edge of the media is at the bottom.
            PageOrientation::Landscape => Thickness::new(m.top, m.right, m.bottom, m.left),
            PageOrientation::ReversePortrait => Thickness::new(m.right, m.bottom, m.left, m.top),
            PageOrientation::ReverseLandscape => Thickness::new(m.bottom, m.left, m.top, m.right),
        }
    }
}
