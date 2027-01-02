//! Rectangles and lines: grounds, borders, underlines.

use crate::context::Rgb;
use crate::objects::Area;
use crate::units::eighths;
use ferroui_drawingml::color::Rgba;
use ferroui_drawingml::drawing::{solid_brush, Scene};
use ferroui_geometry::{Point, Rect};
use ferroui_rendering_contracts::media::immutable::{ImmutableDashStyle, ImmutablePen};
use ferroui_rendering_contracts::media::{
    GlyphRun, IBrush, IImmutableBrush, IPen, PenLineCap, PenLineJoin,
};
use ferroui_rendering_contracts::platform::{IGeometryImpl, IPlatformRenderInterface};
use ferroui_word_model::{Border, BorderKind, UnderlineKind};
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// Draws lines and rectangles on whole pixels of the device.
pub(crate) struct Ink {
    pub render: Rc<dyn IPlatformRenderInterface>,
    brushes: RefCell<FxHashMap<Rgb, Rc<dyn IImmutableBrush>>>,
    /// Pixels of the device for one of the page; 0 leaves the places as they are.
    pub scale: std::cell::Cell<f64>,
}

/// The direction of a border, and which of its sides is the outer one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

impl Ink {
    pub fn new(render: Rc<dyn IPlatformRenderInterface>) -> Self {
        Self {
            render,
            brushes: RefCell::default(),
            scale: std::cell::Cell::new(0.0),
        }
    }

    pub fn render(&self) -> &dyn IPlatformRenderInterface {
        &*self.render
    }

    pub fn brush(&self, color: Rgb) -> Rc<dyn IImmutableBrush> {
        let make = || {
            solid_brush(Rgba::from_rgb(u32::from_be_bytes([
                0, color[0], color[1], color[2],
            ])))
        };
        self.brushes
            .borrow_mut()
            .entry(color)
            .or_insert_with(make)
            .clone()
    }

    pub fn plain_brush(&self, color: Rgb) -> Rc<dyn IBrush> {
        self.brush(color)
    }

    /// Draws letters that stay where they are. They keep their text, for a PDF document.
    pub fn letters(&self, scene: &mut Scene, glyphs: &Rc<GlyphRun>, color: Rgb) {
        scene.glyph_run(glyphs, self.plain_brush(color), &*self.render);
    }

    /// The nearest edge of a pixel.
    pub fn snap(&self, value: f64) -> f64 {
        match self.scale.get() {
            0.0 => value,
            scale => (value * scale).round() / scale,
        }
    }

    /// A width of whole pixels, at least one.
    fn snap_width(&self, width: f64) -> f64 {
        match self.scale.get() {
            0.0 => width,
            scale => (width * scale).round().max(1.0) / scale,
        }
    }

    pub fn rectangle(&self, scene: &mut Scene, rect: Rect, color: Rgb) {
        if rect.width > 0.0 && rect.height > 0.0 {
            let geometry = self.render.create_rectangle_geometry(rect);
            scene.geometry(&geometry, Some(self.brush(color)), None);
        }
    }

    /// A circle by its middle, with a line of a width or filled.
    pub fn ring(
        &self,
        scene: &mut Scene,
        (x, y): (f64, f64),
        radius: f64,
        line: Option<f64>,
        color: Rgb,
    ) {
        let rect = Rect::new(x - radius, y - radius, 2.0 * radius, 2.0 * radius);
        let geometry = self.render.create_ellipse_geometry(rect);
        let fill = line.is_none().then(|| self.brush(color) as _);
        let pen = line.map(|width| self.pen(color, width, None, false));
        scene.geometry(&geometry, fill, pen);
    }

    /// Fills an area.
    pub fn fill(&self, scene: &mut Scene, area: Area, color: Rgb) {
        let (left, top) = (self.snap(area.left), self.snap(area.top));
        let rect = Rect::new(
            left,
            top,
            self.snap(area.right) - left,
            self.snap(area.bottom) - top,
        );
        self.rectangle(scene, rect, color);
    }

    /// A solid line along an axis whose middle is at `y`.
    pub fn horizontal(
        &self,
        scene: &mut Scene,
        (left, right): (f64, f64),
        y: f64,
        width: f64,
        color: Rgb,
    ) {
        let width = self.snap_width(width);
        let top = self.snap(y - width / 2.0);
        self.rectangle(scene, Rect::new(left, top, right - left, width), color);
    }

    pub fn pen(&self, color: Rgb, width: f64, dashes: Option<&[f64]>, round: bool) -> Rc<dyn IPen> {
        let style = dashes.map(|dashes| Rc::new(ImmutableDashStyle::new(Some(dashes), 0.0)));
        let cap = if round {
            PenLineCap::Round
        } else {
            PenLineCap::Flat
        };
        Rc::new(ImmutablePen::new(
            Some(self.brush(color)),
            width,
            style,
            cap,
            PenLineJoin::Miter,
            10.0,
        ))
    }

    pub fn line(&self, scene: &mut Scene, from: (f64, f64), to: (f64, f64), pen: Rc<dyn IPen>) {
        let geometry = self
            .render
            .create_line_geometry(Point::new(from.0, from.1), Point::new(to.0, to.1));
        scene.geometry(&geometry, None, Some(pen));
    }

    pub fn path(&self, points: &[(f64, f64)], curved: bool) -> Arc<dyn IGeometryImpl> {
        let point = |(x, y): (f64, f64)| Point::new(x, y);
        let mut builder = self.render.create_stream_geometry_builder(None);
        builder.begin_figure(point(points[0]), false);
        if curved {
            for pair in points[1..].as_chunks::<2>().0 {
                builder.quadratic_bezier_to(point(pair[0]), point(pair[1]), true);
            }
        } else {
            points[1..]
                .iter()
                .for_each(|&corner| builder.line_to(point(corner), true));
        }
        builder.end_figure(false);
        let geometry = builder.to_geometry();
        builder.dispose();
        geometry
    }

    /// A wave along an axis.
    #[allow(clippy::too_many_arguments)] // The line and how it is drawn.
    fn wave(
        &self,
        scene: &mut Scene,
        from: f64,
        to: f64,
        y: f64,
        height: f64,
        pen: Rc<dyn IPen>,
        upright: bool,
    ) {
        let step = (height * 1.2).max(0.5);
        let mut points = vec![(from, y)];
        let mut x = from;
        let mut up = true;
        while x < to && points.len() < 20_000 {
            points.push((x + step / 2.0, if up { y - height } else { y + height }));
            x += step;
            points.push((x, y));
            up = !up;
        }
        if upright {
            points
                .iter_mut()
                .for_each(|point| *point = (point.1, point.0));
        }
        let geometry = self.path(&points, true);
        scene.geometry(&geometry, None, Some(pen));
    }

    /// The line under text.
    pub fn underline(
        &self,
        scene: &mut Scene,
        kind: UnderlineKind,
        (left, right): (f64, f64),
        y: f64,
        thickness: f64,
        color: Rgb,
    ) {
        use UnderlineKind::*;
        let heavy = matches!(
            kind,
            Thick
                | DottedHeavy
                | DashedHeavy
                | DashLongHeavy
                | DashDotHeavy
                | DashDotDotHeavy
                | WavyHeavy
        );
        let width = if heavy { thickness * 2.0 } else { thickness };
        let dashes: &[f64] = match kind {
            None => return,
            Single | Words | Thick => {
                return self.horizontal(scene, (left, right), y, width, color)
            }
            Double => {
                let width = self.snap_width(width);
                self.horizontal(scene, (left, right), y - width, width, color);
                return self.horizontal(scene, (left, right), y + width, width, color);
            }
            Wave | WavyHeavy => {
                let pen = self.pen(color, self.snap_width(width), Option::None, false);
                return self.wave(scene, left, right, y, width.max(1.0) * 1.8, pen, false);
            }
            WavyDouble => {
                let pen = self.pen(color, self.snap_width(width), Option::None, false);
                self.wave(
                    scene,
                    left,
                    right,
                    y - width * 1.5,
                    width.max(1.0) * 1.5,
                    pen.clone(),
                    false,
                );
                return self.wave(
                    scene,
                    left,
                    right,
                    y + width * 1.5,
                    width.max(1.0) * 1.5,
                    pen,
                    false,
                );
            }
            Dotted | DottedHeavy => &[1.0, 1.0],
            Dash | DashedHeavy => &[4.0, 2.0],
            DashLong | DashLongHeavy => &[8.0, 3.0],
            DotDash | DashDotHeavy => &[4.0, 2.0, 1.0, 2.0],
            DotDotDash | DashDotDotHeavy => &[4.0, 2.0, 1.0, 2.0, 1.0, 2.0],
        };
        let width = self.snap_width(width);
        let y = self.snap(y - width / 2.0) + width / 2.0;
        self.line(
            scene,
            (left, y),
            (right, y),
            self.pen(color, width, Some(dashes), false),
        );
    }

    /// A border along one side. `at` is its outer edge, and the line goes inwards from there.
    pub fn border(
        &self,
        scene: &mut Scene,
        border: &Border,
        side: Side,
        (from, to): (f64, f64),
        at: f64,
        color: Rgb,
    ) {
        if !border.is_visible() {
            return;
        }
        if let Some(art) = &border.art {
            let size = crate::units::points(f64::from(border.line_width()));
            super::art::row(self, scene, art, side, (from, to), at, size, color);
            return;
        }
        let upright = matches!(side, Side::Left | Side::Right);
        let inwards = if matches!(side, Side::Left | Side::Top) {
            1.0
        } else {
            -1.0
        };
        let size = eighths(border.line_width());
        let eighth = eighths(1);
        // The strips from the outside to the inside: a width and the gap behind it.
        use BorderKind::*;
        let strips: &[(f64, f64)] = match border.kind {
            Double => &[(size, size), (size, 0.0)],
            Triple => &[(size, size), (size, size), (size, 0.0)],
            ThinThickSmallGap => &[(6.0 * eighth, 6.0 * eighth), (size, 0.0)],
            ThickThinSmallGap => &[(size, 6.0 * eighth), (6.0 * eighth, 0.0)],
            ThinThickThinSmallGap => &[
                (6.0 * eighth, 6.0 * eighth),
                (size, 6.0 * eighth),
                (6.0 * eighth, 0.0),
            ],
            ThinThickMediumGap => &[(size / 2.0, size / 2.0), (size, 0.0)],
            ThickThinMediumGap => &[(size, size / 2.0), (size / 2.0, 0.0)],
            ThinThickThinMediumGap => &[
                (size / 2.0, size / 2.0),
                (size, size / 2.0),
                (size / 2.0, 0.0),
            ],
            ThinThickLargeGap => &[(6.0 * eighth, size), (12.0 * eighth, 0.0)],
            ThickThinLargeGap => &[(12.0 * eighth, size), (6.0 * eighth, 0.0)],
            ThinThickThinLargeGap => &[
                (6.0 * eighth, size / 2.0 + 6.0 * eighth),
                (12.0 * eighth, size / 2.0 + 6.0 * eighth),
                (6.0 * eighth, 0.0),
            ],
            _ => &[(size, 0.0)],
        };
        let mut bar = |middle: f64, width: f64, color: Rgb, dashes: Option<&[f64]>| {
            let width = self.snap_width(width);
            let start = self.snap(middle - width / 2.0);
            match dashes {
                Some(dashes) => {
                    let middle = start + width / 2.0;
                    let ends = if upright {
                        ((middle, from), (middle, to))
                    } else {
                        ((from, middle), (to, middle))
                    };
                    self.line(
                        scene,
                        ends.0,
                        ends.1,
                        self.pen(color, width, Some(dashes), false),
                    );
                }
                Option::None => {
                    let (from, to) = (self.snap(from), self.snap(to));
                    let rect = if upright {
                        Rect::new(start, from, width, to - from)
                    } else {
                        Rect::new(from, start, to - from, width)
                    };
                    self.rectangle(scene, rect, color);
                }
            }
        };
        let middle = at + inwards * size / 2.0;
        match border.kind {
            Dotted => bar(middle, size, color, Some(&[1.0, 1.0])),
            Dashed => bar(middle, size, color, Some(&[4.0, 3.0])),
            DashSmallGap => bar(middle, size, color, Some(&[4.0, 1.5])),
            DotDash | DashDotStroked => bar(middle, size, color, Some(&[4.0, 2.0, 1.0, 2.0])),
            DotDotDash => bar(middle, size, color, Some(&[4.0, 2.0, 1.0, 2.0, 1.0, 2.0])),
            Wave | DoubleWave => {
                let pen = self.pen(color, eighths(6), Option::None, false);
                let middle = at + inwards * eighths(10);
                self.wave(scene, from, to, middle, eighths(12), pen.clone(), upright);
                if border.kind == DoubleWave {
                    self.wave(
                        scene,
                        from,
                        to,
                        middle + inwards * eighths(24),
                        eighths(12),
                        pen,
                        upright,
                    );
                }
            }
            ThreeDEmboss | ThreeDEngrave | Outset | Inset => {
                let lit = matches!(side, Side::Left | Side::Top)
                    == matches!(border.kind, ThreeDEmboss | Outset);
                let mix = |to: u8, part: u32| {
                    color
                        .map(|one| ((u32::from(one) * (4 - part) + u32::from(to) * part) / 4) as u8)
                };
                let light = mix(255, 2);
                let dark = mix(0, 1);
                let (outer, inner) = if lit { (light, dark) } else { (dark, light) };
                bar(at + inwards * size / 4.0, size / 2.0, outer, Option::None);
                bar(at + inwards * size * 0.75, size / 2.0, inner, Option::None);
            }
            _ => {
                let mut edge = at;
                for (width, gap) in strips {
                    bar(edge + inwards * width / 2.0, *width, color, Option::None);
                    edge += inwards * (width + gap);
                }
            }
        }
    }

    /// A rectangle around something.
    pub fn frame(&self, scene: &mut Scene, border: &Border, area: Area, color: Rgb) {
        let Area {
            left,
            top,
            right,
            bottom,
        } = area;
        self.border(scene, border, Side::Top, (left, right), top, color);
        self.border(scene, border, Side::Bottom, (left, right), bottom, color);
        self.border(scene, border, Side::Left, (top, bottom), left, color);
        self.border(scene, border, Side::Right, (top, bottom), right, color);
    }
}

/// What text stands on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Ground {
    pub color: Option<Rgb>,
    /// The colour of text that says none, where the shape around it gives one.
    pub text: Option<Rgb>,
}

impl Ground {
    /// The ground with a colour on it.
    pub fn with(self, color: Option<Rgb>) -> Self {
        Self {
            color: color.or(self.color),
            ..self
        }
    }

    /// The automatic colour: black or white, whichever can be read.
    pub fn readable(self) -> Rgb {
        if let Some(text) = self.text {
            return text;
        }
        let is_dark = self.color.is_some_and(|[red, green, blue]| {
            let light = 0.299 * f64::from(red) + 0.587 * f64::from(green) + 0.114 * f64::from(blue);
            light < 64.0
        });
        if is_dark {
            [255, 255, 255]
        } else {
            [0, 0, 0]
        }
    }
}
