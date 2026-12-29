//! Ergonomic [`Paint`], [`BrushSpec`], [`LinearGradient`], [`RadialGradient`],
//! [`ConicGradient`], [`ImageBrush`], [`StrokeStyle`], [`TextStyle`], and
//! [`PathBuilder`] drawing primitives.

use crate::bitmap::Bitmap;
use ferroui_geometry::{Matrix, Point, RelativePoint, RelativeRect, RelativeScalar, RelativeUnit, Size};
use ferroui_graphics_contracts::Color;
use ferroui_rendering_contracts::media::immutable::{
    ImmutableConicGradientBrush, ImmutableDashStyle, ImmutableGradientStop, ImmutableImageBrush,
    ImmutableLinearGradientBrush, ImmutablePen, ImmutableRadialGradientBrush, ImmutableSolidColorBrush,
    ImmutableTransform,
};
use ferroui_rendering_contracts::media::{
    AlignmentX, AlignmentY, BoxShadows, FillRule, FontStretch, FontStyle, FontWeight, GradientSpreadMethod, IBrush,
    IImmutableBrush, IPen, PenLineCap, PenLineJoin, Stretch, SweepDirection, TileMode,
};
use ferroui_rendering_contracts::{IGeometryImpl, IStreamGeometryBuilder};
use std::rc::Rc;
use std::sync::Arc;

/// Immutable pen alias for stroke hit-testing and widening on [`Geometry`](crate::Geometry).
pub type Pen = ImmutablePen;

/// Color stop along a gradient brush (`offset` in `0.0..=1.0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientStop {
    pub offset: f64,
    pub color: Color,
}

impl GradientStop {
    /// Creates a new gradient color stop at `offset` (`0.0..=1.0`).
    #[inline]
    pub const fn new(offset: f64, color: Color) -> Self {
        Self { offset, color }
    }
}

impl From<GradientStop> for ImmutableGradientStop {
    #[inline]
    fn from(stop: GradientStop) -> Self {
        ImmutableGradientStop::new(stop.offset, stop.color)
    }
}

/// Linear gradient specification mapping to [`ImmutableLinearGradientBrush`].
#[derive(Clone, Debug, PartialEq)]
pub struct LinearGradient {
    pub start: RelativePoint,
    pub end: RelativePoint,
    pub stops: Vec<GradientStop>,
    pub spread: GradientSpreadMethod,
    pub opacity: f64,
    pub transform: Option<Matrix>,
}

impl LinearGradient {
    /// Creates a linear gradient between `start` and `end` in relative or absolute coordinates.
    pub fn new(start: RelativePoint, end: RelativePoint, stops: impl Into<Vec<GradientStop>>) -> Self {
        Self {
            start,
            end,
            stops: stops.into(),
            spread: GradientSpreadMethod::Pad,
            opacity: 1.0,
            transform: None,
        }
    }

    /// Creates a linear gradient between two absolute DIP points.
    pub fn from_points(start: Point, end: Point, stops: impl Into<Vec<GradientStop>>) -> Self {
        Self::new(
            RelativePoint::from_point(start, RelativeUnit::Absolute),
            RelativePoint::from_point(end, RelativeUnit::Absolute),
            stops,
        )
    }

    /// Creates a two-stop horizontal linear gradient from left (`0%`) to right (`100%`).
    pub fn horizontal(start_color: Color, end_color: Color) -> Self {
        Self::new(
            RelativePoint::new(0.0, 0.5, RelativeUnit::Relative),
            RelativePoint::new(1.0, 0.5, RelativeUnit::Relative),
            vec![GradientStop::new(0.0, start_color), GradientStop::new(1.0, end_color)],
        )
    }

    /// Creates a two-stop vertical linear gradient from top (`0%`) to bottom (`100%`).
    pub fn vertical(start_color: Color, end_color: Color) -> Self {
        Self::new(
            RelativePoint::new(0.5, 0.0, RelativeUnit::Relative),
            RelativePoint::new(0.5, 1.0, RelativeUnit::Relative),
            vec![GradientStop::new(0.0, start_color), GradientStop::new(1.0, end_color)],
        )
    }

    pub fn with_spread(mut self, spread: GradientSpreadMethod) -> Self {
        self.spread = spread;
        self
    }

    pub fn with_opacity(mut self, opacity: f64) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    pub fn with_transform(mut self, transform: Matrix) -> Self {
        self.transform = Some(transform);
        self
    }

    /// Converts this gradient into a Layer 2 [`ImmutableLinearGradientBrush`].
    pub fn to_immutable(&self) -> ImmutableLinearGradientBrush {
        let stops: Vec<ImmutableGradientStop> = self.stops.iter().copied().map(Into::into).collect();
        let transform = self.transform.map(|m| Rc::new(ImmutableTransform::new(m)));
        ImmutableLinearGradientBrush::new(
            &stops,
            self.opacity,
            transform,
            None,
            self.spread,
            Some(self.start),
            Some(self.end),
            None,
        )
    }
}

/// Radial gradient specification mapping to [`ImmutableRadialGradientBrush`].
#[derive(Clone, Debug, PartialEq)]
pub struct RadialGradient {
    pub center: RelativePoint,
    pub origin: RelativePoint,
    pub radius_x: RelativeScalar,
    pub radius_y: RelativeScalar,
    pub stops: Vec<GradientStop>,
    pub spread: GradientSpreadMethod,
    pub opacity: f64,
    pub transform: Option<Matrix>,
}

impl RadialGradient {
    /// Creates a radial gradient centered at `center` with explicit `radius_x` and `radius_y`.
    pub fn new(
        center: RelativePoint,
        radius_x: RelativeScalar,
        radius_y: RelativeScalar,
        stops: impl Into<Vec<GradientStop>>,
    ) -> Self {
        Self {
            center,
            origin: center,
            radius_x,
            radius_y,
            stops: stops.into(),
            spread: GradientSpreadMethod::Pad,
            opacity: 1.0,
            transform: None,
        }
    }

    /// Creates a circular radial gradient using absolute DIP `center` and `radius`.
    pub fn from_circle(center: Point, radius: f64, stops: impl Into<Vec<GradientStop>>) -> Self {
        let r = RelativeScalar::new(radius, RelativeUnit::Absolute);
        Self::new(RelativePoint::from_point(center, RelativeUnit::Absolute), r, r, stops)
    }

    pub fn with_origin(mut self, origin: RelativePoint) -> Self {
        self.origin = origin;
        self
    }

    pub fn with_spread(mut self, spread: GradientSpreadMethod) -> Self {
        self.spread = spread;
        self
    }

    pub fn with_opacity(mut self, opacity: f64) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    pub fn with_transform(mut self, transform: Matrix) -> Self {
        self.transform = Some(transform);
        self
    }

    /// Converts this gradient into a Layer 2 [`ImmutableRadialGradientBrush`].
    pub fn to_immutable(&self) -> ImmutableRadialGradientBrush {
        let stops: Vec<ImmutableGradientStop> = self.stops.iter().copied().map(Into::into).collect();
        let transform = self.transform.map(|m| Rc::new(ImmutableTransform::new(m)));
        ImmutableRadialGradientBrush::new(
            &stops,
            self.opacity,
            transform,
            None,
            self.spread,
            Some(self.center),
            Some(self.origin),
            Some(self.radius_x),
            Some(self.radius_y),
            None,
        )
    }
}

/// Conic (sweep) gradient specification mapping to [`ImmutableConicGradientBrush`].
#[derive(Clone, Debug, PartialEq)]
pub struct ConicGradient {
    pub center: RelativePoint,
    /// Starting sweep angle in degrees.
    pub angle: f64,
    pub stops: Vec<GradientStop>,
    pub spread: GradientSpreadMethod,
    pub opacity: f64,
    pub transform: Option<Matrix>,
}

impl ConicGradient {
    /// Creates a conic gradient sweeping clockwise around `center` starting at `angle` degrees.
    pub fn new(center: RelativePoint, angle: f64, stops: impl Into<Vec<GradientStop>>) -> Self {
        Self {
            center,
            angle,
            stops: stops.into(),
            spread: GradientSpreadMethod::Pad,
            opacity: 1.0,
            transform: None,
        }
    }

    /// Creates a conic gradient centered at an absolute DIP `center` point.
    pub fn from_point(center: Point, angle: f64, stops: impl Into<Vec<GradientStop>>) -> Self {
        Self::new(RelativePoint::from_point(center, RelativeUnit::Absolute), angle, stops)
    }

    pub fn with_spread(mut self, spread: GradientSpreadMethod) -> Self {
        self.spread = spread;
        self
    }

    pub fn with_opacity(mut self, opacity: f64) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    pub fn with_transform(mut self, transform: Matrix) -> Self {
        self.transform = Some(transform);
        self
    }

    /// Converts this gradient into a Layer 2 [`ImmutableConicGradientBrush`].
    pub fn to_immutable(&self) -> ImmutableConicGradientBrush {
        let stops: Vec<ImmutableGradientStop> = self.stops.iter().copied().map(Into::into).collect();
        let transform = self.transform.map(|m| Rc::new(ImmutableTransform::new(m)));
        ImmutableConicGradientBrush::new(
            &stops,
            self.opacity,
            transform,
            None,
            self.spread,
            Some(self.center),
            self.angle,
            None,
        )
    }
}

/// Image pattern brush specification mapping to [`ImmutableImageBrush`].
#[derive(Clone, Debug)]
pub struct ImageBrush {
    pub bitmap: Bitmap,
    pub stretch: Stretch,
    pub tile_mode: TileMode,
    pub alignment_x: AlignmentX,
    pub alignment_y: AlignmentY,
    pub source_rect: Option<RelativeRect>,
    pub destination_rect: Option<RelativeRect>,
    pub opacity: f64,
    pub transform: Option<Matrix>,
}

impl ImageBrush {
    /// Creates an image brush centered and uniformly stretched with no tiling.
    pub fn new(bitmap: Bitmap) -> Self {
        Self {
            bitmap,
            stretch: Stretch::Uniform,
            tile_mode: TileMode::None,
            alignment_x: AlignmentX::Center,
            alignment_y: AlignmentY::Center,
            source_rect: None,
            destination_rect: None,
            opacity: 1.0,
            transform: None,
        }
    }

    pub fn with_stretch(mut self, stretch: Stretch) -> Self {
        self.stretch = stretch;
        self
    }

    pub fn with_tile_mode(mut self, tile_mode: TileMode) -> Self {
        self.tile_mode = tile_mode;
        self
    }

    pub fn with_alignment(mut self, x: AlignmentX, y: AlignmentY) -> Self {
        self.alignment_x = x;
        self.alignment_y = y;
        self
    }

    pub fn with_source_rect(mut self, rect: RelativeRect) -> Self {
        self.source_rect = Some(rect);
        self
    }

    pub fn with_destination_rect(mut self, rect: RelativeRect) -> Self {
        self.destination_rect = Some(rect);
        self
    }

    pub fn with_opacity(mut self, opacity: f64) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    pub fn with_transform(mut self, transform: Matrix) -> Self {
        self.transform = Some(transform);
        self
    }

    /// Converts this specification into a Layer 2 [`ImmutableImageBrush`].
    pub fn to_immutable(&self) -> ImmutableImageBrush {
        let transform = self.transform.map(|m| Rc::new(ImmutableTransform::new(m)));
        ImmutableImageBrush::new(
            Some(Rc::new(self.bitmap.to_contract_bitmap())),
            self.alignment_x,
            self.alignment_y,
            self.destination_rect,
            self.opacity,
            transform,
            RelativePoint::default(),
            self.source_rect,
            self.stretch,
            self.tile_mode,
            None,
        )
    }
}

/// High-level brush specification covering solid colors, linear/radial/conic gradients, and images.
#[derive(Clone, Debug)]
pub enum BrushSpec {
    Solid(Color),
    LinearGradient(LinearGradient),
    RadialGradient(RadialGradient),
    ConicGradient(ConicGradient),
    Image(ImageBrush),
}

impl BrushSpec {
    #[inline]
    pub const fn solid(color: Color) -> Self {
        Self::Solid(color)
    }

    #[inline]
    pub const fn linear_gradient(gradient: LinearGradient) -> Self {
        Self::LinearGradient(gradient)
    }

    #[inline]
    pub const fn radial_gradient(gradient: RadialGradient) -> Self {
        Self::RadialGradient(gradient)
    }

    #[inline]
    pub const fn conic_gradient(gradient: ConicGradient) -> Self {
        Self::ConicGradient(gradient)
    }

    #[inline]
    pub const fn image(brush: ImageBrush) -> Self {
        Self::Image(brush)
    }

    /// Materializes this specification as a Layer 2 immutable brush ([`IImmutableBrush`]).
    pub fn to_immutable_brush(&self) -> Rc<dyn IImmutableBrush> {
        match self {
            Self::Solid(color) => Rc::new(ImmutableSolidColorBrush::new(*color)),
            Self::LinearGradient(g) => Rc::new(g.to_immutable()),
            Self::RadialGradient(g) => Rc::new(g.to_immutable()),
            Self::ConicGradient(g) => Rc::new(g.to_immutable()),
            Self::Image(img) => Rc::new(img.to_immutable()),
        }
    }

    /// Materializes this specification as a Layer 2 [`IBrush`].
    pub fn to_brush(&self) -> Rc<dyn IBrush> {
        self.to_immutable_brush() as Rc<dyn IBrush>
    }
}

impl From<Color> for BrushSpec {
    fn from(color: Color) -> Self {
        Self::Solid(color)
    }
}

impl From<LinearGradient> for BrushSpec {
    fn from(gradient: LinearGradient) -> Self {
        Self::LinearGradient(gradient)
    }
}

impl From<RadialGradient> for BrushSpec {
    fn from(gradient: RadialGradient) -> Self {
        Self::RadialGradient(gradient)
    }
}

impl From<ConicGradient> for BrushSpec {
    fn from(gradient: ConicGradient) -> Self {
        Self::ConicGradient(gradient)
    }
}

impl From<ImageBrush> for BrushSpec {
    fn from(brush: ImageBrush) -> Self {
        Self::Image(brush)
    }
}

/// Complete stroke styling parameters mapping cleanly to [`ImmutablePen`] and [`ImmutableDashStyle`].
#[derive(Clone, Debug, PartialEq)]
pub struct StrokeStyle {
    pub width: f64,
    pub line_cap: PenLineCap,
    pub line_join: PenLineJoin,
    pub miter_limit: f64,
    pub dashes: Option<Vec<f64>>,
    pub dash_offset: f64,
}

impl Default for StrokeStyle {
    fn default() -> Self {
        Self {
            width: 1.0,
            line_cap: PenLineCap::Flat,
            line_join: PenLineJoin::Miter,
            miter_limit: 10.0,
            dashes: None,
            dash_offset: 0.0,
        }
    }
}

impl StrokeStyle {
    /// Creates a new `StrokeStyle` with logical stroke `width` and default caps/joins.
    pub fn new(width: f64) -> Self {
        Self { width, ..Self::default() }
    }

    pub fn with_line_cap(mut self, cap: PenLineCap) -> Self {
        self.line_cap = cap;
        self
    }

    pub fn with_line_join(mut self, join: PenLineJoin) -> Self {
        self.line_join = join;
        self
    }

    pub fn with_miter_limit(mut self, limit: f64) -> Self {
        self.miter_limit = limit;
        self
    }

    pub fn with_dashes(mut self, dashes: impl Into<Vec<f64>>, offset: f64) -> Self {
        self.dashes = Some(dashes.into());
        self.dash_offset = offset;
        self
    }

    /// Converts this stroke style + optional immutable brush into an [`ImmutablePen`].
    pub fn to_pen(&self, brush: Option<Rc<dyn IImmutableBrush>>) -> ImmutablePen {
        let dash_style = self
            .dashes
            .as_deref()
            .map(|d| Rc::new(ImmutableDashStyle::new(Some(d), self.dash_offset)));
        ImmutablePen::new(brush, self.width, dash_style, self.line_cap, self.line_join, self.miter_limit)
    }

    /// Converts this stroke style with a solid `color` into an [`ImmutablePen`].
    pub fn to_solid_pen(&self, color: Color) -> ImmutablePen {
        self.to_pen(Some(Rc::new(ImmutableSolidColorBrush::new(color))))
    }
}

/// Fill, stroke, and shadow styling applied by [`Canvas`](crate::Canvas) draw calls.
#[derive(Clone, Default)]
pub struct Paint {
    fill: Option<Rc<dyn IBrush>>,
    stroke_brush: Option<Rc<dyn IImmutableBrush>>,
    stroke_width: f64,
    line_cap: PenLineCap,
    line_join: PenLineJoin,
    miter_limit: f64,
    dashes: Option<Rc<ImmutableDashStyle>>,
    box_shadows: BoxShadows,
}

impl Paint {
    /// Creates an empty paint with neither fill nor stroke.
    pub fn new() -> Self {
        Self {
            fill: None,
            stroke_brush: None,
            stroke_width: 1.0,
            line_cap: PenLineCap::Flat,
            line_join: PenLineJoin::Miter,
            miter_limit: 10.0,
            dashes: None,
            box_shadows: BoxShadows::default(),
        }
    }

    /// Creates a solid-color fill paint.
    pub fn fill(color: Color) -> Self {
        Self::new().with_fill(color)
    }

    /// Creates a solid RGB fill paint (`alpha = 255`).
    pub fn fill_rgb(r: u8, g: u8, b: u8) -> Self {
        Self::fill(Color::from_rgb(r, g, b))
    }

    /// Creates a solid RGBA fill paint.
    pub fn fill_rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self::fill(Color::from_argb(a, r, g, b))
    }

    /// Creates a fill paint from a [`BrushSpec`] (solid, linear/radial/conic gradient, or image).
    pub fn from_brush_spec(spec: impl Into<BrushSpec>) -> Self {
        Self::new().with_fill_spec(spec)
    }

    /// Creates a linear-gradient fill paint.
    pub fn linear_gradient(gradient: LinearGradient) -> Self {
        Self::from_brush_spec(BrushSpec::LinearGradient(gradient))
    }

    /// Creates a radial-gradient fill paint.
    pub fn radial_gradient(gradient: RadialGradient) -> Self {
        Self::from_brush_spec(BrushSpec::RadialGradient(gradient))
    }

    /// Creates a conic-gradient fill paint.
    pub fn conic_gradient(gradient: ConicGradient) -> Self {
        Self::from_brush_spec(BrushSpec::ConicGradient(gradient))
    }

    /// Creates an image-brush fill paint.
    pub fn image(brush: ImageBrush) -> Self {
        Self::from_brush_spec(BrushSpec::Image(brush))
    }

    /// Creates a fill paint from any [`IBrush`] (solid, linear/radial/conic gradient, image).
    pub fn brush(brush: Rc<dyn IBrush>) -> Self {
        let mut p = Self::new();
        p.fill = Some(brush);
        p
    }

    /// Creates a solid-color stroke paint with the specified logical `width`.
    pub fn stroke(color: Color, width: f64) -> Self {
        Self::new().with_stroke(color, width)
    }

    /// Creates a solid RGB stroke paint with the specified logical `width`.
    pub fn stroke_rgb(r: u8, g: u8, b: u8, width: f64) -> Self {
        Self::stroke(Color::from_rgb(r, g, b), width)
    }

    /// Creates a stroke paint from any [`BrushSpec`] and [`StrokeStyle`].
    pub fn stroke_with_style(brush: impl Into<BrushSpec>, style: StrokeStyle) -> Self {
        let width = style.width;
        Self::new().with_stroke_spec(brush, width).with_stroke_style(style)
    }

    pub fn with_fill(mut self, color: Color) -> Self {
        self.fill = Some(Rc::new(ImmutableSolidColorBrush::new(color)));
        self
    }

    pub fn with_fill_spec(mut self, spec: impl Into<BrushSpec>) -> Self {
        self.fill = Some(spec.into().to_brush());
        self
    }

    pub fn with_linear_gradient(self, gradient: LinearGradient) -> Self {
        self.with_fill_spec(BrushSpec::LinearGradient(gradient))
    }

    pub fn with_radial_gradient(self, gradient: RadialGradient) -> Self {
        self.with_fill_spec(BrushSpec::RadialGradient(gradient))
    }

    pub fn with_conic_gradient(self, gradient: ConicGradient) -> Self {
        self.with_fill_spec(BrushSpec::ConicGradient(gradient))
    }

    pub fn with_image_brush(self, brush: ImageBrush) -> Self {
        self.with_fill_spec(BrushSpec::Image(brush))
    }

    pub fn with_fill_brush(mut self, brush: Rc<dyn IBrush>) -> Self {
        self.fill = Some(brush);
        self
    }

    pub fn with_stroke(mut self, color: Color, width: f64) -> Self {
        self.stroke_brush = Some(Rc::new(ImmutableSolidColorBrush::new(color)));
        self.stroke_width = width;
        self
    }

    pub fn with_stroke_spec(mut self, spec: impl Into<BrushSpec>, width: f64) -> Self {
        self.stroke_brush = Some(spec.into().to_immutable_brush());
        self.stroke_width = width;
        self
    }

    pub fn with_stroke_brush(mut self, brush: Rc<dyn IImmutableBrush>, width: f64) -> Self {
        self.stroke_brush = Some(brush);
        self.stroke_width = width;
        self
    }

    /// Applies width, line cap, line join, miter limit, and dash array/offset from `style`.
    pub fn with_stroke_style(mut self, style: StrokeStyle) -> Self {
        self.stroke_width = style.width;
        self.line_cap = style.line_cap;
        self.line_join = style.line_join;
        self.miter_limit = style.miter_limit;
        self.dashes = style
            .dashes
            .as_deref()
            .map(|d| Rc::new(ImmutableDashStyle::new(Some(d), style.dash_offset)));
        self
    }

    pub fn with_line_cap(mut self, cap: PenLineCap) -> Self {
        self.line_cap = cap;
        self
    }

    pub fn with_line_join(mut self, join: PenLineJoin) -> Self {
        self.line_join = join;
        self
    }

    pub fn with_miter_limit(mut self, limit: f64) -> Self {
        self.miter_limit = limit;
        self
    }

    pub fn with_dashes(mut self, dashes: &[f64], offset: f64) -> Self {
        self.dashes = Some(Rc::new(ImmutableDashStyle::new(Some(dashes), offset)));
        self
    }

    pub fn with_box_shadows(mut self, shadows: BoxShadows) -> Self {
        self.box_shadows = shadows;
        self
    }

    /// Materializes this paint's stroke settings into a Layer 2 [`ImmutablePen`], if a stroke brush is set.
    pub fn to_pen(&self) -> Option<ImmutablePen> {
        self.build_pen()
    }

    pub(crate) fn fill_brush(&self) -> Option<&dyn IBrush> {
        self.fill.as_deref()
    }

    pub(crate) fn build_pen(&self) -> Option<ImmutablePen> {
        let brush = self.stroke_brush.clone()?;
        Some(ImmutablePen::new(
            Some(brush),
            self.stroke_width,
            self.dashes.clone(),
            self.line_cap,
            self.line_join,
            self.miter_limit,
        ))
    }

    pub(crate) fn box_shadows(&self) -> &BoxShadows {
        &self.box_shadows
    }
}

/// Ensures an owned [`ImmutablePen`] can be passed as `Option<&dyn IPen>`.
pub(crate) fn pen_ref(pen: &Option<ImmutablePen>) -> Option<&dyn IPen> {
    pen.as_ref().map(|p| p as &dyn IPen)
}

/// Styling options for standalone text shaping and rendering on [`Canvas`](crate::Canvas).
#[derive(Clone, Debug)]
pub struct TextStyle {
    /// Font family name (`None` selects the platform default UI font).
    pub font_family: Option<String>,
    /// Font size in logical DIPs (default `16.0`).
    pub font_size: f64,
    pub weight: FontWeight,
    pub style: FontStyle,
    pub stretch: FontStretch,
    pub color: Color,
    pub letter_spacing: f64,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font_family: None,
            font_size: 16.0,
            weight: FontWeight::Normal,
            style: FontStyle::Normal,
            stretch: FontStretch::Normal,
            color: Color::from_rgb(0xFF, 0xFF, 0xFF),
            letter_spacing: 0.0,
        }
    }
}

impl TextStyle {
    pub fn new(font_size: f64, color: Color) -> Self {
        Self { font_size, color, ..Self::default() }
    }

    pub fn with_family(mut self, family: impl Into<String>) -> Self {
        self.font_family = Some(family.into());
        self
    }

    pub fn with_weight(mut self, weight: FontWeight) -> Self {
        self.weight = weight;
        self
    }

    pub fn with_style(mut self, style: FontStyle) -> Self {
        self.style = style;
        self
    }

    pub fn with_stretch(mut self, stretch: FontStretch) -> Self {
        self.stretch = stretch;
        self
    }

    pub fn with_letter_spacing(mut self, spacing: f64) -> Self {
        self.letter_spacing = spacing;
        self
    }
}

/// Fluent vector path builder backed by [`IStreamGeometryBuilder`].
pub struct PathBuilder {
    inner: Box<dyn IStreamGeometryBuilder>,
    in_figure: bool,
}

impl PathBuilder {
    pub(crate) fn new(inner: Box<dyn IStreamGeometryBuilder>) -> Self {
        Self { inner, in_figure: false }
    }

    /// Sets the winding fill rule (`EvenOdd` or `NonZero`).
    pub fn fill_rule(&mut self, rule: FillRule) -> &mut Self {
        self.inner.set_fill_rule(rule);
        self
    }

    /// Starts a new sub-path at `point` (closing any previously open sub-path without connecting).
    pub fn move_to(&mut self, point: Point) -> &mut Self {
        if self.in_figure {
            self.inner.end_figure(false);
        }
        self.inner.begin_figure(point, true);
        self.in_figure = true;
        self
    }

    /// Appends a straight line segment to `point`.
    pub fn line_to(&mut self, point: Point) -> &mut Self {
        if !self.in_figure {
            return self.move_to(point);
        }
        self.inner.line_to(point, true);
        self
    }

    /// Appends a cubic Bézier curve segment.
    pub fn cubic_to(&mut self, cp1: Point, cp2: Point, end: Point) -> &mut Self {
        if !self.in_figure {
            self.move_to(cp1);
        }
        self.inner.cubic_bezier_to(cp1, cp2, end, true);
        self
    }

    /// Appends a quadratic Bézier curve segment.
    pub fn quadratic_to(&mut self, cp: Point, end: Point) -> &mut Self {
        if !self.in_figure {
            self.move_to(cp);
        }
        self.inner.quadratic_bezier_to(cp, end, true);
        self
    }

    /// Appends an elliptical arc segment.
    pub fn arc_to(
        &mut self,
        point: Point,
        radii: Size,
        rotation_degrees: f64,
        is_large_arc: bool,
        sweep: SweepDirection,
    ) -> &mut Self {
        if !self.in_figure {
            self.move_to(point);
        }
        self.inner
            .arc_to(point, radii, rotation_degrees, is_large_arc, sweep, true);
        self
    }

    /// Closes the active sub-path back to its starting point.
    pub fn close(&mut self) -> &mut Self {
        if self.in_figure {
            self.inner.end_figure(true);
            self.in_figure = false;
        }
        self
    }

    /// Finalizes the path into an immutable [`IGeometryImpl`].
    pub fn finish(mut self) -> Arc<dyn IGeometryImpl> {
        if self.in_figure {
            self.inner.end_figure(false);
            self.in_figure = false;
        }
        let geom = self.inner.to_geometry();
        self.inner.dispose();
        geom
    }
}
