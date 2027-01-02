//! The numbers that macros know kinds of charts and their options by.

use ferroui_openxml_charts::model::{
    BarShape, BlankCells, LabelPosition, LegendPosition, MarkerSymbol, TickLabels, TickMark, TimeUnit, TrendlineKind,
};
use ferroui_openxml_charts::{ChartKind, ScatterLines, Stacking};
use ferroui_visualbasic_runtime::{Fault, Outcome, Value};

/// What a number of `XlChartType` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumberedKind {
    pub kind: ChartKind,
    /// The form of columns with depth.
    pub shape: Option<BarShape>,
    /// The parts of a pie are apart.
    pub is_exploded: bool,
}

const fn line(stacking: Stacking, has_markers: bool) -> ChartKind {
    ChartKind::Line { stacking, has_markers }
}

const fn scatter(lines: ScatterLines, has_markers: bool) -> ChartKind {
    ChartKind::Scatter { lines, has_markers }
}

const KINDS: &[(i32, ChartKind)] = &[
    (51, ChartKind::Column(Stacking::None)),
    (52, ChartKind::Column(Stacking::Stacked)),
    (53, ChartKind::Column(Stacking::Percent)),
    (54, ChartKind::Column3D(Stacking::None)),
    (55, ChartKind::Column3D(Stacking::Stacked)),
    (56, ChartKind::Column3D(Stacking::Percent)),
    (-4100, ChartKind::ColumnRows3D),
    (57, ChartKind::Bar(Stacking::None)),
    (58, ChartKind::Bar(Stacking::Stacked)),
    (59, ChartKind::Bar(Stacking::Percent)),
    (60, ChartKind::Bar3D(Stacking::None)),
    (61, ChartKind::Bar3D(Stacking::Stacked)),
    (62, ChartKind::Bar3D(Stacking::Percent)),
    (4, line(Stacking::None, false)),
    (63, line(Stacking::Stacked, false)),
    (64, line(Stacking::Percent, false)),
    (65, line(Stacking::None, true)),
    (66, line(Stacking::Stacked, true)),
    (67, line(Stacking::Percent, true)),
    (-4101, ChartKind::Line3D),
    (1, ChartKind::Area(Stacking::None)),
    (76, ChartKind::Area(Stacking::Stacked)),
    (77, ChartKind::Area(Stacking::Percent)),
    (-4098, ChartKind::Area3D(Stacking::None)),
    (78, ChartKind::Area3D(Stacking::Stacked)),
    (79, ChartKind::Area3D(Stacking::Percent)),
    (5, ChartKind::Pie),
    (-4102, ChartKind::Pie3D),
    (68, ChartKind::PieOfPie),
    (71, ChartKind::BarOfPie),
    (-4120, ChartKind::Doughnut),
    (-4169, scatter(ScatterLines::None, true)),
    (72, scatter(ScatterLines::Smooth, true)),
    (73, scatter(ScatterLines::Smooth, false)),
    (74, scatter(ScatterLines::Straight, true)),
    (75, scatter(ScatterLines::Straight, false)),
    (15, ChartKind::Bubble),
    (87, ChartKind::Bubble3D),
    (-4151, ChartKind::Radar { has_markers: false }),
    (81, ChartKind::Radar { has_markers: true }),
    (82, ChartKind::FilledRadar),
    (88, ChartKind::Stock { has_open: false, has_volume: false }),
    (89, ChartKind::Stock { has_open: true, has_volume: false }),
    (90, ChartKind::Stock { has_open: false, has_volume: true }),
    (91, ChartKind::Stock { has_open: true, has_volume: true }),
    (83, ChartKind::Surface { is_wireframe: false }),
    (84, ChartKind::Surface { is_wireframe: true }),
    (85, ChartKind::Contour { is_wireframe: false }),
    (86, ChartKind::Contour { is_wireframe: true }),
    (117, ChartKind::Treemap),
    (118, ChartKind::Histogram),
    (119, ChartKind::Waterfall),
    (120, ChartKind::Sunburst),
    (121, ChartKind::BoxWhisker),
    (122, ChartKind::Pareto),
    (123, ChartKind::Funnel),
];

/// The first numbers of the cylinders, the cones and the pyramids, which follow each other in the
/// same way.
const SHAPES: [(i32, BarShape); 3] = [(92, BarShape::Cylinder), (99, BarShape::Cone), (106, BarShape::Pyramid)];
const SHAPED: [ChartKind; 7] = [
    ChartKind::Column3D(Stacking::None),
    ChartKind::Column3D(Stacking::Stacked),
    ChartKind::Column3D(Stacking::Percent),
    ChartKind::Bar3D(Stacking::None),
    ChartKind::Bar3D(Stacking::Stacked),
    ChartKind::Bar3D(Stacking::Percent),
    ChartKind::ColumnRows3D,
];

/// Pies with their parts apart.
const EXPLODED: [(i32, ChartKind); 3] = [(69, ChartKind::Pie), (70, ChartKind::Pie3D), (80, ChartKind::Doughnut)];

/// The kind for a number of `XlChartType`.
pub fn kind_of_number(number: i32) -> Option<NumberedKind> {
    let plain = |kind| NumberedKind { kind, shape: None, is_exploded: false };
    let known = KINDS.iter().find(|known| known.0 == number).map(|known| plain(known.1));
    let exploded = || {
        let known = EXPLODED.iter().find(|known| known.0 == number)?;
        Some(NumberedKind { is_exploded: true, ..plain(known.1) })
    };
    let shaped = || {
        SHAPES.iter().find_map(|(first, shape)| {
            let kind = SHAPED.get(usize::try_from(number - first).ok()?)?;
            Some(NumberedKind { shape: Some(*shape), ..plain(*kind) })
        })
    };
    known.or_else(exploded).or_else(shaped)
}

/// The number of a kind.
pub fn kind_number(of: NumberedKind) -> i32 {
    if let Some(known) = EXPLODED.iter().find(|known| of.is_exploded && known.1 == of.kind) {
        return known.0;
    }
    if let Some((first, _)) = of.shape.and_then(|shape| SHAPES.iter().find(|known| known.1 == shape)) {
        if let Some(at) = SHAPED.iter().position(|kind| *kind == of.kind) {
            return first + at as i32;
        }
    }
    KINDS.iter().find(|known| known.1 == of.kind).map_or(51, |known| known.0)
}

pub(crate) fn number<T: PartialEq>(table: &[(T, i32)], value: &T) -> Value {
    Value::Long(table.iter().find(|known| known.0 == *value).map_or(-4105, |known| known.1))
}

pub(crate) fn of_number<T: Copy>(table: &[(T, i32)], number: i32) -> Outcome<T> {
    table.iter().find(|known| known.1 == number).map(|known| known.0).ok_or_else(Fault::argument)
}

pub(crate) const LEGEND_PLACES: [(LegendPosition, i32); 5] = [
    (LegendPosition::Bottom, -4107),
    (LegendPosition::TopRight, 2),
    (LegendPosition::Left, -4131),
    (LegendPosition::Right, -4152),
    (LegendPosition::Top, -4160),
];

pub(crate) const MARKERS: [(MarkerSymbol, i32); 12] = [
    (MarkerSymbol::Automatic, -4105),
    (MarkerSymbol::Circle, 8),
    (MarkerSymbol::Dash, -4115),
    (MarkerSymbol::Diamond, 2),
    (MarkerSymbol::Dot, -4118),
    (MarkerSymbol::None, -4142),
    (MarkerSymbol::Picture, -4147),
    (MarkerSymbol::Plus, 9),
    (MarkerSymbol::Square, 1),
    (MarkerSymbol::Star, 5),
    (MarkerSymbol::Triangle, 3),
    (MarkerSymbol::Cross, -4168),
];

pub(crate) const LABEL_PLACES: [(LabelPosition, i32); 9] = [
    (LabelPosition::Top, 0),
    (LabelPosition::Bottom, 1),
    (LabelPosition::BestFit, 5),
    (LabelPosition::Center, -4108),
    (LabelPosition::InsideBase, 4),
    (LabelPosition::InsideEnd, 3),
    (LabelPosition::Left, -4131),
    (LabelPosition::OutsideEnd, 2),
    (LabelPosition::Right, -4152),
];

pub(crate) const TICKS: [(TickMark, i32); 4] =
    [(TickMark::Cross, 4), (TickMark::Inside, 2), (TickMark::None, -4142), (TickMark::Outside, 3)];

pub(crate) const TICK_LABELS: [(TickLabels, i32); 4] =
    [(TickLabels::High, -4127), (TickLabels::Low, -4134), (TickLabels::NextTo, 4), (TickLabels::None, -4142)];

pub(crate) const TIMES: [(TimeUnit, i32); 3] = [(TimeUnit::Days, 0), (TimeUnit::Months, 1), (TimeUnit::Years, 2)];

pub(crate) const TRENDS: [(TrendlineKind, i32); 6] = [
    (TrendlineKind::Exponential, 5),
    (TrendlineKind::Linear, -4132),
    (TrendlineKind::Logarithmic, -4133),
    (TrendlineKind::MovingAverage, 6),
    (TrendlineKind::Polynomial, 3),
    (TrendlineKind::Power, 4),
];

pub(crate) const BLANKS: [(BlankCells, i32); 3] = [(BlankCells::Gap, 1), (BlankCells::Zero, 2), (BlankCells::Span, 3)];

pub(crate) const BARS: [(BarShape, i32); 6] = [
    (BarShape::Box, 0),
    (BarShape::Pyramid, 1),
    (BarShape::PyramidToMax, 2),
    (BarShape::Cylinder, 3),
    (BarShape::Cone, 4),
    (BarShape::ConeToMax, 5),
];

/// The names of the file for `XlDisplayUnit`. `xlMillionMillions` is the last one.
pub(crate) const UNITS: [(&str, i32); 9] = [
    ("hundreds", -2),
    ("thousands", -3),
    ("tenThousands", -4),
    ("hundredThousands", -5),
    ("millions", -6),
    ("tenMillions", -7),
    ("hundredMillions", -8),
    ("billions", -9),
    ("trillions", -10),
];
