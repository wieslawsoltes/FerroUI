//! What is drawn over the sheet while it is edited: the outlines and handles of the selection, the
//! selected text, guides, the grid, and what a drag is doing. All of it is in the coordinates of the
//! control, so it has the same size at every zoom.

use super::pointer::Drag;
use super::target::{Handle, HandleKind};
use super::SlideCanvas;
use crate::session::PresentationSession;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::immutable::{ImmutableDashStyle, ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{
    Color, DrawingContext, Geometry, IBrush, IImmutableBrush, IPen, PenLineCap, PenLineJoin, StreamGeometry,
};
use ferroui_base::platform::IGeometryContext;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Matrix, Point, Rect, Ref, StyledElementImpl,
    VisualImpl, WeakRef,
};
use ferroui_controls::{Control, ControlImpl};
use ferroui_presentation::edit::SnapLine;
use ferroui_presentation::render::LaidShape;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The colors of the handles, which are the same over every slide.
pub(super) const OUTLINE: u32 = 0xFF7A_7A7A;
/// The frame of a diagram while shapes of it are selected.
const FRAME: u32 = 0xFFB0_B0B0;
pub(super) const HANDLE: u32 = 0xFFFF_FFFF;
const ADJUST: u32 = 0xFFFF_C83D;
const CONNECTED: u32 = 0xFF3D_A35D;
const SNAP: u32 = 0xFFE2_5822;
const GUIDE: u32 = 0xB0C0_6000;
const GRID: u32 = 0x3880_8080;
const SELECTED_TEXT: u32 = 0x5A2B_7CD3;
/// Behind an equation with the caret.
const EQUATION: u32 = 0x1E2B_7CD3;
/// The lines under wrong words.
const WRONG: u32 = 0xFFE8_1123;
const SELECTED_CELLS: u32 = 0x3A2B_7CD3;
pub(super) const ACCENT: u32 = 0xFF2B_7CD3;
/// The radius of a handle.
pub(super) const RADIUS: f64 = 5.0;

pub(crate) fn brush(argb: u32) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(Color::from_uint32(argb)))
}

fn make_pen(argb: u32, thickness: f64, dashes: &[f64]) -> Rc<dyn IPen> {
    let brush: Rc<dyn IImmutableBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_uint32(argb)));
    let dashes = (!dashes.is_empty()).then(|| Rc::new(ImmutableDashStyle::new(Some(dashes), 0.0)));
    Rc::new(ImmutablePen::new(Some(brush), thickness, dashes, PenLineCap::Flat, PenLineJoin::Miter, 10.0))
}

pub(crate) fn pen(argb: u32, thickness: f64) -> Rc<dyn IPen> {
    make_pen(argb, thickness, &[])
}

/// Draws the handles of a [`SlideCanvas`].
#[repr(C)]
pub struct SlideOverlay {
    base: Control,
    canvas: RefCell<Option<WeakRef<SlideCanvas>>>,
    /// How often it was drawn, for the tests.
    drawn: Cell<usize>,
}

ferro_class!(SlideOverlay: Control);
ferroui_base::ferro_class_info!(SlideOverlay { new: SlideOverlay::new });
ferro_impl_classes!(SlideOverlay: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl, FerroObjectImpl);
ferro_impl_classes!(SlideOverlay: InputElementImpl);

impl VisualImpl for SlideOverlay {
    fn render(this: &Self, context: &mut DrawingContext) {
        this.drawn.set(this.drawn.get() + 1);
        let canvas = this.canvas.borrow().as_ref().and_then(WeakRef::upgrade);
        if let Some(canvas) = canvas {
            canvas.draw_overlay(context);
        }
    }
}

impl SlideOverlay {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: Control::construct(), canvas: RefCell::default(), drawn: Cell::new(0) }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this
    }

    pub(super) fn set_canvas(&self, canvas: &SlideCanvas) {
        *self.canvas.borrow_mut() = Some(canvas.to_ref().downgrade());
    }

    pub fn drawn(&self) -> usize {
        self.drawn.get()
    }
}

pub(super) fn polygon(context: &mut DrawingContext, pen: &Rc<dyn IPen>, points: &[Point], is_closed: bool) {
    for pair in points.windows(2) {
        context.draw_line(pen, pair[0], pair[1]);
    }
    if let (true, [first, .., last]) = (is_closed, points) {
        context.draw_line(pen, *last, *first);
    }
}

/// A wavy line below each of some areas, as one geometry, so that they are drawn at once.
fn waves(areas: &[(Rect, Matrix)], zoom: f64) -> Option<Ref<Geometry>> {
    const RISE: f64 = 1.0;
    const STEP: f64 = 2.0;
    if areas.is_empty() {
        return None;
    }
    let geometry = StreamGeometry::new();
    let mut lines = geometry.open();
    for (area, matrix) in areas {
        // The waves have the same size at every zoom.
        let (rise, step) = (RISE / zoom, STEP / zoom);
        let y = area.bottom() - rise;
        let (mut x, mut is_up) = (area.x, true);
        lines.begin_figure(matrix.transform(Point::new(x, y)), false);
        while x < area.right() {
            x = (x + step).min(area.right());
            lines.line_to(matrix.transform(Point::new(x, if is_up { y - rise } else { y + rise })), true);
            is_up = !is_up;
        }
        lines.end_figure(false);
    }
    drop(lines);
    Some(geometry.upcast())
}

fn fill(context: &mut DrawingContext, color: u32, rect: Rect) {
    context.draw_rectangle(Some(&brush(color)), None, rect, 0.0, 0.0, &Default::default());
}

pub(super) fn circle(context: &mut DrawingContext, color: u32, edge: u32, center: Point, radius: f64) {
    context.draw_ellipse_at(Some(&brush(color)), Some(&pen(edge, 1.0)), center, radius, radius);
}

impl SlideCanvas {
    fn draw_overlay(&self, context: &mut DrawingContext) {
        let (Some(session), Some(laid)) = (self.session(), self.laid()) else { return };
        let options = session.view_options();
        if options.shows_grid {
            self.draw_grid(context, session.snap_options().grid.unwrap_or(48.0));
        }
        if options.shows_guides {
            self.draw_guides(context);
        }
        if options.shows_comments {
            self.draw_comments(context);
        }
        if self.is_read_only.get() {
            return;
        }
        self.draw_mistakes(context, &session);
        self.draw_text_selection(context);
        let selection = session.read(|editor| editor.selection().clone());
        let is_gesture = session.read(|editor| editor.is_in_gesture()) && !self.composing.get();
        // A diagram shows its frame while shapes of it are selected.
        let frame = selection.shapes.first().and_then(|id| {
            let path = laid.context.sheet.path(*id);
            path.iter().rev().skip(1).find(|shape| shape.diagram().is_some()).map(|shape| shape.id)
        });
        if let Some(frame) = frame.and_then(|id| laid.shape(id)) {
            polygon(context, &make_pen(FRAME, 1.0, &[]), &frame.corners().map(|corner| self.to_canvas(corner)), true);
        }
        for id in &selection.shapes {
            let Some(shape) = laid.shape(*id) else { continue };
            if self.cropped.get() == Some(*id) {
                self.draw_crop(context, shape);
                continue;
            }
            if self.edited_points() == Some(*id) {
                self.draw_nodes(context);
                continue;
            }
            self.draw_outline(context, shape, selection.text.is_some());
        }
        self.draw_chart_part(context);
        if !is_gesture && self.cropped.get().is_none() && self.edited_points().is_none() {
            for handle in self.handles() {
                self.draw_handle(context, &handle);
            }
        }
        self.draw_drag(context);
        self.draw_dropper(context);
    }

    fn draw_outline(&self, context: &mut DrawingContext, laid: &Rc<LaidShape>, is_edited: bool) {
        let corners = laid.corners().map(|corner| self.to_canvas(corner));
        if matches!(laid.shape.content, ferroui_presentation::model::ShapeContent::Connector) {
            return;
        }
        // A text that is edited has a dashed border, as the place where a click selects the shape.
        let dashes: &[f64] = if is_edited { &[4.0, 3.0] } else { &[] };
        polygon(context, &make_pen(OUTLINE, 1.0, dashes), &corners, true);
    }

    fn draw_handle(&self, context: &mut DrawingContext, handle: &Handle) {
        let at = handle.at;
        match handle.kind {
            HandleKind::Resize(_) => circle(context, HANDLE, OUTLINE, at, RADIUS),
            HandleKind::ChartPart(_) => circle(context, HANDLE, ACCENT, at, RADIUS - 1.0),
            HandleKind::Adjust(_) => circle(context, ADJUST, OUTLINE, at, RADIUS),
            HandleKind::ConnectorEnd { is_connected, .. } => {
                circle(context, if is_connected { CONNECTED } else { HANDLE }, OUTLINE, at, RADIUS)
            }
            HandleKind::Rotate => {
                circle(context, HANDLE, OUTLINE, at, RADIUS + 3.0);
                // An arrow around most of a circle.
                let pen = pen(OUTLINE, 1.3);
                let place = |degrees: f64, radius: f64| {
                    let angle = degrees.to_radians();
                    Point::new(at.x + radius * angle.cos(), at.y + radius * angle.sin())
                };
                let arc: Vec<Point> = (0..=12).map(|step| place(-60.0 + f64::from(step) * 24.0, 4.2)).collect();
                polygon(context, &pen, &arc, false);
                let tip = place(-60.0, 4.2);
                context.draw_line(&pen, tip, Point::new(tip.x - 0.3, tip.y - 3.2));
                context.draw_line(&pen, tip, Point::new(tip.x - 3.3, tip.y + 0.6));
            }
        }
    }

    /// The places of wrong words, in the coordinates of their texts, with the way from there.
    pub(crate) fn mistakes(&self, session: &PresentationSession) -> Vec<(Rect, Matrix)> {
        let (zoom, origin) = (self.zoom(), self.origin());
        let to_canvas = Matrix::new(zoom, 0.0, 0.0, zoom, origin.x, origin.y);
        let mut found = Vec::new();
        session.read(|editor| {
            session.visit_mistakes(editor, &mut |place, range| {
                let Some(view) = editor.text_view(place) else { return };
                let Some(layout) = view.layout() else { return };
                let matrix = view.to_sheet() * to_canvas;
                found.extend(layout.selection(range).into_iter().map(|area| (area, matrix)));
            });
        });
        found
    }

    fn draw_mistakes(&self, context: &mut DrawingContext, session: &PresentationSession) {
        if let Some(waves) = waves(&self.mistakes(session), self.zoom()) {
            context.draw_geometry(None, Some(&pen(WRONG, 1.0)), &waves);
        }
    }

    fn draw_text_selection(&self, context: &mut DrawingContext) {
        let zoom = self.zoom();
        let origin = self.origin();
        let to_canvas = Matrix::new(zoom, 0.0, 0.0, zoom, origin.x, origin.y);
        self.read(|editor| {
            if let Some((place, text, _)) = editor.edited_text() {
                let Some(view) = editor.text_view(place) else { return };
                let Some(layout) = view.layout() else { return };
                let state = context.push_transform(view.to_sheet() * to_canvas);
                if let Some(marks) = editor.equation_marks() {
                    fill(context, EQUATION, marks.frame.inflate(2.0 / zoom));
                    for rect in marks.selected {
                        fill(context, SELECTED_TEXT, rect);
                    }
                }
                if !text.is_caret() {
                    for rect in layout.selection(text.to_range()) {
                        fill(context, SELECTED_TEXT, rect);
                    }
                }
                if let Some(range) = self.composed_range() {
                    let line = pen(OUTLINE, 1.0 / zoom);
                    for rect in layout.selection(range) {
                        context.draw_line(&line, rect.bottom_left(), rect.bottom_right());
                    }
                }
                context.pop(state);
                return;
            }
            let Some((table, _, Some(cells))) = editor.selected_table() else { return };
            let laid = editor.laid();
            let Some(laid) = laid.shape(table) else { return };
            if let Some(layout) = &laid.table {
                let state = context.push_transform(laid.to_sheet() * to_canvas);
                fill(context, SELECTED_CELLS, layout.range_bounds(cells));
                context.pop(state);
            }
        });
    }

    fn draw_grid(&self, context: &mut DrawingContext, distance: f64) {
        let Some(laid) = self.laid() else { return };
        // Lines that would be too near each other are left out.
        let mut step = distance.max(1.0);
        while step * self.zoom() < 8.0 {
            step *= 2.0;
        }
        let pen = pen(GRID, 1.0);
        let middle = Point::new(laid.size.width / 2.0, laid.size.height / 2.0);
        let count = (middle.x.max(middle.y) / step).ceil() as i32;
        for index in -count..=count {
            let (x, y) = (middle.x + f64::from(index) * step, middle.y + f64::from(index) * step);
            if (0.0..=laid.size.width).contains(&x) {
                let (from, to) = (self.to_canvas(Point::new(x, 0.0)), self.to_canvas(Point::new(x, laid.size.height)));
                context.draw_line(&pen, from, to);
            }
            if (0.0..=laid.size.height).contains(&y) {
                let (from, to) = (self.to_canvas(Point::new(0.0, y)), self.to_canvas(Point::new(laid.size.width, y)));
                context.draw_line(&pen, from, to);
            }
        }
    }

    fn draw_guides(&self, context: &mut DrawingContext) {
        let Some(laid) = self.laid() else { return };
        let guides = self.read(|editor| editor.document().guides()).unwrap_or_default();
        let pen = make_pen(GUIDE, 1.0, &[6.0, 3.0]);
        for guide in guides {
            let at = ferroui_openxml::units::emu_to_pixels(guide.position);
            let (from, to) = match guide.is_horizontal {
                true => (Point::new(0.0, at), Point::new(laid.size.width, at)),
                false => (Point::new(at, 0.0), Point::new(at, laid.size.height)),
            };
            let (from, to) = (self.to_canvas(from), self.to_canvas(to));
            context.draw_line(&pen, from, to);
        }
    }

    fn draw_comments(&self, context: &mut DrawingContext) {
        for (_, place) in self.comment_marks() {
            let edge = pen(0xFF8A_6D00, 1.0);
            let bubble = Some(brush(0xFFFF_E08A));
            context.draw_rectangle(bubble.as_ref(), Some(&edge), place, 4.0, 4.0, &Default::default());
            for line in 0..3 {
                let y = place.y + 5.0 + f64::from(line) * 3.5;
                context.draw_line(&edge, Point::new(place.x + 4.0, y), Point::new(place.right() - 4.0, y));
            }
        }
    }

    fn draw_drag(&self, context: &mut DrawingContext) {
        let accent = pen(ACCENT, 1.0);
        match &*self.drag.borrow() {
            Drag::Move { lines, .. } | Drag::Resize { lines, .. } => self.draw_snap_lines(context, lines),
            Drag::Marquee { start, now, .. } => {
                let area = self.to_canvas_rect(rect_of(*start, *now));
                let inside = Some(brush(0x202B_7CD3));
                context.draw_rectangle(inside.as_ref(), Some(&accent), area, 0.0, 0.0, &Default::default());
            }
            Drag::Draw { start, now, .. } => {
                let area = self.to_canvas_rect(rect_of(*start, *now));
                context.draw_rectangle(None, Some(&accent), area, 0.0, 0.0, &Default::default());
            }
            Drag::Connect { start, now, .. } => {
                context.draw_line(&accent, self.to_canvas(start.point), self.to_canvas(now.point));
            }
            Drag::Stroke { points } => {
                let (color, width) = self.stroke_look();
                let points: Vec<Point> = points.iter().map(|point| self.to_canvas(*point)).collect();
                polygon(context, &pen(color, width * self.zoom()), &points, false);
            }
            _ => {}
        }
        let points = self.points.borrow();
        if !points.is_empty() {
            let points: Vec<Point> =
                points.iter().copied().chain(self.pointer.get()).map(|point| self.to_canvas(point)).collect();
            polygon(context, &accent, &points, false);
        }
        drop(points);
        for site in self.visible_sites() {
            circle(context, HANDLE, ACCENT, self.to_canvas(site), 3.5);
        }
    }

    fn draw_snap_lines(&self, context: &mut DrawingContext, lines: &[SnapLine]) {
        let pen = make_pen(SNAP, 1.0, &[4.0, 2.0]);
        for line in lines {
            match *line {
                SnapLine::Aligned { from, to } => context.draw_line(&pen, self.to_canvas(from), self.to_canvas(to)),
                SnapLine::Space { from, to } => {
                    let (from, to) = (self.to_canvas(from), self.to_canvas(to));
                    let solid = super::overlay::pen(SNAP, 1.0);
                    context.draw_line(&solid, from, to);
                    // The ends have arrows.
                    let length = (to.x - from.x).hypot(to.y - from.y).max(1.0);
                    let (x, y) = ((to.x - from.x) / length * 4.0, (to.y - from.y) / length * 4.0);
                    for (tip, x, y) in [(from, x, y), (to, -x, -y)] {
                        context.draw_line(&solid, tip, Point::new(tip.x + x - y, tip.y + y + x));
                        context.draw_line(&solid, tip, Point::new(tip.x + x + y, tip.y + y - x));
                    }
                }
            }
        }
    }

    fn draw_crop(&self, context: &mut DrawingContext, laid: &Rc<LaidShape>) {
        let Some(frame) = self.crop_frame(laid) else { return };
        let (zoom, origin) = (self.zoom(), self.origin());
        let to_canvas = laid.to_sheet() * Matrix::new(zoom, 0.0, 0.0, zoom, origin.x, origin.y);
        // What is cut off is dark.
        let (whole, kept) = (frame.whole, Rect::from_size(laid.size()));
        let state = context.push_transform(to_canvas);
        for part in [
            Rect::new(whole.x, whole.y, whole.width, (kept.y - whole.y).max(0.0)),
            Rect::new(whole.x, kept.bottom(), whole.width, (whole.bottom() - kept.bottom()).max(0.0)),
            Rect::new(whole.x, kept.y, (kept.x - whole.x).max(0.0), kept.height),
            Rect::new(kept.right(), kept.y, (whole.right() - kept.right()).max(0.0), kept.height),
        ] {
            fill(context, 0x6000_0000, part);
        }
        context.pop(state);
        let corners = |rect: Rect| {
            [rect.top_left(), rect.top_right(), rect.bottom_right(), rect.bottom_left()]
                .map(|corner| corner * to_canvas)
        };
        polygon(context, &pen(OUTLINE, 1.0), &corners(whole), true);
        let corners = corners(kept);
        polygon(context, &pen(0xFF00_0000, 1.0), &corners, true);
        // Brackets at the corners and bars at the sides.
        let toward = |from: Point, to: Point, length: f64| {
            let distance = (to.x - from.x).hypot(to.y - from.y).max(1.0);
            let part = (length / distance).min(0.5);
            Point::new(from.x + (to.x - from.x) * part, from.y + (to.y - from.y) * part)
        };
        for (width, color) in [(5.0, 0xFFFF_FFFF), (3.0, 0xFF00_0000)] {
            let pen = pen(color, width);
            for index in 0..4 {
                let (before, at, next) = (corners[(index + 3) % 4], corners[index], corners[(index + 1) % 4]);
                context.draw_line(&pen, at, toward(at, before, 16.0));
                context.draw_line(&pen, at, toward(at, next, 16.0));
                let middle = Point::new((at.x + next.x) / 2.0, (at.y + next.y) / 2.0);
                context.draw_line(&pen, toward(middle, at, 8.0), toward(middle, next, 8.0));
            }
        }
    }
}

pub(super) fn rect_of(one: Point, two: Point) -> Rect {
    Rect::new(one.x.min(two.x), one.y.min(two.y), (one.x - two.x).abs(), (one.y - two.y).abs())
}
