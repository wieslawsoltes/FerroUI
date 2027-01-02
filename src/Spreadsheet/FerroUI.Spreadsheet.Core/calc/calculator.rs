//! Keeps the values of formulas up to date with what they read.

use super::evaluate::{CalculationEnvironment, CalculationProgress, Complete, Evaluator, Shared};
use super::graph::{covering, removed_sheets, sheet_names, CellSet, Graph, Group};
use super::value::{AreaRef, Array, Value};
use crate::address::{CellRef, RangeRef};
use crate::formula::{Expression, Formula, FormulaKind, Reference};
use crate::value::{CellValue, ErrorKind};
use crate::workbook::{CalculationMode, Workbook};
use crate::worksheet::SheetId;
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::BTreeSet;
use std::sync::Arc;

/// What a calculation did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recalculation {
    /// How many formulas were evaluated.
    pub evaluated: usize,
    /// Cells whose formula needs its own result. They are 0, or repeated where the workbook asks
    /// for iteration.
    pub cycles: Vec<(SheetId, CellRef)>,
}

/// Calculates the formulas of a workbook that changes affect.
///
/// It compares the workbook with the one it saw last. Both share what is the same, so the
/// comparison only looks at the blocks of cells that were written to, and no editing code has to
/// report what it does.
#[derive(Default)]
pub struct Calculator {
    known: Option<Workbook>,
    graph: Graph,
    /// Formulas that are not up to date.
    dirty: CellSet,
    /// Formulas whose array has no room.
    blocked: BTreeSet<(SheetId, CellRef)>,
}

impl std::fmt::Debug for Calculator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Calculator").field("is_outdated", &self.is_outdated()).finish_non_exhaustive()
    }
}

impl Calculator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether formulas wait for [`Calculator::calculate`], as they do with manual calculation.
    pub fn is_outdated(&self) -> bool {
        !self.dirty.is_empty()
    }

    /// Takes the values of a workbook as they are: after it was opened, and after an undo.
    pub fn synchronize(&mut self, workbook: &mut Workbook) {
        self.compare(workbook, false);
        self.known = Some(workbook.clone());
    }

    /// Calculates what the changes since the last call affect, as far as the settings of the
    /// workbook ask for it.
    pub fn recalculate(&mut self, workbook: &mut Workbook, environment: &CalculationEnvironment) -> Recalculation {
        let typed = self.compare(workbook, true);
        let mode = workbook.calculation.mode;
        let pending = if mode == CalculationMode::Manual {
            // A new formula has its value at once.
            for (sheet, cell) in typed.cells() {
                self.dirty.remove(sheet, cell);
            }
            typed
        } else {
            self.mark_volatile(workbook, environment);
            std::mem::take(&mut self.dirty)
        };
        self.run(workbook, environment, pending, mode == CalculationMode::AutomaticExceptTables)
    }

    /// Calculates all formulas that are not up to date, whatever the settings are.
    pub fn calculate(&mut self, workbook: &mut Workbook, environment: &CalculationEnvironment) -> Recalculation {
        self.compare(workbook, true);
        self.mark_volatile(workbook, environment);
        let pending = std::mem::take(&mut self.dirty);
        self.run(workbook, environment, pending, false)
    }

    /// Calculates every formula.
    pub fn calculate_all(&mut self, workbook: &mut Workbook, environment: &CalculationEnvironment) -> Recalculation {
        self.compare(workbook, false);
        let mut pending = CellSet::default();
        for sheet in workbook.sheets() {
            sheet.cells.for_each_formula(RangeRef::ALL, |cell, _| {
                pending.insert(sheet.id, cell);
            });
        }
        self.dirty = CellSet::default();
        self.run(workbook, environment, pending, false)
    }

    /// The value a cell would have with other values in some cells. The workbook stays as it is.
    pub fn evaluate_with(
        &self,
        workbook: &Workbook,
        environment: &CalculationEnvironment,
        inputs: &[(SheetId, CellRef, CellValue)],
        target: (SheetId, CellRef),
    ) -> CellValue {
        let places: Vec<_> = inputs.iter().map(|(sheet, cell, _)| (*sheet, *cell)).collect();
        let affected = affected_by(&self.graph, workbook, &places);
        let values: Vec<_> = inputs.iter().map(|(_, _, value)| value.clone()).collect();
        what_if(&self.graph, workbook, environment, &places, &values, &affected, &[target]).remove(0)
    }

    /// The value of a cell for which a formula results in `goal`.
    pub fn seek_goal(
        &self,
        workbook: &Workbook,
        environment: &CalculationEnvironment,
        target: (SheetId, CellRef),
        goal: f64,
        variable: (SheetId, CellRef),
    ) -> Option<f64> {
        let distance = |x: f64| {
            let inputs = [(variable.0, variable.1, CellValue::Number(x))];
            match self.evaluate_with(workbook, environment, &inputs, target) {
                CellValue::Number(number) => number - goal,
                _ => f64::NAN,
            }
        };
        let start = match workbook.cells(variable.0)?.value(variable.1) {
            CellValue::Number(number) => number,
            CellValue::Empty => 0.0,
            _ => return None,
        };
        let is_near = |distance: f64| distance.abs() <= goal.abs().max(1.0) * 1e-9;
        let (mut a, mut at_a) = (start, distance(start));
        let mut b = if start == 0.0 { 0.01 } else { start * 1.01 };
        let mut at_b = distance(b);
        let mut bounds = (at_a.signum() != at_b.signum()).then_some(((a, at_a), (b, at_b)));
        for _ in 0..200 {
            if is_near(at_a) {
                return Some(a);
            }
            let secant = b - at_b * (b - a) / (at_b - at_a);
            let next = match bounds {
                // Within bounds the search cannot run away.
                Some(((low, _), (high, _))) if !secant.is_finite() || secant <= low.min(high) || secant >= low.max(high) => {
                    f64::midpoint(low, high)
                }
                _ => secant,
            };
            if !next.is_finite() {
                return None;
            }
            (a, at_a) = (b, at_b);
            (b, at_b) = (next, distance(next));
            if is_near(at_b) {
                return Some(b);
            }
            bounds = match bounds {
                Some((low, high)) if low.1.signum() == at_b.signum() => Some(((b, at_b), high)),
                Some((low, _)) => Some((low, (b, at_b))),
                None if at_a.signum() != at_b.signum() => Some(((a, at_a), (b, at_b))),
                None => None,
            };
        }
        None
    }

    /// The areas that the formula of a cell names.
    pub fn precedents(&self, sheet: SheetId, cell: CellRef) -> Vec<AreaRef> {
        let known = self.known.as_ref().and_then(|workbook| workbook.cells(sheet)?.formula(cell));
        let group = known.and_then(|formula| self.graph.group(self.graph.group_of(sheet, formula)?));
        group.map_or_else(Vec::new, |group| {
            let area = |dependency: &super::graph::Dependency| AreaRef {
                sheet: dependency.sheet,
                range: covering(&dependency.area, RangeRef::cell(cell), group.formula.origin),
            };
            group.dependencies.iter().map(area).collect()
        })
    }

    /// The cells whose formulas name a cell, at most `limit`.
    pub fn dependents(&self, sheet: SheetId, cell: CellRef, limit: usize) -> Vec<(SheetId, CellRef)> {
        let mut found = Vec::new();
        let Some(workbook) = &self.known else { return found };
        let changed = AreaRef { sheet, range: RangeRef::cell(cell) };
        self.graph.for_each_reader(changed, &mut |_, group, cells| {
            let Some(store) = workbook.cells(group.sheet) else { return };
            store.for_each_formula(cells, |reader, formula| {
                if found.len() >= limit || !Arc::ptr_eq(formula, &group.formula) {
                    return;
                }
                let names_it = group.dependencies.iter().any(|dependency| {
                    dependency.sheet == sheet && covering(&dependency.area, RangeRef::cell(reader), formula.origin).contains(cell)
                });
                if names_it && !found.contains(&(group.sheet, reader)) {
                    found.push((group.sheet, reader));
                }
            });
        });
        found
    }

    /// Notes that the custom functions are other ones than before, so that the formulas with such a
    /// function are not up to date.
    pub fn mark_custom(&mut self, workbook: &Workbook) {
        let mut cells = Vec::new();
        for (_, group) in self.graph.groups().filter(|(_, group)| group.traits.calls_others) {
            cells_of(workbook, group.sheet, &group.formula, group.region, &mut cells);
        }
        mark(&self.graph, workbook, &mut self.dirty, &[], &cells);
    }

    fn mark_volatile(&mut self, workbook: &Workbook, environment: &CalculationEnvironment) {
        let mut cells = Vec::new();
        let calls_volatile = |expression: &Expression| {
            let mut is_volatile = false;
            expression.visit(&mut |part| {
                if let (Expression::Call { name, .. }, Some(functions)) = (part, environment.functions.get()) {
                    is_volatile = is_volatile || functions.is_volatile(name);
                }
            });
            is_volatile
        };
        let is_volatile =
            |group: &Group| group.traits.is_volatile || group.traits.calls_others && calls_volatile(&group.formula.expression);
        for (_, group) in self.graph.groups().filter(|(_, group)| is_volatile(group)) {
            cells_of(workbook, group.sheet, &group.formula, group.region, &mut cells);
        }
        cells.extend(self.blocked.iter().copied());
        mark(&self.graph, workbook, &mut self.dirty, &[], &cells);
    }

    /// Finds what changed since the last time and, if asked for, notes the formulas that it
    /// affects. Returns the cells with a new formula.
    fn compare(&mut self, workbook: &mut Workbook, marks: bool) -> CellSet {
        let before = self.known.take().unwrap_or_else(Workbook::empty);
        for sheet in removed_sheets(&before, workbook) {
            self.graph.remove_sheet(sheet);
            self.dirty.remove_sheet(sheet);
        }
        self.blocked.retain(|(sheet, _)| workbook.sheet(*sheet).is_some());
        let sheets: Vec<SheetId> = workbook.sheets().map(|sheet| sheet.id).collect();
        let has_new_tables = sheets.iter().any(|&id| match (before.sheet(id), workbook.sheet(id)) {
            (Some(a), Some(b)) => !Arc::ptr_eq(&a.tables, &b.tables),
            (_, sheet) => sheet.is_some_and(|sheet| !sheet.tables.is_empty()),
        });
        let has_new_names =
            has_new_tables || !Arc::ptr_eq(&before.names, &workbook.names) || sheet_names(&before) != sheet_names(workbook);
        let mut dirty_cells = Vec::new();
        if has_new_names {
            for id in self.graph.resolve_names(workbook) {
                if let Some(group) = self.graph.group(id) {
                    cells_of(workbook, group.sheet, &group.formula, group.region, &mut dirty_cells);
                }
            }
        }
        let mut changed: Vec<AreaRef> = Vec::new();
        let mut typed = CellSet::default();
        for id in sheets {
            if workbook.is_same_sheet(&before, id) {
                continue;
            }
            let Some(sheet) = workbook.sheet(id) else { continue };
            let empty = crate::store::CellStore::new();
            let old = before.sheet(id);
            let mut plain = Vec::new();
            let graph = &mut self.graph;
            sheet.cells.for_each_change(old.map_or(&empty, |old| &old.cells), |cell, was, is, has_new_value| {
                let has_new_formula = match (was, is) {
                    (Some(was), Some(is)) => !Arc::ptr_eq(was, is),
                    (None, None) => false,
                    _ => true,
                };
                if has_new_formula {
                    if let Some(was) = was {
                        graph.remove(id, was);
                    }
                    if let Some(is) = is {
                        graph.add(workbook, id, cell, is);
                        typed.insert(id, cell);
                        dirty_cells.push((id, cell));
                    }
                }
                if is.is_none() && (has_new_formula || has_new_value) {
                    plain.push(cell);
                    push_cell(&mut changed, id, cell);
                }
            });
            if !marks {
                continue;
            }
            if old.is_some_and(|old| !Arc::ptr_eq(&old.rows, &sheet.rows)) {
                for (_, group) in self.graph.groups().filter(|(_, group)| group.traits.reads_visibility) {
                    cells_of(workbook, group.sheet, &group.formula, group.region, &mut dirty_cells);
                }
            }
            if !sheet.spills.is_empty() {
                changed.extend(clear_broken_spills(workbook, id, &plain, &typed, &mut dirty_cells));
            }
        }
        if marks && !Arc::ptr_eq(&before.external, &workbook.external) {
            let reads_others = |expression: &Expression| {
                let mut is_found = false;
                expression.visit(&mut |part| {
                    if let Expression::Reference(Reference { sheet: Some(prefix), .. })
                    | Expression::Name { sheet: Some(prefix), .. } = part
                    {
                        is_found |= prefix.workbook.is_some();
                    }
                });
                is_found
            };
            for (_, group) in self.graph.groups().filter(|(_, group)| reads_others(&group.formula.expression)) {
                cells_of(workbook, group.sheet, &group.formula, group.region, &mut dirty_cells);
            }
        }
        self.graph.refresh();
        if marks {
            mark(&self.graph, workbook, &mut self.dirty, &changed, &dirty_cells);
        }
        typed
    }

    fn run(
        &mut self,
        workbook: &mut Workbook,
        environment: &CalculationEnvironment,
        pending: CellSet,
        skips_tables: bool,
    ) -> Recalculation {
        let mut scheduler = Scheduler::new(workbook, environment, &self.graph, pending);
        scheduler.skips_tables = skips_tables;
        scheduler.run();
        scheduler.iterate();
        let Scheduler { evaluated, blocked, freed, cycles, skipped, .. } = scheduler;
        self.blocked.retain(|cell| !freed.contains(cell));
        self.blocked.extend(blocked);
        for (sheet, cell) in skipped {
            self.dirty.insert(sheet, cell);
        }
        self.known = Some(workbook.clone());
        Recalculation { evaluated, cycles: cycles.into_iter().collect() }
    }
}

/// The cells of a region that have a formula.
fn cells_of(workbook: &Workbook, sheet: SheetId, formula: &Arc<Formula>, region: RangeRef, out: &mut Vec<(SheetId, CellRef)>) {
    if let Some(cells) = workbook.cells(sheet) {
        cells.for_each_formula(region, |cell, found| {
            if Arc::ptr_eq(found, formula) {
                out.push((sheet, cell));
            }
        });
    }
}

/// Adds a cell to the last area, if it is the one below it.
fn push_cell(areas: &mut Vec<AreaRef>, sheet: SheetId, cell: CellRef) {
    if let Some(AreaRef { sheet: last, range }) = areas.last_mut() {
        if *last == sheet && range.end.column == cell.column && range.start.column == cell.column && range.end.row + 1 == cell.row
        {
            range.end.row = cell.row;
            return;
        }
    }
    areas.push(AreaRef { sheet, range: RangeRef::cell(cell) });
}

/// Empties the arrays that lost their formula or had a cell written over, and returns the cells
/// that are empty now.
fn clear_broken_spills(
    workbook: &mut Workbook,
    id: SheetId,
    written: &[CellRef],
    typed: &CellSet,
    dirty: &mut Vec<(SheetId, CellRef)>,
) -> Vec<AreaRef> {
    let mut changed = Vec::new();
    let Some(sheet) = workbook.sheet(id) else { return changed };
    let written: FxHashSet<CellRef> = written.iter().copied().collect();
    let mut broken = Vec::new();
    for (&anchor, &range) in sheet.spills.iter() {
        let has_formula = sheet.cells.formula(anchor).is_some();
        let is_written = if range.cell_count() < written.len() as u64 {
            range.cells().any(|cell| cell != anchor && written.contains(&cell))
        } else {
            written.iter().any(|&cell| cell != anchor && range.contains(cell))
        };
        let has_other_formula = {
            let mut begin = None;
            std::iter::from_fn(|| {
                let found = typed.first_in(id, range, begin)?;
                begin = found.row.checked_add(1).map(|row| CellRef::new(row, found.column));
                Some(found)
            })
            .any(|cell| cell != anchor)
        };
        if !has_formula || is_written || has_other_formula {
            broken.push((anchor, range, has_formula));
        }
    }
    if broken.is_empty() {
        return changed;
    }
    let Some(sheet) = workbook.sheet_mut(id) else { return changed };
    for (anchor, range, has_formula) in broken {
        Arc::make_mut(&mut sheet.spills).remove(&anchor);
        for cell in range.cells() {
            if cell != anchor && !written.contains(&cell) && sheet.cells.formula(cell).is_none() {
                sheet.cells.set_value(cell, &CellValue::Empty);
            }
        }
        changed.push(AreaRef { sheet: id, range });
        if has_formula {
            dirty.push((id, anchor));
        }
    }
    changed
}

/// Notes the formulas that depend on changed cells, and on formulas that are not up to date.
fn mark(graph: &Graph, workbook: &Workbook, dirty: &mut CellSet, changed: &[AreaRef], cells: &[(SheetId, CellRef)]) {
    let mut queue = changed.to_vec();
    let mut add = |sheet: SheetId, cell: CellRef, queue: &mut Vec<AreaRef>| {
        if dirty.insert(sheet, cell) {
            push_cell(queue, sheet, cell);
            // Cells that an array fills change with its formula.
            let spills = workbook.sheet(sheet).map(|sheet| &sheet.spills).filter(|spills| !spills.is_empty());
            if let Some(&range) = spills.and_then(|spills| spills.get(&cell)) {
                queue.push(AreaRef { sheet, range });
            }
        }
    };
    for &(sheet, cell) in cells {
        add(sheet, cell, &mut queue);
    }
    while let Some(area) = queue.pop() {
        graph.for_each_reader(area, &mut |_, group, cells| {
            let Some(store) = workbook.cells(group.sheet) else { return };
            store.for_each_formula(cells, |cell, formula| {
                if Arc::ptr_eq(formula, &group.formula) {
                    add(group.sheet, cell, &mut queue);
                }
            });
        });
    }
}

/// The formulas that depend on some cells, without these cells themselves.
fn affected_by(graph: &Graph, workbook: &Workbook, inputs: &[(SheetId, CellRef)]) -> CellSet {
    let mut affected = CellSet::default();
    let changed: Vec<AreaRef> = inputs.iter().map(|&(sheet, cell)| AreaRef { sheet, range: RangeRef::cell(cell) }).collect();
    mark(graph, workbook, &mut affected, &changed, &[]);
    for &(sheet, cell) in inputs {
        affected.remove(sheet, cell);
    }
    affected
}

/// The values of some cells with other values in the cells of `places`.
fn what_if(
    graph: &Graph,
    workbook: &Workbook,
    environment: &CalculationEnvironment,
    places: &[(SheetId, CellRef)],
    values: &[CellValue],
    affected: &CellSet,
    targets: &[(SheetId, CellRef)],
) -> Vec<CellValue> {
    let mut copy = workbook.clone();
    for ((sheet, cell), value) in places.iter().zip(values) {
        if let Some(sheet) = copy.sheet_mut(*sheet) {
            sheet.cells.set_formula(*cell, None);
            sheet.cells.set_value(*cell, value);
        }
    }
    let mut scheduler = Scheduler::new(&mut copy, environment, graph, affected.clone());
    scheduler.is_nested = true;
    scheduler.run();
    let value = |&(sheet, cell): &(SheetId, CellRef)| copy.cells(sheet).map_or(CellValue::Empty, |cells| cells.value(cell));
    targets.iter().map(value).collect()
}

/// Cells of a column with one formula that are evaluated, all at once or one after the other.
struct Frame {
    sheet: SheetId,
    column: u32,
    first: u32,
    last: u32,
    group: u32,
    /// All cells are evaluated together once nothing they read is pending.
    is_batch: bool,
    /// The cells are evaluated from the last one up.
    is_reversed: bool,
    is_started: bool,
    /// The dependency that is looked at, and the cell in it from which on cells may be pending.
    dependency: usize,
    cursor: Option<CellRef>,
}

impl Frame {
    fn row(&self) -> u32 {
        if self.is_reversed {
            self.last
        } else {
            self.first
        }
    }

    fn cell(&self) -> CellRef {
        CellRef::new(self.row(), self.column)
    }

    fn range(&self) -> RangeRef {
        if self.is_batch {
            RangeRef { start: CellRef::new(self.first, self.column), end: CellRef::new(self.last, self.column) }
        } else {
            RangeRef::cell(self.cell())
        }
    }
}

/// Tells which cells have no value yet.
struct Waiting<'a> {
    pending: &'a CellSet,
}

impl CalculationProgress for Waiting<'_> {
    fn is_pending(&self, sheet: SheetId, cell: CellRef) -> bool {
        self.pending.contains(sheet, cell)
    }
}

/// How often the array of a formula may change its size in one calculation.
const MAX_ROUNDS: u32 = 20;

/// Evaluates pending formulas, each after those it reads.
struct Scheduler<'a> {
    workbook: &'a mut Workbook,
    environment: &'a CalculationEnvironment,
    graph: &'a Graph,
    pending: CellSet,
    /// Cells that pending arrays fill.
    covered: CellSet,
    /// Cells of the formulas on the stack.
    active: CellSet,
    stack: Vec<Frame>,
    /// Groups whose cells read each other, so that they cannot be evaluated together.
    sequential: FxHashSet<u32>,
    shared: Shared,
    rounds: FxHashMap<(SheetId, CellRef), u32>,
    evaluated: usize,
    blocked: BTreeSet<(SheetId, CellRef)>,
    freed: BTreeSet<(SheetId, CellRef)>,
    cycles: BTreeSet<(SheetId, CellRef)>,
    skipped: Vec<(SheetId, CellRef)>,
    skips_tables: bool,
    is_nested: bool,
}

impl<'a> Scheduler<'a> {
    fn new(workbook: &'a mut Workbook, environment: &'a CalculationEnvironment, graph: &'a Graph, pending: CellSet) -> Self {
        let mut covered = CellSet::default();
        for sheet in workbook.sheets() {
            for (&anchor, range) in sheet.spills.iter() {
                if pending.contains(sheet.id, anchor) {
                    range.cells().filter(|&cell| cell != anchor).for_each(|cell| {
                        covered.insert(sheet.id, cell);
                    });
                }
            }
        }
        Self {
            workbook,
            environment,
            graph,
            pending,
            covered,
            active: CellSet::default(),
            stack: Vec::new(),
            sequential: FxHashSet::default(),
            shared: Shared::new(environment.seed),
            rounds: FxHashMap::default(),
            evaluated: 0,
            blocked: BTreeSet::new(),
            freed: BTreeSet::new(),
            cycles: BTreeSet::new(),
            skipped: Vec::new(),
            skips_tables: false,
            is_nested: false,
        }
    }

    fn run(&mut self) {
        while !self.pending.is_empty() {
            for sheet in self.pending.sheets() {
                let mut begin = None;
                while let Some(cell) = self.pending.first_in(sheet, RangeRef::ALL, begin) {
                    self.push(sheet, cell, true);
                    while !self.stack.is_empty() {
                        self.step();
                    }
                    begin = Some(cell);
                }
            }
        }
    }

    /// Repeats the formulas that need their own results until these stay the same.
    fn iterate(&mut self) {
        let settings = self.workbook.calculation;
        if self.cycles.is_empty() || !settings.is_iterative {
            return;
        }
        let cycles: Vec<_> = self.cycles.iter().copied().collect();
        let mut affected = CellSet::default();
        mark(self.graph, self.workbook, &mut affected, &[], &cycles);
        let values = |workbook: &Workbook| -> Vec<CellValue> {
            cycles
                .iter()
                .map(|&(sheet, cell)| workbook.cells(sheet).map_or(CellValue::Empty, |cells| cells.value(cell)))
                .collect()
        };
        let mut before = values(self.workbook);
        for _ in 1..settings.iterations {
            self.pending = affected.clone();
            self.run();
            let after = values(self.workbook);
            let is_steady = before.iter().zip(&after).all(|(before, after)| match (before, after) {
                (CellValue::Number(before), CellValue::Number(after)) => (before - after).abs() < settings.maximum_change,
                _ => before == after,
            });
            if is_steady {
                break;
            }
            before = after;
        }
    }

    /// Puts a pending formula on the stack, with those below it that are the same. A formula that
    /// another one waits for is alone where its group is evaluated one by one: the next ones may
    /// need the one that waits.
    fn push(&mut self, sheet: SheetId, cell: CellRef, is_first: bool) {
        let Some(cells) = self.workbook.cells(sheet) else {
            self.pending.remove(sheet, cell);
            return;
        };
        let found = cells.formula(cell).and_then(|formula| Some((formula, self.graph.group_of(sheet, formula)?)));
        let Some((formula, id)) = found else {
            self.pending.remove(sheet, cell);
            return;
        };
        let Some(group) = self.graph.group(id) else { return };
        let fills_cells = matches!(formula.kind, FormulaKind::Array(_) | FormulaKind::DataTable { .. });
        let traits = group.traits;
        let is_sequential = traits.is_dynamic || traits.calls_others || fills_cells || self.sequential.contains(&id);
        let mut last = cell.row;
        if is_first || !is_sequential {
            while last < group.region.end.row {
                let next = CellRef::new(last + 1, cell.column);
                let is_same = self.pending.contains(sheet, next)
                    && !self.active.contains(sheet, next)
                    && cells.formula(next).is_some_and(|next| Arc::ptr_eq(next, formula));
                if !is_same {
                    break;
                }
                last += 1;
            }
        }
        let is_batch = !is_sequential && last > cell.row;
        // Formulas that read the cell below are evaluated from the last one up.
        let is_reversed = !is_batch
            && last > cell.row
            && group.dependencies.iter().any(|dependency| {
                let read = covering(&dependency.area, RangeRef::cell(cell), formula.origin);
                dependency.sheet == sheet && read.start == CellRef::new(cell.row + 1, cell.column)
            });
        if is_batch {
            for row in cell.row..=last {
                self.active.insert(sheet, CellRef::new(row, cell.column));
            }
        }
        self.stack.push(Frame {
            sheet,
            column: cell.column,
            first: cell.row,
            last,
            group: id,
            is_batch,
            is_reversed,
            is_started: is_batch,
            dependency: 0,
            cursor: None,
        });
    }

    fn step(&mut self) {
        let Some(frame) = self.stack.last_mut() else { return };
        let (sheet, id) = (frame.sheet, frame.group);
        if !frame.is_batch && !frame.is_started {
            let cell = frame.cell();
            if !self.pending.contains(sheet, cell) {
                self.advance();
                return;
            }
            frame.is_started = true;
            self.active.insert(sheet, cell);
        }
        let graph = self.graph;
        let Some(group) = graph.group(id) else { return };
        let range = frame.range();
        loop {
            let Some(frame) = self.stack.last_mut() else { return };
            let Some(dependency) = group.dependencies.get(frame.dependency) else { break };
            let read = covering(&dependency.area, range, group.formula.origin);
            if let Some(cell) = self.pending.first_in(dependency.sheet, read, frame.cursor) {
                frame.cursor = Some(cell);
                self.wait_for(dependency.sheet, cell);
                return;
            }
            if let Some(cell) = self.covered.first_in(dependency.sheet, read, None) {
                let anchor = self.workbook.sheet(dependency.sheet).and_then(|sheet| sheet.spill_at(cell));
                match anchor {
                    Some((anchor, _)) if self.pending.contains(dependency.sheet, anchor) => {
                        if self.wait_for(dependency.sheet, anchor) {
                            return;
                        }
                    }
                    _ => {
                        self.covered.remove(dependency.sheet, cell);
                        return;
                    }
                }
            }
            let Some(frame) = self.stack.last_mut() else { return };
            frame.dependency += 1;
            frame.cursor = None;
        }
        if self.stack.last().is_some_and(|frame| frame.is_batch) {
            self.evaluate_batch(sheet, range, &group.formula);
        } else {
            self.evaluate_cell(sheet, range.start, &group.formula);
        }
    }

    /// Lets the formula on top of the stack wait for another one. Returns false where it goes on
    /// without, because the workbook allows cycles.
    fn wait_for(&mut self, sheet: SheetId, cell: CellRef) -> bool {
        if !self.active.contains(sheet, cell) {
            self.push(sheet, cell, false);
            return true;
        }
        let waits = |frame: &Frame| frame.is_started && frame.sheet == sheet && frame.range().contains(cell);
        let Some(begin) = self.stack.iter().rposition(waits) else {
            self.active.remove(sheet, cell);
            return true;
        };
        if self.stack[begin..].iter().any(|frame| frame.is_batch) {
            // The formulas of a batch need each other. They are evaluated one by one from now on.
            for frame in self.stack.drain(begin..) {
                if frame.is_batch {
                    self.sequential.insert(frame.group);
                }
                if frame.is_started {
                    for cell in frame.range().cells() {
                        self.active.remove(frame.sheet, cell);
                    }
                }
            }
            return true;
        }
        let cells = self.stack[begin..].iter().filter(|frame| frame.is_started).map(|frame| (frame.sheet, frame.cell()));
        let cells: Vec<(SheetId, CellRef)> = cells.collect();
        self.cycles.extend(cells.iter().copied());
        if self.workbook.calculation.is_iterative && !self.is_nested {
            // The value of the last round is good enough for this one.
            if let Some(frame) = self.stack.last_mut() {
                frame.cursor = Some(CellRef::new(cell.row + 1, cell.column));
            }
            return false;
        }
        for (sheet, cell) in cells {
            self.store(sheet, cell, Value::Single(CellValue::Number(0.0)));
            self.complete(sheet, cell);
        }
        self.stack.truncate(begin + 1);
        self.advance();
        true
    }

    /// Goes to the next cell of the frame on top, or takes it off.
    fn advance(&mut self) {
        let Some(frame) = self.stack.last_mut() else { return };
        if frame.is_batch || frame.first == frame.last {
            self.stack.pop();
            return;
        }
        if frame.is_reversed {
            frame.last -= 1;
        } else {
            frame.first += 1;
        }
        frame.is_started = false;
        frame.dependency = 0;
        frame.cursor = None;
    }

    /// Notes that a cell has its value.
    fn complete(&mut self, sheet: SheetId, cell: CellRef) {
        self.pending.remove(sheet, cell);
        self.active.remove(sheet, cell);
        self.evaluated += 1;
    }

    fn evaluate_cell(&mut self, sheet: SheetId, cell: CellRef, formula: &Arc<Formula>) {
        if let FormulaKind::DataTable { range, row_input, column_input } = formula.kind {
            if self.skips_tables {
                self.skipped.push((sheet, cell));
            } else if !self.is_nested {
                self.calculate_table(sheet, cell, range, row_input, column_input);
            }
            self.complete(sheet, cell);
            self.advance();
            return;
        }
        let progress = Waiting { pending: &self.pending };
        let workbook: &Workbook = self.workbook;
        let mut evaluator = Evaluator::new(workbook, self.environment, &mut self.shared, &progress, sheet, cell, formula.origin);
        let value = evaluator.formula(formula);
        let waits = std::mem::take(&mut evaluator.pending);
        if !waits.is_empty() {
            let others: Vec<_> = waits.iter().copied().filter(|&(sheet, cell)| !self.active.contains(sheet, cell)).collect();
            if others.is_empty() {
                let (other_sheet, other) = waits[0];
                if self.wait_for(other_sheet, other) {
                    return;
                }
            } else {
                for (sheet, cell) in others {
                    self.push(sheet, cell, false);
                }
                return;
            }
        }
        self.store(sheet, cell, value);
        self.complete(sheet, cell);
        self.advance();
    }

    fn evaluate_batch(&mut self, sheet: SheetId, range: RangeRef, formula: &Arc<Formula>) {
        let values = evaluate_rows(self.workbook, self.environment, &mut self.shared, sheet, range, formula);
        let is_plain = self.workbook.sheet(sheet).is_some_and(|sheet| sheet.spills.is_empty())
            && !self.workbook.calculation.precision_as_displayed
            && values.iter().all(|value| matches!(value, Value::Single(_)));
        if is_plain {
            self.shared.forget(sheet, range);
            if let Some(sheet) = self.workbook.sheet_mut(sheet) {
                for (cell, value) in range.cells().zip(&values) {
                    if let Value::Single(value) = value {
                        sheet.cells.set_value(cell, value);
                    }
                }
            }
        } else {
            for (cell, value) in range.cells().zip(values) {
                self.store(sheet, cell, value);
            }
        }
        for cell in range.cells() {
            self.complete(sheet, cell);
        }
        self.stack.pop();
    }

    /// Writes the result of a formula into its cell, and an array into the cells around it.
    fn store(&mut self, id: SheetId, cell: CellRef, value: Value) {
        let Some(sheet) = self.workbook.sheet(id) else { return };
        let kind = sheet.cells.formula(cell).map_or(FormulaKind::Single, |formula| formula.kind);
        let old = if sheet.spills.is_empty() { None } else { sheet.spills.get(&cell).copied() };
        if let Some(old) = old {
            old.cells().for_each(|cell| {
                self.covered.remove(id, cell);
            });
            self.shared.forget(id, old);
        }
        self.shared.forget(id, RangeRef::cell(cell));
        let array = match (value, kind) {
            (value, FormulaKind::Array(range)) => {
                let array = match value {
                    Value::Array(array) => array,
                    Value::Single(value) => Arc::new(Array::single(value)),
                    _ => Arc::new(Array::single(ErrorKind::Value.into())),
                };
                self.fill(id, cell, range, &array);
                return;
            }
            (Value::Single(value), _) => {
                let value =
                    if self.workbook.calculation.precision_as_displayed { self.as_displayed(id, cell, value) } else { value };
                if let Some(old) = old {
                    self.empty(id, cell, old);
                }
                if let Some(sheet) = self.workbook.sheet_mut(id) {
                    sheet.cells.set_value(cell, &value);
                }
                self.freed.insert((id, cell));
                return;
            }
            (Value::Array(array), _) => array,
            _ => Arc::new(Array::single(ErrorKind::Value.into())),
        };
        if let Some(old) = old {
            self.empty(id, cell, old);
        }
        let Some(range) = self.room_for(id, cell, &array) else {
            if let Some(sheet) = self.workbook.sheet_mut(id) {
                sheet.cells.set_value(cell, &ErrorKind::Spill.into());
            }
            self.blocked.insert((id, cell));
            self.freed.remove(&(id, cell));
            return;
        };
        self.freed.insert((id, cell));
        self.blocked.remove(&(id, cell));
        self.fill(id, cell, range, &array);
        let is_larger = old.is_none_or(|old| old.intersection(&range) != Some(range));
        if is_larger {
            // Formulas that read the new cells may have been evaluated before.
            let rounds = self.rounds.entry((id, cell)).or_default();
            *rounds += 1;
            if *rounds <= MAX_ROUNDS {
                let was_pending = self.pending.contains(id, cell);
                self.pending.insert(id, cell);
                mark(self.graph, self.workbook, &mut self.pending, &[AreaRef { sheet: id, range }], &[]);
                if !was_pending {
                    self.pending.remove(id, cell);
                }
            }
        }
    }

    /// The cells an array fills, if they are free.
    fn room_for(&self, id: SheetId, cell: CellRef, array: &Array) -> Option<RangeRef> {
        let sheet = self.workbook.sheet(id)?;
        let end = cell.offset(i64::from(array.rows()) - 1, i64::from(array.columns()) - 1)?;
        let range = RangeRef { start: cell, end };
        let mut is_free = true;
        sheet.cells.for_each(range, |other, _| is_free &= other == cell);
        let crosses = |other: &RangeRef| other.intersection(&range).is_some();
        let is_free = is_free && !sheet.merges.iter().any(crosses) && !sheet.tables.iter().any(|table| crosses(&table.range));
        is_free.then_some(range)
    }

    /// Empties the cells that an array filled, without the one of its formula.
    fn empty(&mut self, id: SheetId, anchor: CellRef, range: RangeRef) {
        let Some(sheet) = self.workbook.sheet_mut(id) else { return };
        Arc::make_mut(&mut sheet.spills).remove(&anchor);
        for cell in range.cells() {
            if cell != anchor && sheet.cells.formula(cell).is_none() {
                sheet.cells.set_value(cell, &CellValue::Empty);
            }
        }
    }

    /// Writes an array into a range. Where the array has one row or column, it repeats.
    fn fill(&mut self, id: SheetId, anchor: CellRef, range: RangeRef, array: &Array) {
        self.shared.forget(id, range);
        let Some(sheet) = self.workbook.sheet_mut(id) else { return };
        for cell in range.cells() {
            let value = array.broadcast(cell.row - range.start.row, cell.column - range.start.column);
            let value = match value {
                // An array shows its empty values as 0, as a formula does.
                Some(CellValue::Empty) => CellValue::Number(0.0),
                Some(value) => value.clone(),
                None => ErrorKind::NotAvailable.into(),
            };
            sheet.cells.set_value(cell, &value);
        }
        if sheet.spills.get(&anchor) != Some(&range) {
            Arc::make_mut(&mut sheet.spills).insert(anchor, range);
        }
    }

    /// A number with the digits that its format shows.
    fn as_displayed(&self, id: SheetId, cell: CellRef, value: CellValue) -> CellValue {
        let CellValue::Number(number) = value else { return value };
        let style = self.workbook.sheet(id).map(|sheet| sheet.style(cell)).unwrap_or_default();
        let format = self.workbook.styles.number_format(style);
        CellValue::Number(format.rounded(number))
    }

    /// Fills a what-if table: each cell has the result of a formula with the inputs at its edges.
    fn calculate_table(
        &mut self,
        id: SheetId,
        anchor: CellRef,
        range: RangeRef,
        row_input: Option<CellRef>,
        column_input: Option<CellRef>,
    ) {
        let (Some(top), Some(left)) = (range.start.row.checked_sub(1), range.start.column.checked_sub(1)) else { return };
        let places: Vec<(SheetId, CellRef)> = row_input.into_iter().chain(column_input).map(|cell| (id, cell)).collect();
        let affected = affected_by(self.graph, self.workbook, &places);
        let workbook: &Workbook = self.workbook;
        let read = |cell: CellRef| workbook.cells(id).map_or(CellValue::Empty, |cells| cells.value(cell));
        let mut values = Vec::with_capacity(range.cell_count() as usize);
        for row in range.start.row..=range.end.row {
            for column in range.start.column..=range.end.column {
                let (above, beside) = (CellRef::new(top, column), CellRef::new(row, left));
                let (inputs, formula) = match (row_input, column_input) {
                    (Some(_), Some(_)) => (vec![read(above), read(beside)], CellRef::new(top, left)),
                    (Some(_), None) => (vec![read(above)], beside),
                    _ => (vec![read(beside)], above),
                };
                values.extend(what_if(self.graph, workbook, self.environment, &places, &inputs, &affected, &[(id, formula)]));
            }
        }
        self.fill(id, anchor, range, &Array::new(range.column_count(), values));
    }
}

/// Evaluates a formula for the cells of a part of a column that do not depend on each other.
fn evaluate_rows(
    workbook: &Workbook,
    environment: &CalculationEnvironment,
    shared: &mut Shared,
    sheet: SheetId,
    range: RangeRef,
    formula: &Arc<Formula>,
) -> Vec<Value> {
    let evaluate = |shared: &mut Shared, first: u32, last: u32| -> Vec<Value> {
        (first..=last)
            .map(|row| {
                let cell = CellRef::new(row, range.start.column);
                Evaluator::new(workbook, environment, shared, &Complete, sheet, cell, formula.origin).formula(formula)
            })
            .collect()
    };
    let (first, last) = (range.start.row, range.end.row);
    let count = last - first + 1;
    let threads = if cfg!(target_arch = "wasm32") || count < 4096 {
        1
    } else {
        std::thread::available_parallelism().map_or(1, |threads| threads.get() as u32).min(count / 2048).min(16)
    };
    if threads <= 1 {
        return evaluate(shared, first, last);
    }
    let size = count.div_ceil(threads);
    let seed = shared.next_seed();
    std::thread::scope(|scope| {
        let tasks: Vec<_> = (0..threads)
            .map(|index| {
                let begin = first + index * size;
                let end = (begin + size - 1).min(last);
                let evaluate = &evaluate;
                scope.spawn(move || {
                    let mut shared = Shared::new(seed.wrapping_add(u64::from(index).wrapping_mul(0xA24B_AED4_963E_E407)));
                    evaluate(&mut shared, begin, end)
                })
            })
            .collect();
        let mut values = Vec::with_capacity(count as usize);
        for task in tasks {
            match task.join() {
                Ok(part) => values.extend(part),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        values
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A workbook whose cells are typed in as a user does.
    struct Book {
        workbook: Workbook,
        calculator: Calculator,
        environment: CalculationEnvironment,
    }

    impl Book {
        fn new() -> Self {
            Self { workbook: Workbook::default(), calculator: Calculator::new(), environment: CalculationEnvironment::default() }
        }

        fn write(&mut self, cells: &[(&str, &str)]) {
            let id = self.workbook.active_sheet;
            for (cell, text) in cells {
                let cell: CellRef = cell.parse().unwrap();
                let (value, formula) = match text.strip_prefix('=') {
                    Some(formula) => (CellValue::Empty, Some(Arc::new(Formula::parse(formula, cell).unwrap()))),
                    None => (crate::input::parse_input(text, self.workbook.dates, 2026).value, None),
                };
                let sheet = self.workbook.sheet_mut(id).unwrap();
                sheet.cells.set_formula(cell, formula);
                sheet.cells.set_value(cell, &value);
            }
        }

        /// Fills a formula down from the first cell of a range.
        fn fill(&mut self, range: &str, formula: &str) {
            let range: RangeRef = range.parse().unwrap();
            let formula = Arc::new(Formula::parse(formula, range.start).unwrap());
            let id = self.workbook.active_sheet;
            let sheet = self.workbook.sheet_mut(id).unwrap();
            range.cells().for_each(|cell| sheet.cells.set_formula(cell, Some(formula.clone())));
        }

        fn calculate(&mut self) -> Recalculation {
            self.calculator.recalculate(&mut self.workbook, &self.environment)
        }

        fn edit(&mut self, cells: &[(&str, &str)]) -> usize {
            self.write(cells);
            self.calculate().evaluated
        }

        fn value(&self, cell: &str) -> CellValue {
            self.workbook.active().unwrap().cells.value(cell.parse().unwrap())
        }

        fn number(&self, cell: &str) -> f64 {
            match self.value(cell) {
                CellValue::Number(number) => number,
                other => panic!("{cell} is {other:?}"),
            }
        }
    }

    #[test]
    fn a_change_recalculates_only_what_depends_on_it() {
        let mut book = Book::new();
        assert_eq!(book.edit(&[("C1", "=B1*2"), ("B1", "=A1+1"), ("A1", "1"), ("D1", "=E1")]), 3);
        assert_eq!(book.number("C1"), 4.0);
        assert_eq!(book.edit(&[("A1", "5")]), 2);
        assert_eq!(book.number("C1"), 12.0);
        assert_eq!(book.edit(&[("F1", "9")]), 0);
        assert_eq!(book.edit(&[("B1", "7")]), 1);
        assert_eq!(book.number("C1"), 14.0);
        assert_eq!(book.edit(&[("A1", "6")]), 0);
    }

    #[test]
    fn filled_formulas_are_one_group_and_read_each_other() {
        let mut book = Book::new();
        book.write(&[("A1", "1")]);
        book.fill("A2:A10000", "A1+1");
        book.fill("B1:B10000", "SUM(A$1:A1)");
        book.fill("C1:C10000", "A1*2");
        assert_eq!(book.calculate().evaluated, 9_999 + 20_000);
        assert_eq!((book.number("A10000"), book.number("B10000"), book.number("C10000")), (10_000.0, 50_005_000.0, 20_000.0));
        assert_eq!(book.edit(&[("A9999", "0")]), 5);
        assert_eq!((book.number("A10000"), book.number("B10000")), (1.0, 49_985_002.0));
        assert_eq!(book.calculator.graph.groups().count(), 3);
    }

    #[test]
    fn columns_that_need_each_other_are_calculated_row_by_row() {
        let mut book = Book::new();
        book.write(&[("A1", "100"), ("B1", "=A1*1.1")]);
        book.fill("A2:A5000", "B1");
        book.fill("B2:B5000", "A2+1");
        // A column that reads the one below it.
        book.write(&[("D5000", "1")]);
        book.fill("D1:D4999", "D2+1");
        book.calculate();
        assert!((book.number("B5000") - 5109.0).abs() < 1e-9);
        assert_eq!(book.number("D1"), 5000.0);
    }

    #[test]
    fn cycles_are_found_and_can_be_iterated() {
        let mut book = Book::new();
        book.write(&[("A1", "=B1+1"), ("B1", "=C1"), ("C1", "=A1"), ("D1", "=A1+5")]);
        let result = book.calculate();
        assert_eq!(result.cycles.len(), 3);
        assert_eq!((book.number("A1"), book.number("D1")), (0.0, 5.0));

        let mut book = Book::new();
        book.workbook.calculation.is_iterative = true;
        book.write(&[("A1", "=100+B1*0.5"), ("B1", "=A1*0.1")]);
        assert_eq!(book.calculate().cycles.len(), 2);
        assert!((book.number("A1") - 105.263).abs() < 0.01, "{}", book.number("A1"));
        // A cell that reads itself counts.
        book.workbook.calculation.iterations = 5;
        book.edit(&[("D1", "=D1+1")]);
        assert_eq!(book.number("D1"), 5.0);
    }

    #[test]
    fn arrays_spill_into_free_cells() {
        let mut book = Book::new();
        book.edit(&[("A1", "3"), ("C1", "=SEQUENCE(A1)"), ("E1", "=SUM(C1#)"), ("F1", "=C3*10"), ("G1", "=COUNT(C1:C9)")]);
        assert_eq!((book.number("C3"), book.number("E1"), book.number("F1"), book.number("G1")), (3.0, 6.0, 30.0, 3.0));
        book.edit(&[("A1", "5")]);
        assert_eq!((book.number("C5"), book.number("E1"), book.number("G1")), (5.0, 15.0, 5.0));
        book.edit(&[("A1", "2")]);
        assert_eq!((book.value("C3"), book.number("E1"), book.number("F1")), (CellValue::Empty, 3.0, 0.0));
        // Something in the way, and out of it again.
        book.edit(&[("A1", "4"), ("C4", "x")]);
        assert_eq!(
            (book.value("C1"), book.value("C2"), book.value("C4")),
            (ErrorKind::Spill.into(), CellValue::Empty, "x".into())
        );
        assert_eq!(book.value("E1"), ErrorKind::Reference.into());
        book.edit(&[("C4", "")]);
        assert_eq!((book.number("C4"), book.number("E1")), (4.0, 10.0));
        // Without the formula there is nothing left.
        book.edit(&[("C1", "1")]);
        assert_eq!((book.value("C2"), book.number("G1")), (CellValue::Empty, 1.0));
    }

    #[test]
    fn references_that_are_made_by_functions_are_calculated_first() {
        let mut book = Book::new();
        book.write(&[("A1", "=INDIRECT(\"Z\"&B1)"), ("B1", "=C1+1"), ("C1", "1"), ("Z2", "=Y2*2"), ("Y2", "21")]);
        book.calculate();
        assert_eq!(book.number("A1"), 42.0);
        book.edit(&[("Y2", "1")]);
        assert_eq!(book.number("A1"), 2.0);
        book.edit(&[("D1", "=SUM(OFFSET(Y2,0,0,1,2))"), ("E1", "=INDIRECT(\"E1\")")]);
        assert_eq!((book.number("D1"), book.number("E1")), (3.0, 0.0));
    }

    #[test]
    fn names_and_undo_are_followed() {
        let mut book = Book::new();
        book.edit(&[("A1", "2"), ("B1", "=Tax*10")]);
        assert_eq!(book.value("B1"), ErrorKind::Name.into());
        let name = |text: &str| crate::workbook::DefinedName {
            name: "Tax".into(),
            sheet: None,
            expression: Arc::new(crate::formula::parse_formula(text).unwrap()),
            comment: None,
            is_hidden: false,
        };
        book.workbook.set_name(name("Sheet1!$A$1")).unwrap();
        book.calculate();
        assert_eq!(book.number("B1"), 20.0);
        let before = book.workbook.clone();
        book.edit(&[("A1", "3")]);
        assert_eq!(book.number("B1"), 30.0);
        book.workbook = before;
        book.calculator.synchronize(&mut book.workbook);
        assert_eq!((book.number("B1"), book.calculate().evaluated), (20.0, 0));
        book.edit(&[("A1", "4")]);
        assert_eq!(book.number("B1"), 40.0);
        // A function that has a name.
        book.workbook.set_name(name("LAMBDA(x,x*x)")).unwrap();
        book.edit(&[("B1", "=Tax(A1)")]);
        assert_eq!(book.number("B1"), 16.0);
    }

    #[test]
    fn manual_calculation_waits() {
        let mut book = Book::new();
        book.workbook.calculation.mode = CalculationMode::Manual;
        book.edit(&[("A1", "2"), ("B1", "=A1*2")]);
        assert_eq!(book.number("B1"), 4.0);
        assert!(!book.calculator.is_outdated());
        book.edit(&[("A1", "3")]);
        assert_eq!(book.number("B1"), 4.0);
        assert!(book.calculator.is_outdated());
        book.calculator.calculate(&mut book.workbook, &book.environment);
        assert_eq!(book.number("B1"), 6.0);
        assert!(!book.calculator.is_outdated());
    }

    #[test]
    fn inputs_can_be_tried_out() {
        let mut book = Book::new();
        book.edit(&[("A1", "0.05"), ("A2", "10"), ("B1", "=(1+A1)^A2"), ("C1", "=B1*100")]);
        let sheet = book.workbook.active_sheet;
        let cell = |text: &str| (sheet, text.parse::<CellRef>().unwrap());
        let value =
            book.calculator.evaluate_with(&book.workbook, &book.environment, &[(sheet, cell("A2").1, 1.0.into())], cell("C1"));
        assert_eq!(value, CellValue::Number(105.0));
        let rate = book.calculator.seek_goal(&book.workbook, &book.environment, cell("C1"), 200.0, cell("A1")).unwrap();
        assert!((rate - (2f64.powf(0.1) - 1.0)).abs() < 1e-9);
        assert_eq!(book.number("A1"), 0.05);

        // The same as a table with rates on the left and years at the top.
        book.write(&[("E1", "=C1"), ("F1", "1"), ("G1", "2"), ("E2", "0.1"), ("E3", "0.2")]);
        let anchor = cell("F2").1;
        let kind = FormulaKind::DataTable {
            range: "F2:G3".parse().unwrap(),
            row_input: Some(cell("A2").1),
            column_input: Some(cell("A1").1),
        };
        let formula = Formula::new(crate::formula::Expression::Missing, anchor, kind);
        book.workbook.sheet_mut(sheet).unwrap().cells.set_formula(anchor, Some(Arc::new(formula)));
        book.calculate();
        let values: Vec<i64> = ["F2", "G2", "F3", "G3"].iter().map(|cell| book.number(cell).round() as i64).collect();
        assert_eq!(values, [110, 121, 120, 144]);
    }

    #[test]
    fn precedents_and_dependents_are_known() {
        let mut book = Book::new();
        book.write(&[("A1", "1"), ("D1", "=SUM(A1:A3)")]);
        book.fill("B1:B9", "A1*2");
        book.calculate();
        let sheet = book.workbook.active_sheet;
        let areas = |cell: &str| -> Vec<String> {
            let areas = book.calculator.precedents(sheet, cell.parse().unwrap());
            areas.iter().map(|area| area.range.to_string()).collect()
        };
        assert_eq!((areas("B4"), areas("D1")), (vec!["A4".to_owned()], vec!["A1:A3".to_owned()]));
        let mut readers: Vec<String> =
            book.calculator.dependents(sheet, "A2".parse().unwrap(), 9).iter().map(|(_, cell)| cell.to_string()).collect();
        readers.sort();
        assert_eq!(readers, ["B2", "D1"]);
    }
}
