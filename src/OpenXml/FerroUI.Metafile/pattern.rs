//! Patterns of 8 by 8 dots as images.

use crate::bitmap::{pixel, Image, Pixels};
use crate::operation::{Paint, Repeat, Tiles};
use ferroui_drawingml::fill::PatternKind;
use ferroui_geometry::{Matrix, Point};
use ferroui_graphics_contracts::Color;
use std::rc::Rc;

/// Each dot is a square of pixels, so that it keeps its edges when the picture is scaled.
const DOT: usize = 4;
const SIDE: usize = 8 * DOT;

/// The patterns by the numbers of EMF+. The first six are also those of GDI.
pub(crate) fn pattern_kind(number: u32) -> PatternKind {
    use PatternKind::*;
    const KINDS: [PatternKind; 53] = [
        Horizontal,
        Vertical,
        DownwardDiagonal,
        UpwardDiagonal,
        LargeGrid,
        DiagonalCross,
        Percent5,
        Percent10,
        Percent20,
        Percent25,
        Percent30,
        Percent40,
        Percent50,
        Percent60,
        Percent70,
        Percent75,
        Percent80,
        Percent90,
        LightDownwardDiagonal,
        LightUpwardDiagonal,
        DarkDownwardDiagonal,
        DarkUpwardDiagonal,
        WideDownwardDiagonal,
        WideUpwardDiagonal,
        LightVertical,
        LightHorizontal,
        NarrowVertical,
        NarrowHorizontal,
        DarkVertical,
        DarkHorizontal,
        DashedDownwardDiagonal,
        DashedUpwardDiagonal,
        DashedHorizontal,
        DashedVertical,
        SmallConfetti,
        LargeConfetti,
        ZigZag,
        Wave,
        DiagonalBrick,
        HorizontalBrick,
        Weave,
        Plaid,
        Divot,
        DottedGrid,
        DottedDiamond,
        Shingle,
        Trellis,
        Sphere,
        SmallGrid,
        SmallCheckerboard,
        LargeCheckerboard,
        OpenDiamond,
        SolidDiamond,
    ];
    KINDS.get(number as usize).copied().unwrap_or(Horizontal)
}

/// The image of a pattern.
pub(crate) fn pattern_image(
    kind: PatternKind,
    line: Color,
    ground: Color,
    budget: &mut u64,
) -> Option<Rc<Image>> {
    let mut pixels = Pixels::clear(SIDE as u32, SIDE as u32, budget)?;
    let rows = kind.rows();
    for (y, row) in pixels.rows_mut().enumerate() {
        for (x, dot) in row.iter_mut().enumerate() {
            let is_line = rows[y / DOT] & (0x80 >> (x / DOT)) != 0;
            *dot = pixel(if is_line { line } else { ground });
        }
    }
    Some(Rc::new(Image::Pixels(pixels)))
}

/// Paint with a pattern whose dots have a size, from a point on.
pub(crate) fn pattern_paint(image: &Rc<Image>, dot: f64, origin: Point) -> Paint {
    let scale = dot / DOT as f64;
    let matrix =
        Matrix::create_scale(scale, scale) * Matrix::create_translation(origin.x, origin.y);
    Paint::Tiles(Rc::new(Tiles {
        image: Rc::clone(image),
        matrix,
        repeat: Repeat::Tile,
    }))
}
