//! Lists of things that are on several ranges: validations and conditional formats.

use crate::address::{CellRef, RangeRef};
use crate::conditional::ConditionalFormat;
use crate::formula::Expression;
use crate::problems::IgnoredProblems;
use crate::validation::DataValidation;
use std::sync::Arc;

/// What is on several ranges, with formulas that are relative to a cell of them.
pub(crate) trait Ranged: Clone {
    fn ranges(&self) -> &Vec<RangeRef>;
    fn ranges_mut(&mut self) -> &mut Vec<RangeRef>;
    /// The cell the formulas are written for.
    fn origin(&self) -> CellRef;
    fn copy_formulas(&mut self, map: &impl Fn(&Expression) -> Expression);
    /// Whether both are the same but for their ranges.
    fn is_alike(&self, other: &Self) -> bool;

    /// The same on other ranges. Each cell keeps what its formulas read.
    fn on(&self, ranges: Vec<RangeRef>) -> Self {
        let before = self.origin();
        let mut item = self.clone();
        *item.ranges_mut() = ranges;
        item.rebase(before);
        item
    }

    /// Writes the formulas, which were for the cell `from`, for the origin.
    fn rebase(&mut self, from: CellRef) {
        let to = self.origin();
        if from != to {
            let rows = i64::from(to.row) - i64::from(from.row);
            let columns = i64::from(to.column) - i64::from(from.column);
            self.copy_formulas(&|formula| formula.copied_by(rows, columns));
        }
    }
}

impl Ranged for ConditionalFormat {
    fn ranges(&self) -> &Vec<RangeRef> {
        &self.ranges
    }

    fn ranges_mut(&mut self) -> &mut Vec<RangeRef> {
        &mut self.ranges
    }

    fn origin(&self) -> CellRef {
        Self::origin(self)
    }

    fn copy_formulas(&mut self, map: &impl Fn(&Expression) -> Expression) {
        self.map_formulas(map);
    }

    fn is_alike(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.style == other.style
            && self.stop_if_true == other.stop_if_true
            && self.is_pivot == other.is_pivot
    }
}

impl Ranged for DataValidation {
    fn ranges(&self) -> &Vec<RangeRef> {
        &self.ranges
    }

    fn ranges_mut(&mut self) -> &mut Vec<RangeRef> {
        &mut self.ranges
    }

    fn origin(&self) -> CellRef {
        self.ranges.first().map(|range| range.start).unwrap_or_default()
    }

    fn copy_formulas(&mut self, map: &impl Fn(&Expression) -> Expression) {
        self.map_formulas(map);
    }

    fn is_alike(&self, other: &Self) -> bool {
        let without = |item: &Self| Self { ranges: Vec::new(), ..item.clone() };
        without(self) == without(other)
    }
}

impl Ranged for IgnoredProblems {
    fn ranges(&self) -> &Vec<RangeRef> {
        &self.ranges
    }

    fn ranges_mut(&mut self) -> &mut Vec<RangeRef> {
        &mut self.ranges
    }

    fn origin(&self) -> CellRef {
        self.ranges.first().map(|range| range.start).unwrap_or_default()
    }

    fn copy_formulas(&mut self, _: &impl Fn(&Expression) -> Expression) {}

    fn is_alike(&self, other: &Self) -> bool {
        self.problems == other.problems
    }
}

/// The parts of a range that are not in another one.
pub(crate) fn subtract(range: RangeRef, hole: RangeRef) -> Vec<RangeRef> {
    let Some(common) = range.intersection(&hole) else { return vec![range] };
    let mut parts = Vec::new();
    let mut add = |first_row, first_column, last_row, last_column| {
        parts.push(RangeRef::new(CellRef::new(first_row, first_column), CellRef::new(last_row, last_column)));
    };
    if range.start.row < common.start.row {
        add(range.start.row, range.start.column, common.start.row - 1, range.end.column);
    }
    if range.start.column < common.start.column {
        add(common.start.row, range.start.column, common.end.row, common.start.column - 1);
    }
    if range.end.column > common.end.column {
        add(common.start.row, common.end.column + 1, common.end.row, range.end.column);
    }
    if range.end.row > common.end.row {
        add(common.end.row + 1, range.start.column, range.end.row, range.end.column);
    }
    parts
}

/// Takes the cells of `hole` out of the ranges of all items.
pub(crate) fn cut_out<T: Ranged>(list: &mut Arc<Vec<T>>, hole: RangeRef) {
    let is_in = |item: &T| item.ranges().iter().any(|range| range.intersection(&hole).is_some());
    if !list.iter().any(is_in) {
        return;
    }
    let cut = |item: &T| {
        if !is_in(item) {
            return Some(item.clone());
        }
        let ranges: Vec<_> = item.ranges().iter().flat_map(|range| subtract(*range, hole)).collect();
        (!ranges.is_empty()).then(|| item.on(ranges))
    };
    *list = Arc::new(list.iter().filter_map(cut).collect());
}

/// The items on the cells of a range, on these cells alone.
pub(crate) fn part_of<T: Ranged>(list: &[T], range: RangeRef) -> Vec<T> {
    let part = |item: &T| {
        let ranges: Vec<_> = item.ranges().iter().filter_map(|known| known.intersection(&range)).collect();
        (!ranges.is_empty()).then(|| item.on(ranges))
    };
    list.iter().filter_map(part).collect()
}

/// Adds an item, or its ranges to one that is the same.
pub(crate) fn add<T: Ranged>(list: &mut Arc<Vec<T>>, item: T, is_first: bool) {
    let list = Arc::make_mut(list);
    let same = list.iter_mut().find_map(|known| {
        let moved = known.on(vec![item.ranges()[0]]);
        let here = item.on(vec![item.ranges()[0]]);
        moved.is_alike(&here).then_some(known)
    });
    match same {
        Some(known) => {
            let before = known.origin();
            for range in item.ranges() {
                append(known.ranges_mut(), *range);
            }
            known.rebase(before);
        }
        None if is_first => list.insert(0, item),
        None => list.push(item),
    }
}

/// Adds a range to others, as one with a neighbour that has the same width or height.
pub(crate) fn append(ranges: &mut Vec<RangeRef>, mut range: RangeRef) {
    if ranges.iter().any(|known| known.contains_range(&range)) {
        return;
    }
    ranges.retain(|known| !range.contains_range(known));
    loop {
        let neighbour = ranges.iter().position(|known| {
            let is_below = known.start.column == range.start.column
                && known.end.column == range.end.column
                && known.start.row <= range.end.row + 1
                && range.start.row <= known.end.row + 1;
            let is_beside = known.start.row == range.start.row
                && known.end.row == range.end.row
                && known.start.column <= range.end.column + 1
                && range.start.column <= known.end.column + 1;
            is_below || is_beside
        });
        let Some(at) = neighbour else { break };
        range = range.union(&ranges.remove(at));
    }
    ranges.push(range);
}

#[cfg(test)]
mod tests {
    use super::super::tests::range;
    use super::*;

    fn rule(ranges: &[&str], formula: &str) -> ConditionalFormat {
        ConditionalFormat {
            ranges: ranges.iter().map(|text| range(text)).collect(),
            kind: crate::conditional::ConditionKind::Formula(Arc::new(crate::parse_formula(formula).unwrap())),
            style: crate::StyleChange { bold: Some(true), ..Default::default() },
            stop_if_true: false,
            is_pivot: false,
        }
    }

    fn formula(rule: &ConditionalFormat) -> String {
        match &rule.kind {
            crate::conditional::ConditionKind::Formula(formula) => formula.to_string(),
            _ => String::new(),
        }
    }

    #[test]
    fn a_hole_leaves_up_to_four_parts() {
        let parts = subtract(range("A1:D4"), range("B2:C3"));
        assert_eq!(parts, ["A1:D1", "A2:A3", "D2:D3", "A4:D4"].map(range));
        assert_eq!(subtract(range("A1:D4"), range("F1")), [range("A1:D4")]);
        assert!(subtract(range("A1:B2"), range("A1:D4")).is_empty());
    }

    #[test]
    fn formulas_stay_right_for_each_cell() {
        let mut list = Arc::new(vec![rule(&["B2:B9"], "A2>1")]);
        cut_out(&mut list, range("B1:B4"));
        assert_eq!((list[0].ranges.clone(), formula(&list[0])), (vec![range("B5:B9")], "A5>1".into()));
        // The same rule for the cells above is joined with it.
        add(&mut list, rule(&["B2:B4"], "A2>1"), true);
        assert_eq!((list.len(), list[0].ranges.clone(), formula(&list[0])), (1, vec![range("B2:B9")], "A2>1".into()));
        add(&mut list, rule(&["B10"], "A9>1"), true);
        assert_eq!(list.len(), 2);
    }
}
