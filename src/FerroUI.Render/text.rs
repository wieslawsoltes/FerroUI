//! Standalone text measurement and shaping helpers ([`TextLayoutMetrics`],
//! [`ShapedRun`], and [`measure_and_shape`]) wrapping `IFontManagerImpl` and
//! `ITextShaperImpl` for zero-re-shape glyph-run drawing.

use crate::error::{RenderError, Result};
use crate::renderer::Renderer;
use ferroui_geometry::{Point, Rect};
use ferroui_platform_core::utilities::ReadOnlyMemory;
use ferroui_rendering_contracts::media::text_formatting::TextShaperOptions;
use ferroui_rendering_contracts::media::{FontStretch, FontStyle, FontWeight, GlyphTypeface};
use ferroui_rendering_contracts::IGlyphRunImpl;
use std::fmt;
use std::ops::Deref;
use std::rc::Rc;
use std::sync::Arc;

/// Measured typographic metrics for a single shaped text run in logical DIPs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextLayoutMetrics {
    /// Total horizontal advance width of all shaped glyphs in the run.
    pub advance_width: f64,
    /// Positive distance from baseline to top of ascenders.
    pub ascent: f64,
    /// Positive distance from baseline to bottom of descenders.
    pub descent: f64,
    /// Additional recommended leading gap between consecutive lines.
    pub line_gap: f64,
    /// Recommended line height (`ascent + descent + line_gap`).
    pub line_height: f64,
    /// Recommended baseline Y offset from the top of the line box (`ascent + line_gap * 0.5`).
    pub baseline: f64,
    /// Number of shaped glyphs in the run.
    pub glyph_count: usize,
}

/// Pre-shaped text run pairing typographic [`TextLayoutMetrics`] with a backend
/// [`IGlyphRunImpl`] for zero-re-shape rendering via [`Canvas::draw_glyph_run`](crate::Canvas::draw_glyph_run)
/// or [`Canvas::draw_shaped_run`](crate::Canvas::draw_shaped_run).
#[derive(Clone)]
pub struct ShapedRun {
    /// Measured horizontal and vertical typographic metrics.
    pub metrics: TextLayoutMetrics,
    /// Backend-ready shaped glyph run.
    pub glyph_run: Arc<dyn IGlyphRunImpl>,
    /// Font em size in logical DIPs used to shape this run.
    pub font_size: f64,
    /// Baseline origin baked into [`glyph_run`](Self::glyph_run).
    pub baseline_origin: Point,
}

impl fmt::Debug for ShapedRun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ShapedRun")
            .field("metrics", &self.metrics)
            .field("font_size", &self.font_size)
            .field("baseline_origin", &self.baseline_origin)
            .finish()
    }
}

impl ShapedRun {
    /// Resolves the requested font family/weight/style on `renderer`, shapes `text` once,
    /// and returns both typographic metrics and the ready-to-draw [`IGlyphRunImpl`].
    pub fn measure_and_shape(
        renderer: &Renderer,
        family: Option<&str>,
        size: f64,
        weight: FontWeight,
        style: FontStyle,
        text: &str,
    ) -> Result<Self> {
        Self::measure_and_shape_at(
            renderer,
            family,
            size,
            weight,
            style,
            FontStretch::Normal,
            0.0,
            Point::default(),
            text,
        )
    }

    /// Resolves font, shapes `text` with full typographic parameters and an explicit `baseline_origin`.
    #[allow(clippy::too_many_arguments)]
    pub fn measure_and_shape_at(
        renderer: &Renderer,
        family: Option<&str>,
        size: f64,
        weight: FontWeight,
        style: FontStyle,
        stretch: FontStretch,
        letter_spacing: f64,
        baseline_origin: Point,
        text: &str,
    ) -> Result<Self> {
        let normalized_family = family.filter(|s| !s.is_empty());
        let typeface = renderer.resolve_typeface(normalized_family, style, weight, stretch)?;
        Self::measure_and_shape_with_typeface(renderer, &typeface, size, letter_spacing, baseline_origin, text)
    }

    /// Shapes `text` with an explicitly loaded [`GlyphTypeface`], returning metrics and [`IGlyphRunImpl`].
    pub fn measure_and_shape_with_typeface(
        renderer: &Renderer,
        typeface: &Rc<GlyphTypeface>,
        font_size: f64,
        letter_spacing: f64,
        baseline_origin: Point,
        text: &str,
    ) -> Result<Self> {
        let shaper = renderer.text_shaper().ok_or(RenderError::TextShapingUnavailable)?;
        let _ = typeface.text_shaper_typeface_with(&**shaper);

        let utf16: Vec<u16> = text.encode_utf16().collect();
        let memory = ReadOnlyMemory::new(utf16.into());
        let options = TextShaperOptions::with_all(
            typeface.clone(),
            font_size,
            0,
            None,
            0.0,
            letter_spacing,
            None,
        );
        let shaped = shaper.shape_text(&memory, &options);
        let glyph_infos = shaped.glyph_infos();
        let advance_width: f64 = glyph_infos.iter().map(|g| g.glyph_advance).sum();
        let glyph_count = glyph_infos.len();

        let glyph_run = renderer.render_interface().create_glyph_run(
            typeface,
            font_size,
            &glyph_infos,
            baseline_origin,
        );
        drop(glyph_infos);

        let fm = typeface.metrics();
        let scale = if fm.design_em_height > 0 {
            font_size / f64::from(fm.design_em_height)
        } else {
            0.0
        };
        let ascent = (if fm.ascent < 0 { -fm.ascent } else { fm.ascent }) as f64 * scale;
        let descent = (if fm.descent < 0 { -fm.descent } else { fm.descent }) as f64 * scale;
        let line_gap = fm.line_gap.max(0) as f64 * scale;
        let line_height = (ascent + descent + line_gap).max(font_size);
        let baseline = ascent + line_gap * 0.5;

        let metrics = TextLayoutMetrics {
            advance_width,
            ascent,
            descent,
            line_gap,
            line_height,
            baseline,
            glyph_count,
        };

        Ok(Self { metrics, glyph_run, font_size, baseline_origin })
    }

    /// Returns the measured [`TextLayoutMetrics`].
    #[inline]
    pub fn metrics(&self) -> TextLayoutMetrics {
        self.metrics
    }

    /// Total horizontal advance width in logical DIPs.
    #[inline]
    pub fn advance_width(&self) -> f64 {
        self.metrics.advance_width
    }

    /// Positive distance above the baseline in logical DIPs.
    #[inline]
    pub fn ascent(&self) -> f64 {
        self.metrics.ascent
    }

    /// Positive distance below the baseline in logical DIPs.
    #[inline]
    pub fn descent(&self) -> f64 {
        self.metrics.descent
    }

    /// Recommended line height in logical DIPs.
    #[inline]
    pub fn line_height(&self) -> f64 {
        self.metrics.line_height
    }

    /// Recommended baseline Y offset from the top of the line box.
    #[inline]
    pub fn baseline(&self) -> f64 {
        self.metrics.baseline
    }

    /// Number of shaped glyphs in this run.
    #[inline]
    pub fn glyph_count(&self) -> usize {
        self.metrics.glyph_count
    }

    /// Returns the backend [`IGlyphRunImpl`] for zero-re-shape drawing.
    #[inline]
    pub fn glyph_run(&self) -> &Arc<dyn IGlyphRunImpl> {
        &self.glyph_run
    }

    /// Conservative bounding box reported by the underlying [`IGlyphRunImpl`].
    #[inline]
    pub fn bounds(&self) -> Rect {
        self.glyph_run.bounds()
    }
}

impl Deref for ShapedRun {
    type Target = dyn IGlyphRunImpl;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &*self.glyph_run
    }
}

/// Top-level helper resolving a font, shaping `text`, and returning a [`ShapedRun`] with
/// advance width, ascent, descent, line height, and [`IGlyphRunImpl`].
pub fn measure_and_shape(
    renderer: &Renderer,
    family: Option<&str>,
    size: f64,
    weight: FontWeight,
    style: FontStyle,
    text: &str,
) -> Result<ShapedRun> {
    ShapedRun::measure_and_shape(renderer, family, size, weight, style, text)
}
