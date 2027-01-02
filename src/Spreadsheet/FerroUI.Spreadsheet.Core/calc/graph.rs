//! Which formulas read which cells.
//!
//! Cells that were filled with one formula share it, and are one group here. A group knows the
//! areas its formula reads relative to the cell, so a million filled cells take as much memory as
//! one. An index finds the groups that read a cell: a grid for each size of area, in which an area
//! is in at most four places.

use super::evaluate::{sheets_of, table_area};
use super::functions;
use super::value::AreaRef;
use crate::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::formula::{Area, BinaryOperator, CellPart, Expression, Formula, FormulaKind, TableRows};
use crate::workbook::Workbook;
use crate::worksheet::SheetId;
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

/// An area that a formula reads. Its relative parts are as in the cell the formula was written for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Dependency {
    pub sheet: SheetId,
    pub area: Area,
}

/// What a formula depends on beside the cells it names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Traits {
    /// It has another value each time.
    pub is_volatile: bool,
    /// It reads cells that only its evaluation finds.
    pub is_dynamic: bool,
    /// It depends on which rows are hidden.
    pub reads_visibility: bool,
    /// It calls functions that the crate does not have.
    pub calls_others: bool,
    /// It uses names, tables or other worksheets, which can come to mean something else.
    pub uses_names: bool,
}

pub(super) struct Group {
    pub sheet: SheetId,
    pub formula: Arc<Formula>,
    /// All its cells are in here; other cells may be as well.
    pub region: RangeRef,
    pub dependencies: Arc<[Dependency]>,
    pub traits: Traits,
    count: u32,
    generation: u32,
    is_stale: bool,
}

#[derive(Clone, Copy)]
struct Entry {
    group: u32,
    generation: u32,
    dependency: u32,
}

const ROW_SHIFTS: [u32; 6] = [0, 4, 8, 12, 16, 20];
const COLUMN_SHIFTS: [u32; 4] = [0, 4, 8, 14];

/// The areas of one size by the squares of the grid they touch.
struct Level {
    rows: u32,
    columns: u32,
    squares: FxHashMap<(u32, u32), Vec<Entry>>,
}

#[derive(Default)]
struct Index {
    levels: Vec<Level>,
}

impl Index {
    fn insert(&mut self, range: RangeRef, entry: Entry) {
        let shift = |first: u32, last: u32, shifts: &[u32]| {
            shifts.iter().copied().find(|shift| (last >> shift) - (first >> shift) <= 1).unwrap_or(20)
        };
        let rows = shift(range.start.row, range.end.row, &ROW_SHIFTS);
        let columns = shift(range.start.column, range.end.column, &COLUMN_SHIFTS);
        let level = match self.levels.iter().position(|level| (level.rows, level.columns) == (rows, columns)) {
            Some(level) => level,
            None => {
                self.levels.push(Level { rows, columns, squares: FxHashMap::default() });
                self.levels.len() - 1
            }
        };
        let squares = &mut self.levels[level].squares;
        for row in range.start.row >> rows..=range.end.row >> rows {
            for column in range.start.column >> columns..=range.end.column >> columns {
                squares.entry((row, column)).or_default().push(entry);
            }
        }
    }

    /// Calls `visit` for the entries whose areas may touch a range.
    fn find(&self, range: RangeRef, visit: &mut impl FnMut(Entry)) {
        for level in &self.levels {
            let rows = range.start.row >> level.rows..=range.end.row >> level.rows;
            let columns = range.start.column >> level.columns..=range.end.column >> level.columns;
            let touched = u64::from(rows.end() - rows.start() + 1) * u64::from(columns.end() - columns.start() + 1);
            if touched > level.squares.len() as u64 {
                for ((row, column), entries) in &level.squares {
                    if rows.contains(row) && columns.contains(column) {
                        entries.iter().copied().for_each(&mut *visit);
                    }
                }
                continue;
            }
            for row in rows {
                for column in columns.clone() {
                    if let Some(entries) = level.squares.get(&(row, column)) {
                        entries.iter().copied().for_each(&mut *visit);
                    }
                }
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Graph {
    groups: Vec<Option<Group>>,
    free: Vec<u32>,
    by_formula: FxHashMap<(SheetId, usize), u32>,
    indexes: FxHashMap<SheetId, Index>,
    stale: Vec<u32>,
    generation: u32,
    /// The entries of the indexes, and how many of them are of no use any more.
    entries: usize,
    garbage: usize,
}

/// The first and the last place of a part of a reference in cells that are `low` to `high` away
/// from where it was written. References go around at the end of a worksheet.
fn span(part: CellPart, (low, high): (i64, i64), limit: u32) -> (u32, u32) {
    if part.is_absolute {
        return (part.index, part.index);
    }
    let limit = i64::from(limit);
    let (first, last) = (i64::from(part.index) + low, i64::from(part.index) + high);
    if first.div_euclid(limit) != last.div_euclid(limit) {
        return (0, limit as u32 - 1);
    }
    (first.rem_euclid(limit) as u32, last.rem_euclid(limit) as u32)
}

/// The rows and the columns of the two corners of an area; `None` where it has all of them.
type Corners = (Option<(CellPart, CellPart)>, Option<(CellPart, CellPart)>);

fn corners(area: &Area) -> Corners {
    match *area {
        Area::Cell { row, column } => (Some((row, row)), Some((column, column))),
        Area::Range { first, last } => (Some((first.0, last.0)), Some((first.1, last.1))),
        Area::Rows(first, last) => (Some((first, last)), None),
        Area::Columns(first, last) => (None, Some((first, last))),
    }
}

/// How far the cells of a region are from where their formula was written.
fn offsets(region: RangeRef, origin: CellRef) -> ((i64, i64), (i64, i64)) {
    let by = |index: u32, origin: u32| i64::from(index) - i64::from(origin);
    (
        (by(region.start.row, origin.row), by(region.end.row, origin.row)),
        (by(region.start.column, origin.column), by(region.end.column, origin.column)),
    )
}

/// All cells that an area means in the cells of a region.
pub(super) fn covering(area: &Area, region: RangeRef, origin: CellRef) -> RangeRef {
    let (rows, columns) = offsets(region, origin);
    let along = |parts: Option<(CellPart, CellPart)>, offsets, limit| match parts {
        None => (0, limit - 1),
        Some((first, last)) => {
            let (first, last) = (span(first, offsets, limit), span(last, offsets, limit));
            (first.0.min(last.0), first.1.max(last.1))
        }
    };
    let (row_parts, column_parts) = corners(area);
    let (rows, columns) = (along(row_parts, rows, MAX_ROWS), along(column_parts, columns, MAX_COLUMNS));
    RangeRef { start: CellRef::new(rows.0, columns.0), end: CellRef::new(rows.1, columns.1) }
}

/// The places along one axis, within `first` to `last`, whose formula reads something of a span.
fn reading(
    parts: Option<(CellPart, CellPart)>,
    (first, last): (u32, u32),
    origin: u32,
    changed: (u32, u32),
    limit: u32,
) -> Option<(u32, u32)> {
    let Some((a, b)) = parts else { return Some((first, last)) };
    let (low, high) = (i64::from(changed.0), i64::from(changed.1));
    let by = |index: u32| i64::from(index) - i64::from(origin);
    let goes_around = |part: CellPart| {
        let (begin, end) = (i64::from(part.index) + by(first), i64::from(part.index) + by(last));
        !part.is_absolute && (begin < 0 || end >= i64::from(limit))
    };
    if goes_around(a) || goes_around(b) {
        return Some((first, last));
    }
    let (from, to) = (i64::from(a.index.min(b.index)), i64::from(a.index.max(b.index)));
    let offsets = match (a.is_absolute, b.is_absolute) {
        (true, true) => {
            return (from <= high && to >= low).then_some((first, last));
        }
        (false, false) => (low - to, high - from),
        _ => {
            let (fixed, moved) = if a.is_absolute { (a.index, b.index) } else { (b.index, a.index) };
            let (fixed, moved) = (i64::from(fixed), i64::from(moved));
            if (low..=high).contains(&fixed) {
                return Some((first, last));
            }
            if fixed < low {
                (low - moved, i64::MAX / 2)
            } else {
                (i64::MIN / 2, high - moved)
            }
        }
    };
    let first = i64::from(first).max(offsets.0.saturating_add(i64::from(origin)));
    let last = i64::from(last).min(offsets.1.saturating_add(i64::from(origin)));
    (first <= last).then_some((first as u32, last as u32))
}

/// Finds what a formula reads.
struct Collector<'a> {
    workbook: &'a Workbook,
    sheet: SheetId,
    origin: CellRef,
    dependencies: Vec<Dependency>,
    traits: Traits,
    /// The names that are being looked into.
    names: Vec<*const Expression>,
}

impl Collector<'_> {
    fn add(&mut self, sheet: SheetId, area: Area) {
        let dependency = Dependency { sheet, area };
        if !self.dependencies.contains(&dependency) {
            self.dependencies.push(dependency);
        }
    }

    /// Collects from an expression; that of a name is relative to A1.
    fn expression(&mut self, expression: &Expression, is_name: bool) {
        expression.visit(&mut |part| self.part(part, is_name));
    }

    fn part(&mut self, part: &Expression, is_name: bool) {
        match part {
            Expression::Reference(reference) => {
                let move_part = |part: CellPart, by: u32, limit: u32| {
                    if part.is_absolute {
                        part
                    } else {
                        CellPart { index: (part.index + by) % limit, ..part }
                    }
                };
                let row = |part| move_part(part, self.origin.row, MAX_ROWS);
                let column = |part| move_part(part, self.origin.column, MAX_COLUMNS);
                let area = match reference.area {
                    area if !is_name => area,
                    Area::Cell { row: r, column: c } => Area::Cell { row: row(r), column: column(c) },
                    Area::Range { first, last } => {
                        Area::Range { first: (row(first.0), column(first.1)), last: (row(last.0), column(last.1)) }
                    }
                    Area::Rows(first, last) => Area::Rows(row(first), row(last)),
                    Area::Columns(first, last) => Area::Columns(column(first), column(last)),
                };
                match &reference.sheet {
                    None => self.add(self.sheet, area),
                    Some(prefix) => {
                        self.traits.uses_names = true;
                        sheets_of(self.workbook, prefix).into_iter().for_each(|sheet| self.add(sheet, area));
                    }
                }
            }
            Expression::Table(reference) => {
                self.traits.uses_names = true;
                // The row of the cell moves with the formula.
                let is_this_row = reference.rows == TableRows::ThisRow;
                let reference = if is_this_row {
                    &crate::formula::TableReference { rows: TableRows::Data, ..reference.clone() }
                } else {
                    reference
                };
                let Ok(area) = table_area(self.workbook, reference, self.sheet, self.origin) else { return };
                let mut cells = Area::absolute(area.range);
                if is_this_row {
                    let row = CellPart { index: self.origin.row, is_absolute: false };
                    let column = |index| CellPart { index, is_absolute: true };
                    let (first, last) = (area.range.start.column, area.range.end.column);
                    cells = Area::Range { first: (row, column(first)), last: (row, column(last)) };
                }
                self.add(area.sheet, cells);
            }
            Expression::Name { sheet, name } => {
                self.traits.uses_names = true;
                let scope = sheet.as_ref().map_or(Some(self.sheet), |prefix| {
                    Some(self.workbook.sheet_named(&prefix.first).map_or(self.sheet, |sheet| sheet.id))
                });
                self.name(name, scope);
            }
            Expression::Call { name, .. } => {
                let upper;
                let known: &str = if name.bytes().any(|byte| byte.is_ascii_lowercase()) {
                    upper = name.to_uppercase();
                    &upper
                } else {
                    name
                };
                self.traits.is_volatile |= functions::is_volatile(known);
                self.traits.is_dynamic |= matches!(known, "OFFSET" | "INDIRECT");
                self.traits.reads_visibility |= functions::reads_visibility(known);
                if !functions::is_known_function(known) {
                    self.traits.uses_names = true;
                    self.traits.calls_others = true;
                    self.name(name, Some(self.sheet));
                }
            }
            Expression::Spill(_) | Expression::Binary(BinaryOperator::Range, ..) => self.traits.is_dynamic = true,
            _ => {}
        }
    }

    fn name(&mut self, name: &str, scope: Option<SheetId>) {
        let workbook = self.workbook;
        if let Some(defined) = workbook.name_at(name, scope) {
            let pointer = Arc::as_ptr(&defined.expression);
            if !self.names.contains(&pointer) {
                self.names.push(pointer);
                self.expression(&defined.expression, true);
                self.names.pop();
            }
        } else if let Some((sheet, table)) = workbook.table_named(name) {
            if let Some(range) = table.data_range() {
                self.add(sheet.id, Area::absolute(range));
            }
        }
    }
}

fn collect(workbook: &Workbook, sheet: SheetId, formula: &Formula) -> (Arc<[Dependency]>, Traits) {
    let mut collector = Collector {
        workbook,
        sheet,
        origin: formula.origin,
        dependencies: Vec::new(),
        traits: Traits::default(),
        names: Vec::new(),
    };
    collector.expression(&formula.expression, false);
    if let FormulaKind::DataTable { range, .. } = formula.kind {
        // The inputs are beside the table, and the formula at the corner.
        let start = CellRef::new(range.start.row.saturating_sub(1), range.start.column.saturating_sub(1));
        collector.add(sheet, Area::absolute(RangeRef { start, end: CellRef::new(start.row, range.end.column) }));
        collector.add(sheet, Area::absolute(RangeRef { start, end: CellRef::new(range.end.row, start.column) }));
    }
    (collector.dependencies.into(), collector.traits)
}

impl Graph {
    pub fn group(&self, id: u32) -> Option<&Group> {
        self.groups.get(id as usize)?.as_ref()
    }

    pub fn group_of(&self, sheet: SheetId, formula: &Arc<Formula>) -> Option<u32> {
        self.by_formula.get(&(sheet, Arc::as_ptr(formula) as usize)).copied()
    }

    pub fn groups(&self) -> impl Iterator<Item = (u32, &Group)> {
        self.groups.iter().enumerate().filter_map(|(id, group)| Some((id as u32, group.as_ref()?)))
    }

    /// Notes that a cell has a formula. [`Graph::refresh`] has to follow.
    pub fn add(&mut self, workbook: &Workbook, sheet: SheetId, cell: CellRef, formula: &Arc<Formula>) {
        let key = (sheet, Arc::as_ptr(formula) as usize);
        let id = *self.by_formula.entry(key).or_insert_with(|| {
            let (dependencies, traits) = collect(workbook, sheet, formula);
            self.generation += 1;
            let group = Group {
                sheet,
                formula: formula.clone(),
                region: RangeRef::cell(cell),
                dependencies,
                traits,
                count: 0,
                generation: self.generation,
                is_stale: true,
            };
            let id = match self.free.pop() {
                Some(id) => {
                    self.groups[id as usize] = Some(group);
                    id
                }
                None => {
                    self.groups.push(Some(group));
                    self.groups.len() as u32 - 1
                }
            };
            self.stale.push(id);
            id
        });
        let Some(group) = &mut self.groups[id as usize] else { return };
        group.count += 1;
        if !group.region.contains(cell) {
            group.region = group.region.union(&RangeRef::cell(cell));
            if !group.is_stale {
                group.is_stale = true;
                self.stale.push(id);
            }
        }
    }

    /// Notes that a cell does not have a formula any more.
    pub fn remove(&mut self, sheet: SheetId, formula: &Arc<Formula>) {
        let key = (sheet, Arc::as_ptr(formula) as usize);
        let Some(&id) = self.by_formula.get(&key) else { return };
        let Some(group) = &mut self.groups[id as usize] else { return };
        group.count -= 1;
        if group.count == 0 {
            self.drop_group(id, key);
        }
    }

    fn drop_group(&mut self, id: u32, key: (SheetId, usize)) {
        if let Some(group) = self.groups[id as usize].take() {
            self.garbage += group.dependencies.len();
        }
        self.by_formula.remove(&key);
        self.free.push(id);
    }

    pub fn remove_sheet(&mut self, sheet: SheetId) {
        let keys: Vec<_> = self.by_formula.iter().filter(|(key, _)| key.0 == sheet).map(|(key, id)| (*key, *id)).collect();
        for (key, id) in keys {
            self.drop_group(id, key);
        }
        self.indexes.remove(&sheet);
    }

    /// Looks again at what the names, tables and worksheets in formulas mean, and returns the
    /// groups that use some.
    pub fn resolve_names(&mut self, workbook: &Workbook) -> Vec<u32> {
        let mut changed = Vec::new();
        for (id, group) in self.groups.iter_mut().enumerate() {
            let Some(group) = group.as_mut().filter(|group| group.traits.uses_names) else { continue };
            changed.push(id as u32);
            let (dependencies, traits) = collect(workbook, group.sheet, &group.formula);
            group.traits = traits;
            if group.dependencies != dependencies {
                self.garbage += group.dependencies.len();
                self.generation += 1;
                group.generation = self.generation;
                group.dependencies = dependencies;
                if !group.is_stale {
                    group.is_stale = true;
                    self.stale.push(id as u32);
                }
            }
        }
        changed
    }

    /// Brings the index up to date after changes.
    pub fn refresh(&mut self) {
        if self.garbage * 2 > self.entries + 64 {
            self.indexes.clear();
            (self.entries, self.garbage) = (0, 0);
            self.stale = (0..self.groups.len() as u32).collect();
        }
        for id in std::mem::take(&mut self.stale) {
            let Some(group) = &mut self.groups[id as usize] else { continue };
            group.is_stale = false;
            // The entries of the smaller region are of no use any more.
            self.generation += 1;
            group.generation = self.generation;
            for (index, dependency) in group.dependencies.iter().enumerate() {
                let range = covering(&dependency.area, group.region, group.formula.origin);
                let entry = Entry { group: id, generation: group.generation, dependency: index as u32 };
                self.indexes.entry(dependency.sheet).or_default().insert(range, entry);
                self.entries += 1;
            }
        }
    }

    /// Calls `visit` with the groups that read a range, and the cells of the group that may do so.
    pub fn for_each_reader(&self, changed: AreaRef, visit: &mut impl FnMut(u32, &Group, RangeRef)) {
        let Some(index) = self.indexes.get(&changed.sheet) else { return };
        index.find(changed.range, &mut |entry| {
            let Some(group) = self.group(entry.group).filter(|group| group.generation == entry.generation) else { return };
            let dependency = &group.dependencies[entry.dependency as usize];
            let (row_parts, column_parts) = corners(&dependency.area);
            let (region, origin, range) = (group.region, group.formula.origin, changed.range);
            let rows =
                reading(row_parts, (region.start.row, region.end.row), origin.row, (range.start.row, range.end.row), MAX_ROWS);
            let columns = reading(
                column_parts,
                (region.start.column, region.end.column),
                origin.column,
                (range.start.column, range.end.column),
                MAX_COLUMNS,
            );
            let (Some(mut rows), Some(columns)) = (rows, columns) else { return };
            // Each cell of a running total reads the one before it: all after the first change.
            if let (true, Some((a, b)), Some((left, right))) = (dependency.sheet == group.sheet, row_parts, column_parts) {
                let step = i64::from(a.index) - i64::from(origin.row);
                let is_chain = a == b && left == right && !a.is_absolute && !left.is_absolute && left.index == origin.column;
                if is_chain && step == -1 {
                    rows.1 = region.end.row;
                } else if is_chain && step == 1 {
                    rows.0 = region.start.row;
                }
            }
            let cells = RangeRef { start: CellRef::new(rows.0, columns.0), end: CellRef::new(rows.1, columns.1) };
            visit(entry.group, group, cells);
        });
    }
}

/// Cells of a workbook, as bits.
#[derive(Clone, Default)]
pub(super) struct CellSet {
    sheets: FxHashMap<SheetId, Vec<ColumnSet>>,
    count: usize,
}

#[derive(Clone, Default)]
struct ColumnSet {
    count: u32,
    blocks: Vec<BlockSet>,
}

#[derive(Clone, Copy, Default)]
struct BlockSet {
    count: u32,
    words: [u64; 4],
}

impl CellSet {
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn insert(&mut self, sheet: SheetId, cell: CellRef) -> bool {
        let columns = self.sheets.entry(sheet).or_default();
        let column = cell.column as usize;
        if columns.len() <= column {
            columns.resize_with(column + 1, ColumnSet::default);
        }
        let column = &mut columns[column];
        let (block, word, bit) = place(cell.row);
        if column.blocks.len() <= block {
            column.blocks.resize(block + 1, BlockSet::default());
        }
        let block = &mut column.blocks[block];
        if block.words[word] & bit != 0 {
            return false;
        }
        block.words[word] |= bit;
        block.count += 1;
        column.count += 1;
        self.count += 1;
        true
    }

    pub fn remove(&mut self, sheet: SheetId, cell: CellRef) -> bool {
        let (index, word, bit) = place(cell.row);
        let Some(column) = self.sheets.get_mut(&sheet).and_then(|columns| columns.get_mut(cell.column as usize)) else {
            return false;
        };
        let Some(block) = column.blocks.get_mut(index).filter(|block| block.words[word] & bit != 0) else { return false };
        block.words[word] &= !bit;
        block.count -= 1;
        column.count -= 1;
        self.count -= 1;
        true
    }

    pub fn contains(&self, sheet: SheetId, cell: CellRef) -> bool {
        let (index, word, bit) = place(cell.row);
        let column = self.sheets.get(&sheet).and_then(|columns| columns.get(cell.column as usize));
        column.and_then(|column| column.blocks.get(index)).is_some_and(|block| block.words[word] & bit != 0)
    }

    pub fn remove_sheet(&mut self, sheet: SheetId) {
        if let Some(columns) = self.sheets.remove(&sheet) {
            self.count -= columns.iter().map(|column| column.count as usize).sum::<usize>();
        }
    }

    /// Any of the worksheets with cells.
    pub fn sheets(&self) -> Vec<SheetId> {
        let mut sheets: Vec<_> = self
            .sheets
            .iter()
            .filter(|(_, columns)| columns.iter().any(|column| column.count > 0))
            .map(|(&sheet, _)| sheet)
            .collect();
        sheets.sort_unstable();
        sheets
    }

    /// All cells, column by column.
    pub fn cells(&self) -> Vec<(SheetId, CellRef)> {
        let mut cells = Vec::with_capacity(self.count);
        for (&sheet, columns) in &self.sheets {
            for (column, set) in columns.iter().enumerate() {
                let mut next = set.first_row(0, MAX_ROWS - 1);
                while let Some(row) = next {
                    cells.push((sheet, CellRef::new(row, column as u32)));
                    next = set.first_row(row + 1, MAX_ROWS - 1);
                }
            }
        }
        cells
    }

    /// The first cell of a range, column by column, from `begin` on.
    pub fn first_in(&self, sheet: SheetId, range: RangeRef, begin: Option<CellRef>) -> Option<CellRef> {
        let columns = self.sheets.get(&sheet)?;
        let first_column = begin.map_or(range.start.column, |begin| begin.column);
        for column in first_column..=range.end.column.min((columns.len() as u32).checked_sub(1)?) {
            let cells = &columns[column as usize];
            if cells.count == 0 {
                continue;
            }
            let first = match begin {
                Some(begin) if begin.column == column => begin.row,
                _ => range.start.row,
            };
            if let Some(row) = cells.first_row(first, range.end.row) {
                return Some(CellRef::new(row, column));
            }
        }
        None
    }
}

const fn place(row: u32) -> (usize, usize, u64) {
    (row as usize >> 8, row as usize >> 6 & 3, 1 << (row & 63))
}

impl ColumnSet {
    fn first_row(&self, first: u32, last: u32) -> Option<u32> {
        let (begin, _, _) = place(first);
        for (index, block) in self.blocks.iter().enumerate().take((last as usize >> 8) + 1).skip(begin) {
            if block.count == 0 {
                continue;
            }
            for (at, &word) in block.words.iter().enumerate() {
                let start = (index as u32) << 8 | (at as u32) << 6;
                if start + 63 < first || word == 0 {
                    continue;
                }
                let word = if start < first { word & (u64::MAX << (first - start)) } else { word };
                if word != 0 {
                    let row = start + word.trailing_zeros();
                    return (row <= last).then_some(row);
                }
            }
        }
        None
    }
}

/// The sheets of a workbook, for a quick look whether one was added, removed or renamed.
pub(super) fn sheet_names(workbook: &Workbook) -> Vec<(SheetId, Arc<str>)> {
    workbook.sheets().map(|sheet| (sheet.id, sheet.name.clone())).collect()
}

/// The worksheets of `before` that `after` does not have.
pub(super) fn removed_sheets(before: &Workbook, after: &Workbook) -> Vec<SheetId> {
    let known: FxHashSet<SheetId> = after.sheets().map(|sheet| sheet.id).collect();
    before.sheets().map(|sheet| sheet.id).filter(|id| !known.contains(id)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(text: &str) -> Area {
        match crate::formula::parse_formula(text) {
            Ok(Expression::Reference(reference)) => reference.area,
            other => panic!("{text} is {other:?}"),
        }
    }

    fn range(text: &str) -> RangeRef {
        text.parse().unwrap()
    }

    fn readers(text: &str, region: &str, changed: &str) -> Option<String> {
        let (rows, columns) = corners(&area(text));
        let (region, changed) = (range(region), range(changed));
        let origin = region.start;
        let rows = reading(rows, (region.start.row, region.end.row), origin.row, (changed.start.row, changed.end.row), MAX_ROWS)?;
        let columns = reading(
            columns,
            (region.start.column, region.end.column),
            origin.column,
            (changed.start.column, changed.end.column),
            MAX_COLUMNS,
        )?;
        Some(RangeRef { start: CellRef::new(rows.0, columns.0), end: CellRef::new(rows.1, columns.1) }.to_string())
    }

    #[test]
    fn the_cells_that_read_a_change_are_found_without_looking_at_each() {
        // The formula was written for C2.
        assert_eq!(readers("A2", "C2:C100", "A50").as_deref(), Some("C50"));
        assert_eq!(readers("A2", "C2:C100", "A50:A60").as_deref(), Some("C50:C60"));
        assert_eq!(readers("$A$2", "C2:C100", "A2").as_deref(), Some("C2:C100"));
        assert_eq!(readers("A$2:A2", "C2:C100", "A50").as_deref(), Some("C50:C100"));
        assert_eq!(readers("A2:A$100", "C2:C100", "A50").as_deref(), Some("C2:C50"));
        assert_eq!(readers("A2:B4", "C2:C100", "B50").as_deref(), Some("C48:C50"));
        assert_eq!(readers("A2", "C2:C100", "B50"), None);
        assert_eq!(readers("A:A", "C2:C100", "A999").as_deref(), Some("C2:C100"));
    }

    #[test]
    fn the_area_of_a_region_has_all_that_its_cells_read() {
        let covering = |text: &str, region: &str| {
            let region = range(region);
            covering(&area(text), region, region.start).to_string()
        };
        assert_eq!(covering("A2", "C2:C100"), "A2:A100");
        assert_eq!(covering("A$2:A2", "C2:D100"), "A2:B100");
        assert_eq!(covering("$A$1", "C2:D100"), "A1");
        assert_eq!(covering("2:2", "C2:C4"), "2:4");
    }

    #[test]
    fn a_cell_set_finds_its_next_cell() {
        let sheet = SheetId(1);
        let mut set = CellSet::default();
        for text in ["A5", "A300", "C1"] {
            assert!(set.insert(sheet, text.parse().unwrap()));
        }
        assert!(!set.insert(sheet, "A5".parse().unwrap()));
        let first = |range: &str, begin: Option<&str>| {
            let begin = begin.map(|begin| begin.parse().unwrap());
            set.first_in(sheet, range.parse().unwrap(), begin).map(|cell| cell.to_string())
        };
        assert_eq!(first("A1:D9", None).as_deref(), Some("A5"));
        assert_eq!(first("A1:D9", Some("A6")).as_deref(), Some("C1"));
        assert_eq!(first("A6:A999", None).as_deref(), Some("A300"));
        assert_eq!(first("A6:A299", None), None);
        assert_eq!(first("B1:B9", None), None);
        set.remove_sheet(sheet);
        assert!(set.is_empty());
    }
}
