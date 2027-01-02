//! What the cells of a pivot table are about, and the cells for given items: `GETPIVOTDATA`.

use super::layout::PivotPart;
use super::{AxisField, DateUnit, GroupKind, PivotCache, PivotLine, PivotLineKind, PivotTable, PivotValue};
use crate::address::{CellRef, RangeRef};
use crate::date::DateSystem;
use crate::formula::{Area, Expression, Reference, SheetPrefix};
use crate::value::CellValue;
use std::sync::Arc;

/// The part of a pivot table that a cell shows something of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PivotTarget {
    /// A field, and the place of one of its items in [`PivotField::items`](super::PivotField::items).
    Field { field: u32, item: Option<u32> },
    /// The place of a value field.
    Value(u32),
}

/// Items that a value is for: a field and one of its items each.
type Items = Vec<(u32, u32)>;

/// Names of fields, each with one of its items.
pub type FieldItems = Vec<(Arc<str>, CellValue)>;

impl PivotTable {
    /// The field, the item or the value that a cell is for.
    pub fn target_at(&self, cell: CellRef) -> Option<PivotTarget> {
        let of_axis = |is_rows: bool, depth: u32, item: Option<u32>| match self.axis(is_rows).get(depth as usize)? {
            AxisField::Field(field) => Some(PivotTarget::Field { field: *field, item }),
            AxisField::Values => item.map(PivotTarget::Value),
        };
        let of_line = |is_rows: bool, line: u32, depth: u32| {
            let lines = if is_rows { &self.row_lines } else { &self.column_lines };
            let line = lines.get(line as usize)?;
            match line.path.get(depth as usize) {
                Some(item) => of_axis(is_rows, depth, Some(*item)),
                None if self.axis(is_rows).contains(&AxisField::Values) => Some(PivotTarget::Value(line.value)),
                None => of_axis(is_rows, depth, None).filter(|_| line.kind != PivotLineKind::GrandTotal),
            }
        };
        match self.part_at(cell)? {
            PivotPart::Corner => None,
            PivotPart::ValueName => Some(PivotTarget::Value(0)),
            PivotPart::RowCaption(depth) => of_axis(true, depth, None),
            PivotPart::ColumnCaption(depth) => of_axis(false, depth, None),
            PivotPart::RowLabel { line, depth } => of_line(true, line, depth),
            PivotPart::ColumnLabel { line, depth } => of_line(false, line, depth),
            PivotPart::Value { row, column } => self.value_at(row, column).map(PivotTarget::Value),
            PivotPart::PageName(page) | PivotPart::PageItem(page) => {
                self.pages.get(page as usize).map(|page| PivotTarget::Field { field: page.field, item: page.item })
            }
        }
    }

    /// The value field that a cell of the result is for, counted from the first value.
    fn value_at(&self, row: u32, column: u32) -> Option<u32> {
        let is_on_rows = self.rows.contains(&AxisField::Values);
        let line = if is_on_rows { self.row_lines.get(row as usize) } else { self.column_lines.get(column as usize) };
        line.map(|line| line.value).filter(|value| (*value as usize) < self.values.len())
    }

    /// The items of a line; `None` for one that has no values.
    fn line_items(&self, is_rows: bool, line: &PivotLine) -> Option<Items> {
        if !self.has_values(is_rows, line) || matches!(line.kind, PivotLineKind::Subtotal(Some(_))) {
            return None;
        }
        let items = line.path.iter().zip(self.axis(is_rows)).filter_map(|(item, field)| match field {
            AxisField::Field(field) => Some((*field, *item)),
            AxisField::Values => None,
        });
        Some(items.collect())
    }

    /// The value and the items that a cell with a result is for.
    pub fn result_at(&self, cell: CellRef) -> Option<(u32, Items)> {
        let PivotPart::Value { row, column } = self.part_at(cell)? else { return None };
        let mut items = self.line_items(true, self.row_lines.get(row as usize)?)?;
        items.extend(self.line_items(false, self.column_lines.get(column as usize)?)?);
        Some((self.value_at(row, column)?, items))
    }

    /// The cell with the result for some items, if the table shows it. The order of the items does
    /// not matter.
    pub fn result_cell(&self, value: u32, items: &[(u32, u32)]) -> Option<CellRef> {
        // What the filters above choose is chosen for all cells.
        let is_chosen =
            |(field, item): &(u32, u32)| self.pages.iter().any(|page| page.field == *field && page.item == Some(*item));
        let on_axis = |is_rows: bool| -> Items {
            let has = |field: u32| self.axis(is_rows).contains(&AxisField::Field(field));
            items.iter().filter(|(field, _)| has(*field)).copied().collect()
        };
        let (rows, columns) = (on_axis(true), on_axis(false));
        let others = items.iter().filter(|item| !rows.contains(item) && !columns.contains(item));
        if !others.into_iter().all(is_chosen) {
            return None;
        }
        let find = |is_rows: bool, wanted: &Items| {
            let has_values = self.axis(is_rows).contains(&AxisField::Values);
            let lines = if is_rows { &self.row_lines } else { &self.column_lines };
            lines.iter().position(|line| {
                (!has_values || line.value == value)
                    && self
                        .line_items(is_rows, line)
                        .is_some_and(|own| own.len() == wanted.len() && own.iter().all(|item| wanted.contains(item)))
            })
        };
        let (row, column) = (find(true, &rows)? as u32, find(false, &columns)? as u32);
        let start = self.range.start;
        Some(CellRef::new(start.row + self.header_rows + row, start.column + self.label_columns + column))
    }

    /// The rows or the columns with the results of single items, which are not totals of others that
    /// are shown, too. Each has its place, counted from the first result, and the names of its items
    /// and values: one for each field of the axis, and none where the items inside are not shown.
    pub fn result_lines(&self, is_rows: bool, cache: &PivotCache, dates: DateSystem) -> Vec<(u32, Vec<Option<String>>)> {
        let axis = self.axis(is_rows);
        let lines = if is_rows { &self.row_lines } else { &self.column_lines };
        let is_result = |line: &PivotLine| match line.kind {
            PivotLineKind::Item if line.path.len() == axis.len() => true,
            PivotLineKind::Item | PivotLineKind::Subtotal(None) => {
                let depth = line.path.len().saturating_sub(1);
                line.path.get(depth).is_some_and(|item| self.is_collapsed(is_rows, depth as u32, *item))
            }
            _ => false,
        };
        let name = |line: &PivotLine, depth: usize| match (axis[depth], line.path.get(depth)) {
            (AxisField::Field(field), Some(item)) => {
                let item = self.fields.get(field as usize)?.items.get(*item as usize)?;
                Some(self.item_text(cache, field, item, dates))
            }
            (AxisField::Field(_), None) => None,
            (AxisField::Values, _) => self.values.get(line.value as usize).map(|value| value.name.to_string()),
        };
        let found = lines.iter().enumerate().filter(|(_, line)| is_result(line));
        found.map(|(place, line)| (place as u32, (0..axis.len()).map(|depth| name(line, depth)).collect())).collect()
    }

    /// The value field with a name, or the first one of a field of the records.
    fn value_named(&self, cache: &PivotCache, name: &str) -> Option<u32> {
        let name = name.trim();
        let is_named = |own: &str| own.trim().eq_ignore_ascii_case(name);
        let field = |field: u32| cache.fields.get(field as usize).is_some_and(|field| is_named(&field.name));
        let place = self.values.iter().position(|value| is_named(&value.name));
        place.or_else(|| self.values.iter().position(|value| field(value.field))).map(|place| place as u32)
    }

    /// The field with a name, which is the one that the table has for it or the one of the records.
    pub fn field_named(&self, cache: &PivotCache, name: &str) -> Option<u32> {
        let name = name.trim();
        let place = (0..cache.fields.len() as u32).find(|field| self.field_name(cache, *field).eq_ignore_ascii_case(name));
        place.or_else(|| cache.field_named(name))
    }

    /// The item of a field that an argument of `GETPIVOTDATA` stands for: a text, a number, a day, or
    /// the number of a month or another unit.
    pub fn item_named(&self, cache: &PivotCache, field: u32, sought: &CellValue, dates: DateSystem) -> Option<u32> {
        let (own, source) = (self.fields.get(field as usize)?, cache.fields.get(field as usize)?);
        let values = source.items();
        let number = sought.as_number().filter(|_| !matches!(sought, CellValue::Text(_)));
        let unit = self.counted_unit(cache, field);
        let text = sought.to_string();
        let place = own.items.iter().position(|item| {
            let value = values.get(item.value as usize).unwrap_or(&PivotValue::Blank);
            match number {
                Some(number) if unit => f64::from(item.value) == number,
                Some(number) if value.number().is_some() => value.number() == Some(number),
                _ => self.item_text(cache, field, item, dates).eq_ignore_ascii_case(text.trim()),
            }
        });
        place.map(|place| place as u32)
    }

    /// Whether the items of a field are units that have numbers, such as the months.
    fn counted_unit(&self, cache: &PivotCache, field: u32) -> bool {
        let group = cache.fields.get(field as usize).and_then(|field| field.group.as_ref());
        group.is_some_and(|group| match group.kind {
            GroupKind::Dates { unit, interval, .. } => unit != DateUnit::Years && (unit != DateUnit::Days || interval == 1.0),
            _ => false,
        })
    }

    /// The cell that `GETPIVOTDATA` reads for the name of a value and some items by their names.
    pub fn query(&self, cache: &PivotCache, value: &str, items: &[(Arc<str>, CellValue)], dates: DateSystem) -> Option<CellRef> {
        let value = self.value_named(cache, value)?;
        let item = |(name, item): &(Arc<str>, CellValue)| {
            let field = self.field_named(cache, name)?;
            Some((field, self.item_named(cache, field, item, dates)?))
        };
        self.result_cell(value, &items.iter().map(item).collect::<Option<Items>>()?)
    }

    /// The arguments of `GETPIVOTDATA` for a cell with a result: the name of the value, and the names
    /// of the fields with their items.
    pub fn query_of(&self, cache: &PivotCache, cell: CellRef, dates: DateSystem) -> Option<(Arc<str>, FieldItems)> {
        let (value, items) = self.result_at(cell)?;
        let value = &self.values[value as usize];
        let named = items.into_iter().filter_map(|(field, item)| {
            let (known, source) = (self.fields.get(field as usize)?.items.get(item as usize)?, cache.fields.get(field as usize)?);
            let own = source.items().get(known.value as usize).unwrap_or(&PivotValue::Blank);
            let shown = match own {
                _ if known.caption.is_some() => CellValue::text(self.item_text(cache, field, known, dates)),
                _ if self.counted_unit(cache, field) => f64::from(known.value).into(),
                PivotValue::Number(_) | PivotValue::Date(_) | PivotValue::Boolean(_) => own.to_cell(),
                _ => CellValue::text(self.item_text(cache, field, known, dates)),
            };
            Some((self.field_name(cache, field).clone(), shown))
        });
        Some((value.name.clone(), named.collect()))
    }

    /// The formula that gets the result of a cell wherever the table shows it: `GETPIVOTDATA`. The
    /// prefix is for a table on another worksheet than the formula.
    pub fn formula_of(
        &self,
        cache: &PivotCache,
        cell: CellRef,
        dates: DateSystem,
        sheet: Option<SheetPrefix>,
    ) -> Option<Expression> {
        let (value, items) = self.query_of(cache, cell, dates)?;
        let place = Reference { sheet, area: Area::absolute(RangeRef::cell(self.range.start)) };
        let mut arguments = vec![Expression::Text(value), Expression::Reference(place)];
        for (name, item) in items {
            let is_date = self.field_named(cache, &name).is_some_and(|field| {
                let field = &cache.fields[field as usize];
                field.group.is_none() && field.items().iter().any(|item| matches!(item, PivotValue::Date(_)))
            });
            let item = match item {
                CellValue::Number(day) if is_date && day.fract() == 0.0 => match dates.date(day as i64) {
                    Some(date) => Expression::Call {
                        name: "DATE".into(),
                        arguments: [f64::from(date.year), f64::from(date.month), f64::from(date.day)]
                            .map(Expression::Number)
                            .to_vec(),
                    },
                    None => Expression::Number(day),
                },
                CellValue::Number(number) => Expression::Number(number),
                CellValue::Boolean(value) => Expression::Boolean(value),
                CellValue::Error(error) => Expression::Error(error),
                other => Expression::Text(other.to_string().into()),
            };
            arguments.extend([Expression::Text(name), item]);
        }
        Some(Expression::Call { name: "GETPIVOTDATA".into(), arguments })
    }
}
