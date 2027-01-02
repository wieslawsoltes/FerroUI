//! The arrows between formulas and the cells that they read.

use super::Document;
use crate::address::{CellRef, RangeRef};
use crate::calc::AreaRef;
use crate::store::ValueView;
use crate::worksheet::SheetId;
use rustc_hash::FxHashSet;

/// An arrow from cells to a formula that reads them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trace {
    pub from: AreaRef,
    pub to: (SheetId, CellRef),
    /// The cells where it begins have an error.
    pub is_error: bool,
}

impl Trace {
    /// Whether both are between the same cells.
    fn is_like(&self, other: &Self) -> bool {
        self.from == other.from && self.to == other.to
    }
}

/// More arrows show nothing.
const MOST: usize = 2_000;

type Place = (SheetId, CellRef);

impl Document {
    /// The arrows that end at a cell.
    fn arrows_to(&self, (sheet, cell): Place) -> Vec<Trace> {
        let areas = self.calculator.precedents(sheet, cell).into_iter();
        areas.map(|from| Trace { from, to: (sheet, cell), is_error: self.has_error(from) }).collect()
    }

    /// The arrows that begin at a cell.
    fn arrows_from(&self, (sheet, cell): Place) -> Vec<Trace> {
        let readers = self.calculator.dependents(sheet, cell, MOST);
        let from = AreaRef { sheet, range: RangeRef::cell(cell) };
        let is_error = self.has_error(from);
        readers.into_iter().map(|to| Trace { from, to, is_error }).collect()
    }

    fn has_error(&self, area: AreaRef) -> bool {
        !self.cells_like(area, |value| matches!(value, ValueView::Error(_)), 1).is_empty()
    }

    fn cells_like(&self, area: AreaRef, is_wanted: impl Fn(ValueView<'_>) -> bool, most: usize) -> Vec<Place> {
        let mut found = Vec::new();
        let Some(cells) = self.workbook().sheet(area.sheet).map(|sheet| &sheet.cells) else { return found };
        let Some(range) = cells.used_range_in(area.range) else { return found };
        cells.for_each_by_row(range, |cell, view| {
            if found.len() < most && is_wanted(view.value) {
                found.push((area.sheet, cell));
            }
        });
        found
    }

    fn formulas_in(&self, area: AreaRef) -> Vec<Place> {
        let mut found = Vec::new();
        if let Some(sheet) = self.workbook().sheet(area.sheet) {
            sheet.cells.for_each_formula(area.range, |cell, _| {
                if found.len() < MOST {
                    found.push((area.sheet, cell));
                }
            });
        }
        found
    }

    /// The arrows around a cell, level by level. `visit` gets those of a level and says whether to go on.
    fn walk(&self, start: Place, is_back: bool, mut visit: impl FnMut(Vec<Trace>) -> bool) {
        let (mut level, mut seen) = (vec![start], FxHashSet::from_iter([start]));
        while !level.is_empty() && seen.len() < MOST {
            let of = |place: &Place| if is_back { self.arrows_to(*place) } else { self.arrows_from(*place) };
            let arrows: Vec<Trace> = level.iter().flat_map(of).take(MOST).collect();
            let ends = |arrow: &Trace| if is_back { self.formulas_in(arrow.from) } else { vec![arrow.to] };
            // The way stops at the edge of the worksheet.
            let next = arrows.iter().flat_map(ends).filter(|place| place.0 == start.0);
            level = next.filter(|place| seen.insert(*place)).collect();
            if arrows.is_empty() || !visit(arrows) {
                return;
            }
        }
    }

    /// Adds the arrows to a cell, or those from it, one level farther away than there are some.
    /// Says whether there were any.
    pub fn trace(&self, traces: &mut Vec<Trace>, sheet: SheetId, cell: CellRef, is_back: bool) -> bool {
        let count = traces.len();
        self.walk((sheet, cell), is_back, |arrows| {
            for arrow in arrows {
                if traces.len() < MOST && !traces.iter().any(|known| known.is_like(&arrow)) {
                    traces.push(arrow);
                }
            }
            traces.len() == count
        });
        traces.len() > count
    }

    /// Takes the arrows away that are the farthest from a cell.
    pub fn untrace(&self, traces: &mut Vec<Trace>, sheet: SheetId, cell: CellRef, is_back: bool) -> bool {
        let mut last = Vec::new();
        self.walk((sheet, cell), is_back, |arrows| {
            let shown: Vec<Trace> = arrows.into_iter().filter(|arrow| traces.iter().any(|known| known.is_like(arrow))).collect();
            let is_shown = !shown.is_empty();
            if is_shown {
                last = shown;
            }
            is_shown
        });
        traces.retain(|known| !last.iter().any(|arrow| arrow.is_like(known)));
        !last.is_empty()
    }

    /// Adds the arrows that lead from where an error comes from to a cell that has it.
    pub fn trace_error(&self, traces: &mut Vec<Trace>, sheet: SheetId, cell: CellRef) -> bool {
        let count = traces.len();
        let (mut level, mut seen) = (vec![(sheet, cell)], FxHashSet::default());
        while let Some(place) = level.pop() {
            if !seen.insert(place) || traces.len() >= MOST {
                continue;
            }
            let arrows = self.arrows_to(place);
            let has_source = arrows.iter().any(|arrow| arrow.is_error);
            // Where the error begins, all that the formula reads may be wrong.
            for arrow in arrows.into_iter().filter(|arrow| arrow.is_error || !has_source) {
                if arrow.is_error {
                    level.extend(self.cells_like(arrow.from, |value| matches!(value, ValueView::Error(_)), 20));
                }
                if !traces.iter().any(|known| known.is_like(&arrow)) {
                    traces.push(arrow);
                }
            }
        }
        traces.len() > count
    }

    /// Takes the arrows away whose formula was changed or moved. Says whether something is different.
    pub fn update_traces(&self, traces: &mut Vec<Trace>) -> bool {
        let before = traces.clone();
        traces.retain_mut(|trace| {
            let areas = self.calculator.precedents(trace.to.0, trace.to.1);
            trace.is_error = self.has_error(trace.from);
            let reads = |area: &AreaRef| {
                area.sheet == trace.from.sheet && (area.range == trace.from.range || area.range.contains_range(&trace.from.range))
            };
            areas.iter().any(reads)
        });
        *traces != before
    }
}

#[cfg(test)]
mod tests {
    use super::Trace;
    use crate::edit::tests::{cell, document, type_in};

    fn texts(traces: &[Trace]) -> Vec<String> {
        let mark = |trace: &Trace| if trace.is_error { "!" } else { "" };
        traces.iter().map(|trace| format!("{}>{}{}", trace.from.range, trace.to.1, mark(trace))).collect()
    }

    #[test]
    fn arrows_go_one_level_farther_each_time() {
        let mut document = document(&[("A1", "1"), ("A2", "2"), ("B1", "=SUM(A1:A2)"), ("C1", "=B1*2"), ("D1", "=C1+A1")]);
        let sheet = document.workbook().active_sheet;
        let mut traces = Vec::new();
        assert!(document.trace(&mut traces, sheet, cell("D1"), true));
        assert_eq!(texts(&traces), ["C1>D1", "A1>D1"]);
        assert!(document.trace(&mut traces, sheet, cell("D1"), true) && document.trace(&mut traces, sheet, cell("D1"), true));
        assert_eq!(texts(&traces), ["C1>D1", "A1>D1", "B1>C1", "A1:A2>B1"]);
        assert!(!document.trace(&mut traces, sheet, cell("D1"), true));
        assert!(document.untrace(&mut traces, sheet, cell("D1"), true));
        assert_eq!(traces.len(), 3);
        // Another formula reads other cells.
        type_in(&mut document, "D1", "=C1").unwrap();
        assert!(document.update_traces(&mut traces));
        assert_eq!(texts(&traces), ["C1>D1", "B1>C1"]);

        let mut traces = Vec::new();
        document.trace(&mut traces, sheet, cell("A2"), false);
        document.trace(&mut traces, sheet, cell("A2"), false);
        assert_eq!(texts(&traces), ["A2>B1", "B1>C1"]);
    }

    #[test]
    fn an_error_is_traced_to_where_it_begins() {
        let document = document(&[("A1", "0"), ("A2", "5"), ("B1", "=A2/A1"), ("C1", "=B1+A2"), ("D1", "=C1*2")]);
        let sheet = document.workbook().active_sheet;
        let mut traces = Vec::new();
        assert!(document.trace_error(&mut traces, sheet, cell("D1")));
        assert_eq!(texts(&traces), ["C1>D1!", "B1>C1!", "A2>B1", "A1>B1"]);
    }
}
