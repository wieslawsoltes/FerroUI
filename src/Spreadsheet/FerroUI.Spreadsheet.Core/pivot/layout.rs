//! The rows and columns of a pivot table, and what is in its cells.

use super::aggregate::{Aggregation, Tree, ROOT};
use super::{AxisField, PivotCache, PivotFunction, PivotLine, PivotLineKind, PivotSort, PivotTable, PivotValue, Subtotals};
use crate::address::CellRef;
use crate::calc::CalculationEnvironment;
use crate::date::DateSystem;
use crate::store::CellStore;
use crate::value::CellValue;
use std::sync::Arc;

/// What a cell of a pivot table is for. Lines are places in [`PivotTable::row_lines`] and
/// [`PivotTable::column_lines`], and depths are places in the fields of an axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PivotPart {
    /// An empty cell of the headers.
    Corner,
    /// The name of the only value.
    ValueName,
    RowCaption(u32),
    ColumnCaption(u32),
    RowLabel {
        line: u32,
        depth: u32,
    },
    ColumnLabel {
        line: u32,
        depth: u32,
    },
    Value {
        row: u32,
        column: u32,
    },
    /// The name and the choice of a filter above the table.
    PageName(u32),
    PageItem(u32),
}

/// A button that a cell of a pivot table has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PivotButton {
    /// A menu to sort and filter the items of a field: of any field of the axis, where they share
    /// the caption.
    Filter {
        is_rows: bool,
        depth: u32,
    },
    Page(u32),
    /// Shows or hides what is inside of an item.
    Expand {
        is_rows: bool,
        line: u32,
        depth: u32,
        is_collapsed: bool,
    },
}

/// A cell, counted from the first one of the table; the filters above are not among them.
#[derive(Clone, Debug, PartialEq)]
pub struct PivotCell {
    pub row: u32,
    pub column: u32,
    pub value: CellValue,
    pub format: Option<Arc<str>>,
    pub indent: u32,
    pub part: PivotPart,
}

/// What a pivot table becomes.
#[derive(Clone, Debug)]
pub struct PivotLayout {
    pub row_lines: Vec<PivotLine>,
    pub column_lines: Vec<PivotLine>,
    pub header_rows: u32,
    pub label_columns: u32,
    pub has_caption_row: bool,
    pub cells: Vec<PivotCell>,
    pub row_count: u32,
    pub column_count: u32,
}

/// How many lines a table can have before it is too large for any worksheet.
const MAX_LINES: usize = crate::MAX_ROWS as usize;

struct Lines<'a> {
    table: &'a PivotTable,
    tree: &'a Tree,
    axis: &'a [AxisField],
    is_rows: bool,
    lines: Vec<PivotLine>,
}

impl PivotTable {
    pub(super) fn axis(&self, is_rows: bool) -> &[AxisField] {
        if is_rows {
            &self.rows
        } else {
            &self.columns
        }
    }

    /// Whether the next field of the rows is in the same column.
    fn is_compact(&self, field: AxisField) -> bool {
        match field {
            AxisField::Field(field) => self.fields.get(field as usize).is_some_and(|field| field.is_compact && field.is_outline),
            AxisField::Values => self.options.values_are_compact && self.options.values_are_outline,
        }
    }

    /// The column of the labels of a field of the rows, and how far they are indented.
    pub(crate) fn label_place(&self, depth: u32) -> (u32, u32) {
        self.rows.iter().take(depth as usize).fold((0, 0), |(column, indent), field| {
            if self.is_compact(*field) {
                (column, indent + 1)
            } else {
                (column + 1, 0)
            }
        })
    }

    /// Whether the item at a depth of an axis has other fields inside of it, besides the values.
    pub(super) fn has_inner_field(&self, is_rows: bool, depth: u32) -> bool {
        self.axis(is_rows).iter().skip(depth as usize + 1).any(|field| matches!(field, AxisField::Field(_)))
    }

    /// Whether the columns have one caption. The values alone show what they are.
    fn shares_column_caption(&self) -> bool {
        self.options.shares_captions && self.columns[..] != [AxisField::Values]
    }

    fn has_values_inside(&self, is_rows: bool, depth: u32) -> bool {
        self.axis(is_rows).iter().skip(depth as usize + 1).any(|field| *field == AxisField::Values)
    }

    /// Whether the totals of an item are in the row of its label.
    fn has_totals_on_top(&self, is_rows: bool, depth: u32) -> bool {
        let AxisField::Field(field) = self.axis(is_rows)[depth as usize] else { return false };
        let field = &self.fields[field as usize];
        is_rows
            && field.is_outline
            && field.subtotals_on_top
            && field.subtotals == Subtotals::Automatic
            && !self.has_values_inside(is_rows, depth)
    }

    pub(super) fn is_collapsed(&self, is_rows: bool, depth: u32, item: u32) -> bool {
        match self.axis(is_rows).get(depth as usize) {
            Some(AxisField::Field(field)) => {
                let items = &self.fields[*field as usize].items;
                items.get(item as usize).is_some_and(|item| item.is_collapsed) && self.has_inner_field(is_rows, depth)
            }
            _ => false,
        }
    }

    /// Whether the cells of a line have values.
    pub(super) fn has_values(&self, is_rows: bool, line: &PivotLine) -> bool {
        match line.kind {
            PivotLineKind::Blank => false,
            PivotLineKind::Item if line.path.len() < self.axis(is_rows).len() => {
                let depth = line.path.len() as u32 - 1;
                self.is_collapsed(is_rows, depth, line.path[depth as usize]) || self.has_totals_on_top(is_rows, depth)
            }
            _ => true,
        }
    }
}

impl Lines<'_> {
    fn push(&mut self, kind: PivotLineKind, path: &[u32], value: u32) {
        if self.lines.len() <= MAX_LINES {
            self.lines.push(PivotLine { kind, path: path.to_vec(), value });
        }
    }

    fn of_node(&mut self, node: u32, depth: usize, path: &mut Vec<u32>, value: u32) {
        if self.lines.len() > MAX_LINES {
            return;
        }
        let is_last = depth + 1 == self.axis.len();
        let values = self.table.values.len() as u32;
        let AxisField::Field(index) = self.axis[depth] else {
            for value in 0..values {
                path.push(value);
                if is_last {
                    self.push(PivotLineKind::Item, path, value);
                } else {
                    if self.is_rows && self.table.options.values_are_outline {
                        self.push(PivotLineKind::Item, path, value);
                    }
                    self.of_node(node, depth + 1, path, value);
                }
                path.pop();
            }
            return;
        };
        let (table, tree) = (self.table, self.tree);
        let field = &table.fields[index as usize];
        let has_values_inside = table.has_values_inside(self.is_rows, depth as u32);
        let has_inner_field = table.has_inner_field(self.is_rows, depth as u32);
        let values = if has_values_inside { 0..values } else { value..value + 1 };
        for child in &tree.nodes[node as usize].children {
            let item = tree.nodes[*child as usize].item;
            path.push(item);
            if is_last {
                self.push(PivotLineKind::Item, path, value);
            } else if table.is_collapsed(self.is_rows, depth as u32, item) {
                if has_values_inside {
                    values.clone().for_each(|value| self.push(PivotLineKind::Subtotal(None), path, value));
                } else {
                    self.push(PivotLineKind::Item, path, value);
                }
            } else {
                if self.is_rows && field.is_outline {
                    self.push(PivotLineKind::Item, path, value);
                }
                self.of_node(*child, depth + 1, path, value);
                if has_inner_field && !table.has_totals_on_top(self.is_rows, depth as u32) {
                    let functions: Vec<Option<PivotFunction>> = match &field.subtotals {
                        Subtotals::None => Vec::new(),
                        Subtotals::Automatic => vec![None],
                        Subtotals::Functions(functions) => functions.iter().copied().map(Some).collect(),
                    };
                    for function in functions {
                        values.clone().for_each(|value| self.push(PivotLineKind::Subtotal(function), path, value));
                    }
                }
            }
            if self.is_rows && field.has_blank_rows && !is_last {
                self.push(PivotLineKind::Blank, path, 0);
            }
            path.pop();
        }
    }

    fn all(mut self) -> Vec<PivotLine> {
        if self.axis.is_empty() {
            if !self.table.values.is_empty() {
                self.push(PivotLineKind::Item, &[], 0);
            }
            return self.lines;
        }
        self.of_node(ROOT, 0, &mut Vec::new(), 0);
        let has_total = if self.is_rows { self.table.options.has_total_row } else { self.table.options.has_total_column };
        if has_total && !self.tree.fields.is_empty() {
            let values = if self.axis.contains(&AxisField::Values) { self.table.values.len() as u32 } else { 1 };
            (0..values).for_each(|value| self.push(PivotLineKind::GrandTotal, &[], value));
        }
        self.lines
    }
}

/// How many items two lines have in common from the outermost on.
pub(super) fn common(a: &PivotLine, b: Option<&PivotLine>) -> usize {
    b.map_or(0, |b| a.path.iter().zip(&b.path).take_while(|(a, b)| a == b).count())
}

/// The node that a line is for.
fn node_of(tree: &Tree, axis: &[AxisField], line: &PivotLine) -> Option<u32> {
    let items = line.path.iter().zip(axis).filter(|(_, field)| **field != AxisField::Values);
    tree.find(items.map(|(item, _)| *item))
}

struct Writer<'a> {
    table: &'a PivotTable,
    cache: &'a PivotCache,
    dates: DateSystem,
    cells: Vec<PivotCell>,
}

impl Writer<'_> {
    fn push(&mut self, (row, column): (u32, u32), value: CellValue, format: Option<Arc<str>>, indent: u32, part: PivotPart) {
        self.cells.push(PivotCell { row, column, value, format, indent, part });
    }

    fn text(&mut self, place: (u32, u32), text: impl Into<Arc<str>>, part: PivotPart) {
        self.push(place, CellValue::Text(text.into()), None, 0, part);
    }

    fn name(&self, field: AxisField) -> Arc<str> {
        match field {
            AxisField::Field(field) => self.table.field_name(self.cache, field).clone(),
            AxisField::Values => self.table.options.values_caption.clone().unwrap_or_else(|| "Values".into()),
        }
    }

    /// The caption of an item, which is a number for a number.
    fn item(&self, field: AxisField, item: u32) -> (CellValue, Option<Arc<str>>) {
        let text = |text: Arc<str>| (CellValue::Text(text), None);
        let AxisField::Field(field) = field else {
            return text(self.table.values.get(item as usize).map(|value| value.name.clone()).unwrap_or_default());
        };
        let Some(known) = self.table.fields[field as usize].items.get(item as usize) else { return text("".into()) };
        let value = self.cache.fields[field as usize].items().get(known.value as usize);
        match value {
            Some(value @ (PivotValue::Number(_) | PivotValue::Date(_) | PivotValue::Boolean(_) | PivotValue::Error(_)))
                if known.caption.is_none() =>
            {
                let format = self.table.item_format(self.cache, field).cloned();
                let format = format.or_else(|| matches!(value, PivotValue::Date(_)).then(|| "m/d/yyyy".into()));
                (value.to_cell(), format)
            }
            _ => text(self.table.item_text(self.cache, field, known, self.dates).into()),
        }
    }

    /// The label of a line that is the total of something.
    fn total(&self, axis: &[AxisField], line: &PivotLine) -> String {
        let value = self.table.values.get(line.value as usize).filter(|_| axis.contains(&AxisField::Values));
        // The values are further out, or there is only one.
        let value = value.filter(|_| {
            let place = axis.iter().position(|field| *field == AxisField::Values).unwrap_or(0);
            line.kind == PivotLineKind::GrandTotal || place >= line.path.len()
        });
        let name = match (line.path.last(), line.path.len().checked_sub(1).map(|depth| axis[depth])) {
            (Some(item), Some(AxisField::Field(field))) if line.kind != PivotLineKind::GrandTotal => {
                let known = self.table.fields[field as usize].items.get(*item as usize);
                known.map(|item| self.table.item_text(self.cache, field, item, self.dates)).unwrap_or_default()
            }
            _ => {
                return match value {
                    Some(value) => format!("Total {}", value.name),
                    None => self.table.options.total_caption.as_deref().unwrap_or("Grand Total").to_owned(),
                }
            }
        };
        match (line.kind, value) {
            (PivotLineKind::Subtotal(Some(function)), Some(value)) => {
                let field = self.cache.fields.get(value.field as usize).map(|field| &*field.name).unwrap_or_default();
                format!("{name} {} of {field}", function.name())
            }
            (PivotLineKind::Subtotal(Some(function)), None) => format!("{name} {}", function.name()),
            (_, Some(value)) => format!("{name} {}", value.name),
            (_, None) => format!("{name} Total"),
        }
    }
}

impl PivotTable {
    /// Lays the table out.
    pub fn layout(&self, cache: &PivotCache, environment: &CalculationEnvironment, dates: DateSystem) -> PivotLayout {
        let sums = Aggregation::new(self, cache, environment, dates);
        let lines = |is_rows: bool| {
            let tree = if is_rows { &sums.rows } else { &sums.columns };
            Lines { table: self, tree, axis: self.axis(is_rows), is_rows, lines: Vec::new() }.all()
        };
        let (row_lines, column_lines) = (lines(true), lines(false));
        let has_caption_row = match self.columns[..] {
            [] => false,
            [AxisField::Values] => self.options.has_values_row,
            _ => true,
        };
        let header_rows = if self.columns.is_empty() { 1 } else { self.columns.len() as u32 + u32::from(has_caption_row) };
        let label_columns = match self.rows.len() as u32 {
            0 => u32::from(self.values.len() == 1 && !self.columns.is_empty()),
            count => self.label_place(count - 1).0 + 1,
        };
        let mut writer = Writer { table: self, cache, dates, cells: Vec::new() };
        self.write_headers(&mut writer, &column_lines, (header_rows, label_columns), has_caption_row);
        self.write_row_labels(&mut writer, &row_lines, header_rows);
        let columns: Vec<_> = column_lines
            .iter()
            .map(|line| node_of(&sums.columns, &self.columns, line).filter(|_| self.has_values(false, line)))
            .collect();
        let values_on_rows = self.rows.contains(&AxisField::Values);
        for (at, line) in row_lines.iter().enumerate() {
            let Some(row) = node_of(&sums.rows, &self.rows, line).filter(|_| self.has_values(true, line)) else { continue };
            for (place, (column, other)) in columns.iter().zip(&column_lines).enumerate() {
                let Some(column) = column else { continue };
                let value = if values_on_rows { line.value } else { other.value };
                let function = match (line.kind, other.kind) {
                    (PivotLineKind::Subtotal(Some(function)), _) | (_, PivotLineKind::Subtotal(Some(function))) => Some(function),
                    _ => None,
                };
                let Some(field) = self.values.get(value as usize) else { continue };
                let text = |text: &Option<Arc<str>>| {
                    text.as_ref().map(|text| match text.trim().parse::<f64>() {
                        Ok(number) => CellValue::from(number),
                        Err(_) => CellValue::Text(text.clone()),
                    })
                };
                let content = match super::show::shown(&sums, self, (row, *column), value, function) {
                    Some(Ok(number)) => CellValue::from(number),
                    Some(Err(error)) => text(&self.options.error_text).unwrap_or(CellValue::Error(error)),
                    None => text(&self.options.empty_text).unwrap_or(CellValue::Empty),
                };
                let format = field.format.clone().or_else(|| field.show_as.is_percentage().then(|| "0.00%".into()));
                let part = PivotPart::Value { row: at as u32, column: place as u32 };
                writer.push((header_rows + at as u32, label_columns + place as u32), content, format, 0, part);
            }
        }
        PivotLayout {
            row_count: header_rows + row_lines.len() as u32,
            column_count: (label_columns + column_lines.len() as u32).max(1),
            row_lines,
            column_lines,
            header_rows,
            label_columns,
            has_caption_row,
            cells: writer.cells,
        }
    }

    /// The records behind a value, by its row and its column among the lines.
    pub(crate) fn records(
        &self,
        cache: &PivotCache,
        (row, column): (u32, u32),
        environment: &CalculationEnvironment,
        dates: DateSystem,
    ) -> Vec<usize> {
        let sums = Aggregation::new(self, cache, environment, dates);
        let row = self.row_lines.get(row as usize).and_then(|line| node_of(&sums.rows, &self.rows, line));
        let column = self.column_lines.get(column as usize).and_then(|line| node_of(&sums.columns, &self.columns, line));
        row.zip(column).map(|(row, column)| sums.records(row, column, dates)).unwrap_or_default()
    }

    fn write_headers(&self, writer: &mut Writer<'_>, lines: &[PivotLine], (rows, labels): (u32, u32), has_caption_row: bool) {
        let options = &self.options;
        let only_value = match &self.values[..] {
            [value] => Some(value.name.clone()),
            _ => None,
        };
        if self.columns.is_empty() {
            if let Some(name) = &only_value {
                writer.text((0, labels), name.clone(), PivotPart::ValueName);
            }
        } else if let Some(name) = only_value.as_ref().filter(|_| labels > 0) {
            // Without rows the name is the label of the only row.
            let place = if self.rows.is_empty() { (rows, 0) } else { (0, 0) };
            writer.text(place, name.clone(), PivotPart::ValueName);
        }
        if options.has_headers {
            for (depth, field) in self.rows.iter().enumerate() {
                let (column, indent) = self.label_place(depth as u32);
                if indent > 0 || options.shares_captions && depth > 0 {
                    continue;
                }
                let caption = match &options.row_caption {
                    _ if !options.shares_captions => writer.name(*field),
                    Some(caption) => caption.clone(),
                    None => "Row Labels".into(),
                };
                writer.text((rows - 1, column), caption, PivotPart::RowCaption(depth as u32));
            }
            if has_caption_row {
                let is_shared = self.shares_column_caption();
                for (depth, field) in self.columns.iter().enumerate().take(if is_shared { 1 } else { lines.len().max(1) }) {
                    let caption = match &options.column_caption {
                        _ if !is_shared => writer.name(*field),
                        Some(caption) => caption.clone(),
                        None => "Column Labels".into(),
                    };
                    writer.text((0, labels + depth as u32), caption, PivotPart::ColumnCaption(depth as u32));
                }
            }
        }
        let first = u32::from(has_caption_row);
        for (at, line) in lines.iter().enumerate() {
            if self.columns.is_empty() {
                break;
            }
            let column = labels + at as u32;
            let part = |depth: u32| PivotPart::ColumnLabel { line: at as u32, depth };
            if line.kind != PivotLineKind::Item {
                let depth = (line.path.len() as u32).saturating_sub(1);
                let text = writer.total(&self.columns, line);
                writer.text((first + depth, column), text, part(depth));
                continue;
            }
            let known = common(line, at.checked_sub(1).map(|before| &lines[before]));
            for depth in known..line.path.len() {
                let (value, format) = writer.item(self.columns[depth], line.path[depth]);
                writer.push((first + depth as u32, column), value, format, 0, part(depth as u32));
            }
        }
    }

    fn write_row_labels(&self, writer: &mut Writer<'_>, lines: &[PivotLine], first: u32) {
        for (at, line) in lines.iter().enumerate() {
            let row = first + at as u32;
            let part = |depth: u32| PivotPart::RowLabel { line: at as u32, depth };
            match line.kind {
                _ if self.rows.is_empty() => {}
                PivotLineKind::Blank => {}
                PivotLineKind::Item => {
                    let known = common(line, at.checked_sub(1).map(|before| &lines[before]));
                    for depth in 0..line.path.len() {
                        let (column, indent) = self.label_place(depth as u32);
                        let repeats = match self.rows[depth] {
                            AxisField::Field(field) => {
                                self.fields[field as usize].repeats_labels && !self.is_compact(self.rows[depth])
                            }
                            AxisField::Values => false,
                        };
                        // A label further in may have the same column.
                        let is_covered = depth + 1 < line.path.len() && self.label_place(depth as u32 + 1).0 == column;
                        if depth >= known && !is_covered || repeats {
                            let (value, format) = writer.item(self.rows[depth], line.path[depth]);
                            writer.push((row, column), value, format, indent * self.options.indent, part(depth as u32));
                        }
                    }
                }
                PivotLineKind::Subtotal(_) | PivotLineKind::GrandTotal => {
                    let depth = (line.path.len() as u32).saturating_sub(1);
                    let (column, indent) = self.label_place(depth);
                    let text = writer.total(&self.rows, line);
                    writer.push((row, column), CellValue::Text(text.into()), None, indent * self.options.indent, part(depth));
                }
            }
        }
    }

    /// What a cell of the worksheet is for, if it is one of the table.
    pub fn part_at(&self, cell: CellRef) -> Option<PivotPart> {
        if let Some(pages) = self.page_range().filter(|pages| pages.contains(cell)) {
            let (row, column) = (cell.row - pages.start.row, cell.column - pages.start.column);
            let (_, places) = self.page_places();
            return places.iter().zip(0..).find_map(|((own_row, own_column), page)| {
                let is_own = *own_row == row;
                (is_own && *own_column == column)
                    .then_some(PivotPart::PageName(page))
                    .or((is_own && own_column + 1 == column).then_some(PivotPart::PageItem(page)))
            });
        }
        if !self.range.contains(cell) {
            return None;
        }
        let (row, column) = (cell.row - self.range.start.row, cell.column - self.range.start.column);
        let first = u32::from(self.has_caption_row && !self.columns.is_empty());
        match (row.checked_sub(self.header_rows), column.checked_sub(self.label_columns)) {
            (Some(row), Some(column)) => Some(PivotPart::Value { row, column }),
            (Some(line), None) => {
                let path = self.row_lines.get(line as usize).map_or(0, |line| line.path.len() as u32);
                let is_own = |depth: &u32| self.label_place(*depth).0 == column;
                // A cell beside a total or an item that is closed belongs to the field of its column.
                let depth = (0..path.max(1)).rev().find(is_own).or_else(|| (path..self.rows.len() as u32).find(is_own));
                Some(PivotPart::RowLabel { line, depth: depth.unwrap_or(0) })
            }
            (None, None) => {
                let count = if self.options.shares_captions { self.rows.len().min(1) } else { self.rows.len() };
                let depth = (0..count as u32).find(|depth| self.label_place(*depth) == (column, 0));
                let caption = depth.filter(|_| row + 1 == self.header_rows && self.options.has_headers);
                Some(match caption {
                    Some(depth) => PivotPart::RowCaption(depth),
                    None if row == 0 && column == 0 && self.values.len() == 1 => PivotPart::ValueName,
                    None => PivotPart::Corner,
                })
            }
            (None, Some(line)) => Some(if self.columns.is_empty() {
                PivotPart::ValueName
            } else if row < first {
                let count = if self.shares_column_caption() { 1 } else { self.columns.len() as u32 };
                if line < count && self.options.has_headers {
                    PivotPart::ColumnCaption(line)
                } else {
                    PivotPart::Corner
                }
            } else {
                PivotPart::ColumnLabel { line, depth: row - first }
            }),
        }
    }

    /// Takes the captions from cells that were written before: programs in other languages, and
    /// older ones, have other words in them than the table says.
    pub fn follow_captions(&mut self, cells: &CellStore) {
        let text = |row: u32, column: u32| {
            let cell = CellRef::new(self.range.start.row + row, self.range.start.column + column);
            cells.value(cell).as_text().filter(|text| !text.trim().is_empty()).map(Arc::from)
        };
        let other = |caption: Option<Arc<str>>, usual: &str| caption.filter(|caption| **caption != *usual);
        if self.options.shares_captions && self.options.has_headers {
            let has_fields = |axis: &[AxisField]| axis.iter().any(|field| *field != AxisField::Values);
            if self.options.row_caption.is_none() && has_fields(&self.rows) && self.header_rows > 0 {
                self.options.row_caption = other(text(self.header_rows - 1, 0), "Row Labels");
            }
            if self.options.column_caption.is_none() && has_fields(&self.columns) && self.has_caption_row {
                self.options.column_caption = other(text(0, self.label_columns), "Column Labels");
            }
        }
        if self.options.total_caption.is_none() && self.label_columns > 0 && !self.rows.contains(&AxisField::Values) {
            if let Some(line) = self.row_lines.iter().position(|line| line.kind == PivotLineKind::GrandTotal) {
                self.options.total_caption = other(text(self.header_rows + line as u32, 0), "Grand Total");
            }
        }
    }

    /// The button of a cell.
    pub fn button_at(&self, cell: CellRef) -> Option<PivotButton> {
        let is_field = |is_rows: bool, depth: u32| matches!(self.axis(is_rows).get(depth as usize), Some(AxisField::Field(_)));
        match self.part_at(cell)? {
            PivotPart::RowCaption(depth) => {
                let column = self.label_place(depth).0;
                let is_own = |depth: &u32| self.options.shares_captions || self.label_place(*depth).0 == column;
                let field = (depth..self.rows.len() as u32).take_while(is_own).find(|depth| is_field(true, *depth))?;
                Some(PivotButton::Filter { is_rows: true, depth: field })
            }
            PivotPart::ColumnCaption(depth) => {
                let is_shared = self.shares_column_caption();
                let last = if is_shared { self.columns.len() as u32 } else { depth + 1 };
                let field = (depth..last).find(|depth| is_field(false, *depth))?;
                Some(PivotButton::Filter { is_rows: false, depth: field })
            }
            PivotPart::PageItem(page) => Some(PivotButton::Page(page)),
            PivotPart::RowLabel { line, depth } => self.expand_button(true, line, depth),
            PivotPart::ColumnLabel { line, depth } => self.expand_button(false, line, depth),
            _ => None,
        }
    }

    /// Whether the fields of a button have a filter, and if they are sorted, whether from the last
    /// item down.
    pub fn button_state(&self, button: PivotButton) -> (bool, Option<bool>) {
        let is_filtered = |field: u32| {
            self.filters.iter().any(|filter| filter.field == field)
                || self.fields.get(field as usize).is_some_and(|field| field.has_hidden_items())
        };
        match button {
            PivotButton::Page(page) => {
                let page = self.pages.get(page as usize);
                (page.is_some_and(|page| page.item.is_some() || is_filtered(page.field)), None)
            }
            PivotButton::Filter { .. } => {
                let fields = self.button_fields(button);
                let order = fields.iter().find_map(|field| match self.fields.get(*field as usize)?.sort {
                    PivotSort::Manual => None,
                    sort => Some(sort == PivotSort::Descending),
                });
                (fields.into_iter().any(is_filtered), order)
            }
            PivotButton::Expand { .. } => (false, None),
        }
    }

    /// The fields that the menu of a button is for: all of an axis, where they share the caption.
    pub fn button_fields(&self, button: PivotButton) -> Vec<u32> {
        let field = |field: &AxisField| match field {
            AxisField::Field(field) => Some(*field),
            AxisField::Values => None,
        };
        match button {
            PivotButton::Page(page) => self.pages.get(page as usize).map(|page| page.field).into_iter().collect(),
            PivotButton::Filter { is_rows, .. }
                if if is_rows { self.options.shares_captions } else { self.shares_column_caption() } =>
            {
                self.axis(is_rows).iter().filter_map(field).collect()
            }
            PivotButton::Filter { is_rows, depth } => {
                let column = |depth: u32| if is_rows { self.label_place(depth).0 } else { depth };
                let fields = self.axis(is_rows).iter().zip(0..).skip(depth as usize);
                fields.take_while(|(_, at)| column(*at) == column(depth)).filter_map(|(own, _)| field(own)).collect()
            }
            PivotButton::Expand { .. } => Vec::new(),
        }
    }

    fn expand_button(&self, is_rows: bool, line: u32, depth: u32) -> Option<PivotButton> {
        if !self.options.has_expand_buttons || !self.has_inner_field(is_rows, depth) {
            return None;
        }
        let lines = if is_rows { &self.row_lines } else { &self.column_lines };
        let own = lines.get(line as usize)?;
        let before = line.checked_sub(1).map(|before| &lines[before as usize]);
        let item = *own.path.get(depth as usize)?;
        let is_collapsed = self.is_collapsed(is_rows, depth, item);
        let is_shown = matches!(self.axis(is_rows)[depth as usize], AxisField::Field(_))
            && (own.kind == PivotLineKind::Item || is_collapsed)
            && common(own, before) <= depth as usize;
        is_shown.then_some(PivotButton::Expand { is_rows, line, depth, is_collapsed })
    }
}
