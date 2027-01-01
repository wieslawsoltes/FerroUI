//! The icons of conditional formats, as outlines in a square of 16 units.

use crate::cache::{Cache, Line};
use crate::canvas::Canvas;
use crate::shapes::Outline;
use ferroui_geometry::{Matrix, Rect};
use ferroui_rendering_contracts::platform::IGeometryImpl;
use ferroui_spreadsheet_core::conditional::{Icon, IconSetKind};
use ferroui_spreadsheet_core::style::BorderStyle;
use std::rc::Rc;
use std::sync::Arc;

/// An outline with the color of its inside, or of its line with the thickness in sixteenths of a
/// unit.
pub(crate) struct IconPart {
    color: u32,
    stroke: Option<i32>,
    geometry: Arc<dyn IGeometryImpl>,
}

const GREEN: u32 = 0xFF4F_A55B;
const YELLOW: u32 = 0xFFE9_B53D;
const RED: u32 = 0xFFD9_5045;
const GRAY: u32 = 0xFF80_8080;
const BLACK: u32 = 0xFF40_4040;
const PINK: u32 = 0xFFEB_A6A0;
const BLUE: u32 = 0xFF44_78BE;
const PALE: u32 = 0xFFD0_D0D0;
const WHITE: u32 = 0xFFFF_FFFF;
const GOLD: u32 = 0xFFE8_B23A;

/// An arrow that points up, turned clockwise by eighths of a circle.
fn arrow(eighths: i32) -> Vec<(f64, f64)> {
    let (sin, cos) = (f64::from(eighths) * std::f64::consts::FRAC_PI_4).sin_cos();
    [(0.0, -6.5), (6.0, -0.5), (2.4, -0.5), (2.4, 6.5), (-2.4, 6.5), (-2.4, -0.5), (-6.0, -0.5)]
        .map(|(x, y): (f64, f64)| (8.0 + x * cos - y * sin, 8.0 + x * sin + y * cos))
        .to_vec()
}

fn star() -> Vec<(f64, f64)> {
    (0..10)
        .map(|point| {
            let radius = if point % 2 == 0 { 7.0 } else { 2.9 };
            let (sin, cos) = (f64::from(point) * std::f64::consts::PI / 5.0).sin_cos();
            (8.0 + radius * sin, 8.4 - radius * cos)
        })
        .collect()
}

fn check(outline: &mut Outline) -> &mut Outline {
    outline.line(&[(4.6, 8.4), (7.0, 10.8), (11.6, 5.6)])
}

fn cross(outline: &mut Outline) -> &mut Outline {
    outline.line(&[(5.2, 5.2), (10.8, 10.8)]).line(&[(10.8, 5.2), (5.2, 10.8)])
}

fn exclamation(outline: &mut Outline) -> &mut Outline {
    outline.rounded([7.0, 3.6, 9.0, 9.4], 0.9).circle(8.0, 11.6, 1.1)
}

fn parts(cache: &Cache, icon: Icon) -> Vec<IconPart> {
    let render = &*cache.render;
    let index = usize::from(icon.index);
    let mut parts = Vec::new();
    let mut add = |color: u32, stroke: Option<i32>, draw: &dyn Fn(&mut Outline) -> &mut Outline| {
        let mut outline = Outline::new(render);
        draw(&mut outline);
        parts.push(IconPart { color, stroke, geometry: outline.finish() });
    };
    let pick = |colors: &[u32]| colors[index.min(colors.len() - 1)];
    match icon.set {
        IconSetKind::ThreeArrows | IconSetKind::ThreeArrowsGray => {
            let color = if icon.set == IconSetKind::ThreeArrows { pick(&[RED, YELLOW, GREEN]) } else { GRAY };
            add(color, None, &|outline| outline.polygon(&arrow([4, 2, 0][index.min(2)])));
        }
        IconSetKind::FourArrows | IconSetKind::FourArrowsGray => {
            let color = if icon.set == IconSetKind::FourArrows { pick(&[RED, YELLOW, YELLOW, GREEN]) } else { GRAY };
            add(color, None, &|outline| outline.polygon(&arrow([4, 3, 1, 0][index.min(3)])));
        }
        IconSetKind::FiveArrows | IconSetKind::FiveArrowsGray => {
            let is_gray = icon.set == IconSetKind::FiveArrowsGray;
            let color = if is_gray { GRAY } else { pick(&[RED, YELLOW, YELLOW, YELLOW, GREEN]) };
            add(color, None, &|outline| outline.polygon(&arrow([4, 3, 2, 1, 0][index.min(4)])));
        }
        IconSetKind::ThreeFlags => {
            add(GRAY, None, &|outline| outline.rounded([3.0, 1.5, 4.6, 15.0], 0.6));
            let color = pick(&[RED, YELLOW, GREEN]);
            add(color, None, &|outline| outline.polygon(&[(4.6, 2.0), (14.0, 5.8), (4.6, 9.6)]));
        }
        IconSetKind::ThreeTrafficLights1 => {
            add(pick(&[RED, YELLOW, GREEN]), None, &|outline| outline.circle(8.0, 8.0, 6.5));
        }
        IconSetKind::ThreeTrafficLights2 => {
            add(BLACK, None, &|outline| outline.rounded([1.0, 1.0, 15.0, 15.0], 2.5));
            add(pick(&[RED, YELLOW, GREEN]), None, &|outline| outline.circle(8.0, 8.0, 5.2));
        }
        IconSetKind::FourTrafficLights => {
            add(pick(&[BLACK, RED, YELLOW, GREEN]), None, &|outline| outline.circle(8.0, 8.0, 6.5));
        }
        IconSetKind::FourRedToBlack => {
            add(pick(&[BLACK, GRAY, PINK, RED]), None, &|outline| outline.circle(8.0, 8.0, 6.5));
        }
        IconSetKind::ThreeSigns => add(pick(&[RED, YELLOW, GREEN]), None, &|outline| match index {
            0 => outline.polygon(&[(8.0, 1.0), (15.0, 8.0), (8.0, 15.0), (1.0, 8.0)]),
            1 => outline.polygon(&[(8.0, 1.5), (15.0, 14.0), (1.0, 14.0)]),
            _ => outline.circle(8.0, 8.0, 6.5),
        }),
        IconSetKind::ThreeSymbols => {
            add(pick(&[RED, YELLOW, GREEN]), None, &|outline| outline.circle(8.0, 8.0, 6.8));
            match index {
                0 => add(WHITE, Some(30), &cross),
                1 => add(WHITE, None, &exclamation),
                _ => add(WHITE, Some(30), &check),
            }
        }
        IconSetKind::ThreeSymbols2 => match index {
            0 => add(RED, Some(38), &|outline| outline.line(&[(3.4, 3.4), (12.6, 12.6)]).line(&[(12.6, 3.4), (3.4, 12.6)])),
            1 => add(YELLOW, None, &|outline| outline.rounded([6.6, 1.5, 9.4, 10.0], 1.2).circle(8.0, 13.0, 1.6)),
            _ => add(GREEN, Some(38), &|outline| outline.line(&[(2.6, 8.6), (6.4, 12.4), (13.4, 4.2)])),
        },
        IconSetKind::ThreeStars => {
            add(if index == 0 { WHITE } else { GOLD }, None, &|outline| {
                let full = star();
                // The left half of the star is the one with the color.
                if index == 1 { outline.polygon(&[&full[5..], &full[..1]].concat()) } else { outline.polygon(&full) }
            });
            add(GOLD, Some(14), &|outline| outline.polygon(&star()));
        }
        IconSetKind::ThreeTriangles => add(pick(&[RED, YELLOW, GREEN]), None, &|outline| match index {
            0 => outline.polygon(&[(2.0, 4.5), (14.0, 4.5), (8.0, 11.5)]),
            1 => outline.polygon(&[(2.0, 6.5), (14.0, 6.5), (14.0, 9.5), (2.0, 9.5)]),
            _ => outline.polygon(&[(8.0, 4.5), (14.0, 11.5), (2.0, 11.5)]),
        }),
        IconSetKind::FourRating | IconSetKind::FiveRating => {
            let full = if icon.set == IconSetKind::FourRating { index + 1 } else { index };
            for bar in 0..4 {
                let (left, height) = (1.5 + 3.4 * bar as f64, 4.0 + 3.0 * bar as f64);
                add(if bar < full { BLUE } else { PALE }, None, &|outline| {
                    outline.polygon(&[(left, 14.5 - height), (left + 2.6, 14.5 - height), (left + 2.6, 14.5), (left, 14.5)])
                });
            }
        }
        IconSetKind::FiveQuarters => {
            add(WHITE, None, &|outline| outline.circle(8.0, 8.0, 6.3));
            match index {
                0 => {}
                4.. => add(BLACK, None, &|outline| outline.circle(8.0, 8.0, 6.3)),
                _ => add(BLACK, None, &|outline| outline.slice(8.0, 8.0, 6.3, index as f64 / 4.0)),
            }
            add(BLACK, Some(16), &|outline| outline.circle(8.0, 8.0, 6.3));
        }
        IconSetKind::FiveBoxes => {
            // The boxes fill up from the one at the lower left.
            for (place, (x, y)) in [(1.5, 8.4), (8.4, 8.4), (1.5, 1.5), (8.4, 1.5)].into_iter().enumerate() {
                add(if place < index { BLUE } else { PALE }, None, &|outline| {
                    outline.polygon(&[(x, y), (x + 6.1, y), (x + 6.1, y + 6.1), (x, y + 6.1)])
                });
            }
        }
    }
    parts
}

/// Draws an icon into a square.
pub(crate) fn draw_icon(cache: &Cache, canvas: &mut dyn Canvas, icon: Icon, area: Rect) {
    let known = cache.icons.borrow().get(&icon).cloned();
    let parts = known.unwrap_or_else(|| {
        let parts: Rc<[IconPart]> = parts(cache, icon).into();
        cache.icons.borrow_mut().insert(icon, parts.clone());
        parts
    });
    let scale = area.width / 16.0;
    canvas.push_transform(Matrix::new(scale, 0.0, 0.0, scale, area.x, area.y));
    for part in &*parts {
        match part.stroke {
            None => canvas.geometry(Some(&cache.brush(part.color)), None, &part.geometry),
            Some(thickness) => {
                let line = Line { style: BorderStyle::None, color: part.color };
                canvas.geometry(None, Some(&cache.pen(line, thickness, &[], 0, 1.0 / 16.0)), &part.geometry);
            }
        }
    }
    canvas.pop();
}
