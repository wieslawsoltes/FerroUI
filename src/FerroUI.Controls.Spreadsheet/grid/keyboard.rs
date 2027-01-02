//! The keys of the grid: moving, selecting, deleting, and leaving a cell that is typed into.
//! Commands such as bold belong to the command layer, so a menu and a key do the same.

use super::editing::CellEditMode;
use super::{Extends, SpreadsheetGrid};
use ferroui_base::input::platform::PlatformHotkeyConfiguration;
use ferroui_base::input::{
    FocusChangedEventArgs, InputElement, InputElementImpl, InputElementImplExt, Key, KeyEventArgs, KeyGesture, KeyModifiers,
};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::{FerroLocator, LocatorExtensions};
use ferroui_controls::Application;
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::edit::Clear;
use ferroui_spreadsheet_core::navigate::Direction;
use std::rc::Rc;

/// The keys of the platform for what every editor has.
pub(crate) fn platform_keys() -> Rc<PlatformHotkeyConfiguration> {
    let Some(registered) = FerroLocator::current().get_service::<PlatformHotkeyConfiguration>() else {
        return Rc::default();
    };
    let settings = Application::current().and_then(|application| application.platform_settings());
    settings.map_or(registered, |settings| settings.hotkey_configuration())
}

pub(super) fn register() {
    // Before the box above the cell has them.
    InputElement::key_down_event()
        .add_class_handler_with::<SpreadsheetGrid>(
            |grid, e| {
                if !e.handled() && grid.key_down(e) {
                    e.set_handled(true);
                }
            },
            RoutingStrategies::TUNNEL,
            false,
        )
        .detach();
}

fn direction_of(key: Key, is_mirrored: bool) -> Option<Direction> {
    Some(match key {
        Key::Up => Direction::Up,
        Key::Down => Direction::Down,
        Key::Left if is_mirrored => Direction::Right,
        Key::Right if is_mirrored => Direction::Left,
        Key::Left => Direction::Left,
        Key::Right => Direction::Right,
        _ => return None,
    })
}

impl InputElementImpl for SpreadsheetGrid {
    fn on_got_focus(this: &Self, e: &FocusChangedEventArgs) {
        Self::parent_on_got_focus(this, e);
        if this.is_focused() && !this.is_touched.get() {
            // The keys are for the box above the active cell, so an input method knows where to be.
            this.focus_cells();
        }
    }
}

impl SpreadsheetGrid {
    /// Gives the cells the focus of the keyboard.
    pub fn focus_cells(&self) {
        if self.is_typing_in_shape() {
            self.shape_view.focus();
        } else if self.shows_chart_sheet() || self.is_touched.get() && self.editing.borrow().is_none() {
            // A tap does not open the keyboard on the screen.
            self.focus();
        } else {
            self.cell_box.focus();
        }
    }

    fn key_down(&self, e: &KeyEventArgs) -> bool {
        if self.session().is_none() {
            return false;
        }
        if self.cell_box.editor().is_composing() {
            // The input method has the keys.
            return false;
        }
        if self.is_typing_in_shape() {
            return self.shape_key(e);
        }
        if self.assist_key(e) {
            return true;
        }
        if self.edit_mode().is_some() {
            self.edit_key(e)
        } else {
            self.ready_key(e)
        }
    }

    pub(super) fn is_mirrored(&self) -> bool {
        self.read(|_, sheet| sheet.view.right_to_left) == Some(true)
    }

    pub(super) fn ready_key(&self, e: &KeyEventArgs) -> bool {
        let keys = platform_keys();
        let matches = |gestures: &[KeyGesture]| gestures.iter().any(|gesture| gesture.matches(Some(e)));
        let command = e.key_modifiers.intersects(keys.command_modifiers);
        let shift = e.key_modifiers.contains(KeyModifiers::SHIFT);
        let alt = e.key_modifiers.contains(KeyModifiers::ALT);
        if matches(&keys.copy) {
            return self.copy();
        }
        if matches(&keys.select_all) {
            if !self.shows_chart_sheet() {
                self.select_all();
            }
            return true;
        }
        if !self.selected_drawings().is_empty() {
            if let Some(is_done) = self.drawing_key(e.key, command, shift, alt) {
                return is_done;
            }
        }
        let is_end_mode = self.is_end_mode.take();
        if is_end_mode {
            self.raise_state();
        }
        if !self.is_read_only.get() {
            if matches(&keys.cut) {
                return self.cut();
            }
            if matches(&keys.paste) {
                self.paste(Default::default());
                return true;
            }
            if matches(&keys.undo) {
                return self.session().is_some_and(|session| session.undo());
            }
            if matches(&keys.redo) {
                return self.session().is_some_and(|session| session.redo());
            }
        }
        if self.shows_chart_sheet() {
            return e.key == Key::Escape && self.escape();
        }
        if let Some(direction) = direction_of(e.key, self.is_mirrored()) {
            if alt {
                return e.key == Key::Down && self.open_list();
            }
            self.move_by_key(direction, shift, command || is_end_mode);
            return true;
        }
        match e.key {
            Key::Enter if !command && !alt => {
                if self.paste_on_enter() {
                    return true;
                }
                self.advance(if shift { Direction::Up } else { Direction::Down });
            }
            Key::Tab if !command && !alt => self.advance(if shift { Direction::Left } else { Direction::Right }),
            Key::Home if command => self.go_to_end(true, shift),
            Key::End if command => self.go_to_end(false, shift),
            Key::Home => {
                let cell = self.read(|_, sheet| {
                    let first = CellRef::new(sheet.view.active_cell.row, sheet.view.frozen.1);
                    if sheet.columns.get(first.column).is_hidden {
                        sheet.step_from(first, Direction::Right)
                    } else {
                        first
                    }
                });
                if let Some(cell) = cell {
                    self.go(cell, shift);
                }
            }
            Key::End => {
                self.is_end_mode.set(!is_end_mode);
                self.raise_state();
            }
            Key::PageUp | Key::PageDown if !command => {
                let step = if e.key == Key::PageUp { -1 } else { 1 };
                let (across, down) = if alt { (step, 0) } else { (0, step) };
                self.page(across, down, shift);
            }
            Key::Space if command && shift => self.select_all(),
            Key::Space if command => self.select_lines(false),
            Key::Space if shift => self.select_lines(true),
            Key::OemPeriod if command => self.next_corner(),
            Key::Back if command => {
                if let Some(cell) = self.session().map(|session| session.active_cell()) {
                    self.show_range(RangeRef::cell(cell));
                }
            }
            Key::F8 => {
                let wanted = if shift { Extends::Another } else { Extends::Last };
                self.set_extends(if self.extends.get() == wanted { Extends::No } else { wanted });
            }
            Key::F6 if !command && !alt => return self.step_part(!shift),
            Key::Escape => return self.escape(),
            Key::F2 if !shift && !command && !alt => return self.begin_edit(CellEditMode::Edit, None),
            Key::Back if !self.is_read_only.get() && !alt => return self.begin_edit(CellEditMode::Edit, Some("")),
            Key::Delete if !self.is_read_only.get() && !command && !shift => self.clear_contents(),
            _ => return false,
        }
        true
    }

    /// Whether arrows and clicks change the selection in place of making another one.
    pub fn extends(&self) -> Extends {
        self.extends.get()
    }

    pub fn set_extends(&self, extends: Extends) {
        if self.extends.replace(extends) != extends {
            self.raise_state();
        }
    }

    /// Whether the next arrow goes to the edge of the data.
    pub fn is_end_mode(&self) -> bool {
        self.is_end_mode.get()
    }

    fn escape(&self) -> bool {
        if self.cancel_drag() {
            return true;
        }
        if self.is_placing() {
            self.set_new_drawing(None);
            return true;
        }
        if self.chart_part().is_some() {
            self.select_chart_part(None);
            return true;
        }
        if self.diagram_node().is_some() {
            self.select_diagram_node(None);
            return true;
        }
        if !self.selected_drawings().is_empty() {
            self.select_drawings(&[]);
            return true;
        }
        if self.extends.get() != Extends::No {
            self.set_extends(Extends::No);
            return true;
        }
        let Some(session) = self.session() else {
            return false;
        };
        if session.copied_format().is_some() {
            session.set_copied_format(None);
            return true;
        }
        if session.copied_cells().is_some() {
            session.set_copied_cells(None);
            #[cfg(feature = "macros")]
            session.note(crate::session::Noted::Copy(None));
            self.update_overlay();
            return true;
        }
        false
    }

    /// Empties the selected cells.
    pub fn clear_contents(&self) {
        let Some(session) = self.session() else {
            return;
        };
        let ranges = session.selection();
        session.edit("Clear", Some(rows_of(&ranges)), |workbook| {
            workbook.for_group(|workbook, sheet| workbook.clear(sheet, &ranges, Clear::CONTENTS))
        });
    }
}

/// The rows that some ranges touch.
pub(crate) fn rows_of(ranges: &[RangeRef]) -> std::ops::RangeInclusive<u32> {
    let first = ranges.iter().map(|range| range.start.row).min().unwrap_or(0);
    let last = ranges.iter().map(|range| range.end.row).max().unwrap_or(0);
    first..=last
}
