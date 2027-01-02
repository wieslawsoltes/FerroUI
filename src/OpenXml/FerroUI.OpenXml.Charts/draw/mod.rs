//! Draws a chart into a scene.

mod axis;
mod cartesian;
mod data;
mod fields;
mod format;
mod hierarchy;
mod labels;
mod legend;
mod paths;
mod pie;
mod radar;
mod scale;
mod solid;
mod space;
mod statistics;
mod surface;
mod table;
#[cfg(test)]
mod tests;
mod text;
mod title;
mod trend;

pub use cartesian::AxisNumbers;

use crate::model::{Axis, ChartSpace, GroupKind, Series};
use ferroui_document_text::TextContext;
use ferroui_drawingml::drawing::{fill_brush, stroke_path, PaintArea, Painter, Scene, ShapeInput};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::{ShapeGeometry, ShapePath};
use ferroui_drawingml::properties::{Appearance, ThemeContext};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_spreadsheet_core::{CellValue, DateSystem, NumberFormat};
use format::{Formats, Object, Variation};
use std::rc::Rc;
use text::TextLook;

impl GroupKind {
    /// Which points of a series have a color, and which one of how many it is: the columns of a
    /// waterfall, and the first rows of the branches of a treemap or a sunburst.
    pub(crate) fn color_classes(&self, series: &Series) -> (Vec<(usize, usize)>, usize) {
        match self {
            Self::Waterfall => {
                let points = 0..series.values.values.len();
                (points.map(|point| (point, data::waterfall_class(series, point))).collect(), 3)
            }
            Self::Treemap | Self::Sunburst => {
                let rows = hierarchy::branch_rows(series);
                let count = rows.len();
                (rows.into_iter().enumerate().map(|(class, row)| (row, class)).collect(), count)
            }
            _ => (Vec::new(), 1),
        }
    }
}

/// Something in a chart that can be selected and that has a format of its own. Series are named by
/// the places of their group and of the series in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    ChartArea,
    PlotArea,
    Title,
    Legend,
    /// An entry of the legend, by its index.
    LegendEntry(u32),
    Axis(u32),
    AxisTitle(u32),
    AxisUnit(u32),
    MajorGrid(u32),
    MinorGrid(u32),
    Series {
        group: usize,
        series: usize,
    },
    Point {
        group: usize,
        series: usize,
        point: usize,
    },
    Label {
        group: usize,
        series: usize,
        point: usize,
    },
    Trendline {
        group: usize,
        series: usize,
        index: usize,
    },
    TrendlineLabel {
        group: usize,
        series: usize,
        index: usize,
    },
    ErrorBars {
        group: usize,
        series: usize,
        index: usize,
    },
    SeriesLines(usize),
    DropLines(usize),
    HighLowLines(usize),
    UpBars(usize),
    DownBars(usize),
    DataTable,
    Floor,
    SideWall,
    BackWall,
}

/// Where a part is, to find it under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub enum Region {
    /// The part cannot be hit.
    None,
    Rectangle(Rect),
    /// The corners of a filled form.
    Polygon(Vec<Point>),
    Line(Vec<Point>),
}

/// How near a point has to be to hit a line.
const LINE_REACH: f64 = 4.0;

impl Region {
    pub fn contains(&self, point: Point) -> bool {
        match self {
            Region::None => false,
            Region::Rectangle(area) => area.inflate(1.0).contains(point),
            Region::Polygon(corners) => {
                let mut is_inside = false;
                for (index, a) in corners.iter().enumerate() {
                    let b = corners[(index + 1) % corners.len()];
                    if (a.y > point.y) != (b.y > point.y) && point.x < (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x {
                        is_inside = !is_inside;
                    }
                }
                is_inside
            }
            Region::Line(points) => points.windows(2).any(|pair| distance(pair[0], pair[1], point) <= LINE_REACH),
        }
    }

    pub fn bounds(&self) -> Option<Rect> {
        match self {
            Region::None => None,
            Region::Rectangle(area) => Some(*area),
            Region::Polygon(points) | Region::Line(points) => bounds_of(points),
        }
    }
}

fn bounds_of(points: &[Point]) -> Option<Rect> {
    points.iter().map(|point| Rect::new(point.x, point.y, 0.0, 0.0)).reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
    })
}

/// The distance of a point from a line between two others.
fn distance(a: Point, b: Point, point: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let along = if length > 0.0 { (((point.x - a.x) * dx + (point.y - a.y) * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
    f64::hypot(point.x - a.x - along * dx, point.y - a.y - along * dy)
}

/// A part with what it draws.
#[derive(Clone)]
pub struct DrawnPart {
    pub part: Part,
    pub scene: Scene,
    pub region: Region,
}

/// A chart that was drawn: its parts from the back to the front.
#[derive(Clone, Default)]
pub struct ChartDrawing {
    pub size: Size,
    pub parts: Vec<DrawnPart>,
    /// The rectangle between the axes, without their labels.
    pub plot: Rect,
    /// The rectangle with the labels.
    pub outer_plot: Rect,
    /// The buttons that are shown: the place in [`ChartSpace::field_buttons`], and the rectangle.
    pub field_buttons: Vec<(usize, Rect)>,
    /// What is in front of the parts.
    overlay: Scene,
}

impl ChartDrawing {
    /// Everything in one scene.
    pub fn scene(&self) -> Scene {
        self.scene_of(|_| true)
    }

    /// The parts that `is_shown` names, for a chart that builds up in an animation.
    pub fn scene_of(&self, mut is_shown: impl FnMut(Part) -> bool) -> Scene {
        let mut scene = Scene::new();
        for part in &self.parts {
            if is_shown(part.part) {
                scene.append(&part.scene);
            }
        }
        scene.append(&self.overlay);
        scene
    }

    /// The button at a point, as its place in [`ChartSpace::field_buttons`].
    pub fn button_at(&self, point: Point) -> Option<(usize, Rect)> {
        self.field_buttons.iter().find(|(_, area)| area.contains(point)).copied()
    }

    /// The part at a point, the one in front first.
    pub fn hit(&self, point: Point) -> Option<Part> {
        self.parts.iter().rev().find(|part| part.region.contains(point)).map(|part| part.part)
    }

    /// Where a part is. A series is where its points are.
    pub fn regions(&self, part: Part) -> impl Iterator<Item = &Region> {
        self.parts.iter().filter(move |drawn| drawn.part == part).map(|drawn| &drawn.region)
    }
}

/// Draws a chart at a size in device-independent pixels.
pub fn draw(space: &ChartSpace, size: Size, painter: &Painter<'_>, text: &TextContext) -> ChartDrawing {
    let size = Size::new(size.width.clamp(1.0, 100_000.0), size.height.clamp(1.0, 100_000.0));
    let map = space.color_map.as_ref().unwrap_or(painter.context.map);
    let painter = Painter { context: ThemeContext { map, ..painter.context }, ..*painter };
    let formats = Formats::new(space, painter.context);
    let base = text::base_look(formats.text_color()).with(space.text.as_deref());
    let derived = statistics::derive(space);
    let (shown, boxes, has_sums) = match &derived {
        Some(derived) => (&derived.space, derived.boxes.as_slice(), derived.has_sums),
        None => (space, [].as_slice(), false),
    };
    let is_extended = space.chart.plot.groups.first().is_some_and(|group| group.kind.is_extended());
    let drawing = ChartDrawing { size, ..Default::default() };
    let mut drawing = Canvas { space: shown, boxes, has_sums, is_extended, size, painter, text, formats, base, drawing }.draw();
    if has_sums {
        // The line is a group only here.
        for drawn in &mut drawing.parts {
            if let Part::Series { group: 1, .. } | Part::Point { group: 1, .. } = drawn.part {
                drawn.part = Part::SeriesLines(0);
            }
        }
    }
    drawing
}

/// A chart while it is drawn.
struct Canvas<'a> {
    space: &'a ChartSpace,
    /// The boxes of a box plot by series and category.
    boxes: &'a [Vec<Option<statistics::Spread>>],
    /// The second group is the line of a Pareto chart.
    has_sums: bool,
    /// The chart is one of the kinds of Office 2016, which have other distances.
    is_extended: bool,
    size: Size,
    painter: Painter<'a>,
    text: &'a TextContext,
    formats: Formats<'a>,
    /// What all texts inherit.
    base: TextLook,
    drawing: ChartDrawing,
}

impl<'a> Canvas<'a> {
    fn draw(mut self) -> ChartDrawing {
        let bounds = Rect::from_size(self.size);
        let look = self.formats.object(&self.space.properties, Object::ChartArea);
        let frame = if self.space.has_rounded_corners {
            paths::rounded(bounds.deflate(0.5), (bounds.width.min(bounds.height) * 0.05).min(16.0))
        } else {
            paths::rectangle(bounds)
        };
        let mut scene = Scene::new();
        self.paint(&mut scene, &frame, bounds, &look);
        self.add(Part::ChartArea, scene, Region::Rectangle(bounds));

        let margin = self.margin();
        let mut room = bounds.deflate(margin);
        if self.is_extended {
            room = Rect::new(8.0, 5.0, (bounds.width - 17.0).max(1.0), (bounds.height - 14.0).max(1.0));
        }
        room = self.filter_buttons(room);
        let top = room.y;
        room = self.title(room);
        let title = self.drawing.parts.iter().find(|part| part.part == Part::Title).and_then(|title| title.region.bounds());
        room = self.buttons_above(room, title, top);
        room = self.buttons_under(room);
        let (beside, buttons) = (room, self.legend_buttons_width());
        let legend = self.legend(&mut room);
        if buttons > 0.0 {
            room.width = room.width.min((beside.width - buttons - margin).max(1.0));
        }
        let groups = &self.space.chart.plot.groups;
        match groups.first().map(|group| (&group.kind, group.has_depth)) {
            None => {}
            Some((GroupKind::Pie { .. } | GroupKind::Doughnut { .. } | GroupKind::PieOfPie { .. }, _)) => self.pies(room),
            Some((GroupKind::Radar { .. }, _)) => self.radar(room),
            Some((GroupKind::Surface { .. }, false)) => self.contour(room),
            Some((GroupKind::Treemap | GroupKind::Sunburst, _)) => self.hierarchy(room),
            Some((GroupKind::Map, _)) => {}
            Some((_, true)) => self.space(room),
            _ => self.cartesian(room),
        }
        let area = legend.as_ref().map(legend::LaidLegend::area);
        if let Some(legend) = legend {
            self.draw_legend(legend);
        }
        self.buttons_over_legend(area, beside);
        self.drawing
    }

    /// The room around the parts of the chart.
    fn margin(&self) -> f64 {
        if self.is_extended {
            return 9.0;
        }
        (self.size.width.min(self.size.height) * 0.022).clamp(3.0, 24.0)
    }

    fn add(&mut self, part: Part, scene: Scene, region: Region) {
        if !scene.is_empty() || region != Region::None {
            self.drawing.parts.push(DrawnPart { part, scene, region });
        }
    }

    fn dates(&self) -> DateSystem {
        if self.space.date_1904 {
            DateSystem::Date1904
        } else {
            DateSystem::Date1900
        }
    }

    /// Draws a form. Its fill is spread over `bounds`.
    fn paint(&self, scene: &mut Scene, path: &ShapePath, bounds: Rect, look: &Appearance) {
        let has_depth = look.shape.as_deref().is_some_and(|shape| !shape.is_flat()) || look.scene.is_some();
        if look.effects.is_some() || has_depth {
            // Effects are those of a shape, whose coordinates start at its corner.
            let geometry = ShapeGeometry {
                paths: vec![path.transformed(Matrix::create_translation(-bounds.x, -bounds.y))],
                ..ShapeGeometry::default()
            };
            let input = ShapeInput {
                size: bounds.size(),
                geometry: &geometry,
                appearance: look,
                content: None,
                transform: Matrix::IDENTITY,
            };
            scene.transformed(&Rc::new(self.painter.shape(&input)), Matrix::create_translation(bounds.x, bounds.y));
            return;
        }
        let fill = look.fill.as_ref().filter(|fill| fill.value != Fill::None);
        let brush = fill.and_then(|fill| {
            let colors = self.painter.context.colors(fill.placeholder);
            fill_brush(&self.painter, &fill.value, &colors, &self.area(path, bounds))
        });
        if let Some(brush) = brush {
            scene.geometry(&path.to_geometry(self.painter.render), Some(brush), None);
        }
        self.stroke(scene, path, bounds, look);
    }

    fn area(&self, path: &ShapePath, bounds: Rect) -> PaintArea<'static> {
        PaintArea { target: path.bounds().unwrap_or(bounds), ..PaintArea::new(bounds) }
    }

    /// Draws the line of a form, or a line alone.
    fn stroke(&self, scene: &mut Scene, path: &ShapePath, bounds: Rect, look: &Appearance) {
        let Some(line) = look.line.as_ref().filter(|line| line.value.is_visible()) else { return };
        let colors = self.painter.context.colors(line.placeholder);
        let fill = line.value.fill.as_ref();
        if let Some(brush) = fill.and_then(|fill| fill_brush(&self.painter, fill, &colors, &self.area(path, bounds))) {
            stroke_path(scene, self.painter.render, path, &line.value, &brush);
        }
    }

    /// Draws a line through points, with its effects.
    fn line(&self, scene: &mut Scene, path: &ShapePath, look: &Appearance) {
        let bounds = path.bounds().unwrap_or_default();
        if look.effects.is_some() {
            let look = Appearance { fill: None, ..look.clone() };
            self.paint(scene, path, bounds, &look);
        } else {
            self.stroke(scene, path, bounds, look);
        }
    }

    /// How a series or one of its points looks as a filled form.
    fn filled_look(&self, series: &Series, point: Option<usize>, variation: Variation) -> Appearance {
        let own = point.and_then(|point| series.point(point)).map(|point| &point.properties);
        let filled = |properties: &_| match series.style.as_deref() {
            Some(style) => self.formats.styled(properties, style, variation),
            None => self.formats.filled(properties, variation),
        };
        match own {
            Some(own) => filled(&inherited(own, &series.properties)),
            None => filled(&series.properties),
        }
    }

    fn line_look(&self, series: &Series, point: Option<usize>, variation: Variation) -> Appearance {
        let own = point.and_then(|point| series.point(point)).map(|point| &point.properties);
        match own {
            Some(own) => self.formats.line(&inherited(own, &series.properties), variation),
            None => self.formats.line(&series.properties, variation),
        }
    }

    /// Which series of all a series is, for its automatic color.
    fn variation(&self, series: &Series) -> Variation {
        let count = self.space.series().map(|(_, series)| series.index as usize + 1).max().unwrap_or(1);
        Variation { index: series.index as usize, count: count.min(1 << 16) }
    }

    /// A number in a format, as the labels show it.
    fn number_text(&self, number: f64, format: &NumberFormat) -> String {
        format.format(&CellValue::Number(number), self.dates()).text.trim().to_owned()
    }

    fn axis(&self, id: u32) -> Option<&'a Axis> {
        self.space.axis(id)
    }
}

/// The properties of a point with those of its series for what it does not say.
fn inherited(
    own: &ferroui_drawingml::properties::ShapeProperties,
    base: &ferroui_drawingml::properties::ShapeProperties,
) -> ferroui_drawingml::properties::ShapeProperties {
    let mut properties = own.clone();
    properties.fill = properties.fill.or_else(|| base.fill.clone());
    properties.line = match (properties.line, &base.line) {
        (Some(mut line), Some(base)) => {
            std::sync::Arc::make_mut(&mut line).inherit(base);
            Some(line)
        }
        (own, base) => own.or_else(|| base.clone()),
    };
    properties.effects = properties.effects.or_else(|| base.effects.clone());
    properties.scene = properties.scene.or_else(|| base.scene.clone());
    properties.shape = properties.shape.or_else(|| base.shape.clone());
    properties
}
