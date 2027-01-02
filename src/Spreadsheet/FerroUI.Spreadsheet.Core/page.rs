//! How a worksheet is printed.

use crate::address::{RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::calc::{areas_of, CalculationEnvironment};
use crate::workbook::{Workbook, PRINT_AREA, PRINT_TITLES};
use crate::worksheet::SheetId;
use std::ops::Range;

/// What prints at a place where the worksheet has an error.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintErrors {
    #[default]
    Displayed,
    Blank,
    Dash,
    NotAvailable,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintComments {
    #[default]
    None,
    AtEnd,
    AsDisplayed,
}

/// The left, middle and right part of a header or a footer come in one text with the codes of
/// Excel: `&L`, `&C`, `&R`, `&P` for the page and so on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeaderFooter {
    pub odd_header: String,
    pub odd_footer: String,
    pub even_header: String,
    pub even_footer: String,
    pub first_header: String,
    pub first_footer: String,
    pub different_odd_even: bool,
    pub different_first: bool,
    pub scale_with_document: bool,
    pub align_with_margins: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageSetup {
    /// The number of the paper size as printers know it: 1 is Letter and 9 is A4.
    pub paper_size: u32,
    pub is_landscape: bool,
    /// In percent; not used where the pages are fitted.
    pub scale: u32,
    /// The pages across and down that the worksheet is fitted to; 0 for as many as needed.
    pub fit_to: Option<(u32, u32)>,
    /// In inches: left, right, top, bottom, header and footer.
    pub margins: [f64; 6],
    pub first_page_number: Option<u32>,
    /// Pages go over to the right before they go down.
    pub over_then_down: bool,
    pub is_black_and_white: bool,
    pub is_draft: bool,
    pub print_grid_lines: bool,
    pub print_headings: bool,
    pub center_horizontally: bool,
    pub center_vertically: bool,
    pub comments: PrintComments,
    pub errors: PrintErrors,
    pub header_footer: HeaderFooter,
    /// The first rows of pages that were broken by hand.
    pub row_breaks: Vec<u32>,
    pub column_breaks: Vec<u32>,
}

impl Default for PageSetup {
    fn default() -> Self {
        Self {
            paper_size: 1,
            is_landscape: false,
            scale: 100,
            fit_to: None,
            margins: [0.7, 0.7, 0.75, 0.75, 0.3, 0.3],
            first_page_number: None,
            over_then_down: false,
            is_black_and_white: false,
            is_draft: false,
            print_grid_lines: false,
            print_headings: false,
            center_horizontally: false,
            center_vertically: false,
            comments: PrintComments::None,
            errors: PrintErrors::Displayed,
            header_footer: HeaderFooter { scale_with_document: true, align_with_margins: true, ..Default::default() },
            row_breaks: Vec::new(),
            column_breaks: Vec::new(),
        }
    }
}

/// The width and height in inches of a paper size, upright.
pub fn paper_dimensions(paper_size: u32) -> (f64, f64) {
    let millimeters = |width: f64, height: f64| (width / 25.4, height / 25.4);
    match paper_size {
        3 | 4 => (11.0, 17.0),
        5 => (8.5, 14.0),
        6 => (5.5, 8.5),
        7 => (7.25, 10.5),
        8 => millimeters(297.0, 420.0),
        9 | 10 => millimeters(210.0, 297.0),
        11 => millimeters(148.0, 210.0),
        12 => millimeters(250.0, 353.0),
        13 => millimeters(176.0, 250.0),
        14 => (8.5, 13.0),
        20 => (4.125, 9.5),
        27 => millimeters(110.0, 220.0),
        28 => millimeters(162.0, 229.0),
        66 => millimeters(420.0, 594.0),
        70 => millimeters(105.0, 148.0),
        _ => (8.5, 11.0),
    }
}

/// The rows and the columns that are repeated on every page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrintTitles {
    pub rows: Option<Range<u32>>,
    pub columns: Option<Range<u32>>,
}

impl Workbook {
    /// The cells of a worksheet that one of its own names stands for, such as [`PRINT_AREA`].
    pub fn ranges_of_name(&self, environment: &CalculationEnvironment, sheet: SheetId, name: &str) -> Vec<RangeRef> {
        let Some(name) = self.name_at(name, Some(sheet)).filter(|name| name.sheet == Some(sheet)) else {
            return Vec::new();
        };
        let areas = areas_of(self, environment, &name.expression, sheet).unwrap_or_default();
        areas.into_iter().filter(|area| area.sheet == sheet).map(|area| area.range).collect()
    }

    /// The ranges of a worksheet that are printed, each on pages of its own. Without any, all that is
    /// on the worksheet is.
    pub fn print_areas(&self, environment: &CalculationEnvironment, sheet: SheetId) -> Vec<RangeRef> {
        self.ranges_of_name(environment, sheet, PRINT_AREA)
    }

    pub fn print_titles(&self, environment: &CalculationEnvironment, sheet: SheetId) -> PrintTitles {
        let mut titles = PrintTitles::default();
        for range in self.ranges_of_name(environment, sheet, PRINT_TITLES) {
            if range.start.column == 0 && range.end.column == MAX_COLUMNS - 1 {
                titles.rows = Some(range.start.row..range.end.row + 1);
            } else if range.start.row == 0 && range.end.row == MAX_ROWS - 1 {
                titles.columns = Some(range.start.column..range.end.column + 1);
            }
        }
        titles
    }
}

#[cfg(test)]
mod tests {
    use crate::address::RangeRef;
    use crate::calc::CalculationEnvironment;
    use crate::workbook::{Workbook, PRINT_AREA, PRINT_TITLES};

    #[test]
    fn names_tell_what_is_printed() {
        let mut workbook = Workbook::default();
        let (sheet, environment) = (workbook.active_sheet, CalculationEnvironment::default());
        assert!(workbook.print_areas(&environment, sheet).is_empty());
        let ranges: Vec<RangeRef> = ["A1:B2", "D4:E9"].map(|range| range.parse().unwrap()).to_vec();
        workbook.set_sheet_name(sheet, PRINT_AREA, &ranges).unwrap();
        workbook.set_sheet_name(sheet, PRINT_TITLES, &[RangeRef::columns(0, 1), RangeRef::rows(2, 2)]).unwrap();
        assert_eq!(workbook.print_areas(&environment, sheet), ranges);
        let titles = workbook.print_titles(&environment, sheet);
        assert_eq!((titles.rows, titles.columns), (Some(2..3), Some(0..2)));
    }
}
