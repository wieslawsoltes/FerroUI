//! The forms of the shapes of old files as the ones of DrawingML. Their adjust values are on a grid
//! of 21,600 units over the width and the height; those of DrawingML are mostly parts of the
//! shorter side.

use super::art::{property, ArtArray, Chain};
use super::record::{i16_at, i32_at, u16_at};
use ferroui_drawingml::geometry::{
    CommandDefinition, GeometryDefinition, Operand, PathDefinition, PathFill, PointDefinition, PresetShape, TextWarp,
};
use ferroui_drawingml::properties::{Geometry, PresetGeometry};
use ferroui_drawingml::text::WarpReference;
use ferroui_openxml::SmallStr;
use std::sync::Arc;

/// The units over the width and the height of a shape.
const GRID: f64 = 21_600.0;
/// Adjust values are thousandths of a percent.
const FULL: f64 = 100_000.0;
/// As much as a path may have.
const MOST_POINTS: usize = 100_000;

/// The names of the forms from 1 to 135, and of those from 176 on.
const NAMES: [&str; 135] = [
    "rect",
    "roundRect",
    "ellipse",
    "diamond",
    "triangle",
    "rtTriangle",
    "parallelogram",
    "trapezoid",
    "hexagon",
    "octagon",
    "plus",
    "star5",
    "rightArrow",
    "rightArrow",
    "homePlate",
    "cube",
    "wedgeRoundRectCallout",
    "star16",
    "arc",
    "line",
    "plaque",
    "can",
    "donut",
    "rect",
    "octagon",
    "hexagon",
    "rect",
    "rect",
    "rect",
    "rect",
    "rect",
    "straightConnector1",
    "bentConnector2",
    "bentConnector3",
    "bentConnector4",
    "bentConnector5",
    "curvedConnector2",
    "curvedConnector3",
    "curvedConnector4",
    "curvedConnector5",
    "callout1",
    "callout2",
    "callout3",
    "accentCallout1",
    "accentCallout2",
    "accentCallout3",
    "borderCallout1",
    "borderCallout2",
    "borderCallout3",
    "accentBorderCallout1",
    "accentBorderCallout2",
    "accentBorderCallout3",
    "ribbon",
    "ribbon2",
    "chevron",
    "pentagon",
    "noSmoking",
    "star8",
    "star16",
    "star32",
    "wedgeRectCallout",
    "wedgeRoundRectCallout",
    "wedgeEllipseCallout",
    "wave",
    "foldedCorner",
    "leftArrow",
    "downArrow",
    "upArrow",
    "leftRightArrow",
    "upDownArrow",
    "irregularSeal1",
    "irregularSeal2",
    "lightningBolt",
    "heart",
    "rect",
    "quadArrow",
    "leftArrowCallout",
    "rightArrowCallout",
    "upArrowCallout",
    "downArrowCallout",
    "leftRightArrowCallout",
    "upDownArrowCallout",
    "quadArrowCallout",
    "bevel",
    "leftBracket",
    "rightBracket",
    "leftBrace",
    "rightBrace",
    "leftUpArrow",
    "bentUpArrow",
    "bentArrow",
    "star24",
    "stripedRightArrow",
    "notchedRightArrow",
    "blockArc",
    "smileyFace",
    "verticalScroll",
    "horizontalScroll",
    "circularArrow",
    "circularArrow",
    "uturnArrow",
    "curvedRightArrow",
    "curvedLeftArrow",
    "curvedUpArrow",
    "curvedDownArrow",
    "cloudCallout",
    "ellipseRibbon",
    "ellipseRibbon2",
    "flowChartProcess",
    "flowChartDecision",
    "flowChartInputOutput",
    "flowChartPredefinedProcess",
    "flowChartInternalStorage",
    "flowChartDocument",
    "flowChartMultidocument",
    "flowChartTerminator",
    "flowChartPreparation",
    "flowChartManualInput",
    "flowChartManualOperation",
    "flowChartConnector",
    "flowChartPunchedCard",
    "flowChartPunchedTape",
    "flowChartSummingJunction",
    "flowChartOr",
    "flowChartCollate",
    "flowChartSort",
    "flowChartExtract",
    "flowChartMerge",
    "flowChartOfflineStorage",
    "flowChartOnlineStorage",
    "flowChartMagneticTape",
    "flowChartMagneticDisk",
    "flowChartMagneticDrum",
    "flowChartDisplay",
    "flowChartDelay",
];
const LATER_NAMES: [&str; 27] = [
    "flowChartAlternateProcess",
    "flowChartOffpageConnector",
    "callout1",
    "accentCallout1",
    "borderCallout1",
    "accentBorderCallout1",
    "leftRightUpArrow",
    "sun",
    "moon",
    "bracketPair",
    "bracePair",
    "star4",
    "doubleWave",
    "actionButtonBlank",
    "actionButtonHome",
    "actionButtonHelp",
    "actionButtonInformation",
    "actionButtonForwardNext",
    "actionButtonBackPrevious",
    "actionButtonEnd",
    "actionButtonBeginning",
    "actionButtonReturn",
    "actionButtonDocument",
    "actionButtonSound",
    "actionButtonMovie",
    "rect",
    "rect",
];
/// The names of the forms of bent text, from 136 to 175.
const WARPS: [&str; 40] = [
    "textPlain",
    "textStop",
    "textTriangle",
    "textTriangleInverted",
    "textChevron",
    "textChevronInverted",
    "textRingInside",
    "textRingOutside",
    "textArchUp",
    "textArchDown",
    "textCircle",
    "textButton",
    "textArchUpPour",
    "textArchDownPour",
    "textCirclePour",
    "textButtonPour",
    "textCurveUp",
    "textCurveDown",
    "textCascadeUp",
    "textCascadeDown",
    "textWave1",
    "textWave2",
    "textDoubleWave1",
    "textWave4",
    "textInflate",
    "textDeflate",
    "textInflateBottom",
    "textDeflateBottom",
    "textInflateTop",
    "textDeflateTop",
    "textDeflateInflate",
    "textDeflateInflateDeflate",
    "textFadeRight",
    "textFadeLeft",
    "textFadeUp",
    "textFadeDown",
    "textSlantUp",
    "textSlantDown",
    "textCanUp",
    "textCanDown",
];

pub(super) mod form {
    pub const NOT_PRIMITIVE: u16 = 0;
    pub const TRAPEZOID: u16 = 8;
    pub const ARC: u16 = 19;
    pub const LINE: u16 = 20;
    pub const PICTURE: u16 = 75;
    pub const TEXT_BOX: u16 = 202;
    /// The connectors.
    pub const CONNECTORS: std::ops::RangeInclusive<u16> = 32..=40;
    /// Text that is bent.
    pub const WORD_ART: std::ops::RangeInclusive<u16> = 136..=175;
}

fn preset(form: u16) -> PresetShape {
    let name = match form {
        1..=135 => NAMES[usize::from(form) - 1],
        176..=202 => LATER_NAMES[usize::from(form) - 176],
        _ => "rect",
    };
    PresetShape::from_name(name).or_else(|| PresetShape::from_name("rect")).expect("every preset table has rect")
}

/// The form of a shape. `width` and `height` are the size of it, in any unit.
pub(super) fn geometry(form: u16, properties: Chain<'_, '_>, width: f64, height: f64) -> Geometry {
    if form == form::ARC {
        return Geometry::Custom(Arc::new(arc(properties)));
    }
    if let Some(paths) = own_path(properties) {
        return Geometry::Custom(Arc::new(paths));
    }
    let shape = preset(form);
    let values = adjusts(form, properties, width.max(1.0), height.max(1.0));
    Geometry::Preset(PresetGeometry { shape, adjusts: named(shape.definition(), &values) })
}

fn named(definition: &GeometryDefinition, values: &[f64]) -> Vec<(SmallStr, f64)> {
    let guides = definition.guides.iter().take(definition.adjust_count);
    guides.zip(values).map(|(guide, value)| (SmallStr::new(&guide.name), value.round())).collect()
}

/// An adjust value as it is stored.
fn stored(properties: Chain<'_, '_>, index: usize, default: i32) -> f64 {
    f64::from(properties.get(property::ADJUST + index as u16).map_or(default, |value| value as i32))
}

/// An angle with 16 bits after the point, in 60,000ths of a degree.
fn angle(value: f64) -> f64 {
    (value / 65_536.0 * 60_000.0).rem_euclid(21_600_000.0)
}

/// The values of the preset for the ones of an old form, which has other usual values.
fn adjusts(form: u16, properties: Chain<'_, '_>, width: f64, height: f64) -> Vec<f64> {
    let side = width.min(height);
    let value = |index, default| stored(properties, index, default);
    // Parts of the grid; parts of the width or the height as parts of the shorter side.
    let part = |units: f64| units / GRID * FULL;
    let (across, down) = (|units: f64| part(units) * width / side, |units: f64| part(units) * height / side);
    match form {
        2 => vec![part(value(0, 5_400))],
        5 | 34..=36 | 38..=40 => (0..3).map(|index| part(value(index, 10_800))).collect(),
        7 | 9 => vec![across(value(0, 5_400))],
        8 => vec![across(value(0, 5_400))],
        10 => vec![part(value(0, 6_326))],
        11 | 16 => vec![part(value(0, 5_400))],
        13 | 14 | 93 | 94 => vec![part(2.0 * (10_800.0 - value(1, 5_400))), across(GRID - value(0, 16_200))],
        15 | 55 => vec![across(GRID - value(0, 16_200))],
        21 | 185 => vec![part(value(0, 3_600))],
        22 => vec![down(value(0, 5_400))],
        23 => vec![part(value(0, 5_400))],
        17 | 61 | 62 | 63 | 106 => {
            vec![part(value(0, 1_350) - 10_800.0), part(value(1, 25_920) - 10_800.0), 16_667.0]
        }
        41..=52 | 178..=181 => {
            // The points from the end of the line to its start, each x before y; now the other way.
            let defaults: &[i32] = match form {
                41 | 44 | 47 | 50 => &[-8_280, 24_300, -1_800, 4_050],
                42 | 45 | 48 | 51 => &[-10_080, 24_300, -3_600, 4_050, -1_800, 4_050],
                43 | 46 | 49 | 52 => &[23_400, 24_400, 25_200, 21_600, 25_200, 4_050, 23_400, 4_050],
                _ => &[-1_800, 24_300, -1_800, 4_050],
            };
            (0..defaults.len()).rev().map(|index| part(value(index, defaults[index]))).collect()
        }
        53 => vec![part(value(1, 2_700)), part(GRID - 2.0 * value(0, 5_400))],
        54 => vec![part(GRID - value(1, 18_900)), part(GRID - 2.0 * value(0, 5_400))],
        57 => vec![part(value(0, 2_700))],
        18 | 58 | 59 | 60 | 92 => vec![part(10_800.0 - value(0, if form == 58 { 2_538 } else { 2_700 }))],
        187 => vec![part(10_800.0 - value(0, 8_100))],
        64 | 188 => vec![part(value(0, if form == 64 { 2_809 } else { 1_404 })), part(value(1, 10_800) - 10_800.0)],
        65 => vec![part(GRID - value(0, 18_900))],
        66 => vec![part(2.0 * (10_800.0 - value(1, 5_400))), across(value(0, 5_400))],
        67 => vec![part(2.0 * (10_800.0 - value(1, 5_400))), down(GRID - value(0, 16_200))],
        68 => vec![part(2.0 * (10_800.0 - value(1, 5_400))), down(value(0, 5_400))],
        69 => vec![part(2.0 * (10_800.0 - value(1, 5_400))), across(value(0, 4_320))],
        70 => vec![part(2.0 * (10_800.0 - value(0, 5_400))), down(value(1, 4_320))],
        76 | 182 => {
            let length = value(2, if form == 76 { 4_320 } else { 6_171 });
            vec![part(2.0 * (10_800.0 - value(1, 8_640))), part(10_800.0 - value(0, 6_480)), part(length)]
        }
        77 | 78 => {
            let (body, tip) = if form == 77 { (7_200, 3_600) } else { (14_400, 18_000) };
            let (body, tip) = (value(0, body), value(2, tip));
            let (body, tip) = if form == 77 { (GRID - body, tip) } else { (body, GRID - tip) };
            vec![down(2.0 * (10_800.0 - value(3, 8_100))), down(10_800.0 - value(1, 5_400)), across(tip), part(body)]
        }
        79 | 80 => {
            let (body, tip) = if form == 79 { (7_200, 3_600) } else { (14_400, 18_000) };
            let (body, tip) = (value(0, body), value(2, tip));
            let (body, tip) = if form == 79 { (GRID - body, tip) } else { (body, GRID - tip) };
            vec![across(2.0 * (10_800.0 - value(3, 8_100))), across(10_800.0 - value(1, 5_400)), down(tip), part(body)]
        }
        81 | 82 => {
            let (shaft, head) = (2.0 * (10_800.0 - value(3, 8_100)), 10_800.0 - value(1, 5_400));
            let body = part(GRID - 2.0 * value(0, 5_400));
            match form {
                81 => vec![down(shaft), down(head), across(value(2, 2_700)), body],
                _ => vec![across(shaft), across(head), down(value(2, 2_700)), body],
            }
        }
        83 => vec![
            part(2.0 * (10_800.0 - value(3, 9_450))),
            part(10_800.0 - value(1, 8_100)),
            part(value(2, 2_700)),
            part(GRID - 2.0 * value(0, 5_400)),
        ],
        84 => vec![part(value(0, 2_700))],
        85 | 86 => vec![down(value(0, 1_800))],
        87 | 88 => vec![down(value(0, 1_800)), part(value(1, 10_800))],
        89 | 90 => {
            let (head, shaft) = (value(0, 9_257), value(1, 18_514));
            vec![part(2.0 * shaft - head - GRID), part((GRID - head) / 2.0), part(value(2, 6_171))]
        }
        91 => vec![
            down(2.0 * (6_079.0 - value(1, 2_912))),
            down(6_079.0),
            across(GRID - value(0, 15_126)),
            across(12_427.0).min(FULL),
        ],
        95 => {
            let start = angle(value(0, 11_796_480));
            vec![start, (32_400_000.0 - start).rem_euclid(21_600_000.0), part(10_800.0 - value(1, 5_400))]
        }
        96 => vec![part(value(0, 17_520) - 16_515.0)],
        97 | 98 => vec![part(value(0, 2_700))],
        99 | 100 => {
            let thickness = part(10_800.0 - value(2, 5_400));
            let head = 1_142_319.0;
            let end = (angle(value(1, 0)) - head).rem_euclid(21_600_000.0);
            vec![thickness, head, end, angle(value(0, -11_796_480)), thickness / 2.0]
        }
        101 => vec![across(6_110.0), across(5_970.0), down(5_975.0), part(8_485.0), part(14_285.0)],
        102 | 103 => {
            let (top, edge) = (value(0, 12_960), value(1, 19_440));
            let tip = value(2, if form == 102 { 14_400 } else { 7_200 });
            let tip = if form == 102 { GRID - tip } else { tip };
            vec![down(2.0 * edge - top - GRID), down(GRID - top), across(tip)]
        }
        104 | 105 => {
            let (top, edge) = (value(0, 12_960), value(1, 19_440));
            let tip = value(2, if form == 105 { 14_400 } else { 7_200 });
            let tip = if form == 105 { GRID - tip } else { tip };
            vec![across(2.0 * edge - top - GRID), across(GRID - top), down(tip)]
        }
        107 => {
            let curve = GRID - value(2, 18_900);
            vec![part(value(1, 5_400)), part(GRID - 2.0 * value(0, 5_400)), part(curve)]
        }
        108 => vec![part(GRID - value(1, 16_200)), part(GRID - 2.0 * value(0, 5_400)), part(value(2, 2_700))],
        183 => vec![part(value(0, 5_400))],
        184 => vec![across(value(0, 10_800))],
        186 => vec![part(value(0, 1_800))],
        _ => Vec::new(),
    }
}

/// How the text of a shape of WordArt is bent.
pub(super) fn warp(form: u16, properties: Chain<'_, '_>) -> WarpReference {
    let index = usize::from(form.saturating_sub(*form::WORD_ART.start())).min(WARPS.len() - 1);
    let Some(warp) = TextWarp::from_name(WARPS[index]) else { return WarpReference::new(None) };
    let value = |index, default| stored(properties, index, default);
    let part = |units: f64| units / GRID * FULL;
    let values = match form {
        136 | 138 | 139 => vec![part(value(0, 10_800))],
        137 => vec![part(value(0, 4_800))],
        140 => vec![part(value(0, 5_400))],
        141 => vec![part(value(0, 16_200))],
        142 | 143 => vec![part(value(0, if form == 142 { 13_500 } else { 10_800 }))],
        144..=147 => vec![angle(value(0, if form == 145 || form == 147 { 0 } else { 11_796_480 }))],
        148..=151 => vec![angle(value(0, if form == 149 { 0 } else { 11_796_480 })), 2.0 * part(value(1, 5_400))],
        152 => vec![part(value(0, 9_931))],
        153 => vec![part(GRID - value(0, 11_669))],
        154 | 155 => vec![part(value(0, 9_600))],
        156 | 157 => vec![part(value(0, 2_809)), part(value(1, 10_800) - 10_800.0)],
        158 | 159 => vec![part(value(0, 1_404)), part(value(1, 10_800) - 10_800.0)],
        160 => vec![part(value(0, 2_945))],
        161 => vec![part(value(0, 4_050))],
        162 => vec![part(value(0, 17_550))],
        163 => vec![part(value(0, 11_400))],
        164 => vec![part(value(0, 4_050))],
        165 => vec![part(value(0, 10_200))],
        166 => vec![part(value(0, 6_054))],
        167 => vec![part(value(0, 5_400))],
        168..=171 => vec![part(value(0, 7_200))],
        172 => vec![part(value(0, 12_000))],
        173 => vec![part(value(0, 9_600))],
        174 => vec![part(value(0, 18_514))],
        175 => vec![part(value(0, 3_086))],
        _ => Vec::new(),
    };
    WarpReference { warp: Some(warp), adjusts: named(warp.definition(), &values) }
}

/// The rectangle that the coordinates of a shape are in.
fn space(properties: Chain<'_, '_>) -> [f64; 4] {
    let side = |id, default: i64| properties.signed(id).unwrap_or(default) as f64;
    let (left, top) = (side(property::SPACE_LEFT, 0), side(property::SPACE_TOP, 0));
    let (right, bottom) = (side(property::SPACE_RIGHT, 21_600), side(property::SPACE_BOTTOM, 21_600));
    [left, top, (right - left).max(1.0), (bottom - top).max(1.0)]
}

fn point(x: f64, y: f64) -> PointDefinition {
    (Operand::Number(x.round()), Operand::Number(y.round()))
}

fn path(width: f64, height: f64) -> PathDefinition {
    PathDefinition {
        fill: PathFill::Normal,
        is_stroked: true,
        is_extrusion_allowed: true,
        width,
        height,
        commands: Vec::new(),
    }
}

/// An arc. The size of its shape is the one of the piece that is there, not of the whole ellipse.
fn arc(properties: Chain<'_, '_>) -> GeometryDefinition {
    let [left, top, width, height] = space(properties);
    let center = (stored(properties, 2, 0) - left, stored(properties, 3, 21_600) - top);
    let (start, end) = (angle(stored(properties, 0, -5_898_240)), angle(stored(properties, 1, 0)));
    let sweep = (end - start).rem_euclid(21_600_000.0);
    let (sin, cos) = (start / 60_000.0).to_radians().sin_cos();
    let first = point(center.0 + GRID * cos, center.1 + GRID * sin);
    let radius = Operand::Number(GRID);
    let arc = CommandDefinition::ArcTo {
        width_radius: radius,
        height_radius: radius,
        start: Operand::Number(start.round()),
        sweep: Operand::Number(sweep.round()),
    };
    let center = CommandDefinition::LineTo(point(center.0, center.1));
    let move_to = CommandDefinition::MoveTo(first);
    let filled = PathDefinition {
        is_stroked: false,
        commands: vec![move_to, arc, center, CommandDefinition::Close],
        ..path(width, height)
    };
    let line = PathDefinition { fill: PathFill::None, commands: vec![move_to, arc], ..path(width, height) };
    GeometryDefinition { paths: vec![filled, line], ..GeometryDefinition::default() }
}

/// What the formulas of a shape give.
fn guides(properties: Chain<'_, '_>, [left, top, width, height]: [f64; 4]) -> Vec<f64> {
    let formulas = properties.array(property::GUIDES).filter(|formulas| formulas.size >= 8);
    let mut results: Vec<f64> = Vec::new();
    for formula in formulas.into_iter().flat_map(ArtArray::items).take(128) {
        let head = u16_at(formula, 0);
        let parameter = |index: usize| {
            let stored = u16_at(formula, 2 + 2 * index);
            if head >> (13 + index) & 1 == 0 {
                return f64::from(stored as i16);
            }
            match stored {
                property::SPACE_LEFT => left,
                property::SPACE_TOP => top,
                property::SPACE_RIGHT => left + width,
                property::SPACE_BOTTOM => top + height,
                0x0147..=0x0150 => self::stored(properties, usize::from(stored - property::ADJUST), 0),
                0x0400..=0x047F => results.get(usize::from(stored - 0x0400)).copied().unwrap_or(0.0),
                _ => 0.0,
            }
        };
        let [a, b, c] = [0, 1, 2].map(parameter);
        let radians = (b / 65_536.0).to_radians();
        let result = match head & 0x1FFF {
            0 => a + b - c,
            1 if c != 0.0 => a * b / c,
            2 => (a + b) / 2.0,
            3 => a.abs(),
            4 => a.min(b),
            5 => a.max(b),
            6 if a > 0.0 => b,
            6 => c,
            7 => (a * a + b * b + c * c).sqrt(),
            8 => b.atan2(a).to_degrees() * 65_536.0,
            9 => a * radians.sin(),
            10 => a * radians.cos(),
            11 => a * c.atan2(b).cos(),
            12 => a * c.atan2(b).sin(),
            13 => a.max(0.0).sqrt(),
            14 => a + (b + c) * 65_536.0,
            15 if b != 0.0 => c * (1.0 - (a / b).powi(2)).max(0.0).sqrt(),
            16 => a * radians.tan(),
            _ => 0.0,
        };
        results.push(if result.is_finite() { result } else { 0.0 });
    }
    results
}

/// The path a shape has of its own.
fn own_path(properties: Chain<'_, '_>) -> Option<GeometryDefinition> {
    let vertices = properties.array(property::VERTICES).filter(|vertices| vertices.size >= 4)?;
    let bounds = space(properties);
    let [left, top, width, height] = bounds;
    let guides = guides(properties, bounds);
    let guide = |index: i32| guides.get((index & 0x7F) as usize).copied();
    let vertex = |item: &[u8]| {
        let (x, y) = if item.len() < 8 {
            (f64::from(i16_at(item, 0)), f64::from(i16_at(item, 2)))
        } else {
            let value = |stored: i32| {
                let is_guide = (0x8000_0000..=0x8000_007F).contains(&(stored as u32));
                is_guide.then(|| guide(stored)).flatten().unwrap_or(f64::from(stored))
            };
            (value(i32_at(item, 0)), value(i32_at(item, 4)))
        };
        (x, y)
    };
    let points: Vec<(f64, f64)> = vertices.items().take(MOST_POINTS).map(vertex).collect();
    if points.is_empty() {
        return None;
    }
    let mut pen = Pen { left, top, points, next: 0, at: (0.0, 0.0), path: path(width, height), paths: Vec::new() };
    match properties.array(property::SEGMENTS).filter(|segments| segments.size == 2) {
        Some(segments) => segments.items().take(MOST_POINTS).for_each(|segment| pen.segment(u16_at(segment, 0))),
        None => pen.simple(properties.get(property::PATH_KIND).unwrap_or(1)),
    }
    pen.finish();
    if pen.paths.is_empty() {
        return None;
    }
    Some(GeometryDefinition { paths: pen.paths, ..GeometryDefinition::default() })
}

/// Draws the segments of a path.
struct Pen {
    left: f64,
    top: f64,
    points: Vec<(f64, f64)>,
    next: usize,
    at: (f64, f64),
    path: PathDefinition,
    paths: Vec<PathDefinition>,
}

impl Pen {
    fn take(&mut self) -> Option<(f64, f64)> {
        let point = self.points.get(self.next).copied()?;
        self.next += 1;
        Some(point)
    }

    /// Takes several points, or none when they are not all there.
    fn several<const N: usize>(&mut self) -> Option<[(f64, f64); N]> {
        let points = self.points.get(self.next..)?.first_chunk().copied()?;
        self.next += N;
        Some(points)
    }

    fn place(&self, (x, y): (f64, f64)) -> PointDefinition {
        point(x - self.left, y - self.top)
    }

    fn move_to(&mut self, to: (f64, f64)) {
        self.path.commands.push(CommandDefinition::MoveTo(self.place(to)));
        self.at = to;
    }

    fn line_to(&mut self, to: (f64, f64)) {
        if self.path.commands.is_empty() {
            return self.move_to(to);
        }
        self.path.commands.push(CommandDefinition::LineTo(self.place(to)));
        self.at = to;
    }

    fn curve_to(&mut self, points: [(f64, f64); 3]) {
        if self.path.commands.is_empty() {
            self.move_to(self.at);
        }
        self.path.commands.push(CommandDefinition::CubicTo(points.map(|point| self.place(point))));
        self.at = points[2];
    }

    fn close(&mut self) {
        if !self.path.commands.is_empty() {
            self.path.commands.push(CommandDefinition::Close);
        }
    }

    fn finish(&mut self) {
        let next = path(self.path.width, self.path.height);
        let path = std::mem::replace(&mut self.path, next);
        if path.commands.len() > 1 {
            self.paths.push(path);
        }
    }

    /// An arc of an ellipse, from an angle over another one, both in radians.
    fn arc(&mut self, center: (f64, f64), radii: (f64, f64), start: f64, sweep: f64, is_joined: bool) {
        let on = |angle: f64| (center.0 + radii.0 * angle.cos(), center.1 + radii.1 * angle.sin());
        let first = on(start);
        if is_joined {
            self.line_to(first);
        } else {
            self.move_to(first);
        }
        if !sweep.is_finite() || sweep == 0.0 {
            return;
        }
        let count = (sweep.abs() / std::f64::consts::FRAC_PI_2).ceil().clamp(1.0, 8.0);
        let step = sweep / count;
        let length = 4.0 / 3.0 * (step / 4.0).tan();
        for index in 0..count as usize {
            let (from, to) = (start + step * index as f64, start + step * (index + 1) as f64);
            let (a, b) = (on(from), on(to));
            let leave = (a.0 - radii.0 * from.sin() * length, a.1 + radii.1 * from.cos() * length);
            let arrive = (b.0 + radii.0 * to.sin() * length, b.1 - radii.1 * to.cos() * length);
            self.curve_to([leave, arrive, b]);
        }
    }

    /// An arc in a box, from the direction of one point to the one of another.
    fn arc_in_box(&mut self, [a, b, from, to]: [(f64, f64); 4], is_clockwise: bool, is_joined: bool) {
        let center = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let radii = ((b.0 - a.0).abs() / 2.0, (b.1 - a.1).abs() / 2.0);
        if radii.0 <= 0.0 || radii.1 <= 0.0 {
            return;
        }
        let angle = |point: (f64, f64)| ((point.1 - center.1) / radii.1).atan2((point.0 - center.0) / radii.0);
        let turn = std::f64::consts::TAU;
        let (start, end) = (angle(from), angle(to));
        let sweep = if is_clockwise { (end - start).rem_euclid(turn) } else { -(start - end).rem_euclid(turn) };
        self.arc(center, radii, start, if sweep == 0.0 { turn } else { sweep }, is_joined);
    }

    fn segment(&mut self, info: u16) {
        let count = usize::from(info & 0x1FFF);
        match info >> 13 {
            0 => {
                for _ in 0..count.max(1) {
                    let Some(to) = self.take() else { break };
                    self.line_to(to);
                }
            }
            1 => {
                for _ in 0..count.max(1) {
                    let Some(points) = self.several() else { break };
                    self.curve_to(points);
                }
            }
            2 => {
                if let Some(to) = self.take() {
                    self.move_to(to);
                }
            }
            3 => self.close(),
            4 => self.finish(),
            5 => self.escape(info >> 8 & 0x1F, usize::from(info & 0xFF)),
            _ => {}
        }
    }

    /// The rarer segments. The number of an arc is the one of its points, not of arcs.
    fn escape(&mut self, code: u16, count: usize) {
        match code {
            1 | 2 => {
                for _ in 0..(count / 3).max(1) {
                    let Some([center, radii, angles]) = self.several() else { break };
                    // Angles over 360 have 16 bits after the point.
                    let radians =
                        |angle: f64| (if angle.abs() > 65_536.0 { angle / 65_536.0 } else { angle }).to_radians();
                    self.arc(center, radii, radians(angles.0), radians(angles.1), code == 1);
                }
            }
            3..=6 => {
                for _ in 0..(count / 4).max(1) {
                    let Some(points) = self.several() else { break };
                    self.arc_in_box(points, code >= 5, code % 2 == 1);
                }
            }
            7 | 8 => {
                for index in 0..count.max(1) {
                    let Some(to) = self.take() else { break };
                    // Each quadrant turns the other way than the one before it.
                    let is_horizontal = (code == 7) == (index % 2 == 0);
                    let from = self.at;
                    let pull = 0.552_284_75;
                    let (dx, dy) = ((to.0 - from.0) * pull, (to.1 - from.1) * pull);
                    self.curve_to(if is_horizontal {
                        [(from.0 + dx, from.1), (to.0, to.1 - dy), to]
                    } else {
                        [(from.0, from.1 + dy), (to.0 - dx, to.1), to]
                    });
                }
            }
            9 => {
                for _ in 0..(count / 2).max(1) {
                    let Some([control, to]) = self.several() else { break };
                    let from = self.at;
                    let near = |end: (f64, f64)| {
                        (end.0 + (control.0 - end.0) * 2.0 / 3.0, end.1 + (control.1 - end.1) * 2.0 / 3.0)
                    };
                    self.curve_to([near(from), near(to), to]);
                }
            }
            10 => self.path.fill = PathFill::None,
            11 => self.path.is_stroked = false,
            _ => {}
        }
    }

    /// Points without segments: lines or curves through all of them, closed or not.
    fn simple(&mut self, kind: u32) {
        if let Some(first) = self.take() {
            self.move_to(first);
        }
        if matches!(kind, 2 | 3) {
            while let Some(points) = self.several() {
                self.curve_to(points);
            }
        } else {
            while let Some(to) = self.take() {
                self.line_to(to);
            }
        }
        if matches!(kind, 1 | 3) {
            self.close();
        }
    }
}
