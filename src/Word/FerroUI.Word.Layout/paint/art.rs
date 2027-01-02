//! The borders of pages that are rows of small pictures.
//!
//! A file only has the name of the picture. The drawings here are made for this program from a few
//! simple forms: what the name says, in its colors, and not a copy of what another program has.

use super::ink::{Ink, Side};
use crate::context::Rgb;
use ferroui_drawingml::drawing::Scene;
use ferroui_drawingml::geometry::PresetShape;
use ferroui_geometry::{Matrix, Point, Rect};
use std::f64::consts::TAU;
use std::rc::Rc;

const WHITE: Rgb = [0xFF, 0xFF, 0xFF];
const GRAY: Rgb = [0xA6, 0xA6, 0xA6];
const RED: Rgb = [0xC8, 0x32, 0x32];
const ORANGE: Rgb = [0xE8, 0x8A, 0x1E];
const YELLOW: Rgb = [0xF5, 0xC8, 0x2E];
const GREEN: Rgb = [0x3C, 0x8C, 0x46];
const BLUE: Rgb = [0x2F, 0x6F, 0xB7];
const VIOLET: Rgb = [0x7A, 0x4F, 0x9E];
const BROWN: Rgb = [0x8A, 0x5A, 0x34];
const PINK: Rgb = [0xE5, 0x8F, 0xB0];

/// The names that a page border can have and that have a picture of their own here. The rest
/// of what the standard lists gets one that is near.
pub const PICTURES: [(&str, &str); 24] = [
    ("stars", "Stars"),
    ("hearts", "Hearts"),
    ("flowersDaisies", "Daisies"),
    ("flowersRedRose", "Roses"),
    ("holly", "Holly"),
    ("christmasTree", "Christmas Trees"),
    ("snowflakes", "Snowflakes"),
    ("balloons3Colors", "Balloons"),
    ("apples", "Apples"),
    ("sun", "Suns"),
    ("moons", "Moons"),
    ("lightning1", "Lightning"),
    ("confetti", "Confetti"),
    ("diamondsGray", "Diamonds"),
    ("triangles", "Triangles"),
    ("checkered", "Checkered"),
    ("zigZag", "Zigzag"),
    ("waveline", "Waves"),
    ("sawtooth", "Saw Teeth"),
    ("weavingBraid", "Braid"),
    ("basicBlackDots", "Dots"),
    ("basicBlackSquares", "Squares"),
    ("basicBlackDashes", "Dashes"),
    ("couponCutoutDashes", "Coupon"),
];

/// One picture of the row, in a square with sides of one.
struct Tile<'a> {
    ink: &'a Ink,
    scene: Scene,
    /// The color of the border, for pictures in one color.
    color: Rgb,
    /// How many were drawn before, for rows that change.
    index: usize,
}

impl Tile<'_> {
    fn path(
        &mut self,
        points: &[(f64, f64)],
        is_closed: bool,
        fill: Option<Rgb>,
        line: Option<(Rgb, f64)>,
    ) {
        let mut builder = self.ink.render().create_stream_geometry_builder(None);
        let point = |&(x, y): &(f64, f64)| Point::new(x, y);
        builder.begin_figure(point(&points[0]), is_closed);
        points[1..]
            .iter()
            .for_each(|corner| builder.line_to(point(corner), true));
        builder.end_figure(is_closed);
        let geometry = builder.to_geometry();
        builder.dispose();
        let pen = line.map(|(color, width)| self.ink.pen(color, width, None, true));
        self.scene
            .geometry(&geometry, fill.map(|fill| self.ink.brush(fill) as _), pen);
    }

    fn polygon(&mut self, points: &[(f64, f64)], fill: Rgb) {
        self.path(points, true, Some(fill), None);
    }

    fn line(&mut self, points: &[(f64, f64)], color: Rgb, width: f64) {
        self.path(points, false, None, Some((color, width)));
    }

    fn rect(&mut self, x: f64, y: f64, width: f64, height: f64, fill: Rgb) {
        let (right, bottom) = (x + width, y + height);
        self.polygon(&[(x, y), (right, y), (right, bottom), (x, bottom)], fill);
    }

    /// A line through all pictures. It reaches a little over the next one, so that no gap is seen.
    fn bar(&mut self, y: f64, height: f64, fill: Rgb) {
        self.rect(-0.02, y, 1.04, height, fill);
    }

    fn frame(&mut self, x: f64, y: f64, width: f64, height: f64, line: f64) {
        let (right, bottom) = (x + width, y + height);
        let points = [(x, y), (right, y), (right, bottom), (x, bottom)];
        self.path(&points, true, None, Some((self.color, line)));
    }

    /// An ellipse by its middle and its radii.
    fn round(
        &mut self,
        x: f64,
        y: f64,
        rx: f64,
        ry: f64,
        fill: Option<Rgb>,
        line: Option<(Rgb, f64)>,
    ) {
        let rect = Rect::new(x - rx, y - ry, 2.0 * rx, 2.0 * ry);
        let geometry = self.ink.render().create_ellipse_geometry(rect);
        let pen = line.map(|(color, width)| self.ink.pen(color, width, None, true));
        self.scene
            .geometry(&geometry, fill.map(|fill| self.ink.brush(fill) as _), pen);
    }

    fn dot(&mut self, x: f64, y: f64, radius: f64, fill: Rgb) {
        self.round(x, y, radius, radius, Some(fill), None);
    }

    /// One of the shapes of drawings.
    fn shape(
        &mut self,
        name: &str,
        rect: (f64, f64, f64, f64),
        fill: Rgb,
        line: Option<(Rgb, f64)>,
    ) {
        let Some(shape) = PresetShape::from_name(name) else {
            return;
        };
        let (x, y, width, height) = rect;
        // The formulas of the shapes round to whole units.
        let evaluated = shape
            .definition()
            .evaluate(width * 10_000.0, height * 10_000.0, &[]);
        let place = Matrix::create_scale(1e-4, 1e-4) * Matrix::create_translation(x, y);
        for path in &evaluated.paths {
            let geometry = path.transformed(place).to_geometry(self.ink.render());
            let pen = line.map(|(color, width)| self.ink.pen(color, width, None, true));
            self.scene
                .geometry(&geometry, Some(self.ink.brush(fill)), pen);
        }
    }

    /// Petals around a middle.
    fn flower(&mut self, petals: usize, petal: Rgb, middle: Rgb, line: Option<(Rgb, f64)>) {
        for index in 0..petals {
            let turn = index as f64 * TAU / petals as f64;
            let (x, y) = (0.5 + 0.25 * turn.sin(), 0.5 - 0.25 * turn.cos());
            self.round(x, y, 0.16, 0.16, Some(petal), line);
        }
        self.round(0.5, 0.5, 0.13, 0.13, Some(middle), line);
    }

    fn one_of(&self, colors: &[Rgb]) -> Rgb {
        colors[self.index % colors.len()]
    }
}

/// The same side of the picture is always at the outside of the page.
fn turns(name: &str) -> bool {
    [
        "basic",
        "wave",
        "zig",
        "saw",
        "shark",
        "weav",
        "twist",
        "deco",
        "coupon",
        "arch",
        "class",
        "papyrus",
        "torn",
        "marquee",
        "film",
        "postage",
        "vine",
        "tribal",
        "certificate",
        "chain",
        "celtic",
        "woodwork",
        "gradient",
        "creaturesFish",
        "cornerTri",
        "pyramids",
        "hand",
    ]
    .iter()
    .any(|start| name.starts_with(start))
}

fn draw(tile: &mut Tile<'_>, name: &str) {
    let color = tile.color;
    let thin = Some((color, 0.05));
    match name {
        "basicBlackDots" => tile.dot(0.5, 0.5, 0.33, color),
        "basicWhiteDots" => tile.round(0.5, 0.5, 0.33, 0.33, Some(WHITE), thin),
        "basicBlackSquares" => tile.rect(0.2, 0.2, 0.6, 0.6, color),
        "basicWhiteSquares" => tile.frame(0.2, 0.2, 0.6, 0.6, 0.05),
        "shadowedSquares" => {
            tile.rect(0.3, 0.3, 0.6, 0.6, GRAY);
            tile.rect(0.15, 0.15, 0.6, 0.6, WHITE);
            tile.frame(0.15, 0.15, 0.6, 0.6, 0.05);
        }
        "basicBlackDashes" => tile.rect(0.1, 0.3, 0.8, 0.4, color),
        "basicWhiteDashes" => tile.frame(0.1, 0.3, 0.8, 0.4, 0.05),
        "couponCutoutDashes" => tile.rect(0.15, 0.42, 0.7, 0.16, color),
        "couponCutoutDots" => tile.dot(0.5, 0.5, 0.14, color),
        "basicThinLines" => {
            for y in [0.1, 0.5, 0.9] {
                tile.line(&[(0.0, y), (1.0, y)], color, 0.05);
            }
        }
        "basicWideInline" | "basicWideMidline" | "basicWideOutline" => {
            let (wide, line) = match name {
                "basicWideInline" => (0.0, 0.85),
                "basicWideOutline" => (0.4, 0.15),
                _ => (0.25, 0.0),
            };
            tile.bar(wide, 0.55, color);
            tile.bar(line, 0.08, color);
            if name == "basicWideMidline" {
                tile.bar(0.92, 0.08, color);
            }
        }
        "checkered" | "checkedBarBlack" | "checkedBarColor" | "mosaic" | "quadrants" => {
            let second = match name {
                "checkedBarColor" | "mosaic" => tile.one_of(&[BLUE, RED, GREEN]),
                _ => color,
            };
            tile.rect(0.0, 0.0, 0.5, 0.5, color);
            tile.rect(0.5, 0.5, 0.5, 0.5, second);
        }
        "gradient" => {
            for (index, y) in [0.0, 0.2, 0.4, 0.6, 0.8].into_iter().enumerate() {
                let light = color.map(|one| {
                    let rest = 255 - u32::from(one);
                    (u32::from(one) + rest * index as u32 / 5) as u8
                });
                tile.bar(y, 0.21, light);
            }
        }
        "zigZag" | "zigZagStitch" | "crazyMaze" | "southwest" | "northwest" => {
            let points = [(0.0, 0.75), (0.5, 0.25), (1.0, 0.75)];
            tile.line(&points, color, 0.12);
            if name == "zigZagStitch" {
                tile.dot(0.5, 0.6, 0.06, color);
            }
        }
        "sawtooth" | "sawtoothGray" | "sharksTeeth" | "tornPaper" | "tornPaperBlack"
        | "marqueeToothed" | "cornerTriangles" => {
            let fill = if name == "sawtoothGray" { GRAY } else { color };
            tile.polygon(&[(0.0, 0.0), (1.0, 0.0), (0.5, 0.85)], fill);
        }
        "triangles" | "pyramids" | "pyramidsAbove" => {
            tile.polygon(&[(0.1, 0.9), (0.5, 0.1), (0.9, 0.9)], color);
        }
        "triangleParty" | "zanyTriangles" | "triangle1" | "triangle2" => {
            let fill = tile.one_of(&[RED, YELLOW, BLUE, GREEN]);
            tile.polygon(&[(0.1, 0.85), (0.5, 0.1), (0.9, 0.85)], fill);
        }
        "waveline" | "classicalWave" | "vine" | "papyrus" => {
            let wave: Vec<(f64, f64)> = (0..=16)
                .map(|step| {
                    let x = f64::from(step) / 16.0;
                    (x, 0.5 + 0.22 * (x * TAU).sin())
                })
                .collect();
            tile.line(&wave, if name == "vine" { GREEN } else { color }, 0.1);
            if name == "vine" {
                tile.round(0.25, 0.3, 0.13, 0.08, Some(GREEN), None);
                tile.round(0.75, 0.7, 0.13, 0.08, Some(GREEN), None);
            }
        }
        "archedScallops" | "decoArch" | "decoArchColor" | "fans" => {
            let fill = if name == "decoArchColor" { BLUE } else { color };
            let arc: Vec<(f64, f64)> = (0..=12)
                .map(|step| {
                    let turn = f64::from(step) * TAU / 24.0;
                    (0.5 - 0.45 * turn.cos(), 0.85 - 0.65 * turn.sin())
                })
                .collect();
            tile.line(&arc, fill, 0.1);
            tile.dot(0.5, 0.72, 0.1, fill);
        }
        _ if name.starts_with("weaving")
            || name.starts_with("twistedLines")
            || name.starts_with("celtic") =>
        {
            for turn in [0.0, 0.5] {
                let strand: Vec<(f64, f64)> = (0..=16)
                    .map(|step| {
                        let x = f64::from(step) / 16.0;
                        (x, 0.5 + 0.3 * ((x + turn) * TAU).sin())
                    })
                    .collect();
                tile.line(&strand, color, 0.16);
                tile.line(&strand, WHITE, 0.07);
            }
        }
        "chainLink" | "rings" => tile.round(0.5, 0.5, 0.5, 0.3, None, Some((color, 0.1))),
        "circlesLines" | "circlesRectangles" | "hypnotic" | "eclipsingSquares1"
        | "eclipsingSquares2" | "swirligig" => {
            tile.round(0.5, 0.5, 0.42, 0.42, None, thin);
            tile.round(0.5, 0.5, 0.27, 0.27, None, thin);
            tile.dot(0.5, 0.5, 0.12, color);
        }
        "ovals" | "eggsBlack" => tile.round(0.5, 0.5, 0.3, 0.42, Some(color), None),
        "crossStitch" | "xIllusions" => {
            tile.line(&[(0.15, 0.15), (0.85, 0.85)], color, 0.12);
            tile.line(&[(0.85, 0.15), (0.15, 0.85)], color, 0.12);
        }
        "diamondsGray" | "gems" | "doubleDiamonds" | "doubleD" | "decoBlocks" | "woodwork" => {
            let fill = match name {
                "gems" => tile.one_of(&[RED, BLUE, GREEN]),
                "diamondsGray" => GRAY,
                _ => color,
            };
            let corner = [(0.5, 0.08), (0.92, 0.5), (0.5, 0.92), (0.08, 0.5)];
            tile.polygon(&corner, fill);
            let inner = [(0.5, 0.3), (0.7, 0.5), (0.5, 0.7), (0.3, 0.5)];
            tile.polygon(&inner, WHITE);
        }
        "starsBlack" => tile.shape("star5", (0.05, 0.05, 0.9, 0.9), color, None),
        "starsShadowed" | "stars3d" => {
            tile.shape("star5", (0.16, 0.16, 0.82, 0.82), GRAY, None);
            tile.shape("star5", (0.04, 0.04, 0.82, 0.82), YELLOW, None);
        }
        "stars" | "starsTop" | "marquee" => {
            tile.shape(
                "star5",
                (0.05, 0.05, 0.9, 0.9),
                YELLOW,
                Some((ORANGE, 0.03)),
            );
        }
        "hearts" | "heartGray" | "heartBalloon" => {
            let fill = if name == "heartGray" { GRAY } else { RED };
            tile.shape("heart", (0.08, 0.1, 0.84, 0.72), fill, None);
            if name == "heartBalloon" {
                tile.line(&[(0.5, 0.8), (0.55, 1.0)], GRAY, 0.03);
            }
        }
        "sun" | "compass" | "southwestSun" => tile.shape(
            "sun",
            (0.04, 0.04, 0.92, 0.92),
            YELLOW,
            Some((ORANGE, 0.03)),
        ),
        "moons" => tile.shape(
            "moon",
            (0.28, 0.08, 0.42, 0.84),
            YELLOW,
            Some((ORANGE, 0.03)),
        ),
        "lightning1" | "lightning2" => {
            tile.shape(
                "lightningBolt",
                (0.05, 0.05, 0.9, 0.9),
                YELLOW,
                Some((ORANGE, 0.03)),
            );
        }
        "firecrackers" | "skyrocket" | "partyFavor" => {
            let fill = tile.one_of(&[RED, BLUE, YELLOW]);
            tile.shape("irregularSeal1", (0.02, 0.02, 0.96, 0.96), fill, None);
        }
        "snowflakes" | "snowflakeFancy" => {
            for index in 0..3 {
                let turn = f64::from(index) * TAU / 6.0;
                let (x, y) = (0.44 * turn.sin(), 0.44 * turn.cos());
                tile.line(&[(0.5 - x, 0.5 - y), (0.5 + x, 0.5 + y)], BLUE, 0.06);
                for end in [-1.0, 1.0] {
                    for side in [-0.5, 0.5] {
                        let (inner, outer) = (0.24 * end, 0.38 * end);
                        let from = (0.5 + inner * turn.sin(), 0.5 + inner * turn.cos());
                        let to = turn + side * end.signum() * 0.9;
                        let to = (0.5 + outer * to.sin(), 0.5 + outer * to.cos());
                        tile.line(&[from, to], BLUE, 0.05);
                    }
                }
            }
        }
        _ if name.starts_with("confetti") => {
            let fill = match name {
                "confettiGrays" => tile.one_of(&[GRAY, [0x60; 3], [0xD0; 3]]),
                "confettiWhite" | "confettiOutline" => WHITE,
                _ => tile.one_of(&[RED, BLUE, YELLOW, GREEN, VIOLET]),
            };
            let second = tile.one_of(&[GREEN, YELLOW, RED, VIOLET, BLUE]);
            let second = if fill == WHITE || name == "confettiGrays" {
                fill
            } else {
                second
            };
            let line = (fill == WHITE).then_some((color, 0.03));
            tile.round(0.28, 0.3, 0.16, 0.16, Some(fill), line);
            let corner = [(0.6, 0.5), (0.9, 0.6), (0.8, 0.9), (0.5, 0.8)];
            tile.path(&corner, true, Some(second), line);
        }
        "balloons3Colors" | "balloonsHotAir" => {
            let fill = tile.one_of(&[RED, YELLOW, BLUE]);
            tile.line(&[(0.5, 0.65), (0.45, 0.8), (0.55, 1.0)], GRAY, 0.03);
            tile.round(0.5, 0.36, 0.27, 0.33, Some(fill), None);
            tile.round(0.41, 0.25, 0.06, 0.09, Some(WHITE), None);
        }
        "apples" | "pumpkin1" | "sombrero" => {
            let fill = if name == "apples" { RED } else { ORANGE };
            tile.line(&[(0.5, 0.35), (0.55, 0.1)], BROWN, 0.06);
            tile.round(0.66, 0.17, 0.12, 0.06, Some(GREEN), None);
            tile.round(0.37, 0.58, 0.25, 0.31, Some(fill), None);
            tile.round(0.63, 0.58, 0.25, 0.31, Some(fill), None);
        }
        "christmasTree" | "trees" | "palmsColor" | "palmsBlack" | "cabins" => {
            let leaf = if name == "palmsBlack" { color } else { GREEN };
            tile.rect(0.44, 0.78, 0.12, 0.18, BROWN);
            for (top, half) in [(0.05, 0.2), (0.25, 0.3), (0.45, 0.4)] {
                let low = top + 0.35;
                tile.polygon(&[(0.5, top), (0.5 + half, low), (0.5 - half, low)], leaf);
            }
            if name == "christmasTree" {
                tile.dot(0.5, 0.07, 0.06, YELLOW);
                tile.dot(0.4, 0.5, 0.04, RED);
                tile.dot(0.6, 0.68, 0.04, RED);
            }
        }
        "holly" | "poinsettias" | "mapleLeaf" => {
            let leaf = if name == "mapleLeaf" { ORANGE } else { GREEN };
            tile.polygon(&[(0.02, 0.3), (0.3, 0.2), (0.55, 0.5), (0.25, 0.6)], leaf);
            tile.polygon(&[(0.98, 0.3), (0.7, 0.2), (0.45, 0.5), (0.75, 0.6)], leaf);
            for (x, y) in [(0.42, 0.6), (0.58, 0.6), (0.5, 0.74)] {
                tile.dot(x, y, 0.1, RED);
            }
        }
        "whiteFlowers" => tile.flower(6, WHITE, YELLOW, Some((GRAY, 0.03))),
        "flowersDaisies" => tile.flower(8, WHITE, YELLOW, Some((GRAY, 0.02))),
        "flowersRedRose" | "flowersRoses" => tile.flower(5, RED, [0x8C, 0x1E, 0x28], None),
        "flowersPansy" => tile.flower(5, VIOLET, YELLOW, None),
        _ if name.starts_with("flowers") => tile.flower(6, PINK, YELLOW, None),
        "birds" | "birdsFlight" | "bats" | "shorebirdTracks" => {
            let wings = [
                (0.05, 0.4),
                (0.3, 0.3),
                (0.5, 0.55),
                (0.7, 0.3),
                (0.95, 0.4),
            ];
            tile.line(&wings, color, 0.1);
        }
        "creaturesButterfly" => {
            let fill = tile.one_of(&[ORANGE, BLUE]);
            for (x, y, size) in [
                (0.28, 0.35, 0.22),
                (0.72, 0.35, 0.22),
                (0.32, 0.7, 0.16),
                (0.68, 0.7, 0.16),
            ] {
                tile.dot(x, y, size, fill);
            }
            tile.round(0.5, 0.5, 0.05, 0.32, Some([0x30; 3]), None);
        }
        "creaturesFish" => {
            tile.polygon(&[(0.65, 0.5), (0.98, 0.25), (0.98, 0.75)], BLUE);
            tile.round(0.42, 0.5, 0.36, 0.24, Some(BLUE), None);
            tile.dot(0.24, 0.45, 0.05, WHITE);
        }
        "creaturesLadyBug" | "creaturesInsects" => {
            tile.dot(0.5, 0.25, 0.16, [0x30; 3]);
            tile.round(0.5, 0.58, 0.32, 0.34, Some(RED), None);
            tile.line(&[(0.5, 0.25), (0.5, 0.92)], [0x30; 3], 0.04);
            for (x, y) in [(0.36, 0.5), (0.64, 0.5), (0.36, 0.72), (0.64, 0.72)] {
                tile.dot(x, y, 0.06, [0x30; 3]);
            }
        }
        _ if name.starts_with("people") || name == "gingerbreadMan" => {
            let fill = match name {
                "gingerbreadMan" => BROWN,
                _ => tile.one_of(&[BLUE, RED, GREEN]),
            };
            tile.dot(0.5, 0.26, 0.15, fill);
            tile.line(&[(0.5, 0.4), (0.5, 0.68)], fill, 0.16);
            tile.line(&[(0.2, 0.5), (0.8, 0.5)], fill, 0.1);
            tile.line(&[(0.3, 0.94), (0.5, 0.68), (0.7, 0.94)], fill, 0.1);
            if name == "peopleHats" {
                tile.polygon(&[(0.3, 0.16), (0.5, -0.02), (0.7, 0.16)], YELLOW);
            }
        }
        "musicNotes" => {
            tile.round(0.3, 0.8, 0.15, 0.11, Some(color), None);
            tile.round(0.75, 0.72, 0.15, 0.11, Some(color), None);
            let beam = [(0.42, 0.8), (0.42, 0.2), (0.87, 0.12), (0.87, 0.72)];
            tile.line(&beam, color, 0.07);
        }
        "earth1" | "earth2" => {
            tile.dot(0.5, 0.5, 0.42, BLUE);
            tile.round(0.36, 0.4, 0.14, 0.2, Some(GREEN), None);
            tile.round(0.66, 0.6, 0.12, 0.16, Some(GREEN), None);
        }
        "clocks" => {
            tile.round(0.5, 0.5, 0.4, 0.4, Some(WHITE), Some((color, 0.06)));
            tile.line(&[(0.5, 0.22), (0.5, 0.5), (0.7, 0.6)], color, 0.06);
        }
        "packages" | "cakeSlice" => {
            tile.rect(0.12, 0.3, 0.76, 0.6, tile.one_of(&[RED, BLUE, GREEN]));
            tile.rect(0.44, 0.3, 0.12, 0.6, YELLOW);
            tile.round(0.38, 0.22, 0.12, 0.08, None, Some((YELLOW, 0.06)));
            tile.round(0.62, 0.22, 0.12, 0.08, None, Some((YELLOW, 0.06)));
        }
        "pencils" => {
            tile.polygon(&[(0.1, 0.9), (0.2, 0.62), (0.38, 0.8)], BROWN);
            tile.polygon(
                &[(0.2, 0.62), (0.72, 0.1), (0.9, 0.28), (0.38, 0.8)],
                YELLOW,
            );
        }
        // What is left gets an ornament in the color of the border.
        _ => {
            let corner = [(0.5, 0.05), (0.72, 0.5), (0.5, 0.95), (0.28, 0.5)];
            tile.polygon(&corner, color);
            tile.dot(0.1, 0.5, 0.09, color);
            tile.dot(0.9, 0.5, 0.09, color);
        }
    }
}

/// A row of pictures along one side. `at` is the outer edge, and `size` the side of a picture.
#[allow(clippy::too_many_arguments)] // The place of the row and how it is drawn.
pub(crate) fn row(
    ink: &Ink,
    scene: &mut Scene,
    name: &str,
    side: Side,
    (from, to): (f64, f64),
    at: f64,
    size: f64,
    color: Rgb,
) {
    let length = to - from;
    // Pictures of one point on a large page are still only some thousands.
    if size <= 0.0 || length < size / 2.0 || length / size > 20_000.0 {
        return;
    }
    let count = (length / size).round().max(1.0);
    let step = length / count;
    // The rows that change do so after at most sixty pictures.
    let mut tiles: Vec<Rc<Scene>> = Vec::new();
    for index in 0..count as usize {
        let content = match tiles.get(index % 60) {
            Some(tile) => tile.clone(),
            None => {
                let mut tile = Tile {
                    ink,
                    scene: Scene::new(),
                    color,
                    index,
                };
                draw(&mut tile, name);
                tiles.push(Rc::new(tile.scene));
                tiles[index].clone()
            }
        };
        let place = from + index as f64 * step;
        let inner = if matches!(side, Side::Left | Side::Top) {
            at
        } else {
            at - size
        };
        let (x, y, turn) = match side {
            Side::Top => (place, inner, 0.0),
            Side::Bottom => (place, inner, 2.0),
            Side::Left => (inner, place, 3.0),
            Side::Right => (inner, place, 1.0),
        };
        let (along, across) = (step, size);
        let turned = turns(name);
        let matrix = if turned {
            let middle = Matrix::create_translation(-0.5, -0.5)
                * Matrix::create_scale(along, across)
                * Matrix::create_rotation(turn * TAU / 4.0);
            let (width, height) = if matches!(side, Side::Top | Side::Bottom) {
                (along, across)
            } else {
                (across, along)
            };
            middle * Matrix::create_translation(x + width / 2.0, y + height / 2.0)
        } else {
            let (x, y) = if matches!(side, Side::Top | Side::Bottom) {
                (x + (step - size) / 2.0, y)
            } else {
                (x, y + (step - size) / 2.0)
            };
            Matrix::create_scale(size, size) * Matrix::create_translation(x, y)
        };
        scene.transformed(&content, matrix);
    }
}
