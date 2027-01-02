//! Groups of rows and columns that open and close.

use super::{EditError, Result};
use crate::address::{RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::workbook::{Workbook, WorkbookError};
use crate::worksheet::{Axis, SheetId};
use std::sync::Arc;

/// A group of rows or columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Group {
    pub first: u32,
    pub last: u32,
    /// From 1 on, from the outside.
    pub level: u8,
    /// The row or column with its button.
    pub summary: u32,
    pub is_collapsed: bool,
}

impl Axis {
    /// The deepest level of all groups.
    pub fn outline_depth(&self) -> u8 {
        self.spans().map(|(_, _, entry)| entry.outline_level).max().unwrap_or(0)
    }

    /// The groups that touch `first` to `last`.
    pub fn groups(&self, first: u32, last: u32, is_summary_after: bool) -> Vec<Group> {
        let mut groups = Vec::new();
        let depth = self.outline_depth();
        if depth == 0 {
            return groups;
        }
        let spans: Vec<_> = self.spans().map(|(from, to, entry)| (from, to, *entry)).collect();
        for level in 1..=depth {
            let mut open: Option<(u32, u32, bool)> = None;
            let mut close = |open: &mut Option<(u32, u32, bool)>| {
                let Some((from, to, is_hidden)) = open.take() else { return };
                let summary = if is_summary_after { Some(to + 1) } else { from.checked_sub(1) };
                if let Some(summary) = summary.filter(|_| from <= last && to + 1 >= first) {
                    let is_collapsed = self.get(summary).is_collapsed || is_hidden;
                    groups.push(Group { first: from, last: to, level, summary, is_collapsed });
                }
            };
            for (from, to, entry) in &spans {
                if entry.outline_level < level {
                    close(&mut open);
                    continue;
                }
                match &mut open {
                    Some((_, end, is_hidden)) if *end + 1 == *from => {
                        *end = *to;
                        *is_hidden &= entry.is_hidden;
                    }
                    _ => {
                        close(&mut open);
                        open = Some((*from, *to, entry.is_hidden));
                    }
                }
            }
            close(&mut open);
        }
        groups
    }
}

/// What formulas sum up in one direction: the place of the sum with the first and last place of what
/// it is made of.
#[derive(Default)]
struct Sums {
    before: Vec<(u32, u32, u32)>,
    after: Vec<(u32, u32, u32)>,
}

impl Sums {
    fn add(&mut self, at: u32, spans: &[(u32, u32)]) {
        let Some(first) = spans.iter().map(|span| span.0).min() else { return };
        let last = spans.iter().map(|span| span.1).max().unwrap_or(first);
        if first == last {
            return;
        }
        if last < at {
            self.before.push((at, first, last));
        } else if first > at {
            self.after.push((at, first, last));
        }
    }

    /// The groups from the outermost on, and whether their sums come after them.
    fn groups(self) -> (Vec<(u32, u32)>, bool) {
        let is_after = self.before.len() >= self.after.len();
        let mut sums = if is_after { self.before } else { self.after };
        // Sums of sums have what these are made of in their group too.
        sums.sort_by_key(|(at, ..)| if is_after { *at } else { u32::MAX - at });
        let mut groups: Vec<(u32, (u32, u32))> = Vec::new();
        for (at, first, last) in sums {
            let inner = groups.iter().filter(|(sum, _)| (first..=last).contains(sum));
            let own = inner.fold((first, last), |own, (_, inner)| (own.0.min(inner.0), own.1.max(inner.1)));
            let own = if is_after { (own.0, at - 1) } else { (at + 1, own.1) };
            let crosses = |other: (u32, u32)| {
                own.0 <= other.1
                    && other.0 <= own.1
                    && !(own.0 <= other.0 && own.1 >= other.1 || other.0 <= own.0 && other.1 >= own.1)
            };
            if !groups.iter().any(|(_, other)| *other == own || crosses(*other)) {
                groups.push((at, own));
            }
        }
        let mut groups: Vec<(u32, u32)> = groups.into_iter().map(|(_, group)| group).collect();
        groups.sort_by_key(|(first, last)| (std::cmp::Reverse(last - first), *first));
        (groups, is_after)
    }
}

impl Workbook {
    fn axis_mut(&mut self, id: SheetId, is_rows: bool) -> Result<(&mut Axis, bool, u32)> {
        self.allowed(id, |protection| if is_rows { protection.format_rows } else { protection.format_columns })?;
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        Ok(if is_rows {
            (Arc::make_mut(&mut sheet.rows), sheet.summary_below, MAX_ROWS)
        } else {
            (Arc::make_mut(&mut sheet.columns), sheet.summary_right, MAX_COLUMNS)
        })
    }

    /// Puts rows or columns in a group, or takes them out of their innermost one.
    pub fn group(&mut self, id: SheetId, is_rows: bool, first: u32, last: u32, is_grouped: bool) -> Result {
        let (axis, _, _) = self.axis_mut(id, is_rows)?;
        let levels = axis.spans_in(first, last).map(|(_, _, entry)| entry.outline_level);
        let highest = levels.max().unwrap_or(0);
        if is_grouped && highest >= 7 || !is_grouped && highest == 0 {
            return Err(EditError::NoData);
        }
        axis.change(first, last, |entry| {
            if is_grouped {
                entry.outline_level += 1;
            } else {
                entry.outline_level = entry.outline_level.saturating_sub(1);
                if entry.outline_level == 0 {
                    entry.is_hidden = false;
                }
            }
        });
        Ok(())
    }

    /// Opens or closes a group by its button.
    pub fn set_group_collapsed(&mut self, id: SheetId, is_rows: bool, group: Group, is_collapsed: bool) -> Result {
        let (axis, is_after, _) = self.axis_mut(id, is_rows)?;
        axis.change(group.summary, group.summary, |entry| entry.is_collapsed = is_collapsed);
        if is_collapsed {
            axis.change(group.first, group.last, |entry| entry.is_hidden = true);
            return Ok(());
        }
        // Groups inside of it that are closed stay so.
        let closed: Vec<Group> = axis
            .groups(group.first, group.last, is_after)
            .into_iter()
            .filter(|inner| inner.level > group.level && inner.first >= group.first && inner.last <= group.last)
            .filter(|inner| axis.get(inner.summary).is_collapsed)
            .collect();
        axis.change(group.first, group.last, |entry| entry.is_hidden = false);
        for inner in closed {
            axis.change(inner.first, inner.last, |entry| entry.is_hidden = true);
        }
        Ok(())
    }

    /// Shows the groups down to a level: 1 shows none of them.
    pub fn show_outline_level(&mut self, id: SheetId, is_rows: bool, level: u8) -> Result {
        let (axis, is_after, limit) = self.axis_mut(id, is_rows)?;
        for group in axis.groups(0, limit - 1, is_after) {
            axis.change(group.summary, group.summary, |entry| entry.is_collapsed = group.level == level);
        }
        let spans: Vec<_> = axis.spans().map(|(first, last, entry)| (first, last, entry.outline_level)).collect();
        for (first, last, own) in spans.into_iter().filter(|(_, _, own)| *own > 0) {
            axis.change(first, last, |entry| entry.is_hidden = own >= level);
        }
        Ok(())
    }

    /// Groups the rows and columns that formulas sum up, in place of all groups that are there.
    /// Where the sums are, above or below and left or right, is as the formulas have it.
    pub fn auto_outline(&mut self, id: SheetId, area: RangeRef) -> Result {
        let sheet = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        let mut found = [Sums::default(), Sums::default()];
        sheet.cells.for_each_formula(area, |cell, formula| {
            let mut spans: [Vec<(u32, u32)>; 2] = Default::default();
            formula.expression_at(cell).for_each_reference(&mut |reference| {
                let Some((_, range)) = self.range_of(reference, id).filter(|(home, _)| *home == id) else { return };
                if (range.start.column..=range.end.column).contains(&cell.column) {
                    spans[0].push((range.start.row, range.end.row));
                }
                if (range.start.row..=range.end.row).contains(&cell.row) {
                    spans[1].push((range.start.column, range.end.column));
                }
            });
            for ((found, spans), at) in found.iter_mut().zip(spans).zip([cell.row, cell.column]) {
                found.add(at, &spans);
            }
        });
        let groups = found.map(Sums::groups);
        if groups.iter().all(|(groups, _)| groups.is_empty()) {
            return Err(EditError::NoData);
        }
        self.clear_outline(id)?;
        for ((groups, is_after), is_rows) in groups.into_iter().zip([true, false]) {
            let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
            if !groups.is_empty() {
                *(if is_rows { &mut sheet.summary_below } else { &mut sheet.summary_right }) = is_after;
            }
            for (first, last) in groups {
                // More than seven levels are not possible; the innermost ones are left out.
                let _ = self.group(id, is_rows, first, last, true);
            }
        }
        Ok(())
    }

    /// Takes all groups away.
    pub fn clear_outline(&mut self, id: SheetId) -> Result {
        for is_rows in [true, false] {
            let (axis, _, _) = self.axis_mut(id, is_rows)?;
            let spans: Vec<_> = axis.spans().map(|(first, last, entry)| (first, last, *entry)).collect();
            for (first, last, entry) in spans.into_iter().filter(|(_, _, entry)| entry.outline_level > 0 || entry.is_collapsed) {
                axis.change(first, last, |known| {
                    known.is_hidden &= entry.outline_level == 0;
                    known.outline_level = 0;
                    known.is_collapsed = false;
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;

    #[test]
    fn formulas_make_groups() {
        let mut document = document(&[
            ("B2", "1"),
            ("C2", "2"),
            ("D2", "=SUM(B2:C2)"),
            ("B3", "1"),
            ("B4", "=SUM(B2:B3)"),
            ("B5", "5"),
            ("B6", "6"),
            ("B7", "=B5+B6"),
            ("B8", "=B4+B7"),
        ]);
        let sheet = document.workbook().active_sheet;
        document.edit("", |workbook| workbook.auto_outline(sheet, super::RangeRef::ALL)).unwrap();
        let sheet = document.workbook().sheet(sheet).unwrap();
        let rows: Vec<_> = sheet.rows.groups(0, 20, true).iter().map(|own| (own.first, own.last, own.level)).collect();
        assert_eq!(rows, [(1, 6, 1), (1, 2, 2), (4, 5, 2)]);
        let columns: Vec<_> = sheet.columns.groups(0, 20, true).iter().map(|own| (own.first, own.last)).collect();
        assert_eq!(columns, [(1, 2)]);
    }

    #[test]
    fn groups_open_and_close() {
        let mut document = document(&[]);
        let sheet = document.workbook().active_sheet;
        document
            .edit("", |workbook| {
                workbook.group(sheet, true, 1, 8, true)?;
                workbook.group(sheet, true, 2, 4, true)
            })
            .unwrap();
        let rows = |document: &super::super::Document| document.workbook().sheet(sheet).unwrap().rows.clone();
        let groups = rows(&document).groups(0, 20, true);
        assert_eq!(
            groups.iter().map(|group| (group.first, group.last, group.level, group.summary)).collect::<Vec<_>>(),
            [(1, 8, 1, 9), (2, 4, 2, 5)]
        );
        document.edit("", |workbook| workbook.set_group_collapsed(sheet, true, groups[1], true)).unwrap();
        document.edit("", |workbook| workbook.set_group_collapsed(sheet, true, groups[0], true)).unwrap();
        let hidden =
            |document: &super::super::Document| (0..10).filter(|row| rows(document).get(*row).is_hidden).collect::<Vec<_>>();
        assert_eq!(hidden(&document), [1, 2, 3, 4, 5, 6, 7, 8]);
        document.edit("", |workbook| workbook.set_group_collapsed(sheet, true, groups[0], false)).unwrap();
        assert_eq!(hidden(&document), [2, 3, 4]);
        document.edit("", |workbook| workbook.show_outline_level(sheet, true, 3)).unwrap();
        assert!(hidden(&document).is_empty());
        document.edit("", |workbook| workbook.show_outline_level(sheet, true, 1)).unwrap();
        assert_eq!(hidden(&document).len(), 8);
        document.edit("", |workbook| workbook.clear_outline(sheet)).unwrap();
        assert_eq!((hidden(&document).len(), rows(&document).outline_depth()), (0, 0));
    }
}
