//! Copying cells and pasting them.

use super::cells::is_covered;
use super::ranged::{add, cut_out, part_of};
use super::{check_count, EditError, Entry, Result, MOST_CELLS};
use crate::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::formula::{Area, BinaryOperator, CellPart, Expression, Formula, FormulaKind, Reference, SheetPrefix};
use crate::store::{Cell, StyleId};
use crate::style::{CellStyle, Color, Fill};
use crate::value::{CellValue, ErrorKind};
use crate::workbook::{Workbook, WorkbookError};
use crate::worksheet::{Hyperlink, SheetId, Worksheet};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// Cells that were copied. It keeps them as they were.
#[derive(Clone, Debug)]
pub struct Clip {
    workbook: Workbook,
    pub sheet: SheetId,
    pub ranges: Vec<RangeRef>,
    /// The cells move when they are pasted.
    pub is_cut: bool,
    /// The rows and the columns that are copied. A filter leaves some of the rows out.
    rows: Lines,
    columns: Lines,
}

/// The rows or columns of a clip, as spans of them that follow each other.
#[derive(Clone, Debug)]
struct Lines {
    spans: Vec<(u32, u32)>,
    count: u32,
}

impl Lines {
    fn new(spans: Vec<(u32, u32)>) -> Self {
        let count = spans.iter().map(|(first, last)| last - first + 1).sum();
        Self { spans, count }
    }

    /// The places of a row or column in the clip.
    fn places(&self, index: u32) -> impl Iterator<Item = u32> + '_ {
        let mut before = 0;
        self.spans.iter().filter_map(move |&(first, last)| {
            let at = before;
            before += last - first + 1;
            (first..=last).contains(&index).then(|| at + index - first)
        })
    }

    /// The row or the column at a place of the clip.
    fn at(&self, mut place: u32) -> Option<u32> {
        for (first, last) in &self.spans {
            let count = last - first + 1;
            if place < count {
                return Some(first + place);
            }
            place -= count;
        }
        None
    }
}

/// What of the copied cells is pasted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PasteWhat {
    #[default]
    All,
    AllExceptBorders,
    Formulas,
    FormulasAndNumberFormats,
    Values,
    ValuesAndNumberFormats,
    ValuesAndFormats,
    Formats,
    Comments,
    Validations,
    ColumnWidths,
    /// Formulas that refer to the copied cells.
    Links,
}

/// What is calculated with the cells that are there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PasteOperation {
    #[default]
    None,
    Add,
    Subtract,
    Multiply,
    Divide,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PasteOptions {
    pub what: PasteWhat,
    pub operation: PasteOperation,
    /// Cells without content leave those that are there.
    pub skip_blanks: bool,
    /// Rows become columns.
    pub transpose: bool,
    /// The columns get the widths of the copied ones, too.
    pub column_widths: bool,
}

impl PasteWhat {
    const fn has_contents(self) -> bool {
        !matches!(self, Self::Formats | Self::Comments | Self::Validations | Self::ColumnWidths)
    }

    const fn has_formats(self) -> bool {
        matches!(self, Self::All | Self::AllExceptBorders | Self::ValuesAndFormats | Self::Formats)
    }

    const fn has_number_formats(self) -> bool {
        matches!(self, Self::FormulasAndNumberFormats | Self::ValuesAndNumberFormats)
    }

    const fn has_everything(self) -> bool {
        matches!(self, Self::All | Self::AllExceptBorders)
    }

    const fn is_values(self) -> bool {
        matches!(self, Self::Values | Self::ValuesAndNumberFormats | Self::ValuesAndFormats)
    }
}

impl Clip {
    /// Copies ranges, or notes them for a move. Several ranges must have the same rows or columns.
    pub fn new(workbook: &Workbook, sheet: SheetId, ranges: &[RangeRef], is_cut: bool) -> Result<Self> {
        let worksheet = workbook.sheet(sheet).ok_or(WorkbookError::UnknownSheet)?;
        let (Some(first), true) = (ranges.first(), !is_cut || ranges.len() == 1) else {
            return Err(EditError::SeveralRanges);
        };
        let same_columns =
            ranges.iter().all(|range| (range.start.column, range.end.column) == (first.start.column, first.end.column));
        let same_rows = ranges.iter().all(|range| (range.start.row, range.end.row) == (first.start.row, first.end.row));
        if !same_columns && !same_rows {
            return Err(EditError::SeveralRanges);
        }
        let all_rows = |range: &RangeRef| (range.start.row, range.end.row);
        let all_columns = |range: &RangeRef| (range.start.column, range.end.column);
        let mut ranges = ranges.to_vec();
        ranges.sort_by_key(|range| (range.start.row, range.start.column));
        let mut rows = if same_columns { ranges.iter().map(all_rows).collect() } else { vec![all_rows(first)] };
        let columns = if same_columns { vec![all_columns(first)] } else { ranges.iter().map(all_columns).collect() };
        if !is_cut && worksheet.filters().any(|filter| filter.columns.iter().any(|column| column.criteria.is_some())) {
            rows = rows.into_iter().flat_map(|(first, last)| visible(worksheet, first, last)).collect();
            if rows.is_empty() {
                return Err(EditError::NoData);
            }
        }
        Ok(Self { workbook: workbook.clone(), sheet, ranges, is_cut, rows: Lines::new(rows), columns: Lines::new(columns) })
    }

    fn worksheet(&self) -> Option<&Worksheet> {
        self.workbook.sheet(self.sheet)
    }

    /// How many rows and columns are copied.
    pub const fn size(&self) -> (u32, u32) {
        (self.rows.count, self.columns.count)
    }

    /// Whether a workbook is the one the cells are from.
    pub fn is_from(&self, workbook: &Workbook) -> bool {
        self.workbook.is_state_of(workbook)
    }

    /// The cells as text, with tabs between columns: what other programs get.
    pub fn text(&self) -> String {
        let Some(sheet) = self.worksheet() else {
            return String::new();
        };
        let used = sheet.cells.used_range();
        let mut text = String::new();
        // Whole columns end with the last row that has something.
        let last_row = used.map_or(0, |used| used.end.row);
        let last_column = used.map_or(0, |used| used.end.column);
        for (from, to) in &self.rows.spans {
            let is_long = to - from > 100_000;
            for row in *from..=if is_long { (*to).min(last_row) } else { *to } {
                let mut is_first = true;
                for (from, to) in &self.columns.spans {
                    let is_long = to - from > 1_000;
                    for column in *from..=if is_long { (*to).min(last_column) } else { *to } {
                        if !std::mem::take(&mut is_first) {
                            text.push('\t');
                        }
                        let shown = self.workbook.shown_text(self.sheet, CellRef::new(row, column));
                        if shown.contains(['\t', '\n', '\r', '"']) && shown.contains(['\t', '\n', '\r']) {
                            text.push('"');
                            text.push_str(&shown.replace('"', "\"\""));
                            text.push('"');
                        } else {
                            text.push_str(&shown);
                        }
                    }
                }
                text.push_str("\r\n");
            }
        }
        text
    }

    /// The copied worksheet and its rows and columns, for other forms of the cells.
    pub fn source(&self) -> (&Workbook, impl Iterator<Item = u32> + '_, impl Iterator<Item = u32> + '_) {
        let all = |lines: &Lines| lines.spans.clone().into_iter().flat_map(|(first, last)| first..=last);
        (&self.workbook, all(&self.rows), all(&self.columns))
    }
}

/// The spans of rows that no filter hides.
fn visible(sheet: &Worksheet, first: u32, last: u32) -> Vec<(u32, u32)> {
    let mut spans: Vec<(u32, u32)> = Vec::new();
    for row in first..=last {
        if sheet.is_filtered_out(row) {
            continue;
        }
        match spans.last_mut() {
            Some((_, end)) if *end + 1 == row => *end = row,
            _ => spans.push((row, row)),
        }
    }
    spans
}

/// Translates the formats of a clip to those of a workbook.
pub(super) struct Styles<'a> {
    source: &'a Workbook,
    /// The colors of the theme stay as they look where the themes differ.
    is_same_theme: bool,
    is_same_table: bool,
    known: FxHashMap<(StyleId, StyleId), StyleId>,
    what: PasteWhat,
}

impl<'a> Styles<'a> {
    pub(super) fn new(source: &'a Workbook, target: &Workbook, what: PasteWhat) -> Self {
        Self {
            source,
            is_same_theme: source.palette == target.palette,
            is_same_table: Arc::ptr_eq(&source.styles, &target.styles),
            known: FxHashMap::default(),
            what,
        }
    }

    /// The format of a cell that had `old` when a cell with `new` is pasted into it.
    pub(super) fn pasted(&mut self, target: &mut Workbook, old: StyleId, new: StyleId) -> StyleId {
        let needs_old = self.what.has_number_formats() || self.what == PasteWhat::AllExceptBorders;
        let old = if needs_old { old } else { StyleId::default() };
        if !needs_old && self.is_same_table {
            return new;
        }
        if let Some(id) = self.known.get(&(old, new)) {
            return *id;
        }
        let style = self.source.styles.get(new);
        let mut style = if self.what.has_number_formats() {
            CellStyle { number_format: style.number_format.clone(), ..CellStyle::clone(target.styles.get(old)) }
        } else {
            CellStyle::clone(style)
        };
        if self.what == PasteWhat::AllExceptBorders {
            style.borders = target.styles.get(old).borders;
        }
        if !self.what.has_number_formats() {
            if !self.is_same_theme {
                self.keep_colors(&mut style);
            }
            let name = self.source.styles.named.get(style.named as usize).map(|named| &named.name);
            let same = target.styles.named.iter().position(|named| Some(&named.name) == name);
            style.named = same.unwrap_or_default() as u32;
        }
        let id = Arc::make_mut(&mut target.styles).add(style);
        self.known.insert((old, new), id);
        id
    }

    fn keep_colors(&self, style: &mut CellStyle) {
        let keep = |color: &mut Color| {
            // Text and background of the theme follow the other theme.
            if matches!(color, Color::Theme { index: 2.., .. } | Color::Indexed { .. }) {
                if let Some(argb) = self.source.palette.resolve(*color) {
                    *color = Color::Argb(argb);
                }
            }
        };
        keep(&mut style.font.color);
        if let Fill::Pattern { foreground, background, .. } = &mut style.fill {
            keep(foreground);
            keep(background);
        }
        let borders = &mut style.borders;
        for border in [&mut borders.left, &mut borders.right, &mut borders.top, &mut borders.bottom, &mut borders.diagonal] {
            keep(&mut border.color);
        }
    }
}

impl Workbook {
    /// Pastes cells into a range, which they fill several times where it has room. The result is
    /// the range with the new cells.
    pub fn paste(&mut self, sheet: SheetId, target: RangeRef, clip: &Clip, options: PasteOptions) -> Result<RangeRef> {
        let is_own = clip.is_from(self);
        if clip.is_cut && is_own {
            let range = *clip.ranges.first().ok_or(EditError::NoData)?;
            return self.move_cells(clip.sheet, range, sheet, target.start);
        }
        let source = clip.worksheet().ok_or(WorkbookError::UnknownSheet)?;
        let (mut height, mut width) = clip.size();
        if options.transpose {
            std::mem::swap(&mut height, &mut width);
        }
        let worksheet = self.sheet(sheet).ok_or(WorkbookError::UnknownSheet)?;
        // A merged cell is one cell.
        let is_one = height == 1 && width == 1;
        let in_merge = is_one && worksheet.merge_at(target.start) == Some(target);
        let times = |size: u32, count: u32| {
            if size.is_multiple_of(count) {
                Some(size / count)
            } else {
                (size == 1).then_some(1)
            }
        };
        let (times_down, times_across) = match (times(target.row_count(), height), times(target.column_count(), width)) {
            _ if in_merge => (1, 1),
            (Some(down), Some(across)) => (down, across),
            _ => (1, 1),
        };
        let end = target.start.offset(i64::from(height * times_down) - 1, i64::from(width * times_across) - 1);
        let goal = RangeRef { start: target.start, end: end.ok_or(EditError::OutOfSpace)? };
        let goal = if in_merge { target } else { goal };
        if options.what == PasteWhat::ColumnWidths || options.column_widths {
            self.paste_widths(sheet, source, clip, goal)?;
            if options.what == PasteWhat::ColumnWidths {
                return Ok(goal);
            }
        }
        let what = options.what;
        // A clip as large as the worksheet is fine once: most of it has nothing.
        let times = u64::from(times_down) * u64::from(times_across);
        if times > 1 {
            let used = clip.ranges.iter().filter_map(|range| source.cells.used_range_in(*range));
            check_count(times.saturating_mul(used.map(|range| range.cell_count()).sum::<u64>().max(1)))?;
        }
        if what.has_contents() {
            self.editable(sheet, goal)?;
            self.drop_pivots(sheet, goal);
        } else if what.has_formats() {
            self.allowed(sheet, |protection| protection.format_cells)?;
        }
        let worksheet = self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?;
        if what.has_formats() && !in_merge && !is_one {
            let is_torn = |merge: &RangeRef| merge.intersection(&goal).is_some_and(|common| common != *merge);
            if worksheet.merges.iter().any(is_torn) {
                return Err(EditError::Merged);
            }
            if worksheet.merges.iter().any(|merge| goal.contains_range(merge)) {
                Arc::make_mut(&mut worksheet.merges).retain(|merge| !goal.contains_range(merge));
            }
        }
        // The cells that stay empty lose what they had.
        if !options.skip_blanks && options.operation == PasteOperation::None {
            match (what.has_contents(), what.has_formats()) {
                (true, true) if what != PasteWhat::AllExceptBorders => worksheet.cells.clear(goal),
                (true, _) => worksheet.cells.clear_contents(goal),
                (false, true) => worksheet.cells.map_styles(goal, |_| StyleId::default()),
                _ => {}
            }
        }
        let mut styles = Styles::new(&clip.workbook, self, what);
        let place = |row: u32, column: u32, down: u32, across: u32| {
            let (row, column) = if options.transpose { (column, row) } else { (row, column) };
            CellRef::new(goal.start.row + down * height + row, goal.start.column + across * width + column)
        };
        let is_link = what == PasteWhat::Links;
        if is_link {
            if !is_own {
                return Err(EditError::NoData);
            }
            self.paste_links(sheet, clip, goal, height, width, options.transpose)?;
            return Ok(goal);
        }
        if what.has_contents() || what.has_formats() {
            self.paste_cells(sheet, source, clip, &mut styles, options, (times_down, times_across), &place)?;
        }
        self.paste_attached(sheet, source, clip, options, (times_down, times_across), &place);
        if what.has_contents() {
            self.complete_tables(sheet, goal, false)?;
        }
        Ok(goal)
    }

    #[allow(clippy::too_many_arguments)]
    fn paste_cells(
        &mut self,
        id: SheetId,
        source: &Worksheet,
        clip: &Clip,
        styles: &mut Styles<'_>,
        options: PasteOptions,
        times: (u32, u32),
        place: &impl Fn(u32, u32, u32, u32) -> CellRef,
    ) -> Result {
        let what = options.what;
        let is_own = clip.is_from(self);
        // Formulas of another workbook keep their value where this one lacks their worksheet.
        let has_sheets = |expression: &Expression, workbook: &Self| {
            let mut has_all = true;
            expression.for_each_sheet(&mut |sheet| {
                has_all &= sheet.workbook.is_none() && workbook.sheet_named(&sheet.first).is_some();
            });
            has_all
        };
        // Where the source is in formatted rows and columns, all its cells have a format.
        let has_lines =
            [&source.rows, &source.columns].iter().any(|axis| axis.spans().any(|(_, _, entry)| entry.style.is_some()));
        let count = u64::from(clip.rows.count) * u64::from(clip.columns.count);
        let needs_all = count <= MOST_CELLS && (options.operation != PasteOperation::None || (has_lines && what.has_formats()));
        let mut cells: Vec<(u32, u32, CellRef, Cell)> = Vec::new();
        for (first_column, last_column) in &clip.columns.spans {
            for (first_row, last_row) in &clip.rows.spans {
                let range = RangeRef::new(CellRef::new(*first_row, *first_column), CellRef::new(*last_row, *last_column));
                let mut add = |cell: CellRef, content: Cell| {
                    // A span is in the clip once; the places of both are those of this one.
                    for row in clip.rows.places(cell.row) {
                        for column in clip.columns.places(cell.column) {
                            cells.push((row, column, cell, content.clone()));
                        }
                    }
                };
                if needs_all {
                    for cell in range.cells() {
                        let content = source.cells.cell(cell);
                        add(cell, Cell { style: source.style(cell), ..content });
                    }
                } else {
                    source.cells.for_each_cell(range, &mut add);
                }
            }
        }
        let now = CellValue::Empty;
        for (row, column, from, mut content) in cells {
            let is_blank = content.formula.is_none() && content.value == now;
            if is_blank && options.skip_blanks {
                continue;
            }
            if let Some(formula) = content.formula.take().filter(|_| what.has_contents() && !what.is_values()) {
                if is_own || has_sheets(&formula.expression, self) {
                    content.formula = Some(formula);
                }
            }
            if !what.has_everything() {
                content.runs = None;
            }
            for down in 0..times.0 {
                for across in 0..times.1 {
                    let to = place(row, column, down, across);
                    let old = self.style_id(id, to);
                    let style = if what.has_formats() || what.has_number_formats() {
                        styles.pasted(self, old, content.style)
                    } else {
                        self.sheet(id).map(|sheet| sheet.cells.style(to)).unwrap_or_default()
                    };
                    let mut new = content.clone();
                    if options.transpose {
                        new.formula = new.formula.map(|formula| {
                            let expression = transposed(&formula.at(from), from, to);
                            Arc::new(Formula { spacing: None, ..Formula::new(expression, to, formula.kind) })
                        });
                    }
                    let Some(sheet) = self.sheet_mut(id) else {
                        continue;
                    };
                    if is_covered(sheet, to) {
                        continue;
                    }
                    if !what.has_contents() {
                        sheet.cells.set_style(to, style);
                        continue;
                    }
                    if options.operation != PasteOperation::None {
                        new = combined(&sheet.cells.cell(to), to, &new, options.operation);
                    }
                    sheet.cells.set_cell(to, Cell { style, ..new });
                }
            }
        }
        Ok(())
    }

    fn paste_links(&mut self, id: SheetId, clip: &Clip, goal: RangeRef, height: u32, width: u32, transpose: bool) -> Result {
        let name = (clip.sheet != id).then(|| self.sheet(clip.sheet).map(|sheet| sheet.name.clone())).flatten();
        let is_one = clip.size() == (1, 1);
        check_count(goal.cell_count())?;
        let sheet = self.editable(id, goal)?;
        for cell in goal.cells() {
            let mut at = ((cell.row - goal.start.row) % height, (cell.column - goal.start.column) % width);
            if transpose {
                at = (at.1, at.0);
            }
            let (Some(row), Some(column)) = (clip.rows.at(at.0), clip.columns.at(at.1)) else {
                continue;
            };
            let part = |index| CellPart { index, is_absolute: is_one };
            let reference = Reference {
                sheet: name.clone().map(|first| SheetPrefix { workbook: None, first, last: None }),
                area: Area::Cell { row: part(row), column: part(column) },
            };
            let formula = Formula::new(Expression::Reference(reference), cell, FormulaKind::Dynamic);
            let style = sheet.cells.style(cell);
            sheet.cells.set_cell(cell, Cell { formula: Some(Arc::new(formula)), style, ..Cell::default() });
        }
        Ok(())
    }

    fn paste_widths(&mut self, id: SheetId, source: &Worksheet, clip: &Clip, goal: RangeRef) -> Result {
        self.allowed(id, |protection| protection.format_columns)?;
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        let columns = Arc::make_mut(&mut sheet.columns);
        for (at, column) in (goal.start.column..=goal.end.column.min(MAX_COLUMNS - 1)).enumerate() {
            let Some(from) = clip.columns.at(at as u32 % clip.columns.count) else {
                continue;
            };
            let entry = source.columns.get(from);
            columns.change(column, column, |target| {
                target.size = entry.size;
                target.is_custom_size = entry.is_custom_size;
            });
        }
        Ok(())
    }

    /// Pastes what is on the cells beside their contents.
    fn paste_attached(
        &mut self,
        id: SheetId,
        source: &Worksheet,
        clip: &Clip,
        options: PasteOptions,
        times: (u32, u32),
        place: &impl Fn(u32, u32, u32, u32) -> CellRef,
    ) {
        let what = options.what;
        let everything = what.has_everything();
        let corner = |cell: CellRef| Some((clip.rows.places(cell.row).next()?, clip.columns.places(cell.column).next()?));
        // Where a range of the source goes, if all of it was copied.
        let goes_to = |range: RangeRef, down: u32, across: u32| {
            let ((first_row, first_column), (last_row, last_column)) = (corner(range.start)?, corner(range.end)?);
            Some(RangeRef::new(place(first_row, first_column, down, across), place(last_row, last_column, down, across)))
        };
        let copies: Vec<(u32, u32)> = if u64::from(times.0) * u64::from(times.1) <= 100_000 {
            (0..times.0).flat_map(|down| (0..times.1).map(move |across| (down, across))).collect()
        } else {
            Vec::new()
        };
        let areas: Vec<RangeRef> = clip
            .rows
            .spans
            .iter()
            .flat_map(|rows| {
                clip.columns
                    .spans
                    .iter()
                    .map(move |columns| RangeRef::new(CellRef::new(rows.0, columns.0), CellRef::new(rows.1, columns.1)))
            })
            .collect();
        let goals: Vec<RangeRef> =
            copies.iter().flat_map(|(down, across)| areas.iter().filter_map(|area| goes_to(*area, *down, *across))).collect();
        let next_table = self.sheets().flat_map(|sheet| sheet.tables.iter()).map(|table| table.id).max().unwrap_or(0) + 1;
        let mut tables = Vec::new();
        if everything && !options.transpose && copies.len() == 1 {
            for table in source.tables.iter().filter(|table| areas.iter().any(|area| area.contains_range(&table.range))) {
                let Some(range) = goes_to(table.range, 0, 0) else {
                    continue;
                };
                let mut copy = table.clone();
                copy.id = next_table + tables.len() as u32;
                copy.name = self.free_table_name(&format!("{}_", table.name)).into();
                copy.range = range;
                if let Some(filter) = &mut copy.filter {
                    filter.range = goes_to(filter.range, 0, 0).unwrap_or(range);
                    filter.columns.clear();
                    filter.sort = None;
                }
                tables.push(copy);
            }
        }
        let Some(sheet) = self.sheet_mut(id) else {
            return;
        };
        let overlaps =
            |range: &RangeRef, sheet: &Worksheet| sheet.tables.iter().any(|known| known.range.intersection(range).is_some());
        tables.retain(|table| !overlaps(&table.range, sheet));
        if !tables.is_empty() {
            Arc::make_mut(&mut sheet.tables).extend(tables);
        }
        if what.has_formats() {
            let merges: Vec<_> =
                source.merges.iter().filter(|merge| areas.iter().any(|area| area.contains_range(merge))).collect();
            for (down, across) in copies.iter().filter(|_| !merges.is_empty()) {
                let new = merges.iter().filter_map(|merge| goes_to(**merge, *down, *across));
                Arc::make_mut(&mut sheet.merges).extend(new);
            }
        }
        if everything || what == PasteWhat::Comments {
            let comments: Vec<_> =
                source.comments.iter().filter(|(cell, _)| areas.iter().any(|area| area.contains(**cell))).collect();
            let has_old = sheet.comments.keys().any(|cell| goals.iter().any(|goal| goal.contains(*cell)));
            if has_old || !comments.is_empty() {
                let target = Arc::make_mut(&mut sheet.comments);
                if !options.skip_blanks {
                    target.retain(|cell, _| !goals.iter().any(|goal| goal.contains(*cell)));
                }
                for (down, across) in &copies {
                    for (cell, comment) in &comments {
                        if let Some(range) = goes_to(RangeRef::cell(**cell), *down, *across) {
                            target.insert(range.start, (*comment).clone());
                        }
                    }
                }
            }
        }
        if everything {
            let links: Vec<_> =
                source.hyperlinks.iter().filter(|link| areas.iter().any(|area| area.contains_range(&link.range))).collect();
            if sheet.hyperlinks.iter().any(|link| goals.iter().any(|goal| goal.contains_range(&link.range))) {
                Arc::make_mut(&mut sheet.hyperlinks).retain(|link| !goals.iter().any(|goal| goal.contains_range(&link.range)));
            }
            for (down, across) in copies.iter().filter(|_| !links.is_empty()) {
                let new = links
                    .iter()
                    .filter_map(|link| Some(Hyperlink { range: goes_to(link.range, *down, *across)?, ..Hyperlink::clone(link) }));
                Arc::make_mut(&mut sheet.hyperlinks).extend(new);
            }
        }
        let has_validations = everything || what == PasteWhat::Validations;
        let has_rules = what.has_formats();
        if options.transpose {
            return;
        }
        for goal in &goals {
            if has_validations {
                cut_out(&mut sheet.validations, *goal);
            }
            if has_rules {
                cut_out(&mut sheet.conditional_formats, *goal);
            }
        }
        for area in &areas {
            for (down, across) in &copies {
                let Some(goal) = goes_to(*area, *down, *across) else {
                    continue;
                };
                let (rows, columns) = (
                    i64::from(goal.start.row) - i64::from(area.start.row),
                    i64::from(goal.start.column) - i64::from(area.start.column),
                );
                let shifted = |range: &mut RangeRef| {
                    *range = crate::formula::shifted_range(*range, rows, columns).unwrap_or(goal);
                };
                let copied = |formula: &Expression| formula.copied_by(rows, columns);
                if has_validations {
                    for mut item in part_of(&source.validations, *area) {
                        item.ranges.iter_mut().for_each(shifted);
                        item.map_formulas(&copied);
                        add(&mut sheet.validations, item, false);
                    }
                }
                if has_rules {
                    for mut item in part_of(&source.conditional_formats, *area).into_iter().rev() {
                        item.ranges.iter_mut().for_each(shifted);
                        item.map_formulas(&copied);
                        add(&mut sheet.conditional_formats, item, true);
                    }
                }
            }
        }
    }

    /// Pastes a text with tabs and line ends, as other programs copy cells. Each cell gets its part
    /// as if it was typed.
    pub fn paste_text(&mut self, id: SheetId, target: RangeRef, text: &str, now: f64) -> Result<RangeRef> {
        let rows = split_text(text);
        let width = rows.iter().map(Vec::len).max().unwrap_or(0) as u32;
        let height = rows.len() as u32;
        if width == 0 || height == 0 {
            return Err(EditError::NoData);
        }
        let times = |size: u32, count: u32| {
            if size.is_multiple_of(count) {
                size / count
            } else {
                1
            }
        };
        let (down, across) = (times(target.row_count(), height), times(target.column_count(), width));
        let fits = target.start.row + height <= MAX_ROWS && target.start.column + width <= MAX_COLUMNS;
        if !fits {
            return Err(EditError::OutOfSpace);
        }
        let goal = RangeRef {
            start: target.start,
            end: CellRef::new(target.start.row + height * down - 1, target.start.column + width * across - 1),
        };
        check_count(goal.cell_count())?;
        self.editable(id, goal)?;
        self.drop_pivots(id, goal);
        for cell in goal.cells() {
            let (row, column) = ((cell.row - goal.start.row) % height, (cell.column - goal.start.column) % width);
            let text = rows[row as usize].get(column as usize).map_or("", |text| text);
            if self.sheet(id).is_some_and(|sheet| is_covered(sheet, cell)) {
                continue;
            }
            let entry = Entry { text, now };
            if self.put(id, &[RangeRef::cell(cell)], cell, entry).is_err() {
                // What is no formula stays a text.
                let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
                sheet.cells.set_value(cell, &CellValue::text(text));
            }
        }
        self.complete_tables(id, goal, false)?;
        Ok(goal)
    }
}

/// The rows and cells of a text with tabs. A cell in quotes may have tabs and line ends.
pub(crate) fn split_text(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut characters = text.chars().peekable();
    let (mut is_start, mut is_quoted) = (true, false);
    while let Some(character) = characters.next() {
        if is_quoted {
            match character {
                '"' if characters.peek() == Some(&'"') => {
                    characters.next();
                    cell.push('"');
                }
                '"' => is_quoted = false,
                '\r' if characters.peek() == Some(&'\n') => {}
                other => cell.push(other),
            }
            continue;
        }
        match character {
            '"' if is_start => is_quoted = true,
            '\t' => row.push(std::mem::take(&mut cell)),
            '\r' | '\n' => {
                if character == '\r' && characters.peek() == Some(&'\n') {
                    characters.next();
                }
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            '\0' => {}
            other => cell.push(other),
        }
        is_start = matches!(character, '\t' | '\r' | '\n');
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// The result of an operation on the cell that is there and the pasted one.
fn combined(old: &Cell, at: CellRef, new: &Cell, operation: PasteOperation) -> Cell {
    let operator = match operation {
        PasteOperation::None => return new.clone(),
        PasteOperation::Add => BinaryOperator::Add,
        PasteOperation::Subtract => BinaryOperator::Subtract,
        PasteOperation::Multiply => BinaryOperator::Multiply,
        PasteOperation::Divide => BinaryOperator::Divide,
    };
    let number = |cell: &Cell| match cell.value {
        CellValue::Number(number) => Some(number),
        CellValue::Empty => Some(0.0),
        _ => None,
    };
    if old.formula.is_none() && new.formula.is_none() {
        let (Some(a), Some(b)) = (number(old), number(new)) else {
            return old.clone();
        };
        let value = match operator {
            BinaryOperator::Add => CellValue::from(a + b),
            BinaryOperator::Subtract => CellValue::from(a - b),
            BinaryOperator::Multiply => CellValue::from(a * b),
            _ if b == 0.0 => CellValue::Error(ErrorKind::DivisionByZero),
            _ => CellValue::from(a / b),
        };
        return Cell { value, ..Cell::default() };
    }
    let operand = |cell: &Cell| match &cell.formula {
        Some(formula) => Some(Expression::Parentheses(Box::new(formula.at(at)))),
        None => number(cell).map(Expression::Number),
    };
    let (Some(a), Some(b)) = (operand(old), operand(new)) else {
        return old.clone();
    };
    let expression = Expression::Binary(operator, Box::new(a), Box::new(b));
    Cell { formula: Some(Arc::new(Formula::new(expression, at, FormulaKind::Dynamic))), ..Cell::default() }
}

/// A formula from the cell `from` in the cell `to`, when rows became columns.
fn transposed(expression: &Expression, from: CellRef, to: CellRef) -> Expression {
    let swap = |(row, column): (CellPart, CellPart)| -> Option<(CellPart, CellPart)> {
        if row.is_absolute && column.is_absolute {
            return Some((row, column));
        }
        let part = |part: CellPart, from: u32, to: u32, limit: u32| {
            let index =
                if part.is_absolute { i64::from(part.index) } else { i64::from(part.index) - i64::from(from) + i64::from(to) };
            (0..i64::from(limit)).contains(&index).then_some(CellPart { index: index as u32, ..part })
        };
        Some((part(column, from.column, to.row, MAX_ROWS)?, part(row, from.row, to.column, MAX_COLUMNS)?))
    };
    expression.map_references(&mut |reference| {
        let area = match reference.area {
            Area::Cell { row, column } => swap((row, column)).map(|(row, column)| Area::Cell { row, column }),
            Area::Range { first, last } => swap(first).zip(swap(last)).map(|(first, last)| Area::Range { first, last }),
            // Whole rows do not become columns; they stay.
            other => Some(other),
        };
        match area {
            Some(area) => Expression::Reference(Reference { sheet: reference.sheet.clone(), area }),
            None => Expression::Error(ErrorKind::Reference),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::super::Document;
    use super::*;
    use crate::StyleChange;

    fn paste(document: &mut Document, from: &str, to: &str, options: PasteOptions) -> Result<RangeRef> {
        let sheet = document.workbook().active_sheet;
        let clip = Clip::new(document.workbook(), sheet, &[range(from)], false)?;
        document.edit("Paste", |workbook| workbook.paste(sheet, range(to), &clip, options))
    }

    fn only(what: PasteWhat) -> PasteOptions {
        PasteOptions { what, ..Default::default() }
    }

    #[test]
    fn a_copy_fills_the_selection() {
        let mut document = document(&[("A1", "1"), ("B1", "=A1+1"), ("D5", "old")]);
        let goal = paste(&mut document, "A1:B1", "D3:E5", PasteOptions::default()).unwrap();
        assert_eq!(goal, range("D3:E5"));
        assert_eq!(shown_all(&document, "D3:E5"), ["1", "2", "1", "2", "1", "2"]);
        assert_eq!(typed(&document, "E5"), "=D5+1");
        // Where it does not fit it goes once to the corner.
        assert_eq!(paste(&mut document, "A1:B1", "G1:I1", PasteOptions::default()), Ok(range("G1:H1")));
        // One column takes as many columns as there are.
        assert_eq!(paste(&mut document, "A1:B1", "G4:G6", PasteOptions::default()), Ok(range("G4:H6")));
    }

    #[test]
    fn parts_of_cells_are_pasted() {
        let mut document = document(&[("A1", "50%"), ("A2", "=A1*2"), ("C1", "1"), ("C2", "2")]);
        paste(&mut document, "A1:A2", "C1", only(PasteWhat::Values)).unwrap();
        assert_eq!((typed(&document, "C2"), shown(&document, "C1")), ("1".into(), "0.5".into()));
        paste(&mut document, "A1:A2", "D1", only(PasteWhat::ValuesAndNumberFormats)).unwrap();
        assert_eq!(shown_all(&document, "D1:D2"), ["50%", "100%"]);
        paste(&mut document, "A1", "C2", only(PasteWhat::Formats)).unwrap();
        assert_eq!(shown(&document, "C2"), "100%");
        paste(&mut document, "A2", "E1", only(PasteWhat::Links)).unwrap();
        assert_eq!(typed(&document, "E1"), "=$A$2");
    }

    #[test]
    fn pasted_numbers_are_added() {
        let mut document = document(&[("A1", "2"), ("B1", "10"), ("B2", "=B1*2"), ("B3", "x")]);
        let add = PasteOptions { what: PasteWhat::Values, operation: PasteOperation::Add, ..Default::default() };
        paste(&mut document, "A1", "B1:B4", add).unwrap();
        assert_eq!(shown_all(&document, "B1:B4"), ["12", "26", "x", "2"]);
        assert_eq!(typed(&document, "B2"), "=(B1*2)+2");
    }

    #[test]
    fn rows_become_columns() {
        let mut document = document(&[("A1", "1"), ("A2", "2"), ("B1", "=A1*10"), ("B2", "=$A$2*10")]);
        let options = PasteOptions { transpose: true, ..Default::default() };
        assert_eq!(paste(&mut document, "A1:B2", "D1", options), Ok(range("D1:E2")));
        assert_eq!(shown_all(&document, "D1:E2"), ["1", "2", "10", "20"]);
        assert_eq!((typed(&document, "D2"), typed(&document, "E2")), ("=D1*10".into(), "=$A$2*10".into()));
    }

    #[test]
    fn blanks_can_leave_what_is_there() {
        let mut document = document(&[("A1", "1"), ("A3", "3"), ("B1", "a"), ("B2", "b"), ("B3", "c")]);
        paste(&mut document, "A1:A3", "B1", PasteOptions { skip_blanks: true, ..Default::default() }).unwrap();
        assert_eq!(shown_all(&document, "B1:B3"), ["1", "b", "3"]);
        paste(&mut document, "A1:A3", "B1", PasteOptions::default()).unwrap();
        assert_eq!(shown_all(&document, "B1:B3"), ["1", "", "3"]);
    }

    #[test]
    fn a_cut_moves_cells_once() {
        let mut document = document(&[("A1", "1"), ("C1", "=A1")]);
        let sheet = document.workbook().active_sheet;
        let clip = Clip::new(document.workbook(), sheet, &[range("A1")], true).unwrap();
        document.edit("", |workbook| workbook.paste(sheet, range("B5"), &clip, PasteOptions::default())).unwrap();
        assert_eq!((typed(&document, "C1"), shown(&document, "A1")), ("=B5".into(), String::new()));
    }

    #[test]
    fn cells_go_to_another_workbook_with_their_look() {
        let mut source = document(&[("A1", "5%"), ("B1", "=A1*2"), ("C1", "=Sheet1!A1")]);
        let sheet = source.workbook().active_sheet;
        let accent = StyleChange { font_color: Some(Color::theme(4, 0.0)), ..Default::default() };
        source
            .edit("", |workbook| {
                let mut palette = crate::Palette::default();
                palette.theme[4] = 0x12_34_56;
                workbook.palette = Arc::new(palette);
                workbook.format(sheet, &[range("A1")], &accent)
            })
            .unwrap();
        let clip = Clip::new(source.workbook(), sheet, &[range("A1:C1")], true).unwrap();
        let mut target = document(&[]);
        target.edit("", |workbook| workbook.paste(sheet, range("B2"), &clip, PasteOptions::default())).unwrap();
        assert_eq!(shown_all(&target, "B2:D2"), ["5%", "10%", "5%"]);
        assert_eq!(typed(&target, "D2"), "=Sheet1!B2");
        let style = target.workbook().style_id(sheet, cell("B2"));
        assert_eq!(target.workbook().styles.get(style).font.color, Color::Argb(0xFF12_3456));
        assert_eq!(shown(&source, "A1"), "5%");
    }

    #[test]
    fn text_goes_out_and_comes_in() {
        let mut document = document(&[("A1", "1,000"), ("B1", "a \"b\""), ("A2", "=A1*2")]);
        let sheet = document.workbook().active_sheet;
        document.edit("", |workbook| workbook.enter_rich(sheet, cell("B2"), &"two\nlines".into())).unwrap();
        let clip = Clip::new(document.workbook(), sheet, &[range("A1:B2")], false).unwrap();
        let text = clip.text();
        assert_eq!(text, "1,000\ta \"b\"\r\n2,000\t\"two\nlines\"\r\n");
        document.edit("", |workbook| workbook.paste_text(sheet, range("D1"), &text, 0.0)).unwrap();
        assert_eq!(shown_all(&document, "D1:E2"), ["1,000", "a \"b\"", "2,000", "two\nlines"]);
    }

    #[test]
    fn rules_and_notes_go_along() {
        let mut document = document(&[("A1", "1")]);
        let sheet = document.workbook().active_sheet;
        document
            .edit("", |workbook| {
                let sheet = workbook.sheet_mut(sheet).ok_or(EditError::NoData)?;
                Arc::make_mut(&mut sheet.comments).insert(cell("A1"), Default::default());
                Arc::make_mut(&mut sheet.conditional_formats).push(crate::conditional::ConditionalFormat {
                    ranges: vec![range("A1:A9")],
                    kind: crate::conditional::ConditionKind::Formula(Arc::new(crate::parse_formula("A1>$C$1").unwrap())),
                    style: StyleChange { bold: Some(true), ..Default::default() },
                    stop_if_true: false,
                    is_pivot: false,
                });
                Ok(())
            })
            .unwrap();
        paste(&mut document, "A1:A2", "D4", PasteOptions::default()).unwrap();
        let sheet = document.workbook().sheet(sheet).unwrap();
        assert!(sheet.comments.contains_key(&cell("D4")));
        // It is the same rule, so it only gets more cells.
        assert_eq!(sheet.conditional_formats.len(), 1);
        assert_eq!(sheet.conditional_formats[0].ranges, [range("A1:A9"), range("D4:D5")]);
    }
}
