//! Selecting, moving, sizing and turning pictures, shapes and charts on the cells.

use super::pointer::{Drag, Keys};
use super::{GridRequest, SpreadsheetGrid};
use ferroui_base::input::{Key, StandardCursorType};
use ferroui_base::{Point, Rect, Vector};
use ferroui_spreadsheet_core::drawing::{Anchor, Drawing, DrawingContent};
use ferroui_spreadsheet_core::EditError;
use ferroui_spreadsheet_rendering::{anchor_at, SheetLayout, SlicerPart};
use std::sync::Arc;

/// The distance of the handle that turns a drawing from its edge.
const TURN_DISTANCE: f64 = 22.0;
/// How near to the middle of a handle the pointer has to be.
const REACH: f64 = 7.0;
/// The smallest side of a drawing in pixels.
const SMALLEST: f64 = 3.0;

/// A handle of a drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum DrawingHandle {
    /// A corner or a side: which way it makes the drawing larger, -1, 0 or 1 across and down.
    Size {
        id: u32,
        across: i8,
        down: i8,
    },
    Turn {
        id: u32,
    },
}

/// A drawing as it is on the screen: a rectangle that is turned around its middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DrawingFrame {
    pub center: Point,
    pub width: f64,
    pub height: f64,
    /// Clockwise, in degrees.
    pub angle: f64,
}

fn turned(vector: Vector, degrees: f64) -> Vector {
    let (sine, cosine) = degrees.to_radians().sin_cos();
    Vector::new(vector.x * cosine - vector.y * sine, vector.x * sine + vector.y * cosine)
}

impl DrawingFrame {
    /// A place of the frame: -1 to 1 across and down.
    pub fn at(&self, across: f64, down: f64) -> Point {
        self.center + turned(Vector::new(across * self.width / 2.0, down * self.height / 2.0), self.angle)
    }

    /// The handle that turns it.
    pub fn turn_handle(&self) -> Point {
        self.center + turned(Vector::new(0.0, -self.height / 2.0 - TURN_DISTANCE), self.angle)
    }

    pub fn corners(&self) -> [Point; 4] {
        [self.at(-1.0, -1.0), self.at(1.0, -1.0), self.at(1.0, 1.0), self.at(-1.0, 1.0)]
    }

    /// The upright rectangle around it: left, top, right and bottom.
    pub fn around(&self) -> [f64; 4] {
        let corners = self.corners();
        let least = |of: fn(&Point) -> f64| corners.iter().map(of).fold(f64::INFINITY, f64::min);
        let most = |of: fn(&Point) -> f64| corners.iter().map(of).fold(f64::NEG_INFINITY, f64::max);
        [least(|at| at.x), least(|at| at.y), most(|at| at.x), most(|at| at.y)]
    }

    fn moved(self, by: Vector) -> Self {
        Self { center: self.center + by, ..self }
    }

    /// The frame after one of its handles was moved.
    fn sized(self, (across, down): (i8, i8), by: Vector, keeps_shape: bool, is_centered: bool) -> Self {
        let own = turned(by, -self.angle);
        let times = if is_centered { 2.0 } else { 1.0 };
        let mut width = (self.width + own.x * f64::from(across) * times).max(SMALLEST);
        let mut height = (self.height + own.y * f64::from(down) * times).max(SMALLEST);
        if keeps_shape && across != 0 && down != 0 && self.width > 0.0 && self.height > 0.0 {
            let factor = (width / self.width).max(height / self.height);
            (width, height) = (self.width * factor, self.height * factor);
        }
        if is_centered {
            return Self { width, height, ..self };
        }
        // The side across from the handle stays.
        let grown = Vector::new((width - self.width) * f64::from(across) / 2.0, (height - self.height) * f64::from(down) / 2.0);
        Self { center: self.center + turned(grown, self.angle), width, height, ..self }
    }

    /// The frame turned toward a point, in steps of 15 degrees with Shift.
    fn turned_to(self, point: Point, is_stepped: bool) -> Self {
        let to = point - self.center;
        let angle = to.x.atan2(-to.y).to_degrees().rem_euclid(360.0);
        Self { angle: if is_stepped { (angle / 15.0).round() * 15.0 } else { angle.round() } % 360.0, ..self }
    }
}

impl SpreadsheetGrid {
    /// The selected pictures, shapes and charts.
    pub fn selected_drawings(&self) -> Vec<u32> {
        self.selected_drawings.borrow().clone()
    }

    /// Selects drawings, or nothing of them: then the keys are for the cells again.
    pub fn select_drawings(&self, ids: &[u32]) {
        let own = self.sheet_chart();
        let ids = own.as_ref().map_or(ids, std::slice::from_ref);
        if *self.selected_drawings.borrow() == ids {
            return;
        }
        self.end_shape_text();
        self.leave_slicer();
        ids.clone_into(&mut self.selected_drawings.borrow_mut());
        *self.cells_behind.borrow_mut() = self.session().map(|session| session.selection()).unwrap_or_default();
        self.chart_part.set(None);
        self.diagram_node.take();
        self.show_cell_in_bar();
        self.update_overlay();
        self.raise_state();
    }

    pub(super) fn forget_lost_drawings(&self) {
        let known = self.read(|_, sheet| sheet.drawings.iter().map(|drawing| drawing.id).collect::<Vec<_>>()).unwrap_or_default();
        let selected = self.selected_drawings();
        if selected.iter().any(|id| !known.contains(id)) {
            let rest: Vec<u32> = selected.into_iter().filter(|id| known.contains(id)).collect();
            *self.selected_drawings.borrow_mut() = rest;
            self.raise_state();
        }
    }

    /// The drawing at a point, the one in front first.
    /// The macro of a shape, a picture or a chart.
    pub(super) fn macro_of(&self, id: u32) -> Option<Arc<str>> {
        self.read(|_, sheet| {
            let drawing = sheet.drawings.iter().find(|drawing| drawing.id == id)?;
            crate::charts::object_of(drawing)?.macro_name().map(Arc::from)
        })
        .flatten()
    }

    /// Whether a click with these keys runs the macro of a drawing. With Ctrl or Shift, and with the
    /// arrow for objects, the drawing is selected.
    pub(super) fn runs_macro(&self, id: u32, keys: Keys) -> bool {
        let is_plain = !keys.shift && !keys.command && !self.picks_drawings.get();
        is_plain && !self.selected_drawings().contains(&id) && self.macro_of(id).is_some()
    }

    pub(super) fn drawing_under(&self, at: Point) -> Option<u32> {
        self.scene.borrow().as_ref()?.drawing_at(at).map(|(place, _)| place.id)
    }

    /// Where a drawing is in the grid.
    pub(crate) fn bounds_of_drawing(&self, id: u32) -> Option<Rect> {
        let corners = self.frame_of(id)?.corners();
        let least = |of: fn(&Point) -> f64| corners.iter().map(of).fold(f64::INFINITY, f64::min);
        let most = |of: fn(&Point) -> f64| corners.iter().map(of).fold(f64::NEG_INFINITY, f64::max);
        let (left, top) = (least(|corner| corner.x), least(|corner| corner.y));
        Some(Rect::new(left, top, most(|corner| corner.x) - left, most(|corner| corner.y) - top))
    }

    pub(super) fn frame_of(&self, id: u32) -> Option<DrawingFrame> {
        let scene = self.scene.borrow();
        let scene = scene.as_ref()?;
        let view = scene.view()?;
        let place = scene.drawing_places().iter().find(|place| place.id == id)?;
        let unit = view.unit();
        let scale = view.sheet.scale.pixels() * unit;
        let center = Point::new(place.size.width / 2.0, place.size.height / 2.0) * place.matrix;
        let angle = self.read(|_, sheet| {
            sheet.drawings.iter().find(|drawing| drawing.id == id).map(|drawing| f64::from(drawing.rotation) / 60_000.0)
        })??;
        Some(DrawingFrame {
            center: self.place_in_grid(center)?,
            width: place.size.width * scale,
            height: place.size.height * scale,
            angle,
        })
    }

    /// A place of the worksheet in device pixels, in the grid. Drawings are in the pane that scrolls.
    pub(super) fn place_in_grid(&self, place: Point) -> Option<Point> {
        let view = self.layout()?;
        let unit = view.unit();
        let (columns, rows) = view.single();
        let band = |bands: &[ferroui_spreadsheet_rendering::Band], at: f64| {
            let is_in =
                |band: &&ferroui_spreadsheet_rendering::Band| at >= band.origin as f64 && at < (band.origin + band.length) as f64;
            let own = bands.iter().find(is_in).or(bands.last())?;
            Some(own.at as f64 + at - own.origin as f64)
        };
        let x = if view.sheet.is_mirrored { view.size.0 as f64 - band(&columns, -place.x)? } else { band(&columns, place.x)? };
        Some(Point::new(x * unit, band(&rows, place.y)? * unit))
    }

    /// The size of a drawing in pixels at 100%.
    pub(crate) fn size_of(&self, id: u32) -> Option<ferroui_base::Size> {
        let (frame, zoom) = (self.frame_of(id)?, self.cells_zoom());
        Some(ferroui_base::Size::new(frame.width / zoom, frame.height / zoom))
    }

    fn handle_at(&self, at: Point) -> Option<DrawingHandle> {
        for id in self.selected_drawings().into_iter().filter(|id| self.has_handles(*id)) {
            let Some(frame) = self.frame_of(id) else {
                continue;
            };
            let is_near = |point: Point| Point::distance(point, at) <= REACH;
            if self.can_turn(id) && is_near(frame.turn_handle()) {
                return Some(DrawingHandle::Turn { id });
            }
            for (across, down) in HANDLES {
                if is_near(frame.at(f64::from(across), f64::from(down))) {
                    return Some(DrawingHandle::Size { id, across, down });
                }
            }
        }
        None
    }

    /// Charts, slicers and form controls stay upright.
    pub(crate) fn can_turn(&self, id: u32) -> bool {
        let is_upright = |drawing: &Drawing| {
            matches!(drawing.content, DrawingContent::Slicer(_) | DrawingContent::Control(_)) || crate::charts::is_chart(drawing)
        };
        self.read(|_, sheet| sheet.drawings.iter().find(|drawing| drawing.id == id).is_some_and(|drawing| !is_upright(drawing)))
            == Some(true)
    }

    /// What a press does to drawings. Says whether it was on one.
    pub(super) fn press_drawing(&self, at: Point, clicks: i32, keys: Keys) -> bool {
        if let Some(handle) = self.handle_at(at) {
            self.end_shape_text();
            self.start_drag(Drag::Drawing { handle, start: at, now: at, keeps_shape: false, is_centered: false });
            return true;
        }
        let Some(id) = self.drawing_under(at) else {
            if self.picks_drawings.get() {
                self.start_drag(Drag::Marquee { start: at, now: at });
                return true;
            }
            if !self.selected_drawings().is_empty() {
                self.select_drawings(&[]);
            }
            if self.shows_chart_sheet() {
                self.focus_cells();
                self.select_chart_part(None);
                return true;
            }
            return false;
        };
        if self.edit_mode().is_some() && (self.is_pointing() || !self.finish_edit()) {
            return false;
        }
        if self.is_used_by_press(id, keys) {
            self.press_control(id, at, keys);
            return true;
        }
        if self.runs_macro(id, keys) {
            self.start_drag(Drag::Macro(id));
            return true;
        }
        if self.press_shape_text(id, at, clicks, keys) || !self.is_read_only.get() && self.press_slicer(at, keys) {
            return true;
        }
        self.end_shape_text();
        self.focus_cells();
        let mut selected = self.selected_drawings();
        if selected == [id] && !keys.shift && !keys.command && (self.press_chart(at, clicks) || self.press_diagram(at, clicks)) {
            return true;
        }
        let mut then = None;
        if keys.shift || keys.command {
            match selected.iter().position(|known| *known == id) {
                Some(place) if keys.shift => drop(selected.remove(place)),
                Some(_) => {}
                None => selected.push(id),
            }
            self.select_drawings(&selected);
        } else if selected.contains(&id) {
            then = (selected.len() > 1).then_some(id);
        } else {
            self.select_drawings(&[id]);
            if self.press_field_button(at) {
                return true;
            }
        }
        if clicks == 2 && self.slicer_at(at).is_none() {
            if !self.type_in_shape(id, false, Some(at)) {
                self.request(&GridRequest::OpenDrawing(id));
            }
            return true;
        }
        if !self.is_read_only.get() && self.selected_drawings().contains(&id) && !self.is_fixed(id) {
            self.start_drag(Drag::Drawings { start: at, now: at, is_moved: false, copies: false, then });
        }
        true
    }

    /// Whether a press beside the drawings begins a rectangle that selects them.
    pub fn picks_drawings(&self) -> bool {
        self.picks_drawings.get()
    }

    pub fn set_picks_drawings(&self, value: bool) {
        self.picks_drawings.set(value);
        self.raise_state();
    }

    /// Whether a click on a result of a pivot table writes `GETPIVOTDATA` into a formula, which finds
    /// the result also when the table changes, or the reference of the cell.
    pub fn writes_pivot_queries(&self) -> bool {
        self.writes_pivot_queries.get()
    }

    pub fn set_writes_pivot_queries(&self, value: bool) {
        self.writes_pivot_queries.set(value);
        self.raise_state();
    }

    pub(super) fn select_drawings_in(&self, area: Rect) {
        let ids: Vec<u32> = {
            let scene = self.scene.borrow();
            scene.as_ref().map(|scene| scene.drawing_places().iter().map(|place| place.id).collect()).unwrap_or_default()
        };
        let inside = ids
            .into_iter()
            .filter(|id| self.frame_of(*id).is_some_and(|frame| frame.corners().into_iter().all(|corner| area.contains(corner))));
        self.select_drawings(&inside.collect::<Vec<_>>());
    }

    pub(super) fn drawing_cursor(&self, at: Point) -> Option<StandardCursorType> {
        if self.is_placing() {
            return Some(StandardCursorType::Cross);
        }
        if let Some(handle) = self.handle_at(at) {
            return Some(match handle {
                DrawingHandle::Turn { .. } => StandardCursorType::Hand,
                DrawingHandle::Size { id, across, down } => {
                    let angle = self.frame_of(id).map_or(0.0, |frame| frame.angle);
                    let direction = turned(Vector::new(f64::from(across), f64::from(down)), angle);
                    let eighth = (direction.y.atan2(direction.x).to_degrees().rem_euclid(180.0) / 45.0).round() as i32 % 4;
                    match eighth {
                        0 => StandardCursorType::SizeWestEast,
                        1 => StandardCursorType::BottomRightCorner,
                        2 => StandardCursorType::SizeNorthSouth,
                        _ => StandardCursorType::BottomLeftCorner,
                    }
                }
            });
        }
        let id = self.drawing_under(at).filter(|_| !self.is_pointing());
        if self.shows_chart_sheet() {
            return Some(id.and_then(|_| self.chart_cursor(at)).unwrap_or(StandardCursorType::Arrow));
        }
        let id = id?;
        if self.has_text_cursor(id, at) {
            return Some(StandardCursorType::Ibeam);
        }
        if self.is_used_by_press(id, Keys::default()) || self.runs_macro(id, Keys::default()) {
            return Some(StandardCursorType::Hand);
        }
        if self.slicer_at(at).is_some_and(|(id, part)| part != SlicerPart::Frame || self.is_fixed(id)) {
            return Some(StandardCursorType::Arrow);
        }
        let part =
            if self.selected_drawings() == [id] { self.chart_cursor(at).or_else(|| self.diagram_cursor(at)) } else { None };
        Some(part.unwrap_or(StandardCursorType::SizeAll))
    }

    /// The frames of the drawings that are dragged, as they will be.
    pub(super) fn dragged_frames(&self) -> Vec<DrawingFrame> {
        match &*self.drag.borrow() {
            Drag::Drawings { start, now, is_moved: true, .. } => {
                let by = Vector::from(*now - *start);
                self.movable_frames().into_iter().map(|(_, frame)| frame.moved(by)).collect()
            }
            Drag::Drawing { handle, start, now, keeps_shape, is_centered } => self
                .changed_frame(*handle, *start, *now, *keeps_shape, *is_centered)
                .map(|(_, frame)| frame)
                .into_iter()
                .collect(),
            _ => Vec::new(),
        }
    }

    fn changed_frame(
        &self,
        handle: DrawingHandle,
        start: Point,
        now: Point,
        keeps_shape: bool,
        is_centered: bool,
    ) -> Option<(u32, DrawingFrame)> {
        Some(match handle {
            DrawingHandle::Turn { id } => (id, self.frame_of(id)?.turned_to(now, keeps_shape)),
            DrawingHandle::Size { id, across, down } => {
                // Pictures keep their shape at the corners by themselves.
                let keeps = keeps_shape != self.keeps_shape(id);
                (id, self.frame_of(id)?.sized((across, down), (now - start).into(), keeps, is_centered))
            }
        })
    }

    fn keeps_shape(&self, id: u32) -> bool {
        self.read(|_, sheet| sheet.drawings.iter().find(|drawing| drawing.id == id).is_some_and(crate::objects::is_picture))
            == Some(true)
    }

    /// The anchor of a drawing that has a frame in the grid.
    pub(super) fn anchor_in(&self, layout: &SheetLayout, frame: &DrawingFrame, like: &Anchor) -> Option<Anchor> {
        let (x, y) = {
            let scene = self.scene.borrow();
            let scene = scene.as_ref()?;
            let view = scene.view()?;
            let density = 1.0 / view.unit();
            let (columns, rows) = view.single();
            let (x, y) = (frame.center.x * density, frame.center.y * density);
            let x = if view.sheet.is_mirrored { view.size.0 as f64 - x } else { x };
            let along = |bands: &[ferroui_spreadsheet_rendering::Band], at: f64| {
                let is_in =
                    |band: &&ferroui_spreadsheet_rendering::Band| at >= band.at as f64 && at < (band.at + band.length) as f64;
                let own = bands.iter().find(is_in).or(bands.last())?;
                Some(at - own.at as f64 + own.origin as f64)
            };
            (along(&columns, x)?, along(&rows, y)?)
        };
        let density = layout.scale.density;
        let (mut width, mut height) = (frame.width * density, frame.height * density);
        // The place of a drawing that lies on its side is that of the upright one.
        if (45.0..135.0).contains(&(frame.angle % 180.0)) {
            std::mem::swap(&mut width, &mut height);
        }
        let (left, top) = ((x - width / 2.0).max(0.0), (y - height / 2.0).max(0.0));
        Some(anchor_at(layout, like, [left, top, left + width, top + height]))
    }

    /// Gives a drawing another size in pixels at 100 %, as a part of a step that is typed. Its corner
    /// at the left and top stays.
    pub(super) fn resize_joined(&self, id: u32, name: &'static str, step: &str, size: ferroui_base::Size) {
        let (Some(session), Some(layout), Some(frame)) = (self.session(), self.sheet_layout(), self.frame_of(id)) else {
            return;
        };
        let (width, height) = (size.width * self.cells_zoom(), size.height * self.cells_zoom());
        let grown = Vector::new((width - frame.width) / 2.0, (height - frame.height) / 2.0);
        let frame = DrawingFrame { center: frame.center + turned(grown, frame.angle), width, height, ..frame };
        let like = self.read(|_, sheet| sheet.drawings.iter().find(|drawing| drawing.id == id).map(|drawing| drawing.anchor));
        let anchor = like.flatten().and_then(|like| self.anchor_in(&layout, &frame, &like));
        if let Some(anchor) = anchor {
            let sheet = session.active_sheet();
            session.edit_joined(name, step, |workbook| workbook.change_drawings(sheet, &[id], |drawing| drawing.anchor = anchor));
        }
    }

    fn change_frames(&self, name: &'static str, frames: &[(u32, DrawingFrame)], copies: bool) {
        let (Some(session), Some(layout)) = (self.session(), self.sheet_layout()) else {
            return;
        };
        let sheet = session.active_sheet();
        let known: Vec<Drawing> = self.read(|_, sheet| sheet.drawings.to_vec()).unwrap_or_default();
        let mut changed = Vec::new();
        for (id, frame) in frames {
            let Some(drawing) = known.iter().find(|drawing| drawing.id == *id) else {
                continue;
            };
            let Some(anchor) = self.anchor_in(&layout, frame, &drawing.anchor) else {
                continue;
            };
            changed.push((*id, anchor, (frame.angle * 60_000.0).round() as i32, drawing.clone()));
        }
        let added = session.edit(name, None, |workbook| {
            if copies {
                let copied = changed.iter().map(|(_, anchor, rotation, drawing)| {
                    workbook.add_drawing(sheet, Drawing { anchor: *anchor, rotation: *rotation, ..drawing.clone() })
                });
                return copied.collect::<Result<Vec<u32>, EditError>>();
            }
            for (id, anchor, rotation, _) in &changed {
                workbook.change_drawings(sheet, &[*id], |drawing| (drawing.anchor, drawing.rotation) = (*anchor, *rotation))?;
            }
            Ok(Vec::new())
        });
        if let Some(added) = added.filter(|added| !added.is_empty()) {
            self.select_drawings(&added);
        }
    }

    /// Changes where the selected drawings are, from all of their frames at once.
    pub(crate) fn place_drawings(&self, name: &'static str, change: impl Fn(&mut [(u32, DrawingFrame)])) {
        let frames = self.selected_drawings().into_iter().filter_map(|id| Some((id, self.frame_of(id)?)));
        let mut frames: Vec<_> = frames.collect();
        change(&mut frames);
        self.change_frames(name, &frames, false);
    }

    /// How far a drawing is turned, in degrees.
    pub(crate) fn angle_of(&self, id: u32) -> Option<f64> {
        self.frame_of(id).map(|frame| (frame.angle * 100.0).round() / 100.0)
    }

    /// Makes the selected drawings as wide or as high as said, in pixels at 100%. Their corner at the
    /// left and top stays, and pictures keep their shape.
    pub(crate) fn size_drawings(&self, is_width: bool, pixels: f64) {
        let length = pixels * self.cells_zoom();
        let known: Vec<(u32, bool)> = self.selected_drawings().into_iter().map(|id| (id, self.keeps_shape(id))).collect();
        self.place_drawings("Resize Object", |frames| {
            for (id, frame) in frames {
                let (width, height) = (frame.width.max(1e-6), frame.height.max(1e-6));
                let keeps = known.iter().any(|(known, keeps)| known == id && *keeps);
                let (new_width, new_height) = match (is_width, keeps) {
                    (true, true) => (length, height * length / width),
                    (true, false) => (length, height),
                    (false, true) => (width * length / height, length),
                    (false, false) => (width, length),
                };
                let grown = Vector::new((new_width - frame.width) / 2.0, (new_height - frame.height) / 2.0);
                *frame = DrawingFrame {
                    center: frame.center + turned(grown, frame.angle),
                    width: new_width,
                    height: new_height,
                    ..*frame
                };
            }
        });
    }

    /// Makes drawings as wide as said, in pixels at 100%. Their left side stays.
    pub(crate) fn set_drawing_widths(&self, name: &'static str, widths: &[(u32, f64)]) {
        self.place_drawings(name, |frames| {
            for (id, frame) in frames {
                let Some((_, width)) = widths.iter().find(|(known, _)| known == id) else { continue };
                let width = width * self.cells_zoom();
                frame.center.x += (width - frame.width) / 2.0;
                frame.width = width;
            }
        });
    }

    /// Turns the selected drawings, other than charts, to an angle.
    pub(crate) fn set_drawing_angle(&self, degrees: f64) {
        let frames = self.selected_drawings().into_iter().filter(|id| self.can_turn(*id));
        let frames = frames.filter_map(|id| Some((id, DrawingFrame { angle: degrees, ..self.frame_of(id)? })));
        self.change_frames("Rotate Object", &frames.collect::<Vec<_>>(), false);
    }

    /// Turns the selected drawings, other than charts.
    pub(crate) fn turn_drawings(&self, degrees: f64) {
        let frames = self.selected_drawings().into_iter().filter(|id| self.can_turn(*id));
        let frames = frames.filter_map(|id| {
            let frame = self.frame_of(id)?;
            Some((id, DrawingFrame { angle: (frame.angle + degrees).rem_euclid(360.0), ..frame }))
        });
        self.change_frames("Rotate Object", &frames.collect::<Vec<_>>(), false);
    }

    pub(super) fn move_drawings(&self, by: Vector, copies: bool) {
        let frames = self.movable_frames().into_iter().map(|(id, frame)| (id, frame.moved(by)));
        let frames: Vec<_> = frames.collect();
        self.change_frames(if copies { "Copy Object" } else { "Move Object" }, &frames, copies);
    }

    pub(super) fn size_drawing(&self, handle: DrawingHandle, start: Point, now: Point, keeps_shape: bool, is_centered: bool) {
        if start == now {
            return;
        }
        if let Some(changed) = self.changed_frame(handle, start, now, keeps_shape, is_centered) {
            let name = if matches!(handle, DrawingHandle::Turn { .. }) { "Rotate Object" } else { "Resize Object" };
            self.change_frames(name, &[changed], false);
        }
    }

    /// What a key does to the selected drawings; `None` where it is for the cells.
    pub(super) fn drawing_key(&self, key: Key, command: bool, shift: bool, alt: bool) -> Option<bool> {
        if let Some(is_done) = self.slicer_key(key, command) {
            return Some(is_done);
        }
        let step = if command { 1.0 } else { 8.0 };
        // The arrows go through the parts of a chart; with the command key they move it.
        let is_arrow = matches!(key, Key::Up | Key::Down | Key::Left | Key::Right);
        if self.chart_part().is_some() || (is_arrow && !command && self.shown_chart().is_some()) {
            match key {
                Key::Up | Key::Down => return Some(self.step_chart_part(key == Key::Down, false)),
                Key::Left | Key::Right => return Some(self.step_chart_part(key == Key::Left, true)),
                Key::Tab if !command && !alt => return Some(self.step_chart_part(shift, false)),
                Key::Delete | Key::Back => return Some(self.delete_chart_part()),
                _ => {}
            }
        }
        let is_step = is_arrow && !command || key == Key::Tab && !command && !alt && self.diagram_node().is_some();
        if is_step && self.shown_diagram().is_some() {
            return Some(self.step_diagram_node(matches!(key, Key::Up | Key::Left) || key == Key::Tab && shift));
        }
        if matches!(key, Key::Delete | Key::Back) && self.delete_diagram_node() {
            return Some(true);
        }
        let is_fixed = self.shows_chart_sheet();
        let by = match key {
            _ if is_fixed && (is_arrow || matches!(key, Key::Delete | Key::Back | Key::Tab)) => return Some(false),
            Key::Left => Vector::new(-step, 0.0),
            Key::Right => Vector::new(step, 0.0),
            Key::Up => Vector::new(0.0, -step),
            Key::Down => Vector::new(0.0, step),
            Key::Delete | Key::Back => {
                self.remove_drawings();
                return Some(true);
            }
            Key::Tab if !command && !alt => {
                let known = self.read(|_, sheet| {
                    sheet.drawings.iter().filter(|drawing| !drawing.is_hidden).map(|drawing| drawing.id).collect::<Vec<_>>()
                })?;
                let last = *self.selected_drawings.borrow().last()?;
                let place = known.iter().position(|id| *id == last)?;
                let count = known.len();
                self.select_drawings(&[known[if shift { (place + count - 1) % count } else { (place + 1) % count }]]);
                return Some(true);
            }
            Key::Escape => return None,
            Key::Enter | Key::F2 => {
                let last = *self.selected_drawings.borrow().last()?;
                self.request(&GridRequest::OpenDrawing(last));
                return Some(true);
            }
            _ => return None,
        };
        if self.is_read_only.get() {
            return Some(true);
        }
        if alt {
            let frames = self.selected_drawings().into_iter().filter_map(|id| {
                let frame = self.frame_of(id)?;
                Some((id, DrawingFrame { angle: (frame.angle + by.x.signum() * 15.0).rem_euclid(360.0), ..frame }))
            });
            let frames: Vec<_> = frames.filter(|(id, _)| self.can_turn(*id)).collect();
            self.change_frames("Rotate Object", &frames, false);
        } else if shift {
            let frames = self.selected_drawings().into_iter().filter_map(|id| {
                let frame = self.frame_of(id)?;
                Some((
                    id,
                    DrawingFrame {
                        width: (frame.width + by.x).max(SMALLEST),
                        height: (frame.height - by.y).max(SMALLEST),
                        ..frame
                    },
                ))
            });
            self.change_frames("Resize Object", &frames.collect::<Vec<_>>(), false);
        } else {
            self.move_drawings(by, false);
        }
        Some(true)
    }

    /// Removes the selected drawings.
    pub fn remove_drawings(&self) -> bool {
        let (Some(session), ids) = (self.session(), self.selected_drawings()) else {
            return false;
        };
        if ids.is_empty() || self.is_read_only.get() {
            return false;
        }
        let sheet = session.active_sheet();
        session.edit("Delete Object", None, |workbook| workbook.remove_drawings(sheet, &ids)).is_some()
    }
}

/// The handles that size a drawing.
pub(super) const HANDLES: [(i8, i8); 8] = [(-1, -1), (0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0)];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_side_across_from_the_handle_stays() {
        let frame = DrawingFrame { center: Point::new(50.0, 50.0), width: 40.0, height: 20.0, angle: 0.0 };
        let wider = frame.sized((1, 0), Vector::new(10.0, 99.0), false, false);
        assert_eq!((wider.width, wider.height, wider.center), (50.0, 20.0, Point::new(55.0, 50.0)));
        let both = frame.sized((-1, -1), Vector::new(-40.0, 0.0), true, false);
        assert_eq!((both.width, both.height, both.center), (80.0, 40.0, Point::new(30.0, 40.0)));
        let around = frame.sized((0, 1), Vector::new(0.0, 5.0), false, true);
        assert_eq!((around.height, around.center), (30.0, frame.center));
        // Turned by a quarter, its right side is at the bottom.
        let turned = DrawingFrame { angle: 90.0, ..frame }.sized((1, 0), Vector::new(0.0, 10.0), false, false);
        assert!((turned.width - 50.0).abs() < 1e-9 && (turned.center.y - 55.0).abs() < 1e-9);
    }

    #[test]
    fn a_frame_turns_toward_the_pointer() {
        let frame = DrawingFrame { center: Point::new(0.0, 0.0), width: 40.0, height: 20.0, angle: 0.0 };
        assert_eq!(frame.turned_to(Point::new(50.0, 0.0), false).angle, 90.0);
        assert_eq!(frame.turned_to(Point::new(50.0, 3.0), true).angle, 90.0);
        assert_eq!(frame.turned_to(Point::new(-1.0, -50.0), true).angle, 0.0);
    }
}
