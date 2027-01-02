//! Reading the records of pivot tables, and grouping them.

use super::{
    AxisField, BaseItem, CacheField, FieldGroup, GroupKind, PageField, PivotCache, PivotField, PivotItem, PivotSource,
    PivotTable, PivotValue,
};
use crate::address::{CellRef, RangeRef};
use crate::calc::{number_text, Key};
use crate::date::DateSystem;
use crate::edit::{EditError, Result};
use crate::store::StyleId;
use crate::value::CellValue;
use crate::workbook::Workbook;
use crate::worksheet::Worksheet;
use rustc_hash::FxHashMap;
use std::borrow::Cow;
use std::sync::Arc;

/// A unit that dates and times are grouped by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DateUnit {
    Seconds,
    Minutes,
    Hours,
    Days,
    Months,
    Quarters,
    Years,
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
/// The most groups a field can have.
const MAX_GROUPS: f64 = 100_000.0;

impl DateUnit {
    pub const ALL: [Self; 7] = [Self::Seconds, Self::Minutes, Self::Hours, Self::Days, Self::Months, Self::Quarters, Self::Years];

    /// The name of a field with the groups.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Seconds => "Seconds",
            Self::Minutes => "Minutes",
            Self::Hours => "Hours",
            Self::Days => "Days",
            Self::Months => "Months",
            Self::Quarters => "Quarters",
            Self::Years => "Years",
        }
    }
}

/// A day as the labels of groups have it.
fn short_date(day: f64, dates: DateSystem) -> String {
    let date = dates.date(day.floor() as i64).unwrap_or(crate::Date { year: 1900, month: 1, day: 0 });
    format!("{}/{}/{}", date.month, date.day, date.year)
}

/// The days of a leap year before a month, counted from 0.
const DAYS_BEFORE: [u32; 12] = [0, 31, 60, 91, 121, 152, 182, 213, 244, 274, 305, 335];

impl GroupKind {
    /// The items of the groups, with one for what is before and one for what is after them.
    pub(crate) fn items(&self, are_integers: bool, dates: DateSystem) -> Vec<PivotValue> {
        let text = |text: String| PivotValue::Text(text.into());
        let mut items = Vec::new();
        match self {
            Self::Items(_) => {}
            Self::Numbers { start, end, interval } => {
                items.push(text(format!("<{}", number_text(*start))));
                let count = group_count(*start, *end, *interval);
                let is_whole = are_integers && start.fract() == 0.0 && interval.fract() == 0.0;
                for at in 0..count {
                    let first = start + f64::from(at) * interval;
                    let mut last = first + interval;
                    // The last group has the end too.
                    if at + 1 == count {
                        last = last.min(*end).max(first);
                    } else if is_whole {
                        last -= 1.0;
                    }
                    items.push(text(format!("{}-{}", number_text(first), number_text(last))));
                }
                items.push(text(format!(">{}", number_text(*end))));
            }
            Self::Dates { unit, start, end, interval } => {
                items.push(text(format!("<{}", short_date(*start, dates))));
                let two = |count: u32| (0..count).map(|number| text(format!(":{number:02}"))).collect::<Vec<_>>();
                match unit {
                    DateUnit::Seconds | DateUnit::Minutes => items.extend(two(60)),
                    DateUnit::Hours => items.extend((0..24).map(|hour| {
                        let half = if hour < 12 { "AM" } else { "PM" };
                        text(format!("{} {half}", (hour + 11) % 12 + 1))
                    })),
                    DateUnit::Days if *interval > 1.0 => {
                        for at in 0..group_count(*start, *end, *interval) {
                            let first = start + f64::from(at) * interval;
                            let last = (first + interval).min(end.max(first + 1.0)) - 1.0;
                            items.push(text(format!("{} - {}", short_date(first, dates), short_date(last, dates))));
                        }
                    }
                    DateUnit::Days => {
                        for (month, name) in MONTHS.iter().enumerate() {
                            let end = DAYS_BEFORE.get(month + 1).copied().unwrap_or(366);
                            items.extend((1..=end - DAYS_BEFORE[month]).map(|day| text(format!("{day}-{name}"))));
                        }
                    }
                    DateUnit::Months => items.extend(MONTHS.iter().map(|month| text((*month).to_owned()))),
                    DateUnit::Quarters => items.extend((1..=4).map(|quarter| text(format!("Qtr{quarter}")))),
                    DateUnit::Years => items.extend(years(*start, *end, dates).map(|year| text(year.to_string()))),
                }
                items.push(text(format!(">{}", short_date(*end, dates))));
            }
        }
        items
    }

    /// The place of a value in the items of [`Self::items`], of which there are `count`.
    fn place(&self, value: &PivotValue, count: u32, dates: DateSystem) -> u32 {
        let Some(number) = value.number() else { return 0 };
        let last = count.saturating_sub(1);
        match self {
            Self::Items(_) => 0,
            Self::Numbers { start, end, interval } => {
                if number < *start {
                    0
                } else if number > *end {
                    last
                } else {
                    let groups = group_count(*start, *end, *interval);
                    // A quotient such as 2.9999999999999996 is one of 3.
                    let quotient = (number - start) / interval;
                    let quotient = if (quotient.round() - quotient).abs() < 1e-9 { quotient.round() } else { quotient };
                    (quotient.floor() as u32).min(groups - 1) + 1
                }
            }
            Self::Dates { unit, start, end, interval } => {
                if number < *start {
                    return 0;
                }
                if number >= *end {
                    return last;
                }
                let day = number.floor();
                let seconds = ((number - day) * 86_400.0).round() as u32;
                let Some(date) = dates.date(day as i64) else { return 0 };
                let place = match unit {
                    DateUnit::Seconds => seconds % 60,
                    DateUnit::Minutes => seconds / 60 % 60,
                    DateUnit::Hours => seconds / 3600 % 24,
                    DateUnit::Days if *interval > 1.0 => ((day - start.floor()) / interval).floor() as u32,
                    DateUnit::Days => DAYS_BEFORE[date.month as usize - 1] + date.day.max(1) - 1,
                    DateUnit::Months => date.month - 1,
                    DateUnit::Quarters => (date.month - 1) / 3,
                    DateUnit::Years => (date.year - years(*start, *end, dates).next().unwrap_or(date.year)).max(0) as u32,
                };
                (place + 1).min(last)
            }
        }
    }
}

fn group_count(start: f64, end: f64, interval: f64) -> u32 {
    if interval <= 0.0 || !interval.is_finite() || end <= start {
        return 1;
    }
    ((end - start) / interval - 1e-9).ceil().clamp(1.0, MAX_GROUPS) as u32
}

fn years(start: f64, end: f64, dates: DateSystem) -> std::ops::RangeInclusive<i32> {
    let year = |day: f64| dates.date(day as i64).map_or(1900, |date| date.year);
    // The end is not in the groups.
    year(start)..=year((end - 1.0).max(start)).max(year(start))
}

impl FieldGroup {
    /// The item that each value of the base field belongs to.
    pub(crate) fn places(&self, base: &CacheField, dates: DateSystem) -> Vec<u32> {
        let count = self.items.len() as u32;
        match &self.kind {
            GroupKind::Items(places) => {
                (0..base.values.len()).map(|value| places.get(value).copied().unwrap_or(0).min(count.max(1) - 1)).collect()
            }
            kind => base.values.iter().map(|value| kind.place(value, count, dates)).collect(),
        }
    }

    /// Adjusts the groups to other values of the base field.
    fn follow(&self, old: &CacheField, new: &CacheField, dates: DateSystem) -> Self {
        let mut group = self.clone();
        let numbers = || new.values.iter().filter_map(PivotValue::number);
        let limits = (numbers().fold(f64::INFINITY, f64::min), numbers().fold(f64::NEG_INFINITY, f64::max));
        let has_numbers = limits.0 <= limits.1;
        match &mut group.kind {
            GroupKind::Items(places) => {
                let known: FxHashMap<Key, u32> =
                    old.values.iter().zip(places.iter()).map(|(value, place)| (value.key(), *place)).collect();
                *places = new
                    .values
                    .iter()
                    .map(|value| {
                        known.get(&value.key()).copied().unwrap_or_else(|| {
                            group.items.push(value.clone());
                            group.items.len() as u32 - 1
                        })
                    })
                    .collect();
                return group;
            }
            GroupKind::Numbers { start, end, .. } if has_numbers => {
                *start = if group.is_auto.0 { limits.0 } else { *start };
                *end = if group.is_auto.1 { limits.1 } else { *end };
            }
            GroupKind::Dates { start, end, .. } if has_numbers => {
                *start = if group.is_auto.0 { limits.0.floor() } else { *start };
                *end = if group.is_auto.1 { limits.1.floor() + 1.0 } else { *end };
            }
            _ => {}
        }
        group.items =
            group.kind.items(new.values.iter().filter_map(PivotValue::number).all(|number| number.fract() == 0.0), dates);
        group
    }
}

/// Values that are kept once, for records to refer to them.
#[derive(Clone, Debug, Default)]
pub struct PivotValues {
    values: Vec<PivotValue>,
    known: FxHashMap<Key, u32>,
}

impl PivotValues {
    pub fn new(values: Vec<PivotValue>) -> Self {
        let mut known = FxHashMap::default();
        for (value, place) in values.iter().zip(0..) {
            known.entry(value.key()).or_insert(place);
        }
        Self { values, known }
    }

    /// The place of a value, which is added if it is new.
    pub fn place(&mut self, value: PivotValue) -> u32 {
        *self.known.entry(value.key()).or_insert_with(|| {
            self.values.push(value);
            self.values.len() as u32 - 1
        })
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn into_values(self) -> Vec<PivotValue> {
        self.values
    }
}

/// Collects the values of a column, each once.
struct Collector<'a> {
    workbook: &'a Workbook,
    values: PivotValues,
    records: Vec<u32>,
    /// Texts of a file are shared: the same one needs no look at its letters.
    texts: FxHashMap<*const u8, u32>,
    /// Whether the cells of a style show dates.
    dates: FxHashMap<StyleId, bool>,
}

impl Collector<'_> {
    fn place(&mut self, value: CellValue, style: StyleId) -> u32 {
        let text = value.as_text().map(str::as_ptr);
        if let Some(place) = text.and_then(|text| self.texts.get(&text)) {
            return *place;
        }
        let value = match value {
            CellValue::Number(number) => {
                let workbook = self.workbook;
                let is_date = self.dates.entry(style).or_insert_with(|| workbook.styles.number_format(style).is_date());
                if *is_date {
                    PivotValue::Date(number)
                } else {
                    PivotValue::Number(number)
                }
            }
            value => PivotValue::from_cell(value),
        };
        let place = self.values.place(value);
        if let Some(text) = text {
            self.texts.insert(text, place);
        }
        place
    }
}

fn read_column(workbook: &Workbook, sheet: &Worksheet, range: RangeRef, name: Arc<str>) -> CacheField {
    let count = range.row_count() as usize;
    let mut collector = Collector {
        workbook,
        values: PivotValues::default(),
        records: Vec::with_capacity(count),
        texts: FxHashMap::default(),
        dates: FxHashMap::default(),
    };
    let mut style = None;
    let fill = |collector: &mut Collector<'_>, until: usize| {
        if collector.records.len() < until {
            let blank = collector.place(CellValue::Empty, StyleId::default());
            collector.records.resize(until, blank);
        }
    };
    sheet.cells.for_each_cell(range, |cell, content| {
        if content.value.is_empty() {
            return;
        }
        fill(&mut collector, (cell.row - range.start.row) as usize);
        style.get_or_insert(content.style);
        let place = collector.place(content.value, content.style);
        collector.records.push(place);
    });
    fill(&mut collector, count);
    let format = style.map(|style| workbook.styles.number_format(style).code().to_owned()).filter(|code| code != "General");
    CacheField {
        name,
        values: collector.values.into_values(),
        records: collector.records,
        format: format.map(Into::into),
        ..Default::default()
    }
}

impl Workbook {
    /// The cells that a source of records is now.
    pub fn pivot_source(&self, source: &PivotSource) -> Option<(&Worksheet, RangeRef)> {
        let (sheet, range) = match source {
            PivotSource::Range { sheet, range } => (self.sheet_named(sheet)?, *range),
            PivotSource::Name(name) => match self.table_named(name) {
                Some((sheet, table)) => {
                    // The totals are no record.
                    let end = table.range.end.row - u32::from(table.has_totals);
                    (sheet, RangeRef { end: CellRef::new(end, table.range.end.column), ..table.range })
                }
                None => {
                    let crate::Expression::Reference(reference) = &*self.name_at(name, None)?.expression else { return None };
                    let (sheet, range) = self.range_of(reference, self.active_sheet)?;
                    (self.sheet(sheet)?, range)
                }
            },
            PivotSource::External => return None,
        };
        let used = sheet.cells.used_range()?;
        let end = CellRef::new(range.end.row.min(used.end.row).max(range.start.row), range.end.column.min(used.end.column));
        (end.column >= range.start.column).then_some((sheet, RangeRef { end, ..range }))
    }

    /// Reads the records of a source.
    pub(crate) fn read_pivot_cache(&self, id: u32, source: PivotSource) -> Result<PivotCache> {
        let (sheet, range) =
            self.pivot_source(&source).ok_or(EditError::Invalid("The reference of the source data is not valid."))?;
        if range.row_count() < 2 {
            return Err(EditError::Invalid(
                "This command needs at least two rows of source data, with the names of the fields in the first.",
            ));
        }
        let mut fields: Vec<CacheField> = Vec::new();
        for column in range.start.column..=range.end.column {
            let name = self.shown_text(sheet.id, CellRef::new(range.start.row, column));
            if name.trim().is_empty() {
                return Err(EditError::Invalid(
                    "The name of a field is not valid. The source data needs a name at the top of each column.",
                ));
            }
            let name = super::free_name(&name, |name| fields.iter().any(|field| field.name.eq_ignore_ascii_case(name)));
            let cells = RangeRef { start: CellRef::new(range.start.row + 1, column), end: CellRef::new(range.end.row, column) };
            fields.push(read_column(self, sheet, cells, name));
        }
        let count = range.row_count() as usize - 1;
        Ok(PivotCache { id, source, fields, count, refresh_on_open: false, saves_records: true })
    }
}

impl PivotCache {
    /// Whether the records are there. A file can have only the names of the fields.
    pub fn has_records(&self) -> bool {
        self.count == 0 || self.fields.iter().any(|field| !field.records.is_empty())
    }

    /// The item that each record has in a field; `None` for a field that is calculated.
    pub(crate) fn places(&self, field: u32, dates: DateSystem) -> Option<Cow<'_, [u32]>> {
        let field = self.fields.get(field as usize)?;
        match &field.group {
            Some(group) => {
                let base = self.fields.get(group.base as usize)?;
                let places = group.places(base, dates);
                Some(base.records.iter().map(|value| places[*value as usize]).collect())
            }
            None if field.formula.is_some() => None,
            None => Some(Cow::Borrowed(&field.records)),
        }
    }

    /// How many records have an item of a field.
    pub fn records_of(&self, field: u32, item: u32, dates: DateSystem) -> usize {
        self.places(field, dates).map_or(0, |places| places.iter().filter(|place| **place == item).count())
    }

    pub fn field_named(&self, name: &str) -> Option<u32> {
        let name = name.to_lowercase();
        self.fields.iter().position(|field| field.name.to_lowercase() == name).map(|at| at as u32)
    }

    /// Adds the fields that `old` computed to the records that were read again. The result has the
    /// new place of each old field.
    pub(crate) fn follow(&mut self, old: &Self, dates: DateSystem) -> Vec<Option<u32>> {
        let mut places = vec![None; old.fields.len()];
        for (at, field) in old.fields.iter().enumerate() {
            let is_computed = field.formula.is_some() || field.group.as_ref().is_some_and(|group| group.base as usize != at);
            if !is_computed {
                places[at] = self.field_named(&field.name);
            }
        }
        for (at, field) in old.fields.iter().enumerate() {
            let mut new = CacheField { values: Vec::new(), records: Vec::new(), ..field.clone() };
            match &field.group {
                Some(group) => {
                    let Some(base) = places.get(group.base as usize).copied().flatten() else { continue };
                    let old_base = &old.fields[group.base as usize];
                    let group = FieldGroup { base, ..group.follow(old_base, &self.fields[base as usize], dates) };
                    if let Some(own) = places[at] {
                        self.fields[own as usize].group = Some(group);
                        continue;
                    }
                    new.group = Some(group);
                }
                None if field.formula.is_some() => {}
                None => continue,
            }
            if self.field_named(&new.name).is_none() {
                self.fields.push(new);
                places[at] = Some(self.fields.len() as u32 - 1);
            }
        }
        for (at, field) in old.fields.iter().enumerate() {
            let parent = field.parent.and_then(|parent| places.get(parent as usize).copied().flatten());
            if let Some(own) = places[at] {
                self.fields[own as usize].parent = parent;
            }
        }
        places
    }
}

impl PivotTable {
    /// Goes over to records that were read again; `places` has the new place of each old field.
    pub(crate) fn follow_cache(&mut self, old: &PivotCache, new: &PivotCache, places: &[Option<u32>]) {
        let place = |field: u32| places.get(field as usize).copied().flatten();
        let mut fields = vec![PivotField::default(); new.fields.len()];
        // The items are known by their values.
        let mut moved: Vec<Vec<Option<u32>>> = vec![Vec::new(); self.fields.len()];
        for (at, field) in std::mem::take(&mut self.fields).into_iter().enumerate() {
            let Some(own) = place(at as u32) else { continue };
            let known: FxHashMap<Key, u32> =
                new.fields[own as usize].items().iter().zip(0..).map(|(value, place)| (value.key(), place)).collect();
            let old_items = old.fields[at].items();
            let mut items = Vec::with_capacity(field.items.len());
            for item in &field.items {
                let value = old_items.get(item.value as usize).and_then(|value| known.get(&value.key()));
                moved[at].push(value.map(|_| items.len() as u32));
                if let Some(value) = value {
                    items.push(PivotItem { value: *value, ..item.clone() });
                }
            }
            // All of the items that showed are gone.
            if items.iter().all(|item| item.is_hidden) {
                items.iter_mut().for_each(|item| item.is_hidden = false);
            }
            fields[own as usize] = PivotField { items, ..field };
        }
        self.fields = fields;
        let item =
            |field: u32, item: u32| moved.get(field as usize).and_then(|items| items.get(item as usize).copied().flatten());
        let pages = std::mem::take(&mut self.pages);
        self.pages = pages
            .into_iter()
            .filter_map(|page| {
                let chosen = page.item.and_then(|chosen| item(page.field, chosen));
                Some(PageField { field: place(page.field)?, item: chosen })
            })
            .collect();
        for axis in [&mut self.rows, &mut self.columns] {
            let known = std::mem::take(axis);
            *axis = known
                .into_iter()
                .filter_map(|field| match field {
                    AxisField::Field(field) => place(field).map(AxisField::Field),
                    AxisField::Values => Some(field),
                })
                .collect();
        }
        for at in (0..self.values.len()).rev() {
            let value = &mut self.values[at];
            if let BaseItem::Item(base) = value.base_item {
                value.base_item = item(value.base_field, base).map_or(BaseItem::Previous, BaseItem::Item);
            }
            value.base_field = place(value.base_field).unwrap_or(0);
            match place(value.field) {
                Some(field) => value.field = field,
                None => self.remove_value(at),
            }
        }
        self.filters.retain_mut(|filter| place(filter.field).map(|field| filter.field = field).is_some());
        for field in 0..new.fields.len() as u32 {
            if self.is_on_axis(field) || !self.fields[field as usize].items.is_empty() {
                self.complete_items(new, field);
            }
        }
        self.cache = new.id;
    }
}
