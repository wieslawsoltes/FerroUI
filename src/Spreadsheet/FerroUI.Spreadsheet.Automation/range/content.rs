//! What cells hold: values, formulas and texts.

use super::{undefined, Range};
use crate::excel::failed;
use crate::{reference, values};
use ferroui_spreadsheet_core::calc::{can_be_array, legacy_form};
use ferroui_spreadsheet_core::edit::{Clear, Entry, Written};
use ferroui_spreadsheet_core::{CellRef, CellValue, ErrorKind, Formula, FormulaKind, RangeRef, ValueView, Workbook, Worksheet};
use ferroui_visualbasic_runtime::{Array, Call, ClassBuilder, Fault, Machine, Outcome, Value};
use std::sync::Arc;

/// The most cells whose values are given at once.
const MOST_VALUES: u64 = 1 << 24;

/// Which notation the formulas of a range are in, and how they fill cells.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Notation {
    is_r1c1: bool,
    /// Whether an array fills more cells than its own: `Formula2`.
    is_dynamic: bool,
}

const A1: Notation = Notation { is_r1c1: false, is_dynamic: false };
const R1C1: Notation = Notation { is_r1c1: true, is_dynamic: false };
const DYNAMIC_A1: Notation = Notation { is_r1c1: false, is_dynamic: true };
const DYNAMIC_R1C1: Notation = Notation { is_r1c1: true, is_dynamic: true };

/// The text of the formula of a cell.
fn formula_of(workbook: &Workbook, formula: &Formula, cell: CellRef, notation: Notation) -> String {
    if let Some(expression) = workbook.with_link_names(&formula.expression) {
        return shown_formula(&Formula { expression, ..formula.clone() }, cell, notation);
    }
    shown_formula(formula, cell, notation)
}

fn shown_formula(formula: &Formula, cell: CellRef, notation: Notation) -> String {
    let expression = formula.at(cell);
    let expression = if notation.is_dynamic { expression } else { legacy_form(&expression).unwrap_or(expression) };
    match notation.is_r1c1 {
        true => format!("={}", expression.to_r1c1(cell)),
        false if notation.is_dynamic => format!("={}", formula.text(cell)),
        false => format!("={}", formula.with_spacing(expression.to_string())),
    }
}

/// A constant as the text of a formula: a date is its number.
fn constant_text(value: &CellValue) -> Value {
    match value {
        CellValue::Empty => Value::text(""),
        CellValue::Number(number) => Value::Double(*number).to_text().map_or(Value::Empty, Value::String),
        other => Value::text(other.to_string()),
    }
}

impl Range {
    /// The values of the cells: one, or an array for the first area.
    fn gather(
        &self,
        machine: &mut Machine,
        needs_results: bool,
        mut value: impl FnMut(&Workbook, &Worksheet, CellRef) -> Value,
    ) -> Outcome {
        let range = self.first()?;
        if range.cell_count() > MOST_VALUES {
            return Err(Fault::error(7));
        }
        let sheet = self.sheet;
        let read = |workbook: &Workbook| {
            let own = workbook.sheet(sheet).ok_or_else(|| Fault::error(424))?;
            if range.is_single_cell() {
                return Ok(value(workbook, own, range.start));
            }
            let (rows, columns) = (range.row_count() as usize, range.column_count() as usize);
            let at = |row: usize, column: usize| CellRef::new(range.start.row + row as u32, range.start.column + column as u32);
            Ok(Value::Array(Array::table(rows, columns, |row, column| value(workbook, own, at(row, column))).into()))
        };
        // Cells without a formula have their value, whatever has to be calculated.
        let is_plain = !needs_results
            || range.cell_count() <= 64
                && self.read_sheet(|_, own| {
                    range.cells().all(|cell| own.cells.formula(cell).is_none() && own.spill_at(cell).is_none())
                })?;
        if is_plain {
            self.excel.read(&self.book, read)?
        } else {
            self.excel.settled(machine, &self.book, read)?
        }
    }

    pub(crate) fn value(&self, machine: &mut Machine) -> Outcome {
        self.gather(machine, true, |workbook, sheet, cell| {
            let view = sheet.cells.view(cell);
            match view.value {
                ValueView::Number(_) => {
                    values::typed_value(view.value, workbook.styles.number_format(sheet.style(cell)), workbook.dates)
                }
                other => values::raw_value(other),
            }
        })
    }

    fn value2(&self, machine: &mut Machine) -> Outcome {
        self.gather(machine, true, |_, sheet, cell| values::raw_value(sheet.cells.view(cell).value))
    }

    fn formula(&self, machine: &mut Machine, notation: Notation) -> Outcome {
        self.gather(machine, false, |workbook, sheet, cell| match sheet.cells.formula(cell) {
            Some(formula) => Value::text(formula_of(workbook, formula, cell, notation)),
            None => match sheet.spill_at(cell).and_then(|(anchor, _)| sheet.cells.formula(anchor).map(|own| (own, anchor))) {
                Some((formula, anchor)) if matches!(formula.kind, FormulaKind::Array(_)) => {
                    Value::text(formula_of(workbook, formula, anchor, notation))
                }
                _ => constant_text(&sheet.cells.value(cell)),
            },
        })
    }

    /// Writes a value, or an array of them, into all areas.
    pub(crate) fn write(&self, machine: &mut Machine, value: &Value) -> Outcome<()> {
        self.write_as(machine, value, A1)
    }

    fn write_as(&self, machine: &mut Machine, value: &Value, notation: Notation) -> Outcome<()> {
        let value = match value {
            Value::Object(Some(_)) => &machine.plain(value)?,
            other => other,
        };
        let (areas, sheet, now) = (self.areas()?, self.sheet, self.excel.now());
        self.excel.unmark();
        let to_a1 = |written: Written, cell: CellRef| match written {
            Written::Typed(text) if notation.is_r1c1 => Written::Typed(reference::formula_text(&text, cell, true).into()),
            other => other,
        };
        for &area in &areas {
            let area = self.within_reach(area, value)?;
            let cell_at = |row: u32, column: u32| CellRef::new(area.start.row + row, area.start.column + column);
            self.excel.write(&self.book, |workbook| {
                let dates = workbook.dates;
                match value {
                    Value::Array(array) => {
                        let (rows, columns) = values::table_size(array);
                        // One row goes into each row, and one column into each column.
                        workbook.write_cells(sheet, area, now, |row, column| {
                            let from = (if rows == 1 { 0 } else { row }, if columns == 1 { 0 } else { column });
                            if from.0 >= rows || from.1 >= columns {
                                return Written::Value(ErrorKind::NotAvailable.into());
                            }
                            let value = values::table_value(array, rows, from.0, from.1).unwrap_or_default();
                            to_a1(values::written(&value, dates), cell_at(row, column))
                        })?;
                    }
                    other => match to_a1(values::written(other, dates), area.start) {
                        // The formula is for the first cell, and moves with the others.
                        Written::Typed(text) if text.trim_start().starts_with('=') && !area.is_single_cell() => {
                            workbook.enter(sheet, &[area], area.start, Entry { text: &text, now })?;
                        }
                        written => workbook.write_cells(sheet, area, now, |_, _| written.clone())?,
                    },
                }
                if !notation.is_dynamic {
                    make_single(workbook, sheet, area);
                }
                Ok(())
            })?;
        }
        self.note_change(machine)
    }

    /// The cells of whole columns that a value is written into: with an array only as many as it has.
    fn within_reach(&self, area: RangeRef, value: &Value) -> Outcome<RangeRef> {
        if area.cell_count() <= 4_000_000 {
            return Ok(area);
        }
        match value {
            Value::Empty => self.read_sheet(|_, sheet| sheet.cells.used_range_in(area).unwrap_or(RangeRef::cell(area.start))),
            _ => Err(failed("This would fill too many cells at once.")),
        }
    }

    /// Raises the event for changed cells.
    pub(crate) fn note_change(&self, machine: &mut Machine) -> Outcome<()> {
        let value = [ferroui_visualbasic_runtime::Object::new(self.clone()).into()];
        self.excel.raise_for_sheet(machine, (&self.book, self.sheet), "Change", &value);
        Ok(())
    }

    fn clear(&self, machine: &mut Machine, what: Clear) -> Outcome {
        let (areas, sheet) = (self.areas()?, self.sheet);
        self.excel.change(&self.book, |workbook| workbook.clear(sheet, &areas, what))?;
        if what.contents {
            self.note_change(machine)?;
        }
        Ok(Value::TRUE)
    }

    /// Whether all cells have the same, with the cells that are used in large areas.
    pub(crate) fn uniform<T: PartialEq>(&self, mut read: impl FnMut(&Workbook, &Worksheet, CellRef) -> T) -> Outcome<Option<T>> {
        let areas = self.areas()?;
        self.read_sheet(|workbook, sheet| {
            let mut found: Option<T> = None;
            for area in areas {
                // Beyond the used cells all are alike.
                let area = if area.cell_count() > 100_000 {
                    let used = sheet.cells.formatted_range().and_then(|used| used.intersection(&area));
                    used.map_or(RangeRef::cell(area.start), |used| used.union(&RangeRef::cell(area.start)))
                } else {
                    area
                };
                for cell in area.cells() {
                    let value = read(workbook, sheet, cell);
                    match &found {
                        Some(known) if *known != value => return None,
                        Some(_) => {}
                        None => found = Some(value),
                    }
                }
            }
            found
        })
    }
}

/// Formulas that could fill other cells give one value, as with the versions of Excel that `Formula`
/// is from.
fn make_single(workbook: &mut Workbook, id: ferroui_spreadsheet_core::SheetId, area: RangeRef) {
    let Some(sheet) = workbook.sheet(id) else { return };
    let mut found = Vec::new();
    sheet.cells.for_each_formula(area, |cell, formula| {
        if formula.kind == FormulaKind::Dynamic && can_be_array(&formula.expression) {
            found.push((cell, formula.clone()));
        }
    });
    if found.is_empty() {
        return;
    }
    let Some(sheet) = workbook.sheet_mut(id) else { return };
    let mut last: Option<(Arc<Formula>, Arc<Formula>)> = None;
    for (cell, formula) in found {
        let single = match &last {
            Some((own, single)) if Arc::ptr_eq(own, &formula) => single.clone(),
            _ => Arc::new(Formula { kind: FormulaKind::Single, ..Formula::clone(&formula) }),
        };
        sheet.cells.set_formula(cell, Some(single.clone()));
        last = Some((formula, single));
    }
}

fn add_formula(class: &mut ClassBuilder<'_, Range>) {
    class
        .get("Formula As Variant", |call, this| this.formula(call.machine, A1))
        .set("Formula(Value)", |call, this| set_formula(call, this, A1))
        .get("FormulaR1C1 As Variant", |call, this| this.formula(call.machine, R1C1))
        .set("FormulaR1C1(Value)", |call, this| set_formula(call, this, R1C1))
        .get("Formula2 As Variant", |call, this| this.formula(call.machine, DYNAMIC_A1))
        .set("Formula2(Value)", |call, this| set_formula(call, this, DYNAMIC_A1))
        .get("Formula2R1C1 As Variant", |call, this| this.formula(call.machine, DYNAMIC_R1C1))
        .set("Formula2R1C1(Value)", |call, this| set_formula(call, this, DYNAMIC_R1C1))
        .get("FormulaLocal As Variant", |call, this| this.formula(call.machine, A1))
        .set("FormulaLocal(Value)", |call, this| set_formula(call, this, A1))
        .get("FormulaR1C1Local As Variant", |call, this| this.formula(call.machine, R1C1))
        .set("FormulaR1C1Local(Value)", |call, this| set_formula(call, this, R1C1))
        .get("FormulaArray As Variant", |_, this| {
            let text = this.uniform(|workbook, sheet, cell| {
                let found = sheet.spill_at(cell).map(|(anchor, _)| anchor).unwrap_or(cell);
                match sheet.cells.formula(found) {
                    Some(formula) => formula_of(workbook, formula, found, DYNAMIC_A1),
                    None => sheet.cells.value(cell).to_string(),
                }
            })?;
            Ok(text.map_or(Value::Null, Value::text))
        })
        .set("FormulaArray(Value)", |call, this| {
            let (range, sheet, text) = (this.only()?, this.sheet, call.string(0)?);
            let text = match text.contains("R") && ferroui_spreadsheet_core::Formula::parse(&text, range.start).is_err() {
                true => reference::formula_text(&text, range.start, true),
                false => text,
            };
            this.excel.change(&this.book, |workbook| workbook.enter_array(sheet, range, &text))?;
            this.note_change(call.machine)
        })
        .get("HasFormula As Variant", |_, this| {
            let found = this.uniform(|_, sheet, cell| sheet.cells.formula(cell).is_some())?;
            Ok(found.map_or(Value::Null, Value::Boolean))
        })
        .get("HasArray As Variant", |_, this| {
            let found = this.uniform(|_, sheet, cell| is_in_array(sheet, cell).is_some())?;
            Ok(found.map_or(Value::Null, Value::Boolean))
        })
        .get("HasSpill As Variant", |_, this| {
            let found = this.uniform(|_, sheet, cell| is_in_array(sheet, cell).is_none() && sheet.spill_at(cell).is_some())?;
            Ok(found.map_or(Value::Null, Value::Boolean))
        })
        .get("CurrentArray As Range", |_, this| {
            let cell = this.corner()?;
            let range = this.read_sheet(|_, sheet| is_in_array(sheet, cell))?.ok_or_else(|| failed("No cells were found."))?;
            Ok(this.one(range))
        })
        .get("SpillParent As Range", |call, this| {
            let cell = this.corner()?;
            this.excel.settled(call.machine, &this.book, |_| ())?;
            let found = this.read_sheet(|_, sheet| sheet.spill_at(cell))?.ok_or_else(undefined)?;
            Ok(this.one(RangeRef::cell(found.0)))
        })
        .get("SpillingToRange As Range", |call, this| {
            let cell = this.corner()?;
            this.excel.settled(call.machine, &this.book, |_| ())?;
            let found = this.read_sheet(|_, sheet| sheet.spills.get(&cell).copied())?.ok_or_else(undefined)?;
            Ok(this.one(found))
        });
}

/// The cells of the array with a fixed size that a cell belongs to.
fn is_in_array(sheet: &Worksheet, cell: CellRef) -> Option<RangeRef> {
    if let Some(range) = sheet.cells.formula(cell).and_then(|formula| formula.fixed_range(cell)) {
        return Some(range);
    }
    let mut found = None;
    sheet.cells.for_each_formula(RangeRef::new(CellRef::new(0, 0), cell), |at, formula| {
        found = found.or(formula.fixed_range(at).filter(|range| range.contains(cell)));
    });
    found
}

fn set_formula(call: &mut Call<'_>, this: &Range, notation: Notation) -> Outcome<()> {
    let value = call.argument(0).clone();
    this.write_as(call.machine, &value, notation)
}

pub(super) fn add(class: &mut ClassBuilder<'_, Range>) {
    class
        .get("_Default([RowIndex], [ColumnIndex]) As Variant", |call, this| {
            if call.has(0) {
                return super::given(this.item(call, 0)?);
            }
            this.value(call.machine)
        })
        .is_default()
        .set("_Default([RowIndex], [ColumnIndex], Value)", |call, this| {
            let value = call.argument(call.count().saturating_sub(1)).clone();
            if call.count() > 1 && call.has(0) {
                return this.item(call, 0)?.write(call.machine, &value);
            }
            this.write(call.machine, &value)
        })
        .set("Item(RowIndex, [ColumnIndex], Value)", |call, this| {
            let value = call.argument(call.count().saturating_sub(1)).clone();
            this.item(call, 0)?.write(call.machine, &value)
        })
        .get("Value([RangeValueDataType]) As Variant", |call, this| this.value(call.machine))
        .set("Value([RangeValueDataType], Value)", |call, this| {
            let value = call.argument(call.count().saturating_sub(1)).clone();
            this.write(call.machine, &value)
        })
        .get("Value2 As Variant", |call, this| this.value2(call.machine))
        .set("Value2(Value)", |call, this| {
            let value = match call.argument(0) {
                // Dates and amounts are plain numbers here.
                Value::Date(number) => Value::Double(*number),
                Value::Currency(amount) => Value::Double(*amount as f64 / 10_000.0),
                other => other.clone(),
            };
            this.write(call.machine, &value)
        })
        .get("Text As Variant", |call, this| {
            this.excel.settled(call.machine, &this.book, |_| ())?;
            let text = this.uniform(|workbook, sheet, cell| workbook.shown_text(sheet.id, cell))?;
            Ok(text.map_or(Value::Null, Value::text))
        })
        .get("PrefixCharacter As Variant", |_, this| {
            let cell = this.corner()?;
            let is_quoted = this.read_sheet(|workbook, sheet| workbook.styles.get(sheet.style(cell)).quote_prefix)?;
            Ok(Value::text(if is_quoted { "'" } else { "" }))
        })
        .function("Clear As Variant", |call, this| this.clear(call.machine, Clear::ALL))
        .function("ClearContents As Variant", |call, this| this.clear(call.machine, Clear::CONTENTS))
        .function("ClearFormats As Variant", |call, this| this.clear(call.machine, Clear { formats: true, ..Clear::default() }))
        .function("ClearComments As Variant", |call, this| this.clear(call.machine, Clear { comments: true, ..Clear::default() }))
        .function("ClearNotes As Variant", |call, this| this.clear(call.machine, Clear { comments: true, ..Clear::default() }))
        .function("ClearHyperlinks As Variant", |call, this| {
            this.clear(call.machine, Clear { hyperlinks: true, ..Clear::default() })
        })
        .function("Calculate As Variant", |call, this| {
            this.excel.calculate(call.machine, &this.book, |document| document.calculate())?;
            Ok(Value::Empty)
        })
        .method("Dirty", |_, this| {
            this.excel.open(&this.book, |document| {
                document.workbook_mut();
            })
        });
    add_formula(class);
}
