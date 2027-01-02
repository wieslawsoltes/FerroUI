//! Editing the points of a shape: they and the handles of its curves are moved, and there are more or
//! fewer of them.

use super::overlay::{circle, pen, polygon, ACCENT, HANDLE};
use super::pointer::{Drag, Keys};
use super::target::Target;
use super::SlideCanvas;
use ferroui_base::media::DrawingContext;
use ferroui_base::{Point, Rect};
use ferroui_drawingml::geometry::{NodeIndex, NodeKind, Outline, PathCommand};
use std::cell::Cell;

/// How near the pointer has to be to a point.
const REACH: f64 = 7.0;
const LINE: u32 = 0xFFE0_2B2B;
const NODE: u32 = 0xFF00_0000;

/// What of an outline is at a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum NodePart {
    Node(NodeIndex),
    /// The handle of a point, for the curve that begins there or the one that ends there.
    Handle(NodeIndex, bool),
    /// The line or curve that begins at a point, and where on it.
    Segment(NodeIndex, f64),
}

/// What the menu of a point, or of a line between two, does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeCommand {
    AddPoint,
    DeletePoint,
    DeleteSegment,
    OpenPath,
    ClosePath,
    SmoothPoint,
    StraightPoint,
    CornerPoint,
    StraightSegment,
    CurvedSegment,
    ExitEditPoints,
}

impl NodeCommand {
    pub fn label(self) -> &'static str {
        match self {
            NodeCommand::AddPoint => "Add Point",
            NodeCommand::DeletePoint => "Delete Point",
            NodeCommand::DeleteSegment => "Delete Segment",
            NodeCommand::OpenPath => "Open Path",
            NodeCommand::ClosePath => "Close Path",
            NodeCommand::SmoothPoint => "Smooth Point",
            NodeCommand::StraightPoint => "Straight Point",
            NodeCommand::CornerPoint => "Corner Point",
            NodeCommand::StraightSegment => "Straight Segment",
            NodeCommand::CurvedSegment => "Curved Segment",
            NodeCommand::ExitEditPoints => "Exit Edit Points",
        }
    }
}

pub(super) struct NodeDrag {
    part: NodePart,
    start: Point,
    /// The outline before the drag.
    outline: Outline,
    has_moved: Cell<bool>,
}

/// The state of a canvas whose shape shows its points.
#[derive(Default)]
pub(super) struct NodeState {
    pub shape: Cell<Option<u32>>,
    selected: Cell<Option<NodeIndex>>,
    /// What the menu was opened on.
    menu: Cell<Option<NodePart>>,
}

/// Where the handles of a point are. A straight line has one on it, which makes a curve of it.
fn handles(outline: &Outline, at: NodeIndex) -> [Option<Point>; 2] {
    let Some(node) = outline.node(at) else { return [None, None] };
    let on_line = |is_back: bool| {
        let other = outline.node(outline.next(at, is_back)?)?.at;
        Some(Point::new(node.at.x + (other.x - node.at.x) / 3.0, node.at.y + (other.y - node.at.y) / 3.0))
    };
    [node.before.or_else(|| on_line(true)), node.after.or_else(|| on_line(false))]
}

impl SlideCanvas {
    /// The shape whose points are edited now.
    pub fn edited_points(&self) -> Option<u32> {
        self.nodes.shape.get()
    }

    /// Shows the points of the selected shape to edit them, or ends it.
    pub fn toggle_points(&self) -> bool {
        if !self.leave_points() {
            self.cropped.set(None);
            self.nodes.shape.set(self.read(|editor| editor.shape_for_points()).flatten());
            self.edit(|editor| editor.leave_text());
            self.notify_mode();
        }
        self.nodes.shape.get().is_some()
    }

    /// Ends the editing of points. `false` when there was none.
    pub(super) fn leave_points(&self) -> bool {
        self.nodes.selected.set(None);
        self.nodes.menu.set(None);
        let was_on = self.nodes.shape.take().is_some();
        if was_on {
            self.notify_mode();
        }
        was_on
    }

    /// The outline with the points, on the sheet.
    fn outline(&self) -> Option<Outline> {
        let shape = self.nodes.shape.get()?;
        self.read(|editor| editor.shape_outline(shape)).flatten()
    }

    fn node_part_at(&self, at: Point) -> Option<NodePart> {
        let outline = self.outline()?;
        let near = |point: Point| {
            let point = self.to_canvas(point);
            (point.x - at.x).hypot(point.y - at.y)
        };
        if let Some(selected) = self.nodes.selected.get() {
            for (is_after, handle) in handles(&outline, selected).into_iter().enumerate() {
                if handle.is_some_and(|handle| near(handle) <= REACH) {
                    return Some(NodePart::Handle(selected, is_after == 1));
                }
            }
        }
        let nearest = outline.nodes().map(|(index, node)| (index, near(node.at)));
        if let Some((index, distance)) = nearest.min_by(|one, two| one.1.total_cmp(&two.1)) {
            if distance <= REACH {
                return Some(NodePart::Node(index));
            }
        }
        let (index, t, distance) = outline.nearest(self.to_sheet(at))?;
        (distance * self.zoom() <= REACH).then_some(NodePart::Segment(index, t))
    }

    pub(super) fn node_target(&self, at: Point) -> Option<Target> {
        self.nodes.shape.get()?;
        self.node_part_at(at).map(Target::Node)
    }

    pub(super) fn press_node(&self, part: NodePart, start: Point, keys: Keys) {
        let Some(outline) = self.outline() else { return };
        // With Control, a click is enough to have a point more or less.
        let command = match part {
            NodePart::Node(_) if keys.control => Some(NodeCommand::DeletePoint),
            NodePart::Segment(..) if keys.control => Some(NodeCommand::AddPoint),
            _ => None,
        };
        if let Some(command) = command {
            self.change_node(part, command);
            return;
        }
        if let NodePart::Node(node) = part {
            self.nodes.selected.set(Some(node));
        }
        self.start_drag(Drag::Node(NodeDrag { part, start, outline, has_moved: Cell::new(false) }));
    }

    pub(super) fn drag_node(&self, drag: &NodeDrag, point: Point, keys: Keys) {
        let Some(shape) = self.nodes.shape.get() else { return };
        let (x, y) = (point.x - drag.start.x, point.y - drag.start.y);
        if !drag.has_moved.get() {
            if x.hypot(y) * self.zoom() < 3.0 {
                return;
            }
            drag.has_moved.set(true);
            self.edit(|editor| editor.begin_gesture());
        }
        let mut outline = drag.outline.clone();
        match drag.part {
            NodePart::Node(node) => {
                let Some(at) = outline.node(node).map(|node| node.at) else { return };
                outline.move_node(node, Point::new(at.x + x, at.y + y));
            }
            NodePart::Handle(node, is_after) => {
                let kind = outline.node(node).map_or(NodeKind::Corner, |node| node.kind());
                let kind = match (keys.shift, keys.control, keys.alt) {
                    (true, ..) => NodeKind::Smooth,
                    (_, true, _) => NodeKind::Straight,
                    (_, _, true) => NodeKind::Corner,
                    _ => kind,
                };
                outline.move_handle(node, is_after, point, kind);
            }
            NodePart::Segment(segment, t) => {
                let Some(node) = outline.insert(segment, t) else { return };
                outline.move_node(node, point);
                self.nodes.selected.set(Some(node));
            }
        }
        self.edit(|editor| {
            editor.update_gesture(|editor| {
                editor.set_shape_outline("Edit Points", shape, &outline);
            })
        });
    }

    pub(super) fn release_node(&self, drag: &NodeDrag) {
        if drag.has_moved.get() {
            self.end_gesture("Edit Points");
        } else if matches!(drag.part, NodePart::Segment(..)) {
            self.nodes.selected.set(None);
        }
    }

    /// Takes the selected point away. `false` when there is none.
    pub(super) fn delete_node(&self) -> bool {
        let node = self.nodes.selected.get().filter(|_| self.nodes.shape.get().is_some());
        node.is_some_and(|node| self.change_node(NodePart::Node(node), NodeCommand::DeletePoint))
    }

    /// Notes what the right button was pressed on.
    pub(super) fn press_node_menu(&self, at: Point) -> bool {
        let part = self.nodes.shape.get().and_then(|_| self.node_part_at(at));
        self.nodes.menu.set(part);
        if let Some(NodePart::Node(node) | NodePart::Handle(node, _)) = part {
            self.nodes.selected.set(Some(node));
            self.overlay.invalidate_visual();
        }
        part.is_some()
    }

    /// What can be done with the point or the line that the menu was opened on, and whether it is so
    /// already.
    pub fn node_commands(&self) -> Vec<(NodeCommand, bool)> {
        use NodeCommand as N;
        if self.nodes.shape.get().is_none() {
            return Vec::new();
        }
        let mut commands = Vec::new();
        if let Some((part, outline)) = self.nodes.menu.get().zip(self.outline()) {
            let (NodePart::Node(at) | NodePart::Handle(at, _) | NodePart::Segment(at, _)) = part;
            let figure = outline.figure(at);
            let is_closed = figure.is_some_and(|figure| figure.is_closed);
            let path = if is_closed { N::OpenPath } else { N::ClosePath };
            let can_close = figure.is_some_and(|figure| figure.nodes.len() > 2);
            match part {
                NodePart::Segment(..) => {
                    let is_curve = outline.is_curve(at) == Some(true);
                    commands.extend([(N::AddPoint, false), (N::DeleteSegment, false)]);
                    commands.extend((is_closed || can_close).then_some((path, false)));
                    commands.extend([(N::StraightSegment, !is_curve), (N::CurvedSegment, is_curve)]);
                }
                _ => {
                    commands.push((N::DeletePoint, false));
                    commands.extend((is_closed || can_close).then_some((path, false)));
                    let kind = outline.node(at).map(|node| node.kind());
                    let kinds = [
                        (N::SmoothPoint, NodeKind::Smooth),
                        (N::StraightPoint, NodeKind::Straight),
                        (N::CornerPoint, NodeKind::Corner),
                    ];
                    // The ends of an open path have one curve only.
                    if outline.next(at, true).is_some() && outline.next(at, false).is_some() {
                        commands.extend(kinds.map(|(command, known)| (command, kind == Some(known))));
                    }
                }
            }
        }
        commands.push((N::ExitEditPoints, false));
        commands
    }

    /// Does something with what the menu was opened on.
    pub fn run_node_command(&self, command: NodeCommand) -> bool {
        if command == NodeCommand::ExitEditPoints {
            return self.leave_points();
        }
        self.nodes.menu.get().is_some_and(|part| self.change_node(part, command))
    }

    fn change_node(&self, part: NodePart, command: NodeCommand) -> bool {
        use NodeCommand as N;
        let (Some(shape), Some(mut outline)) = (self.nodes.shape.get(), self.outline()) else { return false };
        let (NodePart::Node(at) | NodePart::Handle(at, _) | NodePart::Segment(at, _)) = part;
        let mut selected = (!matches!(part, NodePart::Segment(..))).then_some(at);
        let is_changed = match command {
            N::AddPoint => {
                let NodePart::Segment(_, t) = part else { return false };
                selected = outline.insert(at, t);
                selected.is_some()
            }
            N::DeletePoint => {
                selected = None;
                outline.remove(at)
            }
            N::DeleteSegment => {
                selected = None;
                outline.remove_segment(at)
            }
            N::OpenPath => {
                selected = outline.open(at);
                selected.is_some()
            }
            N::ClosePath => outline.close(at),
            N::SmoothPoint => outline.set_kind(at, NodeKind::Smooth),
            N::StraightPoint => outline.set_kind(at, NodeKind::Straight),
            N::CornerPoint => outline.set_kind(at, NodeKind::Corner),
            N::StraightSegment => outline.set_curved(at, false),
            N::CurvedSegment => outline.set_curved(at, true),
            N::ExitEditPoints => return self.leave_points(),
        };
        if !is_changed {
            return false;
        }
        self.nodes.selected.set(selected.filter(|node| outline.node(*node).is_some()));
        self.nodes.menu.set(None);
        self.edit(|editor| editor.set_shape_outline(command.label(), shape, &outline)).unwrap_or(false)
    }

    pub(super) fn draw_nodes(&self, context: &mut DrawingContext) {
        let Some(outline) = self.outline() else { return };
        let line = pen(LINE, 1.0);
        for path in outline.to_paths() {
            let (mut start, mut from) = (Point::default(), Point::default());
            for command in path.map(|point| self.to_canvas(point)).commands {
                match command {
                    PathCommand::MoveTo(to) => (start, from) = (to, to),
                    PathCommand::LineTo(to) => {
                        context.draw_line(&line, from, to);
                        from = to;
                    }
                    PathCommand::CubicTo(one, two, to) => {
                        let place = |step: i32| {
                            let t = f64::from(step) / 24.0;
                            let u = 1.0 - t;
                            let of = |a: f64, b: f64, c: f64, d: f64| {
                                u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
                            };
                            Point::new(of(from.x, one.x, two.x, to.x), of(from.y, one.y, two.y, to.y))
                        };
                        polygon(context, &line, &(0..=24).map(place).collect::<Vec<_>>(), false);
                        from = to;
                    }
                    PathCommand::Close => {
                        context.draw_line(&line, from, start);
                        from = start;
                    }
                }
            }
        }
        let square = |at: Point, radius: f64| Rect::new(at.x - radius, at.y - radius, 2.0 * radius, 2.0 * radius);
        let (white, black) = (super::overlay::brush(HANDLE), super::overlay::brush(NODE));
        for (_, node) in outline.nodes() {
            let at = self.to_canvas(node.at);
            context.draw_rectangle(
                Some(&black),
                Some(&pen(HANDLE, 1.0)),
                square(at, 3.5),
                0.0,
                0.0,
                &Default::default(),
            );
        }
        let Some((selected, node)) = self.nodes.selected.get().and_then(|at| Some((at, *outline.node(at)?))) else {
            return;
        };
        let at = self.to_canvas(node.at);
        let blue = pen(ACCENT, 1.0);
        for handle in handles(&outline, selected).into_iter().flatten() {
            let handle = self.to_canvas(handle);
            context.draw_line(&blue, at, handle);
            context.draw_rectangle(Some(&white), Some(&blue), square(handle, 3.5), 0.0, 0.0, &Default::default());
        }
        circle(context, ACCENT, HANDLE, at, 4.5);
    }
}
