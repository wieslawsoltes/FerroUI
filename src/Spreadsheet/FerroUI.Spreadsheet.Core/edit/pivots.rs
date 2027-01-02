//! Making, changing and refreshing pivot tables.

use super::{EditError, Result};
use crate::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::calc::{CalculationEnvironment, Key};
use crate::pivot::{AxisField, PivotLine};
use crate::pivot::{
    BaseItem, CacheField, DateUnit, FieldGroup, GroupKind, PivotCache, PivotCondition, PivotField, PivotFunction, PivotItem,
    PivotLayout, PivotLineKind, PivotPart, PivotSource, PivotStyleInfo, PivotTable, PivotValue, ShowAs, Subtotals,
};
use crate::store::{Cell, StyleId};
use crate::style::{CellStyle, HorizontalAlignment};
use crate::value::CellValue;
use crate::workbook::{Workbook, WorkbookError};
use crate::worksheet::{SheetId, Worksheet};
use rustc_hash::FxHashMap;
use std::sync::Arc;

const UNKNOWN: EditError = EditError::Invalid("There is no pivot table here.");

/// What a line is for, in a way that does not depend on the order of fields and items.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct LineKey {
    kind: PivotLineKind,
    items: Vec<(Arc<str>, Key)>,
    value: Option<Arc<str>>,
}

/// The formats that the cells of a table had, to give them to those that mean the same.
struct Formats {
    rows: FxHashMap<LineKey, u32>,
    columns: FxHashMap<LineKey, u32>,
    /// By the row and the column of the values.
    values: FxHashMap<(u32, u32), StyleId>,
    /// The format that all items have in a column.
    whole_columns: FxHashMap<u32, StyleId>,
    labels: FxHashMap<(bool, u32, u32), StyleId>,
    captions: FxHashMap<PivotPart, StyleId>,
}

fn line_key(table: &PivotTable, cache: &PivotCache, is_rows: bool, line: &PivotLine) -> LineKey {
    let axis = if is_rows { &table.rows } else { &table.columns };
    let item = |(place, field): (&u32, &AxisField)| match field {
        AxisField::Field(field) => {
            let known = table.fields.get(*field as usize)?.items.get(*place as usize)?;
            let field = cache.fields.get(*field as usize)?;
            Some((field.name.clone(), field.items().get(known.value as usize)?.key()))
        }
        AxisField::Values => None,
    };
    let value = axis.contains(&AxisField::Values).then(|| table.values.get(line.value as usize)).flatten();
    let items = line.path.iter().zip(axis).filter_map(item).collect();
    LineKey { kind: line.kind, items, value: value.map(|value| value.name.clone()) }
}

fn line_keys(table: &PivotTable, cache: &PivotCache, is_rows: bool, lines: &[PivotLine]) -> Vec<LineKey> {
    lines.iter().map(|line| line_key(table, cache, is_rows, line)).collect()
}

impl Workbook {
    pub fn pivot_cache(&self, id: u32) -> Option<&Arc<PivotCache>> {
        self.pivot_caches.iter().find(|cache| cache.id == id)
    }

    /// A pivot table and its records.
    pub fn pivot(&self, sheet: SheetId, name: &str) -> Option<(&PivotTable, &Arc<PivotCache>)> {
        let table = self.sheet(sheet)?.pivots.iter().find(|table| *table.name == *name)?;
        Some((table, self.pivot_cache(table.cache)?))
    }

    /// The pivot table and the worksheet of a cell.
    pub fn pivot_at(&self, sheet: SheetId, cell: CellRef) -> Option<&PivotTable> {
        self.sheet(sheet)?.pivots.iter().find(|table| table.contains(cell))
    }

    /// The names of fields that a source has, or why it cannot be one.
    pub fn check_pivot_source(&self, source: &PivotSource) -> Result<usize> {
        let (sheet, range) =
            self.pivot_source(source).ok_or(EditError::Invalid("The reference of the source data is not valid."))?;
        if range.row_count() < 2 {
            return Err(EditError::Invalid(
                "The source data needs at least two rows, with the names of the fields in the first.",
            ));
        }
        let names = RangeRef { start: range.start, end: CellRef::new(range.start.row, range.end.column) };
        if names.cells().any(|cell| self.shown_text(sheet.id, cell).trim().is_empty()) {
            return Err(EditError::Invalid(
                "The name of a field is not valid. The source data needs a name at the top of each column.",
            ));
        }
        Ok(range.column_count() as usize)
    }

    /// The cache of a source: one that is there already, or a new one.
    fn cache_of(&mut self, source: PivotSource) -> Result<Arc<PivotCache>> {
        let id = self.pivot_caches.iter().map(|cache| cache.id).max().unwrap_or(0) + 1;
        let new = self.read_pivot_cache(id, source)?;
        // Tables of the same records share them, unless these have changed since.
        let is_same =
            |known: &&Arc<PivotCache>| known.source == new.source && known.count == new.count && known.fields == new.fields;
        if let Some(known) = self.pivot_caches.iter().find(is_same) {
            return Ok(known.clone());
        }
        let new = Arc::new(new);
        Arc::make_mut(&mut self.pivot_caches).push(new.clone());
        Ok(new)
    }

    /// Makes a pivot table without fields, and tells its name.
    pub fn create_pivot(&mut self, source: PivotSource, sheet: SheetId, at: CellRef) -> Result<Arc<str>> {
        self.allowed(sheet, |protection| protection.pivot_tables)?;
        let cache = self.cache_of(source)?;
        let names: Vec<_> = self.sheets().flat_map(|sheet| &*sheet.pivots).map(|table| table.name.clone()).collect();
        let name = (1..).map(|number| format!("PivotTable{number}"));
        let name: Arc<str> = name.into_iter().find(|name| names.iter().all(|known| **known != **name)).unwrap_or_default().into();
        let mut table = PivotTable::new(name.clone(), &cache, at);
        // The room that an empty table shows.
        let end = CellRef::new((at.row + 17).min(MAX_ROWS - 1), (at.column + 2).min(MAX_COLUMNS - 1));
        table.range = RangeRef { start: at, end };
        let sheet = self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?;
        check_room(sheet, &table, None, true)?;
        Arc::make_mut(&mut sheet.pivots).push(table);
        Ok(name)
    }

    /// Changes a pivot table and writes its cells. With `covers` it takes the place of cells that
    /// have something in them, which is an error otherwise.
    pub fn change_pivot(
        &mut self,
        sheet: SheetId,
        name: &str,
        covers: bool,
        environment: &CalculationEnvironment,
        change: impl FnOnce(&mut PivotTable, &PivotCache) -> Result,
    ) -> Result {
        self.allowed(sheet, |protection| protection.pivot_tables)?;
        let find =
            |workbook: &Self| workbook.pivot(sheet, name).map(|(table, cache)| (table.clone(), cache.clone())).ok_or(UNKNOWN);
        let (mut old, mut cache) = find(self)?;
        if old.is_fixed {
            return Err(EditError::Invalid("The source of this pivot table is a cube, which cannot be read here."));
        }
        if !cache.has_records() {
            // The file was saved without them.
            self.replace_cache(&cache, cache.source.clone(), covers, environment)?;
            (old, cache) = find(self)?;
        }
        let mut new = old.clone();
        change(&mut new, &cache)?;
        // Another order of a field is an order of its items.
        for index in 0..new.fields.len() {
            if old.fields.get(index).is_none_or(|known| known.sort != new.fields[index].sort) {
                new.complete_items(&cache, index as u32);
            }
        }
        if new.name != old.name && self.pivot(sheet, &new.name).is_some() {
            return Err(EditError::Invalid("A pivot table with this name exists already."));
        }
        self.write_pivot(sheet, (&old, &cache), new, &cache, covers, environment)
    }

    /// Writes the cells of a table that was `old` before.
    fn write_pivot(
        &mut self,
        id: SheetId,
        (old, old_cache): (&PivotTable, &PivotCache),
        mut new: PivotTable,
        cache: &PivotCache,
        covers: bool,
        environment: &CalculationEnvironment,
    ) -> Result {
        new.place_values();
        let layout = new.layout(cache, environment, self.dates);
        let is_empty = new.rows.is_empty() && new.columns.is_empty() && new.values.is_empty();
        // The filters above need room, and the table makes some by going down.
        let (pages, _) = new.page_places();
        let top = old.whole_range().start.row;
        let sheet = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        let has_moved = new.range.start != old.range.start;
        if pages > 0 && !has_moved {
            let needed = pages + 1;
            let own = old.whole_range();
            let is_free = new.range.start.row >= needed && {
                let above = RangeRef {
                    start: CellRef::new(new.range.start.row - needed, new.range.start.column),
                    end: CellRef::new(new.range.start.row - 1, new.range.start.column + 1),
                };
                above.cells().all(|cell| own.contains(cell) || sheet.cells.view(cell).value.is_empty())
            };
            if !is_free {
                new.range.start.row = top + needed;
            }
        } else if pages > 0 && new.range.start.row <= pages {
            new.range.start.row = pages + 1;
        }
        let (rows, columns) = if is_empty { (18, 3) } else { (layout.row_count, layout.column_count) };
        let start = new.range.start;
        if u64::from(start.row) + u64::from(rows) > u64::from(MAX_ROWS)
            || u64::from(start.column) + u64::from(columns) > u64::from(MAX_COLUMNS)
        {
            return Err(EditError::OutOfSpace);
        }
        new.range.end = CellRef::new(start.row + rows - 1, start.column + columns - 1);
        check_room(sheet, &new, Some(old), covers)?;

        let formats = (new.options.keeps_formats).then(|| Formats::new(self, sheet, old, old_cache));
        let cells = self.pivot_cells(&new, cache, &layout, old, formats.as_ref());
        new.header_rows = layout.header_rows;
        new.label_columns = layout.label_columns;
        new.has_caption_row = layout.has_caption_row;
        new.row_lines = Arc::new(layout.row_lines);
        new.column_lines = Arc::new(layout.column_lines);
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        for range in [Some(old.range), old.page_range(), Some(new.range), new.page_range()].into_iter().flatten() {
            sheet.cells.clear(range);
            if sheet.merges.iter().any(|merge| merge.intersection(&range).is_some()) {
                Arc::make_mut(&mut sheet.merges).retain(|merge| merge.intersection(&range).is_none());
            }
        }
        for (cell, content) in cells {
            sheet.cells.set_cell(cell, content);
        }
        if new.options.merges_labels {
            let merges = merged_labels(&new);
            Arc::make_mut(&mut sheet.merges).extend(merges);
        }
        let old_name = old.name.clone();
        if let Some(table) = Arc::make_mut(&mut sheet.pivots).iter_mut().find(|table| table.name == old_name) {
            *table = new;
        }
        Ok(())
    }

    /// The cells of a table with their styles.
    fn pivot_cells(
        &mut self,
        table: &PivotTable,
        cache: &PivotCache,
        layout: &PivotLayout,
        old: &PivotTable,
        formats: Option<&Formats>,
    ) -> Vec<(CellRef, Cell)> {
        let normal = CellStyle::clone(self.styles.get(StyleId::default()));
        let rows = line_keys(table, cache, true, &layout.row_lines);
        let columns = line_keys(table, cache, false, &layout.column_lines);
        let places = |keys: &[LineKey], known: fn(&Formats) -> &FxHashMap<LineKey, u32>| -> Vec<Option<u32>> {
            keys.iter().map(|key| formats.and_then(|formats| known(formats).get(key).copied())).collect()
        };
        let (old_rows, old_columns) = (places(&rows, |formats| &formats.rows), places(&columns, |formats| &formats.columns));
        let old_line = |is_rows: bool, line: u32| {
            let places = if is_rows { &old_rows } else { &old_columns };
            places.get(line as usize).copied().flatten()
        };
        // Styles of cells without a format of their own.
        type Look = (Option<Arc<str>>, u32, bool, bool);
        let mut styles: FxHashMap<Look, StyleId> = FxHashMap::default();
        let mut style = |workbook: &mut Self, format: &Option<Arc<str>>, indent: u32, is_label: bool, has_button: bool| {
            let key = (format.clone(), indent, is_label, has_button);
            *styles.entry(key).or_insert_with(|| {
                let mut style = normal.clone();
                if let Some(format) = format {
                    style.number_format = format.clone();
                }
                if is_label {
                    style.alignment.horizontal = HorizontalAlignment::Left;
                    style.alignment.indent = indent.min(250) as u8;
                }
                style.pivot_button = has_button;
                Arc::make_mut(&mut workbook.styles).add(style)
            })
        };
        let start = table.range.start;
        let mut cells = Vec::with_capacity(layout.cells.len());
        for cell in &layout.cells {
            let at = CellRef::new(start.row + cell.row, start.column + cell.column);
            let (is_label, has_button) = match cell.part {
                PivotPart::RowLabel { .. } => (true, false),
                PivotPart::RowCaption(_) | PivotPart::ColumnCaption(_) => (false, true),
                _ => (false, false),
            };
            let plain = style(self, &cell.format, cell.indent, is_label, has_button);
            let kept = formats.and_then(|formats| match cell.part {
                PivotPart::Value { row, column } => {
                    let column = old_line(false, column);
                    let exact = old_line(true, row).and_then(|row| formats.values.get(&(row, column?)));
                    let is_item = layout.row_lines.get(row as usize).is_some_and(|line| line.kind == PivotLineKind::Item);
                    exact
                        .or_else(|| formats.whole_columns.get(&column.filter(|_| is_item && old_line(true, row).is_none())?))
                        .copied()
                }
                PivotPart::RowLabel { line, depth } => formats.labels.get(&(true, old_line(true, line)?, depth)).copied(),
                PivotPart::ColumnLabel { line, depth } => formats.labels.get(&(false, old_line(false, line)?, depth)).copied(),
                part => formats.captions.get(&part).copied(),
            });
            let id = match kept {
                None => plain,
                Some(kept) => {
                    // What the table says itself goes ahead: number formats, indents, buttons.
                    let wanted = self.styles.get(plain).clone();
                    let mut style = CellStyle::clone(self.styles.get(kept));
                    let was_changed = match cell.part {
                        PivotPart::Value { row, column } => {
                            let value = value_of(table, layout, row, column);
                            let before = value.and_then(|value| old.values.iter().find(|old| old.name == value.name));
                            before.map(|old| &old.format) != value.map(|value| &value.format)
                        }
                        _ => true,
                    };
                    if was_changed {
                        style.number_format = wanted.number_format.clone();
                    }
                    if is_label {
                        style.alignment.indent = wanted.alignment.indent;
                    }
                    style.pivot_button = has_button;
                    Arc::make_mut(&mut self.styles).add(style)
                }
            };
            cells.push((at, Cell { value: cell.value.clone(), style: id, ..Cell::default() }));
        }
        // The filters above.
        if let Some(pages) = table.page_range() {
            let (_, places) = table.page_places();
            for ((row, column), page) in places.into_iter().zip(&table.pages) {
                let at = CellRef::new(pages.start.row + row, pages.start.column + column);
                let name = CellValue::Text(table.field_name(cache, page.field).clone());
                let field = &table.fields[page.field as usize];
                let chosen = match page.item.and_then(|item| field.items.get(item as usize)) {
                    Some(item) => table.item_text(cache, page.field, item, self.dates),
                    None if field.has_several_items && field.has_hidden_items() => "(Multiple Items)".to_owned(),
                    None => "(All)".to_owned(),
                };
                let (plain, button) = (style(self, &None, 0, false, false), style(self, &None, 0, true, true));
                cells.push((at, Cell { value: name, style: plain, ..Cell::default() }));
                let at = CellRef::new(at.row, at.column + 1);
                cells.push((at, Cell { value: CellValue::text(chosen), style: button, ..Cell::default() }));
            }
        }
        cells
    }

    /// Takes a pivot table away with its cells.
    pub fn remove_pivot(&mut self, sheet: SheetId, name: &str) -> Result {
        self.allowed(sheet, |protection| protection.pivot_tables)?;
        let table = self.pivot(sheet, name).map(|(table, _)| table.clone()).ok_or(UNKNOWN)?;
        let sheet = self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?;
        sheet.cells.clear(table.range);
        table.page_range().iter().for_each(|range| sheet.cells.clear(*range));
        Arc::make_mut(&mut sheet.pivots).retain(|known| known.name != table.name);
        Ok(())
    }

    /// Whether a file has the records of a cache, and whether they are read again when it opens.
    pub fn set_pivot_cache_options(&mut self, cache: u32, saves_records: bool, refresh_on_open: bool) {
        let is_same = |known: &Arc<PivotCache>| {
            known.id != cache || (known.saves_records, known.refresh_on_open) == (saves_records, refresh_on_open)
        };
        if self.pivot_caches.iter().all(is_same) {
            return;
        }
        for known in Arc::make_mut(&mut self.pivot_caches).iter_mut().filter(|known| known.id == cache) {
            let known = Arc::make_mut(known);
            (known.saves_records, known.refresh_on_open) = (saves_records, refresh_on_open);
        }
    }

    /// Gives a pivot table another look.
    pub fn set_pivot_style(&mut self, sheet: SheetId, name: &str, style: PivotStyleInfo) -> Result {
        self.allowed(sheet, |protection| protection.pivot_tables)?;
        let sheet = self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?;
        let table = Arc::make_mut(&mut sheet.pivots).iter_mut().find(|table| *table.name == *name);
        table.ok_or(UNKNOWN)?.style = style;
        Ok(())
    }

    /// Puts a pivot table in another place, which is for its first cell without the filters.
    pub fn move_pivot(
        &mut self,
        sheet: SheetId,
        name: &str,
        (target, at): (SheetId, CellRef),
        covers: bool,
        environment: &CalculationEnvironment,
    ) -> Result {
        if target == sheet {
            return self.change_pivot(sheet, name, covers, environment, |table, _| {
                table.range.start = at;
                Ok(())
            });
        }
        self.allowed(target, |protection| protection.pivot_tables)?;
        let (old, cache) = self.pivot(sheet, name).map(|(table, cache)| (table.clone(), cache.clone())).ok_or(UNKNOWN)?;
        if old.is_fixed {
            return Err(EditError::Invalid("This pivot table cannot be moved."));
        }
        if self.pivot(target, name).is_some() {
            return Err(EditError::Invalid("The worksheet has a pivot table with this name already."));
        }
        let before = self.clone();
        self.remove_pivot(sheet, name)?;
        let mut new = old.clone();
        new.range = RangeRef::cell(at);
        let goal = self.sheet_mut(target).ok_or(WorkbookError::UnknownSheet)?;
        // Nothing is there to be cleared, and the formats come from the old place.
        let mut empty = new.clone();
        (empty.pages, empty.row_lines, empty.column_lines) = (Vec::new(), Arc::default(), Arc::default());
        let occupied = !goal.cells.view(at).value.is_empty();
        if occupied && !covers {
            *self = before;
            return Err(EditError::Occupied);
        }
        Arc::make_mut(&mut goal.pivots).push(empty.clone());
        let result = self.write_pivot(target, (&empty, &cache), new, &cache, covers, environment);
        if result.is_err() {
            *self = before;
        }
        result
    }

    /// Reads the records of a pivot table again. All tables with the same records get the new ones.
    pub fn refresh_pivot(&mut self, sheet: SheetId, name: &str, covers: bool, environment: &CalculationEnvironment) -> Result {
        let cache = self.pivot(sheet, name).map(|(_, cache)| cache.clone()).ok_or(UNKNOWN)?;
        let source = cache.source.clone();
        self.replace_cache(&cache, source, covers, environment)
    }

    /// Reads the records of all pivot tables again. The result has the error of the first that fails.
    pub fn refresh_pivots(&mut self, covers: bool, environment: &CalculationEnvironment) -> Result {
        self.refresh_pivots_if(covers, environment, |_| true)
    }

    /// Reads the records again that are set to be read when the file opens. A table that has no room
    /// for what is new stays as it was saved.
    pub fn refresh_pivots_on_open(&mut self, environment: &CalculationEnvironment) -> Result {
        self.refresh_pivots_if(false, environment, |cache| cache.refresh_on_open)
    }

    fn refresh_pivots_if(
        &mut self,
        covers: bool,
        environment: &CalculationEnvironment,
        is_asked: impl Fn(&PivotCache) -> bool,
    ) -> Result {
        let mut result = Ok(());
        let used: Vec<u32> = self.sheets().flat_map(|sheet| &*sheet.pivots).map(|table| table.cache).collect();
        for cache in self.pivot_caches.clone().iter().filter(|cache| used.contains(&cache.id) && is_asked(cache)) {
            if cache.source != PivotSource::External {
                let before = self.clone();
                if let Err(error) = self.replace_cache(cache, cache.source.clone(), covers, environment) {
                    *self = before;
                    result = result.and(Err(error));
                }
            }
        }
        result
    }

    /// Gives a pivot table, and those that share its records, another source.
    pub fn set_pivot_source(
        &mut self,
        sheet: SheetId,
        name: &str,
        source: PivotSource,
        covers: bool,
        environment: &CalculationEnvironment,
    ) -> Result {
        let cache = self.pivot(sheet, name).map(|(_, cache)| cache.clone()).ok_or(UNKNOWN)?;
        self.replace_cache(&cache, source, covers, environment)
    }

    fn replace_cache(
        &mut self,
        old: &Arc<PivotCache>,
        source: PivotSource,
        covers: bool,
        environment: &CalculationEnvironment,
    ) -> Result {
        if source == PivotSource::External {
            return Err(EditError::Invalid("The source of this pivot table is outside of the workbook and cannot be read here."));
        }
        let mut new = self.read_pivot_cache(old.id, source)?;
        new.refresh_on_open = old.refresh_on_open;
        new.saves_records = old.saves_records;
        let places = new.follow(old, self.dates);
        self.use_cache(old, new, &places, covers, environment)
    }

    /// Puts a cache in the place of another one and writes all tables that use it.
    fn use_cache(
        &mut self,
        old: &Arc<PivotCache>,
        new: PivotCache,
        places: &[Option<u32>],
        covers: bool,
        environment: &CalculationEnvironment,
    ) -> Result {
        let new = Arc::new(new);
        for known in Arc::make_mut(&mut self.pivot_caches) {
            if known.id == old.id {
                *known = new.clone();
            }
        }
        let users: Vec<(SheetId, Arc<str>)> = self
            .sheets()
            .flat_map(|sheet| sheet.pivots.iter().map(move |table| (sheet.id, table)))
            .filter(|(_, table)| table.cache == old.id && !table.is_fixed)
            .map(|(sheet, table)| (sheet, table.name.clone()))
            .collect();
        for (sheet, name) in users {
            self.allowed(sheet, |protection| protection.pivot_tables)?;
            let Some((table, _)) = self.pivot(sheet, &name) else { continue };
            let table = table.clone();
            let mut changed = table.clone();
            changed.follow_cache(old, &new, places);
            self.write_pivot(sheet, (&table, old), changed, &new, covers, environment)?;
        }
        Ok(())
    }

    /// Groups the dates of a field by units; the largest unit is the outermost field. Days alone can
    /// be grouped by several of them. Without limits these are the first and the last date.
    pub fn group_pivot_dates(
        &mut self,
        sheet: SheetId,
        name: &str,
        field: u32,
        (units, days): (&[DateUnit], f64),
        limits: (Option<f64>, Option<f64>),
        environment: &CalculationEnvironment,
    ) -> Result {
        let mut units = units.to_vec();
        units.sort_unstable();
        units.dedup();
        let base = self.ungrouped(sheet, name, field, environment)?;
        let (table, cache) = self.pivot(sheet, name).map(|(table, cache)| (table.clone(), cache.clone())).ok_or(UNKNOWN)?;
        let source = &cache.fields[base as usize];
        let (first, last) = number_limits(source).ok_or(CANNOT_GROUP)?;
        let (start, end) = (limits.0.unwrap_or(first.floor()), limits.1.map_or(last.floor() + 1.0, |end| end + 1.0));
        if units.is_empty() || end <= start {
            return Err(CANNOT_GROUP);
        }
        let mut new = PivotCache::clone(&cache);
        let interval = if units == [DateUnit::Days] { days.max(1.0).floor() } else { 1.0 };
        let mut added = Vec::new();
        for (at, unit) in units.iter().enumerate() {
            let kind = GroupKind::Dates { unit: *unit, start, end, interval };
            let items = kind.items(true, self.dates);
            let group = FieldGroup { base, kind, is_auto: (limits.0.is_none(), limits.1.is_none()), items };
            if at == 0 {
                new.fields[base as usize].group = Some(group);
                continue;
            }
            let name = free_field_name(&new, unit.name());
            added.push(new.fields.len() as u32);
            new.fields.push(CacheField { name, group: Some(group), ..CacheField::default() });
        }
        new.fields[base as usize].parent = added.last().copied();
        self.add_groups(sheet, &table, &cache, new, base, &added, environment)
    }

    /// Groups the numbers of a field.
    pub fn group_pivot_numbers(
        &mut self,
        sheet: SheetId,
        name: &str,
        field: u32,
        limits: (Option<f64>, Option<f64>),
        interval: f64,
        environment: &CalculationEnvironment,
    ) -> Result {
        let base = self.ungrouped(sheet, name, field, environment)?;
        let (table, cache) = self.pivot(sheet, name).map(|(table, cache)| (table.clone(), cache.clone())).ok_or(UNKNOWN)?;
        let source = &cache.fields[base as usize];
        let (first, last) = number_limits(source).ok_or(CANNOT_GROUP)?;
        let (start, end) = (limits.0.unwrap_or(first), limits.1.unwrap_or(last));
        if end <= start || interval.is_nan() || interval <= 0.0 || (end - start) / interval > 32_000.0 {
            return Err(CANNOT_GROUP);
        }
        let kind = GroupKind::Numbers { start, end, interval };
        let are_integers = source.values.iter().filter_map(PivotValue::number).all(|number| number.fract() == 0.0);
        let items = kind.items(are_integers, self.dates);
        let mut new = PivotCache::clone(&cache);
        new.fields[base as usize].group =
            Some(FieldGroup { base, kind, is_auto: (limits.0.is_none(), limits.1.is_none()), items });
        self.add_groups(sheet, &table, &cache, new, base, &[], environment)
    }

    /// Puts items of a field into one group. The others are in groups of their own.
    pub fn group_pivot_items(
        &mut self,
        sheet: SheetId,
        name: &str,
        field: u32,
        items: &[u32],
        environment: &CalculationEnvironment,
    ) -> Result {
        let (table, cache) = self.pivot(sheet, name).map(|(table, cache)| (table.clone(), cache.clone())).ok_or(UNKNOWN)?;
        let (known, source) = (&table.fields[field as usize], &cache.fields[field as usize]);
        let chosen: Vec<u32> = items.iter().filter_map(|item| known.items.get(*item as usize)).map(|item| item.value).collect();
        if chosen.len() < 2 || source.formula.is_some() {
            return Err(EditError::Invalid("Select two or more items to group them."));
        }
        // Groups of groups are for the values of the base field too.
        let (base, places) = match &source.group {
            Some(group) => (group.base, group.places(&cache.fields[group.base as usize], self.dates)),
            None => (field, (0..source.values.len() as u32).collect()),
        };
        let mut new = PivotCache::clone(&cache);
        let is_chosen = |value: usize| chosen.contains(&places[value]);
        let group_name = |items: &[PivotValue]| {
            let is_taken = |name: &str| items.iter().any(|item| matches!(item, PivotValue::Text(text) if **text == *name));
            (1..).map(|number| format!("Group{number}")).find(|name| !is_taken(name)).unwrap_or_default()
        };
        let parent = source
            .parent
            .filter(|parent| matches!(&new.fields[*parent as usize].group, Some(FieldGroup { kind: GroupKind::Items(_), .. })));
        if let Some(parent) = parent {
            // The field is grouped: its items go over to a new group.
            let Some(group) = &mut new.fields[parent as usize].group else { return Err(CANNOT_GROUP) };
            group.items.push(PivotValue::Text(group_name(&group.items).into()));
            let own = group.items.len() as u32 - 1;
            if let GroupKind::Items(groups) = &mut group.kind {
                groups.iter_mut().enumerate().filter(|(value, _)| is_chosen(*value)).for_each(|(_, group)| *group = own);
            }
            drop_unused_groups(group);
            let places: Vec<_> = (0..cache.fields.len() as u32).map(Some).collect();
            return self.use_cache(&cache, new, &places, true, environment);
        }
        let mut groups = source.items().to_vec();
        groups.push(PivotValue::Text(group_name(&groups).into()));
        let own = groups.len() as u32 - 1;
        let kind = GroupKind::Items((0..places.len()).map(|value| if is_chosen(value) { own } else { places[value] }).collect());
        let mut group = FieldGroup { base, kind, is_auto: (false, false), items: groups };
        drop_unused_groups(&mut group);
        let name = free_field_name(&new, &cache.fields[base as usize].name);
        new.fields.push(CacheField { name, group: Some(group), ..CacheField::default() });
        let added = new.fields.len() as u32 - 1;
        new.fields[field as usize].parent = Some(added);
        self.add_groups(sheet, &table, &cache, new, field, &[added], environment)
    }

    /// Uses a cache with new groups, and puts the new fields before the one that they group.
    #[allow(clippy::too_many_arguments)]
    fn add_groups(
        &mut self,
        sheet: SheetId,
        table: &PivotTable,
        old: &Arc<PivotCache>,
        new: PivotCache,
        field: u32,
        added: &[u32],
        environment: &CalculationEnvironment,
    ) -> Result {
        let places: Vec<_> = (0..old.fields.len() as u32).map(Some).collect();
        self.use_cache(old, new, &places, true, environment)?;
        if added.is_empty() {
            return Ok(());
        }
        let on_rows = table.rows.contains(&AxisField::Field(field));
        if !on_rows && !table.columns.contains(&AxisField::Field(field)) {
            return Ok(());
        }
        self.change_pivot(sheet, &table.name.clone(), true, environment, |table, cache| {
            for new in added {
                let axis = if on_rows { &table.rows } else { &table.columns };
                // Each larger unit is before the last one.
                let place = axis.iter().position(|known| *known == AxisField::Field(field)).unwrap_or(0);
                let before = added.iter().filter(|other| *other < new).count();
                let like = table.fields[field as usize].clone();
                table.fields[*new as usize] = PivotField {
                    items: std::mem::take(&mut table.fields[*new as usize].items),
                    subtotals: Subtotals::None,
                    caption: None,
                    sort_by: None,
                    format: None,
                    ..like
                };
                table.add_to_axis(cache, AxisField::Field(*new), on_rows, place - before.min(place));
            }
            Ok(())
        })
    }

    /// Takes the groups of a field away: of the field itself, or of the one that it groups.
    pub fn ungroup_pivot_field(
        &mut self,
        sheet: SheetId,
        name: &str,
        field: u32,
        environment: &CalculationEnvironment,
    ) -> Result {
        let cache = self.pivot(sheet, name).map(|(_, cache)| cache.clone()).ok_or(UNKNOWN)?;
        let source = &cache.fields[field as usize];
        if source.group.is_none() && source.parent.is_none() {
            return Err(EditError::Invalid("The selected items are not grouped."));
        }
        self.ungrouped(sheet, name, field, environment).map(|_| ())
    }

    /// The same, which is nothing for a field without groups. The result is the field with the values.
    fn ungrouped(&mut self, sheet: SheetId, name: &str, field: u32, environment: &CalculationEnvironment) -> Result<u32> {
        let cache = self.pivot(sheet, name).map(|(_, cache)| cache.clone()).ok_or(UNKNOWN)?;
        let source = cache.fields.get(field as usize).ok_or(UNKNOWN)?;
        let base = source.group.as_ref().map_or(field, |group| group.base);
        // Groups of items can be taken away one field at a time; units of dates go together.
        let is_items = matches!(&source.group, Some(FieldGroup { kind: GroupKind::Items(_), .. }));
        let is_gone = |at: u32, candidate: &CacheField| {
            at != base
                && candidate.group.as_ref().is_some_and(|group| {
                    group.base == base && (!is_items || at == field || !matches!(group.kind, GroupKind::Items(_)))
                })
        };
        let mut new = PivotCache::clone(&cache);
        let mut places = Vec::with_capacity(cache.fields.len());
        new.fields.clear();
        for (at, known) in cache.fields.iter().enumerate() {
            if is_gone(at as u32, known) {
                places.push(None);
                continue;
            }
            places.push(Some(new.fields.len() as u32));
            new.fields.push(known.clone());
        }
        let is_unchanged = new.fields.len() == cache.fields.len() && (is_items || cache.fields[base as usize].group.is_none());
        if is_unchanged {
            return Ok(base);
        }
        let place = |field: u32| places.get(field as usize).copied().flatten();
        for known in &mut new.fields {
            known.parent = known.parent.and_then(place);
            if let Some(group) = &mut known.group {
                group.base = place(group.base).unwrap_or(0);
            }
        }
        let base = place(base).unwrap_or(0);
        if !is_items {
            new.fields[base as usize].group = None;
        }
        self.use_cache(&cache, new, &places, true, environment)?;
        Ok(base)
    }

    /// Adds a field that is calculated of the sums of others, and its value.
    pub fn add_calculated_field(
        &mut self,
        sheet: SheetId,
        name: &str,
        (field, formula): (&str, &str),
        covers: bool,
        environment: &CalculationEnvironment,
    ) -> Result {
        let cache = self.pivot(sheet, name).map(|(_, cache)| cache.clone()).ok_or(UNKNOWN)?;
        let formula = formula.trim().trim_start_matches('=').trim();
        if field.trim().is_empty() || formula.is_empty() {
            return Err(EditError::Invalid("A calculated field needs a name and a formula."));
        }
        crate::pivot::check_field_formula(&cache, formula)?;
        let mut new = PivotCache::clone(&cache);
        let known = cache.field_named(field.trim());
        let place = match known {
            Some(place) if cache.fields[place as usize].formula.is_none() => {
                return Err(EditError::Invalid("A field with this name exists already."));
            }
            Some(place) => {
                new.fields[place as usize].formula = Some(formula.into());
                place
            }
            None => {
                new.fields.push(CacheField { name: field.trim().into(), formula: Some(formula.into()), ..CacheField::default() });
                new.fields.len() as u32 - 1
            }
        };
        let places: Vec<_> = (0..cache.fields.len() as u32).map(Some).collect();
        self.use_cache(&cache, new, &places, covers, environment)?;
        if known.is_some() {
            return Ok(());
        }
        self.change_pivot(sheet, name, covers, environment, |table, cache| {
            table.add_value(cache, place, usize::MAX);
            Ok(())
        })
    }

    /// Takes a calculated field away from all tables that share the records.
    pub fn remove_calculated_field(
        &mut self,
        sheet: SheetId,
        name: &str,
        field: u32,
        environment: &CalculationEnvironment,
    ) -> Result {
        let cache = self.pivot(sheet, name).map(|(_, cache)| cache.clone()).ok_or(UNKNOWN)?;
        if cache.fields.get(field as usize).is_none_or(|field| field.formula.is_none()) {
            return Err(EditError::Invalid("This is not a calculated field."));
        }
        let mut new = PivotCache::clone(&cache);
        new.fields.remove(field as usize);
        let place = |at: u32| (at != field).then(|| at - u32::from(at > field));
        for known in &mut new.fields {
            known.parent = known.parent.and_then(place);
            if let Some(group) = &mut known.group {
                group.base = place(group.base).unwrap_or(0);
            }
        }
        let places: Vec<_> = (0..cache.fields.len() as u32).map(place).collect();
        self.use_cache(&cache, new, &places, true, environment)
    }

    /// Puts the records behind a value on a new worksheet, as a table.
    pub fn show_pivot_records(&mut self, sheet: SheetId, cell: CellRef, environment: &CalculationEnvironment) -> Result<SheetId> {
        let table = self.pivot_at(sheet, cell).cloned().ok_or(UNKNOWN)?;
        let cache = self.pivot_cache(table.cache).cloned().ok_or(UNKNOWN)?;
        let Some(PivotPart::Value { row, column }) = table.part_at(cell) else {
            return Err(EditError::Invalid("Select a value of the pivot table to see its records."));
        };
        let records = table.records(&cache, (row, column), environment, self.dates);
        if records.is_empty() {
            return Err(EditError::NoData);
        }
        self.check_sheets_change()?;
        let position = self.sheet_position(sheet).unwrap_or(0);
        let name = self.free_sheet_name("Sheet");
        let id = self.insert_sheet(position, name)?;
        let fields: Vec<&CacheField> = cache.fields.iter().filter(|field| !field.records.is_empty()).collect();
        let normal = CellStyle::clone(self.styles.get(StyleId::default()));
        let styles: Vec<StyleId> = fields
            .iter()
            .map(|field| match &field.format {
                Some(format) => {
                    let style = CellStyle { number_format: format.clone(), ..normal.clone() };
                    Arc::make_mut(&mut self.styles).add(style)
                }
                None => StyleId::default(),
            })
            .collect();
        let target = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        for (column, field) in (0..).zip(&fields) {
            target.cells.set_value(CellRef::new(0, column), &CellValue::Text(field.name.clone()));
            for (row, record) in (1..).zip(&records) {
                let value = field.values.get(field.records[*record] as usize).map(PivotValue::to_cell).unwrap_or_default();
                let content = Cell { value, style: styles[column as usize], ..Cell::default() };
                target.cells.set_cell(CellRef::new(row, column), content);
            }
        }
        let end = CellRef::new(records.len() as u32, fields.len() as u32 - 1);
        self.create_table(id, RangeRef { start: CellRef::new(0, 0), end }, true, None)?;
        self.active_sheet = id;
        Ok(id)
    }

    /// What typing into a cell of a pivot table does: it renames a field or an item, or chooses one.
    /// `false` where the cell is in no pivot table.
    pub(crate) fn enter_in_pivot(&mut self, sheet: SheetId, cell: CellRef, text: &str) -> Result<bool> {
        let Some(table) = self.pivot_at(sheet, cell) else { return Ok(false) };
        let (name, part) = (table.name.clone(), table.part_at(cell));
        let text = text.trim();
        if text.is_empty() || text.starts_with('=') {
            return Err(EditError::PivotTable);
        }
        let dates = self.dates;
        let environment = CalculationEnvironment::default();
        self.change_pivot(sheet, &name, false, &environment, |table, cache| {
            let axis = |table: &PivotTable, is_rows: bool, depth: u32| {
                let axis = if is_rows { &table.rows } else { &table.columns };
                axis.get(depth as usize).copied()
            };
            match part {
                Some(PivotPart::ValueName) if table.values.len() == 1 => rename_value(table, cache, 0, text),
                Some(PivotPart::RowCaption(depth)) => match axis(table, true, depth) {
                    Some(AxisField::Field(field)) if !table.options.shares_captions => rename_field(table, cache, field, text),
                    Some(AxisField::Values) if !table.options.shares_captions => {
                        table.options.values_caption = Some(text.into());
                        Ok(())
                    }
                    _ => {
                        table.options.row_caption = Some(text.into());
                        Ok(())
                    }
                },
                Some(PivotPart::ColumnCaption(depth)) => match axis(table, false, depth) {
                    Some(AxisField::Field(field)) if !table.options.shares_captions => rename_field(table, cache, field, text),
                    Some(AxisField::Values) if !table.options.shares_captions || table.columns.len() == 1 => {
                        table.options.values_caption = Some(text.into());
                        Ok(())
                    }
                    _ => {
                        table.options.column_caption = Some(text.into());
                        Ok(())
                    }
                },
                Some(PivotPart::PageName(page)) => rename_field(table, cache, table.pages[page as usize].field, text),
                Some(PivotPart::PageItem(page)) => {
                    let field = table.pages[page as usize].field;
                    let items = &table.fields[field as usize].items;
                    let is_named = |item: &PivotItem| table.item_text(cache, field, item, dates).eq_ignore_ascii_case(text);
                    let chosen = items.iter().position(is_named);
                    if chosen.is_none() && !text.eq_ignore_ascii_case("(All)") {
                        return Err(EditError::Invalid("The field has no item with this name."));
                    }
                    table.pages[page as usize].item = chosen.map(|at| at as u32);
                    table.fields[field as usize].items.iter_mut().for_each(|item| item.is_hidden = false);
                    Ok(())
                }
                Some(PivotPart::RowLabel { line, depth } | PivotPart::ColumnLabel { line, depth }) => {
                    let is_rows = matches!(part, Some(PivotPart::RowLabel { .. }));
                    let lines = if is_rows { table.row_lines.clone() } else { table.column_lines.clone() };
                    let line = lines.get(line as usize).ok_or(EditError::PivotTable)?;
                    match (line.kind, axis(table, is_rows, depth), line.path.get(depth as usize)) {
                        (PivotLineKind::GrandTotal, ..) if table.values.len() < 2 || !axis_has_values(table, is_rows) => {
                            table.options.total_caption = Some(text.into());
                            Ok(())
                        }
                        (PivotLineKind::Item, Some(AxisField::Values), Some(value)) => {
                            rename_value(table, cache, *value as usize, text)
                        }
                        (PivotLineKind::Item, Some(AxisField::Field(field)), Some(item)) => {
                            let items = &table.fields[field as usize].items;
                            let is_taken = items.iter().enumerate().any(|(at, other)| {
                                at != *item as usize && table.item_text(cache, field, other, dates).eq_ignore_ascii_case(text)
                            });
                            if is_taken {
                                return Err(EditError::Invalid("The field has an item with this name already."));
                            }
                            table.fields[field as usize].items[*item as usize].caption = Some(text.into());
                            Ok(())
                        }
                        _ => Err(EditError::PivotTable),
                    }
                }
                _ => Err(EditError::PivotTable),
            }
        })?;
        Ok(true)
    }
}

fn axis_has_values(table: &PivotTable, is_rows: bool) -> bool {
    (if is_rows { &table.rows } else { &table.columns }).contains(&AxisField::Values)
}

/// Gives a value another name, which no field has.
pub fn rename_value(table: &mut PivotTable, cache: &PivotCache, place: usize, name: &str) -> Result {
    let is_same = |other: &str| other.eq_ignore_ascii_case(name);
    let is_taken = cache.fields.iter().any(|field| is_same(&field.name))
        || table.values.iter().enumerate().any(|(at, value)| at != place && is_same(&value.name));
    if is_taken || name.is_empty() {
        return Err(EditError::Invalid("A field of the pivot table has this name already."));
    }
    table.values.get_mut(place).ok_or(UNKNOWN)?.name = name.into();
    Ok(())
}

/// Gives a field another name in one table.
pub fn rename_field(table: &mut PivotTable, cache: &PivotCache, field: u32, name: &str) -> Result {
    let is_same = |other: &str| other.eq_ignore_ascii_case(name);
    let is_taken = (0..cache.fields.len() as u32).any(|other| other != field && is_same(table.field_name(cache, other)))
        || table.values.iter().any(|value| is_same(&value.name));
    if is_taken || name.is_empty() {
        return Err(EditError::Invalid("A field of the pivot table has this name already."));
    }
    let own = &cache.fields[field as usize].name;
    table.fields[field as usize].caption = (**own != *name).then(|| name.into());
    Ok(())
}

const CANNOT_GROUP: EditError = EditError::Invalid("Cannot group that selection.");

/// The least and the greatest number of a field that has only numbers.
fn number_limits(field: &CacheField) -> Option<(f64, f64)> {
    let is_other = |value: &PivotValue| value.number().is_none() && *value != PivotValue::Blank;
    if field.values.iter().any(is_other) {
        return None;
    }
    let numbers = || field.values.iter().filter_map(PivotValue::number);
    let (least, greatest) = (numbers().fold(f64::INFINITY, f64::min), numbers().fold(f64::NEG_INFINITY, f64::max));
    (least <= greatest).then_some((least, greatest))
}

fn free_field_name(cache: &PivotCache, stem: &str) -> Arc<str> {
    if cache.field_named(stem).is_none() {
        return stem.into();
    }
    (2..).map(|number| format!("{stem}{number}")).find(|name| cache.field_named(name).is_none()).unwrap_or_default().into()
}

/// Takes away the groups that no value belongs to.
fn drop_unused_groups(group: &mut FieldGroup) {
    let GroupKind::Items(places) = &mut group.kind else { return };
    let mut new = vec![u32::MAX; group.items.len()];
    places.iter().for_each(|place| new[*place as usize] = 0);
    for (count, place) in (0..).zip(new.iter_mut().filter(|place| **place == 0)) {
        *place = count;
    }
    places.iter_mut().for_each(|place| *place = new[*place as usize]);
    let mut at = 0;
    group.items.retain(|_| {
        at += 1;
        new[at - 1] != u32::MAX
    });
}

/// The value that a cell of the result is for.
fn value_of<'a>(table: &'a PivotTable, layout: &PivotLayout, row: u32, column: u32) -> Option<&'a crate::pivot::ValueField> {
    let line = if table.rows.contains(&AxisField::Values) {
        layout.row_lines.get(row as usize)
    } else {
        layout.column_lines.get(column as usize)
    };
    table.values.get(line?.value as usize)
}

/// An error if a table would be in the cells of another one, or of something else.
fn check_room(sheet: &Worksheet, new: &PivotTable, old: Option<&PivotTable>, covers: bool) -> Result {
    let whole = new.whole_range();
    let is_own = |table: &PivotTable| old.is_some_and(|old| old.name == table.name);
    if sheet.pivots.iter().any(|table| !is_own(table) && table.whole_range().intersection(&whole).is_some()) {
        return Err(EditError::Invalid("A pivot table cannot overlap another pivot table."));
    }
    if sheet.tables.iter().any(|table| table.range.intersection(&whole).is_some()) {
        return Err(EditError::Overlap);
    }
    if covers {
        return Ok(());
    }
    let mut is_occupied = false;
    for range in [Some(new.range), new.page_range()].into_iter().flatten() {
        sheet.cells.for_each_cell(range, |cell, content| {
            let has_content = !content.value.is_empty() || content.formula.is_some();
            is_occupied |= has_content && !old.is_some_and(|old| old.contains(cell));
        });
    }
    if is_occupied {
        return Err(EditError::Occupied);
    }
    Ok(())
}

impl Formats {
    fn new(workbook: &Workbook, sheet: &Worksheet, table: &PivotTable, cache: &PivotCache) -> Self {
        let keys = |is_rows: bool, lines: &[PivotLine]| -> FxHashMap<LineKey, u32> {
            line_keys(table, cache, is_rows, lines).into_iter().zip(0..).collect()
        };
        let mut formats = Self {
            rows: keys(true, &table.row_lines),
            columns: keys(false, &table.column_lines),
            values: FxHashMap::default(),
            whole_columns: FxHashMap::default(),
            labels: FxHashMap::default(),
            captions: FxHashMap::default(),
        };
        let normal = workbook.styles.get(StyleId::default());
        // Whether a style has anything but what a table sets itself.
        let mut known: FxHashMap<(StyleId, bool), bool> = FxHashMap::default();
        let mut is_plain = |style: StyleId, number_format: &str, is_value: bool| {
            *known.entry((style, is_value)).or_insert_with(|| {
                let mut own = CellStyle::clone(workbook.styles.get(style));
                own.pivot_button = normal.pivot_button;
                if !is_value || *own.number_format == *number_format {
                    own.number_format = normal.number_format.clone();
                }
                if !is_value && matches!(own.alignment.horizontal, HorizontalAlignment::Left) {
                    (own.alignment.horizontal, own.alignment.indent) = (normal.alignment.horizontal, normal.alignment.indent);
                }
                own == **normal
            })
        };
        let on_rows = table.rows.contains(&AxisField::Values);
        let mut columns: FxHashMap<u32, Option<StyleId>> = FxHashMap::default();
        sheet.cells.for_each_cell(table.range, |cell, content| {
            let Some(part) = table.part_at(cell) else { return };
            let style = content.style;
            match part {
                PivotPart::Value { row, column } => {
                    let line = if on_rows { table.row_lines.get(row as usize) } else { table.column_lines.get(column as usize) };
                    let value = line.and_then(|line| table.values.get(line.value as usize));
                    let format = value.and_then(|value| value.format.as_deref()).unwrap_or("General");
                    let own = (!is_plain(style, format, true)).then_some(style);
                    if let Some(style) = own {
                        formats.values.insert((row, column), style);
                    }
                    if table.row_lines.get(row as usize).is_some_and(|line| line.kind == PivotLineKind::Item) {
                        let all = columns.entry(column).or_insert(own);
                        if *all != own {
                            *all = None;
                        }
                    }
                }
                _ if is_plain(style, "", false) => {}
                PivotPart::RowLabel { line, depth } => _ = formats.labels.insert((true, line, depth), style),
                PivotPart::ColumnLabel { line, depth } => _ = formats.labels.insert((false, line, depth), style),
                part => _ = formats.captions.insert(part, style),
            }
        });
        formats.whole_columns = columns.into_iter().filter_map(|(column, style)| Some((column, style?))).collect();
        formats
    }
}

/// The cells of labels that belong to several lines, in tables whose labels are one cell.
fn merged_labels(table: &PivotTable) -> Vec<RangeRef> {
    let mut merges = Vec::new();
    let start = table.range.start;
    for is_rows in [true, false] {
        let (axis, lines) = if is_rows { (&table.rows, &table.row_lines) } else { (&table.columns, &table.column_lines) };
        let first = u32::from(table.has_caption_row);
        for depth in 0..axis.len().saturating_sub(1) as u32 {
            let (column, _) = table.label_place(depth);
            if is_rows && table.label_place(depth + 1).0 == column {
                continue;
            }
            let item = |line: &PivotLine| {
                (line.kind == PivotLineKind::Item).then(|| line.path.get(..=depth as usize)).flatten().map(<[u32]>::to_vec)
            };
            let mut at = 0;
            while at < lines.len() {
                let own = item(&lines[at]);
                let end = (at + 1..lines.len()).find(|next| own.is_none() || item(&lines[*next]) != own).unwrap_or(lines.len());
                if end - at > 1 {
                    let (from, to) = (at as u32, end as u32 - 1);
                    merges.push(if is_rows {
                        let row = start.row + table.header_rows;
                        RangeRef::new(
                            CellRef::new(row + from, start.column + column),
                            CellRef::new(row + to, start.column + column),
                        )
                    } else {
                        let (row, column) = (start.row + first + depth, start.column + table.label_columns);
                        RangeRef::new(CellRef::new(row, column + from), CellRef::new(row, column + to))
                    });
                }
                at = end;
            }
        }
    }
    merges
}

impl PivotTable {
    /// Gives a value another function, and the name that goes with it if it had the usual one.
    pub fn set_function(&mut self, cache: &PivotCache, place: usize, function: PivotFunction) {
        let Some(value) = self.values.get(place) else { return };
        let (field, old) = (value.field, value.function);
        let usual = format!("{} of {}", old.name(), cache.fields[field as usize].name);
        let has_usual_name = value.name.strip_prefix(&*usual).is_some_and(|rest| rest.bytes().all(|byte| byte.is_ascii_digit()));
        let name = has_usual_name.then(|| self.free_value_name(cache, field, function, Some(place)));
        let value = &mut self.values[place];
        value.function = function;
        value.name = name.unwrap_or_else(|| value.name.clone());
    }

    /// Shows a value beside others, with the number format that goes with it.
    pub fn set_show_as(&mut self, place: usize, show_as: ShowAs, base: (u32, BaseItem)) {
        let Some(value) = self.values.get_mut(place) else { return };
        if value.show_as.is_percentage() != show_as.is_percentage() {
            value.format = show_as.is_percentage().then(|| "0.00%".into());
        }
        value.show_as = show_as;
        (value.base_field, value.base_item) = base;
    }

    /// Filters a field by its labels or its totals, in place of the filter of this kind that it has.
    pub fn set_filter(&mut self, field: u32, condition: Option<PivotCondition>) {
        let is_of_values =
            |condition: &PivotCondition| matches!(condition, PivotCondition::Value { .. } | PivotCondition::Top { .. });
        match condition {
            Some(condition) => {
                self.filters.retain(|known| known.field != field || is_of_values(&known.condition) != is_of_values(&condition));
                self.filters.push(crate::pivot::PivotFilter { field, condition });
            }
            None => self.filters.retain(|known| known.field != field),
        }
    }

    /// Shows only some items of a field, by the places of their values, without other filters of it.
    pub fn show_items(&mut self, field: u32, is_shown: impl Fn(u32) -> bool) {
        let Some(known) = self.fields.get_mut(field as usize) else { return };
        known.items.iter_mut().for_each(|item| item.is_hidden = !is_shown(item.value));
        let mut shown = known.items.iter().enumerate().filter(|(_, item)| !item.is_hidden).map(|(place, _)| place as u32);
        let only = shown.next().filter(|_| shown.next().is_none() && known.items.len() > 1);
        self.filters.retain(|filter| filter.field != field);
        if let Some(page) = self.pages.iter_mut().find(|page| page.field == field) {
            page.item = only;
            known.has_several_items = only.is_none() && known.has_hidden_items();
            if only.is_some() {
                known.items.iter_mut().for_each(|item| item.is_hidden = false);
            }
        }
    }

    /// Whether a filter hides something.
    pub fn is_filtered(&self) -> bool {
        !self.filters.is_empty()
            || self.pages.iter().any(|page| page.item.is_some())
            || self.fields.iter().any(crate::pivot::PivotField::has_hidden_items)
    }

    /// Whether a field does not show all of its items.
    pub fn is_field_filtered(&self, field: u32) -> bool {
        self.filters.iter().any(|filter| filter.field == field)
            || self.pages.iter().any(|page| page.field == field && page.item.is_some())
            || self.fields.get(field as usize).is_some_and(crate::pivot::PivotField::has_hidden_items)
    }

    /// Takes all filters away: hidden items, conditions and the choices above the table.
    pub fn clear_filters(&mut self) {
        self.filters.clear();
        self.pages.iter_mut().for_each(|page| page.item = None);
        self.fields.iter_mut().flat_map(|field| &mut field.items).for_each(|item| item.is_hidden = false);
    }

    /// Takes all fields away.
    pub fn clear_fields(&mut self) {
        self.clear_filters();
        (self.rows, self.columns, self.pages, self.values) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        self.fields.iter_mut().for_each(|field| field.sort_by = None);
    }

    /// The forms of a report: compact, outline and tabular.
    pub fn set_form(&mut self, is_compact: bool, is_outline: bool) {
        for field in &mut self.fields {
            (field.is_compact, field.is_outline) = (is_compact, is_outline);
        }
        (self.options.values_are_compact, self.options.values_are_outline) = (is_compact, is_outline);
        self.options.shares_captions = is_compact;
    }

    /// Shows or hides what is inside of all items of a field.
    pub fn set_collapsed(&mut self, field: u32, is_collapsed: bool) {
        if let Some(field) = self.fields.get_mut(field as usize) {
            field.items.iter_mut().for_each(|item| item.is_collapsed = is_collapsed);
        }
    }

    /// Moves an item to another place among the items of its field, which are in no order then.
    pub fn move_item(&mut self, field: u32, item: u32, to: u32) {
        let Some(known) = self.fields.get_mut(field as usize) else { return };
        if item as usize >= known.items.len() {
            return;
        }
        (known.sort, known.sort_by) = (crate::pivot::PivotSort::Manual, None);
        let moved = known.items.remove(item as usize);
        let to = to.min(known.items.len() as u32);
        known.items.insert(to as usize, moved);
        let place = |old: u32| match old {
            old if old == item => to,
            old => {
                let old = old - u32::from(old > item);
                old + u32::from(old >= to)
            }
        };
        for page in self.pages.iter_mut().filter(|page| page.field == field) {
            page.item = page.item.map(place);
        }
        for value in self.values.iter_mut().filter(|value| value.base_field == field) {
            if let BaseItem::Item(base) = value.base_item {
                value.base_item = BaseItem::Item(place(base));
            }
        }
    }
}
