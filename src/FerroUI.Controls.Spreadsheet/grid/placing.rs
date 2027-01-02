//! Drawing a new shape with the pointer.

use super::drawings::DrawingFrame;
use super::pointer::{Drag, Keys};
use super::{GridRequest, SpreadsheetGrid};
use crate::charts::free_drawing_name;
use ferroui_base::{Point, Rect};
use ferroui_spreadsheet_core::control::{ControlKind, FormControl};
use ferroui_spreadsheet_core::drawing::{Anchor, AnchorBehavior, Drawing, DrawingContent};
use ferroui_spreadsheet_xlsx::DrawingObject;
use std::sync::Arc;

/// A drawing that the pointer puts on the worksheet next.
pub(crate) struct NewDrawing {
    /// What the step is called that undo takes back.
    pub step: &'static str,
    /// The name of the drawing, which gets a number.
    pub stem: &'static str,
    pub content: DrawingContent,
    /// A line goes from where the pointer is pressed to where it is released.
    pub is_line: bool,
    /// The size after a click, in pixels at 100%.
    size: (f64, f64),
    /// Whether its text is asked for at once.
    opens: bool,
}

/// The line of a connector between two corners is as long as this at least.
const SMALLEST: f64 = 4.0;

impl NewDrawing {
    pub fn shape(form: &str) -> Self {
        let is_line = form == "line" || form.contains("Connector");
        let object = match is_line {
            true => DrawingObject::connector(form, (false, form != "line")),
            false => DrawingObject::of_shape(form, ""),
        };
        Self {
            step: "Insert Shape",
            stem: if is_line { "Connector" } else { "Shape" },
            content: DrawingContent::Other(Arc::new(object)),
            is_line,
            size: (96.0, 96.0),
            opens: false,
        }
    }

    pub fn text_box() -> Self {
        let content = DrawingContent::Other(Arc::new(DrawingObject::text_box("")));
        Self { step: "Insert Text Box", stem: "TextBox", content, is_line: false, size: (192.0, 96.0), opens: true }
    }

    pub fn control(kind: ControlKind) -> Self {
        let size = match kind {
            ControlKind::Button => (96.0, 32.0),
            ControlKind::CheckBox | ControlKind::OptionButton => (112.0, 22.0),
            ControlKind::DropDown => (128.0, 22.0),
            ControlKind::ListBox => (128.0, 98.0),
            ControlKind::ScrollBar => (17.0, 128.0),
            ControlKind::SpinButton => (22.0, 42.0),
            ControlKind::Label => (96.0, 20.0),
            ControlKind::GroupBox => (192.0, 128.0),
        };
        let content = DrawingContent::Control(Arc::new(FormControl::new(kind)));
        Self { step: "Insert Control", stem: kind.name(), content, is_line: false, size, opens: false }
    }

    /// The other corner. With Shift a shape is as wide as it is high, and a line has an angle of
    /// whole eighths.
    fn end(&self, start: Point, now: Point, is_even: bool) -> Point {
        let (x, y) = (now.x - start.x, now.y - start.y);
        if !is_even {
            return now;
        }
        if self.is_line {
            let eighth = std::f64::consts::FRAC_PI_4;
            let angle = (y.atan2(x) / eighth).round() * eighth;
            let length = x.hypot(y);
            return Point::new(start.x + length * angle.cos(), start.y + length * angle.sin());
        }
        let side = x.abs().max(y.abs());
        Point::new(start.x + side.copysign(x), start.y + side.copysign(y))
    }
}

impl SpreadsheetGrid {
    /// Lets the pointer draw something, or the cells be selected again.
    pub(crate) fn set_new_drawing(&self, new: Option<NewDrawing>) {
        *self.new_drawing.borrow_mut() = new;
        self.raise_state();
    }

    /// Whether the next press of the pointer begins a new drawing.
    pub fn is_placing(&self) -> bool {
        self.new_drawing.borrow().is_some()
    }

    /// Begins to draw. Says whether there is something to be drawn.
    pub(super) fn press_new(&self, at: Point) -> bool {
        let is_placing = self.is_placing() && (self.edit_mode().is_none() || self.finish_edit());
        if is_placing {
            self.select_drawings(&[]);
            self.start_drag(Drag::Place { start: at, now: at, is_even: false });
        }
        is_placing
    }

    /// The two corners of what is drawn, and whether it is a line.
    pub(super) fn placed(&self) -> Option<(Point, Point, bool)> {
        let Drag::Place { start, now, is_even } = *self.drag.borrow() else { return None };
        let new = self.new_drawing.borrow();
        let new = new.as_ref()?;
        Some((start, new.end(start, now, is_even), new.is_line))
    }

    pub(super) fn place_new(&self, start: Point, now: Point, keys: Keys) {
        let (Some(new), Some(session), Some(layout)) = (self.new_drawing.take(), self.session(), self.sheet_layout()) else {
            return;
        };
        self.raise_state();
        let mut end = new.end(start, now, keys.shift);
        if Point::distance(start, end) < SMALLEST {
            let zoom = self.cells_zoom();
            end = Point::new(start.x + new.size.0 * zoom, start.y + new.size.1 * zoom);
        }
        let area = Rect::from_points(start, end);
        let frame = DrawingFrame { center: area.center(), width: area.width, height: area.height, angle: 0.0 };
        let Some(anchor) = self.anchor_in(&layout, &frame, &Anchor::between_cells(AnchorBehavior::MoveAndSize)) else {
            return;
        };
        if let DrawingContent::Control(control) = &new.content {
            let mut control = FormControl::clone(control);
            control.is_horizontal = control.kind == ControlKind::ScrollBar && frame.width > frame.height;
            let sheet = session.active_sheet();
            if let Some(id) = session.edit(new.step, None, |workbook| workbook.insert_control(sheet, control, anchor)) {
                self.select_drawings(&[id]);
            }
            return;
        }
        let name = session.read_sheet(|_, sheet| free_drawing_name(sheet, new.stem)).unwrap_or_default();
        let drawing = Drawing {
            flip_horizontal: new.is_line && end.x < start.x,
            flip_vertical: new.is_line && end.y < start.y,
            ..Drawing::new(name, anchor, new.content)
        };
        if let Some(id) = self.insert_drawing(new.step, drawing).filter(|_| new.opens) {
            self.request(&GridRequest::OpenDrawing(id));
        }
    }
}
