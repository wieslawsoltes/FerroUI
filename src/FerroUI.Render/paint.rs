//! Ergonomic [`Paint`], [`TextStyle`], and [`PathBuilder`] drawing primitives.

use ferroui_geometry::{Point, Size};
use ferroui_graphics_contracts::Color;
use ferroui_rendering_contracts::media::immutable::{ImmutableDashStyle, ImmutablePen, ImmutableSolidColorBrush};
use ferroui_rendering_contracts::media::{
    BoxShadows, FillRule, FontStretch, FontStyle, FontWeight, IBrush, IImmutableBrush, IPen, PenLineCap, PenLineJoin,
    SweepDirection,
};
use ferroui_rendering_contracts::{IGeometryImpl, IStreamGeometryBuilder};
use std::rc::Rc;
use std::sync::Arc;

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

    pub fn with_fill(mut self, color: Color) -> Self {
        self.fill = Some(Rc::new(ImmutableSolidColorBrush::new(color)));
        self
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

    pub fn with_stroke_brush(mut self, brush: Rc<dyn IImmutableBrush>, width: f64) -> Self {
        self.stroke_brush = Some(brush);
        self.stroke_width = width;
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
