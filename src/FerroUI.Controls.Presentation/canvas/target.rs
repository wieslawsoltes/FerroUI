//! What is at a place of the control: a handle, a shape, its text or nothing.

use super::SlideCanvas;
use ferroui_base::{Point, Rect};
use ferroui_presentation::edit::{ResizeHandle, TextPlace};
use ferroui_presentation::model::{CommentStatus, ShapeContent, ShapeLock};
use ferroui_presentation::render::{HitPart, LaidShape};
use std::rc::Rc;

/// How near the pointer has to be to a handle.
const REACH: f64 = 8.0;
/// How far above a shape the handle is that turns it.
const ROTATE_DISTANCE: f64 = 26.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum HandleKind {
    Resize(ResizeHandle),
    /// A side of the selected part of a chart.
    ChartPart(ResizeHandle),
    Rotate,
    /// The index of an adjust handle of the geometry.
    Adjust(usize),
    ConnectorEnd {
        is_end: bool,
        is_connected: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Handle {
    pub shape: u32,
    pub kind: HandleKind,
    /// In the control.
    pub at: Point,
}

pub(super) enum Target {
    Handle(Handle),
    /// The edge of the picture that is cropped, or all of it.
    Crop(Option<ResizeHandle>),
    /// A point of the shape whose points are edited, or a line between two.
    Node(super::nodes::NodePart),
    /// The line behind a column of a table, or below a row.
    ColumnLine(u32, usize),
    RowLine(u32, usize),
    /// A shape: the groups around it and itself.
    Shape(Vec<Rc<LaidShape>>),
    /// A text, with the same path.
    Text(Vec<Rc<LaidShape>>, TextPlace),
    Comment(String),
    Nothing,
}

/// Whether a shape is one line: it has an end on each side and no edges.
pub(super) fn is_line(laid: &LaidShape) -> bool {
    matches!(laid.shape.content, ShapeContent::Connector)
}

impl SlideCanvas {
    /// The handles of the selection, those in front last.
    pub(super) fn handles(&self) -> Vec<Handle> {
        let (Some(laid), false) = (self.laid(), self.is_read_only.get()) else { return Vec::new() };
        let Some(selection) = self.read(|editor| editor.selection().clone()) else { return Vec::new() };
        let mut handles = Vec::new();
        for id in &selection.shapes {
            let Some(shape) = laid.shape(*id) else { continue };
            let (size, to_sheet) = (shape.size(), shape.to_sheet());
            let at = |x: f64, y: f64| self.to_canvas(Point::new(x, y) * to_sheet);
            let mut add = |kind: HandleKind, at: Point| handles.push(Handle { shape: *id, kind, at });
            if is_line(shape) {
                let connections = shape.shape.connections();
                let end = |is_end: bool| HandleKind::ConnectorEnd {
                    is_end,
                    is_connected: connections[usize::from(is_end)].is_some(),
                };
                add(end(false), at(0.0, 0.0));
                add(end(true), at(size.width, size.height));
            } else if !shape.shape.is_locked(ShapeLock::Resize) {
                let corners = [at(0.0, 0.0), at(size.width, 0.0), at(size.width, size.height), at(0.0, size.height)];
                let length =
                    |one: usize, two: usize| (corners[one].x - corners[two].x).hypot(corners[one].y - corners[two].y);
                let (width, height) = (length(0, 1), length(1, 2));
                for handle in ResizeHandle::ALL {
                    // A side without the room for it has no handle in its middle.
                    if handle.y == 0 && height < 36.0 || handle.x == 0 && width < 36.0 {
                        continue;
                    }
                    let (x, y) = (f64::from(handle.x + 1) / 2.0, f64::from(handle.y + 1) / 2.0);
                    add(HandleKind::Resize(handle), at(size.width * x, size.height * y));
                }
                let can_turn = shape.table.is_none() && !shape.shape.is_locked(ShapeLock::Rotate);
                if can_turn && !matches!(shape.shape.content, ShapeContent::Chart { .. }) {
                    let (top, middle) = (at(size.width / 2.0, 0.0), at(size.width / 2.0, size.height / 2.0));
                    let distance = (top.x - middle.x).hypot(top.y - middle.y);
                    // Upward in the shape, also when it has no height.
                    let (x, y) = match distance > 0.5 {
                        true => ((top.x - middle.x) / distance, (top.y - middle.y) / distance),
                        false => (0.0, -1.0),
                    };
                    let at = Point::new(top.x + x * ROTATE_DISTANCE, top.y + y * ROTATE_DISTANCE);
                    add(HandleKind::Rotate, at);
                }
            }
            if selection.shapes.len() == 1 && !shape.shape.is_locked(ShapeLock::AdjustHandles) {
                for (index, handle) in shape.geometry.handles.iter().enumerate() {
                    add(HandleKind::Adjust(index), at(handle.position.x, handle.position.y));
                }
            }
            if selection.chart_part().is_some() {
                for (side, at) in self.chart_handles() {
                    add(HandleKind::ChartPart(side), at);
                }
            }
        }
        handles
    }

    /// The marks of the comments of the slide, in the control.
    pub(super) fn comment_marks(&self) -> Vec<(String, Rect)> {
        let Some(laid) = self.laid() else { return Vec::new() };
        let comments = self.read(|editor| editor.comments()).unwrap_or_default();
        let open = comments.iter().filter(|comment| comment.status == CommentStatus::Active);
        let mut marks: Vec<(String, Rect)> = Vec::new();
        for comment in open {
            let shape = comment.shape.and_then(|shape| laid.shape(shape)).map(|laid| laid.bounds().top_right());
            let own = comment.position.map(|(x, y)| {
                let pixels = ferroui_openxml::units::emu_to_pixels;
                Point::new(pixels(x), pixels(y))
            });
            let at = self.to_canvas(shape.or(own).unwrap_or_default());
            let mut mark = Rect::new(at.x - 2.0, at.y - 2.0, 20.0, 16.0);
            while marks.iter().any(|(_, other)| other.intersects(mark)) {
                mark = Rect::new(mark.x + 6.0, mark.y + 6.0, mark.width, mark.height);
            }
            marks.push((comment.id.to_string(), mark));
        }
        marks
    }

    /// What is at a place of the control.
    pub(super) fn target_at(&self, at: Point) -> Target {
        let Some(session) = self.session() else { return Target::Nothing };
        let tolerance = self.on_sheet(4.0);
        let point = self.to_sheet(at);
        if let Some(target) = self.crop_target(at).or_else(|| self.node_target(at)) {
            return target;
        }
        let near = |handle: &Handle| (handle.at.x - at.x).hypot(handle.at.y - at.y);
        // A shape that shows its points has no other handles.
        let handles = if self.edited_points().is_some() { Vec::new() } else { self.handles() };
        let nearest = handles.iter().filter(|handle| near(handle) <= REACH).min_by(|one, two| {
            // An adjust handle is in front of the others.
            let order = |handle: &Handle| (!matches!(handle.kind, HandleKind::Adjust(_)), near(handle));
            let (one, two) = (order(one), order(two));
            one.0.cmp(&two.0).then(one.1.total_cmp(&two.1))
        });
        if let Some(handle) = nearest {
            return Target::Handle(*handle);
        }
        if session.view_options().shows_comments {
            if let Some((id, _)) = self.comment_marks().into_iter().rev().find(|(_, mark)| mark.contains(at)) {
                return Target::Comment(id);
            }
        }
        session.read(|editor| {
            let laid = editor.laid();
            let renderer = editor.renderer();
            let Some(hit) = renderer.hit(&laid, point, tolerance) else { return Target::Nothing };
            let shape = Rc::clone(hit.shape());
            if let (Some(table), Some(back)) = (&shape.table, shape.to_sheet().try_invert()) {
                let own = point * back;
                if let Some(column) = table.column_line_at(own, tolerance) {
                    return Target::ColumnLine(shape.shape.id, column);
                }
                if let Some(row) = table.row_line_at(own, tolerance) {
                    return Target::RowLine(shape.shape.id, row);
                }
                if let (HitPart::Text, Some(cell)) = (hit.part, table.cell_at(own)) {
                    let place = TextPlace {
                        shape: shape.shape.id,
                        cell: Some((cell.range.row_range().start, cell.range.column_range().start)),
                    };
                    return Target::Text(hit.path, place);
                }
            }
            let is_edited = editor.selection().text_place().is_some_and(|place| place.shape == shape.shape.id);
            let can_edit = shape.shape.can_have_text() && !shape.shape.is_locked(ShapeLock::TextEdit);
            // A text that is edited keeps the pointer in all of its box but the border.
            let is_inside = is_edited && !self.is_near_edge(&shape, point, tolerance);
            if can_edit && (hit.part == HitPart::Text || is_inside) {
                let place = TextPlace { shape: shape.shape.id, cell: None };
                return Target::Text(hit.path, place);
            }
            Target::Shape(hit.path)
        })
    }

    fn is_near_edge(&self, laid: &LaidShape, point: Point, tolerance: f64) -> bool {
        let Some(back) = laid.to_sheet().try_invert() else { return true };
        !Rect::from_size(laid.size()).deflate(tolerance).contains(point * back)
    }
}
