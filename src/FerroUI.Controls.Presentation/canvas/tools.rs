//! The tools that draw something new with the pointer.

use super::pointer::{default_size, to_emu, Drag, Keys};
use super::SlideCanvas;
use ferroui_base::input::StandardCursorType;
use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
use ferroui_base::{Point, Rect};
use ferroui_drawingml::color::{DrawingColor, TransformKind};
use ferroui_drawingml::geometry::{PathCommand, PresetShape};
use ferroui_drawingml::line::{ArrowKind, Line, LineCap, LineEnd, LineJoin};
use ferroui_drawingml::properties::Geometry;
use ferroui_openxml::units::pixels_to_emu;
use ferroui_presentation::edit::{ConnectorEnd, ConnectorKind, TextPlace};
use ferroui_presentation::model::{PlaceholderKind, Shape};
use ferroui_presentation::show::LinkAction;
use std::rc::Rc;
use std::sync::Arc;

/// What a press on the sheet does.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum EditorTool {
    /// Selects and changes what is there.
    #[default]
    Select,
    Shape(PresetShape),
    TextBox {
        is_vertical: bool,
    },
    Connector {
        kind: ConnectorKind,
        start_arrow: bool,
        end_arrow: bool,
    },
    /// Lines from click to click, and a line of any form while the button is held. A double click,
    /// the first point again or Enter ends it.
    Freeform,
    /// A curve through the points that are clicked.
    Curve,
    /// A line of any form.
    Scribble,
    /// Ink in a color, with a width in points. It stays until another tool is chosen.
    Pen {
        color: u32,
        width: f64,
        is_highlighter: bool,
    },
    /// Deletes ink that is clicked or passed over.
    Eraser,
    ActionButton(PresetShape, LinkAction),
    /// A place on a layout, which the slides with it fill.
    Placeholder {
        kind: PlaceholderKind,
        is_vertical: bool,
    },
    /// Gives the copied format to what is clicked.
    FormatPainter {
        /// Whether it stays for more than one click.
        keeps: bool,
    },
    /// Gives the copied effects to what is clicked.
    AnimationPainter {
        keeps: bool,
    },
}

impl EditorTool {
    pub(super) fn cursor(&self) -> Option<StandardCursorType> {
        match self {
            EditorTool::Select => None,
            EditorTool::TextBox { .. } => Some(StandardCursorType::Cross),
            EditorTool::FormatPainter { .. } | EditorTool::AnimationPainter { .. } => Some(StandardCursorType::Hand),
            _ => Some(StandardCursorType::Cross),
        }
    }

    fn stays(&self) -> bool {
        match self {
            EditorTool::Pen { .. } | EditorTool::Eraser => true,
            EditorTool::FormatPainter { keeps } | EditorTool::AnimationPainter { keeps } => *keeps,
            _ => false,
        }
    }
}

/// The name that marks a shape as ink.
pub(crate) const INK: &str = "Ink";

/// A smooth line through points, or a dot where there is one point only.
fn stroke_path(points: &[Point]) -> Vec<PathCommand> {
    let Some((first, rest)) = points.split_first() else { return Vec::new() };
    let mut commands = vec![PathCommand::MoveTo(*first)];
    if rest.is_empty() {
        commands.push(PathCommand::LineTo(Point::new(first.x + 0.1, first.y)));
    } else {
        commands.extend(smooth(points));
    }
    commands
}

/// A shape of ink through points of a sheet. Points nearer than `tolerance` to the line through
/// their neighbors are left out; the width is in points.
pub(crate) fn ink_shape(
    points: &[Point],
    tolerance: f64,
    color: u32,
    width: f64,
    is_highlighter: bool,
) -> Option<Shape> {
    let mut shape = Shape::drawn_path(&stroke_path(&simplified(points, tolerance)))?;
    let mut ink = DrawingColor::rgb(color & 0xFF_FFFF);
    if is_highlighter {
        ink = ink.with(TransformKind::Alpha, 50_000);
    }
    shape.style = None;
    let mut line = Line::solid(ink, pixels_to_emu(width * 96.0 / 72.0));
    line.cap = Some(if is_highlighter { LineCap::Flat } else { LineCap::Round });
    line.join = Some(LineJoin::Round);
    shape.properties_mut().line = Some(Arc::new(line));
    shape.properties_mut().fill = Some(ferroui_drawingml::fill::Fill::None);
    Some(shape)
}

impl SlideCanvas {
    pub fn tool(&self) -> EditorTool {
        self.tool.borrow().clone()
    }

    pub fn set_tool(&self, tool: EditorTool) {
        if *self.tool.borrow() == tool {
            return;
        }
        self.finish_path(false);
        if tool != EditorTool::Select {
            self.edit(|editor| editor.leave_text());
        }
        *self.tool.borrow_mut() = tool;
        self.leave_points();
        self.notify_mode();
        self.update_cursor();
    }

    /// Says that the canvas does something else with the pointer now.
    pub(super) fn notify_mode(&self) {
        for (_, handler) in self.tool_handlers.snapshot().iter() {
            handler();
        }
        self.overlay.invalidate_visual();
    }

    /// Calls a handler when another tool is chosen, also by the end of a drawing, and when a picture
    /// is cropped or the points of a shape are edited.
    pub fn tool_changed(&self, handler: impl Fn() + 'static) -> Subscription {
        let handlers = Rc::clone(&self.tool_handlers);
        let token = handlers.add(Rc::new(handler));
        let disposable: Rc<dyn IDisposable> = Disposable::create(move || {
            handlers.remove(token);
        });
        disposable.into()
    }

    fn end_tool(&self) {
        if !self.tool.borrow().stays() {
            self.set_tool(EditorTool::Select);
        }
    }

    /// The color and the width of what is drawn freely now, in pixels of the sheet.
    pub(super) fn stroke_look(&self) -> (u32, f64) {
        match *self.tool.borrow() {
            EditorTool::Pen { color, width, .. } => (color, width * 96.0 / 72.0),
            _ => (0xFF2B_7CD3, 1.0 / self.zoom()),
        }
    }

    /// Whether the connection sites of the shape under the pointer are shown.
    pub(super) fn shows_sites(&self) -> bool {
        matches!(*self.tool.borrow(), EditorTool::Connector { .. })
            || matches!(*self.drag.borrow(), Drag::ConnectorEnd { .. })
    }

    pub(super) fn visible_sites(&self) -> Vec<Point> {
        let Some(pointer) = self.pointer.get().filter(|_| self.shows_sites()) else { return Vec::new() };
        self.read(|editor| editor.sites_at(pointer, self.on_sheet(12.0))).unwrap_or_default()
    }

    /// A place for the end of a connector: a site of a shape near it, or the place itself.
    pub(super) fn connector_end(&self, point: Point, except: Option<u32>, keys: Keys) -> ConnectorEnd {
        let near = self.read(|editor| editor.connection_near(point, self.on_sheet(12.0), except)).flatten();
        near.filter(|_| !keys.alt).unwrap_or(ConnectorEnd { point, connection: None })
    }

    pub(super) fn connector_end_from(&self, start: Point, point: Point, keys: Keys) -> ConnectorEnd {
        let end = self.connector_end(point, None, keys);
        if end.connection.is_some() || !keys.shift {
            return end;
        }
        // In steps of 45 degrees.
        let (x, y) = (point.x - start.x, point.y - start.y);
        let angle = (y.atan2(x) / std::f64::consts::FRAC_PI_4).round() * std::f64::consts::FRAC_PI_4;
        let length = x * angle.cos() + y * angle.sin();
        ConnectorEnd {
            point: Point::new(start.x + length * angle.cos(), start.y + length * angle.sin()),
            connection: None,
        }
    }

    /// The corner opposite of `start` of a shape that is drawn. With Shift it is as wide as high.
    pub(super) fn drawn_corner(&self, start: Point, point: Point, keys: Keys) -> Point {
        let (mut x, mut y) = (point.x - start.x, point.y - start.y);
        if keys.shift {
            let side = x.abs().max(y.abs());
            x = side.copysign(x);
            y = side.copysign(y);
        }
        Point::new(start.x + x, start.y + y)
    }

    /// Begins what the tool does. Returns whether the press is used.
    pub(super) fn press_tool(&self, tool: &EditorTool, point: Point, clicks: i32, keys: Keys) -> bool {
        match tool {
            EditorTool::Select => return false,
            EditorTool::Shape(_)
            | EditorTool::TextBox { .. }
            | EditorTool::ActionButton(..)
            | EditorTool::Placeholder { .. } => {
                *self.drag.borrow_mut() = Drag::Draw { start: point, now: point };
            }
            EditorTool::Connector { .. } => {
                let start = self.connector_end(point, None, keys);
                *self.drag.borrow_mut() = Drag::Connect { start, now: start };
            }
            EditorTool::Scribble | EditorTool::Pen { .. } => {
                *self.drag.borrow_mut() = Drag::Stroke { points: vec![point] };
            }
            EditorTool::Freeform | EditorTool::Curve => {
                let is_first = self.points.borrow().first().is_some_and(|first| {
                    self.points.borrow().len() > 2 && (first.x - point.x).hypot(first.y - point.y) <= self.on_sheet(6.0)
                });
                if is_first {
                    self.finish_path(true);
                } else if clicks > 1 {
                    self.finish_path(false);
                } else {
                    self.points.borrow_mut().push(point);
                }
            }
            EditorTool::Eraser => self.erase(point),
            EditorTool::FormatPainter { .. } => {
                let Some(format) = self.session().and_then(|session| session.copied_format()) else {
                    self.set_tool(EditorTool::Select);
                    return false;
                };
                let at = self.to_canvas(point);
                let id = match self.target_at(at) {
                    super::target::Target::Text(_, place) => {
                        self.edit(|editor| {
                            editor.edit_shape(place, false);
                            if let Some((position, _)) = editor.position_at(place, point) {
                                let word = editor.text_body(place).map(|body| body.word_at(position));
                                if let Some(word) = word {
                                    editor.set_text_selection(ferroui_presentation::edit::TextSelection::range(word));
                                }
                            }
                            editor.paste_format(&format);
                            editor.leave_text();
                        });
                        None
                    }
                    super::target::Target::Shape(path) => path.last().map(|laid| laid.shape.id),
                    _ => None,
                };
                if let Some(id) = id {
                    self.edit(|editor| {
                        editor.select(ferroui_presentation::edit::Selection::shape(id));
                        editor.paste_format(&format);
                    });
                }
                self.end_tool();
            }
            EditorTool::AnimationPainter { .. } => {
                let Some(effects) = self.session().and_then(|session| session.copied_effects()) else {
                    self.set_tool(EditorTool::Select);
                    return false;
                };
                let id = match self.target_at(self.to_canvas(point)) {
                    super::target::Target::Text(_, place) => Some(place.shape),
                    super::target::Target::Shape(path) => path.last().map(|laid| laid.shape.id),
                    _ => None,
                };
                if let Some(id) = id {
                    self.edit(|editor| {
                        editor.select(ferroui_presentation::edit::Selection::shape(id));
                        editor.paste_effects(&effects);
                    });
                }
                self.end_tool();
            }
        }
        self.overlay.invalidate_visual();
        true
    }

    /// Makes the shape of the tool. A click without a drag gives it the size of an inch.
    pub(crate) fn finish_shape(&self, start: Point, end: Point) {
        let tool = self.tool();
        let drawn = super::overlay::rect_of(start, end);
        let is_click = drawn.width.max(drawn.height) * self.zoom() < 4.0;
        let (width, height) = default_size();
        let area = if is_click { Rect::new(start.x, start.y, width, height) } else { drawn };
        match tool {
            EditorTool::Shape(shape) => {
                self.edit(|editor| {
                    let mut drawn = Shape::drawn(Geometry::preset(shape), to_emu(area));
                    editor.start_from_default(&mut drawn);
                    editor.insert_shape("Insert Shape", drawn, shape.label())
                });
            }
            EditorTool::TextBox { is_vertical } => {
                // The box is as high as one line; only its width is drawn.
                let area = if is_click { Rect::new(start.x, start.y, 1.0, 1.0) } else { drawn };
                self.edit(|editor| {
                    let mut shape = Shape::drawn_text_box(to_emu(area), !is_click);
                    editor.start_from_default(&mut shape);
                    if is_vertical {
                        let properties = Arc::make_mut(&mut shape.text_mut().properties);
                        properties.vertical = Some(ferroui_drawingml::text::VerticalText::Rotated90);
                    }
                    if let Some(shape) = editor.insert_shape("Text Box", shape, "TextBox") {
                        editor.edit_shape(TextPlace { shape, cell: None }, false);
                    }
                });
            }
            EditorTool::ActionButton(shape, action) => {
                self.edit(|editor| editor.insert_action_button(shape, to_emu(area), &action));
            }
            EditorTool::Placeholder { kind, is_vertical } => {
                // One of an inch has no room for anything.
                let area = if is_click { Rect::new(start.x, start.y, 4.0 * width, 3.0 * height) } else { drawn };
                self.edit(|editor| editor.insert_placeholder(kind, is_vertical, to_emu(area)));
            }
            _ => {}
        }
        self.end_tool();
    }

    pub(super) fn finish_connector(&self, start: ConnectorEnd, end: ConnectorEnd) {
        let EditorTool::Connector { kind, start_arrow, end_arrow } = self.tool() else { return };
        let (x, y) = (end.point.x - start.point.x, end.point.y - start.point.y);
        // A click makes a line of an inch.
        let end = if x.hypot(y) * self.zoom() < 4.0 && end.connection.is_none() {
            let (width, height) = default_size();
            ConnectorEnd { point: Point::new(start.point.x + width, start.point.y + height), connection: None }
        } else {
            end
        };
        self.edit(|editor| {
            editor.insert_connector(kind, start, end, |shape| {
                if start_arrow || end_arrow {
                    let arrow = |has: bool| has.then(|| LineEnd::new(ArrowKind::Triangle));
                    let line = Arc::make_mut(shape.properties_mut().line.get_or_insert_default());
                    (line.head, line.tail) = (arrow(start_arrow), arrow(end_arrow));
                }
            })
        });
        self.end_tool();
    }

    /// Makes a shape of a line that was drawn without lifting the button.
    pub(super) fn finish_stroke(&self, points: &[Point]) {
        let tool = self.tool();
        let tolerance = self.on_sheet(0.75);
        if let EditorTool::Pen { color, width, is_highlighter } = tool {
            let Some(shape) = ink_shape(points, tolerance, color, width, is_highlighter) else { return };
            self.edit(|editor| {
                editor.insert_shape("Ink", shape, INK);
                editor.select(Default::default());
            });
        } else {
            let points = simplified(points, tolerance);
            let (Some(first), Some(last)) = (points.first(), points.last()) else { return };
            let is_closed = matches!(tool, EditorTool::Scribble)
                && points.len() > 3
                && (last.x - first.x).hypot(last.y - first.y) <= self.on_sheet(8.0);
            let mut commands = stroke_path(&points);
            if is_closed {
                commands.push(PathCommand::Close);
            }
            let Some(mut shape) = Shape::drawn_path(&commands) else { return };
            self.edit(|editor| {
                editor.start_from_default(&mut shape);
                editor.insert_shape("Scribble", shape, "Freeform")
            });
        }
        self.end_tool();
    }

    /// Makes a shape of the points that were clicked.
    pub(super) fn finish_path(&self, is_closed: bool) -> bool {
        let points = std::mem::take(&mut *self.points.borrow_mut());
        if points.len() < 2 {
            return !points.is_empty();
        }
        let mut commands = vec![PathCommand::MoveTo(points[0])];
        if matches!(*self.tool.borrow(), EditorTool::Curve) {
            commands.extend(smooth(&points));
        } else {
            commands.extend(points[1..].iter().map(|point| PathCommand::LineTo(*point)));
        }
        if is_closed {
            commands.push(PathCommand::Close);
        }
        if let Some(mut shape) = Shape::drawn_path(&commands) {
            self.edit(|editor| {
                editor.start_from_default(&mut shape);
                editor.insert_shape("Freeform", shape, "Freeform")
            });
        }
        *self.tool.borrow_mut() = EditorTool::Select;
        for (_, handler) in self.tool_handlers.snapshot().iter() {
            handler();
        }
        true
    }

    fn erase(&self, point: Point) {
        let tolerance = self.on_sheet(5.0);
        self.edit(|editor| {
            let laid = editor.laid();
            let ink = laid.shapes.iter().rev().find(|laid| {
                laid.shape.name.starts_with(INK) && editor.renderer().hit_part(laid, point, tolerance).is_some()
            });
            if let Some(id) = ink.map(|laid| laid.shape.id) {
                editor.select(ferroui_presentation::edit::Selection::shape(id));
                editor.delete();
            }
        });
    }
}

/// The points of a line without those that are nearly on a straight line between others
/// (Ramer, Douglas and Peucker).
fn simplified(points: &[Point], tolerance: f64) -> Vec<Point> {
    fn keep(points: &[Point], from: usize, to: usize, tolerance: f64, kept: &mut Vec<Point>) {
        let (start, end) = (points[from], points[to]);
        let (x, y) = (end.x - start.x, end.y - start.y);
        let length = x.hypot(y);
        let distance = |point: Point| match length > 1e-9 {
            true => ((point.x - start.x) * y - (point.y - start.y) * x).abs() / length,
            false => (point.x - start.x).hypot(point.y - start.y),
        };
        let farthest = (from + 1..to).map(|index| (index, distance(points[index])));
        match farthest.max_by(|one, two| one.1.total_cmp(&two.1)) {
            Some((index, far)) if far > tolerance => {
                keep(points, from, index, tolerance, kept);
                keep(points, index, to, tolerance, kept);
            }
            _ => kept.push(end),
        }
    }
    let Some(first) = points.first() else { return Vec::new() };
    let mut kept = vec![*first];
    if points.len() > 1 {
        keep(points, 0, points.len() - 1, tolerance, &mut kept);
    }
    kept
}

/// Curves through points, each of which has the direction from the point before it to the next one.
fn smooth(points: &[Point]) -> impl Iterator<Item = PathCommand> + '_ {
    let at = |index: isize| points[index.clamp(0, points.len() as isize - 1) as usize];
    (1..points.len() as isize).map(move |index| {
        let (before, from, to, next) = (at(index - 2), at(index - 1), at(index), at(index + 1));
        let first = Point::new(from.x + (to.x - before.x) / 6.0, from.y + (to.y - before.y) / 6.0);
        let second = Point::new(to.x - (next.x - from.x) / 6.0, to.y - (next.y - from.y) / 6.0);
        PathCommand::CubicTo(first, second, to)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_on_a_line_are_left_out() {
        let points: Vec<Point> =
            (0..50).map(|index| Point::new(f64::from(index), f64::from(index % 2) * 0.1)).collect();
        assert_eq!(simplified(&points, 0.5), [points[0], points[49]]);
        let corner = [Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(10.0, 10.0)];
        assert_eq!(simplified(&corner, 0.5), corner);
        assert_eq!(simplified(&[], 1.0), []);
    }

    #[test]
    fn a_curve_goes_through_its_points() {
        let points = [Point::new(0.0, 0.0), Point::new(10.0, 10.0), Point::new(20.0, 0.0)];
        let ends: Vec<Point> = smooth(&points)
            .map(|command| match command {
                PathCommand::CubicTo(_, _, to) => to,
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(ends, points[1..]);
    }
}
