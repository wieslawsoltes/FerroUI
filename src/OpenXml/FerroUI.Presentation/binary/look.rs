//! Colors, fills, lines and shadows of old shapes as those of DrawingML.

use super::art::{property, ArtArray, Chain, Properties};
use super::record::{i32_at, u32_at};
use ferroui_drawingml::color::{DrawingColor, SchemeColor, SchemeSlot, TransformKind};
use ferroui_drawingml::effect::{Effects, OuterShadow};
use ferroui_drawingml::fill::{
    Fill, GradientFill, GradientKind, GradientPath, GradientStop, PatternFill, PatternKind, RelativeInsets, TileFlip,
};
use ferroui_drawingml::line::{
    ArrowKind, ArrowSize, CompoundLine, DashKind, Line, LineCap, LineDash, LineEnd, LineJoin,
};
use ferroui_drawingml::picture::{Alignment, Blip, PictureFill, PictureMode};
use ferroui_drawingml::xml::Named;
use ferroui_openxml::SmallStr;

/// What a shape has that says nothing about it.
const WHITE: u32 = 0xFF_FFFF;
const LINE_WIDTH: i64 = 9_525;
const SHADOW_COLOR: u32 = 0x80_8080;
const SHADOW_DISTANCE: i64 = 25_400;
/// The bits of the flags of a fill and of a line that say whether there is one.
pub(super) const IS_FILLED: u32 = 4;
pub(super) const HAS_LINE: u32 = 3;
const HAS_SHADOW: u32 = 1;

/// The colors of a scheme in their order: the background, the text, the shadows, the titles, the
/// fills, the accent and the two of links.
pub(super) const SCHEME: [SchemeColor; 8] = [
    SchemeColor::Background1,
    SchemeColor::Text1,
    SchemeColor::Background2,
    SchemeColor::Text2,
    SchemeColor::Slot(SchemeSlot::Accent1),
    SchemeColor::Slot(SchemeSlot::Accent2),
    SchemeColor::Slot(SchemeSlot::Hyperlink),
    SchemeColor::Slot(SchemeSlot::FollowedHyperlink),
];

/// Red is the lowest byte of a stored color.
pub(super) fn rgb(stored: u32) -> u32 {
    let [red, green, blue, _] = stored.to_le_bytes();
    u32::from_be_bytes([0, red, green, blue])
}

/// A color of text, whose highest byte is an index of the scheme or says that it is a color itself.
pub(super) fn text_color(stored: u32) -> Option<DrawingColor> {
    match stored >> 24 {
        index @ 0..8 => Some(DrawingColor::scheme(SCHEME[index as usize])),
        0xFE => Some(DrawingColor::rgb(rgb(stored))),
        _ => None,
    }
}

/// A color of a shape. It may be one of its other colors, lighter or darker.
pub(super) fn color(stored: u32, chain: Chain<'_, '_>) -> DrawingColor {
    resolve(stored, chain, 0)
}

fn resolve(stored: u32, chain: Chain<'_, '_>, depth: u32) -> DrawingColor {
    let [index, function, amount, flags] = stored.to_le_bytes();
    if flags & 0x08 != 0 {
        return DrawingColor::scheme(SCHEME[usize::from(index & 7)]);
    }
    if flags & 0x10 == 0 {
        return DrawingColor::rgb(rgb(stored));
    }
    let other = |id, default| {
        let stored = chain.get(id).unwrap_or(default);
        if depth < 4 {
            resolve(stored, chain, depth + 1)
        } else {
            DrawingColor::rgb(0)
        }
    };
    let is_filled = chain.flag(property::FILL_FLAGS, IS_FILLED).unwrap_or(true);
    let has_line = chain.flag(property::LINE_FLAGS, HAS_LINE).unwrap_or(true);
    let base = match index {
        0xF0 => other(property::FILL_COLOR, WHITE),
        0xF1 if has_line => other(property::LINE_COLOR, 0),
        0xF1 => other(property::FILL_COLOR, WHITE),
        0xF2 => other(property::LINE_COLOR, 0),
        0xF3 => other(property::SHADOW_COLOR, SHADOW_COLOR),
        0xF5 => other(property::FILL_BACK_COLOR, WHITE),
        0xF7 if is_filled => other(property::FILL_COLOR, WHITE),
        0xF7 => other(property::LINE_COLOR, 0),
        // The colors of the windows of the system that had a name of their own.
        0x05 | 0x0E | 0x14 => DrawingColor::rgb(WHITE),
        0x0F => DrawingColor::rgb(0xC0_C0C0),
        0x10 => DrawingColor::rgb(0x80_8080),
        _ => DrawingColor::rgb(0),
    };
    let part = (i32::from(amount) * 100_000 + 127) / 255;
    let base = match function & 0x0F {
        1 => in_gamma(base, TransformKind::Shade, part),
        2 => in_gamma(base, TransformKind::Tint, part),
        _ => base,
    };
    match function & 0xE0 {
        0x80.. => base.with(TransformKind::Gray, 0),
        0x20 => base.with(TransformKind::Inverse, 0),
        _ => base,
    }
}

/// Old programs mixed the values of colors as they are, and not their light.
fn in_gamma(color: DrawingColor, kind: TransformKind, part: i32) -> DrawingColor {
    color.with(TransformKind::Gamma, 0).with(kind, part).with(TransformKind::InverseGamma, 0)
}

fn with_opacity(color: DrawingColor, opacity: Option<f64>) -> DrawingColor {
    match opacity.map(|opacity| (opacity.clamp(0.0, 1.0) * 100_000.0).round() as i32) {
        Some(part) if part < 100_000 => color.with(TransformKind::Alpha, part),
        _ => color,
    }
}

/// The pictures that fills need.
pub(super) trait Pictures {
    /// The relationship of a picture of the file, by its number, which starts with 1.
    fn embed(&mut self, number: u32) -> Option<SmallStr>;
    /// The rows of a picture of 8 by 8 points.
    fn pattern(&self, number: u32) -> Option<[u8; 8]>;
}

/// Whether a shape shows what is behind it on the slide.
pub(super) fn uses_background(chain: Chain<'_, '_>) -> bool {
    chain.get(property::FILL_KIND) == Some(9) && chain.flag(property::FILL_FLAGS, IS_FILLED).unwrap_or(true)
}

pub(super) fn fill(chain: Chain<'_, '_>, pictures: &mut dyn Pictures) -> Fill {
    let opacity = chain.fixed(property::FILL_OPACITY);
    let front = with_opacity(color(chain.get(property::FILL_COLOR).unwrap_or(WHITE), chain), opacity);
    let back = || {
        let opacity = chain.fixed(property::FILL_BACK_OPACITY);
        with_opacity(color(chain.get(property::FILL_BACK_COLOR).unwrap_or(WHITE), chain), opacity)
    };
    let picture = chain.get(property::FILL_PICTURE);
    match chain.get(property::FILL_KIND).unwrap_or(0) {
        1 => {
            let rows = picture.and_then(|number| pictures.pattern(number));
            let kind = rows.map_or(PatternKind::Percent50, |rows| pattern(rows).0);
            let (foreground, background) = match rows.map(|rows| pattern(rows).1) {
                Some(true) => (back(), front),
                _ => (front, back()),
            };
            Fill::Pattern(Box::new(PatternFill { kind, foreground, background }))
        }
        kind @ (2 | 3) => {
            let Some(id) = picture.and_then(|number| pictures.embed(number)) else { return Fill::Solid(front) };
            let mut fill = PictureFill::stretched(Blip::embedded(id));
            if let Some(opacity) = opacity.filter(|opacity| *opacity < 1.0) {
                let part = (opacity.clamp(0.0, 1.0) * 100_000.0).round() as i32;
                fill.blip.effects.push(ferroui_drawingml::picture::PictureEffect::Opacity(part));
            }
            if kind == 2 {
                fill.mode = Some(PictureMode::Tile {
                    offset: (0, 0),
                    scale: (100_000, 100_000),
                    flip: TileFlip::None,
                    alignment: Alignment::TopLeft,
                });
            }
            (fill.dpi, fill.rotates_with_shape) = (Some(0), Some(false));
            Fill::Picture(Box::new(fill))
        }
        kind @ 4..=8 => gradient(kind, front, back(), chain),
        _ => Fill::Solid(front),
    }
}

/// The preset whose points are the most alike, and whether its colors are the other way round.
fn pattern(rows: [u8; 8]) -> (PatternKind, bool) {
    let difference = |kind: PatternKind, is_inverted: bool| {
        let own = kind.rows();
        // The patterns repeat, so that the same one may start at another point.
        let shifted = (0..64).map(|shift| {
            let (x, y) = (shift % 8, shift / 8);
            let row = |index: usize| {
                let row = rows[(index + y) % 8].rotate_left(x as u32);
                (if is_inverted { !row } else { row } ^ own[index]).count_ones()
            };
            (0..8).map(row).sum::<u32>() * 2 + u32::from(shift > 0)
        });
        shifted.min().unwrap_or(u32::MAX)
    };
    let all = PatternKind::NAMES.iter().flat_map(|(kind, _)| [(*kind, false), (*kind, true)]);
    all.min_by_key(|(kind, is_inverted)| 2 * difference(*kind, *is_inverted) + u32::from(*is_inverted))
        .unwrap_or((PatternKind::Percent50, false))
}

fn gradient(kind: u32, front: DrawingColor, back: DrawingColor, chain: Chain<'_, '_>) -> Fill {
    let colors = chain.array(property::FILL_SHADE_COLORS).filter(|colors| colors.size >= 8);
    let mut stops: Vec<(f64, DrawingColor)> = colors
        .into_iter()
        .flat_map(ArtArray::items)
        .map(|item| (f64::from(i32_at(item, 4)) / 65_536.0, color(u32_at(item, 0), chain)))
        .collect();
    if stops.len() < 2 {
        stops = vec![(0.0, front), (1.0, back)];
    }
    stops.sort_by(|one, two| one.0.total_cmp(&two.0));
    let focus = chain.signed(property::FILL_FOCUS).unwrap_or(0).clamp(-100, 100) as f64 / 100.0;
    let stops = focused(&stops, focus);
    let is_path = matches!(kind, 5 | 6);
    let place = |position: f64| (position.clamp(0.0, 1.0) * 100_000.0).round() as i32;
    let mut stops: Vec<GradientStop> =
        stops.into_iter().map(|(position, color)| GradientStop { position: place(position), color }).collect();
    let kind = if is_path {
        // The colors of old gradients go from the edge to the middle, those of new ones from there.
        stops.reverse();
        stops.iter_mut().for_each(|stop| stop.position = 100_000 - stop.position);
        let side = |id| place(chain.fixed(id).unwrap_or(0.0));
        let fill_to = RelativeInsets {
            left: side(property::FILL_TO_LEFT),
            top: side(property::FILL_TO_TOP),
            right: 100_000 - side(property::FILL_TO_RIGHT),
            bottom: 100_000 - side(property::FILL_TO_BOTTOM),
        };
        let path = if kind == 5 { GradientPath::Rectangle } else { GradientPath::Shape };
        GradientKind::Path { path, fill_to }
    } else {
        let turned = 90.0 - chain.fixed(property::FILL_ANGLE).unwrap_or(0.0);
        let angle = (turned.rem_euclid(360.0) * 60_000.0).round() as i32;
        GradientKind::Linear { angle, is_scaled: kind == 7 }
    };
    let rotates_with_shape = Some(chain.flag(property::FILL_FLAGS, 1).unwrap_or(false));
    Fill::Gradient(Box::new(GradientFill {
        stops,
        kind,
        flip: TileFlip::None,
        rotates_with_shape,
        tile: RelativeInsets::ZERO,
    }))
}

/// The colors over the whole way, when they run to a place and back. A negative place has them the
/// other way round.
fn focused(stops: &[(f64, DrawingColor)], focus: f64) -> Vec<(f64, DrawingColor)> {
    let forth = |from: f64, to: f64| -> Vec<_> {
        stops.iter().map(|(position, color)| (from + position * (to - from), color.clone())).collect()
    };
    let back = |from: f64, to: f64| -> Vec<_> {
        stops.iter().rev().map(|(position, color)| (to - position * (to - from), color.clone())).collect()
    };
    let turn = focus.abs();
    let (mut first, second) =
        if focus < 0.0 { (back(0.0, turn), forth(turn, 1.0)) } else { (forth(0.0, turn), back(turn, 1.0)) };
    if turn == 0.0 {
        return second;
    }
    if turn < 1.0 {
        // The color at the turn is there once.
        first.extend(second.into_iter().skip(1));
    }
    first
}

/// The line around a shape, or the one it is.
pub(super) fn line(chain: Chain<'_, '_>) -> Line {
    if !chain.flag(property::LINE_FLAGS, HAS_LINE).unwrap_or(true) {
        return Line { fill: Some(Fill::None), ..Line::default() };
    }
    let front = color(chain.get(property::LINE_COLOR).unwrap_or(0), chain);
    let end = |kind, width, length| {
        let kind = match chain.get(kind).unwrap_or(0) {
            1 => ArrowKind::Triangle,
            2 => ArrowKind::Stealth,
            3 => ArrowKind::Diamond,
            4 => ArrowKind::Oval,
            5 => ArrowKind::Arrow,
            _ => return None,
        };
        let size = |id| match chain.get(id) {
            Some(0) => ArrowSize::Small,
            Some(2) => ArrowSize::Large,
            _ => ArrowSize::Medium,
        };
        Some(LineEnd { kind, width: size(width), length: size(length) })
    };
    let dash = match chain.get(property::LINE_DASH).unwrap_or(0) {
        1 => Some(DashKind::SystemDash),
        2 => Some(DashKind::SystemDot),
        3 => Some(DashKind::SystemDashDot),
        4 => Some(DashKind::SystemDashDotDot),
        5 => Some(DashKind::Dot),
        6 => Some(DashKind::Dash),
        7 => Some(DashKind::LongDash),
        8 => Some(DashKind::DashDot),
        9 => Some(DashKind::LongDashDot),
        10 => Some(DashKind::LongDashDotDot),
        _ => None,
    };
    Line {
        width: Some(chain.signed(property::LINE_WIDTH).unwrap_or(LINE_WIDTH).clamp(0, 20_116_800)),
        cap: match chain.get(property::LINE_CAP) {
            Some(0) => Some(LineCap::Round),
            Some(1) => Some(LineCap::Square),
            _ => None,
        },
        compound: match chain.get(property::LINE_STYLE) {
            Some(1) => Some(CompoundLine::Double),
            Some(2) => Some(CompoundLine::ThickThin),
            Some(3) => Some(CompoundLine::ThinThick),
            Some(4) => Some(CompoundLine::Triple),
            _ => None,
        },
        fill: Some(Fill::Solid(with_opacity(front, chain.fixed(property::LINE_OPACITY)))),
        dash: dash.map(LineDash::Preset),
        join: Some(match chain.get(property::LINE_JOIN) {
            Some(0) => LineJoin::Bevel,
            Some(1) => LineJoin::Miter(Some(800_000)),
            _ => LineJoin::Round,
        }),
        head: end(property::LINE_START, property::LINE_START_WIDTH, property::LINE_START_LENGTH),
        tail: end(property::LINE_END, property::LINE_END_WIDTH, property::LINE_END_LENGTH),
        ..Line::default()
    }
}

/// The shadow of a shape.
pub(super) fn effects(chain: Chain<'_, '_>) -> Option<Effects> {
    if !chain.flag(property::SHADOW_FLAGS, HAS_SHADOW).unwrap_or(false) {
        return None;
    }
    let front = color(chain.get(property::SHADOW_COLOR).unwrap_or(SHADOW_COLOR), chain);
    let (x, y) = (
        chain.signed(property::SHADOW_X).unwrap_or(SHADOW_DISTANCE),
        chain.signed(property::SHADOW_Y).unwrap_or(SHADOW_DISTANCE),
    );
    let (x, y) = (x as f64, y as f64);
    let direction = (y.atan2(x).to_degrees().rem_euclid(360.0) * 60_000.0).round() as i32;
    let blur = chain.signed(property::SHADOW_SOFTNESS).unwrap_or(0).max(0);
    let color = with_opacity(front, chain.fixed(property::SHADOW_OPACITY));
    let mut shadow = OuterShadow::new(color, blur, x.hypot(y).round() as i64, direction % 21_600_000);
    shadow.alignment = Alignment::Center;
    Some(Effects { outer_shadow: Some(Box::new(shadow)), ..Effects::default() })
}

/// Whether the properties say anything about how a shape looks.
pub(super) fn has_fill(own: &Properties<'_>) -> bool {
    own.has_any(0x0180..=0x01BF)
}

pub(super) fn has_line(own: &Properties<'_>) -> bool {
    own.has_any(0x01C0..=0x01FF)
}

pub(super) fn has_shadow(own: &Properties<'_>) -> bool {
    own.has_any(0x0200..=0x023F)
}
