//! Slicers: what they show, and the filters that a click on them sets.

use super::{EditError, Result};
use crate::address::{CellRef, RangeRef};
use crate::calc::{compare_texts, CalculationEnvironment};
use crate::drawing::{Anchor, Drawing, DrawingContent};
use crate::filter::{AutoFilter, DateGroup, FilterCriteria, Table};
use crate::pivot::{PivotTable, PivotValue, SlicedField};
use crate::slicer::{CrossFilter, Slicer, SlicerCache, SlicerItem, SlicerSource};
use crate::value::CellValue;
use crate::workbook::{is_same_name, Workbook, WorkbookError};
use crate::worksheet::SheetId;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cmp::Ordering;
use std::sync::Arc;

/// A list shows no more items than this.
const MOST_ITEMS: usize = 10_000;

/// What a new slicer filters.
#[derive(Clone, Debug, PartialEq)]
pub enum SlicerTarget {
    /// A field of a pivot table, by its place among the fields of the records.
    Pivot { sheet: SheetId, name: Arc<str>, field: u32 },
    /// A column of a table, counted from its first one.
    Table { sheet: SheetId, table: u32, column: u32 },
}

/// The filter of a slicer that was copied or cut, to paste the slicer where there is none any more.
#[derive(Clone, Debug)]
pub struct CopiedSlicer {
    cache: Arc<SlicerCache>,
    /// The table and the column, or the field: another workbook has others under the same number.
    source: (Arc<str>, Arc<str>),
    pivots: Vec<(SheetId, Arc<str>)>,
}

/// A value of a column, as a slicer shows it.
struct ColumnValue {
    text: Arc<str>,
    value: CellValue,
    date: Option<DateGroup>,
    is_selected: bool,
    has_data: bool,
}

impl Workbook {
    pub fn slicer_cache(&self, name: &str) -> Option<&Arc<SlicerCache>> {
        self.slicer_caches.iter().find(|cache| is_same_name(&cache.name, name))
    }

    /// The table and the place of the column that a slicer filters.
    fn sliced_table(&self, source: &SlicerSource) -> Option<(SheetId, &Table, u32)> {
        let SlicerSource::Table { table, column } = source else { return None };
        self.sheets().find_map(|sheet| {
            let table = sheet.tables.iter().find(|known| known.id == *table)?;
            let place = table.columns.iter().position(|known| known.id == *column)?;
            Some((sheet.id, table, place as u32))
        })
    }

    /// The pivot tables that a slicer filters.
    pub fn sliced_pivots(&self, cache: &str) -> Vec<(SheetId, Arc<str>)> {
        let is_sliced = |table: &&PivotTable| table.slicers.iter().any(|known| is_same_name(&known.slicer, cache));
        let tables = self.sheets().flat_map(|sheet| sheet.pivots.iter().filter(is_sliced).map(|table| (sheet.id, table)));
        tables.map(|(sheet, table)| (sheet, table.name.clone())).collect()
    }

    /// The pivot tables that a slicer can filter: those of the same records.
    pub fn sliceable_pivots(&self, cache: &str) -> Vec<(SheetId, Arc<str>)> {
        let Some(SlicerSource::Pivot { cache, .. }) = self.slicer_cache(cache).map(|cache| &cache.source) else {
            return Vec::new();
        };
        let tables = self.sheets().flat_map(|sheet| sheet.pivots.iter().map(|table| (sheet.id, table)));
        tables.filter(|(_, table)| table.cache == *cache).map(|(sheet, table)| (sheet, table.name.clone())).collect()
    }

    /// The items that a slicer shows, in their order.
    pub fn slicer_items(&self, cache: &SlicerCache, environment: &CalculationEnvironment) -> Vec<SlicerItem> {
        let by_lists = cache.uses_custom_lists;
        let order = |a: &PivotValue, b: &PivotValue| match (a, b) {
            (PivotValue::Text(a), PivotValue::Text(b)) if !by_lists => compare_texts(a, b),
            _ => a.compare(b),
        };
        let mut items: Vec<(SlicerItem, PivotValue)> = match &cache.source {
            SlicerSource::Table { .. } => {
                let Some((sheet, table, column)) = self.sliced_table(&cache.source) else { return Vec::new() };
                let values = self.column_values(sheet, table, column, environment);
                let items = values.into_iter().enumerate().map(|(place, known)| {
                    let ColumnValue { text, value, is_selected, has_data, .. } = known;
                    (SlicerItem { text, place, is_selected, has_data }, PivotValue::from_cell(value))
                });
                items.collect()
            }
            SlicerSource::Pivot { cache: records, field } => {
                let Some(records) = self.pivot_cache(*records) else { return Vec::new() };
                let Some(field) = records.field_named(field) else { return Vec::new() };
                let sliced = self.sliced_pivots(&cache.name);
                let tables: Vec<&PivotTable> =
                    sliced.iter().filter_map(|(sheet, name)| Some(self.pivot(*sheet, name)?.0)).collect();
                let other = || self.sheets().flat_map(|sheet| &*sheet.pivots).find(|table| table.cache == records.id);
                let Some(first) = tables.first().copied().or_else(other) else { return Vec::new() };
                let mut states = first.item_states(records, field, environment, self.dates);
                for table in tables.iter().skip(1) {
                    for (value, _, has_data) in table.item_states(records, field, environment, self.dates) {
                        if let Some(known) = states.iter_mut().find(|known| known.0.value == value.value) {
                            known.2 |= has_data;
                        }
                    }
                }
                let values = records.fields[field as usize].items();
                let is_in_order = records.fields[field as usize].group.as_ref().is_some_and(|group| !group.is_of_items());
                let items = states.into_iter().map(|(item, is_selected, has_data)| {
                    let text = first.item_text(records, field, &item, self.dates).into();
                    let place = item.value as usize;
                    let value = match is_in_order {
                        true => PivotValue::Number(place as f64),
                        false => values.get(place).cloned().unwrap_or_default(),
                    };
                    (SlicerItem { text, place, is_selected, has_data }, value)
                });
                items.collect()
            }
        };
        items.sort_by(|(_, a), (_, b)| {
            let blanks = (*a == PivotValue::Blank).cmp(&(*b == PivotValue::Blank));
            match order(a, b) {
                order if cache.is_descending && blanks == Ordering::Equal => order.reverse(),
                _ if cache.is_descending => blanks,
                order => order,
            }
        });
        let mut items: Vec<SlicerItem> = items.into_iter().map(|(item, _)| item).collect();
        if cache.hides_items_without_data {
            items.retain(|item| item.has_data);
        } else if cache.cross_filter == CrossFilter::DataFirst {
            items.sort_by_key(|item| !item.has_data);
        }
        items
    }

    /// Each value of a column of a table, with whether its filter leaves it and whether the filters
    /// of the other columns leave rows with it.
    fn column_values(&self, id: SheetId, table: &Table, column: u32, environment: &CalculationEnvironment) -> Vec<ColumnValue> {
        let (Some(sheet), Some(data)) = (self.sheet(id), table.data_range()) else { return Vec::new() };
        let cells = |column: u32| {
            let at = data.start.column + column;
            RangeRef::new(CellRef::new(data.start.row, at), CellRef::new(data.end.row, at))
        };
        let count = data.row_count() as usize;
        let (mut has_data, mut is_selected) = (vec![true; count], vec![true; count]);
        for known in table.filter.iter().flat_map(|filter| &filter.columns) {
            if let Some(criteria) = &known.criteria {
                let rows = if known.column == column { &mut is_selected } else { &mut has_data };
                self.leave_rows(id, criteria, cells(known.column), environment, rows);
            }
        }
        let mut places: FxHashMap<String, usize> = FxHashMap::default();
        let mut values: Vec<ColumnValue> = Vec::new();
        for (row, (has_data, is_selected)) in has_data.into_iter().zip(is_selected).enumerate() {
            let cell = CellRef::new(data.start.row + row as u32, data.start.column + column);
            let mut value = sheet.cells.value(cell);
            let mut text = self.shown_text(id, cell).trim().to_owned();
            if text.is_empty() {
                value = CellValue::Empty;
            }
            if let Some(place) = places.get(&text.to_lowercase()) {
                values[*place].has_data |= has_data;
                values[*place].is_selected |= is_selected;
                continue;
            }
            if values.len() >= MOST_ITEMS {
                continue;
            }
            places.insert(text.to_lowercase(), values.len());
            let number = if let CellValue::Number(number) = value { number } else { -1.0 };
            let is_date = number >= 1.0 && self.styles.number_format(sheet.style(cell)).is_date();
            let date = self.dates.date(number.floor() as i64).filter(|_| is_date).map(|date| {
                let seconds = (number.fract() * 86_400.0).round() as u32;
                let time = |part: u32| (seconds > 0).then_some(part);
                DateGroup {
                    year: date.year,
                    month: Some(date.month),
                    day: Some(date.day),
                    hour: time(seconds / 3600),
                    minute: time(seconds / 60 % 60),
                    second: time(seconds % 60),
                }
            });
            if text.is_empty() {
                text = "(blank)".to_owned();
            }
            values.push(ColumnValue { text: text.into(), value, date, is_selected, has_data });
        }
        values
    }

    /// Leaves only some of the items of a slicer, by their places in
    /// [`slicer_items`](Self::slicer_items). With all of them, or with none, nothing is filtered.
    pub fn slice(&mut self, name: &str, chosen: &[usize], covers: bool, environment: &CalculationEnvironment) -> Result {
        let cache = self.slicer_cache(name).cloned().ok_or(EditError::NoData)?;
        let items = self.slicer_items(&cache, environment);
        let places: Vec<usize> = chosen.iter().filter_map(|index| Some(items.get(*index)?.place)).collect();
        let is_all = places.is_empty() || places.len() >= items.len();
        match &cache.source {
            SlicerSource::Table { .. } => {
                let (sheet, table, column) = self.sliced_table(&cache.source).ok_or(EditError::NoData)?;
                let (number, has_filter) = (table.id, table.filter.is_some());
                let criteria = (!is_all).then(|| {
                    let values = self.column_values(sheet, table, column, environment);
                    let (mut texts, mut dates, mut blanks) = (Vec::new(), Vec::new(), false);
                    for value in places.iter().filter_map(|place| values.get(*place)) {
                        match (&value.value, value.date) {
                            (CellValue::Empty, _) => blanks = true,
                            (_, Some(date)) => dates.push(date),
                            _ => texts.push(value.text.clone()),
                        }
                    }
                    FilterCriteria::Values { values: texts, dates, blanks }
                });
                if !has_filter {
                    self.allowed(sheet, |protection| protection.auto_filter)?;
                    let tables = self.sheet_mut(sheet).map(|sheet| Arc::make_mut(&mut sheet.tables));
                    let table = tables.and_then(|tables| tables.iter_mut().find(|table| table.id == number));
                    if let Some(table) = table.filter(|table| table.has_header) {
                        let mut range = table.range;
                        range.end.row -= u32::from(table.has_totals);
                        table.filter = Some(AutoFilter::new(range));
                    }
                }
                self.set_filter(sheet, Some(number), column, criteria, environment)
            }
            SlicerSource::Pivot { field, .. } => {
                for (sheet, name) in self.sliced_pivots(&cache.name) {
                    self.change_pivot(sheet, &name, covers, environment, |table, records| {
                        let index = records.field_named(field).ok_or(EditError::NoData)?;
                        table.complete_items(records, index);
                        table.show_items(index, |value| is_all || places.contains(&(value as usize)));
                        Ok(())
                    })?;
                }
                Ok(())
            }
        }
    }

    /// Adds a slicer to a worksheet and returns the number of its drawing. A field that has one
    /// already gets another one for the same filter.
    pub fn insert_slicer(&mut self, sheet: SheetId, target: &SlicerTarget, anchor: Anchor) -> Result<u32> {
        let (source, field) = match target {
            SlicerTarget::Table { sheet, table, column } => {
                let sheet = self.sheet(*sheet).ok_or(WorkbookError::UnknownSheet)?;
                let table = sheet.tables.iter().find(|known| known.id == *table).ok_or(EditError::NoData)?;
                let column = table.columns.get(*column as usize).ok_or(EditError::NoData)?;
                (SlicerSource::Table { table: table.id, column: column.id }, column.name.clone())
            }
            SlicerTarget::Pivot { sheet, name, field } => {
                let (table, records) = self.pivot(*sheet, name).ok_or(EditError::NoData)?;
                let known = records.fields.get(*field as usize).filter(|field| field.formula.is_none());
                let source = known.ok_or(EditError::NoData)?.name.clone();
                let caption = table.field_name(records, *field).clone();
                (SlicerSource::Pivot { cache: records.id, field: source }, caption)
            }
        };
        let is_used = |cache: &SlicerCache| match target {
            SlicerTarget::Table { .. } => true,
            SlicerTarget::Pivot { sheet, name, .. } => self.sliced_pivots(&cache.name).contains(&(*sheet, name.clone())),
        };
        let known = self.slicer_caches.iter().find(|cache| cache.source == source && is_used(cache));
        let cache = match known.map(|cache| cache.name.clone()) {
            Some(known) => known,
            None => {
                let name = self.add_slicer_cache(&field, source);
                if let SlicerTarget::Pivot { sheet, name: table, .. } = target {
                    self.connect(&name, &[(*sheet, table.clone())]);
                }
                name
            }
        };
        let content = DrawingContent::Slicer(Arc::new(Slicer::new(cache, field.clone())));
        let id = self.add_drawing(sheet, Drawing::new(field.clone(), anchor, content))?;
        let name = self.free_slicer_name(&field, Some((sheet, id)));
        self.change_drawings(sheet, &[id], |drawing| drawing.name.clone_from(&name))?;
        Ok(id)
    }

    fn slicer_source(&self, source: &SlicerSource) -> Option<(Arc<str>, Arc<str>)> {
        match source {
            SlicerSource::Table { .. } => {
                let (_, table, column) = self.sliced_table(source)?;
                Some((table.name.clone(), table.columns.get(column as usize)?.name.clone()))
            }
            SlicerSource::Pivot { cache, field } => {
                self.pivot_cache(*cache)?.field_named(field)?;
                Some(("".into(), field.clone()))
            }
        }
    }

    /// The filter of a slicer, for the clipboard.
    pub fn copy_slicer(&self, cache: &str) -> Option<CopiedSlicer> {
        let cache = self.slicer_cache(cache)?.clone();
        Some(CopiedSlicer { source: self.slicer_source(&cache.source)?, pivots: self.sliced_pivots(&cache.name), cache })
    }

    /// Lets a slicer be pasted: its filter is put back where it was cut. Fails in another workbook.
    pub fn paste_slicer(&mut self, copied: &CopiedSlicer) -> Result {
        if self.slicer_source(&copied.cache.source).as_ref() != Some(&copied.source) {
            return Err(EditError::Invalid("A slicer can be pasted only into the workbook of its table or PivotTable."));
        }
        if self.slicer_cache(&copied.cache.name).is_none() {
            Arc::make_mut(&mut self.slicer_caches).push(copied.cache.clone());
            self.connect(&copied.cache.name, &copied.pivots);
        }
        Ok(())
    }

    fn add_slicer_cache(&mut self, field: &str, source: SlicerSource) -> Arc<str> {
        let is_plain = |letter: char| letter.is_alphanumeric() || letter == '_' || letter == '.';
        let plain: String = field.chars().map(|letter| if is_plain(letter) { letter } else { '_' }).collect();
        let stem = format!("Slicer_{plain}");
        let is_free =
            |name: &String| self.slicer_cache(name).is_none() && !self.names.iter().any(|known| is_same_name(&known.name, name));
        let numbered = (1..).map(|number| format!("{stem}{number}"));
        let name: Arc<str> = std::iter::once(stem.clone()).chain(numbered).find(is_free).unwrap_or_default().into();
        Arc::make_mut(&mut self.slicer_caches).push(Arc::new(SlicerCache::new(name.clone(), field, source)));
        name
    }

    /// A name for a slicer that no other one in the workbook has.
    pub(crate) fn free_slicer_name(&self, name: &str, own: Option<(SheetId, u32)>) -> Arc<str> {
        let is_free = |name: &String| {
            self.sheets().all(|sheet| {
                let others = sheet.drawings.iter().filter(|drawing| Some((sheet.id, drawing.id)) != own);
                let mut slicers = others.filter(|drawing| matches!(drawing.content, DrawingContent::Slicer(_)));
                slicers.all(|drawing| !is_same_name(&drawing.name, name))
            })
        };
        let numbered = (1..).map(|number| format!("{name} {number}"));
        std::iter::once(name.to_owned()).chain(numbered).find(is_free).unwrap_or_default().into()
    }

    /// Lets a slicer filter these pivot tables and no others. The others lose its filter.
    pub fn connect_slicer(
        &mut self,
        cache: &str,
        tables: &[(SheetId, Arc<str>)],
        covers: bool,
        environment: &CalculationEnvironment,
    ) -> Result {
        let known = self.slicer_cache(cache).cloned().ok_or(EditError::NoData)?;
        let items = self.slicer_items(&known, environment);
        let chosen: Vec<usize> = (0..items.len()).filter(|index| items[*index].is_selected).collect();
        let before = self.sliced_pivots(cache);
        for (sheet, _) in tables.iter().chain(&before) {
            self.allowed(*sheet, |protection| protection.pivot_tables)?;
        }
        // Those that leave show everything again.
        let SlicerSource::Pivot { field, .. } = &known.source else { return Err(EditError::NoData) };
        for (sheet, name) in before.iter().filter(|known| !tables.contains(known)) {
            self.change_pivot(*sheet, name, covers, environment, |table, records| {
                table.show_items(records.field_named(field).ok_or(EditError::NoData)?, |_| true);
                Ok(())
            })?;
        }
        self.connect(&known.name, tables);
        if tables.is_empty() {
            return Ok(());
        }
        self.slice(cache, &chosen, covers, environment)
    }

    fn connect(&mut self, cache: &str, tables: &[(SheetId, Arc<str>)]) {
        let Some(known) = self.slicer_cache(cache).cloned() else { return };
        let SlicerSource::Pivot { field, .. } = &known.source else { return };
        let ids: Vec<SheetId> = self.sheets().filter(|sheet| !sheet.pivots.is_empty()).map(|sheet| sheet.id).collect();
        for id in ids {
            let Some(sheet) = self.sheet(id) else { continue };
            let is_wanted = |table: &PivotTable| tables.contains(&(id, table.name.clone()));
            let is_connected = |table: &PivotTable| table.slicers.iter().any(|own| is_same_name(&own.slicer, cache));
            if sheet.pivots.iter().all(|table| is_wanted(table) == is_connected(table)) {
                continue;
            }
            let Some(sheet) = self.sheet_mut(id) else { continue };
            for table in Arc::make_mut(&mut sheet.pivots) {
                if is_wanted(table) && !is_connected(table) {
                    table.slicers.push(SlicedField { slicer: known.name.clone(), field: field.clone() });
                } else if !is_wanted(table) {
                    table.slicers.retain(|own| !is_same_name(&own.slicer, cache));
                }
            }
        }
    }

    /// Changes how a slicer sorts and marks its items.
    pub fn change_slicer_cache(&mut self, name: &str, change: impl FnOnce(&mut SlicerCache)) -> Result {
        let caches = Arc::make_mut(&mut self.slicer_caches);
        let cache = caches.iter_mut().find(|cache| is_same_name(&cache.name, name)).ok_or(EditError::NoData)?;
        change(Arc::make_mut(cache));
        Ok(())
    }

    /// Gives the slicers of a worksheet that was copied with its tables filters of their own.
    pub(crate) fn copy_slicers(&mut self, sheet: SheetId, tables: &[(u32, u32)]) {
        let Some(copy) = self.sheet(sheet) else { return };
        let slicers = copy.drawings.iter().filter_map(|drawing| match &drawing.content {
            DrawingContent::Slicer(slicer) => Some((drawing.id, drawing.name.clone(), slicer.clone())),
            _ => None,
        });
        let mut known: FxHashMap<Arc<str>, Arc<str>> = FxHashMap::default();
        for (id, name, slicer) in slicers.collect::<Vec<_>>() {
            let mut slicer = Slicer::clone(&slicer);
            if let Some(cache) = known.get(&slicer.cache) {
                slicer.cache = cache.clone();
            } else if let Some(cache) = self.slicer_cache(&slicer.cache).cloned() {
                let new = match cache.source {
                    SlicerSource::Table { table, column } => {
                        let new = tables.iter().find(|(old, _)| *old == table);
                        new.map(|(_, table)| SlicerSource::Table { table: *table, column })
                    }
                    SlicerSource::Pivot { .. } => None,
                };
                if let Some(source) = new {
                    let name = self.add_slicer_cache(&cache.source_name, source.clone());
                    let _ = self.change_slicer_cache(&name, |own| {
                        *own = SlicerCache { name: own.name.clone(), source, ..SlicerCache::clone(&cache) };
                    });
                    known.insert(std::mem::replace(&mut slicer.cache, name.clone()), name);
                }
            }
            let name = self.free_slicer_name(&name, Some((sheet, id)));
            let drawings = self.sheet_mut(sheet).map(|sheet| Arc::make_mut(&mut sheet.drawings));
            if let Some(drawing) = drawings.and_then(|drawings| drawings.iter_mut().find(|drawing| drawing.id == id)) {
                drawing.content = DrawingContent::Slicer(Arc::new(slicer));
                drawing.name = name;
            }
        }
    }

    /// Takes the slicers away whose table or records are gone, forgets filters without a slicer, and
    /// gives each slicer a name of its own.
    pub fn tidy_slicers(&mut self) {
        let slicer = |drawing: &Drawing| match &drawing.content {
            DrawingContent::Slicer(slicer) => Some(slicer.clone()),
            _ => None,
        };
        let slicers: Vec<(SheetId, u32, Arc<Slicer>)> = self
            .sheets()
            .flat_map(|sheet| sheet.drawings.iter().filter_map(|drawing| Some((sheet.id, drawing.id, slicer(drawing)?))))
            .collect();
        if slicers.is_empty() && self.slicer_caches.is_empty() {
            return;
        }
        let has_source = |cache: &SlicerCache| match &cache.source {
            source @ SlicerSource::Table { .. } => self.sliced_table(source).is_some(),
            SlicerSource::Pivot { cache: records, field } => {
                let known = self.pivot_cache(*records).is_some_and(|known| known.field_named(field).is_some());
                known && self.sheets().flat_map(|sheet| &*sheet.pivots).any(|table| table.cache == *records)
            }
        };
        let is_shown = |cache: &SlicerCache| slicers.iter().any(|(_, _, slicer)| is_same_name(&slicer.cache, &cache.name));
        let lost: Vec<Arc<str>> = self
            .slicer_caches
            .iter()
            .filter(|cache| !is_shown(cache) || !has_source(cache))
            .map(|cache| cache.name.clone())
            .collect();
        if !lost.is_empty() {
            Arc::make_mut(&mut self.slicer_caches).retain(|cache| !lost.contains(&cache.name));
            lost.iter().for_each(|name| self.disconnect(name));
        }
        for (sheet, id, slicer) in &slicers {
            if self.slicer_cache(&slicer.cache).is_none() {
                if let Some(sheet) = self.sheet_mut(*sheet) {
                    Arc::make_mut(&mut sheet.drawings).retain(|drawing| drawing.id != *id);
                }
            }
        }
        let mut known: FxHashSet<String> = FxHashSet::default();
        for (sheet, id, slicer) in &slicers {
            let Some(drawings) = self.sheet(*sheet).map(|sheet| &sheet.drawings) else { continue };
            let Some(place) = drawings.iter().position(|drawing| drawing.id == *id) else { continue };
            let name = drawings[place].name.clone();
            if name.is_empty() || !known.insert(name.to_lowercase()) {
                let name = self.free_slicer_name(if name.is_empty() { &slicer.caption } else { &name }, None);
                known.insert(name.to_lowercase());
                if let Some(sheet) = self.sheet_mut(*sheet) {
                    Arc::make_mut(&mut sheet.drawings)[place].name = name;
                }
            }
        }
    }

    fn disconnect(&mut self, cache: &str) {
        for (id, _) in self.sliced_pivots(cache) {
            for table in self.sheet_mut(id).into_iter().flat_map(|sheet| Arc::make_mut(&mut sheet.pivots)) {
                table.slicers.retain(|own| !is_same_name(&own.slicer, cache));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::tests::{document, range};
    use crate::slicer::CrossFilter;

    fn shown(workbook: &Workbook, cache: &str) -> String {
        let cache = workbook.slicer_cache(cache).unwrap();
        let items = workbook.slicer_items(cache, &CalculationEnvironment::default());
        let text = |item: &SlicerItem| {
            format!("{}{}{}", if item.is_selected { "*" } else { "" }, item.text, if item.has_data { "" } else { "-" })
        };
        items.iter().map(text).collect::<Vec<_>>().join(" ")
    }

    fn hidden(workbook: &Workbook, sheet: SheetId) -> Vec<u32> {
        (0..8).filter(|row| workbook.sheet(sheet).unwrap().rows.get(*row).is_hidden).collect()
    }

    #[test]
    fn a_table_is_filtered_by_slicers() {
        let cells = [
            ("A1", "Name"),
            ("B1", "Day"),
            ("C1", "Count"),
            ("A2", "Plums"),
            ("B2", "1/5/2026"),
            ("C2", "3"),
            ("A3", "pears"),
            ("B3", "1/6/2026"),
            ("C3", "20"),
            ("A4", "Pears"),
            ("B4", "1/5/2026"),
            ("C4", "3"),
            ("B5", "1/7/2026"),
            ("C5", "100"),
        ];
        let mut document = document(&cells);
        let sheet = document.workbook().active_sheet;
        let environment = CalculationEnvironment::default();
        let anchor = Anchor::Absolute { x: 0, y: 0, width: 1_828_800, height: 2_524_125 };
        let table = document.edit("Table", |book| book.create_table(sheet, range("A1:C5"), true, None)).unwrap();
        for column in 0..3 {
            let target = SlicerTarget::Table { sheet, table, column };
            document.edit("Slicer", |book| book.insert_slicer(sheet, &target, anchor)).unwrap();
        }
        let workbook = document.workbook();
        assert_eq!(shown(workbook, "Slicer_Name"), "*pears *Plums *(blank)");
        assert_eq!(shown(workbook, "Slicer_Count"), "*3 *20 *100");
        document.edit("Slice", |book| book.slice("Slicer_Day", &[0], false, &environment)).unwrap();
        assert_eq!(hidden(document.workbook(), sheet), [2, 4]);
        assert_eq!(shown(document.workbook(), "Slicer_Day"), "*1/5/2026 1/6/2026 1/7/2026");
        assert_eq!(shown(document.workbook(), "Slicer_Name"), "*pears *Plums *(blank)-");
        document.edit("Slice", |book| book.slice("Slicer_Name", &[2, 1], false, &environment)).unwrap();
        assert_eq!(hidden(document.workbook(), sheet), [2, 3, 4]);
        assert_eq!(shown(document.workbook(), "Slicer_Count"), "*3 *20- *100-");
        document
            .edit("Settings", |book| {
                book.change_slicer_cache("Slicer_Count", |cache| {
                    (cache.is_descending, cache.cross_filter) = (true, CrossFilter::None);
                })
            })
            .unwrap();
        assert_eq!(shown(document.workbook(), "Slicer_Count"), "*100- *20- *3");
        document.edit("Clear", |book| book.slice("Slicer_Day", &[], false, &environment)).unwrap();
        assert_eq!(hidden(document.workbook(), sheet), [2, 3]);

        // A copy of the worksheet has a table and slicers of its own.
        let copy = document.edit("Copy", |book| Ok(book.copy_sheet(sheet, 1)?)).unwrap();
        assert_eq!(document.workbook().slicer_caches.len(), 6);
        let clear = |book: &mut Workbook| book.slice("Slicer_Name1", &[], false, &environment);
        document.edit("Clear", clear).unwrap();
        assert!(hidden(document.workbook(), copy).is_empty() && !hidden(document.workbook(), sheet).is_empty());
        // Columns that are deleted take their slicers with them.
        let first = RangeRef::columns(0, 0);
        document.edit("Delete", |book| book.delete_cells(copy, first, crate::edit::Shift::Columns)).unwrap();
        assert_eq!(document.workbook().slicer_caches.len(), 5);
        assert_eq!(document.workbook().sheet(copy).unwrap().drawings.len(), 2);
        document.undo();
        assert_eq!(document.workbook().slicer_caches.len(), 6);
    }
}
