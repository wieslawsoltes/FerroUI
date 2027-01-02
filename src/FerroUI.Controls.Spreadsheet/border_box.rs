//! The picture of cells with borders, whose edges are set by clicking on them.

use ferroui_base::input::{InputElementImpl, InputElementImplExt, PointerPressedEventArgs};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::immutable::{ImmutableDashStyle, ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{BoxShadows, Color, DrawingContext, IImmutableBrush, IPen, PenLineCap, PenLineJoin};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect, Ref, Size, StyledElementImpl, VisualImpl,
};
use ferroui_controls::{Control, ControlImpl};
use ferroui_spreadsheet_core::style::{Border, BorderStyle};
use ferroui_spreadsheet_core::StyleChange;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The edges in the order of [`BorderBox::lines`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    Left,
    Right,
    Top,
    Bottom,
    InnerVertical,
    InnerHorizontal,
    DiagonalUp,
    DiagonalDown,
}

pub(crate) const EDGES: [Edge; 8] = [
    Edge::Left,
    Edge::Right,
    Edge::Top,
    Edge::Bottom,
    Edge::InnerVertical,
    Edge::InnerHorizontal,
    Edge::DiagonalUp,
    Edge::DiagonalDown,
];

/// The room around the cells.
const ROOM: f64 = 14.0;

/// Shows the borders of a selection. A click on an edge draws the current line there, or takes it
/// away.
#[repr(C)]
pub struct BorderBox {
    base: Control,
    /// A line for each edge; `None` where the cells differ.
    lines: RefCell<[Option<Border>; 8]>,
    line: Cell<Border>,
    /// Whether there are cells beside each other and above each other.
    inner: Cell<(bool, bool)>,
    colors: RefCell<Rc<dyn Fn(Border) -> u32>>,
    changed: Rc<HandlerList<dyn Fn()>>,
}

ferro_class!(BorderBox: Control);
ferroui_base::ferro_class_info!(BorderBox { new: BorderBox::new });
ferro_impl_classes!(BorderBox: StyledElementImpl, InteractiveImpl, ControlImpl, FerroObjectImpl);

impl LayoutableImpl for BorderBox {
    fn measure_override(_this: &Self, _available: Size) -> Size {
        Size::new(210.0, 130.0)
    }
}

impl InputElementImpl for BorderBox {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);
        if let Some(edge) = this.edge_at(e.get_position(Some(this))) {
            this.toggle(edge);
            e.set_handled(true);
        }
    }
}

/// A pen for a border, and how many lines it has.
pub(crate) fn border_pen(style: BorderStyle, color: u32) -> Option<(Rc<dyn IPen>, u32)> {
    use BorderStyle as B;
    let (thickness, dashes, count): (f64, &[f64], u32) = match style {
        B::None => return None,
        B::Hair => (1.0, &[1.0, 1.0], 1),
        B::Dotted => (1.0, &[2.0, 2.0], 1),
        B::DashDotDot => (1.0, &[9.0, 3.0, 3.0, 3.0, 3.0, 3.0], 1),
        B::DashDot => (1.0, &[9.0, 3.0, 3.0, 3.0], 1),
        B::Dashed => (1.0, &[3.0, 1.0], 1),
        B::Thin => (1.0, &[], 1),
        B::MediumDashDotDot => (2.0, &[4.5, 1.5, 1.5, 1.5, 1.5, 1.5], 1),
        B::SlantDashDot | B::MediumDashDot => (2.0, &[4.5, 1.5, 1.5, 1.5], 1),
        B::MediumDashed => (2.0, &[4.5, 1.5], 1),
        B::Medium => (2.0, &[], 1),
        B::Thick => (3.0, &[], 1),
        B::Double => (1.0, &[], 2),
    };
    let brush: Rc<dyn IImmutableBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_uint32(color)));
    let dashes = (!dashes.is_empty()).then(|| Rc::new(ImmutableDashStyle::new(Some(dashes), 0.0)));
    Some((Rc::new(ImmutablePen::new(Some(brush), thickness, dashes, PenLineCap::Flat, PenLineJoin::Miter, 10.0)), count))
}

pub(crate) fn draw_border(context: &mut DrawingContext, border: Border, color: u32, from: Point, to: Point) {
    let Some((pen, count)) = border_pen(border.style, color) else {
        return;
    };
    if count == 1 {
        context.draw_line(&pen, from, to);
        return;
    }
    let is_level = (from.y - to.y).abs() < 0.5;
    for by in [-1.0, 1.0] {
        let moved = |at: Point| {
            if is_level {
                Point::new(at.x, at.y + by)
            } else {
                Point::new(at.x + by, at.y)
            }
        };
        context.draw_line(&pen, moved(from), moved(to));
    }
}

impl VisualImpl for BorderBox {
    fn render(this: &Self, context: &mut DrawingContext) {
        let area = Rect::from_size(this.bounds().size());
        let sheet = crate::util::brush(0xFFFF_FFFF);
        context.draw_rectangle(Some(&sheet), None, area, 0.0, 0.0, &BoxShadows::default());
        let cells = this.cells();
        let text = crate::util::brush(0xFFD8_D8D8);
        let (across, down) = this.inner.get();
        let (columns, rows) = (if across { 2 } else { 1 }, if down { 2 } else { 1 });
        for row in 0..rows {
            for column in 0..columns {
                let (width, height) = (cells.width / f64::from(columns), cells.height / f64::from(rows));
                let cell = Rect::new(cells.x + width * f64::from(column), cells.y + height * f64::from(row), width, height);
                for line in 0..2 {
                    let bar = Rect::new(cell.x + width * 0.2, cell.y + height * (0.34 + 0.2 * f64::from(line)), width * 0.6, 3.0);
                    context.draw_rectangle(Some(&text), None, bar, 0.0, 0.0, &BoxShadows::default());
                }
            }
        }
        let lines = *this.lines.borrow();
        for (edge, line) in EDGES.into_iter().zip(lines) {
            let Some((from, to)) = this.place_of(edge) else {
                continue;
            };
            match line {
                Some(line) => draw_border(context, line, this.colors.borrow()(line), from, to),
                // The cells differ here.
                None => {
                    draw_border(context, Border::new(BorderStyle::Thick, line.unwrap_or_default().color), 0x50_80_80_80, from, to)
                }
            }
        }
    }
}

impl BorderBox {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            lines: RefCell::new([Some(Border::default()); 8]),
            line: Cell::new(Border::new(BorderStyle::Thin, ferroui_spreadsheet_core::Color::Automatic)),
            inner: Cell::new((true, true)),
            colors: RefCell::new(Rc::new(|_| 0xFF00_0000)),
            changed: Rc::new(HandlerList::new()),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    fn cells(&self) -> Rect {
        Rect::from_size(self.bounds().size()).deflate(ROOM)
    }

    fn place_of(&self, edge: Edge) -> Option<(Point, Point)> {
        let cells = self.cells();
        let (left, top, right, bottom) =
            (cells.x.round() + 0.5, cells.y.round() + 0.5, cells.right().round() - 0.5, cells.bottom().round() - 0.5);
        let (middle, center) = (((left + right) / 2.0).round() + 0.5, ((top + bottom) / 2.0).round() + 0.5);
        let (across, down) = self.inner.get();
        Some(match edge {
            Edge::Left => (Point::new(left, top), Point::new(left, bottom)),
            Edge::Right => (Point::new(right, top), Point::new(right, bottom)),
            Edge::Top => (Point::new(left, top), Point::new(right, top)),
            Edge::Bottom => (Point::new(left, bottom), Point::new(right, bottom)),
            Edge::InnerVertical if across => (Point::new(middle, top), Point::new(middle, bottom)),
            Edge::InnerHorizontal if down => (Point::new(left, center), Point::new(right, center)),
            Edge::DiagonalUp => (Point::new(left, bottom), Point::new(right, top)),
            Edge::DiagonalDown => (Point::new(left, top), Point::new(right, bottom)),
            _ => return None,
        })
    }

    fn edge_at(&self, at: Point) -> Option<Edge> {
        let distance = |edge: &Edge| {
            let (from, to) = self.place_of(*edge)?;
            let (dx, dy) = (to.x - from.x, to.y - from.y);
            let along = (((at.x - from.x) * dx + (at.y - from.y) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            Some(Point::distance(at, Point::new(from.x + dx * along, from.y + dy * along)))
        };
        // The diagonals take clicks only near their middle.
        let near = EDGES[..6].iter().filter_map(|edge| Some((*edge, distance(edge)?)));
        near.filter(|(_, distance)| *distance <= ROOM).min_by(|one, other| one.1.total_cmp(&other.1)).map(|(edge, _)| edge)
    }

    /// Whether the selection has several columns and several rows.
    pub(crate) fn set_inner(&self, across: bool, down: bool) {
        self.inner.set((across, down));
        self.invalidate_visual();
    }

    /// The color on the screen for each line.
    pub(crate) fn set_colors(&self, colors: impl Fn(Border) -> u32 + 'static) {
        *self.colors.borrow_mut() = Rc::new(colors);
    }

    pub(crate) fn lines(&self) -> [Option<Border>; 8] {
        *self.lines.borrow()
    }

    pub(crate) fn set_lines(&self, lines: [Option<Border>; 8]) {
        *self.lines.borrow_mut() = lines;
        self.raise();
    }

    /// The line that a click draws.
    pub(crate) fn set_line(&self, line: Border) {
        self.line.set(line);
    }

    pub(crate) fn set_edge(&self, edge: Edge, line: Border) {
        self.lines.borrow_mut()[edge as usize] = Some(line);
        self.raise();
    }

    /// Draws the current line on an edge, or takes it away when it is there.
    pub(crate) fn toggle(&self, edge: Edge) {
        let line = self.line.get();
        let is_there = self.lines.borrow()[edge as usize] == Some(line);
        self.set_edge(edge, if is_there { Border::default() } else { line });
    }

    fn raise(&self) {
        self.invalidate_visual();
        for (_, handler) in self.changed.snapshot().iter() {
            handler();
        }
    }

    /// The borders that are not as they were.
    pub(crate) fn change_from(&self, before: [Option<Border>; 8]) -> StyleChange {
        let lines = self.lines();
        let new = |edge: Edge| lines[edge as usize].filter(|line| before[edge as usize] != Some(*line));
        let diagonals = (lines[Edge::DiagonalUp as usize], lines[Edge::DiagonalDown as usize]);
        let has_diagonal = new(Edge::DiagonalUp).is_some() || new(Edge::DiagonalDown).is_some();
        let (up, down) = (diagonals.0.unwrap_or_default(), diagonals.1.unwrap_or_default());
        StyleChange {
            left: new(Edge::Left),
            right: new(Edge::Right),
            top: new(Edge::Top),
            bottom: new(Edge::Bottom),
            inner_vertical: new(Edge::InnerVertical),
            inner_horizontal: new(Edge::InnerHorizontal),
            // Both diagonals have the same line in a file.
            diagonal: has_diagonal.then(|| (if up.is_none() { down } else { up }, !up.is_none(), !down.is_none())),
            ..StyleChange::default()
        }
    }
}
