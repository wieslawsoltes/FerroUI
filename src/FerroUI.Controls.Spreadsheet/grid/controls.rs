//! Form controls: a press uses them, until they are selected. Then they are moved and sized as the
//! other drawings.

use super::pointer::{Drag, Keys};
use super::{GridRequest, SpreadsheetGrid};
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{Point, Vector};
use ferroui_spreadsheet_core::control::{CheckState, ControlInput, ControlKind, FormControl, ListSelection};
use ferroui_spreadsheet_rendering::{ControlPart, ControlView, PaintedControl};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// How long a button of a scroll bar is held until it goes on by itself, and how fast it goes.
const FIRST_REPEAT: Duration = Duration::from_millis(400);
const REPEAT: Duration = Duration::from_millis(60);

/// What a press on a form control began.
#[derive(Clone, Debug)]
pub(super) struct ControlDrag {
    id: u32,
    kind: ControlDragKind,
}

#[derive(Clone, Debug)]
enum ControlDragKind {
    /// It does something when it is let go over the control.
    Press,
    /// A button or the track of a scroll bar, which goes on while it is held.
    Hold(ControlPart),
    /// The thumb of a scroll bar: where it was taken, and the number it had.
    Thumb { start: Point, number: f64 },
    /// The items from one to another. `adds` says whether those that were chosen before stay.
    Items { from: u32, to: u32, adds: bool },
}

impl SpreadsheetGrid {
    fn control(&self, id: u32) -> Option<Arc<FormControl>> {
        self.read(|_, sheet| sheet.control(id).cloned()).flatten()
    }

    /// The selected form controls.
    pub(crate) fn selected_controls(&self) -> Vec<(u32, Arc<FormControl>)> {
        self.selected_drawings().into_iter().filter_map(|id| Some((id, self.control(id)?))).collect()
    }

    /// A form control as it is shown.
    pub(crate) fn painted_control(&self, id: u32) -> Option<Rc<PaintedControl>> {
        self.control(id)?;
        self.scene.borrow_mut().as_mut()?.painted(id)?.control.clone()
    }

    /// The form control in front at a point, with the part of it.
    fn control_at(&self, at: Point) -> Option<(u32, ControlPart)> {
        let (id, point) = self.scene.borrow().as_ref()?.drawing_at(at).map(|(place, point)| (place.id, point))?;
        Some((id, self.painted_control(id)?.hit(point)))
    }

    /// Whether a press on a drawing uses it: on a form control that is not selected.
    pub(super) fn is_used_by_press(&self, id: u32, keys: Keys) -> bool {
        let is_list =
            |control: &FormControl| control.kind == ControlKind::ListBox && control.selection == ListSelection::Extended;
        !self.is_read_only.get()
            && !self.picks_drawings.get()
            && !self.selected_drawings().contains(&id)
            && self.control(id).is_some_and(|control| {
                let is_inert = matches!(control.kind, ControlKind::Label | ControlKind::GroupBox);
                !keys.command && !is_inert || is_list(&control)
            })
    }

    fn change_control_view(&self, id: u32, change: impl FnOnce(&mut ControlView)) {
        let is_changed = {
            let mut scene = self.scene.borrow_mut();
            let Some(scene) = scene.as_mut() else { return };
            let mut view = scene.control_view(id);
            change(&mut view);
            scene.set_control_view(id, view)
        };
        if is_changed {
            self.update_scene();
        }
    }

    /// Shows whether the list of a drop-down is open.
    pub(super) fn set_control_open(&self, id: u32, is_open: bool) {
        self.change_control_view(id, |view| view.is_open = is_open);
    }

    /// What a press does to a form control.
    pub(super) fn press_control(&self, id: u32, at: Point, keys: Keys) {
        let Some(painted) = self.painted_control(id) else { return };
        let part = self.control_at(at).filter(|(known, _)| *known == id).map_or(ControlPart::Body, |(_, part)| part);
        self.end_shape_text();
        self.focus_cells();
        self.select_drawings(&[]);
        // Each press is a step of its own for undo.
        self.control_presses.set(self.control_presses.get().wrapping_add(1));
        let kind = match part {
            ControlPart::Body if painted.control.kind == ControlKind::DropDown => {
                self.open_control_list(id, &painted);
                return;
            }
            ControlPart::Body if painted.control.kind.has_items() || painted.control.kind.has_limits() => return,
            ControlPart::Body => ControlDragKind::Press,
            ControlPart::Thumb => {
                let number = if painted.control.kind.has_items() { painted.first_item } else { painted.value.value };
                ControlDragKind::Thumb { start: at, number: f64::from(number) }
            }
            ControlPart::Item(item) => {
                let (from, adds) = match painted.control.selection {
                    ListSelection::Single => (item, false),
                    ListSelection::Multiple => (item, true),
                    ListSelection::Extended => {
                        let last = self.last_listed.get().filter(|(known, _)| *known == id && keys.shift);
                        (last.map_or(item, |(_, item)| item), keys.command && !keys.shift)
                    }
                };
                self.last_listed.set(Some((id, from)));
                ControlDragKind::Items { from, to: item, adds }
            }
            part => ControlDragKind::Hold(part),
        };
        self.change_control_view(id, |view| view.pressed = Some(part));
        self.start_drag(Drag::Control(ControlDrag { id, kind: kind.clone() }));
        match kind {
            ControlDragKind::Hold(part) => {
                self.step_control(id, part);
                self.hold_control();
            }
            ControlDragKind::Items { from, to, adds } if !adds => self.choose_items(id, from, to, false),
            _ => {}
        }
    }

    /// Goes on with what a held button does.
    fn hold_control(&self) {
        let weak = self.to_ref().downgrade();
        let waits = (FIRST_REPEAT.as_millis() / REPEAT.as_millis()) as u32;
        let count = std::cell::Cell::new(0);
        let step = move || {
            let Some(this) = weak.upgrade() else { return false };
            let held = match &*this.drag.borrow() {
                Drag::Control(ControlDrag { id, kind: ControlDragKind::Hold(part) }) => Some((*id, *part)),
                _ => None,
            };
            let Some((id, part)) = held else { return false };
            count.set(count.get() + 1);
            // The thumb of a scroll bar stops under the pointer.
            let is_over = this.pointer.get().and_then(|at| this.control_at(at)) == Some((id, part));
            if count.get() > waits && is_over {
                this.step_control(id, part);
            }
            true
        };
        *self.auto_scroll.borrow_mut() = Some(DispatcherTimer::run(step, REPEAT, DispatcherPriority::INPUT));
    }

    fn step_control(&self, id: u32, part: ControlPart) {
        let Some(painted) = self.painted_control(id) else { return };
        let is_list = painted.control.kind.has_items();
        let (step, page) = if is_list { (1, painted.shown_items.max(1)) } else { (painted.control.step, painted.control.page) };
        let by = match part {
            ControlPart::Less => -f64::from(step),
            ControlPart::More => f64::from(step),
            ControlPart::Before => -f64::from(page),
            ControlPart::After => f64::from(page),
            _ => return,
        };
        let now = if is_list { painted.first_item } else { painted.value.value };
        self.set_control_number(id, &painted, f64::from(now) + by);
    }

    /// Gives a scroll bar or a spin button another number, or scrolls a list.
    fn set_control_number(&self, id: u32, painted: &PaintedControl, number: f64) {
        if painted.control.kind.has_items() {
            let first = number.round().clamp(0.0, f64::from(painted.last_first_item())) as u32;
            self.change_control_view(id, |view| view.first_item = Some(first));
            return;
        }
        let value = painted.control.clamp(number);
        if value != painted.value.value {
            self.use_control(id, ControlInput::Value(value));
        }
    }

    /// Chooses the items from one to another, alone or beside those that were chosen.
    fn choose_items(&self, id: u32, from: u32, to: u32, adds: bool) {
        let Some(painted) = self.painted_control(id) else { return };
        let range = from.min(to)..=from.max(to);
        let mut items = painted.value.selected.clone();
        if !adds {
            items = range.collect();
        } else if from == to && items.contains(&to) {
            items.retain(|item| *item != to);
        } else {
            items.extend(range);
            items.sort_unstable();
            items.dedup();
        }
        if items != painted.value.selected {
            self.use_control(id, ControlInput::Items(items));
        }
    }

    pub(super) fn drag_control(&self, at: Point) {
        let drag = match &*self.drag.borrow() {
            Drag::Control(drag) => drag.clone(),
            _ => return,
        };
        let Some(painted) = self.painted_control(drag.id) else { return };
        let part = self.control_at(at).filter(|(id, _)| *id == drag.id).map(|(_, part)| part);
        match drag.kind {
            ControlDragKind::Press => {
                self.change_control_view(drag.id, |view| view.pressed = part.map(|_| ControlPart::Body));
            }
            ControlDragKind::Hold(held) => {
                self.change_control_view(drag.id, |view| view.pressed = part.filter(|part| *part == held));
            }
            ControlDragKind::Thumb { start, number } => {
                let moved = (at - start) / self.cells_zoom();
                self.set_control_number(drag.id, &painted, number + painted.moved_by(moved.x, moved.y));
            }
            ControlDragKind::Items { from, to, adds } => {
                let Some(ControlPart::Item(item)) = part.filter(|part| *part != ControlPart::Item(to)) else { return };
                let from = if painted.control.selection == ListSelection::Extended { from } else { item };
                if let Drag::Control(known) = &mut *self.drag.borrow_mut() {
                    known.kind = ControlDragKind::Items { from, to: item, adds };
                }
                if !adds {
                    self.choose_items(drag.id, from, item, false);
                }
            }
        }
    }

    pub(super) fn release_control(&self, drag: &ControlDrag, at: Point) {
        self.end_control_drag(drag);
        let is_over = self.control_at(at).is_some_and(|(id, _)| id == drag.id);
        match drag.kind {
            ControlDragKind::Press if is_over => {
                let Some(control) = self.control(drag.id) else { return };
                if control.kind == ControlKind::Button {
                    self.request(&GridRequest::RunMacro(control.macro_name.clone(), drag.id));
                } else {
                    self.use_control(drag.id, ControlInput::Press);
                }
            }
            ControlDragKind::Items { from, to, adds: true } => self.choose_items(drag.id, from, to, true),
            _ => {}
        }
    }

    pub(super) fn end_control_drag(&self, drag: &ControlDrag) {
        self.change_control_view(drag.id, |view| view.pressed = None);
    }

    /// Does something with a form control, as the user does by a click.
    pub(crate) fn use_control(&self, id: u32, input: ControlInput) {
        let (Some(session), Some(control)) = (self.session(), self.control(id)) else { return };
        if self.is_read_only.get() {
            return;
        }
        let (sheet, environment) = (session.active_sheet(), session.environment());
        let key = format!("control {id} {}", self.control_presses.get());
        session.edit_joined(control.kind.name(), &key, |workbook| workbook.use_control(sheet, id, &input, &environment));
        if !control.macro_name.is_empty() {
            self.request(&GridRequest::RunMacro(control.macro_name.clone(), id));
        }
    }

    /// What a form control shows, in words: what is checked, the number, or the chosen items.
    pub(crate) fn value_of_control(&self, id: u32) -> Option<String> {
        let painted = self.painted_control(id)?;
        let kind = painted.control.kind;
        if kind.has_limits() {
            return Some(painted.value.value.to_string());
        }
        if kind.has_items() {
            let items = painted.value.selected.iter().filter_map(|item| painted.value.items.get(*item as usize));
            return Some(items.map(|item| &**item).collect::<Vec<_>>().join(", "));
        }
        matches!(kind, ControlKind::CheckBox | ControlKind::OptionButton).then(|| match painted.value.state {
            CheckState::Off => "Off".to_owned(),
            CheckState::On => "On".to_owned(),
            CheckState::Mixed => "Mixed".to_owned(),
        })
    }

    /// Gives a form control the value that these words say. Says whether they do.
    pub(crate) fn set_value_of_control(&self, id: u32, text: &str) -> bool {
        let Some(painted) = self.painted_control(id).filter(|_| !self.is_read_only.get()) else { return false };
        let kind = painted.control.kind;
        let input = if kind.has_limits() {
            text.trim().parse().ok().map(|number| ControlInput::Value(painted.control.clamp(number)))
        } else if kind.has_items() {
            let item = painted.value.items.iter().position(|item| **item == *text);
            item.and_then(|item| u32::try_from(item).ok()).map(|item| ControlInput::Items(vec![item]))
        } else {
            let wanted = match text {
                "On" => CheckState::On,
                "Off" if kind == ControlKind::CheckBox => CheckState::Off,
                _ => return false,
            };
            if painted.value.state == wanted {
                return true;
            }
            (kind == ControlKind::CheckBox || kind == ControlKind::OptionButton).then_some(ControlInput::Press)
        };
        let Some(input) = input else { return false };
        self.control_presses.set(self.control_presses.get().wrapping_add(1));
        self.use_control(id, input);
        true
    }

    /// Scrolls the list under the pointer. Says whether there is one.
    pub(super) fn wheel_control(&self, at: Point, delta: Vector) -> bool {
        let Some((id, _)) = self.control_at(at) else { return false };
        let Some(painted) = self.painted_control(id) else { return false };
        let is_scrolled = painted.control.kind == ControlKind::ListBox && painted.last_first_item() > 0;
        if is_scrolled && delta.y != 0.0 {
            self.set_control_number(id, &painted, f64::from(painted.first_item) - (delta.y * 3.0).round());
        }
        is_scrolled
    }

    /// The point of the grid that a part of a form control is at.
    #[cfg(test)]
    pub(crate) fn place_in_control(&self, id: u32, part: ControlPart) -> Option<Point> {
        let (frame, size) = (self.frame_of(id)?, self.size_of(id)?);
        let at = self.painted_control(id)?.place_of(part).map_or(size.width / 2.0, |area| area.center().x);
        let down = self.painted_control(id)?.place_of(part).map_or(size.height / 2.0, |area| area.center().y);
        Some(frame.at(at / size.width * 2.0 - 1.0, down / size.height * 2.0 - 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{cell, run, session_with, settle, window_with, Stage, CONTROL, NONE, SHIFT};
    use ferroui_base::input::Key;
    use ferroui_controls::automation::peers::ControlAutomationPeer;
    use ferroui_spreadsheet_core::drawing::{Anchor, Marker};
    use ferroui_spreadsheet_core::formula::parse_formula;

    /// A worksheet with a list in A1:A4 and one form control at D3.
    fn stage(kind: ControlKind, size: (i64, i64), change: impl FnOnce(&mut FormControl)) -> (Stage<SpreadsheetGrid>, u32) {
        let session = session_with(&[("A1", "North"), ("A2", "South"), ("A3", "East"), ("A4", "West")]);
        let control = SpreadsheetGrid::new();
        control.set_session(Some(&session));
        let window = window_with(control.clone(), 900.0, 600.0);
        control.focus_cells();
        let sheet = session.active_sheet();
        let mut form = FormControl::new(kind);
        form.link = formula("$B$1");
        change(&mut form);
        let from = Marker { cell: cell("D3"), column_offset: 0, row_offset: 0 };
        let anchor = Anchor::OneCell { from, width: size.0 * 9525, height: size.1 * 9525 };
        let id = session.edit("Control", None, |workbook| workbook.insert_control(sheet, form, anchor)).unwrap();
        settle();
        (Stage { window, control, session }, id)
    }

    fn formula(text: &str) -> Option<Arc<ferroui_spreadsheet_core::formula::Expression>> {
        Some(Arc::new(parse_formula(text).unwrap()))
    }

    impl Stage<SpreadsheetGrid> {
        fn click_part(&self, id: u32, part: ControlPart, keys: ferroui_base::input::RawInputModifiers) {
            self.click_at(self.control.place_in_control(id, part).unwrap(), keys);
        }
    }

    #[test]
    fn a_click_checks_a_box_and_a_click_with_control_selects_it() {
        run(|| {
            let (stage, id) = stage(ControlKind::CheckBox, (120, 22), |_| {});
            stage.click_part(id, ControlPart::Body, NONE);
            assert_eq!((stage.shown("B1"), stage.control.value_of_control(id).as_deref()), ("TRUE".into(), Some("On")));
            stage.click_part(id, ControlPart::Body, NONE);
            assert_eq!(stage.shown("B1"), "FALSE");
            // Each click is undone on its own.
            stage.key(Key::Z, CONTROL);
            assert_eq!(stage.shown("B1"), "TRUE");
            assert!(stage.control.selected_drawings().is_empty());
            // What is typed in the cell is shown by the box.
            stage.click("B1");
            stage.text("0");
            stage.key(Key::Enter, NONE);
            assert_eq!(stage.control.value_of_control(id).as_deref(), Some("Off"));
            // Let go beside it, a press does nothing.
            let at = stage.control.place_in_control(id, ControlPart::Body).unwrap();
            stage.drag(at, stage.at("B9"), NONE);
            assert_eq!(stage.shown("B1"), "0");

            stage.click_part(id, ControlPart::Body, CONTROL);
            assert_eq!(stage.control.selected_drawings(), [id]);
            // A selected one is moved.
            stage.drag(at, Point::new(at.x + 64.0, at.y + 40.0), NONE);
            assert!(stage.control.place_in_control(id, ControlPart::Body).unwrap().x > at.x + 50.0);
            assert_eq!(stage.shown("B1"), "0");
            stage.close();
        });
    }

    #[test]
    fn a_list_box_chooses_items() {
        run(|| {
            let (stage, id) = stage(ControlKind::ListBox, (120, 40), |list| list.source = formula("$A$1:$A$4"));
            stage.click_part(id, ControlPart::Item(1), NONE);
            assert_eq!((stage.shown("B1"), stage.control.value_of_control(id).as_deref()), ("2".into(), Some("South")));
            // Two of the four are seen.
            assert_eq!(stage.control.painted_control(id).unwrap().shown_items, 2);
            stage.click_part(id, ControlPart::More, NONE);
            stage.click_part(id, ControlPart::More, NONE);
            assert_eq!(stage.control.painted_control(id).unwrap().first_item, 2);
            stage.click_part(id, ControlPart::Item(3), NONE);
            assert_eq!(stage.shown("B1"), "4");

            let sheet = stage.session.active_sheet();
            stage.session.edit("Several", None, |workbook| {
                workbook.change_controls(sheet, &[id], |list| list.selection = ListSelection::Extended)
            });
            settle();
            let chosen = || stage.control.value_of_control(id).unwrap();
            stage.click_part(id, ControlPart::Item(2), NONE);
            stage.click_part(id, ControlPart::Item(3), CONTROL);
            assert_eq!(chosen(), "East, West");
            stage.click_part(id, ControlPart::Item(2), CONTROL);
            assert_eq!(chosen(), "West");
            stage.click_part(id, ControlPart::Item(2), SHIFT);
            assert_eq!(chosen(), "East");
            stage.close();
        });
    }

    #[test]
    fn a_drop_down_opens_its_list() {
        run(|| {
            let (stage, id) = stage(ControlKind::DropDown, (120, 22), |list| list.source = formula("$A$1:$A$4"));
            stage.click_part(id, ControlPart::Body, NONE);
            assert!(stage.control.is_list_open());
            assert_eq!(stage.control.list_items(), (["North", "South", "East", "West"].map(str::to_owned).to_vec(), None));
            stage.keys(&[Key::Down, Key::Down, Key::Down, Key::Enter]);
            assert_eq!((stage.shown("B1"), stage.control.is_list_open()), ("3".into(), false));
            assert_eq!(stage.control.value_of_control(id).as_deref(), Some("East"));
            // A second press closes the list, as one elsewhere does.
            stage.click_part(id, ControlPart::Body, NONE);
            assert_eq!(stage.control.list_items().1, Some(2));
            stage.click_part(id, ControlPart::Body, NONE);
            assert!(!stage.control.is_list_open());
            stage.click_part(id, ControlPart::Body, NONE);
            assert!(stage.control.is_list_open());
            stage.click("A9");
            assert!(!stage.control.is_list_open());
            stage.close();
        });
    }

    #[test]
    fn a_scroll_bar_counts() {
        run(|| {
            let (stage, id) = stage(ControlKind::ScrollBar, (200, 17), |bar| {
                bar.is_horizontal = true;
                (bar.maximum, bar.step, bar.page) = (50, 2, 10);
            });
            stage.click_part(id, ControlPart::More, NONE);
            stage.click_part(id, ControlPart::More, NONE);
            stage.click_part(id, ControlPart::After, NONE);
            assert_eq!(stage.shown("B1"), "14");
            stage.click_part(id, ControlPart::Before, NONE);
            stage.click_part(id, ControlPart::Less, NONE);
            assert_eq!(stage.shown("B1"), "2");
            // The thumb goes to the end, and that is one step.
            let thumb = stage.control.place_in_control(id, ControlPart::Thumb).unwrap();
            stage.drag(thumb, Point::new(thumb.x + 400.0, thumb.y), NONE);
            assert_eq!(stage.shown("B1"), "50");
            stage.key(Key::Z, CONTROL);
            assert_eq!(stage.shown("B1"), "2");
            stage.close();
        });
    }

    #[test]
    fn a_button_asks_for_its_macro() {
        run(|| {
            let (stage, id) = stage(ControlKind::Button, (96, 30), |button| button.macro_name = "Refresh".into());
            let asked = Rc::new(std::cell::RefCell::new(Vec::new()));
            let known = asked.clone();
            let _requests = stage.control.requested(move |request| known.borrow_mut().push(request.clone()));
            stage.click_part(id, ControlPart::Body, NONE);
            assert_eq!(*asked.borrow(), [GridRequest::RunMacro("Refresh".into(), id)]);
            stage.close();
        });
    }

    #[test]
    fn a_screen_reader_uses_controls() {
        run(|| {
            let (stage, id) = stage(ControlKind::DropDown, (120, 22), |list| list.source = formula("$A$1:$A$4"));
            let peer = ControlAutomationPeer::create_peer_for_element(&stage.control);
            let child = peer.get_children().iter().find(|child| child.get_name() == "Drop Down 1").unwrap().clone();
            assert_eq!(child.get_automation_control_type(), ferroui_controls::automation::peers::AutomationControlType::ComboBox);
            assert!(stage.control.set_value_of_control(id, "West"));
            assert!(!stage.control.set_value_of_control(id, "Nowhere"));
            assert_eq!(stage.shown("B1"), "4");
            stage.close();
        });
    }
}
