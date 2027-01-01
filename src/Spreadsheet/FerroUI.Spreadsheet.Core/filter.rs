//! Filters and tables.

use crate::address::{CellRef, RangeRef};
use crate::conditional::Icon;
use crate::formula::{Expression, StructureChange};
use crate::style::{Color, StyleChange};
use crate::validation::ComparisonOperator;
use std::sync::Arc;

/// A condition of a custom filter. Texts may have the wildcards `*`, `?` and `~`.
#[derive(Clone, Debug, PartialEq)]
pub struct FilterCondition {
    pub operator: ComparisonOperator,
    pub value: Arc<str>,
}

/// A date of a filter by date, up to the unit that is given: a year, a month of it, a day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DateGroup {
    pub year: i32,
    pub month: Option<u32>,
    pub day: Option<u32>,
    pub hour: Option<u32>,
    pub minute: Option<u32>,
    pub second: Option<u32>,
}

/// The values of a column that stay visible.
#[derive(Clone, Debug, PartialEq)]
pub enum FilterCriteria {
    /// The texts that cells show, the dates, and whether empty cells stay.
    Values { values: Vec<Arc<str>>, dates: Vec<DateGroup>, blanks: bool },
    Custom { conditions: Vec<FilterCondition>, all: bool },
    Top { count: f64, is_percent: bool, is_bottom: bool, limit: Option<f64> },
    /// A condition such as `aboveAverage` or `thisMonth`, with the values a file has for it.
    Dynamic { name: Arc<str>, value: Option<f64>, maximum: Option<f64> },
    /// Cells with a fill color or a font color.
    Color { color: Color, is_font: bool },
    Icon(Option<Icon>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FilterColumn {
    /// Counted from the first column of the filter.
    pub column: u32,
    pub criteria: Option<FilterCriteria>,
    pub show_button: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SortBy {
    Value,
    CellColor(Color),
    FontColor(Color),
    Icon(Option<Icon>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SortKey {
    /// The column, or the row, whose cells are compared.
    pub range: RangeRef,
    pub by: SortBy,
    pub is_descending: bool,
    /// The items of a list whose order counts, such as the days of the week.
    pub custom_list: Option<Arc<str>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SortState {
    pub range: RangeRef,
    pub keys: Vec<SortKey>,
    pub case_sensitive: bool,
    /// Columns are sorted by the values of rows.
    pub by_columns: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AutoFilter {
    /// With the row of the headers.
    pub range: RangeRef,
    pub columns: Vec<FilterColumn>,
    pub sort: Option<SortState>,
}

impl AutoFilter {
    pub const fn new(range: RangeRef) -> Self {
        Self { range, columns: Vec::new(), sort: None }
    }

    pub(crate) fn change_range(&mut self, range: RangeRef, change: StructureChange) {
        let first = self.range.start.column;
        self.columns.retain_mut(|column| {
            let at = first + column.column;
            let moved = change.apply_to_range(RangeRef::columns(at, at));
            moved.map(|moved| column.column = moved.start.column - range.start.column).is_some()
        });
        if let Some(sort) = &mut self.sort {
            sort.keys.retain_mut(|key| change.apply_to_range(key.range).map(|range| key.range = range).is_some());
            match change.apply_to_range(sort.range) {
                Some(range) if !sort.keys.is_empty() => sort.range = range,
                _ => self.sort = None,
            }
        }
        self.range = range;
    }
}

/// What the total row of a column shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum TotalsFunction {
    #[default]
    None,
    Sum,
    Minimum,
    Maximum,
    Average,
    Count,
    CountNumbers,
    StandardDeviation,
    Variance,
    Custom(Arc<Expression>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableColumn {
    pub id: u32,
    pub name: Arc<str>,
    pub totals_label: Option<Arc<str>>,
    pub totals_function: TotalsFunction,
    /// The formula that new rows get.
    pub formula: Option<Arc<Expression>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableStyleInfo {
    /// The name of a built-in style, such as `TableStyleMedium2`, or of one of the workbook.
    pub name: Option<Arc<str>>,
    pub first_column: bool,
    pub last_column: bool,
    pub row_stripes: bool,
    pub column_stripes: bool,
}

impl Default for TableStyleInfo {
    fn default() -> Self {
        Self {
            name: Some("TableStyleMedium2".into()),
            first_column: false,
            last_column: false,
            row_stripes: true,
            column_stripes: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub id: u32,
    /// The name in formulas.
    pub name: Arc<str>,
    pub comment: Option<Arc<str>>,
    pub range: RangeRef,
    pub has_header: bool,
    pub has_totals: bool,
    pub columns: Vec<TableColumn>,
    pub filter: Option<AutoFilter>,
    pub style: TableStyleInfo,
}

impl Table {
    /// The rows between the headers and the totals.
    pub fn data_range(&self) -> Option<RangeRef> {
        let first = self.range.start.row + u32::from(self.has_header);
        let last = self.range.end.row.checked_sub(u32::from(self.has_totals))?;
        (first <= last).then(|| {
            RangeRef::new(CellRef::new(first, self.range.start.column), CellRef::new(last, self.range.end.column))
        })
    }

    pub fn column_named(&self, name: &str) -> Option<usize> {
        let name = name.to_lowercase();
        self.columns.iter().position(|column| column.name.to_lowercase() == name)
    }

    /// A name that no column has yet.
    pub fn free_column_name(&self, stem: &str) -> Arc<str> {
        let mut number = self.columns.len() + 1;
        loop {
            let name = format!("{stem}{number}");
            if self.column_named(&name).is_none() {
                return name.into();
            }
            number += 1;
        }
    }

    /// Follows inserted and deleted cells; `false` where nothing is left of the table.
    pub(crate) fn change_structure(&mut self, change: StructureChange) -> bool {
        let old = self.range;
        let Some(range) = change.apply_to_range(old) else { return false };
        match change {
            StructureChange::InsertColumns { at, count } if at > old.start.column && at <= old.end.column => {
                let place = (at - old.start.column) as usize;
                for offset in 0..count as usize {
                    let id = self.columns.iter().map(|column| column.id).max().unwrap_or(0) + 1;
                    let column = TableColumn { id, name: self.free_column_name("Column"), ..Default::default() };
                    self.columns.insert(place + offset, column);
                }
            }
            StructureChange::DeleteColumns { at, count } => {
                let first = at.max(old.start.column);
                let end = at.saturating_add(count).min(old.end.column + 1);
                if first < end {
                    let place = |column: u32| (column - old.start.column) as usize;
                    self.columns.drain(place(first)..place(end).min(self.columns.len()));
                }
            }
            StructureChange::DeleteRows { at, count } => {
                let is_deleted = |row: u32| row >= at && row - at < count;
                self.has_header &= !is_deleted(old.start.row);
                self.has_totals &= !is_deleted(old.end.row);
            }
            _ => {}
        }
        if let Some(filter) = &mut self.filter {
            match change.apply_to_range(filter.range) {
                Some(range) => filter.change_range(range, change),
                None => self.filter = None,
            }
        }
        self.range = range;
        true
    }
}

/// The parts of a table style, in the order they are applied: a later one covers an earlier one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TableStyleElement {
    WholeTable,
    FirstColumnStripe,
    SecondColumnStripe,
    FirstRowStripe,
    SecondRowStripe,
    LastColumn,
    FirstColumn,
    HeaderRow,
    TotalRow,
    FirstHeaderCell,
    LastHeaderCell,
    FirstTotalCell,
    LastTotalCell,
    /// A part that only pivot tables have, by its name in files.
    Pivot(u8),
}

/// The parts of pivot tables in a table style, as files name them.
pub const PIVOT_STYLE_ELEMENTS: [&str; 15] = [
    "firstSubtotalColumn",
    "secondSubtotalColumn",
    "thirdSubtotalColumn",
    "firstSubtotalRow",
    "secondSubtotalRow",
    "thirdSubtotalRow",
    "blankRow",
    "firstColumnSubheading",
    "secondColumnSubheading",
    "thirdColumnSubheading",
    "firstRowSubheading",
    "secondRowSubheading",
    "thirdRowSubheading",
    "pageFieldLabels",
    "pageFieldValues",
];

#[derive(Clone, Debug, PartialEq)]
pub struct TableStyle {
    pub name: Arc<str>,
    pub for_tables: bool,
    pub for_pivot_tables: bool,
    /// The parts and, for stripes, how many rows or columns a stripe has.
    pub elements: Vec<(TableStyleElement, u32, StyleChange)>,
}
