//! The cells of pivot tables: what each of them is for, and where the parts of a table are.

use super::fields::{FieldOf, ItemOf, PivotField, PivotItem};
use super::{body_of, table_at, unable, Known, PivotTable};
use crate::excel::failed;
use crate::range::{joined, Range};
use crate::reference::environment_of;
use crate::sheets::SheetPlace;
use crate::{listed, place_of};
use ferroui_spreadsheet_core::pivot::{AxisField, DateUnit, PivotLineKind, PivotPart, PivotTarget, PivotValue};
use ferroui_spreadsheet_core::{CellRef, RangeRef};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, HostObject, Library, Machine, Object, Outcome, Value};

/// The items of a field with their places. One that was on no axis yet has those of the records.
pub(super) fn items_of(known: Known<'_>, field: u32) -> Vec<(u32, PivotValue)> {
    let values = known.cache.fields[field as usize].items();
    let items = &known.table.fields[field as usize].items;
    if items.is_empty() {
        let mut all: Vec<(u32, PivotValue)> = (0..).zip(values.iter().cloned()).collect();
        all.sort_by(|a, b| a.1.compare(&b.1));
        return all;
    }
    let value = |item: u32| values.get(item as usize).cloned().unwrap_or_default();
    (0..).zip(items).map(|(place, item)| (place, value(item.value))).collect()
}

/// The axis of a field, and how many fields are outside of it.
fn place_of_field(known: Known<'_>, field: AxisField) -> Option<(bool, usize)> {
    let on = |axis: &[AxisField]| axis.iter().position(|own| *own == field);
    let row = on(&known.table.rows).map(|depth| (true, depth));
    row.or_else(|| on(&known.table.columns).map(|depth| (false, depth)))
}

/// The cells of the headers and the labels for which something holds.
pub(super) fn cells_where(known: Known<'_>, is_wanted: impl Fn(PivotPart, Option<PivotTarget>) -> bool) -> Vec<RangeRef> {
    let (table, range) = (known.table, known.table.range);
    let (first_row, first_column) = (range.start.row + table.header_rows, range.start.column + table.label_columns);
    let headers = RangeRef::new(range.start, CellRef::new(first_row.max(1) - 1, range.end.column));
    let labels = RangeRef::new(CellRef::new(first_row, range.start.column), CellRef::new(range.end.row, first_column.max(1) - 1));
    let mut parts = Vec::new();
    parts.extend((table.header_rows > 0).then_some(headers));
    parts.extend((table.label_columns > 0 && first_row <= range.end.row).then_some(labels));
    parts.extend(table.page_range());
    let cells = parts.iter().flat_map(|part| part.cells());
    let is_found = |cell: &CellRef| table.part_at(*cell).is_some_and(|part| is_wanted(part, table.target_at(*cell)));
    joined(cells.filter(is_found).map(RangeRef::cell).collect())
}

/// The cells with the names of the items of a field, or of one of them.
pub(super) fn labels_of(known: Known<'_>, field: u32, item: Option<u32>) -> Vec<RangeRef> {
    let is_item = |is_rows: bool, line: u32| {
        let lines = if is_rows { &known.table.row_lines } else { &known.table.column_lines };
        lines.get(line as usize).is_some_and(|line| line.kind == PivotLineKind::Item)
    };
    cells_where(known, |part, target| {
        let Some(PivotTarget::Field { field: own, item: shown }) = target else { return false };
        let is_label = match part {
            PivotPart::RowLabel { line, .. } => is_item(true, line),
            PivotPart::ColumnLabel { line, .. } => is_item(false, line),
            PivotPart::PageItem(_) => return own == field && (item.is_none() || item == shown),
            _ => false,
        };
        is_label && own == field && shown.is_some() && (item.is_none() || item == shown)
    })
}

/// The cells with the name of a field.
pub(super) fn captions_of(known: Known<'_>, of: &FieldOf) -> Vec<RangeRef> {
    let (axis, value) = match of {
        FieldOf::Value(name) => (None, known.table.values.iter().position(|value| value.name == *name).map(|at| at as u32)),
        FieldOf::Values => (Some(AxisField::Values), None),
        FieldOf::Field(name) => (known.cache.field_named(name).map(AxisField::Field), None),
    };
    if let Some(value) = value {
        return cells_where(known, |_, target| target == Some(PivotTarget::Value(value)));
    }
    let Some(axis) = axis else { return Vec::new() };
    if let AxisField::Field(field) = axis {
        let page = known.table.pages.iter().position(|page| page.field == field);
        if let Some(page) = page {
            return cells_where(known, |part, _| part == PivotPart::PageName(page as u32));
        }
    }
    let Some((is_rows, depth)) = place_of_field(known, axis) else { return Vec::new() };
    // All fields of an axis can have one caption.
    let depth = if known.table.options.shares_captions { 0 } else { depth as u32 };
    let caption = if is_rows { PivotPart::RowCaption(depth) } else { PivotPart::ColumnCaption(depth) };
    cells_where(known, |part, _| part == caption)
}

/// The results of the lines for which something holds.
fn results_where(known: Known<'_>, is_rows: bool, is_wanted: impl Fn(&[u32], u32) -> bool) -> Vec<RangeRef> {
    let Some(body) = body_of(known) else { return Vec::new() };
    let lines = if is_rows { &known.table.row_lines } else { &known.table.column_lines };
    let wanted = (0..).zip(lines.iter()).filter(|(_, line)| is_wanted(&line.path, line.value)).map(|(at, _): (u32, _)| at);
    let of = |line: u32| {
        if is_rows {
            let row = body.start.row + line;
            RangeRef { start: CellRef::new(row, body.start.column), end: CellRef::new(row, body.end.column) }
        } else {
            let column = body.start.column + line;
            RangeRef { start: CellRef::new(body.start.row, column), end: CellRef::new(body.end.row, column) }
        }
    };
    joined(wanted.map(of).filter(|range| body.contains(range.start)).collect())
}

/// The results that are for an item.
pub(super) fn results_of(known: Known<'_>, field: u32, item: u32) -> Vec<RangeRef> {
    let Some((is_rows, depth)) = place_of_field(known, AxisField::Field(field)) else { return Vec::new() };
    results_where(known, is_rows, |path, _| path.get(depth) == Some(&item))
}

/// The results of a value.
pub(super) fn values_of(known: Known<'_>, value: u32) -> Vec<RangeRef> {
    match place_of_field(known, AxisField::Values) {
        Some((is_rows, _)) => results_where(known, is_rows, |_, own| own == value),
        None => body_of(known).into_iter().collect(),
    }
}

/// `PivotSelect`: the cells that a name such as `Region[All]`, `Region[East]` or `East` stands for.
pub(super) fn named_part(known: Known<'_>, name: &str, mode: i32) -> Option<Vec<RangeRef>> {
    const LABELS: i32 = 1;
    const DATA: i32 = 2;
    let unquoted = |text: &str| text.trim().trim_matches('\'').trim().to_owned();
    if name.trim().is_empty() {
        return match mode {
            DATA => body_of(known).map(|body| vec![body]),
            LABELS => Some([super::rows_of(known), super::columns_of(known)].into_iter().flatten().collect()),
            _ => Some(vec![known.table.whole_range()]),
        };
    }
    let (labels, results) =
        match name.split_once('[').map(|(field, item)| (unquoted(field), unquoted(item.trim_end_matches(']')))) {
            Some((field, item)) => {
                let Some(FieldOf::Field(name)) = FieldOf::named(known, &field) else { return None };
                let field = known.cache.field_named(&name)?;
                if item.eq_ignore_ascii_case("All") {
                    let all = place_of_field(known, AxisField::Field(field))
                        .map(|(is_rows, depth)| results_where(known, is_rows, |path, _| path.len() > depth));
                    (labels_of(known, field, None), all.unwrap_or_default())
                } else {
                    let item = known.table.item_named(known.cache, field, &item.as_str().into(), known.workbook.dates)?;
                    (labels_of(known, field, Some(item)), results_of(known, field, item))
                }
            }
            None => match FieldOf::named(known, &unquoted(name)) {
                Some(FieldOf::Field(name)) => {
                    let field = known.cache.field_named(&name)?;
                    (labels_of(known, field, None), Vec::new())
                }
                Some(FieldOf::Value(name)) => {
                    let place = known.table.values.iter().position(|value| value.name == name)? as u32;
                    (captions_of(known, &FieldOf::Value(name)), values_of(known, place))
                }
                _ => {
                    // An item of one of the fields that are shown.
                    let text = unquoted(name);
                    let fields = known.table.rows.iter().chain(&known.table.columns).filter_map(|field| match field {
                        AxisField::Field(field) => Some(*field),
                        AxisField::Values => None,
                    });
                    let (field, item) = fields.into_iter().find_map(|field| {
                        let item = known.table.item_named(known.cache, field, &text.as_str().into(), known.workbook.dates)?;
                        Some((field, item))
                    })?;
                    (labels_of(known, field, Some(item)), results_of(known, field, item))
                }
            },
        };
    Some(match mode {
        LABELS => labels,
        DATA => results,
        _ => joined(labels.into_iter().chain(results).collect()),
    })
}

// ---- Groups and records, for `Range` ----

fn table_of(range: &Range) -> Outcome<Option<(PivotTable, CellRef)>> {
    let place = SheetPlace { excel: range.excel.clone(), book: range.book.clone(), id: range.sheet };
    let cell = range.corner()?;
    Ok(table_at(&place, cell)?.map(|table| (table, cell)))
}

fn change_groups(
    machine: &mut Machine,
    table: &PivotTable,
    change: impl FnOnce(
        &mut ferroui_spreadsheet_core::Workbook,
        (ferroui_spreadsheet_core::SheetId, &str),
        &ferroui_spreadsheet_core::CalculationEnvironment,
    ) -> ferroui_spreadsheet_core::edit::Result,
) -> Outcome<()> {
    let environment = environment_of(&table.excel, &table.book)?;
    let (id, name) = (table.key.sheet.get(), table.name());
    table.excel.change(&table.book, |workbook| change(workbook, (id, &name), &environment))?;
    table.tell(machine);
    Ok(())
}

/// Groups days as they are usually seen: by months, and by quarters and years where there are more.
pub(super) fn group_days(machine: &mut Machine, table: &PivotTable, field: u32) -> Outcome<()> {
    let days = table.read(|known| {
        let days = known.cache.fields[field as usize].values.iter().filter_map(PivotValue::number);
        days.fold((f64::INFINITY, f64::NEG_INFINITY), |(least, most), day| (least.min(day), most.max(day)))
    })?;
    let units: &[DateUnit] =
        if days.1 - days.0 > 365.0 { &[DateUnit::Months, DateUnit::Quarters, DateUnit::Years] } else { &[DateUnit::Months] };
    change_groups(machine, table, |workbook, (sheet, name), environment| {
        workbook.group_pivot_dates(sheet, name, field, (units, 1.0), (None, None), environment)
    })
}

/// `Range.Group` in a pivot table.
pub(crate) fn group_field(call: &mut Call<'_>, this: &Range) -> Outcome<Option<Value>> {
    let Some((table, cell)) = table_of(this)? else { return Ok(None) };
    let Some(PivotTarget::Field { field, .. }) = table.read(|known| known.table.target_at(cell))? else {
        return Err(failed("Cannot group that selection."));
    };
    let limit = |call: &mut Call<'_>, at: usize| -> Outcome<Option<f64>> {
        let year = call.machine.year();
        Ok(match call.plain(at)? {
            Value::Missing | Value::Boolean(_) => None,
            value => Some(value.to_date(year)?),
        })
    };
    let (start, end) = (limit(call, 0)?, limit(call, 1)?);
    let by = call.has(2).then(|| call.number(2)).transpose()?;
    let areas = this.areas()?;
    let (is_dates, is_numbers, items) = table.read(|known| {
        let values = &known.cache.fields[field as usize];
        let base = values.group.as_ref().map_or(values, |group| &known.cache.fields[group.base as usize]);
        let mut items: Vec<u32> = Vec::new();
        for target in areas.iter().flat_map(|area| area.cells()).filter_map(|cell| known.table.target_at(cell)) {
            if let PivotTarget::Field { field: own, item: Some(item) } = target {
                if own == field && !items.contains(&item) {
                    items.push(item);
                }
            }
        }
        let is_all = |is: fn(&PivotValue) -> bool| {
            let mut known = base.values.iter().filter(|value| **value != PivotValue::Blank).peekable();
            known.peek().is_some() && known.all(is)
        };
        (is_all(|value| matches!(value, PivotValue::Date(_))), is_all(|value| value.number().is_some()), items)
    })?;
    let periods = match call.plain(3)? {
        Value::Array(list) => Some(list.to_vec().iter().map(Value::to_bool).collect::<Outcome<Vec<bool>>>()?),
        _ => None,
    };
    let has_limits = call.has(0) || call.has(1) || by.is_some() || periods.is_some();
    if items.len() > 1 && !has_limits {
        change_groups(call.machine, &table, |workbook, (sheet, name), environment| {
            workbook.group_pivot_items(sheet, name, field, &items, environment)
        })?;
    } else if is_dates || periods.is_some() {
        const UNITS: [DateUnit; 7] = [
            DateUnit::Seconds,
            DateUnit::Minutes,
            DateUnit::Hours,
            DateUnit::Days,
            DateUnit::Months,
            DateUnit::Quarters,
            DateUnit::Years,
        ];
        let units: Vec<DateUnit> = match periods {
            Some(periods) => UNITS.into_iter().zip(periods).filter(|(_, is_on)| *is_on).map(|(unit, _)| unit).collect(),
            None if by.is_some() => vec![DateUnit::Days],
            None => vec![DateUnit::Months],
        };
        change_groups(call.machine, &table, |workbook, (sheet, name), environment| {
            workbook.group_pivot_dates(sheet, name, field, (&units, by.unwrap_or(1.0)), (start, end), environment)
        })?;
    } else if is_numbers {
        change_groups(call.machine, &table, |workbook, (sheet, name), environment| {
            workbook.group_pivot_numbers(sheet, name, field, (start, end), by.unwrap_or(10.0), environment)
        })?;
    } else {
        return Err(failed("Cannot group that selection."));
    }
    Ok(Some(Value::TRUE))
}

/// `Range.Ungroup` in a pivot table.
pub(crate) fn ungroup_field(machine: &mut Machine, this: &Range) -> Outcome<bool> {
    let Some((table, cell)) = table_of(this)? else { return Ok(false) };
    let Some(PivotTarget::Field { field, .. }) = table.read(|known| known.table.target_at(cell))? else {
        return Err(failed("Cannot ungroup that selection."));
    };
    change_groups(machine, &table, |workbook, (sheet, name), environment| {
        workbook.ungroup_pivot_field(sheet, name, field, environment)
    })?;
    Ok(true)
}

/// `Range.ShowDetail` in a pivot table: the records of a result on a worksheet of their own, or what
/// is inside of an item.
pub(crate) fn show_detail(machine: &mut Machine, this: &Range, is_shown: bool) -> Outcome<bool> {
    let Some((table, cell)) = table_of(this)? else { return Ok(false) };
    let (part, target) = table.read(|known| (known.table.part_at(cell), known.table.target_at(cell)))?;
    match (part, target) {
        (Some(PivotPart::Value { .. }), _) if is_shown => {
            let (environment, sheet) = (environment_of(&table.excel, &table.book)?, this.sheet);
            table.excel.change(&table.book, |workbook| {
                let new = workbook.show_pivot_records(sheet, cell, &environment)?;
                workbook.activate_sheet(new);
                Ok(())
            })?;
        }
        (_, Some(PivotTarget::Field { field, item: Some(item) })) => table.set(machine, |table, _| {
            if let Some(item) = table.fields[field as usize].items.get_mut(item as usize) {
                item.is_collapsed = !is_shown;
            }
        })?,
        _ => return Err(failed("Unable to set the ShowDetail property of the Range class")),
    }
    Ok(true)
}

pub(crate) fn has_detail(this: &Range) -> Outcome<Option<bool>> {
    let Some((table, cell)) = table_of(this)? else { return Ok(None) };
    table.read(|known| match known.table.target_at(cell) {
        Some(PivotTarget::Field { field, item: Some(item) }) => {
            known.table.fields[field as usize].items.get(item as usize).map(|item| !item.is_collapsed)
        }
        _ => None,
    })
}

// ---- `PivotCell` ----

/// `PivotCell`: a cell of a pivot table.
struct PivotCell {
    table: PivotTable,
    cell: CellRef,
}

impl HostObject for PivotCell {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotCell")
    }
}

/// `PivotItemList`
struct ItemList {
    parent: Object,
    table: PivotTable,
    items: Vec<PivotItem>,
}

impl HostObject for ItemList {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotItemList")
    }
}

fn item_object(table: &PivotTable, field: u32, item: u32) -> Outcome<Option<PivotItem>> {
    table.read(|known| {
        let value = items_of(known, field).into_iter().find(|(place, _)| *place == item)?.1;
        let name = known.cache.fields[field as usize].name.clone();
        Some(PivotItem { field: PivotField::new(table, FieldOf::Field(name)), of: ItemOf::Value(value) })
    })
}

/// The field that a cell is for: also the value of a result.
fn field_at(table: &PivotTable, cell: CellRef) -> Outcome<Option<PivotField>> {
    let of = table.read(|known| match known.table.target_at(cell)? {
        PivotTarget::Field { field, .. } => Some(FieldOf::Field(known.cache.fields[field as usize].name.clone())),
        PivotTarget::Value(value) => Some(FieldOf::Value(known.table.values.get(value as usize)?.name.clone())),
    })?;
    Ok(of.map(|of| PivotField::new(table, of)))
}

impl PivotCell {
    fn kind(&self) -> Outcome<i32> {
        const ITEM: i32 = 1;
        const SUBTOTAL: i32 = 2;
        const GRAND_TOTAL: i32 = 3;
        const DATA_FIELD: i32 = 4;
        const FIELD: i32 = 5;
        const PAGE_ITEM: i32 = 6;
        const CUSTOM_SUBTOTAL: i32 = 7;
        const BLANK: i32 = 9;
        self.table.read(|known| {
            let of_line = |is_rows: bool, line: u32| {
                let lines = if is_rows { &known.table.row_lines } else { &known.table.column_lines };
                match lines.get(line as usize).map(|line| line.kind) {
                    Some(PivotLineKind::Item) => match known.table.target_at(self.cell) {
                        Some(PivotTarget::Value(_)) => DATA_FIELD,
                        _ => ITEM,
                    },
                    Some(PivotLineKind::Subtotal(None)) => SUBTOTAL,
                    Some(PivotLineKind::Subtotal(Some(_))) => CUSTOM_SUBTOTAL,
                    Some(PivotLineKind::GrandTotal) => GRAND_TOTAL,
                    Some(PivotLineKind::Blank) | None => BLANK,
                }
            };
            match known.table.part_at(self.cell) {
                Some(PivotPart::Value { .. }) => 0,
                Some(PivotPart::RowLabel { line, .. }) => of_line(true, line),
                Some(PivotPart::ColumnLabel { line, .. }) => of_line(false, line),
                Some(PivotPart::RowCaption(_) | PivotPart::ColumnCaption(_) | PivotPart::PageName(_)) => FIELD,
                Some(PivotPart::ValueName) => DATA_FIELD,
                Some(PivotPart::PageItem(_)) => PAGE_ITEM,
                Some(PivotPart::Corner) | None => BLANK,
            }
        })
    }

    /// The items that a result is for, of one axis.
    fn items(&self, is_rows: bool) -> Outcome {
        let places = self.table.read(|known| {
            let line = match known.table.part_at(self.cell)? {
                PivotPart::Value { row, .. } if is_rows => row,
                PivotPart::Value { column, .. } => column,
                PivotPart::RowLabel { line, .. } if is_rows => line,
                PivotPart::ColumnLabel { line, .. } if !is_rows => line,
                _ => return None,
            };
            let (axis, lines) = if is_rows {
                (&known.table.rows, &known.table.row_lines)
            } else {
                (&known.table.columns, &known.table.column_lines)
            };
            let line = lines.get(line as usize)?;
            let items = line.path.iter().zip(axis).filter_map(|(item, field)| match field {
                AxisField::Field(field) => Some((*field, *item)),
                AxisField::Values => None,
            });
            Some(items.collect::<Vec<_>>())
        })?;
        let places = places.ok_or_else(|| unable("get", if is_rows { "RowItems" } else { "ColumnItems" }, "PivotCell"))?;
        let mut items = Vec::new();
        for (field, item) in places {
            items.extend(item_object(&self.table, field, item)?);
        }
        let parent = Object::new(Self { table: self.table.clone(), cell: self.cell });
        Ok(Object::new(ItemList { parent, table: self.table.clone(), items }).into())
    }
}

/// The item that a cell names.
fn item_at(table: &PivotTable, cell: CellRef) -> Outcome<Option<PivotItem>> {
    match table.read(|known| known.table.target_at(cell))? {
        Some(PivotTarget::Field { field, item: Some(item) }) => item_object(table, field, item),
        _ => Ok(None),
    }
}

pub(super) fn add_to_range(class: &mut ClassBuilder<'_, Range>) {
    fn found(this: &Range, property: &str) -> Outcome<(PivotTable, CellRef)> {
        table_of(this)?.ok_or_else(|| unable("get", property, "Range"))
    }
    class
        .get("PivotTable As PivotTable", |_, this| Ok(Object::new(found(this, "PivotTable")?.0).into()))
        .get("PivotCell As PivotCell", |_, this| {
            let (table, cell) = found(this, "PivotCell")?;
            Ok(Object::new(PivotCell { table, cell }).into())
        })
        .get("PivotField As PivotField", |_, this| {
            let (table, cell) = found(this, "PivotField")?;
            let field = field_at(&table, cell)?.ok_or_else(|| unable("get", "PivotField", "Range"))?;
            Ok(Object::new(field).into())
        })
        .get("PivotItem As PivotItem", |_, this| {
            let (table, cell) = found(this, "PivotItem")?;
            Ok(Object::new(item_at(&table, cell)?.ok_or_else(|| unable("get", "PivotItem", "Range"))?).into())
        });
}

// ---- Lines ----

/// `PivotAxis`, and its `PivotLines`
#[derive(Clone)]
pub(super) struct PivotAxis {
    pub table: PivotTable,
    pub is_rows: bool,
}

impl HostObject for PivotAxis {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotAxis")
    }
}

/// `PivotLines`
struct PivotLines(PivotAxis);

impl HostObject for PivotLines {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotLines")
    }
}

/// `PivotLine`
struct PivotLine {
    axis: PivotAxis,
    index: u32,
}

impl HostObject for PivotLine {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotLine")
    }
}

/// `PivotLineCells`
struct LineCells {
    axis: PivotAxis,
    index: u32,
}

impl HostObject for LineCells {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotLineCells")
    }
}

impl PivotAxis {
    fn count(&self) -> Outcome<usize> {
        self.table.read(|known| if self.is_rows { known.table.row_lines.len() } else { known.table.column_lines.len() })
    }
}

impl LineCells {
    fn cells(&self) -> Outcome<Vec<CellRef>> {
        self.axis.table.read(|known| {
            let (table, start) = (known.table, known.table.range.start);
            if self.axis.is_rows {
                let row = start.row + table.header_rows + self.index;
                (0..table.label_columns).map(|column| CellRef::new(row, start.column + column)).collect()
            } else {
                let column = start.column + table.label_columns + self.index;
                let first = u32::from(table.has_caption_row);
                (first..table.header_rows).map(|row| CellRef::new(start.row + row, column)).collect()
            }
        })
    }

    fn objects(&self) -> Outcome<Vec<Value>> {
        let cells = self.cells()?.into_iter();
        Ok(cells.map(|cell| Object::new(PivotCell { table: self.axis.table.clone(), cell }).into()).collect())
    }
}

pub(super) fn add(library: &mut Library) {
    library.class::<PivotCell>("PivotCell", |class| {
        crate::common(class, |this| &this.table.excel, |this| Object::new(this.table.clone()));
        class
            .get("PivotCellType As XlPivotCellType", |_, this| Ok(Value::Long(this.kind()?)))
            .get("PivotTable As PivotTable", |_, this| Ok(Object::new(this.table.clone()).into()))
            .get("PivotField As PivotField", |_, this| {
                let field = field_at(&this.table, this.cell)?.ok_or_else(|| unable("get", "PivotField", "PivotCell"))?;
                Ok(Object::new(field).into())
            })
            .get("PivotItem As PivotItem", |_, this| {
                let item = item_at(&this.table, this.cell)?.ok_or_else(|| unable("get", "PivotItem", "PivotCell"))?;
                Ok(Object::new(item).into())
            })
            .get("DataField As PivotField", |_, this| {
                let field = field_at(&this.table, this.cell)?.filter(|field| matches!(field.of(), FieldOf::Value(_)));
                Ok(Object::new(field.ok_or_else(|| unable("get", "DataField", "PivotCell"))?).into())
            })
            .get("RowItems As PivotItemList", |_, this| this.items(true))
            .get("ColumnItems As PivotItemList", |_, this| this.items(false))
            .get("PivotRowLine As PivotLine", |_, this| this.line(true))
            .get("PivotColumnLine As PivotLine", |_, this| this.line(false))
            .get("CustomSubtotalFunction As XlConsolidationFunction", |_, this| {
                let function = this.table.read(|known| {
                    let line = match known.table.part_at(this.cell)? {
                        PivotPart::RowLabel { line, .. } | PivotPart::Value { row: line, .. } => {
                            known.table.row_lines.get(line as usize)?
                        }
                        PivotPart::ColumnLabel { line, .. } => known.table.column_lines.get(line as usize)?,
                        _ => return None,
                    };
                    match line.kind {
                        PivotLineKind::Subtotal(Some(function)) => Some(function),
                        _ => None,
                    }
                })?;
                function.map(super::function_number).ok_or_else(|| unable("get", "CustomSubtotalFunction", "PivotCell"))
            })
            .get("Range As Range", |_, this| Ok(Object::new(this.table.range(vec![RangeRef::cell(this.cell)])).into()));
    });
    library.class::<ItemList>("PivotItemList", |class| {
        crate::common(class, |this| &this.table.excel, |this| this.parent.clone());
        class
            .function("Item(Index) As PivotItem", |call, this| super::fields::item_in(call, this.items.clone()))
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.items.len() as i32)))
            .items(|_, this| Ok(listed(this.items.iter().map(|item| Object::new(item.clone()).into()).collect())));
    });
    library.class::<PivotAxis>("PivotAxis", |class| {
        crate::common(class, |this| &this.table.excel, |this| Object::new(this.table.clone()));
        class.get("PivotLines As PivotLines", |_, this| Ok(Object::new(PivotLines(this.clone())).into()));
    });
    library.class::<PivotLines>("PivotLines", |class| {
        crate::common(class, |this| &this.0.table.excel, |this| Object::new(this.0.clone()));
        class
            .function("Item(Index) As PivotLine", |call, this| {
                let index = place_of(call, 0, this.0.count()?, |_| String::new())? as u32;
                Ok(Object::new(PivotLine { axis: this.0.clone(), index }).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.0.count()? as i32)))
            .items(|_, this| {
                let lines = (0..this.0.count()? as u32).map(|index| PivotLine { axis: this.0.clone(), index });
                Ok(listed(lines.map(|line| Object::new(line).into()).collect()))
            });
    });
    library.class::<PivotLine>("PivotLine", |class| {
        crate::common(class, |this| &this.axis.table.excel, |this| Object::new(PivotLines(this.axis.clone())));
        fn cells(this: &PivotLine) -> Outcome {
            Ok(Object::new(LineCells { axis: this.axis.clone(), index: this.index }).into())
        }
        class
            .get("Position As Long", |_, this| Ok(Value::Long(this.index as i32 + 1)))
            .get("LineType As XlPivotLineType", |_, this| {
                let kind = this.axis.table.read(|known| {
                    let lines = if this.axis.is_rows { &known.table.row_lines } else { &known.table.column_lines };
                    lines.get(this.index as usize).map(|line| line.kind)
                })?;
                Ok(Value::Long(match kind.ok_or_else(|| Fault::error(424))? {
                    PivotLineKind::Item => 0,
                    PivotLineKind::Subtotal(_) => 1,
                    PivotLineKind::GrandTotal => 2,
                    PivotLineKind::Blank => 3,
                }))
            })
            .get("PivotLineCells As PivotLineCells", |_, this| cells(this))
            .get("PivotLineCellsFull As PivotLineCells", |_, this| cells(this));
    });
    library.class::<LineCells>("PivotLineCells", |class| {
        crate::common(
            class,
            |this| &this.axis.table.excel,
            |this| Object::new(PivotLine { axis: this.axis.clone(), index: this.index }),
        );
        class
            .function("Item(Index) As PivotCell", |call, this| {
                let cells = this.objects()?;
                let at = place_of(call, 0, cells.len(), |_| String::new())?;
                Ok(cells[at].clone())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.cells()?.len() as i32)))
            .get("Full As Boolean", |_, _| Ok(Value::TRUE))
            .items(|_, this| Ok(listed(this.objects()?)));
    });
}

impl PivotCell {
    fn line(&self, is_rows: bool) -> Outcome {
        let index = self.table.read(|known| match known.table.part_at(self.cell)? {
            PivotPart::Value { row, .. } if is_rows => Some(row),
            PivotPart::Value { column, .. } => Some(column),
            PivotPart::RowLabel { line, .. } if is_rows => Some(line),
            PivotPart::ColumnLabel { line, .. } if !is_rows => Some(line),
            _ => None,
        })?;
        let index = index.ok_or_else(|| unable("get", if is_rows { "PivotRowLine" } else { "PivotColumnLine" }, "PivotCell"))?;
        Ok(Object::new(PivotLine { axis: PivotAxis { table: self.table.clone(), is_rows }, index }).into())
    }
}
