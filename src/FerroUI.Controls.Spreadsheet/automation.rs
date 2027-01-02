//! What screen readers and other programs that help people find in a spreadsheet: the cells on the
//! screen that hold something, the drawings, and the tabs of the worksheets.

use crate::charts::{is_chart, is_control, is_diagram, is_slicer};
use crate::grid::SpreadsheetGrid;
use crate::objects::is_picture;
use crate::session::{now, SpreadsheetSession};
use crate::tabs::SheetTabs;
use ferroui_base::{Ref, WeakRef};
use ferroui_controls::automation::peers::{AutomationControlType, AutomationPeer};
use ferroui_controls_office::{AutomationParts, PartChoice, PartState, PartsAutomationPeer};
use ferroui_spreadsheet_core::control::ControlKind;
use ferroui_spreadsheet_core::edit::Entry;
use ferroui_spreadsheet_core::{CellRef, RangeRef, SheetId, Workbook, Worksheet};
use std::rc::Rc;

/// The number of a cell has its column in the lowest bits, and its row above them. Drawings have a
/// bit of their own.
const COLUMN_BITS: u32 = 14;
const DRAWING: u64 = 1 << 40;
/// The buttons of slicers have the number of their item, from one, above that of the drawing.
const ITEM_SHIFT: u32 = 41;
/// More cells on the screen say nothing one by one.
const MOST: usize = 4_000;

fn key_of(cell: CellRef) -> u64 {
    u64::from(cell.row) << COLUMN_BITS | u64::from(cell.column)
}

fn cell_of(key: u64) -> CellRef {
    CellRef::new((key >> COLUMN_BITS) as u32, (key & ((1 << COLUMN_BITS) - 1)) as u32)
}

/// The item of a slicer that a part is the button of.
fn item_of(part: u64) -> Option<usize> {
    ((part >> ITEM_SHIFT) as usize).checked_sub(1)
}

/// What a screen reader says of a cell: what it shows, its address, and what else there is to know.
pub(crate) fn spoken_name(workbook: &Workbook, sheet: &Worksheet, cell: CellRef) -> String {
    let range = sheet.merge_at(cell).unwrap_or(RangeRef::cell(cell));
    let text = workbook.shown_text(sheet.id, cell);
    let mut name = if text.is_empty() { range.to_string() } else { format!("{text} {range}") };
    let mut add = |is_there: bool, text: &str| {
        if is_there {
            name += ", ";
            name += text;
        }
    };
    add(sheet.cells.formula(cell).is_some(), "has formula");
    let comment = sheet.comments.get(&cell);
    add(comment.is_some_and(|comment| comment.thread.is_empty()), "has note");
    add(comment.is_some_and(|comment| !comment.thread.is_empty()), "has comment");
    add(sheet.hyperlink_at(cell).is_some(), "has link");
    add(sheet.filters().any(|filter| filter.range.start.row == cell.row && filter.range.contains(cell)), "has filter");
    name
}

fn kind_of_control(kind: ControlKind) -> AutomationControlType {
    match kind {
        ControlKind::Button => AutomationControlType::Button,
        ControlKind::CheckBox => AutomationControlType::CheckBox,
        ControlKind::OptionButton => AutomationControlType::RadioButton,
        ControlKind::DropDown => AutomationControlType::ComboBox,
        ControlKind::ListBox => AutomationControlType::List,
        ControlKind::SpinButton => AutomationControlType::Spinner,
        ControlKind::ScrollBar => AutomationControlType::ScrollBar,
        ControlKind::Label => AutomationControlType::Text,
        ControlKind::GroupBox => AutomationControlType::Group,
    }
}

struct GridParts(WeakRef<SpreadsheetGrid>);

/// The peer of the cells.
pub(crate) fn grid_peer(grid: &SpreadsheetGrid) -> Ref<AutomationPeer> {
    let parts = Rc::new(GridParts(grid.to_ref().downgrade()));
    PartsAutomationPeer::new(grid, AutomationControlType::DataGrid, parts).upcast()
}

impl GridParts {
    fn read<T>(&self, read: impl FnOnce(&SpreadsheetGrid, &Workbook, &Worksheet) -> Option<T>) -> Option<T> {
        let grid = self.0.upgrade()?;
        let session = grid.session()?;
        session.read_sheet(|workbook, sheet| read(&grid, workbook, sheet))?
    }

    fn edit(&self) -> Option<(Ref<SpreadsheetGrid>, Rc<SpreadsheetSession>)> {
        let grid = self.0.upgrade()?;
        let session = grid.session()?;
        Some((grid, session))
    }
}

impl AutomationParts for GridParts {
    fn name(&self) -> Option<String> {
        self.read(|_, _, sheet| Some(sheet.name.to_string()))
    }

    fn parts(&self, of: Option<u64>) -> Vec<u64> {
        if of.is_some() {
            return Vec::new();
        }
        let parts = self.read(|grid, _, sheet| {
            let view = grid.layout()?;
            let mut cells = Vec::new();
            for (column, row, _) in view.panes() {
                sheet.cells.for_each_by_row(view.visible(column, row), |cell, view| {
                    if !view.value.is_empty() && cells.len() < MOST {
                        cells.push(key_of(cell));
                    }
                });
            }
            cells.push(key_of(sheet.view.active_cell));
            cells.sort_unstable();
            cells.dedup();
            for drawing in sheet.drawings.iter().filter(|drawing| !drawing.is_hidden) {
                let part = u64::from(drawing.id) | DRAWING;
                cells.push(part);
                let buttons = if is_slicer(drawing) { grid.slicer_buttons(drawing.id) } else { Vec::new() };
                cells.extend(buttons.iter().map(|(item, _)| part | (*item as u64 + 1) << ITEM_SHIFT));
            }
            Some(cells)
        });
        parts.unwrap_or_default()
    }

    fn state(&self, part: u64) -> Option<PartState> {
        self.read(|grid, workbook, sheet| {
            if part & DRAWING != 0 {
                let id = part as u32;
                let drawing = sheet.drawings.iter().find(|drawing| drawing.id == id)?;
                if let Some(item) = item_of(part) {
                    let painted = grid.painted_slicer(id)?;
                    let known = painted.items.get(item)?;
                    let place = grid.slicer_buttons(id).into_iter().find(|(at, _)| *at == item);
                    return Some(PartState {
                        kind: AutomationControlType::ListItem,
                        name: format!("{} {}", painted.slicer.caption, known.text),
                        description: (!known.has_data).then(|| "no data".to_owned()),
                        value: None,
                        bounds: place.map(|(_, place)| place).unwrap_or_default(),
                        is_selected: Some(known.is_selected),
                    });
                }
                let description = drawing.description.trim();
                let control = sheet.control(id);
                return Some(PartState {
                    kind: if let Some(control) = control {
                        kind_of_control(control.kind)
                    } else if is_chart(drawing) || is_diagram(drawing) || is_picture(drawing) {
                        AutomationControlType::Image
                    } else {
                        AutomationControlType::Group
                    },
                    name: match control {
                        Some(control) if !control.text.is_empty() => control.text.to_string(),
                        _ => drawing.name.to_string(),
                    },
                    description: (!description.is_empty()).then(|| description.to_owned()),
                    value: control.and_then(|_| grid.value_of_control(id)),
                    bounds: grid.bounds_of_drawing(id).unwrap_or_default(),
                    is_selected: Some(grid.selected_drawings().contains(&id)),
                });
            }
            let cell = cell_of(part);
            let range = sheet.merge_at(cell).unwrap_or(RangeRef::cell(cell));
            let has_drawings = !grid.selected_drawings().is_empty();
            let selection = &sheet.view.selection;
            let is_selected = selection.iter().any(|range| range.contains(cell)) || sheet.view.active_cell == cell;
            Some(PartState {
                kind: AutomationControlType::DataItem,
                name: spoken_name(workbook, sheet, cell),
                description: sheet.comments.get(&cell).map(|comment| comment.text.text.to_string()),
                value: Some(workbook.input_text(sheet.id, cell)),
                bounds: grid.place_of(range).unwrap_or_default(),
                is_selected: Some(is_selected && !has_drawings),
            })
        })
    }

    fn selects_several(&self) -> bool {
        true
    }

    fn choose(&self, part: u64, choice: PartChoice) -> bool {
        let Some((grid, session)) = self.edit() else { return false };
        if part & DRAWING != 0 {
            let id = part as u32;
            if let Some(item) = item_of(part) {
                grid.choose_item(
                    id,
                    item,
                    match choice {
                        PartChoice::Only => None,
                        PartChoice::Add => Some(true),
                        PartChoice::Remove => Some(false),
                    },
                );
                return true;
            }
            let mut chosen = grid.selected_drawings();
            match choice {
                PartChoice::Only => chosen = vec![id],
                PartChoice::Add if !chosen.contains(&id) => chosen.push(id),
                PartChoice::Add => {}
                PartChoice::Remove => chosen.retain(|known| *known != id),
            }
            grid.select_drawings(&chosen);
            return true;
        }
        let cell = cell_of(part);
        grid.select_drawings(&[]);
        let mut ranges = session.selection();
        match choice {
            PartChoice::Only => ranges = vec![RangeRef::cell(cell)],
            PartChoice::Add => ranges.push(RangeRef::cell(cell)),
            PartChoice::Remove => ranges.retain(|range| !range.contains(cell)),
        }
        let Some(last) = ranges.last().copied() else { return false };
        session.select(&ranges, last.start);
        true
    }

    fn can_set_value(&self, part: u64) -> bool {
        if part & DRAWING != 0 {
            let id = part as u32;
            let can_change = |grid: &SpreadsheetGrid, sheet: &Worksheet| {
                let drawing = sheet.drawings.iter().find(|drawing| drawing.id == id);
                !grid.is_read_only() && drawing.is_some_and(is_control) && grid.value_of_control(id).is_some()
            };
            return item_of(part).is_none() && self.read(|grid, _, sheet| Some(can_change(grid, sheet))) == Some(true);
        }
        self.read(|grid, workbook, sheet| Some(!grid.is_read_only() && workbook.is_open(sheet.id, RangeRef::cell(cell_of(part)))))
            .unwrap_or(false)
    }

    fn set_value(&self, part: u64, value: &str) -> bool {
        let Some((grid, session)) = self.edit().filter(|_| self.can_set_value(part)) else { return false };
        if part & DRAWING != 0 {
            return grid.set_value_of_control(part as u32, value);
        }
        let (sheet, cell) = (session.active_sheet(), cell_of(part));
        let rows = cell.row..=cell.row;
        let entry = Entry { text: value, now: now() };
        session.try_edit("Typing", Some(rows), |workbook| workbook.enter(sheet, &[RangeRef::cell(cell)], cell, entry)).is_ok()
    }

    fn bring_into_view(&self, part: u64) {
        if let Some((grid, _)) = self.edit().filter(|_| part & DRAWING == 0) {
            grid.show_range(RangeRef::cell(cell_of(part)));
        }
    }
}

struct TabParts(WeakRef<SheetTabs>);

/// The peer of the tabs.
pub(crate) fn tabs_peer(tabs: &SheetTabs) -> Ref<AutomationPeer> {
    PartsAutomationPeer::new(tabs, AutomationControlType::Tab, Rc::new(TabParts(tabs.to_ref().downgrade()))).upcast()
}

impl AutomationParts for TabParts {
    fn name(&self) -> Option<String> {
        Some("Sheets".to_owned())
    }

    fn parts(&self, of: Option<u64>) -> Vec<u64> {
        let tabs = self.0.upgrade().filter(|_| of.is_none());
        tabs.map(|tabs| tabs.sheets().into_iter().map(|sheet| u64::from(sheet.0)).collect()).unwrap_or_default()
    }

    fn state(&self, part: u64) -> Option<PartState> {
        let (name, is_active, bounds) = self.0.upgrade()?.sheet_state(SheetId(part as u32))?;
        Some(PartState {
            kind: AutomationControlType::TabItem,
            name,
            description: None,
            value: None,
            bounds,
            is_selected: Some(is_active),
        })
    }

    fn choose(&self, part: u64, choice: PartChoice) -> bool {
        let (Some(tabs), sheet) = (self.0.upgrade(), SheetId(part as u32)) else {
            return false;
        };
        let is_selected = tabs.sheet_state(sheet).is_some_and(|(_, is_selected, _)| is_selected);
        match choice {
            PartChoice::Only => return tabs.choose(sheet),
            PartChoice::Add if !is_selected => tabs.toggle(sheet),
            PartChoice::Remove if is_selected => tabs.toggle(sheet),
            _ => return false,
        }
        true
    }
}

/// Tells of the cell that the keys are for. `name` is given to the box above it, which has the focus.
pub(crate) fn name_of_selection(session: &SpreadsheetSession) -> Option<String> {
    session.read_sheet(|workbook, sheet| {
        let name = spoken_name(workbook, sheet, sheet.view.active_cell);
        match sheet.view.selection.as_slice() {
            [range] if range.is_single_cell() => name,
            [] => name,
            [range] => format!("{name}, {range} selected"),
            ranges => format!("{name}, {} areas selected", ranges.len()),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{cell_of, key_of};
    use crate::editor::SpreadsheetEditor;
    use crate::tests::{cell, range, run, session_with, settle, window_with, Stage, NONE};
    use ferroui_base::input::Key;
    use ferroui_controls::automation::peers::{AutomationControlType, ControlAutomationPeer};
    use ferroui_controls::automation::AutomationProperties;
    use ferroui_spreadsheet_core::{CellValue, MAX_COLUMNS, MAX_ROWS};

    #[test]
    fn a_number_stands_for_each_cell() {
        for at in [cell("A1"), cell("XFD7"), cell(&format!("A{MAX_ROWS}"))] {
            assert_eq!(cell_of(key_of(at)), at);
        }
        assert!(MAX_COLUMNS <= 1 << super::COLUMN_BITS && key_of(cell("XFD1048576")) < super::DRAWING);
    }

    #[test]
    fn a_screen_reader_finds_cells_and_tabs() {
        run(|| {
            let (session, control) = (session_with(&[("A1", "Plums"), ("B1", "4"), ("B2", "=B1*2")]), SpreadsheetEditor::new());
            control.set_session(Some(&session));
            let stage = Stage { window: window_with(control.clone(), 1000.0, 700.0), control, session };
            settle();
            let grid = stage.control.grid().clone();
            let peer = ControlAutomationPeer::create_peer_for_element(&grid);
            assert_eq!(peer.get_automation_control_type(), AutomationControlType::DataGrid);
            let names = || peer.get_children().iter().map(|child| child.get_name()).collect::<Vec<_>>();
            assert_eq!(names(), ["Plums A1", "4 B1", "8 B2, has formula"]);
            let place = peer.get_children()[2].get_bounding_rectangle();
            assert!(place.width > 20.0 && place.height > 10.0, "{place:?}");

            stage.control.focus_cells();
            stage.session.select(&[range("B2:C3")], cell("B2"));
            settle();
            let spoken = || AutomationProperties::get_name(grid.cell_box());
            assert_eq!(spoken().as_deref(), Some("8 B2, has formula, B2:C3 selected"));
            stage.key(Key::Down, NONE);
            assert_eq!(spoken().as_deref(), Some("B3"));
            assert_eq!(names(), ["Plums A1", "4 B1", "8 B2, has formula", "B3"]);

            let tabs = ControlAutomationPeer::create_peer_for_element(stage.control.sheet_tabs());
            let tab = tabs.get_children()[0].clone();
            assert_eq!((tab.get_name().as_str(), tab.get_automation_control_type()), ("Sheet1", AutomationControlType::TabItem));
            assert_ne!(stage.session.workbook().active().unwrap().cells.value(cell("B2")), CellValue::Empty);
            stage.close();
        });
    }
}
