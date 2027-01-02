//! Questions about cells, rows and columns.

use super::super::SpreadsheetEditor;
use super::Question;
use crate::editor::run::lines_of;
use crate::forms::{is_on, text_of, value_of, Form, Number};
use crate::grid::rows_of;
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::edit::{CellKind, FillMode, PasteOperation, PasteOptions, PasteWhat, Shift, ValueKinds};
use ferroui_spreadsheet_core::{EditError, Visibility};
use std::rc::Rc;

const PASTES: [(&str, PasteWhat); 11] = [
    ("All", PasteWhat::All),
    ("Formulas", PasteWhat::Formulas),
    ("Values", PasteWhat::Values),
    ("Formats", PasteWhat::Formats),
    ("Comments and notes", PasteWhat::Comments),
    ("Validation", PasteWhat::Validations),
    ("All except borders", PasteWhat::AllExceptBorders),
    ("Column widths", PasteWhat::ColumnWidths),
    ("Formulas and number formats", PasteWhat::FormulasAndNumberFormats),
    ("Values and number formats", PasteWhat::ValuesAndNumberFormats),
    ("Values and source formatting", PasteWhat::ValuesAndFormats),
];

const OPERATIONS: [(&str, PasteOperation); 5] = [
    ("None", PasteOperation::None),
    ("Add", PasteOperation::Add),
    ("Subtract", PasteOperation::Subtract),
    ("Multiply", PasteOperation::Multiply),
    ("Divide", PasteOperation::Divide),
];

/// The kinds of Go To Special in the order of the dialog.
const KINDS: [&str; 10] = [
    "Notes",
    "Constants",
    "Formulas",
    "Blanks",
    "Current region",
    "Precedents",
    "Dependents",
    "Visible cells only",
    "Conditional formats",
    "Data validation",
];

/// The widest column and the highest row.
const MOST_WIDTH: f64 = 255.0;
const MOST_HEIGHT: f64 = 409.5;

impl SpreadsheetEditor {
    /// Asks what of the copied cells is pasted, and how.
    pub fn show_paste_special(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let Some(copied) = session.copied_cells() else {
            // What another application has copied is a text.
            return self.paste(PasteOptions::default());
        };
        let form = Form::new();
        let (left, right) = (form.part(), form.part());
        left.heading("Paste");
        let what = left.radio(&PASTES.map(|(name, _)| name), 0);
        right.heading("Operation");
        let operation = right.radio(&OPERATIONS.map(|(name, _)| name), 0);
        right.heading("Options");
        let skip = right.check("Skip blanks", false);
        let transpose = right.check("Transpose", false);
        form.beside(&[&left, &right]);
        let first = what.buttons().first().cloned();
        let read = Rc::new(move |is_link: bool| PasteOptions {
            what: if is_link { PasteWhat::Links } else { PASTES[what.index()].1 },
            operation: if is_link { PasteOperation::None } else { OPERATIONS[operation.index()].1 },
            skip_blanks: is_on(&skip),
            transpose: is_on(&transpose),
            column_widths: false,
        });
        let links = Rc::clone(&read);
        let mut question = Question::new("Paste Special", form).answer("OK", move |this| {
            this.close_dialog();
            this.paste(read(false))
        });
        // Cells that were cut are gone when they are pasted, so nothing can refer to them.
        if !copied.clip.is_cut {
            question = question.answer("Paste Link", move |this| {
                this.close_dialog();
                this.paste(links(true))
            });
        }
        if let Some(first) = first {
            question = question.first(&first);
        }
        self.ask(question)
    }

    /// Asks which way the cells go when some are inserted or deleted.
    pub fn show_insert_cells(&self, is_deleted: bool) -> bool {
        let Some((session, _, ranges)) = self.target() else {
            return false;
        };
        let copied = session.copied_cells().filter(|_| !is_deleted);
        let form = Form::new();
        let names = if is_deleted {
            ["Shift cells left", "Shift cells up", "Entire row", "Entire column"]
        } else {
            ["Shift cells right", "Shift cells down", "Entire row", "Entire column"]
        };
        // Wide ranges go up or down, and high ones to the side.
        let last = ranges.last().copied().unwrap_or(RangeRef::cell(session.active_cell()));
        let usual = usize::from(last.column_count() >= last.row_count());
        let choice = form.radio(&names, usual);
        let first = choice.buttons().get(usual).cloned();
        let title = match (is_deleted, copied.is_some()) {
            (true, _) => "Delete",
            (false, true) => "Insert Paste",
            (false, false) => "Insert",
        };
        let mut question = Question::new(title, form).answer("OK", move |this| {
            let shift = [Shift::Horizontal, Shift::Vertical, Shift::Rows, Shift::Columns][choice.index()];
            this.close_dialog();
            if is_deleted || copied.is_none() {
                return this.edit(if is_deleted { "Delete Cells" } else { "Insert Cells" }, true, |workbook, sheet, ranges| {
                    for range in in_reverse(ranges, shift) {
                        if is_deleted {
                            workbook.delete_cells(sheet, range, shift)?;
                        } else {
                            workbook.insert_cells(sheet, range, shift)?;
                        }
                    }
                    Ok(())
                });
            }
            this.insert_copied(shift)
        });
        if let Some(first) = first {
            question = question.first(&first);
        }
        self.ask(question)
    }

    /// Makes room for the copied cells at the active cell, and pastes them there.
    fn insert_copied(&self, shift: Shift) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let Some(copied) = session.copied_cells() else {
            return false;
        };
        let (sheet, at) = (session.active_sheet(), session.active_cell());
        let size = copied.clip.size();
        let Some(end) = at.offset(i64::from(size.0) - 1, i64::from(size.1) - 1) else {
            session.report(&EditError::OutOfSpace);
            return false;
        };
        let room = RangeRef { start: at, end };
        let pasted = session.edit("Insert Copied Cells", Some(rows_of(&[room])), |workbook| {
            workbook.insert_cells(sheet, room, shift)?;
            if !copied.clip.is_cut {
                return workbook.paste(sheet, room, &copied.clip, PasteOptions::default());
            }
            // Cells that were cut move here, and the others close the gap they leave.
            let &[source] = copied.ranges.as_slice() else {
                return Err(EditError::SeveralRanges);
            };
            let is_same = copied.sheet == sheet;
            let moved = if is_same { after_insertion(source, room, shift) } else { Some(source) };
            let source = moved.ok_or(EditError::Overlap)?;
            let pasted = workbook.move_cells(copied.sheet, source, sheet, at)?;
            workbook.delete_cells(copied.sheet, source, shift)?;
            Ok(if is_same { after_deletion(pasted, source, shift) } else { pasted })
        });
        if let Some(range) = pasted {
            if copied.clip.is_cut {
                session.set_copied_cells(None);
            }
            session.select(&[range], range.start);
        }
        pasted.is_some()
    }

    pub fn show_row_height(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let row = session.active_cell().row;
        let Some(height) = session.read_sheet(|_, sheet| sheet.rows.size(row)) else {
            return false;
        };
        let form = Form::new();
        let input = form.number("Row height", Number { minimum: 0.0, maximum: MOST_HEIGHT, step: 1.0, format: "0.##" }, height);
        self.ask(Question::new("Row Height", form).first(&input).answer("OK", move |this| {
            let height = value_of(&input, height);
            this.change_lines("Row Height", true, |entry| {
                // A row without height is a hidden one.
                entry.is_hidden = height <= 0.0;
                if height > 0.0 {
                    (entry.size, entry.is_custom_size) = (Some(height), true);
                }
            });
            true
        }))
    }

    /// Asks for the width of the selected columns, or of all columns without one of their own.
    pub fn show_column_width(&self, is_default: bool) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let column = session.active_cell().column;
        let width =
            session.read_sheet(|_, sheet| if is_default { sheet.columns.default_size } else { sheet.columns.size(column) });
        let Some(width) = width else { return false };
        let form = Form::new();
        let name = if is_default { "Standard column width" } else { "Column width" };
        let input = form.number(name, Number { minimum: 0.0, maximum: MOST_WIDTH, step: 1.0, format: "0.##" }, width);
        self.ask(Question::new(if is_default { "Standard Width" } else { "Column Width" }, form).first(&input).answer(
            "OK",
            move |this| {
                let width = value_of(&input, width);
                if is_default {
                    this.edit("Standard Width", false, |workbook, sheet, _| {
                        let sheet = workbook.sheet_mut(sheet).ok_or(EditError::NoData)?;
                        std::sync::Arc::make_mut(&mut sheet.columns).default_size = width.max(0.1);
                        Ok(())
                    });
                } else {
                    this.change_lines("Column Width", false, |entry| {
                        entry.is_hidden = width <= 0.0;
                        if width > 0.0 {
                            (entry.size, entry.is_custom_size) = (Some(width), true);
                        }
                    });
                }
                true
            },
        ))
    }

    /// Asks what of the selected cells is copied to the other selected worksheets.
    pub fn show_fill_across(&self) -> bool {
        let Some((_, _, ranges)) = self.target() else {
            return false;
        };
        let form = Form::new();
        form.heading("Fill");
        let what = form.radio(&["All", "Contents", "Formats"], 0);
        self.ask(Question::new("Fill Across Worksheets", form).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let what = [PasteWhat::All, PasteWhat::Formulas, PasteWhat::Formats][what.index().min(2)];
            let rows = Some(crate::grid::rows_of(&ranges));
            session.edit("Fill Across Worksheets", rows, |workbook| workbook.fill_across_sheets(&ranges, what)).is_some()
        }))
    }

    /// Asks for a series that fills the selected cells from their first ones.
    pub fn show_series(&self) -> bool {
        let Some((session, _, ranges)) = self.target() else {
            return false;
        };
        let Some(range) = ranges.last().copied() else {
            return false;
        };
        let form = Form::new();
        let (left, right) = (form.part(), form.part());
        left.heading("Series in");
        let way = left.radio(&["Rows", "Columns"], usize::from(range.row_count() >= range.column_count()));
        left.heading("Type");
        let kind = left.radio(&["Linear", "Growth", "Date", "AutoFill"], 0);
        right.heading("Date unit");
        let unit = right.radio(&["Day", "Weekday", "Month", "Year"], 0);
        unit.buttons().iter().for_each(|button| button.set_is_enabled(false));
        let units = unit.clone();
        kind.changed(move |kind| units.buttons().iter().for_each(|button| button.set_is_enabled(kind == 2)));
        form.beside(&[&left, &right]);
        let step = form.number("Step value", Number::ANY, 1.0);
        let stop = form.text("Stop value", "");
        drop(session);
        self.ask(Question::new("Series", form).first(&step).answer("OK", move |this| {
            let mode = match (kind.index(), unit.index()) {
                (0, _) => FillMode::Series,
                (1, _) => FillMode::Growth,
                (2, 0) => FillMode::Days,
                (2, 1) => FillMode::Weekdays,
                (2, 2) => FillMode::Months,
                (2, _) => FillMode::Years,
                _ => FillMode::Auto,
            };
            let text = text_of(&stop);
            let end = text.trim().parse().ok();
            if end.is_none() && !text.trim().is_empty() {
                this.tell("Series", "The stop value is not a number.");
                return false;
            }
            let (by_columns, step) = (way.index() == 1, value_of(&step, 1.0));
            this.edit("Series", false, |workbook, sheet, _| workbook.fill_series(sheet, range, by_columns, mode, step, end))
        }))
    }

    /// Asks where to go: a reference or a name.
    pub fn show_go_to(&self) -> bool {
        let form = Form::new();
        let names = self.listed_names();
        if !names.is_empty() {
            form.note("Go to:");
            let list = form.list(&names, None, 180.0);
            let input = form.text("Reference", "");
            let (weak, target) = (list.downgrade(), input.clone());
            list.selection_changed(move |_, _| {
                let chosen = weak.upgrade().and_then(|list| crate::forms::chosen(&list));
                if let Some(name) = chosen.and_then(|index| names.get(index)) {
                    target.set_text(Some(name));
                }
            });
            return self.ask_where(form, input);
        }
        let input = form.text("Reference", "");
        self.ask_where(form, input)
    }

    fn ask_where(&self, form: Form, input: ferroui_base::Ref<ferroui_controls::TextBox>) -> bool {
        let question = Question::new("Go To", form)
            .first(&input)
            .answer("OK", move |this| {
                let text = text_of(&input);
                if this.go_to_place(text.trim()) {
                    return true;
                }
                this.tell("Go To", "The reference is not valid.");
                false
            })
            .answer("Special…", |this| {
                this.show_special();
                false
            });
        self.ask(question)
    }

    /// Selects the cells that a text names, on the worksheet where they are.
    pub fn go_to_place(&self, text: &str) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let Some((sheet, range)) = session.range_named(text) else {
            return false;
        };
        let is_visible =
            session.read_workbook(|workbook| workbook.sheet(sheet).is_some_and(|sheet| sheet.visibility == Visibility::Visible));
        if !is_visible {
            return false;
        }
        session.activate(sheet);
        session.select(&[range], range.start);
        self.grid().show_range(range);
        self.focus_cells();
        true
    }

    /// Asks for a kind of cells, and selects them.
    pub fn show_special(&self) -> bool {
        let form = Form::new();
        let (left, right) = (form.part(), form.part());
        let kind = left.radio(&KINDS, 0);
        right.heading("Formulas and constants with");
        let kinds = ["Numbers", "Text", "Logicals", "Errors"].map(|name| right.check(name, true));
        let first = kind.buttons().first().cloned();
        let values = kinds.clone();
        values.iter().for_each(|check| check.set_is_enabled(false));
        kind.changed(move |kind| values.iter().for_each(|check| check.set_is_enabled(matches!(kind, 1 | 2))));
        form.beside(&[&left, &right]);
        let mut question = Question::new("Go To Special", form).answer("OK", move |this| {
            use crate::commands::EditorCommand as C;
            let [numbers, texts, booleans, errors] = kinds.each_ref().map(|check| is_on(check));
            let values = ValueKinds { numbers, texts, booleans, errors };
            let kind = match kind.index() {
                0 => CellKind::Comments,
                1 => CellKind::Constants(values),
                2 => CellKind::Formulas(values),
                3 => CellKind::Blanks,
                index @ 4..=6 => {
                    this.close_dialog();
                    this.run([C::SelectCurrentRegion, C::SelectPrecedents, C::SelectDependents][index - 4]);
                    return false;
                }
                7 => CellKind::Visible,
                8 => CellKind::ConditionalFormats,
                _ => CellKind::Validations,
            };
            this.close_dialog();
            if !this.select_like(kind) {
                this.tell("Go To Special", "No cells were found.");
            }
            false
        });
        if let Some(first) = first {
            question = question.first(&first);
        }
        self.ask(question)
    }

    /// Asks whether the rows or the columns of the selected cells become a group, or leave one.
    pub fn show_group(&self, is_grouped: bool) -> bool {
        let form = Form::new();
        let way = form.radio(&["Rows", "Columns"], 0);
        let first = way.buttons()[0].clone();
        let title = if is_grouped { "Group" } else { "Ungroup" };
        self.ask(Question::new(title, form).first(&first).answer("OK", move |this| {
            this.close_dialog();
            this.group_lines(way.index() == 0, is_grouped)
        }))
    }
}

/// The rows and the columns that are in the way when cells of `room` shift others.
fn is_in_lane(range: RangeRef, room: RangeRef, shift: Shift) -> (bool, bool) {
    let overlaps = |first: (u32, u32), second: (u32, u32)| first.0 <= second.1 && second.0 <= first.1;
    let holds = |outer: (u32, u32), inner: (u32, u32)| outer.0 <= inner.0 && inner.1 <= outer.1;
    let rows = |range: RangeRef| (range.start.row, range.end.row);
    let columns = |range: RangeRef| (range.start.column, range.end.column);
    match shift {
        Shift::Rows | Shift::Columns => (true, true),
        Shift::Vertical => (overlaps(columns(range), columns(room)), holds(columns(room), columns(range))),
        Shift::Horizontal => (overlaps(rows(range), rows(room)), holds(rows(room), rows(range))),
    }
}

fn is_down(shift: Shift) -> bool {
    matches!(shift, Shift::Rows | Shift::Vertical)
}

/// Where a range is after cells were inserted; `None` where only a part of it moves.
fn after_insertion(range: RangeRef, room: RangeRef, shift: Shift) -> Option<RangeRef> {
    let (touches, fits) = is_in_lane(range, room, shift);
    let (first, last, at, by) = if is_down(shift) {
        (range.start.row, range.end.row, room.start.row, room.row_count())
    } else {
        (range.start.column, range.end.column, room.start.column, room.column_count())
    };
    if !touches || last < at {
        return Some(range);
    }
    if !fits || first < at {
        return None;
    }
    let (rows, columns) = if is_down(shift) { (i64::from(by), 0) } else { (0, i64::from(by)) };
    Some(RangeRef { start: range.start.offset(rows, columns)?, end: range.end.offset(rows, columns)? })
}

/// Where a range is after cells were deleted that are not in it.
fn after_deletion(range: RangeRef, gone: RangeRef, shift: Shift) -> RangeRef {
    let is_before = if is_down(shift) { gone.end.row < range.start.row } else { gone.end.column < range.start.column };
    if !is_before || !is_in_lane(range, gone, shift).1 {
        return range;
    }
    let (rows, columns) = if is_down(shift) { (-i64::from(gone.row_count()), 0) } else { (0, -i64::from(gone.column_count())) };
    let moved = range.start.offset(rows, columns).zip(range.end.offset(rows, columns));
    moved.map_or(range, |(start, end)| RangeRef { start, end })
}

/// The ranges from the last to the first, so that what one moves does not move the next. Ranges of
/// whole lines become lines, each once.
fn in_reverse(ranges: &[RangeRef], shift: Shift) -> Vec<RangeRef> {
    match shift {
        Shift::Rows | Shift::Columns => {
            let is_rows = shift == Shift::Rows;
            let whole = |(first, last): (u32, u32)| {
                if is_rows {
                    RangeRef::new(CellRef::new(first, 0), CellRef::new(last, 0))
                } else {
                    RangeRef::new(CellRef::new(0, first), CellRef::new(0, last))
                }
            };
            lines_of(ranges, is_rows).into_iter().map(whole).collect()
        }
        Shift::Vertical | Shift::Horizontal => {
            let mut ranges = ranges.to_vec();
            ranges.sort_by_key(|range| std::cmp::Reverse((range.start.row, range.start.column)));
            ranges
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(text: &str) -> RangeRef {
        text.parse().unwrap()
    }

    #[test]
    fn cut_cells_are_found_after_room_was_made() {
        assert_eq!(after_insertion(range("A5:B6"), range("A2:B3"), Shift::Vertical), Some(range("A7:B8")));
        assert_eq!(after_insertion(range("A1:B1"), range("A2:B2"), Shift::Vertical), Some(range("A1:B1")));
        assert_eq!(after_insertion(range("A1:B3"), range("A2:B4"), Shift::Vertical), None);
        assert_eq!(after_insertion(range("D5"), range("A2:B3"), Shift::Vertical), Some(range("D5")));
        assert_eq!(after_insertion(range("D5"), range("A2:B3"), Shift::Rows), Some(range("D7")));
        assert_eq!(after_deletion(range("A9:B10"), range("A1:B2"), Shift::Vertical), range("A7:B8"));
        assert_eq!(after_deletion(range("A1:B2"), range("A9:B10"), Shift::Vertical), range("A1:B2"));
    }

    #[test]
    fn lines_are_shifted_once() {
        let rows = in_reverse(&[range("B2:C3"), range("E3:E4"), range("A9")], Shift::Rows);
        assert_eq!(rows, [range("A9"), range("A2:A4")]);
        assert_eq!(in_reverse(&[range("A1"), range("C3")], Shift::Vertical), [range("C3"), range("A1")]);
    }
}
