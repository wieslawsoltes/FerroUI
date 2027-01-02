//! Pivot tables: sums of the records of a list, by the values of its columns.
//!
//! A [`PivotCache`] has the records, and a [`PivotTable`] says what becomes of its fields. The
//! result is in the cells of the worksheet, as texts and numbers; `edit` writes them again after
//! each change.

mod aggregate;
mod cache;
mod filter;
mod layout;
mod looks;
mod query;
mod show;

pub use cache::{DateUnit, PivotValues};
pub use layout::{PivotButton, PivotCell, PivotLayout, PivotPart};
pub use looks::{built_in_pivot_style, TableLooks};
pub use query::PivotTarget;
pub(crate) use show::check_field_formula;

use crate::address::{CellRef, RangeRef};
use crate::calc::{compare_numbers, compare_texts, Key};
use crate::formula::StructureChange;
use crate::validation::ComparisonOperator;
use crate::value::{CellValue, ErrorKind};
use std::cmp::Ordering;
use std::sync::Arc;

/// A value of a field.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum PivotValue {
    #[default]
    Blank,
    Number(f64),
    /// A number that the cells of the source show as a date.
    Date(f64),
    Text(Arc<str>),
    Boolean(bool),
    Error(ErrorKind),
}

impl PivotValue {
    pub const fn number(&self) -> Option<f64> {
        match self {
            Self::Number(number) | Self::Date(number) => Some(*number),
            _ => None,
        }
    }

    pub fn to_cell(&self) -> CellValue {
        match self {
            Self::Blank => CellValue::Empty,
            Self::Number(number) | Self::Date(number) => CellValue::Number(*number),
            Self::Text(text) => CellValue::Text(text.clone()),
            Self::Boolean(value) => CellValue::Boolean(*value),
            Self::Error(error) => CellValue::Error(*error),
        }
    }

    pub fn from_cell(value: CellValue) -> Self {
        match value {
            CellValue::Empty => Self::Blank,
            CellValue::Number(number) => Self::Number(number),
            CellValue::Text(text) => Self::Text(text),
            CellValue::Boolean(value) => Self::Boolean(value),
            CellValue::Error(error) => Self::Error(error),
        }
    }

    /// Values with the same key are one item.
    pub(crate) fn key(&self) -> Key {
        Key::from(&self.to_cell())
    }

    /// The order of ascending items: numbers and dates, texts, logical values, errors, blanks.
    pub fn compare(&self, other: &Self) -> Ordering {
        let group = |value: &Self| match value {
            Self::Number(_) | Self::Date(_) => 0,
            Self::Text(_) => 1,
            Self::Boolean(_) => 2,
            Self::Error(_) => 3,
            Self::Blank => 4,
        };
        match (self, other) {
            (Self::Text(a), Self::Text(b)) => match (listed(a), listed(b)) {
                (Some(a), Some(b)) => a.cmp(&b),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                _ => compare_texts(a, b),
            },
            (Self::Boolean(a), Self::Boolean(b)) => a.cmp(b),
            _ => match (self.number(), other.number()) {
                (Some(a), Some(b)) => compare_numbers(a, b),
                _ => group(self).cmp(&group(other)),
            },
        }
    }
}

/// The place of a name of a month or a day of the week, which are sorted as a calendar has them.
fn listed(text: &str) -> Option<usize> {
    const LISTS: [&[&str]; 2] = [
        &["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"],
        &[
            "january",
            "february",
            "march",
            "april",
            "may",
            "june",
            "july",
            "august",
            "september",
            "october",
            "november",
            "december",
        ],
    ];
    if !(3..=9).contains(&text.len()) {
        return None;
    }
    let text = text.to_ascii_lowercase();
    LISTS.iter().enumerate().find_map(|(list, names)| {
        let place = names.iter().position(|name| *name == text || name[..3] == text)?;
        Some(list * 100 + place)
    })
}

/// Where the records of a cache come from.
#[derive(Clone, Debug, PartialEq)]
pub enum PivotSource {
    /// Cells of a worksheet, whose first row has the names of the fields.
    Range { sheet: Arc<str>, range: RangeRef },
    /// A table or a defined name.
    Name(Arc<str>),
    /// Something outside of the workbook. The records stay as they are.
    External,
}

/// The way in which a field of a cache sums up another one, or its own values.
#[derive(Clone, Debug, PartialEq)]
pub enum GroupKind {
    /// Ranges of numbers from `start` to `end`. What is less or greater is in items of its own.
    Numbers { start: f64, end: f64, interval: f64 },
    /// Units of dates from the day `start` up to the day before `end`; only days have an interval.
    Dates { unit: DateUnit, start: f64, end: f64, interval: f64 },
    /// The group of each item of the base field.
    Items(Vec<u32>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldGroup {
    /// The field whose records are grouped; it may be the field itself.
    pub base: u32,
    pub kind: GroupKind,
    /// Whether the start and the end follow the records when they are read again.
    pub is_auto: (bool, bool),
    pub items: Vec<PivotValue>,
}

/// A column of the records.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CacheField {
    pub name: Arc<str>,
    /// Each value of the records once.
    pub values: Vec<PivotValue>,
    /// The value of each record; empty for a field that is computed of others.
    pub records: Vec<u32>,
    /// The number format of the column.
    pub format: Option<Arc<str>>,
    /// The formula of a field that is calculated of the sums of others.
    pub formula: Option<Arc<str>>,
    pub group: Option<FieldGroup>,
    /// The field that groups the items of this one further.
    pub parent: Option<u32>,
}

impl FieldGroup {
    /// Whether items were put into groups, which have no order of their own.
    pub const fn is_of_items(&self) -> bool {
        matches!(self.kind, GroupKind::Items(_))
    }
}

impl CacheField {
    /// What the items of the field are: its groups if it has some.
    pub fn items(&self) -> &[PivotValue] {
        self.group.as_ref().map_or(&self.values, |group| &group.items)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PivotCache {
    pub id: u32,
    pub source: PivotSource,
    pub fields: Vec<CacheField>,
    /// How many records there are.
    pub count: usize,
    /// The records are read again when the file is opened.
    pub refresh_on_open: bool,
    /// The file has the records.
    pub saves_records: bool,
}

/// How numbers are summed up, in the order that several totals of an item have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PivotFunction {
    #[default]
    Sum,
    /// All values, whatever they are.
    Count,
    Average,
    Maximum,
    Minimum,
    Product,
    CountNumbers,
    StandardDeviation,
    StandardDeviationOfAll,
    Variance,
    VarianceOfAll,
}

impl PivotFunction {
    pub const ALL: [Self; 11] = [
        Self::Sum,
        Self::Count,
        Self::Average,
        Self::Maximum,
        Self::Minimum,
        Self::Product,
        Self::CountNumbers,
        Self::StandardDeviation,
        Self::StandardDeviationOfAll,
        Self::Variance,
        Self::VarianceOfAll,
    ];

    /// The name that value fields and subtotals show.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sum => "Sum",
            Self::Count | Self::CountNumbers => "Count",
            Self::Average => "Average",
            Self::Maximum => "Max",
            Self::Minimum => "Min",
            Self::Product => "Product",
            Self::StandardDeviation => "StdDev",
            Self::StandardDeviationOfAll => "StdDevp",
            Self::Variance => "Var",
            Self::VarianceOfAll => "Varp",
        }
    }
}

/// The subtotals of a field.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Subtotals {
    None,
    /// Each value with its own function.
    #[default]
    Automatic,
    Functions(Vec<PivotFunction>),
}

/// The order of the items of a field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PivotSort {
    /// As they are; new ones are at the end.
    #[default]
    Manual,
    Ascending,
    Descending,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PivotItem {
    /// The place of the value in [`CacheField::items`].
    pub value: u32,
    pub caption: Option<Arc<str>>,
    pub is_hidden: bool,
    /// The fields inside of it do not show.
    pub is_collapsed: bool,
}

/// What a pivot table does with a field of its cache.
#[derive(Clone, Debug, PartialEq)]
pub struct PivotField {
    pub caption: Option<Arc<str>>,
    /// The items in the order they show, if the field is or was on an axis.
    pub items: Vec<PivotItem>,
    /// Without `is_outline` an item is in one row with the first item inside of it.
    pub is_outline: bool,
    /// The items inside are in the same column, indented.
    pub is_compact: bool,
    pub subtotals: Subtotals,
    /// In outline form, automatic subtotals are in the row of the item.
    pub subtotals_on_top: bool,
    pub repeats_labels: bool,
    pub has_blank_rows: bool,
    pub has_page_breaks: bool,
    /// Items without records show too.
    pub shows_empty_items: bool,
    pub sort: PivotSort,
    /// The value field whose totals the items are sorted by.
    pub sort_by: Option<u32>,
    /// Several items of a field in the area of filters are chosen.
    pub has_several_items: bool,
    /// Items that come with new records show although others are hidden.
    pub shows_new_items: bool,
    pub format: Option<Arc<str>>,
}

impl Default for PivotField {
    fn default() -> Self {
        Self {
            caption: None,
            items: Vec::new(),
            is_outline: true,
            is_compact: true,
            subtotals: Subtotals::Automatic,
            subtotals_on_top: true,
            repeats_labels: false,
            has_blank_rows: false,
            has_page_breaks: false,
            shows_empty_items: false,
            sort: PivotSort::Manual,
            sort_by: None,
            has_several_items: false,
            shows_new_items: false,
            format: None,
        }
    }
}

impl PivotField {
    pub fn has_hidden_items(&self) -> bool {
        self.items.iter().any(|item| item.is_hidden)
    }
}

/// A place on an axis of a pivot table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AxisField {
    Field(u32),
    /// The names of the value fields, where there are several.
    Values,
}

/// A field above the table that filters all of it.
#[derive(Clone, Debug, PartialEq)]
pub struct PageField {
    pub field: u32,
    /// The place of the chosen item in [`PivotField::items`].
    pub item: Option<u32>,
}

/// How a value is shown beside others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShowAs {
    #[default]
    Normal,
    PercentOfTotal,
    PercentOfColumn,
    PercentOfRow,
    PercentOfParentRow,
    PercentOfParentColumn,
    /// These compare with an item of a base field.
    PercentOf,
    Difference,
    PercentDifference,
    /// These go along the items of a base field.
    PercentOfParent,
    RunningTotal,
    PercentRunningTotal,
    RankAscending,
    RankDescending,
    Index,
}

/// The item that a value is compared with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BaseItem {
    #[default]
    Previous,
    Next,
    /// A place in [`PivotField::items`].
    Item(u32),
}

/// A field in the area of values.
#[derive(Clone, Debug, PartialEq)]
pub struct ValueField {
    pub field: u32,
    pub name: Arc<str>,
    pub function: PivotFunction,
    pub show_as: ShowAs,
    pub base_field: u32,
    pub base_item: BaseItem,
    pub format: Option<Arc<str>>,
}

/// What a filter keeps of the items of a field.
#[derive(Clone, Debug, PartialEq)]
pub enum PivotCondition {
    /// The captions, with the wildcards `*` and `?`.
    Label {
        operator: ComparisonOperator,
        text: Arc<str>,
        other: Arc<str>,
    },
    /// The dates; `other` is the end of a range.
    Date {
        operator: ComparisonOperator,
        day: f64,
        other: f64,
    },
    /// A period such as `thisMonth`, or `M1` to `M12` and `Q1` to `Q4` of any year.
    Period(Arc<str>),
    /// The totals of a value field.
    Value {
        value: u32,
        operator: ComparisonOperator,
        number: f64,
        other: f64,
    },
    Top {
        value: u32,
        count: f64,
        unit: TopUnit,
        is_bottom: bool,
    },
}

/// What is counted for the first items.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TopUnit {
    #[default]
    Items,
    /// The items that make up this part of the total.
    Percent,
    /// The items that make up this sum.
    Sum,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PivotFilter {
    pub field: u32,
    pub condition: PivotCondition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PivotLineKind {
    Item,
    /// The total of an item: with the functions of the values, or with another one.
    Subtotal(Option<PivotFunction>),
    GrandTotal,
    Blank,
}

/// A row or a column of the result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotLine {
    pub kind: PivotLineKind,
    /// The items from the outermost field on, as places in [`PivotField::items`]; for
    /// [`AxisField::Values`] the place of the value.
    pub path: Vec<u32>,
    /// The value that the line is for, if the values are on this axis.
    pub value: u32,
}

/// How a pivot table looks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotStyleInfo {
    /// The name of a built-in style, such as `PivotStyleLight16`, or of one of the workbook.
    pub name: Option<Arc<str>>,
    pub row_headers: bool,
    pub column_headers: bool,
    pub row_stripes: bool,
    pub column_stripes: bool,
}

impl Default for PivotStyleInfo {
    fn default() -> Self {
        Self {
            name: Some("PivotStyleLight16".into()),
            row_headers: true,
            column_headers: true,
            row_stripes: false,
            column_stripes: false,
        }
    }
}

/// The options of a pivot table.
#[derive(Clone, Debug, PartialEq)]
pub struct PivotOptions {
    /// A row at the bottom and a column at the right with the totals of everything.
    pub has_total_row: bool,
    pub has_total_column: bool,
    /// What an error and a cell without records show.
    pub error_text: Option<Arc<str>>,
    pub empty_text: Option<Arc<str>>,
    /// The texts in the place of "Grand Total", "Row Labels", "Column Labels" and "Values".
    pub total_caption: Option<Arc<str>>,
    pub row_caption: Option<Arc<str>>,
    pub column_caption: Option<Arc<str>>,
    pub values_caption: Option<Arc<str>>,
    /// How much an item is indented in the item it belongs to.
    pub indent: u32,
    /// The names of fields and their buttons show.
    pub has_headers: bool,
    /// All fields of an axis have one caption and one button: "Row Labels" and "Column Labels".
    pub shares_captions: bool,
    /// Items with others inside have a button.
    pub has_expand_buttons: bool,
    /// A row with the word "Values" above the names of the values.
    pub has_values_row: bool,
    /// Labels are in the middle of the cells they belong to, which are one.
    pub merges_labels: bool,
    /// Columns get the width of their content.
    pub fits_columns: bool,
    pub keeps_formats: bool,
    /// Filters are beside each other first, and this many of them are in a row or a column.
    pub pages_across: bool,
    pub page_wrap: u32,
    /// The values are laid out as a compact or an outlined field is.
    pub values_are_compact: bool,
    pub values_are_outline: bool,
}

impl Default for PivotOptions {
    fn default() -> Self {
        Self {
            has_total_row: true,
            has_total_column: true,
            error_text: None,
            empty_text: None,
            total_caption: None,
            row_caption: None,
            column_caption: None,
            values_caption: None,
            indent: 1,
            has_headers: true,
            shares_captions: true,
            has_expand_buttons: true,
            has_values_row: false,
            merges_labels: false,
            fits_columns: true,
            keeps_formats: true,
            pages_across: false,
            page_wrap: 0,
            values_are_compact: true,
            values_are_outline: true,
        }
    }
}

/// A field that a slicer filters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlicedField {
    /// [`SlicerCache::name`](crate::slicer::SlicerCache::name)
    pub slicer: Arc<str>,
    /// The name of the field in the records.
    pub field: Arc<str>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PivotTable {
    pub name: Arc<str>,
    /// [`PivotCache::id`]
    pub cache: u32,
    /// The cells of the result, without those of the filters above.
    pub range: RangeRef,
    /// How many rows of headers and how many columns of labels are in it.
    pub header_rows: u32,
    pub label_columns: u32,
    /// Whether the first row of headers has only the captions of the fields.
    pub has_caption_row: bool,
    /// One for each field of the cache.
    pub fields: Vec<PivotField>,
    pub rows: Vec<AxisField>,
    pub columns: Vec<AxisField>,
    pub pages: Vec<PageField>,
    pub values: Vec<ValueField>,
    pub filters: Vec<PivotFilter>,
    pub row_lines: Arc<Vec<PivotLine>>,
    pub column_lines: Arc<Vec<PivotLine>>,
    pub style: PivotStyleInfo,
    pub options: PivotOptions,
    /// The slicers that filter it.
    pub slicers: Vec<SlicedField>,
    /// It has parts that the engine does not know, such as those of a cube: it stays as it is.
    pub is_fixed: bool,
}

/// The number of a field in names: "Sum of Price2" is for the second time.
fn free_name(stem: &str, is_taken: impl Fn(&str) -> bool) -> Arc<str> {
    if !is_taken(stem) {
        return stem.into();
    }
    (2..).map(|number| format!("{stem}{number}")).find(|name| !is_taken(name)).unwrap_or_default().into()
}

impl PivotTable {
    /// A table without fields at a cell.
    pub fn new(name: impl Into<Arc<str>>, cache: &PivotCache, at: CellRef) -> Self {
        Self {
            name: name.into(),
            cache: cache.id,
            range: RangeRef::cell(at),
            header_rows: 1,
            label_columns: 0,
            has_caption_row: true,
            fields: vec![PivotField::default(); cache.fields.len()],
            rows: Vec::new(),
            columns: Vec::new(),
            pages: Vec::new(),
            values: Vec::new(),
            filters: Vec::new(),
            row_lines: Arc::default(),
            column_lines: Arc::default(),
            style: PivotStyleInfo::default(),
            options: PivotOptions::default(),
            slicers: Vec::new(),
            is_fixed: false,
        }
    }

    /// The name that a field shows.
    pub fn field_name<'a>(&'a self, cache: &'a PivotCache, field: u32) -> &'a Arc<str> {
        let own = self.fields.get(field as usize).and_then(|field| field.caption.as_ref());
        own.unwrap_or_else(|| &cache.fields[field as usize].name)
    }

    /// Whether a field is in one of the areas other than that of the values.
    pub fn is_on_axis(&self, field: u32) -> bool {
        self.rows.contains(&AxisField::Field(field))
            || self.columns.contains(&AxisField::Field(field))
            || self.pages.iter().any(|page| page.field == field)
    }

    /// Gives a field an item for each value of the cache that has none, and sorts them if the
    /// field asks for an order.
    pub fn complete_items(&mut self, cache: &PivotCache, index: u32) {
        let (Some(field), Some(source)) = (self.fields.get_mut(index as usize), cache.fields.get(index as usize)) else {
            return;
        };
        let values = source.items();
        // Places among the items move with them.
        let value_at = |item: Option<u32>| item.and_then(|item| field.items.get(item as usize)).map(|item| item.value);
        let pages: Vec<_> = self.pages.iter().map(|page| value_at(page.item.filter(|_| page.field == index))).collect();
        let base = |value: &ValueField| match value.base_item {
            BaseItem::Item(item) if value.base_field == index => Some(item),
            _ => None,
        };
        let bases: Vec<_> = self.values.iter().map(|value| value_at(base(value))).collect();
        field.items.retain(|item| (item.value as usize) < values.len());
        let mut is_known = vec![false; values.len()];
        field.items.iter().for_each(|item| is_known[item.value as usize] = true);
        let is_first = field.items.is_empty();
        let is_hidden = !field.shows_new_items && field.has_hidden_items();
        let mut new: Vec<u32> = (0..values.len() as u32).filter(|value| !is_known[*value as usize]).collect();
        let order = |a: u32, b: u32| values[a as usize].compare(&values[b as usize]);
        // The groups of dates and numbers are in their order already.
        if source.group.is_none() || is_first && matches!(&source.group, Some(FieldGroup { kind: GroupKind::Items(_), .. })) {
            new.sort_by(|a, b| order(*a, *b));
        }
        let item = |value| PivotItem { value, is_hidden, ..Default::default() };
        field.items.extend(new.into_iter().map(item));
        if source.group.as_ref().is_none_or(|group| matches!(group.kind, GroupKind::Items(_))) {
            match field.sort {
                PivotSort::Manual => {}
                PivotSort::Ascending => field.items.sort_by(|a, b| order(a.value, b.value)),
                PivotSort::Descending => field.items.sort_by(|a, b| {
                    let blank = |item: &PivotItem| values[item.value as usize] == PivotValue::Blank;
                    blank(a).cmp(&blank(b)).then_with(|| order(b.value, a.value))
                }),
            }
        } else if field.sort != PivotSort::Manual {
            let is_descending = field.sort == PivotSort::Descending;
            field.items.sort_by_key(|item| if is_descending { u32::MAX - item.value } else { item.value });
        }
        let place = |value: u32| field.items.iter().position(|item| item.value == value).map(|at| at as u32);
        for (page, value) in self.pages.iter_mut().zip(pages) {
            page.item = value.map_or(page.item, place);
        }
        for (known, value) in self.values.iter_mut().zip(bases) {
            if let Some(value) = value {
                known.base_item = place(value).map_or(BaseItem::Previous, BaseItem::Item);
            }
        }
    }

    /// Takes a field off the axes.
    fn take_off(&mut self, field: u32) {
        self.rows.retain(|known| *known != AxisField::Field(field));
        self.columns.retain(|known| *known != AxisField::Field(field));
        self.pages.retain(|page| page.field != field);
    }

    /// Puts a field on the rows or the columns, at a place among those that are there.
    pub fn add_to_axis(&mut self, cache: &PivotCache, field: AxisField, is_rows: bool, place: usize) {
        match field {
            AxisField::Field(index) => {
                // A field is on one axis, and a filter of one item of it has an end there.
                if let Some(page) = self.pages.iter().find(|page| page.field == index) {
                    if let (Some(chosen), Some(known)) = (page.item, self.fields.get_mut(index as usize)) {
                        known.items.iter_mut().enumerate().for_each(|(at, item)| item.is_hidden = at != chosen as usize);
                    }
                }
                self.complete_items(cache, index);
                self.take_off(index);
            }
            AxisField::Values => {
                self.rows.retain(|known| *known != field);
                self.columns.retain(|known| *known != field);
            }
        }
        let axis = if is_rows { &mut self.rows } else { &mut self.columns };
        axis.insert(place.min(axis.len()), field);
    }

    /// Puts a field above the table, as a filter of all of it.
    pub fn add_to_pages(&mut self, cache: &PivotCache, field: u32, place: usize) {
        self.complete_items(cache, field);
        self.take_off(field);
        let has_hidden_items = self.fields[field as usize].has_hidden_items();
        self.fields[field as usize].has_several_items |= has_hidden_items;
        self.pages.insert(place.min(self.pages.len()), PageField { field, item: None });
        self.filters.retain(|filter| filter.field != field);
    }

    /// Takes a field off the axes, with its filters.
    pub fn remove_from_axis(&mut self, field: u32) {
        self.take_off(field);
        self.filters.retain(|filter| filter.field != field);
    }

    /// Sums up a field: numbers are added, and anything else is counted.
    pub fn add_value(&mut self, cache: &PivotCache, field: u32, place: usize) {
        let source = &cache.fields[field as usize];
        let is_numeric = source.formula.is_some()
            || !source.values.is_empty() && source.values.iter().all(|value| matches!(value, PivotValue::Number(_)));
        let function = if is_numeric { PivotFunction::Sum } else { PivotFunction::Count };
        let value = ValueField {
            field,
            name: self.free_value_name(cache, field, function, None),
            function,
            show_as: ShowAs::Normal,
            base_field: 0,
            base_item: BaseItem::Previous,
            format: None,
        };
        let place = place.min(self.values.len());
        self.shift_values(|value| value + u32::from(value as usize >= place));
        self.values.insert(place, value);
        self.place_values();
    }

    /// Takes a value away.
    pub fn remove_value(&mut self, place: usize) {
        if place >= self.values.len() {
            return;
        }
        self.values.remove(place);
        let of_it = |value: u32| value as usize == place;
        self.filters.retain(|filter| {
            !matches!(filter.condition, PivotCondition::Value { value, .. } | PivotCondition::Top { value, .. } if of_it(value))
        });
        for field in &mut self.fields {
            if field.sort_by.is_some_and(of_it) {
                field.sort_by = None;
            }
        }
        self.shift_values(|value| value - u32::from(value as usize > place));
        self.place_values();
    }

    /// Puts a value in another place among the values.
    pub fn move_value(&mut self, from: usize, to: usize) {
        if from >= self.values.len() {
            return;
        }
        let value = self.values.remove(from);
        let to = to.min(self.values.len());
        self.values.insert(to, value);
        self.shift_values(|value| match value as usize {
            old if old == from => to as u32,
            old => {
                let old = old - usize::from(old > from);
                (old + usize::from(old >= to)) as u32
            }
        });
    }

    fn shift_values(&mut self, shift: impl Fn(u32) -> u32) {
        for filter in &mut self.filters {
            if let PivotCondition::Value { value, .. } | PivotCondition::Top { value, .. } = &mut filter.condition {
                *value = shift(*value);
            }
        }
        for field in &mut self.fields {
            field.sort_by = field.sort_by.map(&shift);
        }
    }

    /// Several values need a place on an axis, and one has none. Totals are in their order.
    pub(crate) fn place_values(&mut self) {
        for field in &mut self.fields {
            if let Subtotals::Functions(functions) = &mut field.subtotals {
                functions.sort_unstable();
                functions.dedup();
            }
        }
        let is_there = self.rows.contains(&AxisField::Values) || self.columns.contains(&AxisField::Values);
        if self.values.len() < 2 {
            self.rows.retain(|field| *field != AxisField::Values);
            self.columns.retain(|field| *field != AxisField::Values);
        } else if !is_there {
            self.columns.push(AxisField::Values);
        }
    }

    /// A name such as "Sum of Price" that no other value and no field has.
    pub fn free_value_name(&self, cache: &PivotCache, field: u32, function: PivotFunction, own: Option<usize>) -> Arc<str> {
        let stem = format!("{} of {}", function.name(), cache.fields[field as usize].name);
        free_name(&stem, |name| {
            let is_same = |other: &str| other.eq_ignore_ascii_case(name);
            self.values.iter().enumerate().any(|(at, value)| Some(at) != own && is_same(&value.name))
                || cache.fields.iter().any(|field| is_same(&field.name))
        })
    }

    /// The cells of the filters above the table: how many rows, and for each filter its row and the
    /// column of its name, from the first of them.
    pub fn page_places(&self) -> (u32, Vec<(u32, u32)>) {
        let count = self.pages.len() as u32;
        let wrap = if self.options.page_wrap == 0 { count.max(1) } else { self.options.page_wrap };
        let places: Vec<_> = (0..count)
            .map(|at| {
                let (line, place) = (at / wrap, at % wrap);
                // Between two filters beside each other a column is free.
                if self.options.pages_across {
                    (line, place * 3)
                } else {
                    (place, line * 3)
                }
            })
            .collect();
        (places.iter().map(|(row, _)| row + 1).max().unwrap_or(0), places)
    }

    /// The cells of the filters above the table.
    pub fn page_range(&self) -> Option<RangeRef> {
        let (rows, places) = self.page_places();
        let width = places.iter().map(|(_, column)| column + 2).max()?;
        let row = self.range.start.row.checked_sub(rows + 1)?;
        let start = CellRef::new(row, self.range.start.column);
        Some(RangeRef { start, end: CellRef::new(row + rows - 1, start.column + width - 1) })
    }

    /// All cells of the table, with its filters.
    pub fn whole_range(&self) -> RangeRef {
        match self.page_range() {
            Some(pages) => RangeRef {
                start: pages.start,
                end: CellRef::new(self.range.end.row, self.range.end.column.max(pages.end.column)),
            },
            None => self.range,
        }
    }

    /// Whether no field has been put into the table.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.columns.is_empty() && self.pages.is_empty() && self.values.is_empty()
    }

    /// Whether a cell is one of the table or of its filters.
    pub fn contains(&self, cell: CellRef) -> bool {
        self.range.contains(cell) || self.page_range().is_some_and(|pages| pages.contains(cell))
    }

    /// Follows inserted and deleted cells; `false` where nothing is left of the table.
    pub(crate) fn change_structure(&mut self, change: StructureChange) -> bool {
        match change.apply_to_range(self.range) {
            Some(range) => {
                self.range = range;
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests;
