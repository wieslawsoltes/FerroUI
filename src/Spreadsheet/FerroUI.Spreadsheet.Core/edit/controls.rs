//! Form controls: what they show, and the cells that they change.

use super::{EditError, Result};
use crate::address::{CellRef, RangeRef};
use crate::calc::{areas_of, CalculationEnvironment};
use crate::control::{CheckState, ControlInput, ControlKind, ControlValue, FormControl, ListSelection};
use crate::drawing::{Anchor, Drawing, DrawingContent, Marker};
use crate::formula::Expression;
use crate::value::{CellValue, ErrorKind};
use crate::workbook::Workbook;
use crate::worksheet::{SheetId, Worksheet};
use std::sync::Arc;

/// A list shows no more items than this.
const MOST_ITEMS: u32 = 32_767;

fn control_of(drawing: &Drawing) -> Option<&Arc<FormControl>> {
    match &drawing.content {
        DrawingContent::Control(control) => Some(control),
        _ => None,
    }
}

/// Places in an order of their own for each direction.
type Place = ((u32, i64), (u32, i64));

fn place_of(marker: Marker) -> Place {
    ((marker.cell.column, marker.column_offset), (marker.cell.row, marker.row_offset))
}

fn corner_of(drawing: &Drawing) -> Option<Place> {
    match drawing.anchor {
        Anchor::TwoCells { from, .. } | Anchor::OneCell { from, .. } => Some(place_of(from)),
        Anchor::Absolute { .. } => None,
    }
}

/// The group box that an option button is in.
fn box_around(sheet: &Worksheet, button: &Drawing) -> Option<u32> {
    let (x, y) = corner_of(button)?;
    let is_around = |drawing: &&Drawing| {
        let is_box = control_of(drawing).is_some_and(|control| control.kind == ControlKind::GroupBox);
        let Anchor::TwoCells { from, to, .. } = drawing.anchor else { return false };
        let ((left, top), (right, bottom)) = (place_of(from), place_of(to));
        is_box && (left..=right).contains(&x) && (top..=bottom).contains(&y)
    };
    sheet.drawings.iter().rev().find(is_around).map(|drawing| drawing.id)
}

impl Worksheet {
    /// The option buttons of which only one can be chosen: those in the same group box, or those in
    /// none, in their order.
    pub fn option_group(&self, id: u32) -> Vec<u32> {
        let is_button = |drawing: &&Drawing| control_of(drawing).is_some_and(|control| control.kind == ControlKind::OptionButton);
        let Some(button) = self.drawings.iter().filter(is_button).find(|drawing| drawing.id == id) else { return Vec::new() };
        let around = box_around(self, button);
        let others = self.drawings.iter().filter(is_button).filter(|other| box_around(self, other) == around);
        others.map(|drawing| drawing.id).collect()
    }

    /// A control by the number of its drawing.
    pub fn control(&self, id: u32) -> Option<&Arc<FormControl>> {
        self.drawings.iter().find(|drawing| drawing.id == id).and_then(control_of)
    }
}

impl Workbook {
    /// The cells of a formula of a control.
    fn control_cells(
        &self,
        sheet: SheetId,
        formula: Option<&Arc<Expression>>,
        environment: &CalculationEnvironment,
    ) -> Option<(SheetId, RangeRef)> {
        let area = areas_of(self, environment, formula?, sheet)?.into_iter().next()?;
        Some((area.sheet, area.range))
    }

    /// The cell that has the value of a control. The option buttons of a group share one.
    pub fn control_link(&self, sheet: SheetId, id: u32, environment: &CalculationEnvironment) -> Option<(SheetId, CellRef)> {
        let worksheet = self.sheet(sheet)?;
        let control = worksheet.control(id)?;
        let link = match control.kind {
            ControlKind::OptionButton => {
                worksheet.option_group(id).into_iter().find_map(|id| worksheet.control(id)?.link.as_ref())
            }
            ControlKind::ListBox if control.selection != ListSelection::Single => None,
            kind if kind.has_link() => control.link.as_ref(),
            _ => None,
        };
        self.control_cells(sheet, link, environment).map(|(sheet, range)| (sheet, range.start))
    }

    /// What a control shows now.
    pub fn control_value(&self, sheet: SheetId, id: u32, environment: &CalculationEnvironment) -> Option<ControlValue> {
        let worksheet = self.sheet(sheet)?;
        let control = worksheet.control(id)?;
        let mut shown = ControlValue {
            text: control.text.clone(),
            state: control.state,
            value: control.clamp(f64::from(control.value)),
            items: control.items.clone(),
            selected: control.selected.clone(),
        };
        let source = self.control_cells(sheet, control.source.as_ref(), environment);
        if let Some((from, range)) = source {
            if control.kind.has_items() {
                let last = range.end.row.min(range.start.row.saturating_add(MOST_ITEMS - 1));
                let cells = (range.start.row..=last).map(|row| CellRef::new(row, range.start.column));
                shown.items = cells.map(|cell| self.shown_text(from, cell).into()).collect();
            } else if control.kind == ControlKind::Label {
                shown.text = self.shown_text(from, range.start).into();
            }
        }
        if let Some((from, cell)) = self.control_link(sheet, id, environment) {
            let value = self.sheet(from)?.cells.value(cell);
            let number = match &value {
                CellValue::Number(number) => Some(*number),
                CellValue::Boolean(value) => Some(f64::from(u8::from(*value))),
                CellValue::Empty => Some(0.0),
                _ => None,
            };
            match control.kind {
                ControlKind::CheckBox => {
                    shown.state = match &value {
                        CellValue::Error(ErrorKind::NotAvailable) => CheckState::Mixed,
                        _ if number.is_some_and(|number| number != 0.0) => CheckState::On,
                        _ => CheckState::Off,
                    };
                }
                ControlKind::OptionButton => {
                    let place = worksheet.option_group(id).iter().position(|known| *known == id)? + 1;
                    let is_on = number.is_some_and(|number| number.trunc() == place as f64);
                    shown.state = if is_on { CheckState::On } else { CheckState::Off };
                }
                kind if kind.has_items() => {
                    let place = number.filter(|number| (1.0..=f64::from(MOST_ITEMS)).contains(number));
                    shown.selected = place.map(|place| place as u32 - 1).into_iter().collect();
                }
                _ => shown.value = control.clamp(number.unwrap_or(0.0)),
            }
        }
        if !shown.items.is_empty() || control.kind.has_items() {
            let count = shown.items.len() as u32;
            shown.selected.retain(|place| *place < count);
        }
        Some(shown)
    }

    /// Does what the user does with a control, and writes its new value into its cell.
    pub fn use_control(&mut self, sheet: SheetId, id: u32, input: &ControlInput, environment: &CalculationEnvironment) -> Result {
        let worksheet = self.sheet(sheet).ok_or(EditError::NoData)?;
        let mut control = FormControl::clone(worksheet.control(id).ok_or(EditError::NoData)?);
        let group = worksheet.option_group(id);
        let shown = self.control_value(sheet, id, environment).ok_or(EditError::NoData)?;
        let value = match (control.kind, input) {
            (ControlKind::CheckBox, ControlInput::Press) => {
                control.state = if shown.state == CheckState::On { CheckState::Off } else { CheckState::On };
                CellValue::Boolean(control.state == CheckState::On)
            }
            (ControlKind::OptionButton, ControlInput::Press) => {
                control.state = CheckState::On;
                let place = group.iter().position(|known| *known == id).unwrap_or(0);
                CellValue::Number((place + 1) as f64)
            }
            (kind, ControlInput::Value(value)) if kind.has_limits() => {
                control.value = control.clamp(f64::from(*value));
                CellValue::Number(f64::from(control.value))
            }
            (kind, ControlInput::Items(items)) if kind.has_items() => {
                let count = shown.items.len() as u32;
                let mut items: Vec<u32> = items.iter().copied().filter(|item| *item < count).collect();
                items.sort_unstable();
                items.dedup();
                if kind == ControlKind::DropDown || control.selection == ListSelection::Single {
                    items.truncate(1);
                }
                let value = CellValue::Number(items.first().map_or(0.0, |item| f64::from(*item) + 1.0));
                control.selected = items;
                value
            }
            // Nothing that it can do.
            _ => return Ok(()),
        };
        self.set_linked(sheet, id, &value, environment)?;
        // A control can be used on a protected worksheet, too.
        let worksheet = self.sheet_mut(sheet).ok_or(EditError::NoData)?;
        for drawing in Arc::make_mut(&mut worksheet.drawings) {
            let is_other = group.contains(&drawing.id) && drawing.id != id;
            let DrawingContent::Control(known) = &mut drawing.content else { continue };
            if drawing.id == id {
                *known = Arc::new(control.clone());
            } else if is_other && known.state != CheckState::Off {
                Arc::make_mut(known).state = CheckState::Off;
            }
        }
        Ok(())
    }

    fn set_linked(&mut self, sheet: SheetId, id: u32, value: &CellValue, environment: &CalculationEnvironment) -> Result {
        let Some((target, cell)) = self.control_link(sheet, id, environment) else { return Ok(()) };
        let worksheet = self.editable(target, RangeRef::cell(cell))?;
        if worksheet.cells.formula(cell).is_some() {
            worksheet.cells.set_formula(cell, None);
        }
        worksheet.cells.set_value(cell, value);
        Ok(())
    }

    /// Gives the cell of a control the value that the control itself has.
    pub fn link_control(&mut self, sheet: SheetId, id: u32, environment: &CalculationEnvironment) -> Result {
        let worksheet = self.sheet(sheet).ok_or(EditError::NoData)?;
        let control = worksheet.control(id).ok_or(EditError::NoData)?;
        let place = || worksheet.option_group(id).iter().position(|known| *known == id);
        let value = match (control.kind, control.state) {
            (ControlKind::CheckBox, CheckState::Mixed) => CellValue::Error(ErrorKind::NotAvailable),
            (ControlKind::CheckBox, state) => CellValue::Boolean(state == CheckState::On),
            (ControlKind::OptionButton, CheckState::On) => CellValue::Number(place().unwrap_or(0) as f64 + 1.0),
            (kind, _) if kind.has_limits() => CellValue::Number(f64::from(control.value)),
            _ => return Ok(()),
        };
        self.set_linked(sheet, id, &value, environment)
    }

    /// Adds a control, whose text is its name. Returns its number.
    pub fn insert_control(&mut self, sheet: SheetId, control: FormControl, anchor: Anchor) -> Result<u32> {
        let kind = control.kind;
        let mut drawing = Drawing::new(kind.name(), anchor, DrawingContent::Control(Arc::new(control)));
        drawing.is_printed = kind != ControlKind::Button;
        let id = self.add_drawing(sheet, drawing)?;
        let worksheet = self.sheet_mut(sheet).ok_or(EditError::NoData)?;
        if let Some(drawing) = Arc::make_mut(&mut worksheet.drawings).iter_mut().find(|drawing| drawing.id == id) {
            let name = drawing.name.clone();
            if let DrawingContent::Control(control) = &mut drawing.content {
                if kind.has_text() && control.text.is_empty() {
                    Arc::make_mut(control).text = name;
                }
            }
        }
        Ok(id)
    }

    /// Changes controls. All option buttons of a group get the cell of the changed one.
    pub fn change_controls(&mut self, sheet: SheetId, ids: &[u32], change: impl Fn(&mut FormControl)) -> Result {
        let mut links = Vec::new();
        self.change_drawings(sheet, ids, |drawing| {
            let DrawingContent::Control(control) = &mut drawing.content else { return };
            let before = control.link.clone();
            change(Arc::make_mut(control));
            if control.kind == ControlKind::OptionButton && control.link != before {
                links.push((drawing.id, control.link.clone()));
            }
        })?;
        for (id, link) in links {
            let Some(worksheet) = self.sheet_mut(sheet) else { continue };
            let group = worksheet.option_group(id);
            for drawing in Arc::make_mut(&mut worksheet.drawings).iter_mut().filter(|drawing| group.contains(&drawing.id)) {
                if let DrawingContent::Control(control) = &mut drawing.content {
                    Arc::make_mut(control).link = link.clone();
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::AnchorBehavior;
    use crate::formula::parse_formula;

    fn anchor(column: u32, row: u32, columns: u32, rows: u32) -> Anchor {
        let marker = |row: u32, column: u32| Marker { cell: CellRef::new(row, column), ..Marker::default() };
        Anchor::TwoCells { from: marker(row, column), to: marker(row + rows, column + columns), behavior: AnchorBehavior::Move }
    }

    fn formula(text: &str) -> Option<Arc<Expression>> {
        parse_formula(text).ok().map(Arc::new)
    }

    struct Form {
        book: Workbook,
        sheet: SheetId,
        environment: CalculationEnvironment,
    }

    impl Form {
        fn new() -> Self {
            let book = Workbook::default();
            Self { sheet: book.active_sheet, book, environment: CalculationEnvironment::default() }
        }

        fn add(&mut self, kind: ControlKind, link: &str, row: u32) -> u32 {
            let control = FormControl { link: formula(link), ..FormControl::new(kind) };
            self.book.insert_control(self.sheet, control, anchor(4, row, 2, 1)).expect("a control")
        }

        fn put(&mut self, id: u32, input: &ControlInput) {
            self.book.use_control(self.sheet, id, input, &self.environment).expect("used");
        }

        fn shown(&self, id: u32) -> ControlValue {
            self.book.control_value(self.sheet, id, &self.environment).expect("a value")
        }

        fn cell(&self, text: &str) -> CellValue {
            self.book.sheet(self.sheet).expect("the sheet").cells.value(text.parse().expect("a cell"))
        }

        fn set(&mut self, text: &str, value: &CellValue) {
            self.book.sheet_mut(self.sheet).expect("the sheet").cells.set_value(text.parse().expect("a cell"), value);
        }
    }

    #[test]
    fn a_check_box_and_its_cell_follow_each_other() {
        let mut form = Form::new();
        let id = form.add(ControlKind::CheckBox, "$A$1", 1);
        assert_eq!(&*form.shown(id).text, "Check Box 1");
        assert_eq!(form.shown(id).state, CheckState::Off);
        form.put(id, &ControlInput::Press);
        assert_eq!((form.shown(id).state, form.cell("A1")), (CheckState::On, CellValue::Boolean(true)));
        form.set("A1", &CellValue::Error(ErrorKind::NotAvailable));
        assert_eq!(form.shown(id).state, CheckState::Mixed);
        form.set("A1", &CellValue::Number(0.0));
        assert_eq!(form.shown(id).state, CheckState::Off);
        // Without a cell it keeps the state by itself.
        let alone = form.add(ControlKind::CheckBox, "", 3);
        form.put(alone, &ControlInput::Press);
        assert_eq!(form.shown(alone).state, CheckState::On);
    }

    #[test]
    fn only_one_option_button_of_a_group_is_chosen() {
        let mut form = Form::new();
        let frame = FormControl::new(ControlKind::GroupBox);
        form.book.insert_control(form.sheet, frame, anchor(3, 9, 6, 9)).expect("a box");
        let outside = [form.add(ControlKind::OptionButton, "$A$1", 1), form.add(ControlKind::OptionButton, "", 2)];
        let inside = [form.add(ControlKind::OptionButton, "$A$2", 10), form.add(ControlKind::OptionButton, "", 11)];
        form.put(outside[1], &ControlInput::Press);
        form.put(inside[0], &ControlInput::Press);
        assert_eq!((form.cell("A1"), form.cell("A2")), (CellValue::Number(2.0), CellValue::Number(1.0)));
        let states =
            |form: &Form| outside.iter().chain(&inside).map(|id| form.shown(*id).state == CheckState::On).collect::<Vec<_>>();
        assert_eq!(states(&form), [false, true, true, false]);
        form.set("A1", &CellValue::Number(1.0));
        assert_eq!(states(&form), [true, false, true, false]);
        // All of them get the cell of the one that is changed.
        form.book.change_controls(form.sheet, &[inside[1]], |control| control.link = formula("$B$5")).expect("changed");
        form.put(inside[1], &ControlInput::Press);
        assert_eq!(form.cell("B5"), CellValue::Number(2.0));
    }

    #[test]
    fn lists_and_scroll_bars_write_places_and_numbers() {
        let mut form = Form::new();
        for (row, text) in ["Red", "Green", "Blue"].into_iter().enumerate() {
            form.set(&format!("B{}", row + 1), &CellValue::text(text));
        }
        let list = form.add(ControlKind::ListBox, "$A$1", 1);
        form.book.change_controls(form.sheet, &[list], |control| control.source = formula("$B$1:$B$3")).expect("changed");
        form.put(list, &ControlInput::Items(vec![2]));
        let shown = form.shown(list);
        assert_eq!((shown.selected, shown.items.len(), form.cell("A1")), (vec![2], 3, CellValue::Number(3.0)));
        // Several items have no cell.
        form.book.change_controls(form.sheet, &[list], |control| control.selection = ListSelection::Multiple).expect("changed");
        form.put(list, &ControlInput::Items(vec![2, 0, 7]));
        assert_eq!((form.shown(list).selected, form.cell("A1")), (vec![0, 2], CellValue::Number(3.0)));

        let bar = form.add(ControlKind::ScrollBar, "$A$2", 5);
        form.put(bar, &ControlInput::Value(250));
        assert_eq!((form.shown(bar).value, form.cell("A2")), (100, CellValue::Number(100.0)));
        form.set("A2", &CellValue::Number(41.7));
        assert_eq!(form.shown(bar).value, 42);
    }

    #[test]
    fn linked_cells_move_with_the_rows() {
        let mut form = Form::new();
        let id = form.add(ControlKind::CheckBox, "$A$3", 5);
        form.book.insert_cells(form.sheet, "1:1".parse().expect("a row"), crate::edit::Shift::Rows).expect("inserted");
        form.put(id, &ControlInput::Press);
        assert_eq!((form.cell("A3"), form.cell("A4")), (CellValue::Empty, CellValue::Boolean(true)));
        // The cell of a control can be locked.
        let sheet = form.book.sheet_mut(form.sheet).expect("the sheet");
        Arc::make_mut(&mut sheet.protection).is_enabled = true;
        let refused = form.book.use_control(form.sheet, id, &ControlInput::Press, &form.environment);
        assert!(refused.is_err());
        assert_eq!(form.cell("A4"), CellValue::Boolean(true));
    }
}
