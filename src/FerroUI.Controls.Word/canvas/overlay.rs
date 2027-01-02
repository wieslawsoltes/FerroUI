//! What is drawn over the pages while they are edited: the frames and handles of objects, tables
//! and content controls, the edges of headers, and what a drag is doing. All of it is in the
//! coordinates of the control, so it has the same size at every zoom.

use super::draw_table::Stroke;
use super::outline::SectionDrag;
use super::pointer::Drag;
use super::table_marks::{AddMark, MARK};
use super::target::Handle;
use super::tools::drawn_area;
use super::{WordCanvas, WordTool};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::immutable::{ImmutableDashStyle, ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{
    Color, DrawingContext, FlowDirection, FontFamily, FormattedText, Geometry, IBrush,
    IImmutableBrush, IPen, PenLineCap, PenLineJoin, StreamGeometry, Typeface,
};
use ferroui_base::platform::IGeometryContext;
use ferroui_base::utilities::Locale;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect, Ref,
    StyledElementImpl, VisualImpl, WeakRef,
};
use ferroui_controls::{Control, ControlImpl};
use ferroui_document_text::symbol_to_unicode;
use ferroui_word_layout::ObjectPlace;
use ferroui_word_model::Object;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The colors of the handles, which are the same over every page.
pub(super) const OUTLINE: u32 = 0xFF7A_7A7A;
pub(super) const HANDLE: u32 = 0xFFFF_FFFF;
const ACCENT: u32 = 0xFF2B_7CD3;
const CONTROL: u32 = 0xFF9A_9A9A;
const CONTROL_TAB: u32 = 0xFFE6_E6E6;
const EDGE: u32 = 0xFF2B_7CD3;
const EDGE_TAB: u32 = 0xFFE1_ECF7;
const TEXT: u32 = 0xFF1F_3B5B;
const CROP: u32 = 0xFF20_2020;
/// The radius of a handle.
pub(super) const RADIUS: f64 = 5.0;

pub(crate) fn brush(argb: u32) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(Color::from_uint32(argb)))
}

fn make_pen(argb: u32, thickness: f64, dashes: &[f64]) -> Rc<dyn IPen> {
    let brush: Rc<dyn IImmutableBrush> =
        Rc::new(ImmutableSolidColorBrush::new(Color::from_uint32(argb)));
    let dashes = (!dashes.is_empty()).then(|| Rc::new(ImmutableDashStyle::new(Some(dashes), 0.0)));
    let (cap, join) = (PenLineCap::Flat, PenLineJoin::Miter);
    Rc::new(ImmutablePen::new(
        Some(brush),
        thickness,
        dashes,
        cap,
        join,
        10.0,
    ))
}

pub(crate) fn pen(argb: u32, thickness: f64) -> Rc<dyn IPen> {
    make_pen(argb, thickness, &[])
}

/// Draws the handles of a [`WordCanvas`].
#[repr(C)]
pub struct WordOverlay {
    base: Control,
    canvas: RefCell<Option<WeakRef<WordCanvas>>>,
    /// How often it was drawn, for the tests.
    drawn: Cell<usize>,
}

ferro_class!(WordOverlay: Control);
ferroui_base::ferro_class_info!(WordOverlay {
    new: WordOverlay::new
});
ferro_impl_classes!(WordOverlay: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl);
ferro_impl_classes!(WordOverlay: InputElementImpl, FerroObjectImpl);

impl VisualImpl for WordOverlay {
    fn render(this: &Self, context: &mut DrawingContext) {
        this.drawn.set(this.drawn.get() + 1);
        let canvas = this.canvas.borrow().as_ref().and_then(WeakRef::upgrade);
        if let Some(canvas) = canvas {
            canvas.draw_overlay(context);
        }
    }
}

impl WordOverlay {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            canvas: RefCell::default(),
            drawn: Cell::new(0),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this
    }

    pub(super) fn set_canvas(&self, canvas: &WordCanvas) {
        *self.canvas.borrow_mut() = Some(canvas.to_ref().downgrade());
    }

    /// How often it was drawn.
    pub fn drawn(&self) -> usize {
        self.drawn.get()
    }
}

pub(super) fn circle(context: &mut DrawingContext, fill: u32, edge: u32, at: Point, radius: f64) {
    context.draw_ellipse_at(
        Some(&brush(fill)),
        Some(&pen(edge, 1.0)),
        at,
        radius,
        radius,
    );
}

pub(super) fn polygon(
    context: &mut DrawingContext,
    pen: &Rc<dyn IPen>,
    points: &[Point],
    is_closed: bool,
) {
    for pair in points.windows(2) {
        context.draw_line(pen, pair[0], pair[1]);
    }
    if let (true, [first, .., last]) = (is_closed, points) {
        context.draw_line(pen, *last, *first);
    }
}

/// A rectangle with lines on whole pixels.
fn frame(context: &mut DrawingContext, fill: Option<u32>, pen: &Rc<dyn IPen>, area: Rect) {
    let area = Rect::new(
        area.x.round() + 0.5,
        area.y.round() + 0.5,
        area.width.round(),
        area.height.round(),
    );
    let fill = fill.map(brush);
    context.draw_rectangle(
        fill.as_ref(),
        Some(pen),
        area,
        0.0,
        0.0,
        &Default::default(),
    );
}

pub(super) fn words(value: &str, size: f64, color: u32) -> FormattedText {
    FormattedText::new(
        value,
        Locale::UNKNOWN,
        FlowDirection::LeftToRight,
        Typeface::default_typeface(),
        size,
        Some(brush(color)),
    )
}

/// Draws a symbol of a font in the middle of an area, for the pictures of the dialogs.
pub(crate) fn draw_symbol(
    context: &mut DrawingContext,
    value: &str,
    font: Option<&str>,
    color: Color,
    area: Rect,
) {
    // As the pages show it when the symbol font is not there.
    let known: Option<String> = font.and_then(|font| {
        let units = value.encode_utf16();
        let chars = units
            .map(|unit| symbol_to_unicode(font, unit).and_then(|code| char::from_u32(code.into())));
        chars.collect()
    });
    let font = font.filter(|_| known.is_none());
    let value = known.as_deref().unwrap_or(value);
    let typeface = font.map_or_else(Typeface::default_typeface, |font| {
        Typeface::new(FontFamily::new(font))
    });
    let size = (area.height * 0.62).clamp(8.0, 28.0);
    let text = FormattedText::new(
        value,
        Locale::UNKNOWN,
        FlowDirection::LeftToRight,
        typeface,
        size,
        Some(brush(color.to_uint32())),
    );
    let at = Point::new(
        area.x + (area.width - text.width()) / 2.0,
        area.y + (area.height - text.height()) / 2.0,
    );
    context.draw_text(&text, at);
}

/// A small label with a border. Returns its place.
fn tab(
    context: &mut DrawingContext,
    label: &str,
    (x, y): (f64, f64),
    (fill, edge, color): (u32, u32, u32),
    from_right: bool,
) -> Rect {
    let label = words(label, 11.0, color);
    let (width, height) = (label.width() + 12.0, label.height() + 4.0);
    let area = Rect::new(if from_right { x - width } else { x }, y, width, height);
    frame(context, Some(fill), &pen(edge, 1.0), area);
    context.draw_text(&label, Point::new(area.x + 6.5, area.y + 2.5));
    area
}

impl WordCanvas {
    fn draw_overlay(&self, context: &mut DrawingContext) {
        if self.session().is_none() {
            return;
        }
        if self.is_in_edge() {
            self.draw_edges(context);
        }
        for (at, is_folded) in self.fold_marks() {
            draw_fold_mark(context, at, is_folded);
        }
        if self.is_read_only() {
            return;
        }
        self.draw_composed(context);
        self.draw_control(context);
        for area in self.equation_frames() {
            frame(context, None, &pen(CONTROL, 1.0), area);
        }
        self.draw_object(context);
        if matches!(&*self.drag.borrow(), Drag::None) {
            if let Some((.., place)) = self.table_handle() {
                draw_table_handle(context, place);
            }
            if let Some((_, place)) = self.table_corner() {
                frame(context, Some(HANDLE), &pen(OUTLINE, 1.0), place);
            }
            if let Some(mark) = &*self.add_mark.borrow() {
                draw_add_mark(context, mark);
            }
        }
        self.draw_grips(context);
        self.draw_drag(context);
    }

    /// The line below text that an input method has not finished.
    fn draw_composed(&self, context: &mut DrawingContext) {
        let Some(range) = self.composed_range() else {
            return;
        };
        let Some(session) = self.session() else {
            return;
        };
        let page = self.focus_page.get();
        let pen = pen(OUTLINE, 1.0);
        for patch in session.locate(|_, locator| locator.selection(page, &range)) {
            let (rect, matrix) = (patch.rect, patch.matrix);
            let ends = [rect.bottom_left(), rect.bottom_right()];
            let [from, to] = ends.map(|end| self.to_canvas(page, matrix.transform(end)));
            context.draw_line(&pen, from, to);
        }
    }

    fn draw_object(&self, context: &mut DrawingContext) {
        let Some(object) = self.selected_object() else {
            self.draw_box(context);
            return;
        };
        let corners_of = |object: &ObjectPlace| {
            let (rect, matrix) = (object.place.rect, object.place.matrix);
            [
                rect.top_left(),
                rect.top_right(),
                rect.bottom_right(),
                rect.bottom_left(),
            ]
            .map(|corner| self.to_canvas(object.page, matrix.transform(corner)))
        };
        let members = self.selected_member_places(&object);
        let corners = corners_of(members.last().unwrap_or(&object));
        polygon(context, &pen(OUTLINE, 1.0), &corners, true);
        if let Some((_, others)) = members.split_last() {
            let around = make_pen(OUTLINE, 1.0, &[4.0, 3.0]);
            polygon(context, &around, &corners_of(&object), true);
            for other in others {
                polygon(context, &pen(OUTLINE, 1.0), &corners_of(other), true);
            }
        }
        for other in self.selected_objects() {
            if other.position != object.position {
                polygon(context, &pen(OUTLINE, 1.0), &corners_of(&other), true);
            }
        }
        self.draw_chart_part(context, &object);
        self.draw_node(context, &object);
        if matches!(&*self.drag.borrow(), Drag::Object(drag) if drag.is_moving) {
            return;
        }
        let handles = self.handles();
        if self.is_cropping.get() {
            let pen = pen(CROP, 4.0);
            let middle = corners.iter().fold(Point::default(), |sum, corner| {
                Point::new(sum.x + corner.x / 4.0, sum.y + corner.y / 4.0)
            });
            for (handle, at) in handles {
                let Handle::Resize(x, y) = handle else {
                    continue;
                };
                let beside = |place: Point, to: Point| {
                    let (x, y) = (to.x - place.x, to.y - place.y);
                    let length = (x * x + y * y).sqrt().max(0.01);
                    Point::new(place.x + x / length * 12.0, place.y + y / length * 12.0)
                };
                if x != 0 && y != 0 {
                    let index = corners
                        .iter()
                        .position(|corner| near(*corner, at))
                        .unwrap_or(0);
                    for other in [corners[(index + 1) % 4], corners[(index + 3) % 4]] {
                        context.draw_line(&pen, at, beside(at, other));
                    }
                } else {
                    // Across the way from the middle to the side.
                    let way = Point::new(at.x - middle.x, at.y - middle.y);
                    let side = Point::new(at.x - way.y, at.y + way.x);
                    let other = Point::new(at.x + way.y, at.y - way.x);
                    context.draw_line(&pen, beside(at, side), beside(at, other));
                }
            }
            return;
        }
        for (_, at) in self.chart_handles() {
            circle(context, HANDLE, OUTLINE, at, RADIUS - 1.0);
        }
        for (handle, at) in handles {
            let fill = brush(HANDLE);
            let edge = pen(OUTLINE, 1.0);
            if handle != Handle::Rotate {
                context.draw_ellipse_at(Some(&fill), Some(&edge), at, RADIUS, RADIUS);
                continue;
            }
            context.draw_ellipse_at(Some(&fill), Some(&edge), at, RADIUS + 3.0, RADIUS + 3.0);
            // An arrow around most of a circle.
            let pen = pen(OUTLINE, 1.3);
            let place = |degrees: f64| {
                let angle = degrees.to_radians();
                Point::new(at.x + 4.2 * angle.cos(), at.y + 4.2 * angle.sin())
            };
            let arc: Vec<Point> = (0..=12)
                .map(|step| place(-60.0 + f64::from(step) * 24.0))
                .collect();
            polygon(context, &pen, &arc, false);
            let tip = place(-60.0);
            context.draw_line(&pen, tip, Point::new(tip.x - 0.3, tip.y - 3.2));
            context.draw_line(&pen, tip, Point::new(tip.x - 3.3, tip.y + 0.6));
        }
    }

    /// The dashed border of the shape whose text is edited.
    fn draw_box(&self, context: &mut DrawingContext) {
        let near = self.focus_page.get();
        let found = self.session().and_then(|session| {
            session.locate(|editor, locator| {
                let story = editor.selection().focus.story;
                let at = editor.document().drawing_of(story)?;
                Some((locator.object(&at, near)?, story))
            })
        });
        let Some((object, story)) =
            found.filter(|(object, _)| matches!(*object.object, Object::Drawing(_)))
        else {
            return;
        };
        let place = self.place_of_text(&object, story);
        let (rect, matrix) = (place.rect, place.matrix);
        let corners = [
            rect.top_left(),
            rect.top_right(),
            rect.bottom_right(),
            rect.bottom_left(),
        ]
        .map(|corner| self.to_canvas(object.page, matrix.transform(corner)));
        polygon(
            context,
            &make_pen(OUTLINE, 1.0, &[4.0, 3.0]),
            &corners,
            true,
        );
    }

    /// The frame, the title and the button of the content control with the caret.
    fn draw_control(&self, context: &mut DrawingContext) {
        let Some(control) = self.control_frame() else {
            return;
        };
        let line = pen(CONTROL, 1.0);
        for area in &control.areas {
            frame(context, None, &line, *area);
        }
        let Some(first) = control.areas.first() else {
            return;
        };
        if !control.title.is_empty() {
            let height = words(&control.title, 11.0, TEXT).height() + 4.0;
            let at = (first.x, first.y - height);
            tab(
                context,
                &control.title,
                at,
                (CONTROL_TAB, CONTROL, 0xFF40_4040),
                false,
            );
        }
        if let Some(button) = self.control_button() {
            frame(context, Some(CONTROL_TAB), &line, button);
            let middle = button.center();
            let pen = pen(0xFF40_4040, 1.5);
            let arrow = [(-3.5, -1.5), (0.0, 2.0), (3.5, -1.5)];
            let arrow = arrow.map(|(x, y)| Point::new(middle.x + x + 0.5, middle.y + y + 0.5));
            polygon(context, &pen, &arrow, false);
        }
    }

    /// The dashed lines between the text and the headers and footers while those are edited.
    fn draw_edges(&self, context: &mut DrawingContext) {
        let Some(session) = self.session() else {
            return;
        };
        let line = make_pen(EDGE, 1.0, &[6.0, 4.0]);
        for page in self.shown_pages() {
            let Some(place) = self.page_rect(page) else {
                continue;
            };
            for footer in [false, true] {
                let edge = session.layout(|layout, _| layout.page_edge(page, footer));
                let (Some(edge), Some((label, is_linked))) = (edge, self.edge_label(page, footer))
                else {
                    continue;
                };
                let area = self.to_canvas_rect(page, edge.area);
                let y = if footer { area.y } else { area.bottom() };
                let y = y.round() + 0.5;
                context.draw_line(&line, Point::new(place.x, y), Point::new(place.right(), y));
                let height = words(&label, 11.0, TEXT).height() + 4.0;
                let top = if footer { y - height } else { y };
                let colors = (EDGE_TAB, EDGE, TEXT);
                tab(context, &label, (place.x + 8.0, top), colors, false);
                if is_linked {
                    let right = (place.right() - 8.0, top);
                    tab(context, "Same as Previous", right, colors, true);
                }
            }
        }
    }

    fn draw_drag(&self, context: &mut DrawingContext) {
        match &*self.drag.borrow() {
            Drag::Section(SectionDrag {
                to: Some((_, from, end)),
                ..
            }) => {
                let pen = make_pen(0xFF20_2020, 1.5, &[1.5, 1.5]);
                context.draw_line(&pen, *from, Point::new(*end, from.y));
            }
            Drag::MoveText { to: Some(to), .. } => {
                let near = self
                    .pointer
                    .get()
                    .and_then(|at| self.page_at(at))
                    .unwrap_or(0);
                let caret = self.session().and_then(|session| {
                    session.locate(|_, locator| locator.caret(to, false, near))
                });
                if let Some(caret) = caret {
                    let (rect, matrix) = (caret.place.rect, caret.place.matrix);
                    let ends = [rect.top_left(), rect.bottom_left()];
                    let [from, to] =
                        ends.map(|end| self.to_canvas(caret.page, matrix.transform(end)));
                    context.draw_line(&make_pen(0xFF20_2020, 1.5, &[1.5, 1.5]), from, to);
                }
            }
            Drag::Edge(drag) if drag.is_moving => {
                if let Some((from, to)) = self.edge_line(drag) {
                    context.draw_line(&make_pen(OUTLINE, 1.0, &[3.0, 3.0]), from, to);
                }
            }
            Drag::Ink(drawn) => self.draw_wet_ink(context, drawn),
            Drag::Erase(at, width) => {
                let (line, radius) = (pen(OUTLINE, 1.0), self.eraser_radius(*width));
                let fill = brush(0x40FF_FFFF);
                let circle = Rect::new(at.x, at.y, 0.0, 0.0).inflate(radius);
                context.draw_ellipse(Some(&fill), Some(&line), circle);
            }
            Drag::Draw { start, now } => {
                let tool = self.tool();
                let line = pen(ACCENT, 1.0);
                if matches!(&tool, WordTool::Shape(name) if name.starts_with("line")) {
                    context.draw_line(&line, *start, *now);
                    return;
                }
                let stroke = (tool == WordTool::Table).then(|| self.stroke(*start, *now));
                let end = match stroke {
                    Some(Stroke::Vertical) => Some(Point::new(start.x, now.y)),
                    Some(Stroke::Horizontal) => Some(Point::new(now.x, start.y)),
                    Some(Stroke::Diagonal) => Some(*now),
                    Some(Stroke::Frame) | None => None,
                };
                if let Some(end) = end {
                    context.draw_line(&line, *start, end);
                    return;
                }
                let area = drawn_area(*start, *now, false, Default::default());
                frame(context, None, &line, area);
            }
            _ => {}
        }
    }
}

fn near(one: Point, other: Point) -> bool {
    (one.x - other.x).abs() < 1.0 && (one.y - other.y).abs() < 1.0
}

/// The triangle beside a heading: it points to the text when that is hidden, and down else.
fn draw_fold_mark(context: &mut DrawingContext, at: Point, is_folded: bool) {
    let corners = match is_folded {
        true => [(-2.5, -4.5), (2.5, 0.0), (-2.5, 4.5)],
        false => [(3.0, -3.5), (3.0, 3.5), (-4.0, 3.5)],
    };
    let corners = corners.map(|(x, y)| Point::new(at.x + x, at.y + y));
    let geometry = StreamGeometry::new();
    let mut lines = geometry.open();
    lines.begin_figure(corners[0], true);
    lines.line_to(corners[1], true);
    lines.line_to(corners[2], true);
    lines.end_figure(true);
    drop(lines);
    let geometry: Ref<Geometry> = geometry.upcast();
    let fill = is_folded.then(|| brush(OUTLINE));
    let line = pen(OUTLINE, 1.0);
    context.draw_geometry(fill.as_ref(), Some(&line), &geometry);
}

/// A cross with arrows in a small box.
/// A plus in a circle, and a line where the new row or column comes.
fn draw_add_mark(context: &mut DrawingContext, mark: &AddMark) {
    let (fill, edge) = if mark.is_over {
        (ACCENT, ACCENT)
    } else {
        (HANDLE, OUTLINE)
    };
    let at = Point::new(mark.at.x.round() + 0.5, mark.at.y.round() + 0.5);
    let (from, to) = if mark.is_row {
        let x = at.x + MARK;
        (Point::new(x, at.y), Point::new(mark.end.x, at.y))
    } else {
        let y = at.y + MARK;
        (Point::new(at.x, y), Point::new(at.x, mark.end.y))
    };
    context.draw_line(&pen(edge, if mark.is_over { 2.0 } else { 1.0 }), from, to);
    circle(context, fill, edge, at, MARK);
    let sign = pen(if mark.is_over { HANDLE } else { 0xFF40_4040 }, 1.5);
    let side = |x: f64, y: f64| Point::new(at.x + x, at.y + y);
    context.draw_line(&sign, side(-3.5, 0.0), side(3.5, 0.0));
    context.draw_line(&sign, side(0.0, -3.5), side(0.0, 3.5));
}

fn draw_table_handle(context: &mut DrawingContext, place: Rect) {
    frame(context, Some(HANDLE), &pen(OUTLINE, 1.0), place);
    let middle = place.center();
    let (x, y) = (middle.x.round() + 0.5, middle.y.round() + 0.5);
    let pen = pen(0xFF40_4040, 1.0);
    let at = |across: f64, down: f64| Point::new(x + across, y + down);
    context.draw_line(&pen, at(-4.0, 0.0), at(4.0, 0.0));
    context.draw_line(&pen, at(0.0, -4.0), at(0.0, 4.0));
    for (across, down) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        let tip = at(4.0 * across, 4.0 * down);
        for side in [-1.5, 1.5] {
            let back = Point::new(
                tip.x - 1.5 * across + side * down,
                tip.y - 1.5 * down + side * across,
            );
            context.draw_line(&pen, tip, back);
        }
    }
}
