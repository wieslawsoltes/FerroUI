//! Lists of cells: sorting, filters and tables (`ListObjects`).

mod filters;
mod sorting;
mod tables;

use crate::range::Range;
use crate::sheets::SheetObject;
use ferroui_visualbasic_runtime::{ClassBuilder, Library};

/// What the recorder of macros writes the same statements with.
pub(crate) mod recorded {
    pub(crate) use super::filters::{text_of_condition, DYNAMIC_NAMES};
    pub(crate) use super::tables::TOTALS;
}

pub(crate) use sorting::SortPlans;
pub(crate) use tables::{style_name, table_of};

pub(crate) fn add_to_sheet(class: &mut ClassBuilder<'_, SheetObject>) {
    sorting::add_to_sheet(class);
    filters::add_to_sheet(class);
    tables::add_to_sheet(class);
}

pub(crate) fn add_to_range(class: &mut ClassBuilder<'_, Range>) {
    sorting::add_to_range(class);
    filters::add_to_range(class);
    tables::add_to_range(class);
}

pub(crate) fn add_to_workbook(class: &mut ClassBuilder<'_, crate::workbook::WorkbookObject>) {
    tables::add_to_workbook(class);
}

pub(crate) fn add(library: &mut Library) {
    sorting::add(library);
    filters::add(library);
    tables::add(library);
}
