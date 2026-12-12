//! `PrintDialogModel`: the state of the managed print and page setup dialogs, a ticket edited
//! against the capabilities of the chosen printer.

use crate::print_capabilities::PrintCapabilities;
use crate::print_settings::{PageSetupOptions, PrintDialogOptions, PrintSettings};
use crate::print_ticket::{
    Collation, Duplexing, OutputColor, PageMediaSize, PageMediaSizeName, PageOrientation, PageRange, PageScaling,
    PrintTicket, DIPS_PER_MILLIMETER,
};
use crate::printer_info::PrinterInfo;
use ferroui_base::Thickness;

/// Which pages a print dialog prints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum PrintPageRangeMode {
    /// Every page.
    #[default]
    AllPages = 0,
    /// The page the user is at.
    CurrentPage = 1,
    /// The pages the user typed (`1-3, 5`).
    CustomRange = 2,
}

/// Why the settings of a dialog cannot be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrintDialogError {
    /// The custom page range is not a list of pages and ranges.
    InvalidPageRange(String),
    /// A page of the range is past the end of the document.
    PageOutOfRange { page: usize, page_count: usize },
    /// No printer to print to.
    NoPrinter,
}

/// The state of the managed print dialog (and, with [`is_page_setup`](Self::is_page_setup),
/// the page setup dialog): the printers and their capabilities, the chosen printer and a ticket
/// kept valid for it after every change.
#[derive(Clone, Debug)]
pub struct PrintDialogModel {
    printers: Vec<(PrinterInfo, PrintCapabilities)>,
    selected: usize,
    ticket: PrintTicket,
    range_mode: PrintPageRangeMode,
    custom_range: String,
    page_count: Option<usize>,
    current_page: Option<usize>,
    is_page_setup: bool,
}

impl PrintDialogModel {
    /// The model of a print dialog over `printers`: the printer of the initial settings, else
    /// the default one, else the first; the initial ticket made valid for it.
    pub fn new(printers: Vec<(PrinterInfo, PrintCapabilities)>, options: &PrintDialogOptions) -> Self {
        let initial = &options.initial_settings;
        let selected = initial
            .printer
            .as_ref()
            .and_then(|wanted| printers.iter().position(|(printer, _)| printer.id == wanted.id))
            .or_else(|| printers.iter().position(|(printer, _)| printer.is_default))
            .unwrap_or(0);
        let (range_mode, custom_range) = if initial.ticket.page_ranges.is_empty() {
            (PrintPageRangeMode::AllPages, String::new())
        } else {
            (PrintPageRangeMode::CustomRange, PageRange::format_list(&initial.ticket.page_ranges))
        };
        let mut model = Self {
            printers,
            selected,
            ticket: initial.ticket.clone(),
            range_mode,
            custom_range,
            page_count: options.page_count,
            current_page: options.current_page,
            is_page_setup: false,
        };
        model.revalidate();
        model
    }

    /// The model of a page setup dialog: media, orientation and margins for one printer.
    pub fn page_setup(printer: (PrinterInfo, PrintCapabilities), options: &PageSetupOptions) -> Self {
        let mut model = Self {
            printers: vec![printer],
            selected: 0,
            ticket: options.initial_ticket.clone(),
            range_mode: PrintPageRangeMode::AllPages,
            custom_range: String::new(),
            page_count: None,
            current_page: None,
            is_page_setup: true,
        };
        model.revalidate();
        model
    }

    /// Whether the model is the one of a page setup dialog.
    pub fn is_page_setup(&self) -> bool {
        self.is_page_setup
    }

    fn revalidate(&mut self) {
        if let Some((_, capabilities)) = self.printers.get(self.selected) {
            self.ticket = capabilities.validate(&self.ticket).validated_print_ticket;
        }
    }

    /// The printers.
    pub fn printers(&self) -> Vec<&PrinterInfo> {
        self.printers.iter().map(|(printer, _)| printer).collect()
    }

    /// The index of the chosen printer.
    pub fn selected_printer_index(&self) -> usize {
        self.selected
    }

    /// The chosen printer.
    pub fn selected_printer(&self) -> Option<&PrinterInfo> {
        self.printers.get(self.selected).map(|(printer, _)| printer)
    }

    /// Chooses a printer: the ticket is made valid for it.
    pub fn select_printer(&mut self, index: usize) {
        if index < self.printers.len() {
            self.selected = index;
            self.revalidate();
        }
    }

    /// The capabilities of the chosen printer.
    pub fn capabilities(&self) -> PrintCapabilities {
        self.printers.get(self.selected).map(|(_, capabilities)| capabilities.clone()).unwrap_or_default()
    }

    /// The ticket as edited, valid for the chosen printer.
    pub fn ticket(&self) -> &PrintTicket {
        &self.ticket
    }

    /// The media sizes to choose from: the printer's, or every standard one.
    pub fn media_choices(&self) -> Vec<PageMediaSize> {
        let listed = self.capabilities().page_media_size_capability;
        if listed.is_empty() {
            PageMediaSizeName::all().iter().copied().map(PageMediaSize::new).collect()
        } else {
            listed
        }
    }

    /// The orientations to choose from.
    pub fn orientation_choices(&self) -> Vec<PageOrientation> {
        or_all(self.capabilities().page_orientation_capability, &[PageOrientation::Portrait, PageOrientation::Landscape])
    }

    /// The duplexing modes to choose from.
    pub fn duplexing_choices(&self) -> Vec<Duplexing> {
        or_all(self.capabilities().duplexing_capability, &[Duplexing::OneSided])
    }

    /// The colors to choose from.
    pub fn output_color_choices(&self) -> Vec<OutputColor> {
        or_all(self.capabilities().output_color_capability, &[OutputColor::Color, OutputColor::Grayscale])
    }

    /// The numbers of pages per sheet to choose from.
    pub fn pages_per_sheet_choices(&self) -> Vec<u32> {
        or_all(self.capabilities().pages_per_sheet_capability, &[1])
    }

    /// The scalings to choose from.
    pub fn scaling_choices(&self) -> Vec<PageScaling> {
        vec![PageScaling::None, PageScaling::ShrinkToFit, PageScaling::FitToPage]
    }

    /// The largest number of copies.
    pub fn max_copy_count(&self) -> u32 {
        self.capabilities().max_copy_count.unwrap_or(999).max(1)
    }

    /// Whether the printer can collate (the choice is shown for more than one copy).
    pub fn can_collate(&self) -> bool {
        let collation = self.capabilities().collation_capability;
        collation.is_empty() || collation.contains(&Collation::Collated)
    }

    pub fn set_copy_count(&mut self, value: u32) {
        self.ticket.copy_count = value.clamp(1, self.max_copy_count());
        self.revalidate();
    }

    pub fn set_collated(&mut self, value: bool) {
        self.ticket.collation = if value { Collation::Collated } else { Collation::Uncollated };
        self.revalidate();
    }

    pub fn set_page_orientation(&mut self, value: PageOrientation) {
        self.ticket.page_orientation = value;
        self.revalidate();
    }

    pub fn set_page_media_size(&mut self, value: PageMediaSize) {
        self.ticket.page_media_size = value;
        self.revalidate();
    }

    pub fn set_duplexing(&mut self, value: Duplexing) {
        self.ticket.duplexing = value;
        self.revalidate();
    }

    pub fn set_output_color(&mut self, value: OutputColor) {
        self.ticket.output_color = value;
        self.revalidate();
    }

    pub fn set_pages_per_sheet(&mut self, value: u32) {
        self.ticket.pages_per_sheet = value;
        self.revalidate();
    }

    pub fn set_page_scaling(&mut self, value: PageScaling) {
        self.ticket.page_scaling = value;
        self.revalidate();
    }

    /// The margins, in millimetres (the same on every side when they are).
    pub fn margin_millimeters(&self) -> f64 {
        let margins = self.ticket.page_margins;
        let smallest = margins.left.min(margins.top).min(margins.right).min(margins.bottom);
        (smallest / DIPS_PER_MILLIMETER * 10.0).round() / 10.0
    }

    /// Sets every margin, in millimetres; the printer's unprintable border is the least.
    pub fn set_margin_millimeters(&mut self, value: f64) {
        let dips = value.max(0.0) * DIPS_PER_MILLIMETER;
        self.ticket.page_margins = Thickness::uniform(dips);
        self.revalidate();
    }

    /// The page range mode.
    pub fn range_mode(&self) -> PrintPageRangeMode {
        self.range_mode
    }

    /// Whether "current page" can be chosen.
    pub fn has_current_page(&self) -> bool {
        self.current_page.is_some()
    }

    pub fn set_range_mode(&mut self, value: PrintPageRangeMode) {
        self.range_mode = if value == PrintPageRangeMode::CurrentPage && self.current_page.is_none() {
            PrintPageRangeMode::AllPages
        } else {
            value
        };
    }

    /// The custom range as typed.
    pub fn custom_range(&self) -> &str {
        &self.custom_range
    }

    /// Sets the custom range text and chooses the custom range mode.
    pub fn set_custom_range(&mut self, text: impl Into<String>) {
        self.custom_range = text.into();
        self.range_mode = PrintPageRangeMode::CustomRange;
    }

    /// The pages to print as ranges, or why they cannot be printed.
    pub fn page_ranges(&self) -> Result<Vec<PageRange>, PrintDialogError> {
        match self.range_mode {
            PrintPageRangeMode::AllPages => Ok(Vec::new()),
            PrintPageRangeMode::CurrentPage => Ok(self.current_page.map(PageRange::single).into_iter().collect()),
            PrintPageRangeMode::CustomRange => {
                let ranges = PageRange::parse_list(&self.custom_range)
                    .map_err(|error| PrintDialogError::InvalidPageRange(error.part))?;
                if let Some(page_count) = self.page_count {
                    if let Some(range) = ranges.iter().find(|range| range.page_from > page_count) {
                        return Err(PrintDialogError::PageOutOfRange { page: range.page_from, page_count });
                    }
                }
                Ok(ranges)
            }
        }
    }

    /// The settings to print with: the chosen printer and the ticket with the page ranges.
    pub fn settings(&self) -> Result<PrintSettings, PrintDialogError> {
        let printer = self.selected_printer().cloned().ok_or(PrintDialogError::NoPrinter)?;
        let mut ticket = self.ticket.clone();
        ticket.page_ranges = if self.is_page_setup { self.ticket.page_ranges.clone() } else { self.page_ranges()? };
        Ok(PrintSettings::new(Some(printer), ticket))
    }

    /// The ticket the preview shows: the edited ticket without the page ranges, so that every
    /// page can be seen.
    pub fn preview_ticket(&self) -> PrintTicket {
        let mut ticket = self.ticket.clone();
        ticket.page_ranges.clear();
        ticket
    }
}

fn or_all<T: Copy>(listed: Vec<T>, all: &[T]) -> Vec<T> {
    if listed.is_empty() {
        all.to_vec()
    } else {
        listed
    }
}
