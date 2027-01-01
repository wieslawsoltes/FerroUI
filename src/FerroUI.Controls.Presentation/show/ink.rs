//! What is drawn over the slides during a show: ink, the point of the laser, and the frame of the
//! link that the keys chose.

use super::session::ShowSession;
use crate::canvas::pen;
use crate::util::solid;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{Color, DrawingContext, Geometry, IPen, PenLineCap, PenLineJoin, StreamGeometry};
use ferroui_base::platform::IGeometryContext;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Ref, StyledElementImpl, VisualImpl,
};
use ferroui_controls::{Control, ControlImpl};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

/// A line that was drawn on a slide, in the coordinates of the slide.
pub struct InkStroke {
    /// The slide by its index.
    pub slide: usize,
    pub points: Vec<Point>,
    pub color: Color,
    /// In pixels of the slide.
    pub width: f64,
    pub is_highlighter: bool,
    drawn: OnceCell<Ref<Geometry>>,
}

impl InkStroke {
    pub(super) fn new(slide: usize, start: Point, color: Color, width: f64, is_highlighter: bool) -> Self {
        Self { slide, points: vec![start], color, width, is_highlighter, drawn: OnceCell::new() }
    }

    pub(super) fn add(&mut self, point: Point) {
        let is_far = |last: &Point| (last.x - point.x).hypot(last.y - point.y) >= 0.5;
        if self.points.last().is_none_or(is_far) {
            self.points.push(point);
            self.drawn.take();
        }
    }

    /// Whether the line goes through a circle.
    pub(super) fn is_near(&self, point: Point, radius: f64) -> bool {
        let reach = radius + self.width / 2.0;
        let distance = |from: Point, to: Point| {
            let (x, y) = (to.x - from.x, to.y - from.y);
            let length = x * x + y * y;
            let at = if length > 0.0 { ((point.x - from.x) * x + (point.y - from.y) * y) / length } else { 0.0 };
            let at = at.clamp(0.0, 1.0);
            (point.x - from.x - at * x).hypot(point.y - from.y - at * y)
        };
        match self.points[..] {
            [only] => distance(only, only) <= reach,
            _ => self.points.windows(2).any(|line| distance(line[0], line[1]) <= reach),
        }
    }

    fn geometry(&self) -> &Ref<Geometry> {
        self.drawn.get_or_init(|| {
            let geometry = StreamGeometry::new();
            let mut context = geometry.open();
            let first = self.points[0];
            context.begin_figure(first, false);
            // Curves from the middle of one piece to the middle of the next one.
            for pair in self.points[1..].windows(2) {
                let middle = Point::new((pair[0].x + pair[1].x) / 2.0, (pair[0].y + pair[1].y) / 2.0);
                context.quadratic_bezier_to(pair[0], middle, true);
            }
            let last = match self.points.len() {
                1 => Point::new(first.x + 0.1, first.y),
                count => self.points[count - 1],
            };
            context.line_to(last, true);
            context.end_figure(false);
            drop(context);
            geometry.upcast()
        })
    }

    fn draw(&self, context: &mut DrawingContext) {
        let opacity = if self.is_highlighter { 0.5 } else { 1.0 };
        let brush = Rc::new(ImmutableSolidColorBrush::with_opacity(self.color, opacity));
        let cap = if self.is_highlighter { PenLineCap::Flat } else { PenLineCap::Round };
        let pen: Rc<dyn IPen> =
            Rc::new(ImmutablePen::new(Some(brush), self.width, None, cap, PenLineJoin::Round, 10.0));
        context.draw_geometry(None, Some(&pen), self.geometry());
    }
}

/// What one layer draws. Each is recorded again only when its own part is different.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Overlay {
    /// The ink that is finished.
    #[default]
    Ink,
    /// The line that is being drawn.
    Stroke,
    /// The laser and the link that was chosen.
    Pointer,
}

/// Draws the ink of the slide that is seen, or another thing over the slide.
#[repr(C)]
pub struct ShowInkLayer {
    base: Control,
    session: RefCell<Option<Rc<ShowSession>>>,
    kind: Cell<Overlay>,
}

ferro_class!(ShowInkLayer: Control);
ferroui_base::ferro_class_info!(ShowInkLayer { new: ShowInkLayer::new });
ferro_impl_classes!(ShowInkLayer: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl, FerroObjectImpl);
ferro_impl_classes!(ShowInkLayer: InputElementImpl);

impl VisualImpl for ShowInkLayer {
    fn render(this: &Self, context: &mut DrawingContext) {
        let Some(session) = this.session.borrow().clone() else { return };
        match this.kind.get() {
            Overlay::Ink => session.strokes().iter().for_each(|stroke| stroke.draw(context)),
            Overlay::Stroke => session.with_current_stroke(|stroke| stroke.draw(context)),
            Overlay::Pointer => draw_pointer(&session, context),
        }
    }
}

impl ShowInkLayer {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: Control::construct(), session: RefCell::default(), kind: Cell::default() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this
    }

    pub(super) fn of(kind: Overlay) -> Ref<Self> {
        let this = Self::new();
        this.kind.set(kind);
        this
    }

    pub fn set_session(&self, session: Option<&Rc<ShowSession>>) {
        *self.session.borrow_mut() = session.cloned();
        self.invalidate_visual();
    }
}

fn draw_pointer(session: &ShowSession, context: &mut DrawingContext) {
    if let Some(laid) = session.focused_link() {
        let corners = laid.corners();
        for (color, width) in [(0xFF00_0000, 3.0), (0xFFFF_FFFF, 1.0)] {
            let pen = pen(color, width);
            for index in 0..corners.len() {
                context.draw_line(&pen, corners[index], corners[(index + 1) % corners.len()]);
            }
        }
    }
    if let Some(point) = session.laser() {
        // A glow around a bright point.
        for (radius, color) in [(12.0, 0x30FF_2020), (8.0, 0x60FF_2020), (5.0, 0xFFFF_2020), (2.0, 0xFFFF_E0E0)] {
            let brush = solid(Color::from_uint32(color));
            context.draw_ellipse_at(Some(&brush), None, point, radius, radius);
        }
    }
}
