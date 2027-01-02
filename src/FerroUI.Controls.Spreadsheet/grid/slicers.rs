//! Slicers: a click on a button filters, and the list scrolls in its frame.

use super::drawings::DrawingFrame;
use super::pointer::{Drag, Keys};
use super::{GridRequest, SpreadsheetGrid};
use ferroui_base::input::Key;
use ferroui_base::{Point, Rect, Vector};
use ferroui_spreadsheet_core::drawing::DrawingContent;
use ferroui_spreadsheet_core::slicer::Slicer;
use ferroui_spreadsheet_rendering::{PaintedSlicer, SlicerPart, SlicerView};
use std::rc::Rc;
use std::sync::Arc;

/// What a press on a slicer began.
#[derive(Clone, Copy, Debug)]
pub(super) struct SlicerDrag {
    id: u32,
    kind: SlicerDragKind,
}

#[derive(Clone, Copy, Debug)]
enum SlicerDragKind {
    /// Buttons from one to another. `adds` says whether the others stay as they are.
    Items { from: usize, to: usize, adds: bool },
    /// The thumb of the scroll bar: where it was taken, and the row that was at the top.
    Thumb { start: Point, row: u32 },
    /// A button of the header, which does something when it is let go.
    Button { part: SlicerPart },
}

impl SpreadsheetGrid {
    /// The selected drawing, when it is one slicer.
    pub(crate) fn selected_slicer(&self) -> Option<(u32, Arc<Slicer>)> {
        let [id] = self.selected_drawings()[..] else { return None };
        self.slicer(id).map(|slicer| (id, slicer))
    }

    fn slicer(&self, id: u32) -> Option<Arc<Slicer>> {
        let content = self.read(|_, sheet| {
            let drawing = sheet.drawings.iter().find(|drawing| drawing.id == id)?;
            match &drawing.content {
                DrawingContent::Slicer(slicer) => Some(slicer.clone()),
                _ => None,
            }
        });
        content.flatten()
    }

    /// Whether a drawing stays where it is, as a locked slicer and the chart of a chart sheet do.
    pub(super) fn is_fixed(&self, id: u32) -> bool {
        self.shows_chart_sheet() || self.slicer(id).is_some_and(|slicer| slicer.is_position_locked)
    }

    /// A slicer as it is shown.
    pub(crate) fn painted_slicer(&self, id: u32) -> Option<Rc<PaintedSlicer>> {
        self.slicer(id)?;
        self.scene.borrow_mut().as_mut()?.painted(id)?.slicer.clone()
    }

    /// The point of the grid that a place of a slicer is at, in pixels at 100 % from its corner.
    #[cfg(test)]
    pub(crate) fn place_in_slicer(&self, id: u32, at: Point) -> Option<Point> {
        let (frame, size) = (self.frame_of(id)?, self.size_of(id)?);
        Some(frame.at(at.x / size.width * 2.0 - 1.0, at.y / size.height * 2.0 - 1.0))
    }

    /// The slicer in front at a point, with the part of it.
    pub(super) fn slicer_at(&self, at: Point) -> Option<(u32, SlicerPart)> {
        let (id, point) = self.scene.borrow().as_ref()?.drawing_at(at).map(|(place, point)| (place.id, point))?;
        Some((id, self.painted_slicer(id)?.hit(point)))
    }

    fn change_slicer_view(&self, id: u32, change: impl FnOnce(&mut SlicerView)) -> bool {
        let is_changed = {
            let mut scene = self.scene.borrow_mut();
            let Some(scene) = scene.as_mut() else { return false };
            let mut view = scene.slicer_view(id);
            change(&mut view);
            scene.set_slicer_view(id, view)
        };
        if is_changed {
            self.update_scene();
        }
        is_changed
    }

    /// Shows what the pointer is over.
    pub(super) fn hover_slicer(&self, at: Option<Point>) {
        let now = at.filter(|_| !self.is_read_only.get()).and_then(|at| self.slicer_at(at));
        let now = now.filter(|(_, part)| *part != SlicerPart::Frame);
        let before = self.hovered_slicer.replace(now.map(|(id, _)| id));
        if let Some(id) = before.filter(|id| now.is_none_or(|(now, _)| now != *id)) {
            self.change_slicer_view(id, |view| view.hovered = None);
        }
        if let Some((id, part)) = now {
            self.change_slicer_view(id, |view| view.hovered = Some(part));
        }
    }

    /// What a press does to a slicer. Says whether it was on a button or on the scroll bar: the rest
    /// of it is moved.
    pub(super) fn press_slicer(&self, at: Point, keys: Keys) -> bool {
        let Some((id, part)) = self.slicer_at(at).filter(|(_, part)| *part != SlicerPart::Frame) else { return false };
        let Some(painted) = self.painted_slicer(id) else { return false };
        self.end_shape_text();
        self.focus_cells();
        self.select_drawings(&[id]);
        let kind = match part {
            SlicerPart::Frame => return false,
            SlicerPart::Several | SlicerPart::Clear => SlicerDragKind::Button { part },
            SlicerPart::Thumb => SlicerDragKind::Thumb { start: at, row: painted.first_row },
            SlicerPart::Above | SlicerPart::Below => {
                let step = painted.shown_rows.max(1);
                self.scroll_slicer(id, if part == SlicerPart::Above { -i64::from(step) } else { i64::from(step) });
                return true;
            }
            SlicerPart::Item(item) => {
                let last = self.last_sliced.get().filter(|(known, _)| *known == id && keys.shift);
                let from = last.map_or(item, |(_, item)| item);
                let adds = (keys.command || painted.view.adds) && !keys.shift;
                self.change_slicer_view(id, |view| view.marked = Some((from, item)));
                SlicerDragKind::Items { from, to: item, adds }
            }
        };
        self.start_drag(Drag::Slicer(SlicerDrag { id, kind }));
        true
    }

    pub(super) fn drag_slicer(&self, at: Point) {
        let drag = match &*self.drag.borrow() {
            Drag::Slicer(drag) => *drag,
            _ => return,
        };
        let kind = match drag.kind {
            SlicerDragKind::Items { from, adds, .. } => {
                let Some((_, SlicerPart::Item(to))) = self.slicer_at(at).filter(|(id, _)| *id == drag.id) else { return };
                self.change_slicer_view(drag.id, |view| view.marked = Some((from, to)));
                SlicerDragKind::Items { from, to, adds }
            }
            SlicerDragKind::Thumb { start, row } => {
                let Some(painted) = self.painted_slicer(drag.id) else { return };
                let row = painted.row_after(row, (at.y - start.y) / self.cells_zoom());
                self.change_slicer_view(drag.id, |view| view.first_row = Some(row));
                return;
            }
            SlicerDragKind::Button { .. } => return,
        };
        if let Drag::Slicer(known) = &mut *self.drag.borrow_mut() {
            known.kind = kind;
        }
    }

    pub(super) fn release_slicer(&self, drag: &SlicerDrag, at: Point) {
        self.end_slicer_drag(drag);
        match drag.kind {
            SlicerDragKind::Items { from, to, adds } => {
                self.last_sliced.set(Some((drag.id, from)));
                let items = from.min(to)..=from.max(to);
                self.slice_items(drag.id, adds, &items.collect::<Vec<_>>());
            }
            SlicerDragKind::Button { part } => {
                if self.slicer_at(at) == Some((drag.id, part)) {
                    match part {
                        SlicerPart::Clear => _ = self.clear_slicer(drag.id),
                        _ => _ = self.change_slicer_view(drag.id, |view| view.adds = !view.adds),
                    }
                    self.raise_state();
                }
            }
            SlicerDragKind::Thumb { .. } => {}
        }
    }

    pub(super) fn end_slicer_drag(&self, drag: &SlicerDrag) {
        self.change_slicer_view(drag.id, |view| view.marked = None);
    }

    /// Chooses items of a slicer: these alone, or beside the others, where one that was chosen is
    /// left out.
    fn slice_items(&self, id: u32, adds: bool, items: &[usize]) {
        let Some(painted) = self.painted_slicer(id) else { return };
        let is_chosen = |index: usize, was: bool| match (adds, items.contains(&index)) {
            (true, true) if items.len() == 1 => !was,
            (true, is_in) => was || is_in,
            (false, is_in) => is_in,
        };
        let known = painted.items.iter().enumerate();
        let chosen: Vec<usize> = known.filter(|(at, item)| is_chosen(*at, item.is_selected)).map(|(at, _)| at).collect();
        let is_same = painted.items.iter().enumerate().all(|(at, item)| item.is_selected == chosen.contains(&at));
        if !is_same {
            self.request(&GridRequest::Slice(painted.slicer.cache.clone(), chosen));
        }
    }

    /// Takes the filter of a slicer away.
    pub(crate) fn clear_slicer(&self, id: u32) -> bool {
        let Some(painted) = self.painted_slicer(id).filter(|painted| painted.is_filtered()) else { return false };
        self.request(&GridRequest::Slice(painted.slicer.cache.clone(), Vec::new()));
        true
    }

    /// Whether clicks on a slicer add items to the chosen ones.
    pub(crate) fn slicer_adds(&self, id: u32) -> bool {
        self.scene.borrow().as_ref().is_some_and(|scene| scene.slicer_view(id).adds)
    }

    pub(crate) fn set_slicer_adds(&self, id: u32, adds: bool) {
        self.change_slicer_view(id, |view| view.adds = adds);
        self.raise_state();
    }

    fn scroll_slicer(&self, id: u32, rows: i64) -> bool {
        let Some(painted) = self.painted_slicer(id) else { return false };
        let row = (i64::from(painted.first_row) + rows).clamp(0, i64::from(painted.last_row())) as u32;
        row != painted.first_row && self.change_slicer_view(id, |view| view.first_row = Some(row))
    }

    /// Scrolls the slicer under the pointer. Says whether it has something to scroll.
    pub(super) fn wheel_slicer(&self, at: Point, delta: Vector) -> bool {
        let Some((id, _)) = self.slicer_at(at) else { return false };
        let is_scrollable = self.painted_slicer(id).is_some_and(|painted| painted.last_row() > 0);
        if is_scrollable && delta.y != 0.0 {
            self.scroll_slicer(id, (-delta.y * 3.0).round() as i64);
            self.hover_slicer(Some(at));
        }
        is_scrollable
    }

    /// What a key does to the selected slicer: Enter goes to its buttons, and the arrows go through
    /// them. Enter or the space bar chooses one alone, with the command key beside the others.
    pub(super) fn slicer_key(&self, key: Key, command: bool) -> Option<bool> {
        let (id, _) = self.selected_slicer().filter(|_| !self.is_read_only.get())?;
        let painted = self.painted_slicer(id).filter(|painted| !painted.items.is_empty())?;
        let Some(now) = painted.view.focused.map(|at| at.min(painted.items.len() - 1)) else {
            let is_entered = matches!(key, Key::Enter | Key::F2) && !command;
            return is_entered.then(|| {
                let first = painted.items.iter().position(|item| item.is_selected).filter(|_| painted.is_filtered());
                self.focus_item(id, Some(first.unwrap_or(0)));
                true
            });
        };
        let (columns, last) = (painted.slicer.columns.max(1) as usize, painted.items.len() - 1);
        let goal = match key {
            Key::Left => now.saturating_sub(1),
            Key::Right => now + 1,
            Key::Up => now.checked_sub(columns).unwrap_or(now),
            Key::Down if now + columns <= last => now + columns,
            Key::Down => now,
            Key::Home => 0,
            Key::End => last,
            Key::PageUp => now.saturating_sub(columns * painted.shown_rows.max(1) as usize),
            Key::PageDown => now + columns * painted.shown_rows.max(1) as usize,
            Key::Enter | Key::Space => {
                self.slice_items(id, command || painted.view.adds, &[now]);
                return Some(true);
            }
            Key::Escape => {
                self.focus_item(id, None);
                return Some(true);
            }
            _ => return None,
        };
        self.focus_item(id, Some(goal.min(last)));
        Some(true)
    }

    /// The keys are not for the buttons of the selected slicer any more.
    pub(super) fn leave_slicer(&self) {
        if let Some((id, _)) = self.selected_slicer() {
            self.change_slicer_view(id, |view| view.focused = None);
        }
    }

    fn focus_item(&self, id: u32, item: Option<usize>) {
        let row = item.zip(self.painted_slicer(id)).map(|(item, painted)| painted.row_showing(item));
        self.change_slicer_view(id, |view| {
            view.focused = item;
            view.first_row = row.or(view.first_row);
        });
    }

    /// The buttons of a slicer that are seen, with their places in the grid.
    pub(crate) fn slicer_buttons(&self, id: u32) -> Vec<(usize, Rect)> {
        let (Some(painted), Some(frame)) = (self.painted_slicer(id), self.bounds_of_drawing(id)) else { return Vec::new() };
        let zoom = self.cells_zoom();
        let place = |item: usize| {
            let area = painted.button(item)?;
            let at = Rect::new(frame.x + area.x * zoom, frame.y + area.y * zoom, area.width * zoom, area.height * zoom);
            Some((item, at))
        };
        (0..painted.items.len()).filter_map(place).collect()
    }

    /// Chooses an item of a slicer alone, or adds it to the others or takes it away from them.
    pub(crate) fn choose_item(&self, id: u32, item: usize, is_wanted: Option<bool>) {
        let known = self.painted_slicer(id).and_then(|painted| Some(painted.items.get(item)?.is_selected));
        if known.is_some_and(|known| is_wanted != Some(known)) && !self.is_read_only.get() {
            self.slice_items(id, is_wanted.is_some(), &[item]);
        }
    }

    /// Whether the handles of a drawing size it.
    pub(super) fn has_handles(&self, id: u32) -> bool {
        !self.is_read_only.get() && !self.is_fixed(id)
    }

    /// The frames of the drawings that can be moved.
    pub(super) fn movable_frames(&self) -> Vec<(u32, DrawingFrame)> {
        let movable = self.selected_drawings().into_iter().filter(|id| !self.is_fixed(*id));
        movable.filter_map(|id| Some((id, self.frame_of(id)?))).collect()
    }
}
