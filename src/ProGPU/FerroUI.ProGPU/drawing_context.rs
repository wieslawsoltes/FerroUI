//! The drawing context (docs/porting/progpu-backend.md, section 2.3): the drawing calls of the
//! base library recorded into a retained scene of the engine.
//!
//! - The transform and the clips are draw states: an axis-aligned rectangle clip under an
//!   axis-aligned transform is the state's clip rectangle; a rounded or geometry clip is the
//!   state's mask (coverage per draw, no layer); a second mask nests as a layer.
//! - Rectangles, rounded rectangles with one radius, ellipses and their strokes are analytic
//!   primitives (batched by the engine); a box shadow is the engine's analytic shadow, clipped
//!   out of its element by a difference mask when the element is not opaque.
//! - Geometries fill their canonical segments; their strokes fill the engine's widening of the
//!   pen (computed once per geometry and pen).
//! - Group opacity, layers and compositing blend modes are layers of the scene; an opacity mask
//!   of a solid or gradient brush is the engine's brush mask of a layer (#442).
//! - Blurs and drop shadows are the group effects of a layer. The other effects (colour
//!   matrices, convolutions, multiplies, lighting, pixel operations, shader effects: #458) record
//!   their content into a scene of its own over the device pixels of their area, render it into
//!   a texture, run the engine's pass of the effect into another and draw that where the content
//!   was: the frames of the effects, at the end of this file. Everything is drawn by the GPU.

use crate::bitmap::ProGpuBitmap;
use crate::device::ProGpuEngine;
use crate::geometry::{path_data_of, transformed_source_of, AnalyticRoundedBorder, AnalyticShape, PathData};
use crate::glyph_run::{Placement, ProGpuGlyphRun};
use crate::gpu::{Gpu, GpuTexture, Recording, SampledTexture};
#[cfg(any(not(target_os = "emscripten"), test))]
use crate::groups::{FragmentKey, GroupContent, GroupFrame, Piece, ProGpuFragment};
use crate::groups::IdHasher;
use crate::layer::ProGpuLayer;
use crate::notes;
use crate::scene::{SceneBuildError, SceneBuilder, NO_INDEX};
use ferroui_rendering_contracts::media::imaging::{BitmapBlendingMode, BitmapInterpolationMode};
use ferroui_rendering_contracts::media::{BoxShadows, Color, EdgeMode, GeometryCombineMode, GradientSpreadMethod, IBrush, IPen, PenLineJoin, RenderOptions, TextHintingMode, TextOptions, TextRenderingMode};
use ferroui_rendering_contracts::media::effects::{IEffect, ImmutableBlurEffect, ImmutableCustomEffect};
use ferroui_rendering_contracts::media::immutable::ImmutableSolidColorBrush;
use ferroui_rendering_contracts::media::liquid_glass_material::{LiquidGlassMaterial, LiquidGlassShape};
use ferroui_rendering_contracts::media::{
    AcrylicBackgroundSource, ColorMatrix, ColorMatrixAlphaMode, ConvolveMatrix, IExperimentalAcrylicMaterial,
    ImmutableLuminanceToAlphaEffect, TileMode,
};
use ferroui_rendering_contracts::platform::{
    AlphaFormat, EffectRasterRegion, IBitmapImpl, IDrawingContextImpl,
    IDrawingContextImplWithEffectGraph, IDrawingContextImplWithEffects,
    IDrawingContextImplWithLayerEffects, IDrawingContextImplWithScene3D, IDrawingContextLayerImpl,
    IDrawingContextWithAcrylicLikeSupport, IGeometryImpl, IGlyphRunImpl,
    IPlatformRenderInterfaceRegion, LightingParameters, MultiplyLayerFactors, PixelFormat,
    PixelOperation, RenderTargetSceneInfo,
};
#[cfg(any(not(target_os = "emscripten"), test))]
use ferroui_rendering_contracts::platform::{IDrawingContextImplWithFragments, IDrawingFragment};
use ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::{
    CompiledWgslEffectGraph, WgslPixelFormat,
};
use ferroui_rendering_contracts::rendering::composition::frames::{FrameLease, FrameRegion, FrameRotation};
use ferroui_rendering_contracts::rendering::composition::CompositionTransparencyLevel;
use ferroui_rendering_contracts::rendering::composition::server::LIGHT_MAP_MAX_SCALE;
use ferroui_rendering_contracts::rendering::scene3d::Scene3DFrame;
use ferroui_rendering_contracts::{Matrix, PixelSize, Point, Rect, RoundedRect, Vector};
use progpu_native_sys::progpu::*;
use std::any::{Any, TypeId};
use std::cell::Cell;
use std::collections::HashMap;
use std::hash::BuildHasherDefault;
use std::rc::Rc;

#[path = "tile_brush.rs"]
mod tile_brush;
#[path = "lcd_text.rs"]
mod lcd_text;
use tile_brush::{address_modes, is_tile_brush, positive_start};

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<IdHasher>>;

/// Single-slot MRU cache backed by `FastMap` so consecutive same-key lookups avoid hashing.
struct MruMap<K: Copy + Eq + std::hash::Hash, V: Copy> {
    last: Option<(K, V)>,
    map: FastMap<K, V>,
}

impl<K: Copy + Eq + std::hash::Hash, V: Copy> Default for MruMap<K, V> {
    fn default() -> Self {
        Self { last: None, map: FastMap::default() }
    }
}

impl<K: Copy + Eq + std::hash::Hash, V: Copy> MruMap<K, V> {
    #[inline]
    fn get(&mut self, key: &K) -> Option<V> {
        if let Some((last_k, last_v)) = self.last {
            if last_k == *key {
                return Some(last_v);
            }
        }
        let &v = self.map.get(key)?;
        self.last = Some((*key, v));
        Some(v)
    }

    #[inline]
    fn insert(&mut self, key: K, value: V) {
        self.last = Some((key, value));
        self.map.insert(key, value);
    }

    #[cfg(any(not(target_os = "emscripten"), test))]
    #[inline]
    fn clear(&mut self) {
        self.last = None;
        self.map.clear();
    }
}

#[inline]
fn rects_intersect(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

/// Sentinel `current.mask` indicating that `self.analytic` holds one or more analytic clip masks
/// that have not yet been serialized into the scene stream. Materialized lazily only if a draw
/// actually crosses the clip boundary (i.e. `!analytic_clips_strictly_contain(bounds)`).
const PENDING_ANALYTIC_MASK: u32 = NO_INDEX - 1;

/// The coverage sampling of path fills and clips: an 8x8 grid per pixel (the engine accepts 1, 4
/// or 8), giving 64 coverage levels for smooth vector silhouettes.
const PATH_SAMPLE_GRID: u32 = 8;

/// The coverage transfers of greyscale text (`progpu_native_scene_text_style::coverage_transfer`)
/// by the lightness of its colour, darkest first: alpha = 1 - (1 - coverage)^e with e = 0.5 +
/// (value - 14) / 32.
///
/// On macOS, the four-step curve matches CoreText's sRGB pre-blend measured against Skia CPU
/// (docs/porting/progpu-backend.md). On browser (`emscripten`), Linux, Windows, and Android,
/// the eight-step curve matches Chromium/Skia FreeType (`contrast = 0.2, gamma = 1.2`) across
/// light and dark themes within <0.7% ink, eliminating dark-theme stroke bloat.
#[cfg(target_os = "macos")]
const TEXT_COVERAGE_TRANSFERS: [u32; 4] = [28, 35, 45, 56];
#[cfg(not(target_os = "macos"))]
const TEXT_COVERAGE_TRANSFERS: [u32; 8] = [28, 30, 31, 32, 32, 33, 34, 36];
/// The identity transfer has exponent 1, encoded as 14 + (1 - 0.5) * 32.
const LINEAR_TEXT_COVERAGE_TRANSFER: u32 = 30;

/// The coverage transfer of greyscale text of a colour.
pub(crate) fn text_coverage_transfer(color: progpu_native_color) -> u32 {
    #[cfg(target_os = "macos")]
    {
        let lightness = (0.25 * color.r + 0.75 * color.g).clamp(0.0, 1.0) * 255.0;
        TEXT_COVERAGE_TRANSFERS[((lightness as u32) >> 6).min(3) as usize]
    }
    #[cfg(not(target_os = "macos"))]
    {
        let luma = (0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b).clamp(0.0, 1.0) * 255.0;
        TEXT_COVERAGE_TRANSFERS[((luma as u32) >> 5).min(7) as usize]
    }
}

/// Mipmap steps per doubling of `pixels_per_em` for non-snapped/zoomed `Placement::Free` text:
/// two steps per octave (`sqrt(2)` spacing, rounded up via `ceil` so texels are always 1.0x..1.41x
/// supersampled and shared across all font sizes in the glyph atlas).
const FREE_MIP_STEPS_PER_OCTAVE: f64 = 2.0;

/// Minimum and maximum quantized `pixels_per_em` for `Placement::Free` text.
const FREE_MIN_RASTER_EM_PX: f64 = 4.0;
const FREE_MAX_RASTER_EM_PX: f64 = 256.0;

/// True when `scale` is a crisp UI/DPI scale:
/// - When `target_scaling` is known, only scales matching `target_scaling` in `[0.5, 6.0]` snap
///   so continuous canvas zoom (`scale = target_scaling * canvas_zoom`) stays smoothly in
///   `Placement::Free` instead of flipping to `Placement::Snapped` for a single frame at every
///   quarter-integer crossing (`1.25`, `1.5`, `2.0`, ...).
/// - When `target_scaling` is `None` (headless/offscreen contexts), standard quarter-integer UI
///   scales in `[0.5, 4.0]` snap.
#[inline]
pub(crate) fn is_snapped_ui_scale(scale: f64, target_scaling: Option<f64>) -> bool {
    match target_scaling {
        Some(target) => (0.5..=6.0).contains(&target) && (scale - target).abs() <= 1e-4,
        None => (0.5..=4.0).contains(&scale) && (scale * 4.0 - (scale * 4.0).round()).abs() <= 1e-4,
    }
}

/// The sigma of a blur radius, as the other backends convert it.
pub(crate) fn blur_radius_to_sigma(radius: f64) -> f32 {
    if radius <= 0.0 {
        0.0
    } else {
        0.288675 * radius as f32 + 0.5
    }
}

pub(crate) fn affine(matrix: &Matrix) -> progpu_native_affine_2d {
    progpu_native_affine_2d {
        m11: matrix.m11 as f32,
        m12: matrix.m12 as f32,
        m21: matrix.m21 as f32,
        m22: matrix.m22 as f32,
        m31: matrix.m31 as f32,
        m32: matrix.m32 as f32,
    }
}

fn identity() -> progpu_native_affine_2d {
    affine(&Matrix::IDENTITY)
}

fn image_rect(rect: Rect) -> progpu_native_image_rect {
    progpu_native_image_rect { x: rect.x as f32, y: rect.y as f32, width: rect.width as f32, height: rect.height as f32 }
}

fn native_color(color: Color, opacity: f64) -> progpu_native_color {
    progpu_native_color {
        r: color.r as f32 / 255.0,
        g: color.g as f32 / 255.0,
        b: color.b as f32 / 255.0,
        a: (color.a as f64 / 255.0 * opacity) as f32,
    }
}

/// The blend mode of the engine for a blending mode of the base library: the Porter-Duff
/// operators and the separable and non-separable mixes, each composed source-over.
fn native_blend(mode: BitmapBlendingMode) -> u32 {
    match mode {
        BitmapBlendingMode::Unspecified | BitmapBlendingMode::SourceOver => PROGPU_NATIVE_BLEND_SRC_OVER,
        BitmapBlendingMode::Source => PROGPU_NATIVE_BLEND_SRC,
        BitmapBlendingMode::Destination => PROGPU_NATIVE_BLEND_DST,
        BitmapBlendingMode::DestinationOver => PROGPU_NATIVE_BLEND_DST_OVER,
        BitmapBlendingMode::SourceIn => PROGPU_NATIVE_BLEND_SRC_IN,
        BitmapBlendingMode::DestinationIn => PROGPU_NATIVE_BLEND_DST_IN,
        BitmapBlendingMode::SourceOut => PROGPU_NATIVE_BLEND_SRC_OUT,
        BitmapBlendingMode::DestinationOut => PROGPU_NATIVE_BLEND_DST_OUT,
        BitmapBlendingMode::SourceAtop => PROGPU_NATIVE_BLEND_SRC_ATOP,
        BitmapBlendingMode::DestinationAtop => PROGPU_NATIVE_BLEND_DST_ATOP,
        BitmapBlendingMode::Xor => PROGPU_NATIVE_BLEND_XOR,
        BitmapBlendingMode::Plus => PROGPU_NATIVE_BLEND_PLUS,
        BitmapBlendingMode::Screen => PROGPU_NATIVE_BLEND_SCREEN,
        BitmapBlendingMode::Overlay => PROGPU_NATIVE_BLEND_OVERLAY,
        BitmapBlendingMode::Darken => PROGPU_NATIVE_BLEND_DARKEN,
        BitmapBlendingMode::Lighten => PROGPU_NATIVE_BLEND_LIGHTEN,
        BitmapBlendingMode::ColorDodge => PROGPU_NATIVE_BLEND_COLOR_DODGE,
        BitmapBlendingMode::ColorBurn => PROGPU_NATIVE_BLEND_COLOR_BURN,
        BitmapBlendingMode::HardLight => PROGPU_NATIVE_BLEND_HARD_LIGHT,
        BitmapBlendingMode::SoftLight => PROGPU_NATIVE_BLEND_SOFT_LIGHT,
        BitmapBlendingMode::Difference => PROGPU_NATIVE_BLEND_DIFFERENCE,
        BitmapBlendingMode::Exclusion => PROGPU_NATIVE_BLEND_EXCLUSION,
        BitmapBlendingMode::Multiply => PROGPU_NATIVE_BLEND_MULTIPLY,
        BitmapBlendingMode::Hue => PROGPU_NATIVE_BLEND_HUE,
        BitmapBlendingMode::Saturation => PROGPU_NATIVE_BLEND_SATURATION,
        BitmapBlendingMode::Color => PROGPU_NATIVE_BLEND_COLOR,
        BitmapBlendingMode::Luminosity => PROGPU_NATIVE_BLEND_LUMINOSITY,
    }
}

/// Whether `blend_mode` uses the shader-based advanced group blend pipeline in ProGPU
/// (W3C separable and non-separable blends). Transparent source `(0, 0, 0, 0)` is an exact
/// identity for every mode in this set, so draws clipped to `clip_region` inside the layer
/// do not need a redundant layer-level `region_vector_mask`.
const fn is_advanced_group_blend(blend_mode: u32) -> bool {
    matches!(
        blend_mode,
        PROGPU_NATIVE_BLEND_MULTIPLY
            | PROGPU_NATIVE_BLEND_SCREEN
            | PROGPU_NATIVE_BLEND_OVERLAY
            | PROGPU_NATIVE_BLEND_DARKEN
            | PROGPU_NATIVE_BLEND_LIGHTEN
            | PROGPU_NATIVE_BLEND_COLOR_DODGE
            | PROGPU_NATIVE_BLEND_COLOR_BURN
            | PROGPU_NATIVE_BLEND_HARD_LIGHT
            | PROGPU_NATIVE_BLEND_SOFT_LIGHT
            | PROGPU_NATIVE_BLEND_DIFFERENCE
            | PROGPU_NATIVE_BLEND_EXCLUSION
            | PROGPU_NATIVE_BLEND_HUE
            | PROGPU_NATIVE_BLEND_SATURATION
            | PROGPU_NATIVE_BLEND_COLOR
            | PROGPU_NATIVE_BLEND_LUMINOSITY
    )
}

fn axis_aligned(matrix: &Matrix) -> bool {
    matrix.m12 == 0.0 && matrix.m21 == 0.0 && matrix.m13 == 0.0 && matrix.m23 == 0.0
}

/// Whether a rectangle covers anything: a width and a height above zero, all finite.
fn has_area(rect: Rect) -> bool {
    rect.x.is_finite() && rect.y.is_finite() && rect.width.is_finite() && rect.height.is_finite() && rect.width > 0.0 && rect.height > 0.0
}

/// Whether a transform maps areas to areas: what the engine takes as the transform of a mask.
fn invertible(matrix: &Matrix) -> bool {
    let determinant = matrix.m11 * matrix.m22 - matrix.m12 * matrix.m21;
    determinant.is_finite() && determinant.abs() > 0.000001
}

/// Returns `(max_scale, min_scale)` of the linear part of `matrix` when finite and above ProGPU's
/// semantic path validation threshold (`1e-6`, matching `try_get_stroke_scales`).
fn path_transform_scales(matrix: &Matrix) -> Option<(f64, f64)> {
    let (m11, m12, m21, m22) = (matrix.m11, matrix.m12, matrix.m21, matrix.m22);
    if !m11.is_finite()
        || !m12.is_finite()
        || !m21.is_finite()
        || !m22.is_finite()
        || !matrix.m31.is_finite()
        || !matrix.m32.is_finite()
    {
        return None;
    }
    let sum = m11 * m11 + m12 * m12 + m21 * m21 + m22 * m22;
    let det = m11 * m22 - m12 * m21;
    let disc = (sum * sum - 4.0 * det * det).max(0.0);
    let max_scale = ((sum + disc.sqrt()) * 0.5).max(0.0).sqrt();
    let min_scale = ((sum - disc.sqrt()) * 0.5).max(0.0).sqrt();
    if max_scale.is_finite() && max_scale > 1e-6 && min_scale.is_finite() && min_scale > 1e-6 {
        Some((max_scale, min_scale))
    } else {
        None
    }
}

/// The axis-aligned bounds of a rectangle under a transform.
fn transform_bounds(rect: Rect, matrix: &Matrix) -> Rect {
    let corners = [
        matrix.transform(Point::new(rect.x, rect.y)),
        matrix.transform(Point::new(rect.x + rect.width, rect.y)),
        matrix.transform(Point::new(rect.x, rect.y + rect.height)),
        matrix.transform(Point::new(rect.x + rect.width, rect.y + rect.height)),
    ];
    let (mut left, mut top, mut right, mut bottom) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for corner in corners {
        left = left.min(corner.x);
        top = top.min(corner.y);
        right = right.max(corner.x);
        bottom = bottom.max(corner.y);
    }
    Rect::new(left, top, right - left, bottom - top)
}

fn intersect(a: Rect, b: Rect) -> Rect {
    let left = a.x.max(b.x);
    let top = a.y.max(b.y);
    let right = (a.x + a.width).min(b.x + b.width);
    let bottom = (a.y + a.height).min(b.y + b.height);
    Rect::new(left, top, (right - left).max(0.0), (bottom - top).max(0.0))
}

/// Decomposes an arbitrary list of axis-aligned rectangles into a minimal set of pairwise-disjoint
/// rectangles covering the exact same union (zero overlap, so translucent draws never double-blend).
fn disjoint_rects(rects: &[Rect]) -> Vec<Rect> {
    if rects.is_empty() {
        return Vec::new();
    }
    let mut ys: Vec<f64> = Vec::with_capacity(rects.len() * 2);
    for r in rects {
        if has_area(*r) {
            ys.push(r.y);
            ys.push(r.y + r.height);
        }
    }
    if ys.is_empty() {
        return Vec::new();
    }
    ys.sort_by(|a, b| a.total_cmp(b));
    ys.dedup();
    let mut out: Vec<Rect> = Vec::with_capacity(rects.len());
    let mut spans: Vec<(f64, f64)> = Vec::with_capacity(rects.len());
    for pair in ys.windows(2) {
        let (y0, y1) = (pair[0], pair[1]);
        if y1 <= y0 {
            continue;
        }
        spans.clear();
        for r in rects {
            if has_area(*r) && r.y <= y0 && r.y + r.height >= y1 {
                spans.push((r.x, r.x + r.width));
            }
        }
        if spans.is_empty() {
            continue;
        }
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut cur = spans[0];
        let mut merged: Vec<(f64, f64)> = Vec::with_capacity(spans.len());
        for &(x0, x1) in &spans[1..] {
            if x0 <= cur.1 {
                cur.1 = cur.1.max(x1);
            } else {
                merged.push(cur);
                cur = (x0, x1);
            }
        }
        merged.push(cur);
        for (x0, x1) in merged {
            if x1 <= x0 {
                continue;
            }
            // Merge vertically with a matching span from the previous strip if identical in X.
            if let Some(prev) = out.iter_mut().rev().find(|p| (p.y + p.height - y0).abs() <= 1e-6 && p.x == x0 && (p.x + p.width) == x1) {
                prev.height = y1 - prev.y;
            } else {
                out.push(Rect::new(x0, y0, x1 - x0, y1 - y0));
            }
        }
    }
    out
}

enum RegionHits {
    Empty,
    Single(Rect),
    Many(Vec<Rect>),
}

/// Result of preparing a vector clip mask resource.
enum VectorMask {
    /// A valid vector clip mask resource id in the scene stream.
    Mask(u32),
    /// The mask geometry covers no visible pixels (empty intersect clip / no-op difference cutout).
    Empty,
    /// Mask encoding failed (scene recording error or unbounded oversized mask without a viewport).
    Failed,
}

/// One clip of the stack: what it set, to restore it.
enum ClipEntry {
    /// The state's clip rectangle and mask before the clip, and how many analytic masks the
    /// mask was made of.
    State { clip_rect: Option<Rect>, mask: u32, analytic: usize },
    /// An axis-aligned multi-rectangle region clip pushed on top of the current clip state.
    Region(Option<Vec<Rect>>),
    /// A clip that needed a layer.
    Layer,
}

/// What a layer of the stack is, to pop it.
enum LayerEntry {
    Layer,
    /// A `SourceOver` opacity-1.0 compositing layer whose `FORCE_ISOLATION` flag is enabled lazily
    /// only if a child operation inside requires isolated compositing (non-SourceOver blend, clear,
    /// effect, etc.). When all children use `SourceOver`, associativity makes direct drawing exact
    /// without allocating an offscreen render target or splitting the render pass.
    Compositing {
        arena_offset: u32,
        isolated: bool,
    },
    TileMask(Box<tile_brush::TileMask>),
    /// An effect layer that temporarily replaced the active recording clip/mask with its expanded
    /// input bounds while attaching the parent clip/mask to the layer's composite output.
    EffectLayer {
        clip_rect: Option<Rect>,
        mask: u32,
        analytic: Vec<progpu_native_scene_layer_mask>,
        clip_region: Option<Vec<Rect>>,
        region_wrapper: bool,
    },
}

/// The current state of the context (what the next draw's state is made of).
#[derive(Clone, Copy)]
struct Current {
    transform: Matrix,
    clip_rect: Option<Rect>,
    mask: u32,
}

/// The image a scene draws: its resource, logical dimensions, backing texture dimensions, and
/// optional atlas sub-rectangle origin `(atlas_x, atlas_y)`.
#[derive(Clone, Copy)]
pub(super) struct SceneImage {
    index: u32,
    width: u32,
    height: u32,
    tex_width: u32,
    tex_height: u32,
    atlas_x: u32,
    atlas_y: u32,
    row_bytes: u32,
    premultiplied: bool,
    opaque: bool,
}

impl SceneImage {
    fn full(index: u32, width: u32, height: u32, row_bytes: u32, premultiplied: bool, opaque: bool) -> Self {
        Self {
            index,
            width,
            height,
            tex_width: width,
            tex_height: height,
            atlas_x: 0,
            atlas_y: 0,
            row_bytes,
            premultiplied,
            opaque,
        }
    }
}

/// A drawing context recording into a scene of the engine. The owner takes the scene back with
/// [`ProGpuDrawingContext::finish`] (or receives it through the completion of `dispose`).
pub struct ProGpuDrawingContext {
    scene: Option<SceneBuilder>,
    /// The device the scene is rendered on: what its layers are made on.
    gpu: Option<Rc<Gpu>>,
    /// Whether `gpu.end_frame()` has already been called for this drawing context.
    frame_ended: bool,
    /// The textures the scene samples, paired with each texture's scene resource index so multiple
    /// atlas-packed bitmaps share one `ExternalImage` binding.
    textures: Vec<(SampledTexture, u32)>,
    /// The image resources of the bitmaps of pixels the scene draws, by `(bitmap_id, version)`.
    bitmaps: FastMap<(u64, i32), SceneImage>,
    current: Current,
    state: Option<u32>,
    /// The state of the current clips without the transform: what glyphs at whole device
    /// pixels are drawn with.
    glyph_state: Option<u32>,
    /// Cached states without the analytic clip mask for draws strictly inside the analytic clip.
    state_unmasked: Option<u32>,
    glyph_state_unmasked: Option<u32>,
    /// Cached states keeping the analytic clip mask while dropping a redundant outer clip_rect
    /// that strictly contains the draw bounds.
    state_masked_unclipped: Option<u32>,
    glyph_state_masked_unclipped: Option<u32>,
    /// Single scene-wide identity-transform state with neither clip rect nor mask, shared by all
    /// draws strictly contained inside the active clip rect and analytic clip chain.
    unclipped_identity_state: Option<u32>,
    /// Single-entry cache for multi-rect `clip_region` draws where `clip_override` repeats across
    /// consecutive draws within the same dirty slice: `(clip, state, state_unmasked, glyph, glyph_unmasked)`.
    override_clip_cache: Option<OverrideClipCacheEntry>,
    /// The text styles of the scene, by colour and mode.
    text_styles: MruMap<([u32; 4], bool, u32), u32>,
    /// Solid brushes deduplicated per scene by (rgba bits, opacity bits).
    solid_brushes: MruMap<([u32; 4], u32), u32>,
    clips: Vec<ClipEntry>,
    /// Active pairwise-disjoint axis-aligned multi-rectangle clip region (device coordinates),
    /// pushed by `push_clip_region` for dirty-rect clipping without vector masks or multi-walk passes.
    clip_region: Option<Vec<Rect>>,
    /// The analytic masks the mask of the state is made of: the rounded and the rotated
    /// rectangle clips in force. Empty under no mask and under a mask with a texture.
    analytic: Vec<progpu_native_scene_layer_mask>,
    layers: Vec<LayerEntry>,
    render_options: Vec<RenderOptions>,
    text_options: Vec<TextOptions>,
    error: Option<SceneBuildError>,
    complete: Option<Box<dyn FnOnce(Recording)>>,
    /// The hidden transform from the coordinates of the drawing (what `transform` answers) to
    /// the device pixels of the recording, after the transform of the drawing: the scale of the
    /// DPI of a render-target bitmap, and inside the content of an effect, which is recorded over
    /// its area, the translation of that area. With its inverse.
    post: (Matrix, Matrix),
    /// The size of the target of the recording in device pixels (the area of an effect inside
    /// its content).
    viewport: PixelSize,
    /// Full-viewport clear colour when the first command of the frame clears the whole target:
    /// rendered via `WGPULoadOp_Clear` instead of a `CLEAR_TARGET` fullscreen pass.
    frame_clear: Option<progpu_native_color>,
    /// When true (multi-band parallel rendering), emit `CLEAR_TARGET` into the scene instead of
    /// hoisting to `frame_clear`, so every band intersects the clear with its own damage strip.
    defer_frame_clear_to_scene: bool,
    /// True when this recording pushed a spatial effect or non-SourceOver blend layer.
    #[cfg(not(target_os = "emscripten"))]
    has_effects: bool,
    /// Target format when this context belongs to a pipelined window target (`MetalRenderTarget`
    /// or `WindowRenderTarget`) so `create_layer` returns a matching `ProGpuPipelinedLayer`.
    #[cfg(not(target_os = "emscripten"))]
    pipelined_target: Option<crate::device::TargetFormat>,
    /// Direct layer-to-drawable present blit requested by `ProGpuPipelinedLayer::blit_replacing`.
    #[cfg(not(target_os = "emscripten"))]
    present_blit: Option<crate::gpu::PresentBlit>,
    /// Target format of `BrowserWebGpuRenderTarget` so `create_layer` allocates a matching backing
    /// layer (`BGRA8` or `RGBA8`) that shares the swapchain engine and presents via direct copy.
    #[cfg(target_os = "emscripten")]
    browser_target: Option<crate::device::TargetFormat>,
    /// Active engine target format (`BGRA8` or `RGBA8`) so `DownsampledBlur` reuses the already
    /// warmed engine and glyph atlas instead of creating a duplicate `RGBA8` engine on first blur.
    #[cfg(target_os = "emscripten")]
    target_format: crate::device::TargetFormat,
    /// Direct layer-to-swapchain present blit requested by
    /// `ProGpuLayer::blit_replacing` on browser WebGPU targets.
    #[cfg(target_os = "emscripten")]
    browser_present_copy: Option<crate::gpu::BrowserPresentBlit>,
    /// The effects pushed, innermost last.
    effects: Vec<EffectEntry>,
    /// Active projective (`contains_perspective()`) transform frames, innermost last.
    perspectives: Vec<PerspectiveFrame>,
    /// The frame recorded as groups (`groups.rs`): for a target whose frames draw everything.
    #[cfg(any(not(target_os = "emscripten"), test))]
    groups: Option<Box<GroupRecording>>,
    /// Coalesced background analytic primitives sharing one state and shader family, kept ahead
    /// of disjoint foreground/child draws (`deferred_fg_analytic`, `deferred_fg_glyphs`) so grid
    /// tile backgrounds coalesce into single large batches with minimal family switches.
    pending_bg: PendingAnalytic,
    /// Coalesced consecutive analytic primitives sharing one state and shader family.
    pending_analytic: PendingAnalytic,
    /// Coalesced consecutive 4-corner non-uniform rounded rectangles sharing one state.
    pending_rrect4: PendingRRect4,
    /// Coalesced consecutive glyph runs sharing one shared glyph-key resource, state, and style.
    pending_glyphs: PendingGlyphs,
    /// Deferred foreground analytic commands emitted after `pending_bg` and before glyphs.
    deferred_fg_analytic: Vec<DeferredAnalytic>,
    deferred_fg_primitives: Vec<progpu_native_analytic_primitive>,
    deferred_fg_brushes: Vec<u32>,
    /// Deferred foreground glyph commands emitted after all pending/deferred analytics.
    deferred_fg_glyphs: Vec<DeferredGlyphs>,
    deferred_glyph_buf: Vec<progpu_native_compact_glyph>,
    /// 2-box conservative bounds of all pending/deferred foreground draws (analytic + glyph).
    fg_bounds: RowBounds,
    /// 2-box conservative bounds of all deferred glyph draws.
    deferred_glyph_bounds: RowBounds,
    /// Scratch buffer for glyph key remapping into the shared per-scene glyph-key table.
    glyph_remap: Vec<u32>,
    /// True when the render target is opaque (`CompositionTransparencyLevel::None`), enabling
    /// filtered LCD subpixel text when requested by text/render options.
    opaque_target: bool,
    /// Fixed DPR/zoom scaling of the render target when known at context creation time.
    target_scaling: Option<f64>,
    /// Shared per-frame DPR/zoom scaling cell propagated from the parent render target into
    /// compositor backing layers (`ProGpuLayer` / `ProGpuPipelinedLayer`), so fractional browser
    /// zoom and mobile DPR values stay snapped when the compositor renders into a retained layer.
    frame_target_scaling: Option<Rc<Cell<f64>>>,
    /// Copyable backing texture and owning engine of the root render target so Acrylic, Liquid
    /// Glass, and custom WGSL effect graphs requesting `Backdrop` can flush prior draws and
    /// capture a live offscreen backdrop snapshot mid-frame.
    backdrop_target: Option<BackdropTarget>,
    /// True once a mid-frame backdrop capture has flushed earlier commands into the target texture,
    /// instructing the final `Recording::render` to preserve existing target pixels.
    preserve_target: bool,
}

/// Root target backing surface available for live mid-frame backdrop snapshots.
pub(crate) struct BackdropTarget {
    texture: Rc<GpuTexture>,
    engine: Rc<ProGpuEngine>,
    preserve_initial: bool,
}

/// Crop and orientation metadata for direct single-pass external media frames.
#[derive(Clone, Copy)]
struct DirectExternalFrameGeom {
    tex_height: u32,
    visible: FrameRegion,
    rotation: FrameRotation,
    mirrored: bool,
    origin_bottom_left: bool,
}

/// Maps `(source_rect, dest_rect)` (in oriented visible-rect pixel coordinates) into raw source
/// texture coordinates `raw_src`, a positive-size local destination rectangle `local_dest`, and an
/// orthonormal affine matrix `local_matrix` that rotates/mirrors/flips `local_dest` onto
/// `dest_rect` in a single `DRAW_IMAGE` pass.
fn map_direct_external_rect(
    geom: DirectExternalFrameGeom,
    source_rect: Rect,
    dest_rect: Rect,
) -> (Rect, Rect, Matrix) {
    let (out_w, out_h) = crate::shared_frame::oriented_size(geom.visible, geom.rotation);
    let out_w = f64::from(out_w.max(1));
    let out_h = f64::from(out_h.max(1));
    let tex_h = f64::from(geom.tex_height.max(1));
    let vis_x = f64::from(geom.visible.x);
    let vis_y = f64::from(geom.visible.y);
    let vis_w = f64::from(geom.visible.width.max(1));
    let vis_h = f64::from(geom.visible.height.max(1));

    let map_pt = |ou: f64, ov: f64| -> (f64, f64) {
        let (mut u, v) = match geom.rotation {
            FrameRotation::None => (ou, ov),
            FrameRotation::Clockwise90 => (ov, 1.0 - ou),
            FrameRotation::Clockwise180 => (1.0 - ou, 1.0 - ov),
            FrameRotation::Clockwise270 => (1.0 - ov, ou),
        };
        if geom.mirrored {
            u = 1.0 - u;
        }
        let px = vis_x + u * vis_w;
        let mut py = vis_y + v * vis_h;
        if geom.origin_bottom_left {
            py = tex_h - py;
        }
        (px, py)
    };

    let u0 = source_rect.x / out_w;
    let u1 = (source_rect.x + source_rect.width) / out_w;
    let v0 = source_rect.y / out_h;
    let v1 = (source_rect.y + source_rect.height) / out_h;

    let corners = [
        (map_pt(u0, v0), (dest_rect.x, dest_rect.y)),
        (map_pt(u1, v0), (dest_rect.x + dest_rect.width, dest_rect.y)),
        (map_pt(u0, v1), (dest_rect.x, dest_rect.y + dest_rect.height)),
        (map_pt(u1, v1), (dest_rect.x + dest_rect.width, dest_rect.y + dest_rect.height)),
    ];
    let min_x = corners.iter().map(|c| c.0 .0).fold(f64::INFINITY, f64::min);
    let max_x = corners.iter().map(|c| c.0 .0).fold(f64::NEG_INFINITY, f64::max);
    let min_y = corners.iter().map(|c| c.0 .1).fold(f64::INFINITY, f64::min);
    let max_y = corners.iter().map(|c| c.0 .1).fold(f64::NEG_INFINITY, f64::max);
    let raw_src = Rect::new(min_x, min_y, (max_x - min_x).max(0.0), (max_y - min_y).max(0.0));

    if geom.rotation == FrameRotation::None && !geom.mirrored && !geom.origin_bottom_left {
        return (raw_src, dest_rect, Matrix::IDENTITY);
    }

    let mid_x = 0.5 * (min_x + max_x);
    let mid_y = 0.5 * (min_y + max_y);
    let mut d00 = (dest_rect.x, dest_rect.y);
    let mut d10 = (dest_rect.x + dest_rect.width, dest_rect.y);
    let mut d01 = (dest_rect.x, dest_rect.y + dest_rect.height);
    for &((rx, ry), d) in &corners {
        match (rx <= mid_x, ry <= mid_y) {
            (true, true) => d00 = d,
            (false, true) => d10 = d,
            (true, false) => d01 = d,
            (false, false) => {}
        }
    }

    let ex = (d10.0 - d00.0, d10.1 - d00.1);
    let ey = (d01.0 - d00.0, d01.1 - d00.1);
    let lx = ex.0.hypot(ex.1).max(1e-6);
    let ly = ey.0.hypot(ey.1).max(1e-6);
    let local_dest = Rect::new(0.0, 0.0, lx, ly);
    let local_matrix = Matrix::new(ex.0 / lx, ex.1 / lx, ey.0 / ly, ey.1 / ly, d00.0, d00.1);
    (raw_src, local_dest, local_matrix)
}

#[derive(Default)]
struct PendingRRect4 {
    state: u32,
    bounds: Rect,
    primitives: Vec<progpu_native_geometry_primitive>,
    brushes: Vec<u32>,
}

#[derive(Default)]
struct RowBounds {
    prev_rows: Option<Rect>,
    curr_row: Option<Rect>,
}

impl RowBounds {
    #[inline]
    fn is_empty(&self) -> bool {
        self.curr_row.is_none() && self.prev_rows.is_none()
    }

    #[inline]
    fn add(&mut self, bounds: Rect) {
        match self.curr_row {
            None => self.curr_row = Some(bounds),
            Some(curr) => {
                if bounds.y >= curr.y + curr.height || bounds.y + bounds.height <= curr.y {
                    self.prev_rows = Some(match self.prev_rows {
                        Some(prev) => prev.union(curr),
                        None => curr,
                    });
                    self.curr_row = Some(bounds);
                } else {
                    self.curr_row = Some(curr.union(bounds));
                }
            }
        }
    }

    #[inline]
    fn intersects(&self, bounds: Rect) -> bool {
        self.curr_row.is_some_and(|r| rects_intersect(r, bounds))
            || self.prev_rows.is_some_and(|r| rects_intersect(r, bounds))
    }

    #[inline]
    fn clear(&mut self) {
        self.prev_rows = None;
        self.curr_row = None;
    }
}

struct DeferredAnalytic {
    start: u32,
    len: u32,
    state: u32,
    bounds: Rect,
}

struct DeferredGlyphs {
    start: u32,
    len: u32,
    resource: u32,
    state: u32,
    style: u32,
    atlas_to_logical_scale: f32,
    bounds: Rect,
}

#[derive(Default)]
struct PendingAnalytic {
    primitives: Vec<progpu_native_analytic_primitive>,
    brushes: Vec<u32>,
    state: u32,
    family: u8,
    bounds: Rect,
}

#[derive(Default)]
struct PendingGlyphs {
    glyphs: Vec<progpu_native_compact_glyph>,
    resource: u32,
    state: u32,
    style: u32,
    atlas_to_logical_scale: f32,
    bounds: Rect,
    /// Conservative 2-box bounding volume (`prev_rows ∪ curr_row`) containing every glyph run in
    /// `glyphs`. Allows O(1) painter's-order disjointness checks against incoming analytic shapes
    /// across grid/row layouts without flushing on every alternating tile.
    prev_rows: Option<Rect>,
    curr_row: Option<Rect>,
}

impl PendingGlyphs {
    #[inline]
    fn add_bounds(&mut self, bounds: Rect) {
        if self.glyphs.is_empty() {
            self.bounds = bounds;
            self.prev_rows = None;
            self.curr_row = Some(bounds);
            return;
        }
        self.bounds = self.bounds.union(bounds);
        match self.curr_row {
            None => self.curr_row = Some(bounds),
            Some(curr) => {
                if bounds.y >= curr.y + curr.height || bounds.y + bounds.height <= curr.y {
                    self.prev_rows = Some(match self.prev_rows {
                        Some(prev) => prev.union(curr),
                        None => curr,
                    });
                    self.curr_row = Some(bounds);
                } else {
                    self.curr_row = Some(curr.union(bounds));
                }
            }
        }
    }

    #[inline]
    fn intersects(&self, bounds: Rect) -> bool {
        self.curr_row.is_some_and(|r| rects_intersect(r, bounds))
            || self.prev_rows.is_some_and(|r| rects_intersect(r, bounds))
    }

    #[inline]
    fn clear_bounds(&mut self) {
        self.prev_rows = None;
        self.curr_row = None;
    }
}

/// A frame being recorded as groups.
#[cfg(any(not(target_os = "emscripten"), test))]
#[derive(Default)]
struct GroupRecording {
    frame: GroupFrame,
    /// The fragment being recorded, with the recording of the frame it interrupts.
    fragment: Option<OpenFragment>,
}

/// A fragment being recorded into a scene of its own: what the frame's recording was.
#[cfg(any(not(target_os = "emscripten"), test))]
struct OpenFragment {
    key: FragmentKey,
    /// How many clips were pushed when it started.
    depth: usize,
    scene: SceneBuilder,
    textures: Vec<(SampledTexture, u32)>,
    bitmaps: FastMap<(u64, i32), SceneImage>,
    state: Option<u32>,
    glyph_state: Option<u32>,
    state_unmasked: Option<u32>,
    glyph_state_unmasked: Option<u32>,
    state_masked_unclipped: Option<u32>,
    glyph_state_masked_unclipped: Option<u32>,
    unclipped_identity_state: Option<u32>,
    text_styles: MruMap<([u32; 4], bool, u32), u32>,
    solid_brushes: MruMap<([u32; 4], u32), u32>,
    /// The mask of the state in the frame's scene.
    mask: u32,
}

/// Callback invoked when a standalone `ProGpuDrawingContext::new` recording finishes.
pub type SceneCompleteCallback = Box<dyn FnOnce(SceneBuilder, Option<SceneBuildError>)>;

type OverrideClipCacheEntry = (Rect, Option<u32>, Option<u32>, Option<u32>, Option<u32>);

impl ProGpuDrawingContext {
    /// A context recording the next generation of `scene`; `complete` receives the scene at
    /// `dispose`. The context has no device: it records, and draws no layers.
    pub fn new(scene: SceneBuilder, complete: Option<SceneCompleteCallback>) -> Self {
        Self::with_gpu(
            scene,
            None,
            complete.map(|complete| Box::new(move |recording: Recording| complete(recording.scene, recording.error)) as Box<dyn FnOnce(Recording)>),
        )
    }

    /// A context recording the next generation of `scene` for a frame on the device of `gpu`;
    /// `complete` receives what was recorded at `dispose`.
    pub(crate) fn with_gpu(mut scene: SceneBuilder, gpu: Option<Rc<Gpu>>, complete: Option<Box<dyn FnOnce(Recording)>>) -> Self {
        if let Some(gpu) = &gpu {
            gpu.begin_frame();
        }
        crate::shared_frame::release_retired();
        let error = scene.begin_generation().err();
        ProGpuDrawingContext {
            scene: Some(scene),
            gpu,
            frame_ended: false,
            textures: Vec::new(),
            bitmaps: FastMap::default(),
            current: Current { transform: Matrix::IDENTITY, clip_rect: None, mask: NO_INDEX },
            state: None,
            glyph_state: None,
            state_unmasked: None,
            glyph_state_unmasked: None,
            state_masked_unclipped: None,
            glyph_state_masked_unclipped: None,
            unclipped_identity_state: None,
            override_clip_cache: None,
            text_styles: MruMap::default(),
            solid_brushes: MruMap::default(),
            clips: Vec::new(),
            clip_region: None,
            analytic: Vec::new(),
            layers: Vec::new(),
            render_options: Vec::new(),
            text_options: Vec::new(),
            error,
            complete,
            post: (Matrix::IDENTITY, Matrix::IDENTITY),
            viewport: UNKNOWN_VIEWPORT,
            frame_clear: None,
            defer_frame_clear_to_scene: false,
            #[cfg(not(target_os = "emscripten"))]
            has_effects: false,
            #[cfg(not(target_os = "emscripten"))]
            pipelined_target: None,
            #[cfg(not(target_os = "emscripten"))]
            present_blit: None,
            #[cfg(target_os = "emscripten")]
            browser_target: None,
            #[cfg(target_os = "emscripten")]
            target_format: crate::device::TargetFormat::Rgba8,
            #[cfg(target_os = "emscripten")]
            browser_present_copy: None,
            effects: Vec::new(),
            perspectives: Vec::new(),
            #[cfg(any(not(target_os = "emscripten"), test))]
            groups: None,
            pending_bg: PendingAnalytic::default(),
            pending_analytic: PendingAnalytic::default(),
            pending_rrect4: PendingRRect4::default(),
            pending_glyphs: PendingGlyphs::default(),
            deferred_fg_analytic: Vec::new(),
            deferred_fg_primitives: Vec::new(),
            deferred_fg_brushes: Vec::new(),
            deferred_fg_glyphs: Vec::new(),
            deferred_glyph_buf: Vec::new(),
            fg_bounds: RowBounds::default(),
            deferred_glyph_bounds: RowBounds::default(),
            glyph_remap: Vec::new(),
            opaque_target: false,
            target_scaling: None,
            frame_target_scaling: None,
            backdrop_target: None,
            preserve_target: false,
        }
    }

    /// Attaches the copyable backing texture and owning engine of the root render target so
    /// backdrop-sampling materials (WinUI Acrylic, macOS Liquid Glass, custom `Backdrop` WGSL
    /// graphs) can flush prior draws and capture a live backdrop snapshot mid-frame.
    pub(crate) fn with_backdrop_target(
        mut self,
        texture: Rc<GpuTexture>,
        engine: Rc<ProGpuEngine>,
        preserve_initial: bool,
    ) -> Self {
        self.backdrop_target = Some(BackdropTarget {
            texture,
            engine,
            preserve_initial,
        });
        self
    }

    fn rebind_active_analytic_masks_after_flush(&mut self) {
        let all_masks = std::mem::take(&mut self.analytic);
        for idx in 0..self.clips.len() {
            let count = match self.clips[idx] {
                ClipEntry::State { mask, analytic, .. } if mask != NO_INDEX && analytic > 0 => {
                    analytic.min(all_masks.len())
                }
                _ => continue,
            };
            if count == 0 {
                continue;
            }
            let result = match count {
                1 => self.scene_raw().add_rounded_rectangle_mask(&all_masks[0]),
                _ => self.scene_raw().add_analytic_mask_chain(&all_masks[..count]),
            };
            if let Some(new_mask) = self.record(result) {
                if let ClipEntry::State { mask, .. } = &mut self.clips[idx] {
                    *mask = new_mask;
                }
            }
        }
        if all_masks.is_empty() {
            self.current.mask = NO_INDEX;
        } else {
            let result = match all_masks.len() {
                1 => self.scene_raw().add_rounded_rectangle_mask(&all_masks[0]),
                _ => self.scene_raw().add_analytic_mask_chain(&all_masks),
            };
            self.current.mask = self.record(result).unwrap_or(NO_INDEX);
        }
        self.analytic = all_masks;
        self.changed();
    }

    /// Flushes all commands recorded so far into the active root backing target and copies
    /// `device_rect` (clamped/zero-padded if overhanging target edges) into a pooled GPU texture
    /// suitable for sampling as `t_backdrop` inside Acrylic, Liquid Glass, or custom WGSL effect
    /// graphs.
    fn capture_backdrop_snapshot(&mut self, device_rect: Rect) -> Option<Rc<GpuTexture>> {
        if !device_rect.x.is_finite()
            || !device_rect.y.is_finite()
            || !device_rect.width.is_finite()
            || !device_rect.height.is_finite()
            || device_rect.width <= 0.0
            || device_rect.height <= 0.0
        {
            return None;
        }
        if self.error.is_some()
            || !self.layers.is_empty()
            || !self.effects.is_empty()
            || !self.perspectives.is_empty()
        {
            return None;
        }
        #[cfg(any(not(target_os = "emscripten"), test))]
        if self.groups.is_some() {
            return None;
        }
        let has_non_analytic_or_layer_clip = self.clips.iter().any(|clip| match clip {
            ClipEntry::Layer => true,
            ClipEntry::State { mask, analytic, .. } => *mask != NO_INDEX && *analytic == 0,
            ClipEntry::Region(_) => false,
        }) || (self.current.mask != NO_INDEX && self.analytic.is_empty());
        if has_non_analytic_or_layer_clip {
            return None;
        }

        let gpu = self.gpu.clone()?;
        let (target_tex, target_engine, preserve_initial) = {
            let bt = self.backdrop_target.as_ref()?;
            (bt.texture.clone(), bt.engine.clone(), bt.preserve_initial)
        };

        self.flush_analytic();
        let has_pending_commands = self.frame_clear.is_some()
            || self.scene.as_ref().is_some_and(|s| s.command_count() > 0);
        let needs_initial_clear = !preserve_initial && !self.preserve_target;
        if has_pending_commands || needs_initial_clear {
            let scene = self.scene.take()?;
            let images = self.textures.drain(..).map(|(texture, _)| texture).collect();
            let preserve = preserve_initial || self.preserve_target;
            let mut recording = Recording {
                scene,
                error: None,
                images,
                #[cfg(any(not(target_os = "emscripten"), test))]
                groups: None,
                frame_clear: self.frame_clear.take(),
                preserve_target: preserve,
                #[cfg(not(target_os = "emscripten"))]
                has_effects: false,
                #[cfg(not(target_os = "emscripten"))]
                present_blit: None,
                #[cfg(target_os = "emscripten")]
                browser_present_copy: None,
            };
            let render_res = recording.render(
                &target_engine,
                target_tex.view(),
                target_tex.width(),
                target_tex.height(),
                preserve,
            );
            let mut next_scene = recording.scene;
            let begin_err = next_scene.begin_generation().err();
            self.scene = Some(next_scene);
            self.bitmaps.clear();
            self.text_styles.clear();
            self.solid_brushes.clear();
            self.state = None;
            self.glyph_state = None;
            self.state_unmasked = None;
            self.glyph_state_unmasked = None;
            self.state_masked_unclipped = None;
            self.glyph_state_masked_unclipped = None;
            self.unclipped_identity_state = None;
            self.override_clip_cache = None;
            self.rebind_active_analytic_masks_after_flush();
            if let Err(err) = render_res {
                notes::failure(&format!("live backdrop flush failed: {err}"));
                return None;
            }
            if let Some(err) = begin_err {
                self.error.get_or_insert(err);
                return None;
            }
            target_tex.changed();
            self.preserve_target = true;
            if let Some(bt) = self.backdrop_target.as_mut() {
                bt.preserve_initial = true;
            }
        }

        let req_x = device_rect.x.floor() as i32;
        let req_y = device_rect.y.floor() as i32;
        let req_r = device_rect.right().ceil() as i32;
        let req_b = device_rect.bottom().ceil() as i32;
        let req_w = (req_r - req_x).clamp(1, 4096) as u32;
        let req_h = (req_b - req_y).clamp(1, 4096) as u32;
        let tw = target_tex.width() as i32;
        let th = target_tex.height() as i32;
        let src_x0 = req_x.clamp(0, tw);
        let src_y0 = req_y.clamp(0, th);
        let src_x1 = (req_x + req_w as i32).clamp(0, tw);
        let src_y1 = (req_y + req_h as i32).clamp(0, th);
        let copy_w = (src_x1 - src_x0).max(0) as u32;
        let copy_h = (src_y1 - src_y0).max(0) as u32;
        let dst_x = (src_x0 - req_x).max(0) as u32;
        let dst_y = (src_y0 - req_y).max(0) as u32;

        let backdrop = gpu.texture_of_size_with_wgpu_format(req_w, req_h, target_tex.format());
        if copy_w == req_w && copy_h == req_h && dst_x == 0 && dst_y == 0 {
            gpu.device().copy_texture_region(
                target_tex.raw(),
                src_x0 as u32,
                src_y0 as u32,
                backdrop.raw(),
                0,
                0,
                copy_w,
                copy_h,
            );
        } else {
            gpu.device().copy_texture_region_cleared(
                target_tex.raw(),
                src_x0 as u32,
                src_y0 as u32,
                backdrop.raw(),
                backdrop.view(),
                dst_x,
                dst_y,
                copy_w,
                copy_h,
            );
        }
        backdrop.changed();
        Some(backdrop)
    }

    #[inline(always)]
    pub(crate) fn mark_has_effects(&mut self) {
        #[cfg(not(target_os = "emscripten"))]
        {
            self.has_effects = true;
        }
    }

    /// The context recording its frame as groups (`groups.rs`): for a target that draws its
    /// whole frame every time.
    #[cfg(any(not(target_os = "emscripten"), test))]
    pub(crate) fn with_groups(mut self) -> Self {
        if self.gpu.is_some() {
            self.groups = Some(Box::default());
        }
        self
    }

    /// The state a fragment is made in and drawn again in.
    #[cfg(any(not(target_os = "emscripten"), test))]
    fn fragment_key(&self) -> FragmentKey {
        FragmentKey {
            transform: self.current.transform,
            clip_rect: self.current.clip_rect,
            post: self.post.0,
            render_options: self.render_options.last().copied(),
            text_options: self.text_options.last().copied(),
            masks: self.analytic_key(),
        }
    }

    /// A hash of the analytic masks in force, 0 for none.
    #[cfg(any(not(target_os = "emscripten"), test))]
    fn analytic_key(&self) -> u64 {
        if self.analytic.is_empty() {
            return 0;
        }
        use std::hash::Hasher;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        let size = std::mem::size_of::<progpu_native_scene_layer_mask>() * self.analytic.len();
        // SAFETY: plain C structs of integers and floats, read as their bytes.
        let bytes = unsafe { std::slice::from_raw_parts(self.analytic.as_ptr() as *const u8, size) };
        hasher.write(bytes);
        hasher.finish() | 1
    }

    /// Adds the analytic masks in force to the scene being recorded and makes them the mask of
    /// the state: a scene that starts under them (a fragment, the next segment) has its own.
    #[cfg(any(not(target_os = "emscripten"), test))]
    fn add_analytic_masks(&mut self) {
        if self.analytic.is_empty() {
            return;
        }
        let masks = std::mem::take(&mut self.analytic);
        let result = match masks.len() {
            1 => self.scene_raw().add_rounded_rectangle_mask(&masks[0]),
            _ => self.scene_raw().add_analytic_mask_chain(&masks),
        };
        if let Some(index) = self.record(result) {
            self.current.mask = index;
        }
        self.analytic = masks;
        self.changed();
    }

    /// Whether a fragment can start or be drawn here: in a frame recorded as groups, outside a
    /// fragment, a layer, an effect and a coverage clip (the clip rectangle of the state is all
    /// the content holds of its clips).
    #[cfg(any(not(target_os = "emscripten"), test))]
    fn fragments_here(&self) -> bool {
        self.groups.as_ref().is_some_and(|groups| groups.fragment.is_none())
            && self.error.is_none()
            && self.effects.is_empty()
            && self.perspectives.is_empty()
            && self.layers.is_empty()
            && self.clip_region.is_none()
            // A coverage mask of the state is the chain of the analytic masks, which a scene of
            // its own adds again; a mask with a texture is not.
            && (self.current.mask == NO_INDEX || !self.analytic.is_empty())
            && self.clips.iter().all(|clip| matches!(clip, ClipEntry::State { .. }))
    }

    /// Ends the segment of the frame recorded since the last fragment: its stream becomes a
    /// piece of the frame, and the frame's scene records the next one.
    #[cfg(any(not(target_os = "emscripten"), test))]
    fn close_segment(&mut self) {
        self.flush_analytic();
        if self.groups.is_none() {
            return;
        }
        let Some(scene) = self.scene.as_mut() else { return };
        if scene.command_count() == 0 {
            return;
        }
        let outside = scene.outside_groups();
        let stream = match scene.build() {
            Ok(stream) => stream.to_vec(),
            Err(error) => {
                self.error.get_or_insert(error);
                return;
            }
        };
        let faces = scene.take_faces();
        let begun = scene.begin_generation().err();
        if let Some(error) = begun {
            self.error.get_or_insert(error);
        }
        let images = self.textures.drain(..).map(|(texture, _)| texture).collect();
        self.bitmaps.clear();
        self.text_styles.clear();
        self.solid_brushes.clear();
        self.unclipped_identity_state = None;
        self.override_clip_cache = None;
        self.changed();
        self.add_analytic_masks();
        if let Some(groups) = self.groups.as_mut() {
            groups.frame.unsupported |= outside;
            groups.frame.pieces.push(Piece::Segment(GroupContent::new(stream, faces, images)));
        }
    }

    /// Whether a clear of the whole target is the first thing of the frame: it is the frame's
    /// clear then.
    fn clear_of_the_frame(&mut self, color: progpu_native_color) -> bool {
        if self.viewport == UNKNOWN_VIEWPORT || self.defer_frame_clear_to_scene || self.clip_region.is_some() {
            return false;
        }
        let viewport = Rect::new(0.0, 0.0, self.viewport.width as f64, self.viewport.height as f64);
        let covers = self.current.clip_rect.is_none_or(|clip| {
            clip.x <= 0.0 && clip.y <= 0.0 && clip.x + clip.width >= viewport.width && clip.y + clip.height >= viewport.height
        });
        let first = self.scene.as_ref().is_some_and(|scene| scene.command_count() == 0)
            && self.pending_bg.primitives.is_empty()
            && self.pending_analytic.primitives.is_empty()
            && self.pending_rrect4.primitives.is_empty()
            && self.deferred_fg_analytic.is_empty()
            && self.pending_glyphs.glyphs.is_empty()
            && self.deferred_fg_glyphs.is_empty();
        let here = covers && first && self.effects.is_empty() && self.perspectives.is_empty() && self.layers.is_empty() && self.current.mask == NO_INDEX;
        if !here {
            return false;
        }
        #[cfg(any(not(target_os = "emscripten"), test))]
        if let Some(groups) = self.groups.as_mut() {
            if groups.fragment.is_none() && groups.frame.pieces.is_empty() {
                groups.frame.clear = Some(color);
                return true;
            }
            return false;
        }
        self.frame_clear = Some(color);
        true
    }

    /// Scales what is drawn from now on by `scale` as a hidden transform (the DPI of a
    /// render-target bitmap over 96), as Skia scales the drawing of such a bitmap.
    pub(crate) fn scale_drawing(&mut self, scale: Vector) {
        if scale.x == 1.0 && scale.y == 1.0 || scale.x <= 0.0 || scale.y <= 0.0 {
            return;
        }
        if scale.x.is_finite() && (scale.x - scale.y).abs() <= 1e-6 * scale.x {
            self.target_scaling = Some(scale.x);
        }
        let logical = self.transform();
        self.post = (Matrix::create_scale(scale.x, scale.y), Matrix::create_scale(1.0 / scale.x, 1.0 / scale.y));
        self.set_transform(logical);
    }

    /// The active target DPR/zoom scaling, preferring the live per-frame cell from the parent
    /// render target (which updates across frames when browser zoom or display scaling changes)
    /// over a fixed per-context scaling value.
    #[inline]
    fn effective_target_scaling(&self) -> Option<f64> {
        self.frame_target_scaling
            .as_ref()
            .map(|cell| cell.get())
            .filter(|scaling| scaling.is_finite() && *scaling > 0.0)
            .or(self.target_scaling)
    }

    /// Sets the target viewport dimensions in device pixels.
    pub(crate) fn with_viewport(mut self, size: PixelSize) -> Self {
        self.viewport = PixelSize::new(size.width.max(1), size.height.max(1));
        self
    }

    /// Sets the target viewport dimensions in device pixels.
    #[allow(dead_code)]
    pub(crate) fn with_target_size(self, width: u32, height: u32) -> Self {
        self.with_viewport(PixelSize::new(width.max(1) as i32, height.max(1) as i32))
    }

    /// Records the target's fixed DPR/zoom scaling so upright text at fractional display or
    /// browser zoom scales stays pixel-snapped instead of falling back to `Placement::Free`.
    #[allow(dead_code)]
    pub(crate) fn with_target_scaling(mut self, scaling: f64) -> Self {
        if scaling.is_finite() && scaling > 0.0 {
            self.target_scaling = Some(scaling);
        }
        self
    }

    /// Attaches the parent render target's shared per-frame scaling cell so both this context and
    /// any retained compositor layer created via `create_layer` track display/zoom scaling changes.
    #[allow(dead_code)]
    pub(crate) fn with_frame_target_scaling(mut self, scaling: Rc<Cell<f64>>) -> Self {
        self.frame_target_scaling = Some(scaling);
        self
    }

    /// Applies scene metadata (target opacity for LCD subpixel text and target DPR/zoom scaling).
    #[allow(dead_code)]
    pub(crate) fn with_scene_info(mut self, scene_info: &RenderTargetSceneInfo) -> Self {
        self.opaque_target = scene_info.transparency_level == CompositionTransparencyLevel::None;
        if scene_info.scaling.is_finite() && scene_info.scaling > 0.0 {
            self.target_scaling = Some(scene_info.scaling);
        }
        self
    }

    /// Flushes any pending analytic/glyph batches before emitting a non-batchable draw
    /// (tile brushes, 3D scenes, Acrylic, LCD subpixel text).
    pub(super) fn refuse_fragment(&mut self) {
        self.flush_analytic();
    }

    /// Registers `texture` once per scene and optionally attaches an atlas-tile pin token so
    /// retained `GroupContent` fragments keep sampled atlas slots alive.
    fn register_external_texture(&mut self, texture: Rc<GpuTexture>, pin: Option<Rc<()>>) -> Option<u32> {
        if let Some((own, index)) = self
            .textures
            .iter_mut()
            .find(|(own, _)| own.chroma.is_none() && Rc::ptr_eq(&own.texture, &texture))
        {
            if let Some(pin) = pin {
                own.tile_pins.push(pin);
            }
            return Some(*index);
        }
        let (width, height) = (texture.width(), texture.height());
        let result = self.scene_raw().add_external_image_with_identity(
            width,
            height,
            texture.id() | (1u64 << 62),
            texture.version().max(1),
        );
        let (index, resource_id, generation) = self.record(result)?;
        let tile_pins = pin.into_iter().collect();
        self.textures.push((
            SampledTexture {
                texture,
                chroma: None,
                _owner: None,
                frame_lease: std::cell::RefCell::new(None),
                resource_id,
                generation,
                tile_pins,
            },
            index,
        ));
        Some(index)
    }

    /// Registers a direct zero-copy external media texture (single-plane RGB or dual-plane
    /// `PRIMARY` luma + `CHROMA` UV) once per scene, retaining any native platform `owner` and
    /// producer `lease` until GPU queue completion.
    fn register_direct_external_texture(
        &mut self,
        texture: Rc<GpuTexture>,
        chroma: Option<Rc<GpuTexture>>,
        owner: Option<Rc<dyn Any>>,
        lease: Option<FrameLease>,
    ) -> Option<u32> {
        if let Some((own, index)) = self.textures.iter_mut().find(|(own, _)| {
            Rc::ptr_eq(&own.texture, &texture)
                && match (&own.chroma, &chroma) {
                    (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                }
        }) {
            if own._owner.is_none() {
                own._owner = owner;
            }
            if own.frame_lease.borrow().is_none() {
                *own.frame_lease.borrow_mut() = lease;
            }
            return Some(*index);
        }
        let (width, height) = (texture.width(), texture.height());
        let result = self.scene_raw().add_external_image_with_identity(
            width,
            height,
            texture.id() | (1u64 << 62),
            texture.version().max(1),
        );
        let (index, resource_id, generation) = self.record(result)?;
        self.textures.push((
            SampledTexture {
                texture,
                chroma,
                _owner: owner,
                frame_lease: std::cell::RefCell::new(lease),
                resource_id,
                generation,
                tile_pins: Vec::new(),
            },
            index,
        ));
        Some(index)
    }

    /// Registers `texture` as an external image sampled by the current scene.
    pub(super) fn sampled_texture(&mut self, texture: &Rc<GpuTexture>, opaque: bool) -> Option<SceneImage> {
        let index = self.register_external_texture(texture.clone(), None)?;
        let (width, height) = (texture.width(), texture.height());
        Some(SceneImage::full(index, width, height, width * 4, true, opaque))
    }

    /// Pushes an isolated offscreen layer bounded to `bounds` in device pixels.
    pub(super) fn push_isolated_layer(&mut self, bounds: Rect) {
        self.mark_has_effects();
        let layer = progpu_native_scene_layer {
            struct_size: std::mem::size_of::<progpu_native_scene_layer>() as u32,
            flags: PROGPU_NATIVE_SCENE_LAYER_BOUNDS,
            bounds: image_rect(bounds),
            opacity: 1.0,
            blend_mode: PROGPU_NATIVE_BLEND_SRC_OVER,
            mask_resource_index: NO_INDEX,
            effect_resource_index: NO_INDEX,
            content_revision: 0,
            composite_revision: 0,
            reserved0: 0,
            reserved1: 0,
        };
        let result = self.scene().push_layer(&layer);
        self.record(result);
    }

    #[cfg(not(target_os = "emscripten"))]
    pub(crate) fn with_pipelined_target(mut self, format: crate::device::TargetFormat) -> Self {
        self.pipelined_target = Some(format);
        self
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub(crate) fn with_metal_target(self) -> Self {
        self.with_pipelined_target(crate::device::TargetFormat::Bgra8)
    }

    #[cfg(not(target_os = "emscripten"))]
    pub(crate) fn with_band_clear(mut self) -> Self {
        self.defer_frame_clear_to_scene = true;
        self
    }

    #[cfg(not(target_os = "emscripten"))]
    pub(crate) fn set_present_blit(&mut self, blit: crate::gpu::PresentBlit) {
        self.present_blit = Some(blit);
    }

    #[cfg(target_os = "emscripten")]
    pub(crate) fn with_browser_target(mut self, format: crate::device::TargetFormat) -> Self {
        self.browser_target = Some(format);
        self.target_format = format;
        self
    }

    #[cfg(target_os = "emscripten")]
    pub(crate) fn with_target_format(mut self, format: crate::device::TargetFormat) -> Self {
        self.target_format = format;
        self
    }

    #[cfg(target_os = "emscripten")]
    pub(crate) fn try_set_browser_present_copy(
        &mut self,
        blit: crate::gpu::BrowserPresentBlit,
        format: crate::device::TargetFormat,
    ) -> bool {
        if self.browser_target != Some(format) {
            return false;
        }
        if !self.current.transform.is_identity()
            || self.current.clip_rect.is_some()
            || self.current.mask != NO_INDEX
            || self.clip_region.is_some()
            || !self.layers.is_empty()
            || !self.effects.is_empty()
            || !self.perspectives.is_empty()
            || !self.pending_bg.primitives.is_empty()
            || !self.pending_analytic.primitives.is_empty()
            || !self.pending_rrect4.primitives.is_empty()
            || !self.deferred_fg_analytic.is_empty()
            || !self.pending_glyphs.glyphs.is_empty()
            || !self.deferred_fg_glyphs.is_empty()
            || self.scene.as_ref().is_none_or(|scene| scene.command_count() != 0)
        {
            return false;
        }
        self.frame_clear = None;
        self.browser_present_copy = Some(blit);
        true
    }

    /// The recorded scene and the first error of the recording, if any.
    pub fn finish(mut self) -> (SceneBuilder, Option<SceneBuildError>) {
        self.flush_analytic();
        (self.scene.take().expect("the scene of the context"), self.error.take())
    }

    fn scene_raw(&mut self) -> &mut SceneBuilder {
        self.scene.as_mut().expect("the scene of a disposed context")
    }

    fn flush_pending_rrect4_only(&mut self) {
        if self.pending_rrect4.primitives.is_empty() {
            return;
        }
        let Some(scene) = self.scene.as_mut() else {
            self.pending_rrect4.primitives.clear();
            self.pending_rrect4.brushes.clear();
            return;
        };
        let state = self.pending_rrect4.state;
        let bounds = self.pending_rrect4.bounds;
        let result = scene.draw_geometry(
            &self.pending_rrect4.primitives,
            &self.pending_rrect4.brushes,
            image_rect(bounds),
            state,
        );
        self.pending_rrect4.primitives.clear();
        self.pending_rrect4.brushes.clear();
        self.record(result);
    }

    fn flush_pending_analytic_only(&mut self) {
        self.flush_pending_rrect4_only();
        if self.pending_analytic.primitives.is_empty() {
            return;
        }
        let Some(scene) = self.scene.as_mut() else {
            self.pending_analytic.primitives.clear();
            self.pending_analytic.brushes.clear();
            return;
        };
        let state = self.pending_analytic.state;
        let bounds = self.pending_analytic.bounds;
        let result = scene.draw_analytic(
            &self.pending_analytic.primitives,
            &self.pending_analytic.brushes,
            image_rect(bounds),
            state,
        );
        self.pending_analytic.primitives.clear();
        self.pending_analytic.brushes.clear();
        self.record(result);
    }

    fn flush_pending_glyphs_only(&mut self) {
        if self.pending_glyphs.glyphs.is_empty() {
            return;
        }
        let Some(scene) = self.scene.as_mut() else {
            self.pending_glyphs.glyphs.clear();
            self.pending_glyphs.clear_bounds();
            return;
        };
        let resource = self.pending_glyphs.resource;
        let state = self.pending_glyphs.state;
        let style = self.pending_glyphs.style;
        let scale = self.pending_glyphs.atlas_to_logical_scale;
        let bounds = self.pending_glyphs.bounds;
        let result = scene.draw_compact_glyph_run(
            resource,
            &self.pending_glyphs.glyphs,
            scale,
            image_rect(bounds),
            state,
            style,
        );
        self.pending_glyphs.glyphs.clear();
        self.pending_glyphs.clear_bounds();
        self.record(result);
    }

    fn flush_analytic(&mut self) {
        // 1. Emit coalesced tile backgrounds first.
        if !self.pending_rrect4.primitives.is_empty() {
            self.flush_pending_rrect4_only();
        }
        if !self.pending_bg.primitives.is_empty() {
            if let Some(scene) = self.scene.as_mut() {
                let state = self.pending_bg.state;
                let bounds = self.pending_bg.bounds;
                let result = scene.draw_analytic(
                    &self.pending_bg.primitives,
                    &self.pending_bg.brushes,
                    image_rect(bounds),
                    state,
                );
                self.pending_bg.primitives.clear();
                self.pending_bg.brushes.clear();
                self.record(result);
            } else {
                self.pending_bg.primitives.clear();
                self.pending_bg.brushes.clear();
            }
        }
        // 2. Emit deferred foreground analytic draws, then the active analytic batch.
        if !self.deferred_fg_analytic.is_empty() {
            let mut deferred = std::mem::take(&mut self.deferred_fg_analytic);
            let mut prims = std::mem::take(&mut self.deferred_fg_primitives);
            let mut brushes = std::mem::take(&mut self.deferred_fg_brushes);
            for cmd in &deferred {
                let s = cmd.start as usize;
                let e = s + cmd.len as usize;
                if let Some(scene) = self.scene.as_mut() {
                    let result = scene.draw_analytic(&prims[s..e], &brushes[s..e], image_rect(cmd.bounds), cmd.state);
                    self.record(result);
                }
            }
            deferred.clear();
            prims.clear();
            brushes.clear();
            self.deferred_fg_analytic = deferred;
            self.deferred_fg_primitives = prims;
            self.deferred_fg_brushes = brushes;
        }
        self.flush_pending_analytic_only();
        // 3. Emit deferred foreground glyph draws, then the active glyph batch.
        if !self.deferred_fg_glyphs.is_empty() {
            let mut deferred = std::mem::take(&mut self.deferred_fg_glyphs);
            let mut glyphs = std::mem::take(&mut self.deferred_glyph_buf);
            for cmd in &deferred {
                let s = cmd.start as usize;
                let e = s + cmd.len as usize;
                if let Some(scene) = self.scene.as_mut() {
                    let result = scene.draw_compact_glyph_run(
                        cmd.resource,
                        &glyphs[s..e],
                        cmd.atlas_to_logical_scale,
                        image_rect(cmd.bounds),
                        cmd.state,
                        cmd.style,
                    );
                    self.record(result);
                }
            }
            deferred.clear();
            glyphs.clear();
            self.deferred_fg_glyphs = deferred;
            self.deferred_glyph_buf = glyphs;
        }
        self.flush_pending_glyphs_only();
        self.fg_bounds.clear();
        self.deferred_glyph_bounds.clear();
    }

    fn scene(&mut self) -> &mut SceneBuilder {
        self.flush_analytic();
        self.scene.as_mut().expect("the scene of a disposed context")
    }

    fn record<T>(&mut self, result: Result<T, SceneBuildError>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(error) => {
                self.error.get_or_insert(error);
                None
            }
        }
    }

    /// The state resource of the current transform and clips, added once per change.
    fn state(&mut self) -> Option<u32> {
        if self.current.transform.is_identity() {
            return self.glyph_state();
        }
        if let Some(index) = self.state {
            return Some(index);
        }
        let index = self.add_state(self.current.transform)?;
        self.state = Some(index);
        Some(index)
    }

    /// The state resource of the current clips under the identity transform, added once per
    /// change: the clips of a state are in the coordinates of the target.
    fn glyph_state(&mut self) -> Option<u32> {
        if let Some(index) = self.glyph_state {
            return Some(index);
        }
        let index = self.add_state(Matrix::IDENTITY)?;
        self.glyph_state = Some(index);
        Some(index)
    }

    fn add_state(&mut self, transform: Matrix) -> Option<u32> {
        self.add_state_with_mask(transform, self.current.mask)
    }

    fn add_state_with_mask(&mut self, transform: Matrix, mask: u32) -> Option<u32> {
        self.add_state_with_mask_and_clip(transform, mask, self.current.clip_rect)
    }

    fn resolve_analytic_mask(&mut self) -> Option<u32> {
        if self.current.mask != PENDING_ANALYTIC_MASK {
            return Some(self.current.mask);
        }
        let masks = std::mem::take(&mut self.analytic);
        let result = match masks.len() {
            0 => Ok(NO_INDEX),
            1 => self.scene_raw().add_rounded_rectangle_mask(&masks[0]),
            _ => self.scene_raw().add_analytic_mask_chain(&masks),
        };
        self.analytic = masks;
        let index = self.record(result)?;
        self.current.mask = index;
        Some(index)
    }

    fn add_state_with_mask_and_clip(&mut self, transform: Matrix, mask: u32, clip_rect: Option<Rect>) -> Option<u32> {
        let mask = if mask == PENDING_ANALYTIC_MASK {
            self.resolve_analytic_mask()?
        } else {
            mask
        };
        let mut state = SceneBuilder::identity_state();
        state.transform = affine(&transform);
        state.opacity = 1.0;
        if let Some(clip) = clip_rect {
            state.flags |= PROGPU_NATIVE_SCENE_STATE_CLIP_RECT;
            state.clip_rect = image_rect(clip);
        }
        if mask != NO_INDEX {
            state.flags |= PROGPU_NATIVE_SCENE_STATE_MASK;
            state.mask_resource_index = mask;
        }
        let result = self.scene_raw().add_state(&state);
        self.record(result)
    }

    fn analytic_clips_strictly_contain(&self, bounds: Rect) -> bool {
        if self.current.mask == NO_INDEX || self.analytic.is_empty() || !has_area(bounds) {
            return false;
        }
        let bx0 = bounds.x;
        let by0 = bounds.y;
        let bx1 = bounds.x + bounds.width;
        let by1 = bounds.y + bounds.height;
        const MARGIN: f64 = 0.5;
        for m in &self.analytic {
            if m.opacity < 1.0 || m.transform.m12 != 0.0 || m.transform.m21 != 0.0 || m.transform.m11 <= 0.0 || m.transform.m22 <= 0.0 {
                return false;
            }
            let sx = f64::from(m.transform.m11);
            let sy = f64::from(m.transform.m22);
            let tx = f64::from(m.transform.m31);
            let ty = f64::from(m.transform.m32);
            let cx0 = f64::from(m.bounds.x) * sx + tx;
            let cy0 = f64::from(m.bounds.y) * sy + ty;
            let cx1 = f64::from(m.bounds.x + m.bounds.width) * sx + tx;
            let cy1 = f64::from(m.bounds.y + m.bounds.height) * sy + ty;
            if bx0 < cx0 + MARGIN || by0 < cy0 + MARGIN || bx1 > cx1 - MARGIN || by1 > cy1 - MARGIN {
                return false;
            }
            let rx = [
                f64::from(m.corner_radii_x[0]) * sx,
                f64::from(m.corner_radii_x[1]) * sx,
                f64::from(m.corner_radii_x[2]) * sx,
                f64::from(m.corner_radii_x[3]) * sx,
            ];
            let ry = [
                f64::from(m.corner_radii_y[0]) * sy,
                f64::from(m.corner_radii_y[1]) * sy,
                f64::from(m.corner_radii_y[2]) * sy,
                f64::from(m.corner_radii_y[3]) * sy,
            ];
            // Exact quarter-ellipse containment test for each rounded corner.
            let corner_outside = |dx: f64, dy: f64, r_x: f64, r_y: f64| -> bool {
                if r_x <= 0.0 || r_y <= 0.0 || dx <= 0.0 || dy <= 0.0 {
                    return false;
                }
                let nx = dx / r_x;
                let ny = dy / r_y;
                nx * nx + ny * ny > 1.0
            };
            // Top-left corner
            if corner_outside((cx0 + rx[0]) - (bx0 - MARGIN), (cy0 + ry[0]) - (by0 - MARGIN), rx[0], ry[0]) {
                return false;
            }
            // Top-right corner
            if corner_outside((bx1 + MARGIN) - (cx1 - rx[1]), (cy0 + ry[1]) - (by0 - MARGIN), rx[1], ry[1]) {
                return false;
            }
            // Bottom-right corner
            if corner_outside((bx1 + MARGIN) - (cx1 - rx[2]), (by1 + MARGIN) - (cy1 - ry[2]), rx[2], ry[2]) {
                return false;
            }
            // Bottom-left corner
            if corner_outside((cx0 + rx[3]) - (bx0 - MARGIN), (by1 + MARGIN) - (cy1 - ry[3]), rx[3], ry[3]) {
                return false;
            }
        }
        true
    }

    fn unclipped_identity_state(&mut self) -> Option<u32> {
        if let Some(index) = self.unclipped_identity_state {
            return Some(index);
        }
        let mut state = SceneBuilder::identity_state();
        state.opacity = 1.0;
        let result = self.scene_raw().add_state(&state);
        let index = self.record(result)?;
        self.unclipped_identity_state = Some(index);
        Some(index)
    }

    #[inline]
    fn rect_contains_box(clip: Rect, bounds: Rect, margin: f64) -> bool {
        has_area(bounds)
            && bounds.x - margin >= clip.x
            && bounds.y - margin >= clip.y
            && bounds.x + bounds.width + margin <= clip.x + clip.width
            && bounds.y + bounds.height + margin <= clip.y + clip.height
    }

    fn clip_rect_contains_box(&self, bounds: Rect, margin: f64) -> bool {
        match self.current.clip_rect {
            None => true,
            Some(clip) => Self::rect_contains_box(clip, bounds, margin),
        }
    }

    /// Resolves how `bounds` intersects the active multi-rect `clip_region` (intersected with
    /// `self.current.clip_rect`). Only called when `self.clip_region.is_some()`.
    fn region_hits(&self, bounds: Rect) -> RegionHits {
        let Some(rects) = self.clip_region.as_deref() else {
            return match self.current.clip_rect {
                Some(clip) if rects_intersect(bounds, clip) => RegionHits::Single(clip),
                Some(_) => RegionHits::Empty,
                None => RegionHits::Empty,
            };
        };
        let mut first: Option<Rect> = None;
        let mut many: Option<Vec<Rect>> = None;
        for &r in rects {
            let eff = match self.current.clip_rect {
                Some(c) => intersect(c, r),
                None => r,
            };
            if !has_area(eff) || !rects_intersect(bounds, eff) {
                continue;
            }
            if let Some(list) = many.as_mut() {
                list.push(eff);
            } else if let Some(prev) = first {
                let mut list = Vec::with_capacity(rects.len());
                list.push(prev);
                list.push(eff);
                many = Some(list);
            } else {
                first = Some(eff);
            }
        }
        if let Some(list) = many {
            RegionHits::Many(list)
        } else if let Some(single) = first {
            RegionHits::Single(single)
        } else {
            RegionHits::Empty
        }
    }

    /// Runs `f` once for each disjoint rectangle in `hits` with `clip_region` temporarily cleared
    /// and `current.clip_rect` set to that rectangle.
    fn with_region_slices(&mut self, hits: Vec<Rect>, mut f: impl FnMut(&mut Self)) {
        let saved_region = self.clip_region.take();
        let saved_clip = self.current.clip_rect;
        for r in hits {
            self.current.clip_rect = Some(r);
            self.changed();
            f(self);
        }
        self.current.clip_rect = saved_clip;
        self.clip_region = saved_region;
        self.changed();
    }

    fn state_for_bounds_with_clip(&mut self, bounds: Rect, clip_override: Option<Rect>) -> Option<u32> {
        let Some(eff_clip) = clip_override else {
            return self.state_for_bounds(bounds);
        };
        if self.current.transform.is_identity() {
            return self.glyph_state_for_bounds_with_clip(bounds, 0.5, Some(eff_clip));
        }
        let clip_ok = Self::rect_contains_box(eff_clip, bounds, 0.5);
        let unmasked = self.analytic_clips_strictly_contain(bounds);
        if clip_ok {
            let mask = if unmasked { NO_INDEX } else { self.current.mask };
            if mask == NO_INDEX {
                if let Some(index) = self.state_unmasked {
                    return Some(index);
                }
            } else if let Some(index) = self.state_masked_unclipped {
                return Some(index);
            }
            let index = self.add_state_with_mask_and_clip(self.current.transform, mask, None)?;
            if mask != NO_INDEX {
                self.state_masked_unclipped = Some(index);
            }
            return Some(index);
        }
        if let Some((cached_clip, st, st_unmasked, _, _)) = self.override_clip_cache {
            if cached_clip == eff_clip {
                if let Some(index) = if unmasked { st_unmasked } else { st } {
                    return Some(index);
                }
            } else {
                self.override_clip_cache = Some((eff_clip, None, None, None, None));
            }
        } else {
            self.override_clip_cache = Some((eff_clip, None, None, None, None));
        }
        let mask = if unmasked { NO_INDEX } else { self.current.mask };
        let index = self.add_state_with_mask_and_clip(self.current.transform, mask, Some(eff_clip))?;
        if let Some((_, ref mut st, ref mut st_unmasked, _, _)) = self.override_clip_cache {
            if unmasked {
                *st_unmasked = Some(index);
            } else {
                *st = Some(index);
            }
        }
        Some(index)
    }

    fn glyph_state_for_bounds_with_clip(&mut self, bounds: Rect, margin: f64, clip_override: Option<Rect>) -> Option<u32> {
        let Some(eff_clip) = clip_override else {
            return self.glyph_state_for_bounds_with_margin(bounds, margin);
        };
        let mask_ok = self.current.mask == NO_INDEX || self.analytic_clips_strictly_contain(bounds);
        let clip_ok = Self::rect_contains_box(eff_clip, bounds, margin);
        if mask_ok && clip_ok {
            return self.unclipped_identity_state();
        }
        if self.current.mask != NO_INDEX && clip_ok {
            if let Some(index) = self.glyph_state_masked_unclipped {
                return Some(index);
            }
            let index = self.add_state_with_mask_and_clip(Matrix::IDENTITY, self.current.mask, None)?;
            self.glyph_state_masked_unclipped = Some(index);
            return Some(index);
        }
        if let Some((cached_clip, _, _, gl, gl_unmasked)) = self.override_clip_cache {
            if cached_clip == eff_clip {
                if let Some(index) = if mask_ok { gl_unmasked } else { gl } {
                    return Some(index);
                }
            } else {
                self.override_clip_cache = Some((eff_clip, None, None, None, None));
            }
        } else {
            self.override_clip_cache = Some((eff_clip, None, None, None, None));
        }
        let mask = if mask_ok { NO_INDEX } else { self.current.mask };
        let index = self.add_state_with_mask_and_clip(Matrix::IDENTITY, mask, Some(eff_clip))?;
        if let Some((_, _, _, ref mut gl, ref mut gl_unmasked)) = self.override_clip_cache {
            if mask_ok {
                *gl_unmasked = Some(index);
            } else {
                *gl = Some(index);
            }
        }
        Some(index)
    }

    fn state_for_bounds(&mut self, bounds: Rect) -> Option<u32> {
        if self.current.transform.is_identity() {
            return self.glyph_state_for_bounds(bounds);
        }
        let clip_ok = self.current.clip_rect.is_some() && self.clip_rect_contains_box(bounds, 0.5);
        if self.analytic_clips_strictly_contain(bounds) {
            if let Some(index) = self.state_unmasked {
                return Some(index);
            }
            let index = self.add_state_with_mask_and_clip(
                self.current.transform,
                NO_INDEX,
                if clip_ok { None } else { self.current.clip_rect },
            )?;
            if !clip_ok {
                self.state_unmasked = Some(index);
            }
            return Some(index);
        }
        if self.current.mask != NO_INDEX && clip_ok {
            if let Some(index) = self.state_masked_unclipped {
                return Some(index);
            }
            let index = self.add_state_with_mask_and_clip(self.current.transform, self.current.mask, None)?;
            self.state_masked_unclipped = Some(index);
            return Some(index);
        }
        self.state()
    }

    fn glyph_state_for_bounds_with_margin(&mut self, bounds: Rect, margin: f64) -> Option<u32> {
        let mask_ok = self.current.mask == NO_INDEX || self.analytic_clips_strictly_contain(bounds);
        let clip_ok = self.clip_rect_contains_box(bounds, margin);
        if mask_ok && clip_ok {
            return self.unclipped_identity_state();
        }
        if self.current.mask != NO_INDEX && mask_ok {
            if let Some(index) = self.glyph_state_unmasked {
                return Some(index);
            }
            let index = self.add_state_with_mask(Matrix::IDENTITY, NO_INDEX)?;
            self.glyph_state_unmasked = Some(index);
            return Some(index);
        }
        if self.current.mask != NO_INDEX && clip_ok && self.current.clip_rect.is_some() {
            if let Some(index) = self.glyph_state_masked_unclipped {
                return Some(index);
            }
            let index = self.add_state_with_mask_and_clip(Matrix::IDENTITY, self.current.mask, None)?;
            self.glyph_state_masked_unclipped = Some(index);
            return Some(index);
        }
        self.glyph_state()
    }

    fn glyph_state_for_bounds(&mut self, bounds: Rect) -> Option<u32> {
        self.glyph_state_for_bounds_with_margin(bounds, 0.5)
    }

    fn clipped_out(&self, bounds: Rect) -> bool {
        if let Some(clip) = self.current.clip_rect {
            let hit = intersect(bounds, clip);
            if !has_area(hit) {
                return true;
            }
        }
        if let Some(rects) = self.clip_region.as_deref() {
            return !rects.iter().any(|r| rects_intersect(bounds, *r));
        }
        false
    }

    fn transform_changed(&mut self) {
        self.state = None;
        self.state_unmasked = None;
        self.state_masked_unclipped = None;
        if let Some((_, ref mut st, ref mut st_unmasked, _, _)) = self.override_clip_cache {
            *st = None;
            *st_unmasked = None;
        }
    }

    fn changed(&mut self) {
        self.state = None;
        self.glyph_state = None;
        self.state_unmasked = None;
        self.glyph_state_unmasked = None;
        self.state_masked_unclipped = None;
        self.glyph_state_masked_unclipped = None;
        self.override_clip_cache = None;
    }

    /// Whether text is drawn aliased: the text options pushed last, then the render options,
    /// as the other backends resolve them. Everything else is greyscale antialiasing.
    fn aliased_text(&self) -> bool {
        let text = self.text_options.last().map(|options| options.text_rendering_mode).unwrap_or_default();
        let render = self.render_options.last().copied().unwrap_or_default();
        match (text, render.text_rendering_mode) {
            (TextRenderingMode::Alias, _) | (TextRenderingMode::Unspecified, TextRenderingMode::Alias) => true,
            (TextRenderingMode::Unspecified, TextRenderingMode::Unspecified) => render.edge_mode == EdgeMode::Aliased,
            _ => false,
        }
    }

    /// The text style of a colour, added to the scene once.
    fn text_style(&mut self, color: progpu_native_color, aliased: bool, coverage_transfer: u32) -> Option<u32> {
        let key = ([color.r.to_bits(), color.g.to_bits(), color.b.to_bits(), color.a.to_bits()], aliased, coverage_transfer);
        if let Some(index) = self.text_styles.get(&key) {
            return Some(index);
        }
        let style = progpu_native_scene_text_style {
            color,
            text_rendering_mode: if aliased { PROGPU_NATIVE_SCENE_TEXT_ALIASED } else { PROGPU_NATIVE_SCENE_TEXT_GRAYSCALE },
            coverage_transfer,
            reserved1: 0,
            reserved2: 0,
        };
        let result = self.scene_raw().add_text_style(&style);
        let index = self.record(result)?;
        self.text_styles.insert(key, index);
        Some(index)
    }

    /// Draws color/bitmap glyphs (`COLR`/`CPAL`, `sbix`, `CBDT`/`CBLC`) in a run whose face
    /// carries color tables. Returns `true` if every glyph in the run was handled here, or `false`
    /// if the run had no color glyphs and should fall through to the normal monochrome glyph atlas.
    fn draw_color_run(&mut self, run: &ProGpuGlyphRun, color: progpu_native_color) -> bool {
        let Some(font) = run.font() else { return false };
        if !font.face.has_color_tables() {
            return false;
        }
        let em_size = ferroui_rendering_contracts::platform::IGlyphRunImpl::font_rendering_em_size(run);
        if !(em_size.is_finite() && em_size > 0.0) {
            return true;
        }
        let origin = ferroui_rendering_contracts::platform::IGlyphRunImpl::baseline_origin(run);
        let transform = self.current.transform;
        let device_scale = transform.m11.hypot(transform.m12).max(transform.m21.hypot(transform.m22));
        let target_ppem = (em_size * device_scale.max(1.0)) as f32;
        let fg_opacity = f64::from(color.a.clamp(0.0, 1.0));
        let fg_color = Color::from_argb(
            (color.a.clamp(0.0, 1.0) * 255.0).round() as u8,
            (color.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (color.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (color.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        );

        let mut drew_any_color = false;
        let mut fallback_outline_indices: Vec<usize> = Vec::new();
        for (idx, glyph) in run.glyphs().iter().enumerate() {
            if font.face.has_colr() {
                if let Some(draws) = font.face.colr_v1_draws(glyph.glyph) {
                    drew_any_color = true;
                    let scale = em_size / f64::from(font.face.units_per_em().max(1));
                    let bx = origin.x + f64::from(glyph.x);
                    let by = origin.y + f64::from(glyph.y);
                    let to_canvas = Matrix::new(scale, 0.0, 0.0, -scale, bx, by);
                    self.draw_colr_v1_glyph(run, &draws, to_canvas, fg_color, fg_opacity);
                    continue;
                }
                if let Some(layers) = font.face.colr_layers(glyph.glyph) {
                    drew_any_color = true;
                    for layer in layers {
                        let Some(path) = run.single_glyph_path(layer.glyph, glyph.x, glyph.y) else {
                            continue;
                        };
                        let layer_color = match layer.color {
                            Some(c) => Color::from_argb((f64::from(c.a) * fg_opacity).round() as u8, c.r, c.g, c.b),
                            None => fg_color,
                        };
                        if layer_color.a > 0 {
                            let brush = ImmutableSolidColorBrush::new(layer_color);
                            self.fill_path(&path, &brush);
                        }
                    }
                    continue;
                }
            }
            if font.face.has_sbix() || font.face.has_cbdt() {
                if let Some(bmp) = font.face.bitmap_glyph(glyph.glyph, target_ppem) {
                    drew_any_color = true;
                    let size = bmp.bitmap.pixel_size();
                    let scale_x = em_size / f64::from(bmp.ppem_x.max(1.0));
                    let scale_y = em_size / f64::from(bmp.ppem_y.max(1.0));
                    let dest_rect = Rect::new(
                        origin.x + f64::from(glyph.x) + f64::from(bmp.bearing_x) * scale_x,
                        origin.y + f64::from(glyph.y) - f64::from(bmp.bearing_y) * scale_y,
                        f64::from(size.width) * scale_x,
                        f64::from(size.height) * scale_y,
                    );
                    let src_rect = Rect::new(0.0, 0.0, f64::from(size.width), f64::from(size.height));
                    self.draw_bitmap(bmp.bitmap.as_ref(), fg_opacity, src_rect, dest_rect);
                    continue;
                }
            }
            fallback_outline_indices.push(idx);
        }

        if !drew_any_color {
            return false;
        }
        // Mixed color + monochrome glyphs in the same run: draw remaining monochrome outline glyphs.
        if !fallback_outline_indices.is_empty() && fg_color.a > 0 {
            let brush = ImmutableSolidColorBrush::new(fg_color);
            for idx in fallback_outline_indices {
                let glyph = run.glyphs()[idx];
                if let Some(path) = run.single_glyph_path(glyph.glyph, glyph.x, glyph.y) {
                    self.fill_path(&path, &brush);
                }
            }
        }
        true
    }

    fn draw_colr_v1_glyph(
        &mut self,
        run: &ProGpuGlyphRun,
        draws: &[crate::color_glyph::ColrV1Draw],
        to_canvas: Matrix,
        fg_color: Color,
        fg_opacity: f64,
    ) {
        use crate::color_glyph::{ColrV1Fill, ColrV1Stop};
        use ferroui_rendering_contracts::media::immutable::{
            ImmutableConicGradientBrush, ImmutableGradientStop, ImmutableLinearGradientBrush,
            ImmutableRadialGradientBrush, ImmutableTransform,
        };
        use ferroui_rendering_contracts::{RelativePoint, RelativeScalar, RelativeUnit};

        let spread_of = |code: u8| match code {
            1 => GradientSpreadMethod::Repeat,
            2 => GradientSpreadMethod::Reflect,
            _ => GradientSpreadMethod::Pad,
        };
        let resolve_stops = |stops: &[ColrV1Stop]| -> Vec<ImmutableGradientStop> {
            stops
                .iter()
                .map(|s| {
                    let base = s.color.unwrap_or(fg_color);
                    let a = (f64::from(base.a) * s.alpha).round().clamp(0.0, 255.0) as u8;
                    ImmutableGradientStop::new(s.offset, Color::from_argb(a, base.r, base.g, base.b))
                })
                .collect()
        };
        let saved = self.current.transform;
        self.set_transform(to_canvas * saved);
        for draw in draws {
            let Some(path) = run.single_glyph_design_path(draw.glyph, draw.glyph_transform) else {
                continue;
            };
            let paint_xform = (!draw.paint_transform.is_identity())
                .then(|| Rc::new(ImmutableTransform::new(draw.paint_transform)));
            match &draw.fill {
                ColrV1Fill::Solid { color, alpha } => {
                    let base = color.unwrap_or(fg_color);
                    let a = (f64::from(base.a) * alpha * fg_opacity).round().clamp(0.0, 255.0) as u8;
                    if a > 0 {
                        let brush = ImmutableSolidColorBrush::new(Color::from_argb(a, base.r, base.g, base.b));
                        self.fill_path(&path, &brush);
                    }
                }
                ColrV1Fill::Linear { p0, p1, spread, stops } => {
                    let grad_stops = resolve_stops(stops);
                    let brush = ImmutableLinearGradientBrush::new(
                        &grad_stops,
                        fg_opacity,
                        paint_xform,
                        Some(RelativePoint::new(0.0, 0.0, RelativeUnit::Absolute)),
                        spread_of(*spread),
                        Some(RelativePoint::new(p0.0, p0.1, RelativeUnit::Absolute)),
                        Some(RelativePoint::new(p1.0, p1.1, RelativeUnit::Absolute)),
                        None,
                    );
                    self.fill_path(&path, &brush);
                }
                ColrV1Fill::Radial { c0, r0, c1, r1, spread, stops } => {
                    let mut grad_stops = resolve_stops(stops);
                    let r = r1.max(*r0).max(1e-3);
                    if *r0 > 0.0 && *r1 > *r0 {
                        let frac = *r0 / *r1;
                        for stop in &mut grad_stops {
                            *stop = ImmutableGradientStop::new(frac + stop.offset() * (1.0 - frac), stop.color());
                        }
                    }
                    let brush = ImmutableRadialGradientBrush::new(
                        &grad_stops,
                        fg_opacity,
                        paint_xform,
                        Some(RelativePoint::new(0.0, 0.0, RelativeUnit::Absolute)),
                        spread_of(*spread),
                        Some(RelativePoint::new(c1.0, c1.1, RelativeUnit::Absolute)),
                        Some(RelativePoint::new(c0.0, c0.1, RelativeUnit::Absolute)),
                        Some(RelativeScalar::new(r, RelativeUnit::Absolute)),
                        Some(RelativeScalar::new(r, RelativeUnit::Absolute)),
                        None,
                    );
                    self.fill_path(&path, &brush);
                }
                ColrV1Fill::Sweep { center, start_angle, spread, stops } => {
                    let grad_stops = resolve_stops(stops);
                    let brush = ImmutableConicGradientBrush::new(
                        &grad_stops,
                        fg_opacity,
                        paint_xform,
                        Some(RelativePoint::new(0.0, 0.0, RelativeUnit::Absolute)),
                        spread_of(*spread),
                        Some(RelativePoint::new(center.0, center.1, RelativeUnit::Absolute)),
                        start_angle + 90.0,
                        None,
                    );
                    self.fill_path(&path, &brush);
                }
            }
        }
        self.set_transform(saved);
    }

    /// Draws a run in one colour from the glyph atlas of the engine.
    fn draw_run(&mut self, run: &ProGpuGlyphRun, color: progpu_native_color) {
        let transform = self.current.transform;
        let origin = ferroui_rendering_contracts::platform::IGlyphRunImpl::baseline_origin(run);
        let aliased = self.aliased_text();
        let hinting = self.text_options.last().map(|options| options.text_hinting_mode);
        let calibrated = !aliased && hinting != Some(TextHintingMode::None);
        let coverage_transfer = if aliased { 0 } else if calibrated {
            text_coverage_transfer(color)
        } else {
            LINEAR_TEXT_COVERAGE_TRANSFER
        };
        let upright = axis_aligned(&transform) && transform.m11 > 0.0 && (transform.m11 - transform.m22).abs() <= 1e-6 * transform.m11;
        let snapped_upright = upright && is_snapped_ui_scale(transform.m11, self.effective_target_scaling());
        // Upright text at standard UI/DPI scales: glyphs at whole device pixels under the identity
        // transform. Continuous zoom scales or rotated/skewed transforms: quantized glyphs in the
        // units of the run, drawn through the transform so zooming reuses atlas rasters.
        let (placement, base, atlas_to_logical_scale) = if snapped_upright {
            let device = transform.transform(origin);
            let base_x = device.x.floor();
            let (base_y, fraction_y) = if run.all_zero_y() {
                ((device.y + 0.5).floor(), 0.0f32)
            } else {
                let by = device.y.floor();
                (by, (device.y - by) as f32)
            };
            let base = Point::new(base_x, base_y);
            if !(base.x.is_finite() && base.y.is_finite()) {
                return;
            }
            let placement =
                Placement::Snapped { scale: transform.m11 as f32, fraction_x: (device.x - base_x) as f32, fraction_y, aliased, calibrated };
            (placement, base, 1.0)
        } else {
            let scale = transform.get_determinant().abs().sqrt();
            let em_size = ferroui_rendering_contracts::platform::IGlyphRunImpl::font_rendering_em_size(run);
            if !(scale.is_finite() && scale > 0.0 && em_size.is_finite() && em_size > 0.0) {
                return;
            }
            let target_px = (em_size * scale).clamp(FREE_MIN_RASTER_EM_PX, FREE_MAX_RASTER_EM_PX);
            let step = (target_px.log2() * FREE_MIP_STEPS_PER_OCTAVE - 1e-6).ceil();
            let pixels_per_em = (2f64.powf(step / FREE_MIP_STEPS_PER_OCTAVE)
                .clamp(FREE_MIN_RASTER_EM_PX, FREE_MAX_RASTER_EM_PX)) as f32;
            (Placement::Free { pixels_per_em, calibrated }, origin, (em_size / f64::from(pixels_per_em)) as f32)
        };
        let tight_bounds = transform_bounds(ferroui_rendering_contracts::platform::IGlyphRunImpl::bounds(run), &transform);
        let bounds = tight_bounds.inflate(1.0);
        if self.clipped_out(bounds) {
            return;
        }
        let Some(font) = run.font() else { return };
        if font.face.has_color_tables() && self.draw_color_run(run, color) {
            return;
        }
        if snapped_upright && self.subpixel_text(aliased) && self.clip_region.is_none()
            && self.draw_lcd_run(run, placement, base, color, coverage_transfer) {
                return;
            }
        let region_clip = if self.clip_region.is_some() {
            match self.region_hits(bounds) {
                RegionHits::Empty => return,
                RegionHits::Single(r) => Some(r),
                RegionHits::Many(hits) => {
                    self.with_region_slices(hits, |ctx| ctx.draw_run(run, color));
                    return;
                }
            }
        } else {
            None
        };
        let Some(state) = (if snapped_upright {
            self.glyph_state_for_bounds_with_clip(bounds, 0.0, region_clip)
        } else {
            self.state_for_bounds_with_clip(bounds, region_clip)
        }) else {
            return;
        };
        let Some(style) = self.text_style(color, aliased, coverage_transfer) else { return };
        let mut remap = std::mem::take(&mut self.glyph_remap);
        run.with_raster(placement, |raster| {
            if raster.glyphs.is_empty() {
                return;
            }
            let result = self.scene_raw().intern_glyph_keys(&font.face, &raster.keys, &mut remap);
            let Some(resource) = self.record(result) else {
                return;
            };

            const MAX_GLYPH_BATCH: usize = 16384;
            const MAX_DEFERRED_GLYPHS: usize = 512;
            if !self.pending_glyphs.glyphs.is_empty()
                && (self.pending_glyphs.resource != resource
                    || self.pending_glyphs.state != state
                    || self.pending_glyphs.style != style
                    || self.pending_glyphs.atlas_to_logical_scale.to_bits() != atlas_to_logical_scale.to_bits()
                    || self.pending_glyphs.glyphs.len() + raster.glyphs.len() > MAX_GLYPH_BATCH)
            {
                if !self.pending_bg.primitives.is_empty() && self.deferred_fg_glyphs.len() < MAX_DEFERRED_GLYPHS {
                    let start = self.deferred_glyph_buf.len() as u32;
                    let len = self.pending_glyphs.glyphs.len() as u32;
                    self.deferred_glyph_buf.extend_from_slice(&self.pending_glyphs.glyphs);
                    self.deferred_fg_glyphs.push(DeferredGlyphs {
                        start,
                        len,
                        resource: self.pending_glyphs.resource,
                        state: self.pending_glyphs.state,
                        style: self.pending_glyphs.style,
                        atlas_to_logical_scale: self.pending_glyphs.atlas_to_logical_scale,
                        bounds: self.pending_glyphs.bounds,
                    });
                    self.deferred_glyph_bounds.add(self.pending_glyphs.bounds);
                    self.pending_glyphs.glyphs.clear();
                    self.pending_glyphs.clear_bounds();
                } else {
                    // Flush pending analytics first so painter's order (analytics -> old glyphs -> new glyphs) is exact.
                    self.flush_analytic();
                }
            }
            if self.pending_glyphs.glyphs.is_empty() {
                self.pending_glyphs.resource = resource;
                self.pending_glyphs.state = state;
                self.pending_glyphs.style = style;
                self.pending_glyphs.atlas_to_logical_scale = atlas_to_logical_scale;
            }
            self.pending_glyphs.add_bounds(tight_bounds);
            self.fg_bounds.add(tight_bounds);
            self.pending_glyphs.glyphs.extend(raster.glyphs.iter().map(|glyph| progpu_native_compact_glyph {
                outline_index: remap[glyph.outline as usize],
                x: (base.x + f64::from(glyph.x)) as f32,
                y: (base.y + f64::from(glyph.y)) as f32,
            }));
        });
        self.glyph_remap = remap;
    }

    /// The brush of the scene for a brush of the base library, over `bounds` (the local box a
    /// relative brush is laid out on). The engine evaluates a brush in the coordinates of the
    /// shape or the path it fills, before the transform of the state. None for a brush that
    /// paints nothing.
    fn brush(&mut self, brush: &dyn IBrush, bounds: Rect) -> Option<u32> {
        if let Some(solid) = brush.as_solid_color_brush() {
            let color = native_color(solid.color(), 1.0);
            let opacity = brush.opacity() as f32;
            let key = ([color.r.to_bits(), color.g.to_bits(), color.b.to_bits(), color.a.to_bits()], opacity.to_bits());
            if let Some(index) = self.solid_brushes.get(&key) {
                return Some(index);
            }
            let result = self.scene_raw().add_solid_brush(color, opacity);
            let index = self.record(result)?;
            self.solid_brushes.insert(key, index);
            return Some(index);
        }
        let (native, stops) = Self::brush_record(brush, bounds)?;
        let result = self.scene_raw().add_brush(&native, &stops);
        self.record(result)
    }

    /// The canonical brush record of the engine for a solid or a gradient brush over `bounds`,
    /// with its gradient stops: what a brush resource and a brush mask hold. None for a brush the
    /// records do not describe (a tile brush) and for a gradient without stops.
    fn brush_record(brush: &dyn IBrush, bounds: Rect) -> Option<(progpu_native_scene_brush, Vec<progpu_native_scene_gradient_stop>)> {
        Self::brush_record_in(brush, bounds, Matrix::IDENTITY)
    }

    fn brush_record_in(
        brush: &dyn IBrush,
        bounds: Rect,
        to_target: Matrix,
    ) -> Option<(progpu_native_scene_brush, Vec<progpu_native_scene_gradient_stop>)> {
        let opacity = brush.opacity();
        if let Some(solid) = brush.as_solid_color_brush() {
            // The record `add_solid_brush` makes.
            // SAFETY: an all-zero brush record is a valid start (the reserved fields stay zero).
            let mut native: progpu_native_scene_brush = unsafe { std::mem::zeroed() };
            native.type_ = PROGPU_NATIVE_SCENE_BRUSH_SOLID;
            native.opacity = opacity as f32;
            native.colors[0] = native_color(solid.color(), 1.0);
            native.coordinate_transform0[0] = 1.0;
            native.coordinate_transform1[1] = 1.0;
            return Some((native, Vec::new()));
        }
        let gradient = brush.as_gradient_brush()?;
        let mut stops: Vec<progpu_native_scene_gradient_stop> = gradient
            .gradient_stops()
            .iter()
            .map(|stop| progpu_native_scene_gradient_stop {
                color: native_color(stop.color(), 1.0),
                offset: stop.offset() as f32,
                reserved0: 0,
                reserved1: 0,
                reserved2: 0,
            })
            .collect();
        if stops.is_empty() {
            return None;
        }
        stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
        // SAFETY: an all-zero brush record is a valid start (the reserved fields stay zero).
        let mut native: progpu_native_scene_brush = unsafe { std::mem::zeroed() };
        native.opacity = opacity as f32;
        native.spread_method = match gradient.spread_method() {
            GradientSpreadMethod::Pad => PROGPU_NATIVE_SCENE_GRADIENT_PAD,
            GradientSpreadMethod::Reflect => PROGPU_NATIVE_SCENE_GRADIENT_REFLECT,
            GradientSpreadMethod::Repeat => PROGPU_NATIVE_SCENE_GRADIENT_REPEAT,
        };
        if native.spread_method == PROGPU_NATIVE_SCENE_GRADIENT_PAD
            && (stops[0].offset < 0.0 || stops[stops.len() - 1].offset > 1.0)
        {
            native.spread_method = PROGPU_NATIVE_SCENE_GRADIENT_PAD_UNIT_INTERVAL;
        }
        native.color_interpolation_mode = PROGPU_NATIVE_SCENE_GRADIENT_INTERPOLATE_SRGB;
        native.stop_count = stops.len() as u32;
        for (index, stop) in stops.iter().take(8).enumerate() {
            native.colors[index] = stop.color;
            if index < 4 {
                native.offsets0[index] = stop.offset;
            } else {
                native.offsets1[index - 4] = stop.offset;
            }
        }
        let to_point = |value: Point| progpu_native_point { x: value.x as f32, y: value.y as f32 };
        if let Some(linear) = brush.as_linear_gradient_brush() {
            native.type_ = PROGPU_NATIVE_SCENE_BRUSH_LINEAR_GRADIENT;
            native.start_point = to_point(linear.start_point().to_pixels_rect(bounds));
            native.end_point = to_point(linear.end_point().to_pixels_rect(bounds));
        } else {
            let radial = brush.as_radial_gradient_brush()?;
            let center = radial.center().to_pixels_rect(bounds);
            let origin = radial.gradient_origin().to_pixels_rect(bounds);
            native.type_ = PROGPU_NATIVE_SCENE_BRUSH_RADIAL_GRADIENT;
            native.start_point = to_point(origin);
            native.center = to_point(center);
            native.radius = radial.radius_x().to_value(bounds.width) as f32;
            native.radius_y = radial.radius_y().to_value(bounds.height) as f32;
        }
        // Evaluation coordinates to brush coordinates: the inverse of the transforms of the
        // brush. Its relative transform acts on the box as a unit square and comes first, its
        // transform acts about its origin in the coordinates of the box.
        let relative = brush
            .relative_transform()
            .filter(|_| bounds.width > 0.0 && bounds.height > 0.0)
            .map(|transform| {
                Matrix::create_translation(-bounds.x, -bounds.y)
                    * Matrix::create_scale(1.0 / bounds.width, 1.0 / bounds.height)
                    * transform.value()
                    * Matrix::create_scale(bounds.width, bounds.height)
                    * Matrix::create_translation(bounds.x, bounds.y)
            })
            .unwrap_or(Matrix::IDENTITY);
        let absolute = brush
            .transform()
            .map(|transform| {
                let origin = brush.transform_origin().to_pixels_rect(bounds);
                Matrix::create_translation(-origin.x, -origin.y) * transform.value() * Matrix::create_translation(origin.x, origin.y)
            })
            .unwrap_or(Matrix::IDENTITY);
        let brush_transform = relative * absolute * to_target;
        let coordinate = brush_transform.try_invert().unwrap_or(Matrix::IDENTITY);
        native.coordinate_transform0 = [coordinate.m11 as f32, coordinate.m21 as f32, coordinate.m31 as f32, 0.0];
        native.coordinate_transform1 = [coordinate.m12 as f32, coordinate.m22 as f32, coordinate.m32 as f32, 0.0];
        Some((native, stops))
    }

    /// True when ProGPU.Native's `fast_rrect4` (`GpuSolidBoxInstance`) path is guaranteed to handle
    /// per-corner 4-radius `DRAW_GEOMETRY` analytically instead of falling back to uniform max radius.
    #[inline]
    fn can_use_fast_rrect4(&self) -> bool {
        #[cfg(any(not(target_os = "emscripten"), test))]
        let in_fragment = self.groups.as_ref().is_some_and(|groups| groups.fragment.is_some());
        #[cfg(all(target_os = "emscripten", not(test)))]
        let in_fragment = false;
        let has_textured_mask = self.current.mask != NO_INDEX && self.analytic.is_empty();
        self.layers.is_empty()
            && !in_fragment
            && !has_textured_mask
            && self.analytic.len() < PROGPU_NATIVE_SCENE_MAX_ANALYTIC_MASKS as usize
    }

    /// Recognizes a non-uniform circular rounded rectangle whose rounded corners all share one
    /// uniform radius `r` and lie on one corner or two adjacent corners so it can be rendered as
    /// a single uniform analytic `RoundedRect` clipped to `rrect.rect` (even inside layers/fragments).
    fn clipped_uniform_rrect(rrect: &RoundedRect) -> Option<(Rect, f64)> {
        let local = rrect.rect;
        if !(has_area(local) && local.width.is_finite() && local.height.is_finite()) {
            return None;
        }
        let rs = [
            rrect.radii_top_left,
            rrect.radii_top_right,
            rrect.radii_bottom_right,
            rrect.radii_bottom_left,
        ];
        let mut r = 0.0f64;
        let mut mask = 0u8;
        for (idx, v) in rs.iter().enumerate() {
            let tol = (v.x.max(v.y) * 1e-3).max(1e-4);
            if (v.x - v.y).abs() > tol {
                return None;
            }
            let c = 0.5 * (v.x + v.y);
            if c > 1e-4 {
                if r == 0.0 {
                    r = c;
                } else if (c - r).abs() > tol {
                    return None;
                }
                mask |= 1u8 << idx;
            }
        }
        if r <= 1e-4 || mask == 0 || mask == 0b1111 {
            return None;
        }
        let (ext_l, ext_t, ext_r, ext_b) = match mask {
            0b0001 => (0.0, 0.0, r, r), // TL only
            0b0010 => (r, 0.0, 0.0, r), // TR only
            0b0100 => (r, r, 0.0, 0.0), // BR only
            0b1000 => (0.0, r, r, 0.0), // BL only
            0b0011 => (0.0, 0.0, 0.0, r), // TL + TR
            0b0110 => (r, 0.0, 0.0, 0.0), // TR + BR
            0b1100 => (0.0, r, 0.0, 0.0), // BR + BL
            0b1001 => (0.0, 0.0, r, 0.0), // BL + TL
            _ => return None,
        };
        let expanded = Rect::new(
            local.x - ext_l,
            local.y - ext_t,
            local.width + ext_l + ext_r,
            local.height + ext_t + ext_b,
        );
        if r > expanded.width.min(expanded.height) * 0.5 + 1e-4 {
            return None;
        }
        Some((expanded, r))
    }

    /// Pushes an exact device-space axis-aligned clip rectangle without round-tripping through
    /// local coordinates (eliminates fractional DPR float-rounding drift on snapped split seams).
    fn push_clip_device_rect(&mut self, target: Rect) {
        self.clips.push(self.state_entry());
        self.current.clip_rect = Some(match self.current.clip_rect {
            Some(current) => intersect(current, target),
            None => target,
        });
        self.changed();
    }

    /// Returns whether `dev_bounds` (in device pixels) can contribute any visible pixel under the
    /// active clip rect and dirty region.
    fn is_device_bounds_visible(&self, dev_bounds: Rect) -> bool {
        if !has_area(dev_bounds) {
            return false;
        }
        let inflated = dev_bounds.inflate(1.5);
        if self.clipped_out(inflated) {
            return false;
        }
        if self.clip_region.is_some() && matches!(self.region_hits(inflated), RegionHits::Empty) {
            return false;
        }
        true
    }

    /// Splits a large axis-aligned solid-filled rounded rectangle (uniform or 4-corner circular)
    /// into exact integer-device-pixel-aligned opaque rectangular strips plus tiny rounded corner
    /// quads. Avoids shading millions of discarded SDF fragments when a large container background
    /// (e.g. `NavigationViewContentGrid`) is redrawn through multi-rect dirty regions, while
    /// keeping small rounded controls on a single instanced `NativeSolidBox` draw.
    fn try_fill_large_rounded_rect_strips(&mut self, rrect: &RoundedRect, brush_index: u32, rect_family: u8) -> bool {
        if !rrect.is_rounded() {
            return false;
        }
        let t = self.current.transform;
        if !(t.m12 == 0.0 && t.m21 == 0.0 && t.m11 > 0.0 && t.m22 > 0.0 && t.m11.is_finite() && t.m22.is_finite()) {
            return false;
        }
        let o = rrect.rect;
        if !(has_area(o) && o.x.is_finite() && o.y.is_finite() && o.width.is_finite() && o.height.is_finite()) {
            return false;
        }
        let (sx, sy, tx, ty) = (t.m11, t.m22, t.m31, t.m32);
        let dx0 = o.x * sx + tx;
        let dy0 = o.y * sy + ty;
        let dx1 = (o.x + o.width) * sx + tx;
        let dy1 = (o.y + o.height) * sy + ty;
        let dev_w = dx1 - dx0;
        let dev_h = dy1 - dy0;
        // Only split large containers (e.g. >= 256x256 device px such as NavigationViewContentGrid)
        // so small rounded cards/buttons stay single-instance batched in NativeSolidBox.
        if !(dev_w * dev_h > 65536.0) {
            return false;
        }
        let r_tl = rrect.radii_top_left.x;
        let r_tr = rrect.radii_top_right.x;
        let r_br = rrect.radii_bottom_right.x;
        let r_bl = rrect.radii_bottom_left.x;
        let top_r = r_tl.max(r_tr);
        let bot_r = r_bl.max(r_br);
        let dev_y_top = if top_r > 0.0 { (dy0 + top_r * sy).ceil() } else { dy0 };
        let dev_y_bot = if bot_r > 0.0 { (dy1 - bot_r * sy).floor() } else { dy1 };
        if dev_y_top < dy0 || dev_y_bot > dy1 || dev_y_top > dev_y_bot {
            return false;
        }
        if (top_r > 0.0 && dev_y_top >= dy1) || (bot_r > 0.0 && dev_y_bot <= dy0) {
            return false;
        }
        let dev_x_tl = if r_tl > 0.0 { (dx0 + r_tl * sx).ceil() } else { dx0 };
        let dev_x_tr = if r_tr > 0.0 { (dx1 - r_tr * sx).floor() } else { dx1 };
        let dev_x_bl = if r_bl > 0.0 { (dx0 + r_bl * sx).ceil() } else { dx0 };
        let dev_x_br = if r_br > 0.0 { (dx1 - r_br * sx).floor() } else { dx1 };
        if dev_x_tl < dx0 || dev_x_tr > dx1 || dev_x_tl > dev_x_tr {
            return false;
        }
        if dev_x_bl < dx0 || dev_x_br > dx1 || dev_x_bl > dev_x_br {
            return false;
        }
        let split_y_top = if top_r > 0.0 { (dev_y_top - ty) / sy } else { o.y };
        let split_y_bot = if bot_r > 0.0 { (dev_y_bot - ty) / sy } else { o.y + o.height };
        let split_x_tl = if r_tl > 0.0 { (dev_x_tl - tx) / sx } else { o.x };
        let split_x_tr = if r_tr > 0.0 { (dev_x_tr - tx) / sx } else { o.x + o.width };
        let split_x_bl = if r_bl > 0.0 { (dev_x_bl - tx) / sx } else { o.x };
        let split_x_br = if r_br > 0.0 { (dev_x_br - tx) / sx } else { o.x + o.width };

        // Ensure at least one plain rectangular region saves SDF work.
        let has_plain_body = dev_y_bot > dev_y_top
            || (top_r > 0.0 && dev_x_tr > dev_x_tl)
            || (bot_r > 0.0 && dev_x_br > dev_x_bl);
        if !has_plain_body {
            return false;
        }

        // 1. Main body (spans full width between top and bottom corner bands).
        if dev_y_bot > dev_y_top {
            let local = Rect::new(o.x, split_y_top, o.width, split_y_bot - split_y_top);
            let dev_b = Rect::new(dx0, dev_y_top, dx1 - dx0, dev_y_bot - dev_y_top);
            self.analytic_with_family(
                Self::primitive(PROGPU_NATIVE_PRIMITIVE_RECTANGLE, local, 0.0, 0.0),
                brush_index,
                dev_b,
                rect_family,
            );
        }

        // 2. Top cap: straight center strip + tiny TL/TR corner quads.
        if top_r > 0.0 && dev_y_top > dy0 {
            if dev_x_tr > dev_x_tl {
                let local = Rect::new(split_x_tl, o.y, split_x_tr - split_x_tl, split_y_top - o.y);
                let dev_b = Rect::new(dev_x_tl, dy0, dev_x_tr - dev_x_tl, dev_y_top - dy0);
                self.analytic_with_family(
                    Self::primitive(PROGPU_NATIVE_PRIMITIVE_RECTANGLE, local, 0.0, 0.0),
                    brush_index,
                    dev_b,
                    rect_family,
                );
            }
            if r_tl > 0.0 && dev_x_tl > dx0 {
                let dev_c = Rect::new(dx0, dy0, dev_x_tl - dx0, dev_y_top - dy0);
                if self.is_device_bounds_visible(dev_c) {
                    let cw = split_x_tl - o.x;
                    let ch = split_y_top - o.y;
                    let pad = r_tl + 2.0;
                    let rr = Rect::new(o.x, o.y, cw + pad, ch + pad);
                    let rr_bounds = transform_bounds(rr, &t);
                    self.push_clip_device_rect(dev_c);
                    self.analytic_with_family(
                        Self::primitive(PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE, rr, r_tl, 0.0),
                        brush_index,
                        rr_bounds,
                        1,
                    );
                    self.pop_clip();
                }
            }
            if r_tr > 0.0 && dev_x_tr < dx1 {
                let dev_c = Rect::new(dev_x_tr, dy0, dx1 - dev_x_tr, dev_y_top - dy0);
                if self.is_device_bounds_visible(dev_c) {
                    let cw = (o.x + o.width) - split_x_tr;
                    let ch = split_y_top - o.y;
                    let pad = r_tr + 2.0;
                    let rr = Rect::new(split_x_tr - pad, o.y, cw + pad, ch + pad);
                    let rr_bounds = transform_bounds(rr, &t);
                    self.push_clip_device_rect(dev_c);
                    self.analytic_with_family(
                        Self::primitive(PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE, rr, r_tr, 0.0),
                        brush_index,
                        rr_bounds,
                        1,
                    );
                    self.pop_clip();
                }
            }
        }

        // 3. Bottom cap: straight center strip + tiny BL/BR corner quads.
        if bot_r > 0.0 && dev_y_bot < dy1 {
            if dev_x_br > dev_x_bl {
                let local = Rect::new(split_x_bl, split_y_bot, split_x_br - split_x_bl, (o.y + o.height) - split_y_bot);
                let dev_b = Rect::new(dev_x_bl, dev_y_bot, dev_x_br - dev_x_bl, dy1 - dev_y_bot);
                self.analytic_with_family(
                    Self::primitive(PROGPU_NATIVE_PRIMITIVE_RECTANGLE, local, 0.0, 0.0),
                    brush_index,
                    dev_b,
                    rect_family,
                );
            }
            if r_bl > 0.0 && dev_x_bl > dx0 {
                let dev_c = Rect::new(dx0, dev_y_bot, dev_x_bl - dx0, dy1 - dev_y_bot);
                if self.is_device_bounds_visible(dev_c) {
                    let cw = split_x_bl - o.x;
                    let ch = (o.y + o.height) - split_y_bot;
                    let pad = r_bl + 2.0;
                    let rr = Rect::new(o.x, split_y_bot - pad, cw + pad, ch + pad);
                    let rr_bounds = transform_bounds(rr, &t);
                    self.push_clip_device_rect(dev_c);
                    self.analytic_with_family(
                        Self::primitive(PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE, rr, r_bl, 0.0),
                        brush_index,
                        rr_bounds,
                        1,
                    );
                    self.pop_clip();
                }
            }
            if r_br > 0.0 && dev_x_br < dx1 {
                let dev_c = Rect::new(dev_x_br, dev_y_bot, dx1 - dev_x_br, dy1 - dev_y_bot);
                if self.is_device_bounds_visible(dev_c) {
                    let cw = (o.x + o.width) - split_x_br;
                    let ch = (o.y + o.height) - split_y_bot;
                    let pad = r_br + 2.0;
                    let rr = Rect::new(split_x_br - pad, split_y_bot - pad, cw + pad, ch + pad);
                    let rr_bounds = transform_bounds(rr, &t);
                    self.push_clip_device_rect(dev_c);
                    self.analytic_with_family(
                        Self::primitive(PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE, rr, r_br, 0.0),
                        brush_index,
                        rr_bounds,
                        1,
                    );
                    self.pop_clip();
                }
            }
        }

        true
    }

    /// Splits a large axis-aligned solid `AnalyticRoundedBorder` into exact thin edge rectangles
    /// plus tiny rounded corner quads so empty interior pixels are never shaded and interior dirty
    /// rects cull the border in O(1) with zero draw calls.
    fn try_draw_rounded_border_strips(&mut self, border: &AnalyticRoundedBorder, brush_index: u32, edge_family: u8) -> bool {
        let t = self.current.transform;
        if !(t.m12 == 0.0 && t.m21 == 0.0 && t.m11 > 0.0 && t.m22 > 0.0 && t.m11.is_finite() && t.m22.is_finite()) {
            return false;
        }
        let o = border.clip;
        let (sx, sy, tx, ty) = (t.m11, t.m22, t.m31, t.m32);
        let dx0 = o.x * sx + tx;
        let dy0 = o.y * sy + ty;
        let dx1 = (o.x + o.width) * sx + tx;
        let dy1 = (o.y + o.height) * sy + ty;
        if !(dx1 - dx0 > 64.0 || dy1 - dy0 > 64.0) {
            return false;
        }
        let [al, at, ar, ab] = border.active_sides;
        let [rtl, rtr, rbr, rbl] = border.outer_radii;
        let thick = border.thickness;
        let half_t = thick * 0.5;

        let dev_x_tl = if rtl > 0.0 { (dx0 + rtl * sx).ceil() } else { dx0 };
        let dev_y_tl = if rtl > 0.0 { (dy0 + rtl * sy).ceil() } else { dy0 };
        let dev_x_tr = if rtr > 0.0 { (dx1 - rtr * sx).floor() } else { dx1 };
        let dev_y_tr = if rtr > 0.0 { (dy0 + rtr * sy).ceil() } else { dy0 };
        let dev_x_br = if rbr > 0.0 { (dx1 - rbr * sx).floor() } else { dx1 };
        let dev_y_br = if rbr > 0.0 { (dy1 - rbr * sy).floor() } else { dy1 };
        let dev_x_bl = if rbl > 0.0 { (dx0 + rbl * sx).ceil() } else { dx0 };
        let dev_y_bl = if rbl > 0.0 { (dy1 - rbl * sy).floor() } else { dy1 };

        // Validate that snapped corner boxes do not cross each other or opposite active sides.
        let right_lim = dx1 - if ar { thick * sx } else { 0.0 };
        let left_lim = dx0 + if al { thick * sx } else { 0.0 };
        let bot_lim = dy1 - if ab { thick * sy } else { 0.0 };
        let top_lim = dy0 + if at { thick * sy } else { 0.0 };
        if (rtl > 0.0 && (dev_x_tl > dev_x_tr || dev_x_tl > right_lim || dev_y_tl > dev_y_bl || dev_y_tl > bot_lim))
            || (rtr > 0.0 && (dev_x_tr < dev_x_tl || dev_x_tr < left_lim || dev_y_tr > dev_y_br || dev_y_tr > bot_lim))
            || (rbr > 0.0 && (dev_x_br < dev_x_bl || dev_x_br < left_lim || dev_y_br < dev_y_tr || dev_y_br < top_lim))
            || (rbl > 0.0 && (dev_x_bl > dev_x_br || dev_x_bl > right_lim || dev_y_bl < dev_y_tl || dev_y_bl < top_lim))
        {
            return false;
        }

        let split_x_tl = if rtl > 0.0 { (dev_x_tl - tx) / sx } else { o.x };
        let split_y_tl = if rtl > 0.0 { (dev_y_tl - ty) / sy } else { o.y };
        let split_x_tr = if rtr > 0.0 { (dev_x_tr - tx) / sx } else { o.x + o.width };
        let split_y_tr = if rtr > 0.0 { (dev_y_tr - ty) / sy } else { o.y };
        let split_x_br = if rbr > 0.0 { (dev_x_br - tx) / sx } else { o.x + o.width };
        let split_y_br = if rbr > 0.0 { (dev_y_br - ty) / sy } else { o.y + o.height };
        let split_x_bl = if rbl > 0.0 { (dev_x_bl - tx) / sx } else { o.x };
        let split_y_bl = if rbl > 0.0 { (dev_y_bl - ty) / sy } else { o.y + o.height };

        // 1. Straight active edge strips (thin rectangles; culled cleanly against interior dirty rects).
        if at && dev_x_tr > dev_x_tl {
            let local = Rect::new(split_x_tl, o.y, split_x_tr - split_x_tl, thick);
            let dev_b = Rect::new(dev_x_tl, dy0, dev_x_tr - dev_x_tl, thick * sy);
            self.analytic_with_family(
                Self::primitive(PROGPU_NATIVE_PRIMITIVE_RECTANGLE, local, 0.0, 0.0),
                brush_index,
                dev_b,
                edge_family,
            );
        }
        if ab && dev_x_br > dev_x_bl {
            let local = Rect::new(split_x_bl, o.y + o.height - thick, split_x_br - split_x_bl, thick);
            let dev_b = Rect::new(dev_x_bl, dy1 - thick * sy, dev_x_br - dev_x_bl, thick * sy);
            self.analytic_with_family(
                Self::primitive(PROGPU_NATIVE_PRIMITIVE_RECTANGLE, local, 0.0, 0.0),
                brush_index,
                dev_b,
                edge_family,
            );
        }
        if al && dev_y_bl > dev_y_tl {
            let local = Rect::new(o.x, split_y_tl, thick, split_y_bl - split_y_tl);
            let dev_b = Rect::new(dx0, dev_y_tl, thick * sx, dev_y_bl - dev_y_tl);
            self.analytic_with_family(
                Self::primitive(PROGPU_NATIVE_PRIMITIVE_RECTANGLE, local, 0.0, 0.0),
                brush_index,
                dev_b,
                edge_family,
            );
        }
        if ar && dev_y_br > dev_y_tr {
            let local = Rect::new(o.x + o.width - thick, split_y_tr, thick, split_y_br - split_y_tr);
            let dev_b = Rect::new(dx1 - thick * sx, dev_y_tr, thick * sx, dev_y_br - dev_y_tr);
            self.analytic_with_family(
                Self::primitive(PROGPU_NATIVE_PRIMITIVE_RECTANGLE, local, 0.0, 0.0),
                brush_index,
                dev_b,
                edge_family,
            );
        }

        // 2. Rounded active corners: each is a tiny stroked uniform rounded rect clipped to its
        // exact integer-snapped corner box.
        if rtl > 0.0 {
            let dev_c = Rect::new(dx0, dy0, dev_x_tl - dx0, dev_y_tl - dy0);
            if self.is_device_bounds_visible(dev_c) {
                let r_mid = rtl - half_t;
                let pad = r_mid + thick + 2.0;
                let rr = Rect::new(
                    o.x + half_t,
                    o.y + half_t,
                    (split_x_tl - (o.x + half_t)) + pad,
                    (split_y_tl - (o.y + half_t)) + pad,
                );
                let rr_bounds = transform_bounds(rr.inflate(half_t), &t);
                self.push_clip_device_rect(dev_c);
                self.analytic_with_family(
                    Self::primitive(PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE, rr, r_mid, thick),
                    brush_index,
                    rr_bounds,
                    1,
                );
                self.pop_clip();
            }
        }
        if rtr > 0.0 {
            let dev_c = Rect::new(dev_x_tr, dy0, dx1 - dev_x_tr, dev_y_tr - dy0);
            if self.is_device_bounds_visible(dev_c) {
                let r_mid = rtr - half_t;
                let pad = r_mid + thick + 2.0;
                let x_left = split_x_tr - pad;
                let rr = Rect::new(
                    x_left,
                    o.y + half_t,
                    (o.x + o.width - half_t) - x_left,
                    (split_y_tr - (o.y + half_t)) + pad,
                );
                let rr_bounds = transform_bounds(rr.inflate(half_t), &t);
                self.push_clip_device_rect(dev_c);
                self.analytic_with_family(
                    Self::primitive(PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE, rr, r_mid, thick),
                    brush_index,
                    rr_bounds,
                    1,
                );
                self.pop_clip();
            }
        }
        if rbr > 0.0 {
            let dev_c = Rect::new(dev_x_br, dev_y_br, dx1 - dev_x_br, dy1 - dev_y_br);
            if self.is_device_bounds_visible(dev_c) {
                let r_mid = rbr - half_t;
                let pad = r_mid + thick + 2.0;
                let x_left = split_x_br - pad;
                let y_top = split_y_br - pad;
                let rr = Rect::new(
                    x_left,
                    y_top,
                    (o.x + o.width - half_t) - x_left,
                    (o.y + o.height - half_t) - y_top,
                );
                let rr_bounds = transform_bounds(rr.inflate(half_t), &t);
                self.push_clip_device_rect(dev_c);
                self.analytic_with_family(
                    Self::primitive(PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE, rr, r_mid, thick),
                    brush_index,
                    rr_bounds,
                    1,
                );
                self.pop_clip();
            }
        }
        if rbl > 0.0 {
            let dev_c = Rect::new(dx0, dev_y_bl, dev_x_bl - dx0, dy1 - dev_y_bl);
            if self.is_device_bounds_visible(dev_c) {
                let r_mid = rbl - half_t;
                let pad = r_mid + thick + 2.0;
                let y_top = split_y_bl - pad;
                let rr = Rect::new(
                    o.x + half_t,
                    y_top,
                    (split_x_bl - (o.x + half_t)) + pad,
                    (o.y + o.height - half_t) - y_top,
                );
                let rr_bounds = transform_bounds(rr.inflate(half_t), &t);
                self.push_clip_device_rect(dev_c);
                self.analytic_with_family(
                    Self::primitive(PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE, rr, r_mid, thick),
                    brush_index,
                    rr_bounds,
                    1,
                );
                self.pop_clip();
            }
        }

        true
    }

    fn rrect4_solid(&mut self, rect: &RoundedRect, stroke_thickness: f64, brush: u32, bounds: Rect) {
        let inflated = bounds.inflate(1.5);
        if self.clipped_out(inflated) {
            return;
        }
        let region_clip = if self.clip_region.is_some() {
            match self.region_hits(inflated) {
                RegionHits::Empty => return,
                RegionHits::Single(r) => Some(r),
                RegionHits::Many(hits) => {
                    self.with_region_slices(hits, |ctx| ctx.rrect4_solid(rect, stroke_thickness, brush, bounds));
                    return;
                }
            }
        } else {
            None
        };
        if !self.pending_bg.primitives.is_empty()
            || !self.pending_analytic.primitives.is_empty()
            || !self.deferred_fg_analytic.is_empty()
            || !self.pending_glyphs.glyphs.is_empty()
            || !self.deferred_fg_glyphs.is_empty()
        {
            self.flush_analytic();
        }
        let Some(state) = self.glyph_state_for_bounds_with_clip(bounds, 0.5, region_clip) else {
            return;
        };
        const MAX_BATCH: usize = 4096;
        if !self.pending_rrect4.primitives.is_empty()
            && (self.pending_rrect4.state != state || self.pending_rrect4.primitives.len() >= MAX_BATCH)
        {
            self.flush_pending_rrect4_only();
        }
        if self.pending_rrect4.primitives.is_empty() {
            self.pending_rrect4.state = state;
            self.pending_rrect4.bounds = bounds;
        } else {
            self.pending_rrect4.bounds = self.pending_rrect4.bounds.union(bounds);
        }
        let local = rect.rect;
        let primitive = progpu_native_geometry_primitive {
            kind: PROGPU_NATIVE_GEOMETRY_ROUNDED_RECTANGLE,
            flags: 0,
            p0: progpu_native_point { x: local.x as f32, y: local.y as f32 },
            p1: progpu_native_point { x: local.width as f32, y: local.height as f32 },
            p2: progpu_native_point { x: rect.radii_top_left.x as f32, y: rect.radii_top_right.x as f32 },
            p3: progpu_native_point { x: rect.radii_bottom_right.x as f32, y: rect.radii_bottom_left.x as f32 },
            stroke_thickness: stroke_thickness as f32,
            reserved: 0.0,
            color: progpu_native_color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            transform: affine(&self.current.transform),
        };
        self.pending_rrect4.primitives.push(primitive);
        self.pending_rrect4.brushes.push(brush);
    }

    fn analytic_with_family(&mut self, mut primitive: progpu_native_analytic_primitive, brush: u32, mut bounds: Rect, family: u8) {
        if !self.pending_rrect4.primitives.is_empty() {
            self.flush_pending_rrect4_only();
        }
        let inflated = bounds.inflate(1.5);
        if self.clipped_out(inflated) {
            return;
        }
        let region_clip = if self.clip_region.is_some() {
            match self.region_hits(inflated) {
                RegionHits::Empty => return,
                RegionHits::Single(r) => Some(r),
                RegionHits::Many(hits) => {
                    self.with_region_slices(hits, |ctx| ctx.analytic_with_family(primitive, brush, bounds, family));
                    return;
                }
            }
        } else {
            None
        };
        // For solid-brush primitives (family 0 = opaque rect, 1 = solid box/rrect/ellipse), bake
        // the current transform directly into the primitive so thousands of translated widgets share
        // ONE identity-transform state resource and coalesce into far fewer draw commands.
        let state = if family != 2 {
            let eff_clip = match (self.current.clip_rect, region_clip) {
                (Some(a), Some(b)) => Some(intersect(a, b)),
                (Some(a), None) | (None, Some(a)) => Some(a),
                (None, None) => None,
            };
            let clamped_to_clip = if primitive.kind == PROGPU_NATIVE_PRIMITIVE_RECTANGLE
                && primitive.stroke_thickness == 0.0
                && axis_aligned(&self.current.transform)
                && bounds.x.fract() == 0.0
                && bounds.y.fract() == 0.0
                && bounds.width.fract() == 0.0
                && bounds.height.fract() == 0.0
            {
                if let Some(clip) = eff_clip {
                    let clamped = intersect(bounds, clip);
                    if !has_area(clamped) {
                        return;
                    }
                    if clamped != bounds
                        && clamped.x.fract() == 0.0
                        && clamped.y.fract() == 0.0
                        && clamped.width.fract() == 0.0
                        && clamped.height.fract() == 0.0
                    {
                        bounds = clamped;
                        primitive = Self::primitive(PROGPU_NATIVE_PRIMITIVE_RECTANGLE, clamped, 0.0, 0.0);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            };
            if !clamped_to_clip {
                primitive.transform = affine(&self.current.transform);
            }
            let integer_aligned = clamped_to_clip
                || (axis_aligned(&self.current.transform)
                    && primitive.stroke_thickness == 0.0
                    && bounds.x.fract() == 0.0
                    && bounds.y.fract() == 0.0
                    && bounds.width.fract() == 0.0
                    && bounds.height.fract() == 0.0);
            self.glyph_state_for_bounds_with_clip(bounds, if integer_aligned { 0.0 } else { 0.5 }, region_clip)
        } else {
            self.state_for_bounds_with_clip(bounds, region_clip)
        };
        let Some(state) = state else { return };
        const MAX_BATCH: usize = 4096;
        const MAX_DEFERRED_ANALYTIC: usize = 512;
        let tight = bounds;

        let bg_empty = self.pending_bg.primitives.is_empty();
        let all_fg_empty = self.pending_analytic.primitives.is_empty()
            && self.deferred_fg_analytic.is_empty()
            && self.pending_glyphs.glyphs.is_empty()
            && self.deferred_fg_glyphs.is_empty();

        // Fast path 1: coalesce disjoint tile backgrounds sharing `(state, family)` ahead of
        // foreground tile children (`deferred_fg_analytic` + `deferred_fg_glyphs`).
        if (bg_empty && all_fg_empty)
            || (!bg_empty
                && self.pending_bg.state == state
                && self.pending_bg.family == family
                && self.pending_bg.primitives.len() < MAX_BATCH)
        {
            if !all_fg_empty
                && (self.fg_bounds.intersects(tight)
                    || self.pending_glyphs.intersects(tight)
                    || self.deferred_glyph_bounds.intersects(tight))
            {
                self.flush_analytic();
            }
            if self.pending_bg.primitives.is_empty() {
                self.pending_bg.state = state;
                self.pending_bg.family = family;
                self.pending_bg.bounds = bounds;
            } else {
                self.pending_bg.bounds = self.pending_bg.bounds.union(bounds);
            }
            self.pending_bg.primitives.push(primitive);
            self.pending_bg.brushes.push(brush);
            return;
        }

        // Fast path 2: foreground/child analytic draw (different state/family from `pending_bg`,
        // e.g. a masked tile dot drawn after its background). Keep painter's order with glyphs.
        if (!self.pending_glyphs.glyphs.is_empty() && self.pending_glyphs.intersects(tight))
            || (!self.deferred_glyph_bounds.is_empty() && self.deferred_glyph_bounds.intersects(tight))
        {
            self.flush_analytic();
            // After flushing everything, start a fresh `pending_bg` batch.
            self.pending_bg.state = state;
            self.pending_bg.family = family;
            self.pending_bg.bounds = bounds;
            self.pending_bg.primitives.push(primitive);
            self.pending_bg.brushes.push(brush);
            return;
        }

        if !self.pending_analytic.primitives.is_empty()
            && (self.pending_analytic.state != state
                || self.pending_analytic.family != family
                || self.pending_analytic.primitives.len() >= MAX_BATCH)
        {
            if !self.pending_bg.primitives.is_empty() && self.deferred_fg_analytic.len() < MAX_DEFERRED_ANALYTIC {
                let start = self.deferred_fg_primitives.len() as u32;
                let len = self.pending_analytic.primitives.len() as u32;
                self.deferred_fg_primitives.extend_from_slice(&self.pending_analytic.primitives);
                self.deferred_fg_brushes.extend_from_slice(&self.pending_analytic.brushes);
                self.deferred_fg_analytic.push(DeferredAnalytic {
                    start,
                    len,
                    state: self.pending_analytic.state,
                    bounds: self.pending_analytic.bounds,
                });
                self.pending_analytic.primitives.clear();
                self.pending_analytic.brushes.clear();
            } else {
                self.flush_analytic();
                self.pending_bg.state = state;
                self.pending_bg.family = family;
                self.pending_bg.bounds = bounds;
                self.pending_bg.primitives.push(primitive);
                self.pending_bg.brushes.push(brush);
                return;
            }
        }
        if self.pending_analytic.primitives.is_empty() {
            self.pending_analytic.state = state;
            self.pending_analytic.family = family;
            self.pending_analytic.bounds = bounds;
        } else {
            self.pending_analytic.bounds = self.pending_analytic.bounds.union(bounds);
        }
        self.pending_analytic.primitives.push(primitive);
        self.pending_analytic.brushes.push(brush);
        self.fg_bounds.add(tight);
    }

    fn analytic_family_of(kind: u32, brush: &dyn IBrush) -> u8 {
        if let Some(solid) = brush.as_solid_color_brush() {
            if kind == PROGPU_NATIVE_PRIMITIVE_RECTANGLE
                && solid.color().a == 255
                && brush.opacity() >= 1.0
            {
                return 0; // opaque candidate
            }
            if kind == PROGPU_NATIVE_PRIMITIVE_RECTANGLE
                || kind == PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE
                || kind == PROGPU_NATIVE_PRIMITIVE_ELLIPSE
            {
                return 1; // solid_box candidate
            }
        }
        2 // general
    }

    /// Maximum raster extent in device pixels accepted by ProGPU's 4096x4096 path/clip atlas.
    const MAX_PATH_RASTER: f64 = 4092.0;
    const PATH_PADDING: f64 = 2.0;
    /// Safe single-tile device-space clip side leaving headroom for +2 px AA padding, ceil/floor
    /// rounding, and ProGPU's browser-profile scale quantization (up to `2^(1/8) ~= 1.0905x`).
    const MAX_CLIP_TILE: f64 = 3680.0;

    /// Matches `progpu::native::compute_path_raster_scale` under the browser memory profile so
    /// oversized-path tiling triggers before ProGPU quantizes a non-1/16 scale up past 4092 px.
    #[inline]
    pub(crate) fn effective_path_raster_scale(max_scale: f64) -> f32 {
        let raw = max_scale as f32;
        if !raw.is_finite() || raw <= 0.0 {
            return raw;
        }
        let nearest_16 = (raw * 16.0).round() * (1.0 / 16.0);
        if nearest_16 > 0.0 && (raw - nearest_16).abs() <= 1.0e-4 {
            nearest_16
        } else {
            let step = (raw.log2() * 8.0).ceil() * 0.125;
            let quantized = step.exp2();
            if quantized.is_finite() && quantized >= raw {
                quantized
            } else {
                raw
            }
        }
    }

    #[inline]
    pub(crate) fn path_raster_exceeds_atlas(min_x: f32, min_y: f32, max_x: f32, max_y: f32, max_scale: f64) -> bool {
        let rs = Self::effective_path_raster_scale(max_scale);
        let pad = Self::PATH_PADDING as f32;
        let raster_min_x = (min_x * rs).floor() - pad;
        let raster_min_y = (min_y * rs).floor() - pad;
        let raster_max_x = (max_x * rs).ceil() + pad;
        let raster_max_y = (max_y * rs).ceil() + pad;
        let raster_w = f64::from(raster_max_x) - f64::from(raster_min_x);
        let raster_h = f64::from(raster_max_y) - f64::from(raster_min_y);
        !raster_w.is_finite()
            || !raster_h.is_finite()
            || raster_w <= 0.0
            || raster_h <= 0.0
            || raster_w > Self::MAX_PATH_RASTER
            || raster_h > Self::MAX_PATH_RASTER
    }

    /// Tight device-space visibility rectangle combining the target viewport, active clip rect,
    /// and clip region (or `region_clip` slice when provided).
    fn visible_clip_rect(&self, region_clip: Option<Rect>) -> Option<Rect> {
        let mut clip = if self.viewport != UNKNOWN_VIEWPORT && self.viewport.width > 0 && self.viewport.height > 0 {
            Some(Rect::new(0.0, 0.0, self.viewport.width as f64, self.viewport.height as f64))
        } else {
            None
        };
        if let Some(current) = self.current.clip_rect {
            clip = Some(clip.map_or(current, |c| intersect(c, current)));
        }
        if let Some(rc) = region_clip {
            clip = Some(clip.map_or(rc, |c| intersect(c, rc)));
        } else if let Some(rects) = self.clip_region.as_deref() {
            if let Some(first) = rects.first().copied() {
                let (mut l, mut t, mut r, mut b) = (first.x, first.y, first.x + first.width, first.y + first.height);
                for rect in &rects[1..] {
                    l = l.min(rect.x);
                    t = t.min(rect.y);
                    r = r.max(rect.x + rect.width);
                    b = b.max(rect.y + rect.height);
                }
                let union = Rect::new(l, t, (r - l).max(0.0), (b - t).max(0.0));
                clip = Some(clip.map_or(union, |c| intersect(c, union)));
            } else {
                clip = Some(Rect::new(0.0, 0.0, 0.0, 0.0));
            }
        }
        clip
    }

    /// Fills the canonical segments of `data` (its filled figures) with a brush.
    fn fill_path(&mut self, data: &PathData, brush: &dyn IBrush) {
        if is_tile_brush(brush) {
            let bounds = data.bounds();
            self.fill_with_tile_brush(data, brush, bounds);
            return;
        }
        let bounds = data.bounds();
        if !has_area(bounds) {
            // Figures without an area (a line, a point) cover nothing, and the engine refuses
            // a path without bounds.
            return;
        }
        let Some((max_scale, _)) = path_transform_scales(&self.current.transform) else {
            // Singular or near-zero-scale transforms cover nothing and fail ProGPU path validation.
            return;
        };
        let (min_x, min_y) = (bounds.x as f32, bounds.y as f32);
        let (max_x, max_y) = ((bounds.x + bounds.width) as f32, (bounds.y + bounds.height) as f32);
        if !min_x.is_finite()
            || !min_y.is_finite()
            || !max_x.is_finite()
            || !max_y.is_finite()
            || max_x <= min_x
            || max_y <= min_y
        {
            return;
        }
        let target_bounds = transform_bounds(bounds, &self.current.transform);
        if self.clipped_out(target_bounds) {
            return;
        }
        let fill_rule = match data.fill_rule() {
            ferroui_rendering_contracts::media::FillRule::EvenOdd => PROGPU_NATIVE_FILL_RULE_EVEN_ODD,
            ferroui_rendering_contracts::media::FillRule::NonZero => PROGPU_NATIVE_FILL_RULE_NON_ZERO,
        };
        let oversized = Self::path_raster_exceeds_atlas(min_x, min_y, max_x, max_y, max_scale);
        let region_clip = if self.clip_region.is_some() {
            match self.region_hits(target_bounds) {
                RegionHits::Empty => return,
                RegionHits::Single(r) => Some(r),
                RegionHits::Many(hits) => {
                    if !oversized {
                        let segments = data.filled_segments();
                        if segments.is_empty() {
                            return;
                        }
                        let Some(brush_index) = self.brush(brush, bounds) else { return };
                        let path = progpu_native_scene_path_fill {
                            segment_offset: 0,
                            segment_count: segments.len() as u64,
                            boolean_node_offset: 0,
                            boolean_node_count: 0,
                            min_x,
                            min_y,
                            max_x,
                            max_y,
                            color: progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 },
                            transform: identity(),
                            fill_rule,
                            sample_grid: PATH_SAMPLE_GRID,
                        };
                        let added = self.scene().add_path_resource(&[path], &segments);
                        let Some(path_resource) = self.record(added) else { return };
                        let target_image_rect = image_rect(target_bounds);
                        for slice in hits {
                            let visible = self.visible_clip_rect(Some(slice));
                            if visible.is_some_and(|v| !has_area(intersect(target_bounds, v))) {
                                continue;
                            }
                            if let Some(state) = self.state_for_bounds_with_clip(target_bounds, Some(slice)) {
                                let result = self.scene().draw_path_resource(
                                    path_resource,
                                    &[brush_index],
                                    target_image_rect,
                                    state,
                                );
                                self.record(result);
                            }
                        }
                        return;
                    }
                    self.with_region_slices(hits, |ctx| ctx.fill_path(data, brush));
                    return;
                }
            }
        } else {
            None
        };
        let visible = self.visible_clip_rect(region_clip);
        if visible.is_some_and(|v| !has_area(intersect(target_bounds, v))) {
            return;
        }
        if oversized {
            let Some(visible) = visible else {
                notes::note_once("path-oversized", "a filled path exceeds the maximum raster extent of the ProGPU path atlas and was skipped");
                return;
            };
            let visible_target = intersect(target_bounds, visible);
            if !has_area(visible_target) {
                return;
            }
            let Some(brush_index) = self.brush(brush, bounds) else { return };
            let multi_tile = visible_target.width + 4.0 > Self::MAX_CLIP_TILE || visible_target.height + 4.0 > Self::MAX_CLIP_TILE;
            let inv = self.current.transform.try_invert();
            let v_right = visible_target.x + visible_target.width;
            let v_bottom = visible_target.y + visible_target.height;
            let mut ty = visible_target.y;
            while ty < v_bottom {
                let next_y = (ty + Self::MAX_CLIP_TILE).min(v_bottom);
                let mut tx = visible_target.x;
                while tx < v_right {
                    let next_x = (tx + Self::MAX_CLIP_TILE).min(v_right);
                    let raw_tile = Rect::new(tx, ty, next_x - tx, next_y - ty);
                    let clip_box = if multi_tile { raw_tile } else { raw_tile.inflate(2.0) };
                    let tile_scissor = if multi_tile {
                        Some(region_clip.map_or(raw_tile, |rc| intersect(rc, raw_tile)))
                    } else {
                        region_clip
                    };
                    if let Some((dev_segments, dev_bounds)) = data.clip_to_device_rect(&self.current.transform, clip_box, 0.25) {
                        // Prefer inverse-transforming clipped segments back to local space so
                        // gradient and image brushes evaluate in exact original local coordinates.
                        let mut emitted_local = false;
                        if let Some(inv_m) = inv {
                            let mut local_segments = Vec::with_capacity(dev_segments.len());
                            let (mut lmin_x, mut lmin_y, mut lmax_x, mut lmax_y) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
                            for seg in &dev_segments {
                                let p0 = inv_m.transform(Point::new(f64::from(seg.p0.x), f64::from(seg.p0.y)));
                                let p1 = inv_m.transform(Point::new(f64::from(seg.p1.x), f64::from(seg.p1.y)));
                                let q0 = progpu_native_point { x: p0.x as f32, y: p0.y as f32 };
                                let q1 = progpu_native_point { x: p1.x as f32, y: p1.y as f32 };
                                lmin_x = lmin_x.min(q0.x).min(q1.x);
                                lmin_y = lmin_y.min(q0.y).min(q1.y);
                                lmax_x = lmax_x.max(q0.x).max(q1.x);
                                lmax_y = lmax_y.max(q0.y).max(q1.y);
                                local_segments.push(progpu_native_path_segment { p0: q0, p1: q1, ..*seg });
                            }
                            if lmin_x.is_finite()
                                && lmin_y.is_finite()
                                && lmax_x > lmin_x
                                && lmax_y > lmin_y
                                && !Self::path_raster_exceeds_atlas(lmin_x, lmin_y, lmax_x, lmax_y, max_scale)
                            {
                                if let Some(state) = self.state_for_bounds_with_clip(dev_bounds, tile_scissor) {
                                    let path = progpu_native_scene_path_fill {
                                        segment_offset: 0,
                                        segment_count: local_segments.len() as u64,
                                        boolean_node_offset: 0,
                                        boolean_node_count: 0,
                                        min_x: lmin_x,
                                        min_y: lmin_y,
                                        max_x: lmax_x,
                                        max_y: lmax_y,
                                        color: progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 },
                                        transform: identity(),
                                        fill_rule,
                                        sample_grid: PATH_SAMPLE_GRID,
                                    };
                                    let result = self.scene().draw_paths(&[path], &local_segments, &[brush_index], image_rect(dev_bounds), state);
                                    self.record(result);
                                    emitted_local = true;
                                }
                            }
                        }
                        if !emitted_local {
                            let (dmin_x, dmin_y) = (dev_bounds.x as f32, dev_bounds.y as f32);
                            let (dmax_x, dmax_y) = ((dev_bounds.x + dev_bounds.width) as f32, (dev_bounds.y + dev_bounds.height) as f32);
                            if !Self::path_raster_exceeds_atlas(dmin_x, dmin_y, dmax_x, dmax_y, 1.0) {
                                if let Some(state) = self.glyph_state_for_bounds_with_clip(dev_bounds, 0.5, tile_scissor) {
                                    let path = progpu_native_scene_path_fill {
                                        segment_offset: 0,
                                        segment_count: dev_segments.len() as u64,
                                        boolean_node_offset: 0,
                                        boolean_node_count: 0,
                                        min_x: dmin_x,
                                        min_y: dmin_y,
                                        max_x: dmax_x,
                                        max_y: dmax_y,
                                        color: progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 },
                                        transform: identity(),
                                        fill_rule,
                                        sample_grid: PATH_SAMPLE_GRID,
                                    };
                                    let result = self.scene().draw_paths(&[path], &dev_segments, &[brush_index], image_rect(dev_bounds), state);
                                    self.record(result);
                                }
                            }
                        }
                    }
                    tx = next_x;
                }
                ty = next_y;
            }
            return;
        }
        let segments = data.filled_segments();
        if segments.is_empty() {
            return;
        }
        let Some(brush_index) = self.brush(brush, bounds) else { return };
        let Some(state) = self.state_for_bounds_with_clip(target_bounds, region_clip) else { return };
        let path = progpu_native_scene_path_fill {
            segment_offset: 0,
            segment_count: segments.len() as u64,
            boolean_node_offset: 0,
            boolean_node_count: 0,
            min_x,
            min_y,
            max_x,
            max_y,
            color: progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 },
            transform: identity(),
            fill_rule,
            sample_grid: PATH_SAMPLE_GRID,
        };
        let result = self.scene().draw_paths(&[path], &segments, &[brush_index], image_rect(target_bounds), state);
        self.record(result);
    }

    /// Strokes the figures of `data` with the engine's stroke batch (antialiased quads of the
    /// segments, no coverage pass): false, with nothing recorded, where the figures are not
    /// polylines and flattened curves (`PathData::stroke_polylines`), which are widened then.
    fn stroke_path(&mut self, data: &PathData, pen: &dyn IPen, brush: &dyn IBrush) -> bool {
        if is_tile_brush(brush) {
            return false;
        }
        let transform = self.current.transform;
        let (native, dashes) = crate::geometry::stroke_pen(pen);
        let half = f64::from(native.thickness) * if native.line_join == PROGPU_NATIVE_STROKE_JOIN_ROUND { 0.5 } else { f64::from(native.miter_limit).max(1.0) * 0.5 };
        let mut bounds = data.bounds();
        if !bounds.width.is_finite() || !bounds.height.is_finite() {
            return false;
        }
        bounds = Rect::new(bounds.x - half - 1.0, bounds.y - half - 1.0, bounds.width + 2.0 * half + 2.0, bounds.height + 2.0 * half + 2.0);
        let target_bounds = transform_bounds(bounds, &transform);
        if self.clipped_out(target_bounds) {
            return true;
        }
        let region_clip = if self.clip_region.is_some() {
            match self.region_hits(target_bounds) {
                RegionHits::Empty => return true,
                RegionHits::Single(r) => Some(r),
                RegionHits::Many(hits) => {
                    let mut ok = true;
                    self.with_region_slices(hits, |ctx| {
                        ok &= ctx.stroke_path(data, pen, brush);
                    });
                    return ok;
                }
            }
        } else {
            None
        };
        // A quarter of a device pixel, in the coordinates of the drawing.
        let scale = (transform.m11 * transform.m22 - transform.m12 * transform.m21).abs().sqrt();
        let tolerance = if scale > 0.0 { 0.25 / scale } else { 0.25 };
        let Some(cached) = data.cached_stroke_polylines(tolerance) else { return false };
        if cached.spans.is_empty() {
            return true;
        }
        let Some(brush_index) = self.brush(brush, bounds) else { return true };
        let is_solid = brush.as_solid_color_brush().is_some();
        let (state, stroke_transform) = if is_solid {
            let Some(s) = self.glyph_state_for_bounds_with_clip(target_bounds, 0.5, region_clip) else { return true };
            (s, affine(&transform))
        } else {
            let Some(s) = self.state_for_bounds_with_clip(target_bounds, region_clip) else { return true };
            (s, identity())
        };
        let mut strokes = Vec::with_capacity(cached.spans.len());
        let doubles: Vec<f64> = dashes.iter().map(|value| f64::from(*value)).collect();
        for &(point_offset, point_count, closed) in &cached.spans {
            strokes.push(progpu_native_scene_stroke {
                struct_size: std::mem::size_of::<progpu_native_scene_stroke>() as u32,
                kind: PROGPU_NATIVE_SCENE_STROKE_POLYLINE,
                flags: if closed { PROGPU_NATIVE_POLYLINE_FLAG_CLOSED } else { 0 },
                degree: 0,
                point_offset,
                point_count,
                knot_offset: 0,
                knot_count: 0,
                weight_offset: 0,
                weight_count: 0,
                // Every stroke names the dashes, which follow all the points.
                dash_interval_offset: 0,
                dash_interval_count: 0,
                color: progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 },
                transform: stroke_transform,
                stroke_thickness: native.thickness,
                miter_limit: native.miter_limit,
                dash_offset: f64::from(native.dash_offset),
                start_cap: native.start_cap,
                end_cap: native.end_cap,
                line_join: native.line_join,
                dash_cap: native.dash_cap,
                reserved: [0; 2],
            });
        }
        let emit_bounds = target_bounds;
        let points = &cached.points;
        if !doubles.is_empty() {
            // The doubles of a stroke follow those of the strokes before it: each stroke has its
            // own copy of the dashes.
            let mut all = Vec::with_capacity(doubles.len() * strokes.len());
            for stroke in strokes.iter_mut() {
                stroke.dash_interval_offset = all.len() as u64;
                stroke.dash_interval_count = doubles.len() as u64;
                all.extend_from_slice(&doubles);
            }
            let brushes = vec![brush_index; strokes.len()];
            let result = self.scene().draw_strokes(&strokes, points, &all, &brushes, image_rect(emit_bounds), state);
            self.record(result);
            return true;
        }
        // Decimate dense X-monotone undashed open polylines (e.g. high-frequency charts) to
        // 0.5 px screen-space X buckets preserving exact per-bucket (y_min, y_max) envelopes
        // BEFORE serializing into SceneBuilder::arena. Shrinks stream & arena RAM and cuts both
        // Rust serialization and worker decoding cost while staying visually indistinguishable.
        let axis_aligned = transform.m12 == 0.0 && transform.m21 == 0.0 && transform.m11.abs() > 0.0;
        let mut decimated_points: Vec<progpu_native_point> = Vec::new();
        let mut used_decimation = false;
        if axis_aligned {
            let scale_x = transform.m11.abs() as f32;
            let needs_decimation = strokes.iter().any(|s| {
                if (s.flags & PROGPU_NATIVE_POLYLINE_FLAG_CLOSED) != 0 || s.point_count < 32 {
                    return false;
                }
                let start = s.point_offset as usize;
                let end = start + s.point_count as usize;
                let Some(slice) = points.get(start..end) else { return false };
                let span_px = (slice[slice.len() - 1].x - slice[0].x) * scale_x;
                span_px > 0.0
                    && (span_px * 2.0) < (slice.len() as f32 * 0.75)
                    && slice.windows(2).all(|w| w[0].x <= w[1].x)
            });
            if needs_decimation {
                for s in strokes.iter_mut() {
                    let start = s.point_offset as usize;
                    let count = s.point_count as usize;
                    let slice = &points[start..start + count];
                    let closed = (s.flags & PROGPU_NATIVE_POLYLINE_FLAG_CLOSED) != 0;
                    let out_start = decimated_points.len() as u64;
                    let is_dense_mono = !closed && count >= 32 && {
                        let span_px = (slice[count - 1].x - slice[0].x) * scale_x;
                        span_px > 0.0
                            && (span_px * 2.0) < (count as f32 * 0.75)
                            && slice.windows(2).all(|w| w[0].x <= w[1].x)
                    };
                    if is_dense_mono {
                        let inv_bucket = scale_x * 2.0; // 0.5 px buckets
                        let x0 = slice[0].x;
                        decimated_points.push(slice[0]);
                        let mut cur_bucket = 0i64;
                        let mut min_pt = slice[0];
                        let mut max_pt = slice[0];
                        let mut min_idx = 0usize;
                        let mut max_idx = 0usize;
                        let mut has_bucket = false;
                        for (idx, &pt) in slice.iter().enumerate().skip(1).take(count - 2) {
                            let b = ((pt.x - x0) * inv_bucket).floor() as i64;
                            if !has_bucket {
                                cur_bucket = b;
                                min_pt = pt;
                                max_pt = pt;
                                min_idx = idx;
                                max_idx = idx;
                                has_bucket = true;
                            } else if b == cur_bucket {
                                if pt.y < min_pt.y {
                                    min_pt = pt;
                                    min_idx = idx;
                                }
                                if pt.y > max_pt.y {
                                    max_pt = pt;
                                    max_idx = idx;
                                }
                            } else {
                                if min_idx == max_idx {
                                    decimated_points.push(min_pt);
                                } else if min_idx < max_idx {
                                    decimated_points.push(min_pt);
                                    decimated_points.push(max_pt);
                                } else {
                                    decimated_points.push(max_pt);
                                    decimated_points.push(min_pt);
                                }
                                cur_bucket = b;
                                min_pt = pt;
                                max_pt = pt;
                                min_idx = idx;
                                max_idx = idx;
                            }
                        }
                        if has_bucket {
                            if min_idx == max_idx {
                                decimated_points.push(min_pt);
                            } else if min_idx < max_idx {
                                decimated_points.push(min_pt);
                                decimated_points.push(max_pt);
                            } else {
                                decimated_points.push(max_pt);
                                decimated_points.push(min_pt);
                            }
                        }
                        decimated_points.push(slice[count - 1]);
                    } else {
                        decimated_points.extend_from_slice(slice);
                    }
                    s.point_offset = out_start;
                    s.point_count = (decimated_points.len() as u64) - out_start;
                }
                used_decimation = true;
            }
        }
        let brushes = vec![brush_index; strokes.len()];
        let emit_points: &[progpu_native_point] = if used_decimation { &decimated_points } else { points };
        let result = self.scene().draw_strokes(&strokes, emit_points, &[], &brushes, image_rect(emit_bounds), state);
        self.record(result);
        true
    }

    fn primitive(kind: u32, rect: Rect, radius: f64, stroke: f64) -> progpu_native_analytic_primitive {
        progpu_native_analytic_primitive {
            kind,
            flags: 0,
            x: rect.x as f32,
            y: rect.y as f32,
            width: rect.width as f32,
            height: rect.height as f32,
            corner_radius: radius as f32,
            stroke_thickness: stroke as f32,
            color: progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 },
            transform: identity(),
        }
    }

    /// Whether a brush paints every pixel of its shape opaquely (a shadow under it is hidden).
    fn opaque(brush: Option<&dyn IBrush>) -> bool {
        brush.is_some_and(|brush| {
            brush.opacity() >= 1.0 && brush.as_solid_color_brush().is_some_and(|solid| solid.color().a == 255)
        })
    }

    /// Proportionally scales corner radii so adjacent corners never exceed the rectangle's
    /// width or height, matching CSS Backgrounds & Borders Level 3 and Skia's `SkRRect`.
    pub(crate) fn clamp_rounded_rect(mut rect: RoundedRect) -> RoundedRect {
        let w = if rect.rect.width.is_finite() { rect.rect.width.max(0.0) } else { 0.0 };
        let h = if rect.rect.height.is_finite() { rect.rect.height.max(0.0) } else { 0.0 };
        if w <= 0.0 || h <= 0.0 {
            rect.radii_top_left = Vector::ZERO;
            rect.radii_top_right = Vector::ZERO;
            rect.radii_bottom_right = Vector::ZERO;
            rect.radii_bottom_left = Vector::ZERO;
            return rect;
        }
        let sanitize = |v: Vector| {
            Vector::new(
                if v.x.is_finite() { v.x.max(0.0) } else { 0.0 },
                if v.y.is_finite() { v.y.max(0.0) } else { 0.0 },
            )
        };
        let mut tl = sanitize(rect.radii_top_left);
        let mut tr = sanitize(rect.radii_top_right);
        let mut br = sanitize(rect.radii_bottom_right);
        let mut bl = sanitize(rect.radii_bottom_left);
        let mut scale = 1.0_f64;
        let top = tl.x + tr.x;
        if top > w {
            scale = scale.min(w / top);
        }
        let bottom = bl.x + br.x;
        if bottom > w {
            scale = scale.min(w / bottom);
        }
        let left = tl.y + bl.y;
        if left > h {
            scale = scale.min(h / left);
        }
        let right = tr.y + br.y;
        if right > h {
            scale = scale.min(h / right);
        }
        if scale < 1.0 {
            tl = Vector::new(tl.x * scale, tl.y * scale);
            tr = Vector::new(tr.x * scale, tr.y * scale);
            br = Vector::new(br.x * scale, br.y * scale);
            bl = Vector::new(bl.x * scale, bl.y * scale);
            // Guard against 1-ULP floating-point overshoot so adjacent arc endpoints never invert.
            if tl.x + tr.x > w {
                tr.x = (w - tl.x).max(0.0);
            }
            if bl.x + br.x > w {
                br.x = (w - bl.x).max(0.0);
            }
            if tl.y + bl.y > h {
                bl.y = (h - tl.y).max(0.0);
            }
            if tr.y + br.y > h {
                br.y = (h - tr.y).max(0.0);
            }
        }
        rect.radii_top_left = tl;
        rect.radii_top_right = tr;
        rect.radii_bottom_right = br;
        rect.radii_bottom_left = bl;
        rect
    }

    fn rounded_rect_path(rect: &RoundedRect) -> PathData {
        let rect = Self::clamp_rounded_rect(*rect);
        let mut builder = crate::geometry::PathBuilder::default();
        use ferroui_rendering_contracts::media::SweepDirection;
        use ferroui_rendering_contracts::platform::IGeometryContext;
        let r = rect.rect;
        let (tl, tr, br, bl) = (rect.radii_top_left, rect.radii_top_right, rect.radii_bottom_right, rect.radii_bottom_left);
        builder.begin_figure(Point::new(r.x + tl.x, r.y), true);
        builder.line_to(Point::new(r.x + r.width - tr.x, r.y), true);
        if tr.x > 0.0 && tr.y > 0.0 {
            builder.arc_to(Point::new(r.x + r.width, r.y + tr.y), ferroui_rendering_contracts::Size::new(tr.x, tr.y), 0.0, false, SweepDirection::Clockwise, true);
        }
        builder.line_to(Point::new(r.x + r.width, r.y + r.height - br.y), true);
        if br.x > 0.0 && br.y > 0.0 {
            builder.arc_to(Point::new(r.x + r.width - br.x, r.y + r.height), ferroui_rendering_contracts::Size::new(br.x, br.y), 0.0, false, SweepDirection::Clockwise, true);
        }
        builder.line_to(Point::new(r.x + bl.x, r.y + r.height), true);
        if bl.x > 0.0 && bl.y > 0.0 {
            builder.arc_to(Point::new(r.x, r.y + r.height - bl.y), ferroui_rendering_contracts::Size::new(bl.x, bl.y), 0.0, false, SweepDirection::Clockwise, true);
        }
        builder.line_to(Point::new(r.x, r.y + tl.y), true);
        if tl.x > 0.0 && tl.y > 0.0 {
            builder.arc_to(Point::new(r.x + tl.x, r.y), ferroui_rendering_contracts::Size::new(tl.x, tl.y), 0.0, false, SweepDirection::Clockwise, true);
        }
        builder.end_figure(true);
        builder.finish()
    }

    /// A clip of the shapes in `data` (vector mask), with an operation (intersect or difference).
    /// The mask is a texture of the size of the target: the clips of rectangles and rounded
    /// rectangles do not come here (see `push_analytic_clip`).
    ///
    /// Oversized zoomed masks (> 4092 px) are clipped into device space against the visible
    /// viewport/clip rect so ProGPU's vector clip atlas never fails with `status 3`.
    fn vector_mask(&mut self, data: &PathData, operation: u32) -> VectorMask {
        let bounds = data.bounds();
        if !has_area(bounds) {
            return VectorMask::Empty;
        }
        let Some((max_scale, _)) = path_transform_scales(&self.current.transform) else {
            return VectorMask::Empty;
        };
        let (min_x, min_y) = (bounds.x as f32, bounds.y as f32);
        let (max_x, max_y) = ((bounds.x + bounds.width) as f32, (bounds.y + bounds.height) as f32);
        if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() || max_x <= min_x || max_y <= min_y {
            return VectorMask::Empty;
        }
        let target_bounds = transform_bounds(bounds, &self.current.transform);
        let visible = self.visible_clip_rect(None);
        if self.clipped_out(target_bounds) || visible.is_some_and(|v| !has_area(intersect(target_bounds, v))) {
            return VectorMask::Empty;
        }
        let fill_rule = match data.fill_rule() {
            ferroui_rendering_contracts::media::FillRule::EvenOdd => PROGPU_NATIVE_FILL_RULE_EVEN_ODD,
            ferroui_rendering_contracts::media::FillRule::NonZero => PROGPU_NATIVE_FILL_RULE_NON_ZERO,
        };
        if Self::path_raster_exceeds_atlas(min_x, min_y, max_x, max_y, max_scale) {
            let Some(visible) = visible else {
                return VectorMask::Failed;
            };
            let mut clip = intersect(target_bounds, visible);
            if !has_area(clip) {
                return VectorMask::Empty;
            }
            clip = clip.inflate(2.0);
            if clip.width > Self::MAX_CLIP_TILE {
                let cx = clip.x + clip.width * 0.5;
                clip.x = cx - Self::MAX_CLIP_TILE * 0.5;
                clip.width = Self::MAX_CLIP_TILE;
            }
            if clip.height > Self::MAX_CLIP_TILE {
                let cy = clip.y + clip.height * 0.5;
                clip.y = cy - Self::MAX_CLIP_TILE * 0.5;
                clip.height = Self::MAX_CLIP_TILE;
            }
            let Some((dev_segments, dev_bounds)) = data.clip_to_device_rect(&self.current.transform, clip, 0.25) else {
                return VectorMask::Empty;
            };
            let (dmin_x, dmin_y) = (dev_bounds.x as f32, dev_bounds.y as f32);
            let (dmax_x, dmax_y) = ((dev_bounds.x + dev_bounds.width) as f32, (dev_bounds.y + dev_bounds.height) as f32);
            if !dmin_x.is_finite()
                || !dmin_y.is_finite()
                || !dmax_x.is_finite()
                || !dmax_y.is_finite()
                || dmax_x <= dmin_x
                || dmax_y <= dmin_y
                || Self::path_raster_exceeds_atlas(dmin_x, dmin_y, dmax_x, dmax_y, 1.0)
            {
                return VectorMask::Failed;
            }
            let path = progpu_native_scene_clip_path {
                segment_offset: 0,
                segment_count: dev_segments.len() as u64,
                boolean_node_offset: 0,
                boolean_node_count: 0,
                min_x: dmin_x,
                min_y: dmin_y,
                max_x: dmax_x,
                max_y: dmax_y,
                transform: identity(),
                fill_rule,
                sample_grid: PATH_SAMPLE_GRID,
                operation,
                reserved: 0,
            };
            let result = self.scene_raw().add_vector_clip_mask(&[path], &dev_segments, 1.0);
            return self.record(result).map_or(VectorMask::Failed, VectorMask::Mask);
        }
        let segments = data.filled_segments();
        if segments.is_empty() {
            return VectorMask::Empty;
        }
        let path = progpu_native_scene_clip_path {
            segment_offset: 0,
            segment_count: segments.len() as u64,
            boolean_node_offset: 0,
            boolean_node_count: 0,
            min_x,
            min_y,
            max_x,
            max_y,
            transform: affine(&self.current.transform),
            fill_rule,
            sample_grid: PATH_SAMPLE_GRID,
            operation,
            reserved: 0,
        };
        let result = self.scene_raw().add_vector_clip_mask(&[path], &segments, 1.0);
        self.record(result).map_or(VectorMask::Failed, VectorMask::Mask)
    }

    fn box_shadows(&mut self, brush: Option<&dyn IBrush>, rect: &RoundedRect, shadows: &BoxShadows) {
        if rect.rect.width > 8192.0 || rect.rect.height > 8192.0 {
            return;
        }
        let uniform = rect.is_uniform() && rect.radii_top_left.x == rect.radii_top_left.y;
        let opaque = Self::opaque(brush);
        for shadow in shadows.iter() {
            if shadow.color.a == 0 || shadow.is_inset {
                continue;
            }
            if !uniform {
                notes::note_once("box-shadow", "outset box shadows of rectangles with different corner radii are not drawn by the ProGPU backend yet");
                continue;
            }
            let sigma = blur_radius_to_sigma(shadow.blur);
            let spread = shadow.spread;
            let radius = if rect.radii_top_left.x > 0.0 { (rect.radii_top_left.x + spread).max(0.0) } else { 0.0 };
            let box_rect = Rect::new(
                rect.rect.x - spread + shadow.offset_x,
                rect.rect.y - spread + shadow.offset_y,
                (rect.rect.width + 2.0 * spread).max(0.0),
                (rect.rect.height + 2.0 * spread).max(0.0),
            );
            let reach = 3.0 * sigma as f64;
            let bounds = transform_bounds(
                Rect::new(box_rect.x - reach, box_rect.y - reach, box_rect.width + 2.0 * reach, box_rect.height + 2.0 * reach),
                &self.current.transform,
            );
            if self.clipped_out(bounds) || self.visible_clip_rect(None).is_some_and(|v| !has_area(intersect(bounds, v))) {
                continue;
            }
            let color = native_color(shadow.color, 1.0);
            let Some(brush_index) = self.solid_color_brush_index(color) else { return };
            // The shadow is outside its element: under an element that is not opaque, a
            // difference mask of the element keeps it out. When another clip mask is already
            // active on the draw state, apply the difference mask via a bounded masked layer so
            // both masks take effect.
            let saved = self.current;
            let mut pushed_difference_layer = false;
            if !opaque && has_area(rect.rect) {
                let element = Self::rounded_rect_path(rect);
                if let VectorMask::Mask(mask) = self.vector_mask(&element, PROGPU_NATIVE_CLIP_DIFFERENCE) {
                    if self.current.mask == NO_INDEX {
                        self.current.mask = mask;
                        self.changed();
                    } else if has_area(bounds) {
                        let layer = progpu_native_scene_layer {
                            struct_size: std::mem::size_of::<progpu_native_scene_layer>() as u32,
                            flags: PROGPU_NATIVE_SCENE_LAYER_BOUNDS,
                            bounds: image_rect(bounds),
                            opacity: 1.0,
                            blend_mode: PROGPU_NATIVE_BLEND_SRC_OVER,
                            mask_resource_index: mask,
                            effect_resource_index: NO_INDEX,
                            content_revision: 0,
                            composite_revision: 0,
                            reserved0: 0,
                            reserved1: 0,
                        };
                        let result = self.scene().push_layer(&layer);
                        self.record(result);
                        pushed_difference_layer = true;
                    }
                }
            }
            let (primitive, family) = if sigma > 0.0 {
                (Self::primitive(PROGPU_NATIVE_PRIMITIVE_SHADOW, box_rect, radius, sigma as f64), 3u8)
            } else {
                (Self::primitive(PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE, box_rect, radius, 0.0), 1u8)
            };
            self.analytic_with_family(primitive, brush_index, bounds, family);
            if pushed_difference_layer {
                let result = self.scene().pop_layer();
                self.record(result);
            } else if self.current.mask != saved.mask {
                self.current = saved;
                self.changed();
            }
        }
    }

    fn inset_box_shadows(&mut self, rect: RoundedRect, shadows: &BoxShadows) {
        if !has_area(rect.rect) || rect.rect.width > 8192.0 || rect.rect.height > 8192.0 {
            return;
        }
        let shadows = shadows.iter().filter(|shadow| {
            shadow.is_inset && shadow.color.a != 0
                && [shadow.offset_x, shadow.offset_y, shadow.blur, shadow.spread].iter().all(|value| value.is_finite())
        });
        for shadow in shadows {
            let radius = shadow.blur.max(0.0);
            let reach = f64::from(blur_radius_to_sigma(radius)) * 3.0;
            let source = rect.rect.inflate(reach);
            let mut hole = rect.deflate(shadow.spread, shadow.spread);
            hole.rect = hole.rect.translate(Vector::new(shadow.offset_x, shadow.offset_y));
            let brush = ImmutableSolidColorBrush::new(shadow.color);
            let outer = PathData::rectangle(source);
            let ring = if has_area(hole.rect) {
                let Some(ring) = outer.combine(&Self::rounded_rect_path(&hole), GeometryCombineMode::Exclude) else {
                    continue;
                };
                ring
            } else {
                outer
            };

            if radius == 0.0 {
                // A draw state can clip a sharp shadow with the complete analytic chain.
                self.push_clip_rounded(rect);
                self.fill_path(&ring, &brush);
                self.pop_clip();
                continue;
            }

            // ProGPU composites only one analytic mask per layer. Isolate inherited clips
            // individually rather than attaching the whole per-draw chain to the blur layer.
            let saved = self.current;
            let analytic = std::mem::take(&mut self.analytic);
            let mut inherited_clips = 0;
            if !analytic.is_empty() {
                let bounds = transform_bounds(source, &self.current.transform);
                for mask in &analytic {
                    let result = self.scene_raw().add_rounded_rectangle_mask(mask);
                    if let Some(index) = self.record(result) {
                        self.push_masked_layer(index, Some(bounds));
                        inherited_clips += 1;
                    }
                }
                self.current.mask = NO_INDEX;
                self.changed();
            }

            // Clip the composited blur to the original box so its interior edge can still
            // read the halo outside the box. The outline is drawn after the inset shadow.
            self.push_clip_rounded(rect);
            self.push_effect(Some(source), &ImmutableBlurEffect::new(radius));
            self.fill_path(&ring, &brush);
            self.pop_effect();
            self.pop_clip();
            for _ in 0..inherited_clips {
                self.pop_clip();
            }
            if !analytic.is_empty() {
                self.analytic = analytic;
                self.current = saved;
                self.changed();
            }
        }
    }

    /// The image resource of the scene for a bitmap: a layer of the same device (sampled from
    /// its texture), a zero-copy external media frame (direct single-pass sRGB passthrough or
    /// dual-plane `PRIMARY`+`CHROMA` planar YUV with `progpu_native_scene_image_effect`, falling
    /// back to lazy GPU conversion when needed), or a bitmap of pixels (uploaded into a 2D shelf
    /// atlas or dedicated texture), added once per scene. None (with a note) for what the backend
    /// cannot sample.
    fn image_with_effect(
        &mut self,
        source: &dyn IBitmapImpl,
    ) -> Option<(
        SceneImage,
        Option<progpu_native_sys::progpu::progpu_native_scene_image_effect>,
        Option<DirectExternalFrameGeom>,
    )> {
        let any = source.as_any();
        if let Some(layer) = any.downcast_ref::<ProGpuLayer>() {
            let texture = layer.texture()?;
            if !self.gpu.as_ref().is_some_and(|gpu| Rc::ptr_eq(gpu.device(), texture.device())) {
                notes::note_once("layer-device", "a layer of another device is not drawn by the ProGPU backend");
                return None;
            }
            let (width, height) = (texture.width(), texture.height());
            let index = self.register_external_texture(texture.clone(), None)?;
            return Some((SceneImage::full(index, width, height, width * 4, true, false), None, None));
        }
        if let Some(frame) = any.downcast_ref::<crate::shared_frame::ProGpuSharedFrameBitmap>() {
            let gpu = self.gpu.as_ref()?;
            if gpu.device().id() != frame.device_id() || gpu.device().is_lost() {
                return None;
            }
            #[cfg(any(not(target_os = "emscripten"), test))]
            let inside_fragment = self.groups.as_ref().is_some_and(|groups| groups.fragment.is_some());
            #[cfg(not(any(not(target_os = "emscripten"), test)))]
            let inside_fragment = false;

            if !inside_fragment {
                if let Some(direct) = frame.direct_external_binding() {
                    let visible = direct.visible;
                    let (out_w, out_h) =
                        crate::shared_frame::oriented_size(visible, direct.orientation.rotation);
                    let uncropped = visible.x == 0
                        && visible.y == 0
                        && visible.width == direct.width
                        && visible.height == direct.height;
                    let needs_geom = !uncropped
                        || direct.orientation.origin_bottom_left
                        || direct.orientation.rotation != FrameRotation::None
                        || direct.orientation.mirrored;
                    let geom = needs_geom.then_some(DirectExternalFrameGeom {
                        tex_height: direct.height,
                        visible,
                        rotation: direct.orientation.rotation,
                        mirrored: direct.orientation.mirrored,
                        origin_bottom_left: direct.orientation.origin_bottom_left,
                    });

                    if !direct.is_direct_planar_yuv {
                        let (tex_w, tex_h) = (direct.width, direct.height);
                        let index = self.register_direct_external_texture(
                            direct.primary_texture,
                            None,
                            direct.owner,
                            direct.lease,
                        )?;
                        let image = SceneImage {
                            index,
                            width: out_w,
                            height: out_h,
                            tex_width: tex_w,
                            tex_height: tex_h,
                            atlas_x: 0,
                            atlas_y: 0,
                            row_bytes: tex_w * 4,
                            premultiplied: direct.premultiplied,
                            opaque: direct.opaque,
                        };
                        return Some((image, None, geom));
                    }
                    if direct.is_direct_planar_yuv {
                        if let Some(chroma) = direct.chroma_texture {
                            let (tex_w, tex_h) = (direct.width, direct.height);
                            let index = self.register_direct_external_texture(
                                direct.primary_texture,
                                Some(chroma),
                                direct.owner,
                                direct.lease,
                            )?;
                            // Clear orientation bits 0..5 on `image_effect.yuv_blue[3]` so
                            // `ImageEffect.wgsl` does not double-rotate/flip around full [0, 1]^2
                            // when `DirectExternalFrameGeom` applies exact cropped orientation via
                            // quad geometry, while preserving bit 5 (HDR_PQ) and bit 6 (PREMULTIPLIED).
                            let mut effect = direct.image_effect;
                            if needs_geom {
                                let ext_flags = (effect.yuv_blue[3].max(0.0) + 0.5) as u32;
                                effect.yuv_blue[3] = (ext_flags & !31u32) as f32;
                            }
                            let image = SceneImage {
                                index,
                                width: out_w,
                                height: out_h,
                                tex_width: tex_w,
                                tex_height: tex_h,
                                atlas_x: 0,
                                atlas_y: 0,
                                row_bytes: tex_w * 4,
                                premultiplied: direct.premultiplied,
                                opaque: direct.opaque,
                            };
                            return Some((image, Some(effect), geom));
                        }
                    }
                }
            }

            let texture = frame.texture(gpu)?;
            let (width, height) = (texture.width(), texture.height());
            let index = self.register_external_texture(texture, None)?;
            return Some((
                SceneImage::full(index, width, height, width * 4, true, frame.is_opaque()),
                None,
                None,
            ));
        }
        if let Some(bitmap) = any.downcast_ref::<ProGpuBitmap>() {
            let key = (bitmap.id(), bitmap.version());
            if let Some(image) = self.bitmaps.get(&key) {
                return Some((*image, None, None));
            }
            let size = bitmap.pixel_size();
            if size.width <= 0 || size.height <= 0 {
                return None;
            }
            let (width, height) = (size.width as u32, size.height as u32);
            let is_rgb565 = bitmap.pixel_format() == PixelFormat::RGB565;
            let row_bytes = if is_rgb565 { width * 4 } else { bitmap.row_bytes() as u32 };
            let bgra = bitmap.pixel_format() == PixelFormat::BGRA8888;
            let alpha = bitmap.pixel_alpha_format();
            // When a GPU device is available and the bitmap is tightly packed, upload it once to a
            // cached 2D shelf atlas tile (<= 512x512 immutable) or dedicated GPU texture so
            // subsequent frames avoid copying pixels into the stream and share atlas bindings.
            if let Some(gpu) = self.gpu.clone() {
                if row_bytes == width * 4 {
                    let cached = gpu.cached_bitmap_texture(
                        bitmap.id(),
                        bitmap.version(),
                        width,
                        height,
                        bgra,
                        bitmap.is_mutable(),
                        |write| {
                            if is_rgb565 {
                                let rgba = bitmap.with_pixels_for_upload(|pixels| {
                                    crate::bitmap::rgb565_to_rgba8888(pixels, width as usize, height as usize, bitmap.row_bytes())
                                });
                                write(&rgba);
                            } else {
                                bitmap.with_pixels_for_upload(write);
                            }
                        },
                    );
                    if cached.freshly_uploaded {
                        bitmap.note_gpu_uploaded();
                    }
                    let (tex_width, tex_height) = (cached.texture.width(), cached.texture.height());
                    let index = self.register_external_texture(cached.texture, cached.pin)?;
                    let image = SceneImage {
                        index,
                        width,
                        height,
                        tex_width,
                        tex_height,
                        atlas_x: cached.atlas_x,
                        atlas_y: cached.atlas_y,
                        row_bytes: tex_width * 4,
                        premultiplied: !is_rgb565 && alpha == AlphaFormat::Premul,
                        opaque: is_rgb565 || alpha == AlphaFormat::Opaque,
                    };
                    self.bitmaps.insert(key, image);
                    return Some((image, None, None));
                }
            }
            let result = if is_rgb565 {
                let rgba = bitmap.with_pixels_for_upload(|pixels| {
                    crate::bitmap::rgb565_to_rgba8888(pixels, width as usize, height as usize, bitmap.row_bytes())
                });
                self.scene_raw().add_pixel_image(width, height, row_bytes, &rgba, false)
            } else {
                bitmap.with_pixels_for_upload(|pixels| self.scene_raw().add_pixel_image(width, height, row_bytes, pixels, bgra))
            };
            let index = self.record(result)?;
            let image = SceneImage::full(
                index,
                width,
                height,
                row_bytes,
                !is_rgb565 && alpha == AlphaFormat::Premul,
                is_rgb565 || alpha == AlphaFormat::Opaque,
            );
            self.bitmaps.insert(key, image);
            return Some((image, None, None));
        }
        notes::note_once("bitmap-kind", "a bitmap of another backend is not drawn by the ProGPU backend");
        None
    }

    fn state_entry(&self) -> ClipEntry {
        ClipEntry::State { clip_rect: self.current.clip_rect, mask: self.current.mask, analytic: self.analytic.len() }
    }

    /// A clip that leaves nothing: the clip of a shape without an area.
    fn push_empty_clip(&mut self) {
        self.clips.push(self.state_entry());
        self.current.clip_rect = Some(Rect::new(0.0, 0.0, 0.0, 0.0));
        self.changed();
    }

    /// A clip of a mask with a texture (a geometry): the mask of the state, or under another
    /// mask a layer masked by it.
    fn push_mask_clip(&mut self, mask: VectorMask) {
        let mask = match mask {
            VectorMask::Mask(id) => id,
            VectorMask::Empty => {
                self.push_empty_clip();
                return;
            }
            VectorMask::Failed => {
                // The scene has failed: the frame is not drawn, and the clip is kept for its pop.
                self.clips.push(self.state_entry());
                return;
            }
        };
        if self.current.mask == NO_INDEX {
            self.clips.push(self.state_entry());
            self.current.mask = mask;
            self.changed();
        } else {
            self.push_masked_layer(mask, None);
        }
    }

    /// A clip as a layer masked by `mask`: how a mask nests in a mask it cannot join.
    fn push_masked_layer(&mut self, mask: u32, bounds: Option<Rect>) {
        let layer = progpu_native_scene_layer {
            struct_size: std::mem::size_of::<progpu_native_scene_layer>() as u32,
            flags: if bounds.is_some() { PROGPU_NATIVE_SCENE_LAYER_BOUNDS } else { 0 },
            bounds: bounds.map(image_rect).unwrap_or(progpu_native_image_rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 }),
            opacity: 1.0,
            blend_mode: PROGPU_NATIVE_BLEND_SRC_OVER,
            mask_resource_index: mask,
            effect_resource_index: NO_INDEX,
            content_revision: 0,
            composite_revision: 0,
            reserved0: 0,
            reserved1: 0,
        };
        let result = self.scene().push_layer(&layer);
        self.record(result);
        self.clips.push(ClipEntry::Layer);
    }

    /// A clip of a rectangle or a rounded rectangle under the current transform, evaluated by
    /// the engine per pixel of each draw: no mask texture, whatever the rotation. Clips nested
    /// in each other join in one chain of masks; past the length of a chain, and under a mask
    /// with a texture, the clip is a masked layer.
    fn push_analytic_clip(&mut self, rect: Rect, corner_radii_x: [f32; 4], corner_radii_y: [f32; 4]) {
        if !has_area(rect) || !invertible(&self.current.transform) {
            self.push_empty_clip();
            return;
        }
        let aligned = axis_aligned(&self.current.transform);
        let aligned_target = if aligned {
            let target = transform_bounds(rect, &self.current.transform);
            if self.clipped_out(target)
                || (self.clip_region.is_some() && matches!(self.region_hits(target), RegionHits::Empty))
            {
                self.push_empty_clip();
                return;
            }
            Some(target)
        } else {
            None
        };
        let mask = progpu_native_scene_layer_mask {
            struct_size: std::mem::size_of::<progpu_native_scene_layer_mask>() as u32,
            kind: PROGPU_NATIVE_SCENE_LAYER_MASK_ROUNDED_RECTANGLE,
            flags: 0,
            reserved: 0,
            bounds: image_rect(rect),
            transform: affine(&self.current.transform),
            corner_radii_x,
            corner_radii_y,
            opacity: 1.0,
            reserved0: 0,
            reserved1: 0,
            reserved2: 0,
        };
        let textured = self.current.mask != NO_INDEX && self.analytic.is_empty();
        if textured || self.analytic.len() >= PROGPU_NATIVE_SCENE_MAX_ANALYTIC_MASKS as usize {
            let result = self.scene_raw().add_rounded_rectangle_mask(&mask);
            match self.record(result) {
                Some(mask) => self.push_masked_layer(mask, None),
                None => self.clips.push(self.state_entry()),
            }
            return;
        }
        let entry = self.state_entry();
        self.analytic.push(mask);
        self.current.mask = PENDING_ANALYTIC_MASK;
        if let Some(target) = aligned_target {
            let target = target.inflate(1.5);
            self.current.clip_rect = Some(match self.current.clip_rect {
                Some(current) => intersect(current, target),
                None => target,
            });
        }
        self.changed();
        self.clips.push(entry);
    }

    fn region_vector_mask(&mut self, rects: &[Rect]) -> Option<u32> {
        let mut builder = crate::geometry::PathBuilder::default();
        use ferroui_rendering_contracts::platform::IGeometryContext;
        for r in rects {
            let (l, t, ri, b) = (r.x, r.y, r.x + r.width, r.y + r.height);
            builder.begin_figure(Point::new(l, t), true);
            builder.line_to(Point::new(ri, t), true);
            builder.line_to(Point::new(ri, b), true);
            builder.line_to(Point::new(l, b), true);
            builder.end_figure(true);
        }
        let data = builder.finish();
        // `rects` are already in device pixels, so build the vector mask under identity transform.
        let saved = self.current.transform;
        self.current.transform = Matrix::IDENTITY;
        let mask = self.vector_mask(&data, PROGPU_NATIVE_CLIP_INTERSECT);
        self.current.transform = saved;
        match mask {
            VectorMask::Mask(id) => Some(id),
            VectorMask::Empty | VectorMask::Failed => None,
        }
    }

    fn try_draw_analytic_shape(&mut self, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>, shape: AnalyticShape) -> (bool, bool) {
        if !invertible(&self.current.transform) {
            return (false, false);
        }
        match shape {
            AnalyticShape::RoundedRect(rrect) => {
                let rrect = Self::clamp_rounded_rect(rrect);
                let uniform = rrect.is_uniform()
                    && (rrect.radii_top_left.x - rrect.radii_top_left.y).abs() <= 1e-4 * rrect.radii_top_left.x.max(1.0);
                if uniform {
                    let radius = rrect.radii_top_left.x;
                    let analytic_pen = pen.filter(|pen| {
                        pen.dash_style().is_none() && (radius > 0.0 || pen.line_join() == PenLineJoin::Miter)
                    });
                    let fill_ok = brush.is_some();
                    let stroke_ok = analytic_pen.is_some();
                    if fill_ok || stroke_ok {
                        self.draw_rectangle(brush, analytic_pen, rrect, &BoxShadows::default());
                    }
                    return (fill_ok || brush.is_none(), stroke_ok || pen.is_none());
                }
                let local = rrect.rect;
                let half_min = local.width.min(local.height) * 0.5;
                let circular_4 = (rrect.radii_top_left.x - rrect.radii_top_left.y).abs() <= 1e-4 * rrect.radii_top_left.x.max(1.0)
                    && (rrect.radii_top_right.x - rrect.radii_top_right.y).abs() <= 1e-4 * rrect.radii_top_right.x.max(1.0)
                    && (rrect.radii_bottom_right.x - rrect.radii_bottom_right.y).abs() <= 1e-4 * rrect.radii_bottom_right.x.max(1.0)
                    && (rrect.radii_bottom_left.x - rrect.radii_bottom_left.y).abs() <= 1e-4 * rrect.radii_bottom_left.x.max(1.0)
                    && rrect.radii_top_left.x <= half_min + 1e-4
                    && rrect.radii_top_right.x <= half_min + 1e-4
                    && rrect.radii_bottom_right.x <= half_min + 1e-4
                    && rrect.radii_bottom_left.x <= half_min + 1e-4;
                if !circular_4 {
                    return (false, false);
                }
                let can_rrect4 = self.can_use_fast_rrect4();
                let solid_fill = brush.filter(|b| b.as_solid_color_brush().is_some() && !is_tile_brush(*b));
                let mut fill_done = false;
                if let Some(fill_brush) = solid_fill {
                    let rect_family = Self::analytic_family_of(PROGPU_NATIVE_PRIMITIVE_RECTANGLE, fill_brush);
                    if let Some(index) = self.brush(fill_brush, local) {
                        if self.try_fill_large_rounded_rect_strips(&rrect, index, rect_family) {
                            fill_done = true;
                        } else if can_rrect4 {
                            let bounds = transform_bounds(local, &self.current.transform);
                            self.rrect4_solid(&rrect, 0.0, index, bounds);
                            fill_done = true;
                        } else if let Some((expanded, radius)) = Self::clipped_uniform_rrect(&rrect) {
                            self.push_clip(local);
                            let bounds = transform_bounds(local, &self.current.transform);
                            self.analytic_with_family(
                                Self::primitive(PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE, expanded, radius, 0.0),
                                index,
                                bounds,
                                1,
                            );
                            self.pop_clip();
                            fill_done = true;
                        }
                    }
                }
                let all_rounded = rrect.radii_top_left.x > 0.0
                    && rrect.radii_top_right.x > 0.0
                    && rrect.radii_bottom_right.x > 0.0
                    && rrect.radii_bottom_left.x > 0.0;
                let mut stroke_done = false;
                if can_rrect4 && all_rounded {
                    if let Some(stroke_pen) = pen.filter(|p| p.thickness() > 0.0 && p.dash_style().is_none()) {
                        if let Some(stroke_brush) = stroke_pen.brush() {
                            if stroke_brush.as_solid_color_brush().is_some() && !is_tile_brush(stroke_brush.as_ref()) {
                                if let Some(index) = self.brush(stroke_brush.as_ref(), local) {
                                    let half = stroke_pen.thickness() * 0.5;
                                    let outer = transform_bounds(
                                        Rect::new(
                                            local.x - half,
                                            local.y - half,
                                            local.width + stroke_pen.thickness(),
                                            local.height + stroke_pen.thickness(),
                                        ),
                                        &self.current.transform,
                                    );
                                    self.rrect4_solid(&rrect, stroke_pen.thickness(), index, outer);
                                    stroke_done = true;
                                }
                            }
                        }
                    }
                }
                (fill_done || brush.is_none(), stroke_done || pen.is_none())
            }
            AnalyticShape::Ellipse(rect) => {
                let analytic_pen = pen.filter(|pen| pen.dash_style().is_none());
                let fill_ok = brush.is_some();
                let stroke_ok = analytic_pen.is_some();
                if fill_ok || stroke_ok {
                    self.draw_ellipse(brush, analytic_pen, rect);
                }
                (fill_ok || brush.is_none(), stroke_ok || pen.is_none())
            }
            AnalyticShape::RoundedBorder(border) => {
                let mut fill_done = false;
                if let Some(fill_brush) = brush.filter(|b| !is_tile_brush(*b)) {
                    let outer_bounds = transform_bounds(border.clip, &self.current.transform);
                    if fill_brush.as_solid_color_brush().is_some() {
                        if let Some(index) = self.brush(fill_brush, border.clip) {
                            let edge_family = Self::analytic_family_of(PROGPU_NATIVE_PRIMITIVE_RECTANGLE, fill_brush);
                            if self.try_draw_rounded_border_strips(&border, index, edge_family) {
                                fill_done = true;
                            }
                        }
                    }
                    if !fill_done && border.uniform_radius {
                        if let Some(index) = self.brush(fill_brush, border.clip) {
                            let stroke_family = if fill_brush.as_solid_color_brush().is_some() { 1 } else { 2 };
                            if border.needs_clip {
                                self.push_clip(border.clip);
                            }
                            self.analytic_with_family(
                                Self::primitive(
                                    PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE,
                                    border.stroke_rect.rect,
                                    border.stroke_rect.radii_top_left.x,
                                    border.thickness,
                                ),
                                index,
                                outer_bounds,
                                stroke_family,
                            );
                            if border.needs_clip {
                                self.pop_clip();
                            }
                            fill_done = true;
                        }
                    } else if !fill_done && fill_brush.as_solid_color_brush().is_some() && self.can_use_fast_rrect4() {
                        let extra_analytic = if border.needs_clip && !axis_aligned(&self.current.transform) { 1 } else { 0 };
                        if self.analytic.len() + extra_analytic < PROGPU_NATIVE_SCENE_MAX_ANALYTIC_MASKS as usize {
                            if let Some(index) = self.brush(fill_brush, border.clip) {
                                if border.needs_clip {
                                    self.push_clip(border.clip);
                                }
                                self.rrect4_solid(&border.stroke_rect, border.thickness, index, outer_bounds);
                                if border.needs_clip {
                                    self.pop_clip();
                                }
                                fill_done = true;
                            }
                        }
                    }
                }
                (fill_done || brush.is_none(), pen.is_none())
            }
        }
    }

    fn mark_compositing_layers_isolated(&mut self) {
        for entry in &mut self.layers {
            if let LayerEntry::Compositing { arena_offset, isolated } = entry {
                if !*isolated {
                    *isolated = true;
                    let offset = *arena_offset;
                    if let Some(scene) = self.scene.as_mut() {
                        scene.set_layer_force_isolation(offset);
                    }
                    #[cfg(not(target_os = "emscripten"))]
                    {
                        self.has_effects = true;
                    }
                }
            }
        }
    }

    fn push_scene_layer(&mut self, bounds: Option<Rect>, opacity: f64, blend_mode: u32) {
        self.push_scene_layer_with_flags(bounds, opacity, blend_mode, 0);
    }

    fn push_scene_layer_with_flags(&mut self, bounds: Option<Rect>, opacity: f64, blend_mode: u32, extra_flags: u32) {
        if blend_mode != PROGPU_NATIVE_BLEND_SRC_OVER {
            self.mark_compositing_layers_isolated();
            self.mark_has_effects();
        } else if (extra_flags & PROGPU_NATIVE_SCENE_LAYER_FORCE_ISOLATION) != 0 {
            self.mark_has_effects();
        }
        let mut target = bounds.map(|bounds| transform_bounds(bounds, &self.current.transform));
        if let Some(current) = self.current.clip_rect {
            target = Some(match target {
                Some(b) => intersect(b, current),
                None => current,
            });
        }
        let mut mask_resource_index = NO_INDEX;
        if let Some(rects) = self.clip_region.clone() {
            let probe = target.unwrap_or_else(|| Rect::new(0.0, 0.0, self.viewport.width as f64, self.viewport.height as f64));
            match self.region_hits(probe) {
                RegionHits::Empty => {
                    target = Some(Rect::new(0.0, 0.0, 0.0, 0.0));
                }
                RegionHits::Single(r) => {
                    target = Some(match target {
                        Some(b) => intersect(b, r),
                        None => r,
                    });
                }
                RegionHits::Many(hits) => {
                    if !is_advanced_group_blend(blend_mode) {
                        if let Some(mask) = self.region_vector_mask(&hits) {
                            mask_resource_index = mask;
                        } else if let Some(mask) = self.region_vector_mask(&rects) {
                            mask_resource_index = mask;
                        }
                    }
                }
            }
        }
        let mut flags = extra_flags;
        let mut layer_bounds = target;
        let mut reserved0 = 0u32;
        let isolated = opacity < 1.0
            || blend_mode != PROGPU_NATIVE_BLEND_SRC_OVER
            || (extra_flags & PROGPU_NATIVE_SCENE_LAYER_FORCE_ISOLATION) != 0;
        // Top-level unmasked opacity/blend groups pack onto shared full-viewport group pages in
        // ProGPU without reallocating per-layer textures; inflating their bounds to 64px buckets
        // creates false overlaps between sibling tiles and splits them across extra group pages.
        let uses_standalone_slot = !self.layers.is_empty()
            || mask_resource_index != NO_INDEX
            || (extra_flags
                & (PROGPU_NATIVE_SCENE_LAYER_BACKDROP
                    | PROGPU_NATIVE_SCENE_LAYER_INITIALIZE_FROM_BACKGROUND
                    | PROGPU_NATIVE_SCENE_LAYER_CACHE_CONTENT))
                != 0;
        if isolated && uses_standalone_slot && opacity > 0.0 && self.viewport != UNKNOWN_VIEWPORT {
            if let Some(exact) = target {
                if has_area(exact) {
                    const LAYER_ALLOC_BUCKET: f64 = 64.0;
                    let vp_w = self.viewport.width as f64;
                    let vp_h = self.viewport.height as f64;
                    let left = exact.x.floor().clamp(0.0, vp_w);
                    let top = exact.y.floor().clamp(0.0, vp_h);
                    let right = (exact.x + exact.width).ceil().clamp(left, vp_w);
                    let bottom = (exact.y + exact.height).ceil().clamp(top, vp_h);
                    let w = right - left;
                    let h = bottom - top;
                    if w > 0.0 && h > 0.0 {
                        let quant_w = (w / LAYER_ALLOC_BUCKET).ceil() * LAYER_ALLOC_BUCKET;
                        let quant_h = (h / LAYER_ALLOC_BUCKET).ceil() * LAYER_ALLOC_BUCKET;
                        let q_right = (left + quant_w).min(vp_w);
                        let q_bottom = (top + quant_h).min(vp_h);
                        let q_left = (q_right - quant_w).max(0.0).min(left);
                        let q_top = (q_bottom - quant_h).max(0.0).min(top);
                        if (q_right - q_left) > w || (q_bottom - q_top) > h {
                            let mut state = SceneBuilder::identity_state();
                            state.flags = PROGPU_NATIVE_SCENE_STATE_CLIP_RECT;
                            state.clip_rect = image_rect(exact);
                            state.opacity = 1.0;
                            let added = self.scene_raw().add_state(&state);
                            if let Some(state_index) = self.record(added) {
                                flags |= PROGPU_NATIVE_SCENE_LAYER_COMPOSITE_STATE;
                                reserved0 = state_index;
                                layer_bounds = Some(Rect::new(q_left, q_top, q_right - q_left, q_bottom - q_top));
                            }
                        }
                    }
                }
            }
        }
        if layer_bounds.is_some() {
            flags |= PROGPU_NATIVE_SCENE_LAYER_BOUNDS;
        }
        let layer = progpu_native_scene_layer {
            struct_size: std::mem::size_of::<progpu_native_scene_layer>() as u32,
            flags,
            bounds: layer_bounds.map(image_rect).unwrap_or(progpu_native_image_rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 }),
            opacity: opacity as f32,
            blend_mode,
            mask_resource_index,
            effect_resource_index: NO_INDEX,
            content_revision: 0,
            composite_revision: 0,
            reserved0,
            reserved1: 0,
        };
        let result = self.scene().push_layer(&layer);
        self.record(result);
        self.layers.push(LayerEntry::Layer);
    }

    fn pop_scene_layer(&mut self) {
        if self.layers.is_empty() && !self.perspectives.is_empty() {
            let saved_logical = self.perspectives.last().map(|p| p.requested_logical);
            self.leave_perspective();
            self.pop_scene_layer();
            if let Some(logical) = saved_logical {
                self.set_transform_with_perspective(logical);
            }
            return;
        }
        if let Some(entry) = self.layers.pop() {
            let mut pop_region_wrapper = false;
            match entry {
                LayerEntry::Layer | LayerEntry::Compositing { .. } => {}
                LayerEntry::TileMask(mask) => self.apply_tile_mask(*mask),
                LayerEntry::EffectLayer { clip_rect, mask, analytic, clip_region, region_wrapper } => {
                    self.flush_analytic();
                    self.current.clip_rect = clip_rect;
                    self.current.mask = mask;
                    self.analytic = analytic;
                    self.clip_region = clip_region;
                    self.changed();
                    pop_region_wrapper = region_wrapper;
                }
            }
            let result = self.scene().pop_layer();
            self.record(result);
            if pop_region_wrapper {
                let result = self.scene().pop_layer();
                self.record(result);
            }
        }
    }

    fn solid_color_brush_index(&mut self, color: progpu_native_color) -> Option<u32> {
        let key = ([color.r.to_bits(), color.g.to_bits(), color.b.to_bits(), color.a.to_bits()], 1.0f32.to_bits());
        if let Some(index) = self.solid_brushes.get(&key) {
            return Some(index);
        }
        let result = self.scene_raw().add_solid_brush(color, 1.0);
        let index = self.record(result)?;
        self.solid_brushes.insert(key, index);
        Some(index)
    }

    fn emit_opaque_clear_rect(&mut self, eff: Rect, color: progpu_native_color) -> bool {
        if color.a < 1.0
            || !has_area(eff)
            || eff.x.fract() != 0.0
            || eff.y.fract() != 0.0
            || eff.width.fract() != 0.0
            || eff.height.fract() != 0.0
        {
            return false;
        }
        let Some(brush_index) = self.solid_color_brush_index(color) else {
            return true;
        };
        let saved_transform = self.current.transform;
        let saved_clip = self.current.clip_rect;
        let saved_region = self.clip_region.take();
        self.current.transform = Matrix::IDENTITY;
        self.current.clip_rect = Some(eff);
        self.changed();
        let primitive = Self::primitive(PROGPU_NATIVE_PRIMITIVE_RECTANGLE, eff, 0.0, 0.0);
        self.analytic_with_family(primitive, brush_index, eff, 0);
        self.current.transform = saved_transform;
        self.current.clip_rect = saved_clip;
        self.clip_region = saved_region;
        self.changed();
        true
    }
}

impl IDrawingContextImpl for ProGpuDrawingContext {
    fn transform(&self) -> Matrix {
        if let Some(persp) = self.perspectives.last() {
            return persp.requested_logical;
        }
        // The transform of the recording is to its device pixels, after the hidden transform.
        if self.post.1.is_identity() {
            return self.current.transform;
        }
        self.current.transform * self.post.1
    }

    fn set_transform(&mut self, value: Matrix) {
        if !self.perspectives.is_empty() || value.contains_perspective() {
            self.set_transform_with_perspective(value);
            return;
        }
        let value = if self.post.0.is_identity() { value } else { value * self.post.0 };
        if self.current.transform != value {
            self.current.transform = value;
            self.transform_changed();
        }
    }

    fn clear(&mut self, color: Color) {
        self.mark_compositing_layers_isolated();
        if self.current.mask != NO_INDEX {
            // The engine clears through a clip rectangle; under a coverage mask, compose a
            // source-mode layer masked by the active clip so pixels inside the mask are replaced
            // with `color` while pixels outside stay untouched.
            self.draw_color(color, BitmapBlendingMode::Source);
            return;
        }
        let color = native_color(color, 1.0);
        if self.clear_of_the_frame(color) {
            return;
        }
        if let Some(rects) = self.clip_region.clone() {
            let saved_region = self.clip_region.take();
            let saved_clip = self.current.clip_rect;
            for r in rects {
                let eff = match saved_clip {
                    Some(c) => intersect(c, r),
                    None => r,
                };
                if !has_area(eff) {
                    continue;
                }
                if self.emit_opaque_clear_rect(eff, color) {
                    continue;
                }
                self.current.clip_rect = Some(eff);
                self.changed();
                if let Some(state) = self.state() {
                    let result = self.scene().save(state);
                    if self.record(result).is_some() {
                        let result = self.scene().clear_target(color);
                        self.record(result);
                        let result = self.scene().restore();
                        self.record(result);
                    }
                }
            }
            self.current.clip_rect = saved_clip;
            self.clip_region = saved_region;
            self.changed();
            return;
        }
        if self.current.clip_rect.is_none() {
            let result = self.scene().clear_target(color);
            self.record(result);
            return;
        }
        if let Some(clip) = self.current.clip_rect {
            if self.emit_opaque_clear_rect(clip, color) {
                return;
            }
        }
        // The clear goes through the clip rectangle of the state of its scope.
        let Some(state) = self.state() else { return };
        let result = self.scene().save(state);
        if self.record(result).is_some() {
            let result = self.scene().clear_target(color);
            self.record(result);
            let result = self.scene().restore();
            self.record(result);
        }
    }

    fn draw_color(&mut self, color: Color, blend: BitmapBlendingMode) {
        // The destination is kept as it is.
        if blend == BitmapBlendingMode::Destination {
            return;
        }
        // A layer bounded to the active clip rectangle (and analytic clip masks, when present),
        // composed with the blend mode and masked by the coverage clip of the state, holds the
        // colour cleared through the clip: the colour covers the clip whatever the transform,
        // a destination-dependent mode sees what is below, and pixels outside the clip are never
        // touched.
        let blend_mode = native_blend(blend);
        if blend_mode != PROGPU_NATIVE_BLEND_SRC_OVER {
            self.mark_compositing_layers_isolated();
            self.mark_has_effects();
        }
        let mut layer_bounds = self.current.clip_rect;
        for m in &self.analytic {
            let transform = Matrix::new(
                f64::from(m.transform.m11),
                f64::from(m.transform.m12),
                f64::from(m.transform.m21),
                f64::from(m.transform.m22),
                f64::from(m.transform.m31),
                f64::from(m.transform.m32),
            );
            let mask_rect = Rect::new(
                f64::from(m.bounds.x),
                f64::from(m.bounds.y),
                f64::from(m.bounds.width),
                f64::from(m.bounds.height),
            );
            let dev = transform_bounds(mask_rect, &transform);
            layer_bounds = Some(match layer_bounds {
                Some(current) => intersect(current, dev),
                None => dev,
            });
        }
        if let Some(bounds) = layer_bounds {
            if !has_area(bounds) {
                return;
            }
        }
        if self.clip_region.is_some() {
            let probe = layer_bounds.unwrap_or_else(|| Rect::new(0.0, 0.0, self.viewport.width as f64, self.viewport.height as f64));
            match self.region_hits(probe) {
                RegionHits::Empty => return,
                RegionHits::Single(r) => {
                    layer_bounds = Some(match layer_bounds {
                        Some(current) => intersect(current, r),
                        None => r,
                    });
                    if let Some(bounds) = layer_bounds {
                        if !has_area(bounds) {
                            return;
                        }
                    }
                }
                RegionHits::Many(hits) => {
                    self.with_region_slices(hits, |ctx| ctx.draw_color(color, blend));
                    return;
                }
            }
        }
        let Some(mask_resource_index) = self.resolve_analytic_mask() else { return };
        let fill_rect_for_masked_advanced = if is_advanced_group_blend(blend_mode) && mask_resource_index != NO_INDEX {
            layer_bounds.or_else(|| {
                (self.viewport != UNKNOWN_VIEWPORT)
                    .then(|| Rect::new(0.0, 0.0, self.viewport.width as f64, self.viewport.height as f64))
            })
        } else {
            None
        };
        let layer_mask = if fill_rect_for_masked_advanced.is_some() { NO_INDEX } else { mask_resource_index };
        let layer = progpu_native_scene_layer {
            struct_size: std::mem::size_of::<progpu_native_scene_layer>() as u32,
            flags: if layer_bounds.is_some() { PROGPU_NATIVE_SCENE_LAYER_BOUNDS } else { 0 },
            bounds: layer_bounds
                .map(image_rect)
                .unwrap_or(progpu_native_image_rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 }),
            opacity: 1.0,
            blend_mode,
            mask_resource_index: layer_mask,
            effect_resource_index: NO_INDEX,
            content_revision: 0,
            composite_revision: 0,
            reserved0: 0,
            reserved1: 0,
        };
        let result = self.scene().push_layer(&layer);
        if self.record(result).is_none() {
            return;
        }
        let saved_transform = self.current.transform;
        let saved_clip = self.current.clip_rect;
        let saved_region = self.clip_region.take();
        if let Some(bounds) = layer_bounds {
            self.current.clip_rect = Some(bounds);
        }
        let mask = std::mem::replace(&mut self.current.mask, NO_INDEX);
        let analytic = std::mem::take(&mut self.analytic);
        if let Some(fill_rect) = fill_rect_for_masked_advanced {
            if let Some(brush_index) = self.solid_color_brush_index(native_color(color, 1.0)) {
                self.current.transform = Matrix::IDENTITY;
                self.current.mask = mask_resource_index;
                self.changed();
                let primitive = Self::primitive(PROGPU_NATIVE_PRIMITIVE_RECTANGLE, fill_rect, 0.0, 0.0);
                self.analytic_with_family(primitive, brush_index, fill_rect, 0);
            }
        } else {
            self.changed();
            self.clear(color);
        }
        self.current.transform = saved_transform;
        self.current.clip_rect = saved_clip;
        self.clip_region = saved_region;
        self.current.mask = mask;
        self.analytic = analytic;
        self.changed();
        let result = self.scene().pop_layer();
        self.record(result);
    }

    fn draw_bitmap(&mut self, source: &dyn IBitmapImpl, opacity: f64, source_rect: Rect, dest_rect: Rect) {
        if opacity <= 0.0 || source_rect.width <= 0.0 || source_rect.height <= 0.0 || dest_rect.width <= 0.0 || dest_rect.height <= 0.0 {
            return;
        }
        // Clip-cull against the bitmap's logical dimensions BEFORE calling `self.image(source)` so
        // off-screen / scrolled-out virtualized bitmaps never trigger GPU uploads or atlas churn.
        let pixel_size = source.pixel_size();
        if pixel_size.width <= 0 || pixel_size.height <= 0 {
            return;
        }
        let (source_rect, dest_rect) = {
            let inside = intersect(source_rect, Rect::new(0.0, 0.0, pixel_size.width as f64, pixel_size.height as f64));
            if !has_area(inside) {
                return;
            }
            let (scale_x, scale_y) = (dest_rect.width / source_rect.width, dest_rect.height / source_rect.height);
            let dest = Rect::new(
                dest_rect.x + (inside.x - source_rect.x) * scale_x,
                dest_rect.y + (inside.y - source_rect.y) * scale_y,
                inside.width * scale_x,
                inside.height * scale_y,
            );
            (inside, dest)
        };
        let bounds = transform_bounds(dest_rect, &self.current.transform);
        if self.clipped_out(bounds) {
            return;
        }
        let Some((image, image_effect, direct_geom)) = self.image_with_effect(source) else { return };
        // Re-clamp against the actual GPU image dimensions in case a layer/external frame size
        // differs from `source.pixel_size()`.
        let (source_rect, dest_rect, bounds) = if image.width as i32 == pixel_size.width && image.height as i32 == pixel_size.height {
            (source_rect, dest_rect, bounds)
        } else {
            let inside = intersect(source_rect, Rect::new(0.0, 0.0, image.width as f64, image.height as f64));
            if !has_area(inside) {
                return;
            }
            let (scale_x, scale_y) = (dest_rect.width / source_rect.width, dest_rect.height / source_rect.height);
            let dest = Rect::new(
                dest_rect.x + (inside.x - source_rect.x) * scale_x,
                dest_rect.y + (inside.y - source_rect.y) * scale_y,
                inside.width * scale_x,
                inside.height * scale_y,
            );
            let bounds = transform_bounds(dest, &self.current.transform);
            if self.clipped_out(bounds) {
                return;
            }
            (inside, dest, bounds)
        };
        let (atlas_source, draw_dest, orient_matrix) = if let Some(geom) = direct_geom {
            map_direct_external_rect(geom, source_rect, dest_rect)
        } else {
            (
                Rect::new(
                    source_rect.x + image.atlas_x as f64,
                    source_rect.y + image.atlas_y as f64,
                    source_rect.width,
                    source_rect.height,
                ),
                dest_rect,
                Matrix::IDENTITY,
            )
        };
        let mut flags = 0u32;
        if image.premultiplied {
            flags |= PROGPU_NATIVE_SCENE_IMAGE_SOURCE_PREMULTIPLIED;
        }
        if image.opaque && image_effect.is_none() {
            flags |= PROGPU_NATIVE_SCENE_IMAGE_SOURCE_ALPHA_IGNORE;
        }
        let sampling = match self.render_options.last().map(|options| options.bitmap_interpolation_mode) {
            Some(BitmapInterpolationMode::None) => PROGPU_NATIVE_IMAGE_SAMPLING_NEAREST,
            _ => PROGPU_NATIVE_IMAGE_SAMPLING_LINEAR,
        };
        let clamped_opacity = opacity.min(1.0) as f32;
        let effect_opacity_layer = image_effect.is_some() && clamped_opacity < 1.0;
        let draw = progpu_native_scene_image_draw {
            struct_size: std::mem::size_of::<progpu_native_scene_image_draw>() as u32,
            flags,
            image_width: image.tex_width,
            image_height: image.tex_height,
            row_bytes: image.row_bytes,
            sampling,
            source_rect: image_rect(atlas_source),
            destination_rect: image_rect(draw_dest),
            transform: identity(),
            opacity: if effect_opacity_layer { 1.0 } else { clamped_opacity },
            max_anisotropy: 1,
        };
        let blend = self
            .render_options
            .last()
            .map(|options| options.bitmap_blending_mode)
            .unwrap_or(BitmapBlendingMode::Unspecified);
        let masked_source =
            blend == BitmapBlendingMode::Source && (self.current.mask != NO_INDEX || self.clip_region.is_some());
        let blend_layer = !matches!(blend, BitmapBlendingMode::Unspecified | BitmapBlendingMode::SourceOver);
        let pushed_layer = blend_layer || effect_opacity_layer;
        if masked_source {
            // `PROGPU_NATIVE_BLEND_SRC` on a rectangular layer replaces every pixel in the layer
            // bounds (including transparent pixels outside a vector clip mask). Emulate exact
            // clip-bounded replacement (`dst * (1 - mask) + src * mask`) via `DST_OUT` + `PLUS`.
            self.push_scene_layer(Some(dest_rect), 1.0, PROGPU_NATIVE_BLEND_DST_OUT);
            let white = ImmutableSolidColorBrush::new(ferroui_rendering_contracts::media::Colors::WHITE);
            self.draw_rectangle(Some(&white), None, RoundedRect::from_rect(dest_rect), &BoxShadows::default());
            self.flush_analytic();
            self.pop_scene_layer();
            self.push_scene_layer(
                Some(dest_rect),
                if effect_opacity_layer { f64::from(clamped_opacity) } else { 1.0 },
                PROGPU_NATIVE_BLEND_PLUS,
            );
        } else if pushed_layer {
            self.push_scene_layer(
                Some(dest_rect),
                if effect_opacity_layer { f64::from(clamped_opacity) } else { 1.0 },
                if blend_layer { native_blend(blend) } else { PROGPU_NATIVE_BLEND_SRC_OVER },
            );
        }
        let has_orient = !orient_matrix.is_identity();
        let saved_transform = self.current.transform;
        if has_orient {
            self.current.transform = orient_matrix * saved_transform;
            self.changed();
        }
        let region_clip = if self.clip_region.is_some() {
            match self.region_hits(bounds) {
                RegionHits::Empty => {
                    if has_orient {
                        self.current.transform = saved_transform;
                        self.changed();
                    }
                    if pushed_layer {
                        self.pop_scene_layer();
                    }
                    return;
                }
                RegionHits::Single(r) => Some(r),
                RegionHits::Many(hits) => {
                    self.with_region_slices(hits, |ctx| {
                        if let Some(state) = ctx.state_for_bounds(bounds) {
                            let result = if let Some(effect) = image_effect.as_ref() {
                                ctx.scene().draw_image_with_effect(image.index, &draw, effect, image_rect(bounds), state)
                            } else {
                                ctx.scene().draw_image(image.index, &draw, image_rect(bounds), state)
                            };
                            ctx.record(result);
                        }
                    });
                    if has_orient {
                        self.current.transform = saved_transform;
                        self.changed();
                    }
                    if pushed_layer {
                        self.pop_scene_layer();
                    }
                    return;
                }
            }
        } else {
            None
        };
        if let Some(state) = self.state_for_bounds_with_clip(bounds, region_clip) {
            let result = if let Some(effect) = image_effect.as_ref() {
                self.scene().draw_image_with_effect(image.index, &draw, effect, image_rect(bounds), state)
            } else {
                self.scene().draw_image(image.index, &draw, image_rect(bounds), state)
            };
            self.record(result);
        }
        if has_orient {
            self.current.transform = saved_transform;
            self.changed();
        }
        if pushed_layer {
            self.pop_scene_layer();
        }
    }

    /// The bitmap in a layer masked by the brush, as Skia draws it.
    fn draw_bitmap_with_mask(&mut self, source: &dyn IBitmapImpl, opacity_mask: &dyn IBrush, opacity_mask_rect: Rect, dest_rect: Rect) {
        self.push_opacity_mask(opacity_mask, opacity_mask_rect);
        let size = source.pixel_size();
        self.draw_bitmap(source, 1.0, Rect::new(0.0, 0.0, size.width as f64, size.height as f64), dest_rect);
        self.pop_opacity_mask();
    }

    fn draw_line(&mut self, pen: Option<&dyn IPen>, p1: Point, p2: Point) {
        let Some(pen) = pen.filter(|pen| pen.thickness() > 0.0) else { return };
        let Some(brush) = pen.brush() else { return };
        let line = PathData::line(p1, p2);
        if !self.stroke_path(&line, pen, brush.as_ref()) {
            let outline = line.widen(pen);
            if is_tile_brush(brush.as_ref()) {
                self.fill_with_tile_brush(&outline, brush.as_ref(), line.bounds().inflate(pen.thickness() / 2.0));
            } else {
                self.fill_path(&outline, brush.as_ref());
            }
        }
    }

    fn draw_geometry(&mut self, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>, geometry: &dyn IGeometryImpl) {
        let Some(data) = path_data_of(geometry) else { return };
        let mut brush = brush;
        let mut active_pen = pen.filter(|pen| pen.thickness() > 0.0 && pen.brush().is_some());
        let direct_shape = data.analytic_shape();
        if let Some(shape) = direct_shape {
            let (fill_done, stroke_done) = self.try_draw_analytic_shape(brush, active_pen, shape);
            if fill_done {
                brush = None;
            }
            if stroke_done {
                active_pen = None;
            }
            if brush.is_none() && active_pen.is_none() {
                return;
            }
        } else if brush.is_some() && active_pen.is_none() {
            if let Some((src, xform)) = transformed_source_of(geometry) {
                if let Some(shape) = src.analytic_shape() {
                    let saved = self.current.transform;
                    self.current.transform = xform * saved;
                    self.transform_changed();
                    let (fill_done, _) = self.try_draw_analytic_shape(brush, None, shape);
                    self.current.transform = saved;
                    self.transform_changed();
                    if fill_done {
                        return;
                    }
                }
            }
        }
        if let Some(brush) = brush {
            self.fill_path(&data, brush);
        }
        if let Some(pen) = active_pen {
            if let Some(stroke_brush) = pen.brush() {
                if !self.stroke_path(&data, pen, stroke_brush.as_ref()) {
                    let outline = data.widen(pen);
                    if is_tile_brush(stroke_brush.as_ref()) {
                        self.fill_with_tile_brush(&outline, stroke_brush.as_ref(), data.bounds().inflate(pen.thickness() / 2.0));
                    } else {
                        self.fill_path(&outline, stroke_brush.as_ref());
                    }
                }
            }
        }
    }

    fn draw_rectangle(&mut self, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>, rect: RoundedRect, box_shadows: &BoxShadows) {
        let rect = Self::clamp_rounded_rect(rect);
        if box_shadows.count() != 0 {
            self.box_shadows(brush, &rect, box_shadows);
        }
        let uniform = rect.is_uniform() && rect.radii_top_left.x == rect.radii_top_left.y;
        let local = rect.rect;
        let bounds = transform_bounds(local, &self.current.transform);
        let radius = rect.radii_top_left.x;
        let kind = if radius > 0.0 { PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE } else { PROGPU_NATIVE_PRIMITIVE_RECTANGLE };
        let circular_4 = if uniform {
            false
        } else {
            let half_min = local.width.min(local.height) * 0.5;
            rect.radii_top_left.x == rect.radii_top_left.y
                && rect.radii_top_right.x == rect.radii_top_right.y
                && rect.radii_bottom_right.x == rect.radii_bottom_right.y
                && rect.radii_bottom_left.x == rect.radii_bottom_left.y
                && rect.radii_top_left.x <= half_min + 1e-4
                && rect.radii_top_right.x <= half_min + 1e-4
                && rect.radii_bottom_right.x <= half_min + 1e-4
                && rect.radii_bottom_left.x <= half_min + 1e-4
        };
        if uniform {
            if let Some(brush) = brush {
                if is_tile_brush(brush) {
                    self.fill_with_tile_brush(&Self::rounded_rect_path(&rect), brush, local);
                } else if let Some(index) = self.brush(brush, local) {
                    let rect_family = Self::analytic_family_of(PROGPU_NATIVE_PRIMITIVE_RECTANGLE, brush);
                    if !(radius > 0.0
                        && brush.as_solid_color_brush().is_some()
                        && self.try_fill_large_rounded_rect_strips(&rect, index, rect_family))
                    {
                        let family = Self::analytic_family_of(kind, brush);
                        self.analytic_with_family(Self::primitive(kind, local, radius, 0.0), index, bounds, family);
                    }
                }
            }
        } else if let Some(brush) = brush {
            if circular_4 && brush.as_solid_color_brush().is_some() && !is_tile_brush(brush) {
                let rect_family = Self::analytic_family_of(PROGPU_NATIVE_PRIMITIVE_RECTANGLE, brush);
                if let Some(index) = self.brush(brush, local) {
                    if self.try_fill_large_rounded_rect_strips(&rect, index, rect_family) {
                        // Rendered as integer-aligned opaque body strips + tiny corner quads.
                    } else if self.can_use_fast_rrect4() {
                        self.rrect4_solid(&rect, 0.0, index, bounds);
                    } else if let Some((expanded, radius)) = Self::clipped_uniform_rrect(&rect) {
                        self.push_clip(local);
                        self.analytic_with_family(
                            Self::primitive(PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE, expanded, radius, 0.0),
                            index,
                            bounds,
                            1,
                        );
                        self.pop_clip();
                    } else {
                        self.fill_path(&Self::rounded_rect_path(&rect), brush);
                    }
                }
            } else {
                self.fill_path(&Self::rounded_rect_path(&rect), brush);
            }
        }
        if box_shadows.has_inset_shadows() {
            self.inset_box_shadows(rect, box_shadows);
        }
        if uniform {
            if let Some(pen) = pen.filter(|pen| pen.thickness() > 0.0 && pen.dash_style().is_none()) {
                if let Some(stroke_brush) = pen.brush() {
                    if is_tile_brush(stroke_brush.as_ref()) {
                        let outline = Self::rounded_rect_path(&rect).widen(pen);
                        self.fill_with_tile_brush(&outline, stroke_brush.as_ref(), local.inflate(pen.thickness() / 2.0));
                    } else if let Some(index) = self.brush(stroke_brush.as_ref(), local) {
                        let half = pen.thickness() / 2.0;
                        let outer = transform_bounds(Rect::new(local.x - half, local.y - half, local.width + pen.thickness(), local.height + pen.thickness()), &self.current.transform);
                        let stroke_family = if stroke_brush.as_solid_color_brush().is_some() { 1 } else { 2 };
                        self.analytic_with_family(Self::primitive(kind, local, radius, pen.thickness()), index, outer, stroke_family);
                    }
                }
                return;
            }
        } else if circular_4
            && self.can_use_fast_rrect4()
            && rect.radii_top_left.x > 0.0
            && rect.radii_top_right.x > 0.0
            && rect.radii_bottom_right.x > 0.0
            && rect.radii_bottom_left.x > 0.0
        {
            if let Some(pen) = pen.filter(|pen| pen.thickness() > 0.0 && pen.dash_style().is_none()) {
                if let Some(stroke_brush) = pen.brush() {
                    if stroke_brush.as_solid_color_brush().is_some() && !is_tile_brush(stroke_brush.as_ref()) {
                        if let Some(index) = self.brush(stroke_brush.as_ref(), local) {
                            let half = pen.thickness() / 2.0;
                            let outer = transform_bounds(
                                Rect::new(local.x - half, local.y - half, local.width + pen.thickness(), local.height + pen.thickness()),
                                &self.current.transform,
                            );
                            self.rrect4_solid(&rect, pen.thickness(), index, outer);
                        }
                        return;
                    }
                }
            }
        }
        // Dashed strokes and the strokes of rectangles with different radii: route to GPU strokes first.
        if let Some(pen) = pen.filter(|pen| pen.thickness() > 0.0) {
            if let Some(stroke_brush) = pen.brush() {
                let path = Self::rounded_rect_path(&rect);
                if !self.stroke_path(&path, pen, stroke_brush.as_ref()) {
                    let outline = path.widen(pen);
                    if is_tile_brush(stroke_brush.as_ref()) {
                        self.fill_with_tile_brush(&outline, stroke_brush.as_ref(), local.inflate(pen.thickness() / 2.0));
                    } else {
                        self.fill_path(&outline, stroke_brush.as_ref());
                    }
                }
            }
        }
    }

    fn draw_region(&mut self, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>, region: &dyn IPlatformRenderInterfaceRegion) {
        for rect in region.rects() {
            let rect = Rect::new(rect.left as f64, rect.top as f64, (rect.right - rect.left) as f64, (rect.bottom - rect.top) as f64);
            self.draw_rectangle(brush, pen, RoundedRect::from_rect(rect), &BoxShadows::default());
        }
    }

    fn draw_ellipse(&mut self, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>, rect: Rect) {
        let bounds = transform_bounds(rect, &self.current.transform);
        if let Some(brush) = brush {
            if is_tile_brush(brush) {
                self.fill_with_tile_brush(&PathData::ellipse(rect), brush, rect);
            } else if let Some(index) = self.brush(brush, rect) {
                let family = Self::analytic_family_of(PROGPU_NATIVE_PRIMITIVE_ELLIPSE, brush);
                self.analytic_with_family(Self::primitive(PROGPU_NATIVE_PRIMITIVE_ELLIPSE, rect, 0.0, 0.0), index, bounds, family);
            }
        }
        if let Some(pen) = pen.filter(|pen| pen.thickness() > 0.0) {
            let Some(stroke_brush) = pen.brush() else { return };
            if pen.dash_style().is_none() && !is_tile_brush(stroke_brush.as_ref()) {
                if let Some(index) = self.brush(stroke_brush.as_ref(), rect) {
                    let half = pen.thickness() / 2.0;
                    let outer = transform_bounds(Rect::new(rect.x - half, rect.y - half, rect.width + pen.thickness(), rect.height + pen.thickness()), &self.current.transform);
                    let stroke_family = if stroke_brush.as_solid_color_brush().is_some() { 1 } else { 2 };
                    self.analytic_with_family(Self::primitive(PROGPU_NATIVE_PRIMITIVE_ELLIPSE, rect, 0.0, pen.thickness()), index, outer, stroke_family);
                }
            } else {
                let outline = PathData::ellipse(rect).widen(pen);
                self.fill_path(&outline, stroke_brush.as_ref());
            }
        }
    }

    fn draw_glyph_run(&mut self, foreground: Option<&dyn IBrush>, glyph_run: &dyn IGlyphRunImpl) {
        let Some(foreground) = foreground else { return };
        let Some(run) = glyph_run.as_any().downcast_ref::<ProGpuGlyphRun>() else {
            notes::note_once("text-run", "a glyph run of another backend is not drawn by the ProGPU backend");
            return;
        };
        if run.font().is_none() {
            notes::note_once("text-typeface", "text of a typeface of another font manager is not drawn by the ProGPU backend");
            return;
        }
        match foreground.as_solid_color_brush() {
            Some(solid) => {
                let color = native_color(solid.color(), foreground.opacity());
                if color.a > 0.0 {
                    self.draw_run(run, color);
                }
            }
            // A gradient fills the outlines of the run as a path: its coordinates are those of
            // the run. Color/bitmap glyphs render with their intrinsic colors at the brush opacity.
            None => {
                if run.font().is_some_and(|f| f.face.has_color_tables()) {
                    let opacity = foreground.opacity().clamp(0.0, 1.0) as f32;
                    if opacity > 0.0 && self.draw_color_run(run, progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: opacity }) {
                        return;
                    }
                }
                if let Some(path) = run.outline_path() {
                    self.fill_path(&path, foreground);
                }
            }
        }
    }

    fn create_layer(&mut self, size: PixelSize) -> Rc<dyn IDrawingContextLayerImpl> {
        let scaling = self
            .frame_target_scaling
            .clone()
            .or_else(|| self.target_scaling.map(|s| Rc::new(Cell::new(s))));
        #[cfg(not(target_os = "emscripten"))]
        if let Some(format) = self.pipelined_target {
            return Rc::new(crate::pipelined_layer::ProGpuPipelinedLayer::new_with_format(
                self.gpu.clone(),
                size,
                Vector::new(96.0, 96.0),
                format,
                scaling,
            ));
        }
        #[cfg(target_os = "emscripten")]
        if let Some(format) = self.browser_target {
            return Rc::new(ProGpuLayer::new_with_format(
                self.gpu.clone(),
                size,
                Vector::new(96.0, 96.0),
                format,
                scaling,
            ));
        }
        Rc::new(ProGpuLayer::new_with_scaling(self.gpu.clone(), size, Vector::new(96.0, 96.0), scaling))
    }

    fn push_clip(&mut self, clip: Rect) {
        if axis_aligned(&self.current.transform) {
            let target = transform_bounds(clip, &self.current.transform);
            self.clips.push(self.state_entry());
            self.current.clip_rect = Some(match self.current.clip_rect {
                Some(current) => intersect(current, target),
                None => target,
            });
            self.changed();
        } else {
            self.push_analytic_clip(clip, [0.0; 4], [0.0; 4]);
        }
    }

    fn push_clip_rounded(&mut self, clip: RoundedRect) {
        let clip = Self::clamp_rounded_rect(clip);
        if !clip.is_rounded() {
            self.push_clip(clip.rect);
            return;
        }
        self.push_analytic_clip(
            clip.rect,
            [
                clip.radii_top_left.x as f32,
                clip.radii_top_right.x as f32,
                clip.radii_bottom_right.x as f32,
                clip.radii_bottom_left.x as f32,
            ],
            [
                clip.radii_top_left.y as f32,
                clip.radii_top_right.y as f32,
                clip.radii_bottom_right.y as f32,
                clip.radii_bottom_left.y as f32,
            ],
        );
    }

    fn push_clip_region(&mut self, region: &dyn IPlatformRenderInterfaceRegion) {
        let rects = region.rects();
        match rects.as_slice() {
            [] => self.push_empty_clip(),
            [single] => self.push_clip(Rect::new(
                single.left as f64,
                single.top as f64,
                (single.right - single.left) as f64,
                (single.bottom - single.top) as f64,
            )),
            many => {
                // Canonical Y-X banded `PixelRegion`s from `MultiDirtyRectTracker` (up to 24
                // staggered dirty rects) commonly split into 33–100+ disjoint spans. Keep
                // axis-aligned regions up to 512 rects on the fast `clip_region` path instead of
                // falling back to a full-viewport vector clip mask, and skip redundant
                // `disjoint_rects` work when `ProGpuRegion` is already canonically disjoint
                // under a positive scale+translate transform.
                if axis_aligned(&self.current.transform) && many.len() <= 512 {
                    let mut device_rects: Vec<Rect> = Vec::with_capacity(many.len());
                    for r in many {
                        let local = Rect::new(
                            r.left as f64,
                            r.top as f64,
                            (r.right - r.left) as f64,
                            (r.bottom - r.top) as f64,
                        );
                        let dev = transform_bounds(local, &self.current.transform);
                        if has_area(dev) {
                            device_rects.push(dev);
                        }
                    }
                    let t = &self.current.transform;
                    let canonical_disjoint = region.as_any().is::<crate::region::ProGpuRegion>()
                        && t.m12 == 0.0
                        && t.m21 == 0.0
                        && t.m11 > 0.0
                        && t.m22 > 0.0;
                    let combined = if let Some(existing) = self.clip_region.as_deref() {
                        let mut inter = Vec::new();
                        for &a in existing {
                            for &b in &device_rects {
                                let c = intersect(a, b);
                                if has_area(c) {
                                    inter.push(c);
                                }
                            }
                        }
                        disjoint_rects(&inter)
                    } else if canonical_disjoint {
                        device_rects
                    } else {
                        disjoint_rects(&device_rects)
                    };
                    if combined.is_empty() {
                        self.push_empty_clip();
                        return;
                    }
                    if combined.len() == 1 && self.clip_region.is_none() {
                        let r = combined[0];
                        self.clips.push(self.state_entry());
                        self.current.clip_rect = Some(match self.current.clip_rect {
                            Some(current) => intersect(current, r),
                            None => r,
                        });
                        self.changed();
                        return;
                    }
                    let prev = self.clip_region.replace(combined);
                    self.clips.push(ClipEntry::Region(prev));
                    self.changed();
                    return;
                }
                let mut builder = crate::geometry::PathBuilder::default();
                use ferroui_rendering_contracts::platform::IGeometryContext;
                for r in many {
                    let (l, t, ri, b) = (r.left as f64, r.top as f64, r.right as f64, r.bottom as f64);
                    builder.begin_figure(Point::new(l, t), true);
                    builder.line_to(Point::new(ri, t), true);
                    builder.line_to(Point::new(ri, b), true);
                    builder.line_to(Point::new(l, b), true);
                    builder.end_figure(true);
                }
                let data = builder.finish();
                let mask = self.vector_mask(&data, PROGPU_NATIVE_CLIP_INTERSECT);
                self.push_mask_clip(mask);
            }
        }
    }

    fn pop_clip(&mut self) {
        if self.clips.is_empty() && !self.perspectives.is_empty() {
            let saved_logical = self.perspectives.last().map(|p| p.requested_logical);
            self.leave_perspective();
            self.pop_clip();
            if let Some(logical) = saved_logical {
                self.set_transform_with_perspective(logical);
            }
            return;
        }
        match self.clips.pop() {
            Some(ClipEntry::State { clip_rect, mask, analytic }) => {
                self.current.clip_rect = clip_rect;
                self.current.mask = mask;
                self.analytic.truncate(analytic);
                self.changed();
            }
            Some(ClipEntry::Region(prev)) => {
                self.clip_region = prev;
                self.changed();
            }
            Some(ClipEntry::Layer) => {
                let result = self.scene().pop_layer();
                self.record(result);
            }
            None => {}
        }
    }

    fn push_layer(&mut self, bounds: Rect) {
        // Keep the isolated layer's allocation extent unbounded so nested Hard-border blur effects
        // (e.g. `AcrylicBrush`) can allocate their inflated halo (`wide = rect.inflate(reach)`),
        // while clipping the layer's composite output to `bounds` (and any active clip region)
        // via `COMPOSITE_STATE` / `mask_resource_index`.
        self.mark_compositing_layers_isolated();
        self.mark_has_effects();
        let target = transform_bounds(bounds, &self.current.transform);
        let mut clip = match self.current.clip_rect {
            Some(current) => intersect(current, target),
            None => target,
        };
        let mut mask_resource_index = NO_INDEX;
        if let Some(rects) = self.clip_region.clone() {
            match self.region_hits(clip) {
                RegionHits::Empty => {
                    clip = Rect::new(0.0, 0.0, 0.0, 0.0);
                }
                RegionHits::Single(r) => {
                    clip = intersect(clip, r);
                }
                RegionHits::Many(hits) => {
                    if let Some(mask) = self.region_vector_mask(&hits) {
                        mask_resource_index = mask;
                    } else if let Some(mask) = self.region_vector_mask(&rects) {
                        mask_resource_index = mask;
                    }
                }
            }
        }
        let mut flags = PROGPU_NATIVE_SCENE_LAYER_FORCE_ISOLATION;
        let mut reserved0 = 0u32;
        let clip = Rect::new(clip.x, clip.y, clip.width.max(0.0), clip.height.max(0.0));
        if clip.x.is_finite() && clip.y.is_finite() && clip.width.is_finite() && clip.height.is_finite() {
            let mut state = SceneBuilder::identity_state();
            state.flags = PROGPU_NATIVE_SCENE_STATE_CLIP_RECT;
            state.clip_rect = image_rect(clip);
            state.opacity = 1.0;
            let added = self.scene_raw().add_state(&state);
            if let Some(state_index) = self.record(added) {
                flags |= PROGPU_NATIVE_SCENE_LAYER_COMPOSITE_STATE;
                reserved0 = state_index;
            }
        }
        let layer = progpu_native_scene_layer {
            struct_size: std::mem::size_of::<progpu_native_scene_layer>() as u32,
            flags,
            bounds: progpu_native_image_rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
            opacity: 1.0,
            blend_mode: PROGPU_NATIVE_BLEND_SRC_OVER,
            mask_resource_index,
            effect_resource_index: NO_INDEX,
            content_revision: 0,
            composite_revision: 0,
            reserved0,
            reserved1: 0,
        };
        let result = self.scene().push_layer(&layer);
        self.record(result);
        self.layers.push(LayerEntry::Layer);
    }

    fn pop_layer(&mut self) {
        self.pop_scene_layer();
    }

    fn push_opacity(&mut self, opacity: f64, bounds: Option<Rect>) {
        self.push_scene_layer(bounds, opacity, PROGPU_NATIVE_BLEND_SRC_OVER);
    }

    fn pop_opacity(&mut self) {
        self.pop_scene_layer();
    }

    /// A layer masked by the engine's brush mask of `mask` over `bounds` (#442): the alpha of the
    /// brush, rasterized on the GPU, as Skia composes the layer with the brush (`DstIn`). Nothing
    /// outside the bounds is kept.
    fn push_opacity_mask(&mut self, mask: &dyn IBrush, bounds: Rect) {
        if !has_area(bounds) || !invertible(&self.current.transform) {
            // Nothing of the content shows.
            self.push_scene_layer(None, 0.0, PROGPU_NATIVE_BLEND_SRC_OVER);
            return;
        }
        if is_tile_brush(mask) {
            self.push_tile_mask(mask, bounds);
            return;
        }
        // ProGPU's brush-mask pass evaluates the brush in target coordinates (`fs_mask_target_space`),
        // so the brush coordinate transform must also invert `self.current.transform`.
        let mask_index = match Self::brush_record_in(mask, bounds, self.current.transform) {
            Some((brush, stops)) => {
                let record = progpu_native_scene_layer_brush_mask {
                    struct_size: std::mem::size_of::<progpu_native_scene_layer_brush_mask>() as u32,
                    kind: PROGPU_NATIVE_SCENE_LAYER_MASK_BRUSH,
                    flags: 0,
                    gradient_stop_count: stops.len() as u32,
                    bounds: image_rect(bounds),
                    transform: affine(&self.current.transform),
                    opacity: 1.0,
                    reserved0: 0,
                    brush,
                };
                let result = self.scene_raw().add_brush_mask(&record, &stops);
                self.record(result)
            }
            None if mask.as_gradient_brush().is_some() => {
                // A gradient without stops paints nothing: nothing under it shows.
                self.push_scene_layer(None, 0.0, PROGPU_NATIVE_BLEND_SRC_OVER);
                return;
            }
            None => {
                notes::note_once("opacity-mask-tile", "opacity masks of image and visual brushes are not applied by the ProGPU backend yet");
                None
            }
        };
        let target = transform_bounds(bounds, &self.current.transform);
        let layer = progpu_native_scene_layer {
            struct_size: std::mem::size_of::<progpu_native_scene_layer>() as u32,
            flags: PROGPU_NATIVE_SCENE_LAYER_BOUNDS,
            bounds: image_rect(target),
            opacity: 1.0,
            blend_mode: PROGPU_NATIVE_BLEND_SRC_OVER,
            mask_resource_index: mask_index.unwrap_or(NO_INDEX),
            effect_resource_index: NO_INDEX,
            content_revision: 0,
            composite_revision: 0,
            reserved0: 0,
            reserved1: 0,
        };
        let result = self.scene().push_layer(&layer);
        self.record(result);
        self.layers.push(LayerEntry::Layer);
    }

    fn pop_opacity_mask(&mut self) {
        self.pop_scene_layer();
    }

    fn push_geometry_clip(&mut self, clip: &dyn IGeometryImpl) {
        let Some(data) = path_data_of(clip) else {
            self.clips.push(self.state_entry());
            return;
        };
        if !has_area(data.bounds()) || !invertible(&self.current.transform) {
            self.push_empty_clip();
            return;
        }
        if let Some(shape) = data.analytic_shape() {
            match shape {
                AnalyticShape::RoundedRect(rrect) => {
                    self.push_clip_rounded(rrect);
                    return;
                }
                AnalyticShape::Ellipse(rect) => {
                    let r = Vector::new(rect.width * 0.5, rect.height * 0.5);
                    self.push_clip_rounded(RoundedRect {
                        rect,
                        radii_top_left: r,
                        radii_top_right: r,
                        radii_bottom_right: r,
                        radii_bottom_left: r,
                    });
                    return;
                }
                AnalyticShape::RoundedBorder(_) => {}
            }
        }
        if let Some((src, xform)) = transformed_source_of(clip) {
            if let Some(shape) = src.analytic_shape() {
                if !matches!(shape, AnalyticShape::RoundedBorder(_)) {
                    let saved = self.current.transform;
                    self.current.transform = xform * saved;
                    self.transform_changed();
                    match shape {
                        AnalyticShape::RoundedRect(rrect) => self.push_clip_rounded(rrect),
                        AnalyticShape::Ellipse(rect) => {
                            let r = Vector::new(rect.width * 0.5, rect.height * 0.5);
                            self.push_clip_rounded(RoundedRect {
                                rect,
                                radii_top_left: r,
                                radii_top_right: r,
                                radii_bottom_right: r,
                                radii_bottom_left: r,
                            });
                        }
                        AnalyticShape::RoundedBorder(_) => {}
                    }
                    self.current.transform = saved;
                    self.transform_changed();
                    return;
                }
            }
        }
        let mask = self.vector_mask(&data, PROGPU_NATIVE_CLIP_INTERSECT);
        self.push_mask_clip(mask);
    }

    fn pop_geometry_clip(&mut self) {
        self.pop_clip();
    }

    fn push_render_options(&mut self, render_options: RenderOptions) {
        self.render_options.push(render_options);
    }

    fn pop_render_options(&mut self) {
        self.render_options.pop();
    }

    fn push_text_options(&mut self, text_options: TextOptions) {
        let resolved = self.text_options.last().map_or(text_options, |parent| text_options.merge_with(*parent));
        self.text_options.push(resolved);
    }

    fn pop_text_options(&mut self) {
        self.text_options.pop();
    }

    fn try_push_compositing_layer(&mut self, blend: BitmapBlendingMode, opacity: f64, _bounds: Rect) -> bool {
        let blend_mode = native_blend(blend);
        if blend_mode == PROGPU_NATIVE_BLEND_SRC_OVER && opacity >= 1.0 && self.clip_region.is_none() {
            // Defer `FORCE_ISOLATION` until a child operation inside this group actually requires
            // an isolated offscreen buffer (e.g. non-SourceOver blend, clear, effect). For pure
            // SourceOver subtrees (like Figma/FerroDesign `Normal` frames), associativity makes
            // direct drawing exact with zero offscreen texture or render pass overhead.
            let target = self.current.clip_rect;
            let layer = progpu_native_scene_layer {
                struct_size: std::mem::size_of::<progpu_native_scene_layer>() as u32,
                flags: if target.is_some() { PROGPU_NATIVE_SCENE_LAYER_BOUNDS } else { 0 },
                bounds: target.map(image_rect).unwrap_or(progpu_native_image_rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 }),
                opacity: 1.0,
                blend_mode,
                mask_resource_index: NO_INDEX,
                effect_resource_index: NO_INDEX,
                content_revision: 0,
                composite_revision: 0,
                reserved0: 0,
                reserved1: 0,
            };
            let result = self.scene().push_layer_with_offset(&layer);
            if let Some(arena_offset) = self.record(result) {
                self.layers.push(LayerEntry::Compositing { arena_offset, isolated: false });
            } else {
                self.layers.push(LayerEntry::Layer);
            }
            return true;
        }
        // A non-SourceOver or translucent compositing layer must always materialize an isolated
        // offscreen buffer.
        self.push_scene_layer_with_flags(None, opacity, blend_mode, PROGPU_NATIVE_SCENE_LAYER_FORCE_ISOLATION);
        true
    }

    fn pop_compositing_layer(&mut self) {
        self.pop_scene_layer();
    }

    fn get_feature(&mut self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
        None
    }

    #[cfg(any(not(target_os = "emscripten"), test))]
    fn as_drawing_context_impl_with_fragments(&mut self) -> Option<&mut dyn IDrawingContextImplWithFragments> {
        if self.groups.is_some() {
            Some(self)
        } else {
            None
        }
    }

    fn as_drawing_context_impl_with_effects(&mut self) -> Option<&mut dyn IDrawingContextImplWithEffects> {
        Some(self)
    }

    fn as_drawing_context_impl_with_layer_effects(&mut self) -> Option<&mut dyn IDrawingContextImplWithLayerEffects> {
        Some(self)
    }

    fn as_drawing_context_impl_with_scene_3d(&mut self) -> Option<&mut dyn IDrawingContextImplWithScene3D> {
        Some(self)
    }

    fn as_drawing_context_with_acrylic_like_support(&mut self) -> Option<&mut dyn IDrawingContextWithAcrylicLikeSupport> {
        Some(self)
    }

    fn as_drawing_context_impl_with_effect_graph(&mut self) -> Option<&mut dyn IDrawingContextImplWithEffectGraph> {
        Some(self)
    }

    fn prefers_primitive_batches(&self) -> bool {
        // ProGPU performs its own scene-wide analytic, glyph, and retained-group coalescing
        // (`pending_bg`, `deferred_fg_analytic`, `pending_glyphs`, `pending_rrect4`). Going through
        // `BoundsOrderIndex` per-primitive `push_clip`/`pop_clip` invalidates ProGPU's shared state
        // cache and multiplies analytic clips under rotated transforms (e.g. Browser WebGPU gauntlet).
        false
    }

    fn draw_primitive_batches(&mut self, batches: &[ferroui_rendering_contracts::rendering::UiPrimitiveBatch<'_>]) {
        use ferroui_rendering_contracts::rendering::{
            rgba_f32_to_color, UiPrimitiveBatch, UI_QUAD_HAS_BORDER, UI_QUAD_HAS_FILL, UI_QUAD_IS_ROUNDED,
        };

        if batches.is_empty() {
            return;
        }
        let saved_transform = self.transform();
        let mut current_transform = saved_transform;

        for batch in batches {
            match batch {
                UiPrimitiveBatch::Quads(quads) => {
                    for quad in *quads {
                        let w = quad.bounds[2] as f64;
                        let h = quad.bounds[3] as f64;
                        if w <= 0.0 || h <= 0.0 {
                            continue;
                        }
                        let m = quad.matrix();
                        if m != current_transform {
                            self.set_transform(m);
                            current_transform = m;
                        }
                        let clip = quad.local_clip();
                        if let Some(clip_rect) = clip {
                            self.push_clip(clip_rect);
                        }
                        let local = Rect::new(quad.bounds[0] as f64, quad.bounds[1] as f64, w, h);
                        let is_rounded = (quad.flags & UI_QUAD_IS_ROUNDED) != 0;
                        let c = quad.corner_radii;
                        let uniform = !is_rounded || (c[0] == c[1] && c[1] == c[2] && c[2] == c[3]);
                        let radius = if is_rounded { (c[0] as f64).min(w * 0.5).min(h * 0.5) } else { 0.0 };
                        let kind = if radius > 0.0 {
                            PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE
                        } else {
                            PROGPU_NATIVE_PRIMITIVE_RECTANGLE
                        };
                        let bounds = transform_bounds(local, &self.current.transform);
                        let rrect = if !uniform { Some(Self::clamp_rounded_rect(quad.rounded_rect())) } else { None };

                        if (quad.flags & UI_QUAD_HAS_FILL) != 0 {
                            let color = native_color(rgba_f32_to_color(quad.fill_rgba), 1.0);
                            let opacity = quad.opacity;
                            let key = (
                                [color.r.to_bits(), color.g.to_bits(), color.b.to_bits(), color.a.to_bits()],
                                opacity.to_bits(),
                            );
                            let index = match self.solid_brushes.get(&key) {
                                Some(index) => Some(index),
                                None => {
                                    let res = self.scene_raw().add_solid_brush(color, opacity);
                                    self.record(res).inspect(|&index| {
                                        self.solid_brushes.insert(key, index);
                                    })
                                }
                            };
                            if let Some(index) = index {
                                if let Some(ref rr) = rrect {
                                    if self.can_use_fast_rrect4() {
                                        self.rrect4_solid(rr, 0.0, index, bounds);
                                    } else if let Some((expanded, radius)) = Self::clipped_uniform_rrect(rr) {
                                        self.push_clip(local);
                                        self.analytic_with_family(
                                            Self::primitive(PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE, expanded, radius, 0.0),
                                            index,
                                            bounds,
                                            1,
                                        );
                                        self.pop_clip();
                                    } else {
                                        let fallback = ImmutableSolidColorBrush::with_opacity(
                                            rgba_f32_to_color(quad.fill_rgba),
                                            f64::from(opacity),
                                        );
                                        self.fill_path(&Self::rounded_rect_path(rr), &fallback);
                                    }
                                } else {
                                    let family = if kind == PROGPU_NATIVE_PRIMITIVE_RECTANGLE
                                        && quad.fill_rgba[3] >= 1.0
                                        && opacity >= 1.0
                                    {
                                        0
                                    } else {
                                        1
                                    };
                                    self.analytic_with_family(Self::primitive(kind, local, radius, 0.0), index, bounds, family);
                                }
                            }
                        }

                        if (quad.flags & UI_QUAD_HAS_BORDER) != 0 && quad.border_width > 0.0 {
                            let color = native_color(rgba_f32_to_color(quad.border_rgba), 1.0);
                            let opacity = quad.opacity;
                            let key = (
                                [color.r.to_bits(), color.g.to_bits(), color.b.to_bits(), color.a.to_bits()],
                                opacity.to_bits(),
                            );
                            let index = match self.solid_brushes.get(&key) {
                                Some(index) => Some(index),
                                None => {
                                    let res = self.scene_raw().add_solid_brush(color, opacity);
                                    self.record(res).inspect(|&index| {
                                        self.solid_brushes.insert(key, index);
                                    })
                                }
                            };
                            if let Some(index) = index {
                                let bw = quad.border_width as f64;
                                let half = bw * 0.5;
                                let outer = transform_bounds(
                                    Rect::new(local.x - half, local.y - half, local.width + bw, local.height + bw),
                                    &self.current.transform,
                                );
                                if let Some(ref rr) = rrect {
                                    let all_rounded = rr.radii_top_left.x > 0.0
                                        && rr.radii_top_right.x > 0.0
                                        && rr.radii_bottom_right.x > 0.0
                                        && rr.radii_bottom_left.x > 0.0;
                                    if self.can_use_fast_rrect4() && all_rounded {
                                        self.rrect4_solid(rr, bw, index, outer);
                                    } else {
                                        let fallback_brush = std::rc::Rc::new(ImmutableSolidColorBrush::with_opacity(
                                            rgba_f32_to_color(quad.border_rgba),
                                            f64::from(opacity),
                                        ));
                                        let fallback_pen = ferroui_rendering_contracts::media::immutable::ImmutablePen::new(
                                            Some(fallback_brush.clone()),
                                            bw,
                                            None,
                                            ferroui_rendering_contracts::media::PenLineCap::Flat,
                                            PenLineJoin::Miter,
                                            10.0,
                                        );
                                        let path = Self::rounded_rect_path(rr);
                                        if !self.stroke_path(&path, &fallback_pen, fallback_brush.as_ref()) {
                                            let outline = path.widen(&fallback_pen);
                                            self.fill_path(&outline, fallback_brush.as_ref());
                                        }
                                    }
                                } else {
                                    self.analytic_with_family(Self::primitive(kind, local, radius, bw), index, outer, 1);
                                }
                            }
                        }

                        if clip.is_some() {
                            self.pop_clip();
                        }
                    }
                }
                UiPrimitiveBatch::Shadows(shadows) => {
                    for shadow in *shadows {
                        let m = shadow.matrix();
                        if m != current_transform {
                            self.set_transform(m);
                            current_transform = m;
                        }
                        let clip = shadow.local_clip();
                        if let Some(clip_rect) = clip {
                            self.push_clip(clip_rect);
                        }
                        let rect = Rect::new(
                            shadow.bounds[0] as f64,
                            shadow.bounds[1] as f64,
                            shadow.bounds[2] as f64,
                            shadow.bounds[3] as f64,
                        );
                        let rrect = if shadow.corner_radii.iter().any(|&r| r > 0.0) {
                            RoundedRect::new(
                                rect,
                                Vector::new(shadow.corner_radii[0] as f64, shadow.corner_radii[0] as f64),
                                Vector::new(shadow.corner_radii[1] as f64, shadow.corner_radii[1] as f64),
                                Vector::new(shadow.corner_radii[2] as f64, shadow.corner_radii[2] as f64),
                                Vector::new(shadow.corner_radii[3] as f64, shadow.corner_radii[3] as f64),
                            )
                        } else {
                            RoundedRect::from_rect(rect)
                        };
                        let box_shadow = ferroui_rendering_contracts::media::BoxShadow {
                            offset_x: shadow.offset[0] as f64,
                            offset_y: shadow.offset[1] as f64,
                            blur: shadow.blur_radius as f64,
                            spread: shadow.spread as f64,
                            color: rgba_f32_to_color(shadow.color_rgba),
                            is_inset: shadow.is_inset.as_bool(),
                        };
                        let box_shadows = BoxShadows::new(box_shadow);
                        self.draw_rectangle(None, None, rrect, &box_shadows);
                        if clip.is_some() {
                            self.pop_clip();
                        }
                    }
                }
                UiPrimitiveBatch::GlyphRuns { items, .. } => {
                    for item in *items {
                        if item.transform != current_transform {
                            self.set_transform(item.transform);
                            current_transform = item.transform;
                        }
                        if let Some(clip_rect) = item.local_clip {
                            self.push_clip(clip_rect);
                        }
                        self.draw_glyph_run(item.foreground, item.glyph_run);
                        if item.local_clip.is_some() {
                            self.pop_clip();
                        }
                    }
                }
                UiPrimitiveBatch::Sprites { items, .. } => {
                    for item in *items {
                        if item.transform != current_transform {
                            self.set_transform(item.transform);
                            current_transform = item.transform;
                        }
                        if let Some(clip_rect) = item.local_clip {
                            self.push_clip(clip_rect);
                        }
                        self.draw_bitmap(item.bitmap, item.opacity, item.source_rect, item.dest_rect);
                        if item.local_clip.is_some() {
                            self.pop_clip();
                        }
                    }
                }
            }
        }

        if current_transform != saved_transform {
            self.set_transform(saved_transform);
        }
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn dispose(&mut self) {
        while !self.perspectives.is_empty() {
            self.leave_perspective();
        }
        self.flush_analytic();
        // Effects left open are popped: their content is drawn into the recording of the target.
        while !self.effects.is_empty() {
            self.pop_effect_entry();
        }
        while !self.layers.is_empty() {
            self.pop_scene_layer();
        }
        while !self.clips.is_empty() {
            self.pop_clip();
        }
        // A fragment left open is drawn as a segment.
        #[cfg(any(not(target_os = "emscripten"), test))]
        {
            if self.groups.as_ref().is_some_and(|groups| groups.fragment.is_some()) {
                self.end_fragment();
            }
            self.close_segment();
        }
        #[cfg(any(not(target_os = "emscripten"), test))]
        let groups = self.groups.take().map(|groups| groups.frame);
        if let (Some(scene), Some(complete)) = (self.scene.take(), self.complete.take()) {
            let images = self.textures.drain(..).map(|(texture, _)| texture).collect();
            complete(Recording {
                scene,
                error: self.error.take(),
                images,
                #[cfg(any(not(target_os = "emscripten"), test))]
                groups,
                frame_clear: self.frame_clear.take(),
                preserve_target: self.preserve_target,
                #[cfg(not(target_os = "emscripten"))]
                has_effects: self.has_effects,
                #[cfg(not(target_os = "emscripten"))]
                present_blit: self.present_blit.take(),
                #[cfg(target_os = "emscripten")]
                browser_present_copy: self.browser_present_copy.take(),
            });
        }
        if !self.frame_ended {
            self.frame_ended = true;
            if let Some(gpu) = &self.gpu {
                gpu.end_frame();
            }
        }
    }
}

impl Drop for ProGpuDrawingContext {
    fn drop(&mut self) {
        if !self.frame_ended {
            self.frame_ended = true;
            self.textures.clear();
            if let Some(gpu) = &self.gpu {
                gpu.end_frame();
            }
        }
    }
}

// --- fragments as groups (#1543) --------------------------------------------------------------

#[cfg(any(not(target_os = "emscripten"), test))]
impl IDrawingContextImplWithFragments for ProGpuDrawingContext {
    fn begin_fragment(&mut self) {
        if !self.fragments_here() {
            crate::perf::fragment(3);
            return;
        }
        crate::perf::fragment(4);
        let Some(gpu) = self.gpu.clone() else { return };
        self.close_segment();
        let mut scene = gpu.take_scene();
        if let Err(error) = scene.begin_generation() {
            self.error.get_or_insert(error);
        }
        let Some(frame_scene) = self.scene.replace(scene) else { return };
        let open = OpenFragment {
            key: self.fragment_key(),
            depth: self.clips.len(),
            scene: frame_scene,
            textures: std::mem::take(&mut self.textures),
            bitmaps: std::mem::take(&mut self.bitmaps),
            state: self.state.take(),
            glyph_state: self.glyph_state.take(),
            state_unmasked: self.state_unmasked.take(),
            glyph_state_unmasked: self.glyph_state_unmasked.take(),
            state_masked_unclipped: self.state_masked_unclipped.take(),
            glyph_state_masked_unclipped: self.glyph_state_masked_unclipped.take(),
            unclipped_identity_state: self.unclipped_identity_state.take(),
            text_styles: std::mem::take(&mut self.text_styles),
            solid_brushes: std::mem::take(&mut self.solid_brushes),
            mask: self.current.mask,
        };
        if let Some(groups) = self.groups.as_mut() {
            groups.fragment = Some(open);
        }
        self.override_clip_cache = None;
        self.add_analytic_masks();
    }

    fn end_fragment(&mut self) -> Option<Rc<dyn IDrawingFragment>> {
        self.flush_analytic();
        let open = self.groups.as_mut()?.fragment.take()?;
        let balanced = self.clips.len() == open.depth && self.layers.is_empty() && self.effects.is_empty();
        let key = self.fragment_key();
        // The frame's recording again.
        let mut scene = self.scene.replace(open.scene)?;
        let images: Vec<SampledTexture> =
            std::mem::replace(&mut self.textures, open.textures).into_iter().map(|(texture, _)| texture).collect();
        self.bitmaps = open.bitmaps;
        self.state = open.state;
        self.glyph_state = open.glyph_state;
        self.state_unmasked = open.state_unmasked;
        self.glyph_state_unmasked = open.glyph_state_unmasked;
        self.state_masked_unclipped = open.state_masked_unclipped;
        self.glyph_state_masked_unclipped = open.glyph_state_masked_unclipped;
        self.unclipped_identity_state = open.unclipped_identity_state;
        self.text_styles = open.text_styles;
        self.solid_brushes = open.solid_brushes;
        self.current.mask = open.mask;
        self.changed();

        let outside = scene.outside_groups();
        let kept = balanced && !outside && self.error.is_none() && key == open.key;
        let content = if scene.command_count() == 0 {
            None
        } else {
            match scene.build() {
                Ok(stream) => {
                    let stream = stream.to_vec();
                    Some(GroupContent::new(stream, scene.take_faces(), images))
                }
                Err(error) => {
                    self.error.get_or_insert(error);
                    None
                }
            }
        };
        if let Some(gpu) = &self.gpu {
            gpu.return_scene(scene);
        }
        let groups = self.groups.as_mut()?;
        if !kept {
            // Drawn in this frame, not kept.
            groups.frame.unsupported |= outside;
            if let Some(content) = content {
                groups.frame.pieces.push(Piece::Segment(content));
            }
            return None;
        }
        crate::perf::fragment(5);
        let content = content.map(Rc::new);
        if let Some(content) = &content {
            groups.frame.pieces.push(Piece::Fragment(content.clone()));
        }
        Some(Rc::new(ProGpuFragment { content, key: open.key }))
    }

    fn draw_fragment(&mut self, fragment: &Rc<dyn IDrawingFragment>) -> bool {
        if !self.fragments_here() {
            crate::perf::fragment(1);
            return false;
        }
        let Some(fragment) = fragment.as_any().downcast_ref::<ProGpuFragment>() else {
            return false;
        };
        let current_key = self.fragment_key();
        if fragment.key != current_key {
            let Some(properties) = fragment.key.property_only_delta(&current_key) else {
                crate::perf::fragment(2);
                return false;
            };
            crate::perf::fragment(0);
            if let Some(content) = &fragment.content {
                self.close_segment();
                if let Some(groups) = self.groups.as_mut() {
                    groups.frame.pieces.push(Piece::RetainedFragment {
                        content: content.clone(),
                        properties,
                    });
                }
            }
            return true;
        }
        crate::perf::fragment(0);
        if let Some(content) = &fragment.content {
            self.close_segment();
            if let Some(groups) = self.groups.as_mut() {
                groups.frame.pieces.push(Piece::Fragment(content.clone()));
            }
        }
        true
    }
}

// --- the frames of the effects (#458) ---------------------------------------------------------

/// The viewport of a context whose target size is not known: what the areas of its effects are
/// cut to (the clips cut them further).
const UNKNOWN_VIEWPORT: PixelSize = PixelSize { width: 16384, height: 16384 };

/// An area of device pixels of a recording.
#[derive(Clone, Copy, Debug)]
struct Area {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

/// What an effect frame draws its content through when it is popped.
enum FramePass {
    ColorMatrix { matrix: ColorMatrix, alpha_mode: ColorMatrixAlphaMode },
    Convolution(ConvolveMatrix),
    /// The factors stretched over `bounds` (in the coordinates of the drawing).
    Multiply { factors: MultiplyLayerFactors, bounds: Rect },
    LightingMultiply(LightingParameters),
    /// The sources so far combined into `result`.
    PixelOperation { operation: PixelOperation, result: Option<Rc<GpuTexture>> },
    /// The area of the shader is `size` device pixels; the textures hold its part from `origin`.
    Shader { effect: ImmutableCustomEffect, origin: [f32; 2], size: [f32; 2], scale: f32 },
    /// Large-sigma Gaussian blur evaluated through a power-of-2 downsampled bilinear pyramid so
    /// high-DPI blurs (e.g. WinUI Acrylic sigma=30 DIPs -> 60..90 px) execute in O(area / d^2)
    /// workgroups instead of cascading full-resolution 243-tap compute passes.
    DownsampledBlur {
        sigma_x: f32,
        sigma_y: f32,
        downsample: u32,
        init_scale: u32,
        scaled_width: u32,
        scaled_height: u32,
    },
}

/// What the recording of the parent of an effect frame was: restored when the frame is left.
struct SavedRecording {
    scene: Option<SceneBuilder>,
    textures: Vec<(SampledTexture, u32)>,
    bitmaps: FastMap<(u64, i32), SceneImage>,
    current: Current,
    state: Option<u32>,
    glyph_state: Option<u32>,
    state_unmasked: Option<u32>,
    glyph_state_unmasked: Option<u32>,
    state_masked_unclipped: Option<u32>,
    glyph_state_masked_unclipped: Option<u32>,
    unclipped_identity_state: Option<u32>,
    text_styles: MruMap<([u32; 4], bool, u32), u32>,
    solid_brushes: MruMap<([u32; 4], u32), u32>,
    clips: Vec<ClipEntry>,
    clip_region: Option<Vec<Rect>>,
    analytic: Vec<progpu_native_scene_layer_mask>,
    layers: Vec<LayerEntry>,
    error: Option<SceneBuildError>,
    post: (Matrix, Matrix),
    viewport: PixelSize,
    frame_clear: Option<progpu_native_color>,
}

/// An effect whose content is recorded into a scene of its own over `area` (device pixels of
/// the parent recording); `to_local` maps a pixel of the area to the coordinates of the drawing
/// at the push.
struct EffectFrame {
    pass: FramePass,
    area: Area,
    to_local: Matrix,
    parent: SavedRecording,
}

/// An effect of the stack.
enum EffectEntry {
    /// A layer of the scene: a blur or a drop shadow, an effect drawn unchanged, an effect whose
    /// area is off the target (its content hidden).
    Layer,
    /// Content recorded apart, drawn through a pass of the layer effects when popped.
    Frame(Box<EffectFrame>),
}

/// Maximum side length in pixels of an offscreen texture used for a projective
/// (`Matrix::contains_perspective()`) transform frame.
const MAX_PERSPECTIVE_TEXTURE_DIM: f64 = 4096.0;

/// Minimum homogeneous `w` coordinate treated as in front of the camera plane.
const PERSPECTIVE_W_EPS: f64 = 1e-4;

/// Active projective (`Matrix::contains_perspective()`) transform scope: records subtree content
/// in affine local space inside a native `PROGPU_NATIVE_SCENE_LAYER_PERSPECTIVE` layer so
/// `ProGPU.Native` composites it directly on the GPU using its 3x3 homography and `projectiveQ`
/// interpolation without extra offscreen submits or external-image round-trips.
struct PerspectiveFrame {
    /// Converts a caller's logical transform into parent device pixel coordinates.
    logical_to_parent_dev: Matrix,
    /// Inverse of the base projective device transform (`parent_device -> local`).
    base_inv: Option<Matrix>,
    /// Exact logical transform requested by the caller (returned by `transform()`).
    requested_logical: Matrix,
    /// Affine mapping from local coordinates into the zero-origin perspective layer pixels:
    /// `T(-local_origin) * S(sx, sy)`.
    local_to_tex: Matrix,
    /// Number of `push_layer` commands emitted when entering this perspective scope.
    pushed_layers: usize,
    /// Saved parent state restored when leaving the perspective scope.
    saved_current: Current,
    saved_clips: Vec<ClipEntry>,
    saved_clip_region: Option<Vec<Rect>>,
    saved_analytic: Vec<progpu_native_scene_layer_mask>,
    saved_layers: Vec<LayerEntry>,
    saved_effects: Vec<EffectEntry>,
    saved_post: (Matrix, Matrix),
    saved_viewport: PixelSize,
}

/// Normalizes a 3x3 matrix to exact affine form (`m13 == 0, m23 == 0, m33 == 1`) when it has no
/// perspective tilt (`|m13|, |m23| <= 1e-9`) and a finite non-zero homogeneous scale `m33`.
fn normalize_affine_matrix(m: Matrix) -> Option<Matrix> {
    if m.m13 == 0.0 && m.m23 == 0.0 && m.m33 == 1.0 {
        return Some(m);
    }
    if m.m13.abs() <= 1e-9 && m.m23.abs() <= 1e-9 && m.m33.is_finite() && m.m33.abs() > 1e-12 {
        let inv = 1.0 / m.m33;
        return Some(Matrix::new_3x3(
            m.m11 * inv,
            m.m12 * inv,
            0.0,
            m.m21 * inv,
            m.m22 * inv,
            0.0,
            m.m31 * inv,
            m.m32 * inv,
            1.0,
        ));
    }
    None
}

/// Clips a 2D convex polygon against the half-plane `a * x + b * y + c >= eps`.
fn clip_polygon_half_plane(poly: &[(f64, f64)], a: f64, b: f64, c: f64, eps: f64) -> Vec<(f64, f64)> {
    if poly.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(poly.len() + 1);
    let eval = |p: (f64, f64)| a * p.0 + b * p.1 + c - eps;
    let mut prev = *poly.last().unwrap();
    let mut prev_d = eval(prev);
    for &curr in poly {
        let curr_d = eval(curr);
        let prev_in = prev_d >= 0.0;
        let curr_in = curr_d >= 0.0;
        if prev_in != curr_in {
            let denom = prev_d - curr_d;
            if denom.abs() > 1e-15 {
                let t = (prev_d / denom).clamp(0.0, 1.0);
                out.push((prev.0 + (curr.0 - prev.0) * t, prev.1 + (curr.1 - prev.1) * t));
            }
        }
        if curr_in {
            out.push(curr);
        }
        prev = curr;
        prev_d = curr_d;
    }
    out
}

/// Projects `rect` through `m` after clipping against `w(x, y) >= PERSPECTIVE_W_EPS`, returning
/// the resulting finite AABB, or `None` if completely behind the camera plane.
fn project_rect_clipped(rect: Rect, m: &Matrix) -> Option<Rect> {
    if !has_area(rect) {
        return None;
    }
    let quad = [
        (rect.x, rect.y),
        (rect.x + rect.width, rect.y),
        (rect.x + rect.width, rect.y + rect.height),
        (rect.x, rect.y + rect.height),
    ];
    let clipped = clip_polygon_half_plane(&quad, m.m13, m.m23, m.m33, PERSPECTIVE_W_EPS);
    if clipped.len() < 3 {
        return None;
    }
    let (mut left, mut top, mut right, mut bottom) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (x, y) in clipped {
        let w = x * m.m13 + y * m.m23 + m.m33;
        if !w.is_finite() || w <= 0.0 {
            continue;
        }
        let px = (x * m.m11 + y * m.m21 + m.m31) / w;
        let py = (x * m.m12 + y * m.m22 + m.m32) / w;
        if !px.is_finite() || !py.is_finite() {
            return None;
        }
        left = left.min(px);
        top = top.min(py);
        right = right.max(px);
        bottom = bottom.max(py);
    }
    if right <= left || bottom <= top {
        return None;
    }
    Some(Rect::new(left, top, right - left, bottom - top))
}

/// Computes the exact local pixel-density Jacobian `(sx, sy)` of projective transform `m` at `p`.
fn projective_jacobian_scale(m: &Matrix, p: Point) -> Option<(f64, f64)> {
    let w = p.x * m.m13 + p.y * m.m23 + m.m33;
    if !w.is_finite() || w <= PERSPECTIVE_W_EPS {
        return None;
    }
    let inv_w = 1.0 / w;
    let x = (p.x * m.m11 + p.y * m.m21 + m.m31) * inv_w;
    let y = (p.x * m.m12 + p.y * m.m22 + m.m32) * inv_w;
    let sx = ((m.m11 - x * m.m13) * inv_w).hypot((m.m12 - y * m.m13) * inv_w);
    let sy = ((m.m21 - x * m.m23) * inv_w).hypot((m.m22 - y * m.m23) * inv_w);
    if sx.is_finite() && sy.is_finite() { Some((sx, sy)) } else { None }
}

impl ProGpuDrawingContext {
    /// Computes the clipped parent-device destination rectangle available for a perspective layer.
    fn parent_destination_clip(&self) -> Option<Rect> {
        let mut clip = if self.viewport != UNKNOWN_VIEWPORT {
            Some(Rect::new(0.0, 0.0, self.viewport.width as f64, self.viewport.height as f64))
        } else {
            None
        };
        if let Some(c) = self.current.clip_rect {
            clip = Some(match clip {
                Some(existing) => intersect(existing, c),
                None => c,
            });
        }
        if let Some(rects) = self.clip_region.as_deref() {
            let mut region_union: Option<Rect> = None;
            for &r in rects {
                if has_area(r) {
                    region_union = Some(match region_union {
                        Some(u) => u.union(r),
                        None => r,
                    });
                }
            }
            let u = region_union?;
            clip = Some(match clip {
                Some(existing) => intersect(existing, u),
                None => u,
            });
        }
        clip.filter(|r| has_area(*r))
    }

    fn set_transform_with_perspective(&mut self, logical_value: Matrix) {
        if let Some(top) = self.perspectives.last() {
            let dev = if top.logical_to_parent_dev.is_identity() {
                logical_value
            } else {
                logical_value * top.logical_to_parent_dev
            };
            if let Some(base_inv) = top.base_inv {
                let rel = dev * base_inv;
                if let Some(rel_affine) = normalize_affine_matrix(rel) {
                    let in_tex = rel_affine * top.local_to_tex;
                    let final_transform = if self.post.0.is_identity() { in_tex } else { in_tex * self.post.0 };
                    if let Some(top_mut) = self.perspectives.last_mut() {
                        top_mut.requested_logical = logical_value;
                    }
                    if self.current.transform != final_transform {
                        self.current.transform = final_transform;
                        self.transform_changed();
                    }
                    return;
                }
            } else if dev.contains_perspective() && dev.try_invert().is_none() {
                if let Some(top_mut) = self.perspectives.last_mut() {
                    top_mut.requested_logical = logical_value;
                }
                return;
            }

            // Leaving or switching perspective transform.
            let can_exit = self.clips.is_empty() && self.layers.is_empty() && self.effects.is_empty();
            if can_exit {
                self.leave_perspective();
                self.set_transform(logical_value);
                return;
            }

            // Clips, layers, or effects are open inside the current perspective frame while a
            // nested projective transform is set: nest another perspective frame inside it.
            let outer_to_outer_tex = if let Some(base_inv) = top.base_inv {
                let chain = top.logical_to_parent_dev * base_inv * top.local_to_tex;
                if self.post.0.is_identity() { chain } else { chain * self.post.0 }
            } else {
                // Outer frame is already hidden; keep recording hidden.
                if let Some(top_mut) = self.perspectives.last_mut() {
                    top_mut.requested_logical = logical_value;
                }
                return;
            };
            let nested_dev = if outer_to_outer_tex.is_identity() {
                logical_value
            } else {
                logical_value * outer_to_outer_tex
            };
            if let Some(aff) = normalize_affine_matrix(nested_dev) {
                if let Some(top_mut) = self.perspectives.last_mut() {
                    top_mut.requested_logical = logical_value;
                }
                if self.current.transform != aff {
                    self.current.transform = aff;
                    self.transform_changed();
                }
                return;
            }
            self.enter_perspective(logical_value, outer_to_outer_tex, nested_dev);
            return;
        }

        // Currently in normal affine mode, and `logical_value` contains perspective.
        let device_matrix = if self.post.0.is_identity() {
            logical_value
        } else {
            logical_value * self.post.0
        };
        if let Some(aff) = normalize_affine_matrix(device_matrix) {
            if self.current.transform != aff {
                self.current.transform = aff;
                self.transform_changed();
            }
            return;
        }
        let logical_to_parent_dev = self.post.0;
        self.enter_perspective(logical_value, logical_to_parent_dev, device_matrix);
    }

    fn enter_perspective(&mut self, requested_logical: Matrix, logical_to_parent_dev: Matrix, base_device: Matrix) {
        self.flush_analytic();
        self.mark_has_effects();

        let base_inv = base_device.try_invert().filter(|inv| {
            [inv.m11, inv.m12, inv.m13, inv.m21, inv.m22, inv.m23, inv.m31, inv.m32, inv.m33]
                .iter()
                .all(|v| v.is_finite())
        });

        let dest_clip = self.parent_destination_clip();
        let bounds_hint = ferroui_rendering_contracts::rendering::composition::server::perspective_bounds_hint().filter(|r| has_area(*r));

        let setup = (|| -> Option<(Rect, u32, u32, Matrix, Matrix)> {
            let inv = base_inv?;
            let local_raw = match bounds_hint {
                Some(hint) => Rect::new(hint.x - 2.0, hint.y - 2.0, hint.width + 4.0, hint.height + 4.0),
                None => {
                    let clip = dest_clip?;
                    let pre = project_rect_clipped(clip, &inv)?;
                    Rect::new(pre.x - 2.0, pre.y - 2.0, pre.width + 4.0, pre.height + 4.0)
                }
            };
            if !has_area(local_raw) {
                return None;
            }
            let projected = project_rect_clipped(local_raw, &base_device)?;
            if let Some(clip) = dest_clip {
                let left = (projected.x - 1.0).floor().max(clip.x.floor());
                let top = (projected.y - 1.0).floor().max(clip.y.floor());
                let right = (projected.x + projected.width + 1.0).ceil().min((clip.x + clip.width).ceil());
                let bottom = (projected.y + projected.height + 1.0).ceil().min((clip.y + clip.height).ceil());
                if !left.is_finite() || !top.is_finite() || !right.is_finite() || !bottom.is_finite() || right <= left || bottom <= top {
                    return None;
                }
            }

            // Determine peak pixel density from the Jacobian at center and corners so text and
            // images remain crisp at full HiDPI scale across all rotation angles.
            let sample_points = [
                Point::new(local_raw.x + local_raw.width * 0.5, local_raw.y + local_raw.height * 0.5),
                Point::new(local_raw.x, local_raw.y),
                Point::new(local_raw.x + local_raw.width, local_raw.y),
                Point::new(local_raw.x, local_raw.y + local_raw.height),
                Point::new(local_raw.x + local_raw.width, local_raw.y + local_raw.height),
            ];
            let (mut sx_max, mut sy_max) = (0.0f64, 0.0f64);
            for pt in sample_points {
                if let Some((sx, sy)) = projective_jacobian_scale(&base_device, pt) {
                    sx_max = sx_max.max(sx);
                    sy_max = sy_max.max(sy);
                }
            }
            let density = sx_max.max(sy_max).clamp(1.0, 4.0);
            let src_w = (local_raw.width * density).ceil().clamp(1.0, MAX_PERSPECTIVE_TEXTURE_DIM);
            let src_h = (local_raw.height * density).ceil().clamp(1.0, MAX_PERSPECTIVE_TEXTURE_DIM);
            let sx = src_w / local_raw.width;
            let sy = src_h / local_raw.height;
            let local_to_tex = Matrix::create_translation(-local_raw.x, -local_raw.y) * Matrix::create_scale(sx, sy);
            let tex_to_local = Matrix::create_scale(1.0 / sx, 1.0 / sy) * Matrix::create_translation(local_raw.x, local_raw.y);
            let tex_to_parent = tex_to_local * base_device;
            if ![
                tex_to_parent.m11,
                tex_to_parent.m12,
                tex_to_parent.m13,
                tex_to_parent.m21,
                tex_to_parent.m22,
                tex_to_parent.m23,
                tex_to_parent.m31,
                tex_to_parent.m32,
                tex_to_parent.m33,
            ]
            .into_iter()
            .all(|v| (v as f32).is_finite())
            {
                return None;
            }
            Some((projected, src_w as u32, src_h as u32, local_to_tex, tex_to_parent))
        })();

        let saved_current = self.current;
        let saved_clips = std::mem::take(&mut self.clips);
        let saved_clip_region = self.clip_region.take();
        let saved_analytic = std::mem::take(&mut self.analytic);
        let saved_layers = std::mem::take(&mut self.layers);
        let saved_effects = std::mem::take(&mut self.effects);
        let saved_post = self.post;
        let saved_viewport = self.viewport;

        let mut pushed_layers = 0usize;
        let mut hidden = true;
        let mut src_width = 1u32;
        let mut src_height = 1u32;
        let mut local_to_tex = Matrix::IDENTITY;

        if let Some((projected, w, h, l2t, tex_to_parent)) = setup {
            let mut composite_clip = saved_current.clip_rect;
            let mut region_mask = None;
            let mut region_empty = false;

            if let Some(ref rects) = saved_clip_region {
                let probe = composite_clip.map_or(projected, |c| intersect(c, projected));
                self.clip_region = Some(rects.clone());
                match self.region_hits(probe) {
                    RegionHits::Empty => {
                        region_empty = true;
                    }
                    RegionHits::Single(r) => {
                        composite_clip = Some(match composite_clip {
                            Some(b) => intersect(b, r),
                            None => r,
                        });
                    }
                    RegionHits::Many(hits) => {
                        region_mask = self.region_vector_mask(&hits).or_else(|| self.region_vector_mask(rects));
                    }
                }
                self.clip_region = None;
            }

            if !region_empty {
                let mut masks = Vec::new();
                if !saved_analytic.is_empty() {
                    for mask in &saved_analytic {
                        let added = self.scene_raw().add_rounded_rectangle_mask(mask);
                        if let Some(idx) = self.record(added) {
                            masks.push(idx);
                        }
                    }
                } else if saved_current.mask != NO_INDEX && saved_current.mask != PENDING_ANALYTIC_MASK {
                    masks.push(saved_current.mask);
                }
                if let Some(mask) = region_mask {
                    masks.push(mask);
                }

                let perspective_record = progpu_native_scene_perspective_composite {
                    struct_size: std::mem::size_of::<progpu_native_scene_perspective_composite>() as u32,
                    sampling: PROGPU_NATIVE_IMAGE_SAMPLING_FANT,
                    flags: 0,
                    reserved: 0,
                    m11: tex_to_parent.m11 as f32,
                    m12: tex_to_parent.m12 as f32,
                    m13: tex_to_parent.m13 as f32,
                    m21: tex_to_parent.m21 as f32,
                    m22: tex_to_parent.m22 as f32,
                    m23: tex_to_parent.m23 as f32,
                    m31: tex_to_parent.m31 as f32,
                    m32: tex_to_parent.m32 as f32,
                    m33: tex_to_parent.m33 as f32,
                    reserved0: 0,
                };
                let added_persp = self.scene_raw().add_perspective_composite(&perspective_record);
                if let Some(persp_resource_index) = self.record(added_persp) {
                    // Wrap any extra masks beyond the single mask slot on the perspective layer.
                    let (outer_masks, inner_mask) = match masks.split_last() {
                        Some((&last, rest)) => (rest, last),
                        None => (&[][..], NO_INDEX),
                    };
                    for &mask_index in outer_masks {
                        let wrapper = progpu_native_scene_layer {
                            struct_size: std::mem::size_of::<progpu_native_scene_layer>() as u32,
                            flags: if composite_clip.is_some() { PROGPU_NATIVE_SCENE_LAYER_BOUNDS } else { 0 },
                            bounds: composite_clip.map(image_rect).unwrap_or(progpu_native_image_rect {
                                x: 0.0,
                                y: 0.0,
                                width: 0.0,
                                height: 0.0,
                            }),
                            opacity: 1.0,
                            blend_mode: PROGPU_NATIVE_BLEND_SRC_OVER,
                            mask_resource_index: mask_index,
                            effect_resource_index: NO_INDEX,
                            content_revision: 0,
                            composite_revision: 0,
                            reserved0: 0,
                            reserved1: 0,
                        };
                        let res = self.scene_raw().push_layer(&wrapper);
                        if self.record(res).is_some() {
                            pushed_layers += 1;
                        }
                    }

                    let mut flags = PROGPU_NATIVE_SCENE_LAYER_BOUNDS | PROGPU_NATIVE_SCENE_LAYER_PERSPECTIVE;
                    let mut reserved0 = 0u32;
                    if let Some(clip) = composite_clip {
                        let clip = Rect::new(clip.x, clip.y, clip.width.max(0.0), clip.height.max(0.0));
                        if clip.x.is_finite() && clip.y.is_finite() && clip.width.is_finite() && clip.height.is_finite() {
                            let mut state = SceneBuilder::identity_state();
                            state.flags = PROGPU_NATIVE_SCENE_STATE_CLIP_RECT;
                            state.clip_rect = image_rect(clip);
                            state.opacity = 1.0;
                            let added = self.scene_raw().add_state(&state);
                            if let Some(state_index) = self.record(added) {
                                flags |= PROGPU_NATIVE_SCENE_LAYER_COMPOSITE_STATE;
                                reserved0 = state_index;
                            }
                        }
                    }

                    let layer = progpu_native_scene_layer {
                        struct_size: std::mem::size_of::<progpu_native_scene_layer>() as u32,
                        flags,
                        bounds: progpu_native_image_rect { x: 0.0, y: 0.0, width: w as f32, height: h as f32 },
                        opacity: 1.0,
                        blend_mode: PROGPU_NATIVE_BLEND_SRC_OVER,
                        mask_resource_index: inner_mask,
                        effect_resource_index: NO_INDEX,
                        content_revision: 0,
                        composite_revision: 0,
                        reserved0,
                        reserved1: persp_resource_index,
                    };
                    let res = self.scene_raw().push_layer(&layer);
                    if self.record(res).is_some() {
                        pushed_layers += 1;
                        hidden = false;
                        src_width = w;
                        src_height = h;
                        local_to_tex = l2t;
                    }
                }
            }
        }

        self.current = Current {
            transform: local_to_tex,
            clip_rect: if hidden { Some(Rect::new(0.0, 0.0, 0.0, 0.0)) } else { None },
            mask: NO_INDEX,
        };
        self.post = (Matrix::IDENTITY, Matrix::IDENTITY);
        self.viewport = PixelSize::new(src_width as i32, src_height as i32);
        self.changed();
        self.perspectives.push(PerspectiveFrame {
            logical_to_parent_dev,
            base_inv: if hidden { None } else { base_inv },
            requested_logical,
            local_to_tex,
            pushed_layers,
            saved_current,
            saved_clips,
            saved_clip_region,
            saved_analytic,
            saved_layers,
            saved_effects,
            saved_post,
            saved_viewport,
        });
    }

    fn leave_perspective(&mut self) {
        let Some(frame) = self.perspectives.pop() else { return };
        while !self.effects.is_empty() {
            self.pop_effect_entry();
        }
        while !self.layers.is_empty() {
            self.pop_scene_layer();
        }
        self.flush_analytic();
        for _ in 0..frame.pushed_layers {
            let res = self.scene_raw().pop_layer();
            self.record(res);
        }
        self.current = frame.saved_current;
        self.clips = frame.saved_clips;
        self.clip_region = frame.saved_clip_region;
        self.analytic = frame.saved_analytic;
        self.layers = frame.saved_layers;
        self.effects = frame.saved_effects;
        self.post = frame.saved_post;
        self.viewport = frame.saved_viewport;
        self.changed();
    }
}

impl ProGpuDrawingContext {
    /// Whether the effects that draw through passes can be drawn here: a device with an engine
    /// of offscreen targets and its layer effects.
    fn has_layer_effects(&self) -> bool {
        self.gpu.as_ref().is_some_and(|gpu| gpu.effects().is_some())
    }

    /// The area of an effect over `bounds` (the whole target without them) in device pixels of
    /// the recording, cut to the target and to the clip rectangle, with the map from a pixel of
    /// the area to the coordinates of the drawing. None for an area with no pixel.
    fn effect_area(&self, bounds: Option<Rect>) -> Option<(Area, Matrix)> {
        let transform = self.current.transform;
        let bounds = match bounds {
            Some(bounds) => bounds,
            // The target, in the coordinates of the drawing.
            None => {
                let inverse = transform.try_invert()?;
                Rect::new(0.0, 0.0, self.viewport.width as f64, self.viewport.height as f64).transform_to_aabb(inverse)
            }
        };
        let region = EffectRasterRegion::new(bounds, transform, self.viewport)?;
        let (mut left, mut top) = (region.origin.x as f64, region.origin.y as f64);
        let (mut right, mut bottom) = (left + region.size.width as f64, top + region.size.height as f64);
        if let Some(clip) = self.current.clip_rect {
            left = left.max(clip.x.floor());
            top = top.max(clip.y.floor());
            right = right.min((clip.x + clip.width).ceil());
            bottom = bottom.min((clip.y + clip.height).ceil());
        }
        if right <= left || bottom <= top {
            return None;
        }
        let inverse = transform.try_invert()?;
        let area = Area { x: left as i32, y: top as i32, width: (right - left) as u32, height: (bottom - top) as u32 };
        Some((area, Matrix::create_translation(left, top) * inverse))
    }

    /// Computes the device-pixel input area for a large Gaussian blur without clipping away halo
    /// pixels outside `self.current.clip_rect` (required by `EffectBorderMode::Hard` Acrylic).
    /// Returns `None` when the visible output or input area is empty.
    fn blur_area(&self, clip_rect: Option<Rect>, sigma_x: f32, sigma_y: f32) -> Option<Area> {
        if self.viewport == UNKNOWN_VIEWPORT || self.viewport.width <= 0 || self.viewport.height <= 0 {
            return None;
        }
        let vp_w = self.viewport.width as f64;
        let vp_h = self.viewport.height as f64;
        let whole = match clip_rect {
            Some(bounds) => {
                if !has_area(bounds) {
                    return None;
                }
                transform_bounds(bounds, &self.current.transform)
            }
            None => Rect::new(0.0, 0.0, vp_w, vp_h),
        };
        if ![whole.x, whole.y, whole.width, whole.height].iter().all(|v| v.is_finite()) {
            return None;
        }
        let mut left = whole.x.floor().max(0.0);
        let mut top = whole.y.floor().max(0.0);
        let mut right = (whole.x + whole.width).ceil().min(vp_w);
        let mut bottom = (whole.y + whole.height).ceil().min(vp_h);
        if let Some(parent_clip) = self.current.clip_rect {
            if !has_area(parent_clip) {
                return None;
            }
            let halo_x = (3.0 * sigma_x as f64).ceil();
            let halo_y = (3.0 * sigma_y as f64).ceil();
            left = left.max((parent_clip.x - halo_x).floor());
            top = top.max((parent_clip.y - halo_y).floor());
            right = right.min((parent_clip.x + parent_clip.width + halo_x).ceil());
            bottom = bottom.min((parent_clip.y + parent_clip.height + halo_y).ceil());
        }
        if right <= left || bottom <= top {
            return None;
        }
        Some(Area {
            x: left as i32,
            y: top as i32,
            width: (right - left) as u32,
            height: (bottom - top) as u32,
        })
    }

    /// Starts recording a downsampled Gaussian blur frame over `area`, rasterizing its content at
    /// `scaled_width x scaled_height` device pixels.
    fn enter_scaled_frame(&mut self, pass: FramePass, area: Area, scaled_width: u32, scaled_height: u32) {
        self.flush_analytic();
        let Some(gpu) = self.gpu.clone() else { return };
        let mut scene = gpu.take_scene();
        let begun = scene.begin_generation().err();
        let sx = scaled_width as f64 / area.width as f64;
        let sy = scaled_height as f64 / area.height as f64;
        let to_scaled = Matrix::create_translation(-(area.x as f64), -(area.y as f64)) * Matrix::create_scale(sx, sy);
        let from_scaled = Matrix::create_scale(1.0 / sx, 1.0 / sy) * Matrix::create_translation(area.x as f64, area.y as f64);
        let parent = SavedRecording {
            scene: self.scene.replace(scene),
            textures: std::mem::take(&mut self.textures),
            bitmaps: std::mem::take(&mut self.bitmaps),
            current: self.current,
            state: self.state.take(),
            glyph_state: self.glyph_state.take(),
            state_unmasked: self.state_unmasked.take(),
            glyph_state_unmasked: self.glyph_state_unmasked.take(),
            state_masked_unclipped: self.state_masked_unclipped.take(),
            glyph_state_masked_unclipped: self.glyph_state_masked_unclipped.take(),
            unclipped_identity_state: self.unclipped_identity_state.take(),
            text_styles: std::mem::take(&mut self.text_styles),
            solid_brushes: std::mem::take(&mut self.solid_brushes),
            clips: std::mem::take(&mut self.clips),
            clip_region: self.clip_region.take(),
            analytic: std::mem::take(&mut self.analytic),
            layers: std::mem::take(&mut self.layers),
            error: std::mem::replace(&mut self.error, begun),
            post: self.post,
            viewport: self.viewport,
            frame_clear: self.frame_clear.take(),
        };
        // Keep draws clipped inside the valid scaled region so they do not bleed into 32px pool padding.
        self.current = Current {
            transform: self.current.transform * to_scaled,
            clip_rect: Some(Rect::new(0.0, 0.0, scaled_width as f64, scaled_height as f64)),
            mask: NO_INDEX,
        };
        self.override_clip_cache = None;
        self.post = (self.post.0 * to_scaled, from_scaled * self.post.1);
        self.viewport = PixelSize::new(scaled_width as i32, scaled_height as i32);
        self.effects.push(EffectEntry::Frame(Box::new(EffectFrame {
            pass,
            area,
            to_local: Matrix::IDENTITY,
            parent,
        })));
    }

    /// Starts recording the content of an effect over `area` into a scene of its own.
    fn enter_frame(&mut self, pass: FramePass, area: Area, to_local: Matrix) {
        self.flush_analytic();
        let Some(gpu) = self.gpu.clone() else { return };
        let mut scene = gpu.take_scene();
        let begun = scene.begin_generation().err();
        let translation = Matrix::create_translation(-(area.x as f64), -(area.y as f64));
        let parent = SavedRecording {
            scene: self.scene.replace(scene),
            textures: std::mem::take(&mut self.textures),
            bitmaps: std::mem::take(&mut self.bitmaps),
            current: self.current,
            state: self.state.take(),
            glyph_state: self.glyph_state.take(),
            state_unmasked: self.state_unmasked.take(),
            glyph_state_unmasked: self.glyph_state_unmasked.take(),
            state_masked_unclipped: self.state_masked_unclipped.take(),
            glyph_state_masked_unclipped: self.glyph_state_masked_unclipped.take(),
            unclipped_identity_state: self.unclipped_identity_state.take(),
            text_styles: std::mem::take(&mut self.text_styles),
            solid_brushes: std::mem::take(&mut self.solid_brushes),
            clips: std::mem::take(&mut self.clips),
            clip_region: self.clip_region.take(),
            analytic: std::mem::take(&mut self.analytic),
            layers: std::mem::take(&mut self.layers),
            error: std::mem::replace(&mut self.error, begun),
            post: self.post,
            viewport: self.viewport,
            frame_clear: self.frame_clear.take(),
        };
        // The area is cut to the clips of the parent, which apply again where the result is drawn.
        self.current = Current { transform: self.current.transform * translation, clip_rect: None, mask: NO_INDEX };
        self.override_clip_cache = None;
        self.post = (self.post.0 * translation, Matrix::create_translation(area.x as f64, area.y as f64) * self.post.1);
        self.viewport = PixelSize::new(area.width as i32, area.height as i32);
        self.effects.push(EffectEntry::Frame(Box::new(EffectFrame { pass, area, to_local, parent })));
    }

    /// Ends the recording of the content of the innermost frame, restores the recording of its
    /// parent, and renders the content into a texture of the pool: `None` (logged) when it
    /// failed.
    fn leave_frame(&mut self, frame: &mut EffectFrame) -> Option<Rc<GpuTexture>> {
        while !self.layers.is_empty() {
            self.pop_scene_layer();
        }
        let parent = std::mem::replace(
            &mut frame.parent,
            SavedRecording {
                scene: None,
                textures: Vec::new(),
                bitmaps: FastMap::default(),
                current: self.current,
                state: None,
                glyph_state: None,
                state_unmasked: None,
                glyph_state_unmasked: None,
                state_masked_unclipped: None,
                glyph_state_masked_unclipped: None,
                unclipped_identity_state: None,
                text_styles: MruMap::default(),
                solid_brushes: MruMap::default(),
                clips: Vec::new(),
                clip_region: None,
                analytic: Vec::new(),
                layers: Vec::new(),
                error: None,
                post: self.post,
                viewport: self.viewport,
                frame_clear: None,
            },
        );
        let scene = {
            self.flush_analytic();
            std::mem::replace(&mut self.scene, parent.scene)
        };
        let images: Vec<SampledTexture> = std::mem::replace(&mut self.textures, parent.textures).into_iter().map(|(texture, _)| texture).collect();
        let error = std::mem::replace(&mut self.error, parent.error);
        let frame_clear = std::mem::replace(&mut self.frame_clear, parent.frame_clear);
        self.bitmaps = parent.bitmaps;
        self.current = parent.current;
        self.state = parent.state;
        self.glyph_state = parent.glyph_state;
        self.state_unmasked = parent.state_unmasked;
        self.glyph_state_unmasked = parent.glyph_state_unmasked;
        self.state_masked_unclipped = parent.state_masked_unclipped;
        self.glyph_state_masked_unclipped = parent.glyph_state_masked_unclipped;
        self.unclipped_identity_state = parent.unclipped_identity_state;
        self.override_clip_cache = None;
        self.text_styles = parent.text_styles;
        self.solid_brushes = parent.solid_brushes;
        self.clips = parent.clips;
        self.clip_region = parent.clip_region;
        self.analytic = parent.analytic;
        self.layers = parent.layers;
        self.post = parent.post;
        self.viewport = parent.viewport;

        let (scene, gpu) = (scene?, self.gpu.clone()?);
        let mut recording = Recording {
            scene,
            error,
            images,
            #[cfg(any(not(target_os = "emscripten"), test))]
            groups: None,
            frame_clear,
            preserve_target: false,
            #[cfg(not(target_os = "emscripten"))]
            has_effects: false,
            #[cfg(not(target_os = "emscripten"))]
            present_blit: None,
            #[cfg(target_os = "emscripten")]
            browser_present_copy: None,
        };
        let (render_w, render_h) = match &frame.pass {
            FramePass::DownsampledBlur { scaled_width, scaled_height, .. } => (*scaled_width, *scaled_height),
            _ => (frame.area.width, frame.area.height),
        };
        #[cfg(target_os = "emscripten")]
        let (content, engine) = if matches!(frame.pass, FramePass::DownsampledBlur { .. }) {
            let fmt = self.target_format;
            (gpu.pooled_texture_with_format(render_w, render_h, fmt), gpu.engine_for_format(fmt))
        } else {
            (gpu.pooled_texture(render_w, render_h), gpu.offscreen())
        };
        #[cfg(not(target_os = "emscripten"))]
        let (content, engine) = (gpu.pooled_texture(render_w, render_h), gpu.offscreen());
        let rendered = match engine {
            Some(engine) => recording.render(engine, content.view(), content.width(), content.height(), false),
            None => Err("no engine of offscreen targets".to_owned()),
        };
        gpu.return_scene(recording.scene);
        match rendered {
            Ok(()) => {
                content.changed();
                Some(content)
            }
            Err(error) => {
                notes::failure(&format!("the content of an effect was not drawn: {error}"));
                None
            }
        }
    }

    /// Draws the top left `area.width` by `area.height` pixels of `texture` (premultiplied) over
    /// `area` of the recording, under its clips.
    fn draw_effect_texture(&mut self, texture: Rc<GpuTexture>, area: Area) {
        self.draw_scaled_effect_texture(texture, area.width, area.height, area, false);
    }

    /// Draws the top-left `src_width` by `src_height` pixels of `texture` (premultiplied) stretched
    /// over `area` of the recording, under its active clips and masks.
    fn draw_scaled_effect_texture(&mut self, texture: Rc<GpuTexture>, src_width: u32, src_height: u32, area: Area, linear: bool) {
        let (width, height) = (texture.width(), texture.height());
        let Some(index) = self.register_external_texture(texture, None) else { return };
        let destination = Rect::new(area.x as f64, area.y as f64, area.width as f64, area.height as f64);
        let draw = progpu_native_scene_image_draw {
            struct_size: std::mem::size_of::<progpu_native_scene_image_draw>() as u32,
            flags: PROGPU_NATIVE_SCENE_IMAGE_SOURCE_PREMULTIPLIED,
            image_width: width,
            image_height: height,
            row_bytes: width * 4,
            sampling: if linear {
                PROGPU_NATIVE_IMAGE_SAMPLING_LINEAR
            } else {
                PROGPU_NATIVE_IMAGE_SAMPLING_NEAREST
            },
            source_rect: image_rect(Rect::new(0.0, 0.0, src_width as f64, src_height as f64)),
            destination_rect: image_rect(destination),
            transform: identity(),
            opacity: 1.0,
            max_anisotropy: 1,
        };
        if self.clip_region.is_some() {
            match self.region_hits(destination) {
                RegionHits::Empty => return,
                RegionHits::Single(r) => {
                    if let Some(state) = self.glyph_state_for_bounds_with_clip(destination, 0.0, Some(r)) {
                        let result = self.scene().draw_image(index, &draw, image_rect(destination), state);
                        self.record(result);
                    }
                }
                RegionHits::Many(hits) => {
                    self.with_region_slices(hits, |ctx| {
                        if let Some(state) = ctx.glyph_state() {
                            let result = ctx.scene().draw_image(index, &draw, image_rect(destination), state);
                            ctx.record(result);
                        }
                    });
                }
            }
            return;
        }
        let Some(state) = self.glyph_state() else { return };
        let result = self.scene().draw_image(index, &draw, image_rect(destination), state);
        self.record(result);
    }

    /// Runs a single downsample (and optional final Gaussian blur) pass from `src` into `dst`.
    #[allow(clippy::too_many_arguments)]
    fn render_blur_pyramid_step(
        gpu: &Rc<Gpu>,
        engine: &crate::device::ProGpuEngine,
        src: &Rc<GpuTexture>,
        src_w: u32,
        src_h: u32,
        dst: &Rc<GpuTexture>,
        dst_w: u32,
        dst_h: u32,
        blur_sigma: Option<(f32, f32)>,
    ) -> bool {
        let mut scene = gpu.take_scene();
        let ok = (|| -> Result<(), String> {
            scene.begin_generation().map_err(|e| e.to_string())?;
            let (img_idx, resource_id, generation) = scene
                .add_external_image_with_identity(
                    src.width(),
                    src.height(),
                    src.id() | (1u64 << 62),
                    src.version().max(1),
                )
                .map_err(|e| e.to_string())?;
            let state_idx = scene
                .add_state(&SceneBuilder::identity_state())
                .map_err(|e| e.to_string())?;
            let dst_rect = Rect::new(0.0, 0.0, dst_w as f64, dst_h as f64);
            if let Some((sigma_x, sigma_y)) = blur_sigma {
                // SAFETY: an all-zero record is a valid start (reserved fields remain zero).
                let mut native: progpu_native_group_effect = unsafe { std::mem::zeroed() };
                native.struct_size = std::mem::size_of::<progpu_native_group_effect>() as u32;
                native.revision = 1;
                native.kind = PROGPU_NATIVE_GROUP_EFFECT_GAUSSIAN_BLUR;
                native.sigma_x = sigma_x;
                native.sigma_y = sigma_y;
                let effect_idx = scene.add_effect_chain(&[native], 1).map_err(|e| e.to_string())?;
                let layer = progpu_native_scene_layer {
                    struct_size: std::mem::size_of::<progpu_native_scene_layer>() as u32,
                    flags: PROGPU_NATIVE_SCENE_LAYER_BOUNDS,
                    bounds: image_rect(dst_rect),
                    opacity: 1.0,
                    blend_mode: PROGPU_NATIVE_BLEND_SRC_OVER,
                    mask_resource_index: NO_INDEX,
                    effect_resource_index: effect_idx,
                    content_revision: 0,
                    composite_revision: 0,
                    reserved0: 0,
                    reserved1: 0,
                };
                scene.push_layer(&layer).map_err(|e| e.to_string())?;
            }
            let draw = progpu_native_scene_image_draw {
                struct_size: std::mem::size_of::<progpu_native_scene_image_draw>() as u32,
                flags: PROGPU_NATIVE_SCENE_IMAGE_SOURCE_PREMULTIPLIED,
                image_width: src.width(),
                image_height: src.height(),
                row_bytes: src.width() * 4,
                sampling: if src_w == dst_w && src_h == dst_h {
                    PROGPU_NATIVE_IMAGE_SAMPLING_NEAREST
                } else {
                    PROGPU_NATIVE_IMAGE_SAMPLING_LINEAR
                },
                source_rect: image_rect(Rect::new(0.0, 0.0, src_w as f64, src_h as f64)),
                destination_rect: image_rect(dst_rect),
                transform: identity(),
                opacity: 1.0,
                max_anisotropy: 1,
            };
            scene
                .draw_image(img_idx, &draw, image_rect(dst_rect), state_idx)
                .map_err(|e| e.to_string())?;
            if blur_sigma.is_some() {
                scene.pop_layer().map_err(|e| e.to_string())?;
            }
            let mut recording = Recording {
                scene,
                error: None,
                images: vec![SampledTexture {
                    texture: src.clone(),
                    chroma: None,
                    _owner: None,
                    frame_lease: std::cell::RefCell::new(None),
                    resource_id,
                    generation,
                    tile_pins: Vec::new(),
                }],
                #[cfg(any(not(target_os = "emscripten"), test))]
                groups: None,
                frame_clear: None,
                preserve_target: false,
                #[cfg(not(target_os = "emscripten"))]
                has_effects: blur_sigma.is_some(),
                #[cfg(not(target_os = "emscripten"))]
                present_blit: None,
                #[cfg(target_os = "emscripten")]
                browser_present_copy: None,
            };
            let res = recording.render(engine, dst.view(), dst.width(), dst.height(), false);
            gpu.return_scene(recording.scene);
            res
        })();
        match ok {
            Ok(()) => {
                dst.changed();
                true
            }
            Err(error) => {
                notes::failure(&format!("a downsampled blur step failed: {error}"));
                false
            }
        }
    }

    /// Executes the 2x bilinear downsample chain + final small-sigma Gaussian blur on an exact-size
    /// target texture so clamp-to-edge never samples transparent pool padding.
    #[allow(clippy::too_many_arguments)]
    fn run_downsampled_blur(
        gpu: &Rc<Gpu>,
        engine: &crate::device::ProGpuEngine,
        #[cfg(target_os = "emscripten")] format: crate::device::TargetFormat,
        mut cur_tex: Rc<GpuTexture>,
        area: Area,
        sigma_x: f32,
        sigma_y: f32,
        downsample: u32,
        init_scale: u32,
        mut cur_w: u32,
        mut cur_h: u32,
    ) -> (Rc<GpuTexture>, u32, u32) {
        let mut cur_scale = init_scale;
        while cur_scale.saturating_mul(2) < downsample {
            let next_w = cur_w.div_ceil(2).max(1);
            let next_h = cur_h.div_ceil(2).max(1);
            #[cfg(target_os = "emscripten")]
            let next_tex = gpu.pooled_texture_with_format(next_w, next_h, format);
            #[cfg(not(target_os = "emscripten"))]
            let next_tex = gpu.pooled_texture(next_w, next_h);
            if !Self::render_blur_pyramid_step(gpu, engine, &cur_tex, cur_w, cur_h, &next_tex, next_w, next_h, None) {
                return (cur_tex, cur_w, cur_h);
            }
            cur_tex = next_tex;
            cur_w = next_w;
            cur_h = next_h;
            cur_scale *= 2;
        }
        let (raw_w, raw_h) = if cur_scale < downsample {
            (cur_w.div_ceil(2).max(1), cur_h.div_ceil(2).max(1))
        } else {
            (cur_w, cur_h)
        };
        // Round final dimensions up to 16-px buckets (clamped to cur_w/cur_h so bilinear downsampling
        // never reads 32-px pool padding) so animating blur regions reuse both final_tex and
        // ProGPU.Native's internal GaussianBlur ping-pong textures across frames.
        let final_w = (raw_w.div_ceil(16) * 16).min(cur_w).max(1);
        let final_h = (raw_h.div_ceil(16) * 16).min(cur_h).max(1);
        #[cfg(target_os = "emscripten")]
        let final_tex = gpu.texture_of_size_with_format(final_w, final_h, format);
        #[cfg(not(target_os = "emscripten"))]
        let final_tex = gpu.texture_of_size(final_w, final_h);
        let eff_sx = final_w as f32 / area.width.max(1) as f32;
        let eff_sy = final_h as f32 / area.height.max(1) as f32;
        let blur_sx = (sigma_x * eff_sx).clamp(0.01, 42.5);
        let blur_sy = (sigma_y * eff_sy).clamp(0.01, 42.5);
        if Self::render_blur_pyramid_step(
            gpu,
            engine,
            &cur_tex,
            cur_w,
            cur_h,
            &final_tex,
            final_w,
            final_h,
            Some((blur_sx, blur_sy)),
        ) {
            (final_tex, final_w, final_h)
        } else {
            (cur_tex, cur_w, cur_h)
        }
    }

    /// Pushes an effect whose content is drawn through `pass` over `bounds`: a frame, a hidden
    /// layer for an area off the target, or (without layer effects) a plain layer that draws the
    /// content unchanged, noted once.
    fn push_frame(&mut self, bounds: Option<Rect>, pass: FramePass) {
        self.mark_has_effects();
        if !self.has_layer_effects() {
            notes::note_once("layer-effects", "effects that need the layer effects of the engine are drawn unchanged without a device");
            self.push_scene_layer(bounds, 1.0, PROGPU_NATIVE_BLEND_SRC_OVER);
            self.effects.push(EffectEntry::Layer);
            return;
        }
        match self.effect_area(bounds) {
            Some((area, to_local)) => self.enter_frame(pass, area, to_local),
            None => {
                self.push_scene_layer(None, 0.0, PROGPU_NATIVE_BLEND_SRC_OVER);
                self.effects.push(EffectEntry::Layer);
            }
        }
    }

    /// Pops the innermost effect: a layer, or a frame whose content is drawn through its pass.
    fn pop_effect_entry(&mut self) {
        if self.effects.is_empty() && !self.perspectives.is_empty() {
            let saved_logical = self.perspectives.last().map(|p| p.requested_logical);
            self.leave_perspective();
            self.pop_effect_entry();
            if let Some(logical) = saved_logical {
                self.set_transform_with_perspective(logical);
            }
            return;
        }
        match self.effects.pop() {
            Some(EffectEntry::Layer) => self.pop_scene_layer(),
            Some(EffectEntry::Frame(mut frame)) => {
                let content = self.leave_frame(&mut frame);
                self.finish_frame(*frame, content);
            }
            None => {}
        }
    }

    /// Draws the content of a frame through its pass (the content unchanged when the pass
    /// failed, which is logged).
    fn finish_frame(&mut self, frame: EffectFrame, content: Option<Rc<GpuTexture>>) {
        let Some(gpu) = self.gpu.clone() else { return };
        let area = frame.area;
        if let FramePass::DownsampledBlur {
            sigma_x,
            sigma_y,
            downsample,
            init_scale,
            scaled_width,
            scaled_height,
        } = frame.pass
        {
            let Some(content) = content else { return };
            #[cfg(target_os = "emscripten")]
            let blur_engine = gpu.engine_for_format(self.target_format).cloned();
            #[cfg(not(target_os = "emscripten"))]
            let blur_engine = gpu.offscreen().cloned();
            if let Some(engine) = blur_engine {
                let (final_tex, final_w, final_h) = Self::run_downsampled_blur(
                    &gpu,
                    &engine,
                    #[cfg(target_os = "emscripten")]
                    self.target_format,
                    content,
                    area,
                    sigma_x,
                    sigma_y,
                    downsample,
                    init_scale,
                    scaled_width,
                    scaled_height,
                );
                self.draw_scaled_effect_texture(final_tex, final_w, final_h, area, true);
            } else {
                self.draw_scaled_effect_texture(content, scaled_width, scaled_height, area, true);
            }
            return;
        }
        let Some(effects) = gpu.effects().cloned() else { return };
        let (width, height) = (area.width, area.height);
        let pixel_to_drawing = frame.to_local;
        if let FramePass::PixelOperation { operation, result } = frame.pass {
            // The last source joins the result; one source alone is the result.
            let result = match (result, content) {
                (Some(result), Some(source)) => {
                    let output = gpu.pooled_texture(width, height);
                    if effects.composite(&output, &result, &source, (width, height), &operation, &pixel_to_drawing) { Some(output) } else { Some(result) }
                }
                (result, source) => result.or(source),
            };
            if let Some(result) = result {
                self.draw_effect_texture(result, area);
            }
            return;
        }
        let Some(content) = content else { return };
        let output = gpu.pooled_texture(width, height);
        let drawn = match &frame.pass {
            FramePass::ColorMatrix { matrix, alpha_mode } => effects.color_matrix(&output, &content, width, height, matrix, *alpha_mode),
            FramePass::Convolution(convolution) => effects.convolution(&output, &content, width, height, convolution),
            FramePass::Multiply { factors, bounds } => {
                let (samples_x, samples_y) = (factors.size.width.max(1) as u32, factors.size.height.max(1) as u32);
                let usable = factors.rgba.len() >= samples_x as usize * samples_y as usize * 4 && bounds.width > 0.0 && bounds.height > 0.0;
                if usable {
                    let texture = gpu.texture_of_size(samples_x, samples_y);
                    texture.write(&factors.rgba[..samples_x as usize * samples_y as usize * 4]);
                    // A pixel of the area to the unit square of the factors, stretched over the bounds.
                    let pixel_to_unit = pixel_to_drawing
                        * Matrix::create_translation(-bounds.x, -bounds.y)
                        * Matrix::create_scale(1.0 / bounds.width, 1.0 / bounds.height);
                    effects.factor_multiply(&output, &content, &texture, width, height, factors.scale, &pixel_to_unit)
                } else {
                    // Factors whose pixels do not fill their size change nothing (`factor_at`).
                    false
                }
            }
            FramePass::LightingMultiply(lighting) => {
                effects.lighting(&output, Some(&content), width, height, (0, 0), &pixel_to_drawing, lighting, LIGHT_MAP_MAX_SCALE as f32)
            }
            FramePass::Shader { effect, origin, size, scale } => effects.shader(&gpu, &output, &content, width, height, effect, *origin, *size, *scale),
            FramePass::PixelOperation { .. } | FramePass::DownsampledBlur { .. } => unreachable!("handled above"),
        };
        self.draw_effect_texture(if drawn { output } else { content }, area);
    }

    /// The group effect chain of a blur or a drop shadow under the current transform: the radius
    /// and the offset of the effect are in the coordinates of the drawing, the engine's in device
    /// pixels. None for an effect that changes nothing.
    fn group_effect(&mut self, effect: &dyn IEffect) -> Option<u32> {
        // ProGPU's finite physical kernel contract caps Gaussian/drop-shadow sigma at 128/3 px
        // (~42.6667) per effect node; stay safely inside the limit to avoid rounding rejections.
        const MAX_GAUSSIAN_SIGMA: f32 = 42.5;
        const MAX_CHAIN: usize = PROGPU_NATIVE_MAX_GROUP_EFFECTS as usize;

        let transform = self.current.transform;
        let scale_x = transform.m11.hypot(transform.m12);
        let scale_y = transform.m21.hypot(transform.m22);
        // SAFETY: an all-zero record is a valid start (the reserved fields stay zero).
        let mut native: progpu_native_group_effect = unsafe { std::mem::zeroed() };
        native.struct_size = std::mem::size_of::<progpu_native_group_effect>() as u32;
        native.revision = 1;
        if let Some(blur) = effect.as_blur_effect() {
            let sigma = blur_radius_to_sigma(blur.radius());
            let (sigma_x, sigma_y) = ((sigma as f64 * scale_x) as f32, (sigma as f64 * scale_y) as f32);
            if blur.radius() <= 0.0
                || !sigma_x.is_finite()
                || !sigma_y.is_finite()
                || sigma_x <= 0.01
                || sigma_y <= 0.01
            {
                return None;
            }
            native.kind = PROGPU_NATIVE_GROUP_EFFECT_GAUSSIAN_BLUR;
            let max_sigma = sigma_x.max(sigma_y);
            if max_sigma <= MAX_GAUSSIAN_SIGMA {
                native.sigma_x = sigma_x;
                native.sigma_y = sigma_y;
                let result = self.scene().add_effect_chain(&[native], 1);
                return self.record(result);
            }
            // Cascading N identical Gaussian passes produces variance N * sigma_pass^2 = sigma^2,
            // matching large blurs (such as WinUI AcrylicBrush sigma=30 DIPs -> 60 px on 2x DPI)
            // exactly while keeping every pass within the finite physical kernel contract.
            let ratio = max_sigma / MAX_GAUSSIAN_SIGMA;
            let passes = ((ratio * ratio).ceil() as usize).clamp(1, MAX_CHAIN);
            let inv_sqrt = 1.0 / (passes as f32).sqrt();
            native.sigma_x = (sigma_x * inv_sqrt).clamp(0.0, MAX_GAUSSIAN_SIGMA);
            native.sigma_y = (sigma_y * inv_sqrt).clamp(0.0, MAX_GAUSSIAN_SIGMA);
            let chain = [native; MAX_CHAIN];
            let result = self.scene().add_effect_chain(&chain[..passes], 1);
            return self.record(result);
        } else {
            let drop = effect.as_drop_shadow_effect()?;
            let sigma = if drop.blur_radius() > 0.0 { blur_radius_to_sigma(drop.blur_radius()) as f64 } else { 0.0 };
            let sanitize_sigma = |value: f64| {
                let s = value as f32;
                if s.is_finite() && s > 0.0 { s.min(MAX_GAUSSIAN_SIGMA) } else { 0.0 }
            };
            let sanitize_offset = |value: f64| {
                let v = value as f32;
                if v.is_finite() { v } else { 0.0 }
            };
            // The offset is a vector of the drawing: the linear part of the transform moves it.
            let (dx, dy) = (drop.offset_x(), drop.offset_y());
            let color = drop.color();
            // The engine takes the colour of the shadow as linear RGB, not premultiplied.
            let linear = |channel: u8| {
                let value = channel as f64 / 255.0;
                (if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }) as f32
            };
            native.kind = PROGPU_NATIVE_GROUP_EFFECT_DROP_SHADOW;
            native.sigma_x = sanitize_sigma(sigma * scale_x);
            native.sigma_y = sanitize_sigma(sigma * scale_y);
            native.offset_x = sanitize_offset(dx * transform.m11 + dy * transform.m21);
            native.offset_y = sanitize_offset(dx * transform.m12 + dy * transform.m22);
            native.color_r = linear(color.r);
            native.color_g = linear(color.g);
            native.color_b = linear(color.b);
            native.color_a = ((color.a as f64 / 255.0) * drop.opacity()).clamp(0.0, 1.0) as f32;
        }
        let result = self.scene().add_effect_chain(&[native], 1);
        self.record(result)
    }

    /// Pushes a layer with the group effect chain `effect` over `clip_rect`.
    ///
    /// Active parent clips and masks are moved onto the layer's composite output (via
    /// `PROGPU_NATIVE_SCENE_LAYER_COMPOSITE_STATE` and `mask_resource_index`) while the recording
    /// clip inside the layer is expanded to the layer's own bounds, matching Skia's `saveLayer`
    /// filter-bounds semantics (needed for `EffectBorderMode::Hard` blurs such as `AcrylicBrush`).
    fn push_effect_layer(&mut self, clip_rect: Option<Rect>, effect: u32) {
        self.mark_compositing_layers_isolated();
        self.mark_has_effects();
        let target = clip_rect.map(|bounds| transform_bounds(bounds, &self.current.transform));
        let saved_clip = self.current.clip_rect;
        let saved_mask = self.current.mask;
        let saved_analytic = std::mem::take(&mut self.analytic);
        let saved_region = self.clip_region.take();

        // Materialize any pending analytic clip mask before moving it onto the layer.
        self.analytic = saved_analytic.clone();
        let mut mask_resource_index = if self.current.mask == PENDING_ANALYTIC_MASK {
            self.resolve_analytic_mask().unwrap_or(NO_INDEX)
        } else {
            self.current.mask
        };
        let resolved_saved_mask = self.current.mask;

        let mut composite_clip = saved_clip;
        let mut extra_region_mask = NO_INDEX;
        if let Some(ref rects) = saved_region {
            let probe = composite_clip
                .or(target)
                .unwrap_or_else(|| Rect::new(0.0, 0.0, self.viewport.width as f64, self.viewport.height as f64));
            self.clip_region = Some(rects.clone());
            match self.region_hits(probe) {
                RegionHits::Empty => {
                    composite_clip = Some(Rect::new(0.0, 0.0, 0.0, 0.0));
                }
                RegionHits::Single(r) => {
                    composite_clip = Some(match composite_clip {
                        Some(b) => intersect(b, r),
                        None => r,
                    });
                }
                RegionHits::Many(hits) => {
                    let region_mask = self.region_vector_mask(&hits).or_else(|| self.region_vector_mask(rects));
                    if let Some(mask) = region_mask {
                        if mask_resource_index == NO_INDEX {
                            mask_resource_index = mask;
                        } else {
                            // A rounded/vector clip mask is already active on the effect layer;
                            // apply the disjoint dirty-region clip on an enclosing wrapper layer
                            // so neither mask is dropped.
                            extra_region_mask = mask;
                        }
                    }
                }
            }
            self.clip_region = None;
        }

        let mut flags = if target.is_some() { PROGPU_NATIVE_SCENE_LAYER_BOUNDS } else { 0 };
        let mut reserved0 = 0u32;
        if let Some(clip) = composite_clip {
            let clip = Rect::new(clip.x, clip.y, clip.width.max(0.0), clip.height.max(0.0));
            if clip.x.is_finite() && clip.y.is_finite() && clip.width.is_finite() && clip.height.is_finite() {
                let mut state = SceneBuilder::identity_state();
                state.flags = PROGPU_NATIVE_SCENE_STATE_CLIP_RECT;
                state.clip_rect = image_rect(clip);
                state.opacity = 1.0;
                let added = self.scene_raw().add_state(&state);
                if let Some(state_index) = self.record(added) {
                    flags |= PROGPU_NATIVE_SCENE_LAYER_COMPOSITE_STATE;
                    reserved0 = state_index;
                }
            }
        }

        let region_wrapper = extra_region_mask != NO_INDEX;
        if region_wrapper {
            let wrapper = progpu_native_scene_layer {
                struct_size: std::mem::size_of::<progpu_native_scene_layer>() as u32,
                flags,
                bounds: target.map(image_rect).unwrap_or(progpu_native_image_rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 }),
                opacity: 1.0,
                blend_mode: PROGPU_NATIVE_BLEND_SRC_OVER,
                mask_resource_index: extra_region_mask,
                effect_resource_index: NO_INDEX,
                content_revision: 0,
                composite_revision: 0,
                reserved0,
                reserved1: 0,
            };
            let result = self.scene().push_layer(&wrapper);
            self.record(result);
        }

        let inner_flags = if region_wrapper {
            if target.is_some() { PROGPU_NATIVE_SCENE_LAYER_BOUNDS } else { 0 }
        } else {
            flags
        };
        let layer = progpu_native_scene_layer {
            struct_size: std::mem::size_of::<progpu_native_scene_layer>() as u32,
            flags: inner_flags,
            bounds: target.map(image_rect).unwrap_or(progpu_native_image_rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 }),
            opacity: 1.0,
            blend_mode: PROGPU_NATIVE_BLEND_SRC_OVER,
            mask_resource_index,
            effect_resource_index: effect,
            content_revision: 0,
            composite_revision: 0,
            reserved0: if region_wrapper { 0 } else { reserved0 },
            reserved1: 0,
        };
        let result = self.scene().push_layer(&layer);
        self.record(result);

        // Inside the effect layer, record content over the full effect bounds (or unclipped if
        // unbounded) so blurs can read halo pixels outside the parent clip before compositing.
        self.current.clip_rect = target;
        self.current.mask = NO_INDEX;
        self.analytic.clear();
        self.clip_region = None;
        self.changed();

        self.layers.push(LayerEntry::EffectLayer {
            clip_rect: saved_clip,
            mask: if saved_mask == PENDING_ANALYTIC_MASK { resolved_saved_mask } else { saved_mask },
            analytic: saved_analytic,
            clip_region: saved_region,
            region_wrapper,
        });
    }

    /// The area of a shader effect over `clip_rect` (the whole target without it), its part the
    /// frame records, and the scale of the device pixels: what the uniform convention gives the
    /// program (`layer_size`, `layer_scale`, the origin of the pass). None for an empty area.
    fn shader_area(&self, clip_rect: Option<Rect>) -> Option<([f32; 2], [f32; 2], f32)> {
        let transform = self.current.transform;
        let scale = ((transform.m11.hypot(transform.m12) + transform.m21.hypot(transform.m22)) / 2.0) as f32;
        let whole = match clip_rect {
            Some(clip_rect) => transform_bounds(clip_rect, &transform),
            None => Rect::new(0.0, 0.0, self.viewport.width as f64, self.viewport.height as f64),
        };
        let (left, top) = (whole.x.floor(), whole.y.floor());
        let (right, bottom) = ((whole.x + whole.width).ceil(), (whole.y + whole.height).ceil());
        let finite = [left, top, right, bottom].iter().all(|value| value.is_finite());
        if !finite || right - left < 1.0 || bottom - top < 1.0 || !(scale > 0.0 && scale.is_finite()) {
            return None;
        }
        let (area, _) = self.effect_area(clip_rect)?;
        Some(([(area.x as f64 - left) as f32, (area.y as f64 - top) as f32], [(right - left) as f32, (bottom - top) as f32], scale))
    }
}

impl IDrawingContextImplWithEffects for ProGpuDrawingContext {
    /// Blurs and drop shadows are the group effects of a layer; the luminance mask is a colour
    /// matrix pass; a shader effect is its program, run by the layer effects of the engine. A
    /// custom effect without a factory here is drawn unchanged, as on Skia.
    fn push_effect(&mut self, clip_rect: Option<Rect>, effect: &dyn IEffect) {
        self.mark_compositing_layers_isolated();
        if effect.as_any().is::<ImmutableLuminanceToAlphaEffect>() {
            // The luminance of the premultiplied colour as the alpha, black.
            let matrix = ColorMatrix::luminance_to_alpha();
            self.push_frame(clip_rect, FramePass::ColorMatrix { matrix, alpha_mode: ColorMatrixAlphaMode::Straight });
            return;
        }
        if let Some(custom) = effect.as_custom_effect() {
            if custom.has_shader() && self.has_layer_effects() {
                match self.shader_area(clip_rect) {
                    Some((origin, size, scale)) => {
                        self.push_frame(clip_rect, FramePass::Shader { effect: custom.clone(), origin, size, scale });
                    }
                    None => {
                        self.push_scene_layer(None, 0.0, PROGPU_NATIVE_BLEND_SRC_OVER);
                        self.effects.push(EffectEntry::Layer);
                    }
                }
                return;
            }
            if !custom.has_shader() {
                custom.report_unhandled("ProGPU");
            }
        }
        if let Some(blur) = effect.as_blur_effect() {
            let radius = blur.radius();
            #[cfg(target_os = "emscripten")]
            let has_blur_engine = self.gpu.as_ref().is_some_and(|g| g.engine_for_format(self.target_format).is_some());
            #[cfg(not(target_os = "emscripten"))]
            let has_blur_engine = self.gpu.as_ref().is_some_and(|g| g.offscreen().is_some());
            if radius > 0.0 && self.viewport != UNKNOWN_VIEWPORT && has_blur_engine {
                let sigma = blur_radius_to_sigma(radius);
                let transform = self.current.transform;
                let sigma_x = (sigma as f64 * transform.m11.hypot(transform.m12)) as f32;
                let sigma_y = (sigma as f64 * transform.m21.hypot(transform.m22)) as f32;
                let min_sigma = sigma_x.min(sigma_y);
                let max_sigma = sigma_x.max(sigma_y);
                if sigma_x.is_finite() && sigma_y.is_finite() && min_sigma > 6.0 && max_sigma > 6.0 {
                    match self.blur_area(clip_rect, sigma_x, sigma_y) {
                        Some(area) => {
                            let mut downsample = 1u32;
                            while downsample < 32
                                && (min_sigma / (downsample * 2) as f32) >= 3.0
                                && area.width / (downsample * 2) >= 4
                                && area.height / (downsample * 2) >= 4
                            {
                                downsample *= 2;
                            }
                            if downsample >= 2 {
                                #[cfg(not(target_os = "emscripten"))]
                    {
                        self.has_effects = true;
                    }
                                let init_scale = 2u32;
                                let scaled_width = area.width.div_ceil(init_scale).max(1);
                                let scaled_height = area.height.div_ceil(init_scale).max(1);
                                self.enter_scaled_frame(
                                    FramePass::DownsampledBlur {
                                        sigma_x,
                                        sigma_y,
                                        downsample,
                                        init_scale,
                                        scaled_width,
                                        scaled_height,
                                    },
                                    area,
                                    scaled_width,
                                    scaled_height,
                                );
                                return;
                            }
                        }
                        None => {
                            self.push_scene_layer(None, 0.0, PROGPU_NATIVE_BLEND_SRC_OVER);
                            self.effects.push(EffectEntry::Layer);
                            return;
                        }
                    }
                }
            }
        }
        match self.group_effect(effect) {
            Some(chain) => self.push_effect_layer(clip_rect, chain),
            None => self.push_scene_layer(clip_rect, 1.0, PROGPU_NATIVE_BLEND_SRC_OVER),
        }
        self.effects.push(EffectEntry::Layer);
    }

    fn pop_effect(&mut self) {
        self.pop_effect_entry();
    }
}

impl IDrawingContextImplWithLayerEffects for ProGpuDrawingContext {
    /// A layer of the scene composed with the blend mode.
    fn push_blend_layer(&mut self, bounds: Rect, mode: BitmapBlendingMode) {
        self.push_scene_layer(Some(bounds), 1.0, native_blend(mode));
        self.effects.push(EffectEntry::Layer);
    }

    fn pop_blend_layer(&mut self) {
        self.pop_effect_entry();
    }

    fn push_color_matrix_layer(&mut self, bounds: Rect, matrix: &ColorMatrix, alpha_mode: ColorMatrixAlphaMode) {
        self.push_frame(Some(bounds), FramePass::ColorMatrix { matrix: *matrix, alpha_mode });
    }

    fn pop_color_matrix_layer(&mut self) {
        self.pop_effect_entry();
    }

    fn push_multiply_layer(&mut self, bounds: Rect, factors: &MultiplyLayerFactors) {
        self.push_frame(Some(bounds), FramePass::Multiply { factors: factors.clone(), bounds });
    }

    fn pop_multiply_layer(&mut self) {
        self.pop_effect_entry();
    }

    fn push_convolve_matrix_layer(&mut self, bounds: Rect, convolution: &ConvolveMatrix) {
        self.push_frame(Some(bounds), FramePass::Convolution(*convolution));
    }

    fn pop_convolve_matrix_layer(&mut self) {
        self.pop_effect_entry();
    }

    /// Up to the eight point and spot lights the engine's lighting pass evaluates; with more the
    /// compositor's light map draws them.
    fn evaluates_lighting(&mut self, lighting: &LightingParameters) -> bool {
        lighting.lights.len() <= LightingParameters::MAX_LIGHTS && self.has_layer_effects()
    }

    /// The engine's lighting pass fills the device pixels of `rect` with the light, drawn under
    /// a clip of the rectangle.
    fn draw_lighting(&mut self, rect: Rect, lighting: &LightingParameters) -> bool {
        if !self.evaluates_lighting(lighting) {
            return false;
        }
        let (Some(gpu), Some((area, to_local))) = (self.gpu.clone(), self.effect_area(Some(rect))) else {
            // Nothing of the rectangle is on the target.
            return true;
        };
        let Some(effects) = gpu.effects().cloned() else { return false };
        let output = gpu.pooled_texture(area.width, area.height);
        if !effects.lighting(&output, None, area.width, area.height, (0, 0), &to_local, lighting, 1.0) {
            return false;
        }
        self.push_clip(rect);
        self.draw_effect_texture(output, area);
        self.pop_clip();
        true
    }

    fn push_lighting_multiply_layer(&mut self, bounds: Rect, lighting: &LightingParameters) -> bool {
        if !self.evaluates_lighting(lighting) {
            return false;
        }
        self.push_frame(Some(bounds), FramePass::LightingMultiply(lighting.clone()));
        true
    }

    /// Each source is recorded into a frame of its own and combined into what the sources before
    /// it made by the engine's composite pass.
    fn push_pixel_operation(&mut self, bounds: Rect, operation: &PixelOperation) -> bool {
        if let PixelOperation::Blend { noise_grid, .. } = operation {
            if noise_grid.width <= 0.0 || noise_grid.height <= 0.0 {
                return false;
            }
        }
        if !self.has_layer_effects() {
            return false;
        }
        self.push_frame(Some(bounds), FramePass::PixelOperation { operation: *operation, result: None });
        true
    }

    fn next_pixel_operation_source(&mut self) {
        // A hidden operation (a layer) has nothing to combine: its sources show nothing.
        if !matches!(self.effects.last(), Some(EffectEntry::Frame(_))) {
            return;
        }
        let Some(EffectEntry::Frame(mut frame)) = self.effects.pop() else { return };
        let content = self.leave_frame(&mut frame);
        let frame = *frame;
        let (area, to_local) = (frame.area, frame.to_local);
        let FramePass::PixelOperation { operation, result } = frame.pass else {
            // Not a pixel operation: drawn as it is, and the next source is drawn apart.
            self.finish_frame(frame, content);
            return;
        };
        let result = match (result, content) {
            (Some(result), Some(source)) => match (self.gpu.clone(), self.gpu.as_ref().and_then(|gpu| gpu.effects().cloned())) {
                (Some(gpu), Some(effects)) => {
                    let output = gpu.pooled_texture(area.width, area.height);
                    if effects.composite(&output, &result, &source, (area.width, area.height), &operation, &to_local) { Some(output) } else { Some(result) }
                }
                _ => Some(result),
            },
            (result, source) => result.or(source),
        };
        self.enter_frame(FramePass::PixelOperation { operation, result }, area, to_local);
    }

    fn pop_pixel_operation(&mut self) {
        self.pop_effect_entry();
    }
}

fn composed_acrylic_color(top: Color, bottom: Color) -> Color {
    let stored = |color: Color| {
        let alpha = f32::from(color.a) / 255.0;
        [f32::from(color.r) * alpha, f32::from(color.g) * alpha, f32::from(color.b) * alpha, alpha]
    };
    let (upper, lower) = (stored(top), stored(bottom));
    let through = 1.0 - upper[3];
    let alpha = upper[3] + lower[3] * through;
    if alpha <= 0.0 {
        return Color::from_argb(0, 0, 0, 0);
    }
    let channel = |index: usize| ((upper[index] + lower[index] * through) / alpha).round() as u8;
    Color::from_argb((alpha * 255.0).round() as u8, channel(0), channel(1), channel(2))
}

impl IDrawingContextImplWithScene3D for ProGpuDrawingContext {
    /// Renders a 3D scene (`Viewport3D`) on the WebGPU device into a GPU texture (`scene3d.rs`)
    /// and composites it as a sampled image under the current transform, clips, and layers.
    fn draw_scene_3d(&mut self, frame: &Scene3DFrame) -> bool {
        let bounds = frame.bounds;
        if bounds.width <= 0.0 || bounds.height <= 0.0 {
            return true;
        }
        let Some(gpu) = self.gpu.clone() else { return false };
        self.refuse_fragment();
        self.mark_compositing_layers_isolated();
        self.mark_has_effects();
        let m = self.current.transform;
        let (size, scale) = ferroui_render3d::scene_pixel_size(bounds, (m.m11, m.m12), (m.m21, m.m22));
        let antialiased = self.render_options.last().is_none_or(|options| options.edge_mode != EdgeMode::Aliased);
        let whole = self.transform();
        let corner = (
            bounds.x * whole.m11 + bounds.y * whole.m21 + whole.m31,
            bounds.x * whole.m12 + bounds.y * whole.m22 + whole.m32,
        );
        let origin = (corner.0.round() as i32, corner.1.round() as i32);
        let Some(drawn) = gpu.scenes_3d().scene_texture(&gpu, &frame.scene, size, scale, antialiased, origin) else {
            return false;
        };
        let Some(image) = self.sampled_texture(&drawn.texture, false) else { return false };
        let source = Rect::new(0.0, 0.0, f64::from(drawn.size.0), f64::from(drawn.size.1));
        let draw = progpu_native_scene_image_draw {
            struct_size: std::mem::size_of::<progpu_native_scene_image_draw>() as u32,
            flags: PROGPU_NATIVE_SCENE_IMAGE_SOURCE_PREMULTIPLIED,
            image_width: image.width,
            image_height: image.height,
            row_bytes: image.row_bytes,
            sampling: PROGPU_NATIVE_IMAGE_SAMPLING_LINEAR,
            source_rect: image_rect(source),
            destination_rect: image_rect(bounds),
            transform: identity(),
            opacity: 1.0,
            max_anisotropy: 1,
        };
        let device_bounds = transform_bounds(bounds, &self.current.transform);
        let Some(state) = self.state() else { return false };
        let result = self.scene().draw_image(image.index, &draw, image_rect(device_bounds), state);
        self.record(result).is_some()
    }
}

impl IDrawingContextWithAcrylicLikeSupport for ProGpuDrawingContext {
    /// Renders an Acrylic-like surface on the GPU: executes through the unified WinUI Acrylic
    /// WGSL effect graph when a live backdrop snapshot and GPU engine are available (excluding
    /// `Digger`, which clears through to the OS backdrop), falling back cleanly to the tinted
    /// material fill + cached material noise tile otherwise.
    fn draw_rectangle_with_material(&mut self, material: &dyn IExperimentalAcrylicMaterial, rect: RoundedRect) {
        if rect.rect.width <= 0.0 || rect.rect.height <= 0.0 {
            return;
        }
        self.refuse_fragment();

        if material.background_source() != AcrylicBackgroundSource::Digger {
            let device_bounds = transform_bounds(rect.rect, &self.current.transform);
            if !self.clipped_out(device_bounds) {
                if let (Some(gpu), Some(backdrop)) =
                    (self.gpu.clone(), self.capture_backdrop_snapshot(device_bounds))
                {
                    if let Some(engine) = gpu.offscreen().cloned() {
                        let (sx, sy) = (
                            self.current.transform.m11.hypot(self.current.transform.m12),
                            self.current.transform.m21.hypot(self.current.transform.m22),
                        );
                        let scale = (sx.min(sy) as f32).max(1e-4);
                        let width = backdrop.width();
                        let height = backdrop.height();
                        let params = crate::effect_graph::AcrylicEffectParams {
                            blur_iterations: 2,
                            use_fallback: false,
                            target_format: WgslPixelFormat::Rgba8Unorm,
                            tint_color: material.tint_color(),
                            luminosity_color: material.material_color(),
                            fallback_color: material.fallback_color(),
                            noise_color: Color::from_argb(0xFF, 0xFF, 0xFF, 0xFF),
                            corner_radii: [
                                rect.radii_top_left.x as f32 * scale,
                                rect.radii_top_right.x as f32 * scale,
                                rect.radii_bottom_right.x as f32 * scale,
                                rect.radii_bottom_left.x as f32 * scale,
                            ],
                            blur_radius: 30.0 * scale,
                            tint_opacity: material.tint_opacity().clamp(0.0, 1.0) as f32,
                            luminosity_opacity: f32::from(material.material_color().a) / 255.0,
                            material_opacity: 1.0,
                            noise_opacity: 0.0225,
                            saturation: 1.25,
                            noise_origin: [device_bounds.x as f32, device_bounds.y as f32],
                        };
                        let output = gpu.texture_of_size(width, height);
                        let executed = gpu.effect_graphs().borrow_mut().execute_acrylic(
                            &engine,
                            &params,
                            width,
                            height,
                            backdrop.view(),
                            output.view(),
                        );
                        drop(backdrop);
                        if executed.is_ok() {
                            output.changed();
                            self.composite_effect_graph_output(output, rect.rect, 1.0);
                            return;
                        }
                    }
                }
            }
        }

        let tint = composed_acrylic_color(material.tint_color(), material.material_color());
        if material.background_source() == AcrylicBackgroundSource::Digger {
            self.push_clip_rounded(rect);
            self.clear(tint);
            self.pop_clip();
        } else {
            let brush = ImmutableSolidColorBrush::new(tint);
            self.draw_rectangle(Some(&brush), None, rect, &BoxShadows::default());
        }
        let Some(gpu) = self.gpu.clone() else { return };
        let Some(effects) = gpu.effects().cloned() else { return };
        let Some(noise) = effects.noise_tile(&gpu) else { return };
        self.push_clip_rounded(rect);
        if let Some(image) = self.sampled_texture(&noise, false) {
            let (address_u, address_v) = address_modes(TileMode::Tile);
            let area = rect.rect;
            let side = f64::from(crate::effects::NOISE_TILE_SIDE);
            let (start_x, start_y) = (positive_start(area.x, side), positive_start(area.y, side));
            let source = Rect::new(start_x, start_y, area.width, area.height);
            let draw = progpu_native_scene_image_draw {
                struct_size: std::mem::size_of::<progpu_native_scene_image_draw>() as u32,
                flags: PROGPU_NATIVE_SCENE_IMAGE_SOURCE_PREMULTIPLIED
                    | (address_u << PROGPU_NATIVE_SCENE_IMAGE_ADDRESS_U_SHIFT)
                    | (address_v << PROGPU_NATIVE_SCENE_IMAGE_ADDRESS_V_SHIFT)
                    | PROGPU_NATIVE_SCENE_IMAGE_EXTENDED_SOURCE_RECT,
                image_width: image.width,
                image_height: image.height,
                row_bytes: image.row_bytes,
                sampling: PROGPU_NATIVE_IMAGE_SAMPLING_NEAREST,
                source_rect: image_rect(source),
                destination_rect: image_rect(area),
                transform: identity(),
                opacity: 1.0,
                max_anisotropy: 1,
            };
            let bounds = transform_bounds(area, &self.current.transform);
            if let Some(state) = self.state() {
                let result = self.scene().draw_image(image.index, &draw, image_rect(bounds), state);
                self.record(result);
            }
        }
        self.pop_clip();
    }
}

impl ProGpuDrawingContext {
    /// Resolves an input `IBitmapImpl` to a cached standalone exact-size `GpuTexture` suitable for
    /// `[0, 1]` UV sampling inside a WGSL effect graph pass (never returning a padded shelf-atlas
    /// page with non-zero offset, and caching `ProGpuBitmap` uploads by `(bitmap_id, version)`).
    fn resolve_effect_graph_bitmap_texture(gpu: &Rc<Gpu>, source: &dyn IBitmapImpl) -> Option<Rc<GpuTexture>> {
        let any = source.as_any();
        if let Some(layer) = any.downcast_ref::<ProGpuLayer>() {
            let texture = layer.texture()?;
            return Rc::ptr_eq(gpu.device(), texture.device()).then(|| texture.clone());
        }
        if let Some(frame) = any.downcast_ref::<crate::shared_frame::ProGpuSharedFrameBitmap>() {
            return frame.texture(gpu);
        }
        if let Some(bitmap) = any.downcast_ref::<ProGpuBitmap>() {
            let size = bitmap.pixel_size();
            if size.width <= 0 || size.height <= 0 {
                return None;
            }
            let (width, height) = (size.width as u32, size.height as u32);
            let format = bitmap.pixel_format();
            let row_bytes = bitmap.row_bytes();
            let tight_row = (width as usize) * 4;
            let bgra = format == PixelFormat::BGRA8888;
            let tex = gpu.cached_effect_graph_bitmap_texture(
                bitmap.id(),
                bitmap.version(),
                width,
                height,
                bgra,
                |upload| match format {
                    PixelFormat::RGB565 => {
                        let rgba = bitmap.with_pixels_for_upload(|pixels| {
                            crate::bitmap::rgb565_to_rgba8888(
                                pixels,
                                width as usize,
                                height as usize,
                                row_bytes,
                            )
                        });
                        upload(&rgba);
                    }
                    _ if row_bytes == tight_row => {
                        bitmap.with_pixels_for_upload(upload);
                    }
                    _ => {
                        let tight = bitmap.with_pixels_for_upload(|pixels| {
                            let mut out = vec![0u8; tight_row * height as usize];
                            for y in 0..height as usize {
                                let src_row = &pixels[y * row_bytes..y * row_bytes + tight_row];
                                out[y * tight_row..(y + 1) * tight_row].copy_from_slice(src_row);
                            }
                            out
                        });
                        upload(&tight);
                    }
                },
            );
            bitmap.note_gpu_uploaded();
            return Some(tex);
        }
        None
    }

    fn allocate_effect_graph_output_texture(
        gpu: &Rc<Gpu>,
        width: u32,
        height: u32,
        format: WgslPixelFormat,
    ) -> Rc<GpuTexture> {
        let wgpu_format = match format {
            WgslPixelFormat::Rgba8Unorm => progpu_native_sys::webgpu::WGPUTextureFormat_RGBA8Unorm,
            WgslPixelFormat::Bgra8Unorm => progpu_native_sys::webgpu::WGPUTextureFormat_BGRA8Unorm,
            WgslPixelFormat::Rgba16Float => progpu_native_sys::webgpu::WGPUTextureFormat_RGBA16Float,
        };
        gpu.texture_of_size_with_wgpu_format(width, height, wgpu_format)
    }

    fn composite_effect_graph_output(&mut self, output: Rc<GpuTexture>, dest_rect: Rect, opacity: f32) {
        self.refuse_fragment();
        #[cfg(not(target_os = "emscripten"))]
        {
            self.has_effects = true;
        }
        let bounds = transform_bounds(dest_rect, &self.current.transform);
        if self.clipped_out(bounds) {
            return;
        }
        let Some(image) = self.sampled_texture(&output, false) else {
            return;
        };
        let draw = progpu_native_scene_image_draw {
            struct_size: std::mem::size_of::<progpu_native_scene_image_draw>() as u32,
            flags: PROGPU_NATIVE_SCENE_IMAGE_SOURCE_PREMULTIPLIED,
            image_width: image.tex_width,
            image_height: image.tex_height,
            row_bytes: image.row_bytes,
            sampling: PROGPU_NATIVE_IMAGE_SAMPLING_LINEAR,
            source_rect: image_rect(Rect::new(0.0, 0.0, image.width as f64, image.height as f64)),
            destination_rect: image_rect(dest_rect),
            transform: identity(),
            opacity: opacity.clamp(0.0, 1.0),
            max_anisotropy: 1,
        };
        let region_clip = if self.clip_region.is_some() {
            match self.region_hits(bounds) {
                RegionHits::Empty => return,
                RegionHits::Single(r) => Some(r),
                RegionHits::Many(hits) => {
                    self.with_region_slices(hits, |ctx| {
                        if let Some(state) = ctx.state_for_bounds(bounds) {
                            let result = ctx.scene().draw_image(image.index, &draw, image_rect(bounds), state);
                            ctx.record(result);
                        }
                    });
                    return;
                }
            }
        } else {
            None
        };
        if let Some(state) = self.state_for_bounds_with_clip(bounds, region_clip) {
            let result = self.scene().draw_image(image.index, &draw, image_rect(bounds), state);
            self.record(result);
        }
    }
}

impl IDrawingContextImplWithEffectGraph for ProGpuDrawingContext {
    fn supports_compiled_effect_graph(&self, compiled: &CompiledWgslEffectGraph) -> bool {
        self.gpu.is_some() && !compiled.passes.is_empty()
    }

    fn draw_compiled_effect_graph(
        &mut self,
        bounds: Rect,
        compiled: &CompiledWgslEffectGraph,
        pass_uniform_overrides: &[&[f32]],
        child_bitmaps: &[&dyn IBitmapImpl],
        opacity: f64,
    ) -> bool {
        use ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::WgslPassInput;
        use progpu_native_sys::webgpu::WGPUTextureView;

        if !self.supports_compiled_effect_graph(compiled) {
            return false;
        }
        if !bounds.width.is_finite()
            || !bounds.height.is_finite()
            || bounds.width <= 0.0
            || bounds.height <= 0.0
            || !opacity.is_finite()
            || opacity <= 0.0
        {
            return true;
        }
        // Inflate capture and output bounds by `compiled.total_halo_pixels` so spatial blurs,
        // drop shadows, and glows are not hard-clipped at `bounds`.
        let (sx, sy) = (
            self.current.transform.m11.hypot(self.current.transform.m12).max(1e-4),
            self.current.transform.m21.hypot(self.current.transform.m22).max(1e-4),
        );
        let halo_px = f64::from(compiled.total_halo_pixels.min(256));
        let inflated_bounds = if halo_px > 0.0 {
            let dx = halo_px / sx;
            let dy = halo_px / sy;
            Rect::new(
                bounds.x - dx,
                bounds.y - dy,
                bounds.width + 2.0 * dx,
                bounds.height + 2.0 * dy,
            )
        } else {
            bounds
        };
        let device_bounds = transform_bounds(inflated_bounds, &self.current.transform);
        if self.clipped_out(device_bounds) {
            return true;
        }
        let width = (device_bounds.width.ceil().max(1.0) as u32).min(4096);
        let height = (device_bounds.height.ceil().max(1.0) as u32).min(4096);
        let Some(gpu) = self.gpu.clone() else {
            return false;
        };
        let Some(engine) = gpu.offscreen().cloned() else {
            return false;
        };

        let mut uses_content = false;
        let mut uses_backdrop = false;
        let mut uses_planar_luma = false;
        let mut uses_planar_chroma = false;
        let mut uses_child_image = false;
        for pass in &compiled.passes {
            for binding in &pass.inputs {
                match binding.input {
                    WgslPassInput::Content => uses_content = true,
                    WgslPassInput::Backdrop => uses_backdrop = true,
                    WgslPassInput::PlanarLuma => uses_planar_luma = true,
                    WgslPassInput::PlanarChroma => uses_planar_chroma = true,
                    WgslPassInput::ChildImage(_) => uses_child_image = true,
                    WgslPassInput::IntermediateSlot(_) => {}
                }
            }
        }

        // If the graph reads planar YUV directly and the first bitmap is a zero-copy planar
        // `ProGpuSharedFrameBitmap`, bind its primary luma and secondary chroma planes directly.
        let mut direct_planar_binding = None;
        let mut bitmap_start = 0usize;
        if (uses_planar_luma || uses_planar_chroma) && !child_bitmaps.is_empty() {
            if let Some(frame) = child_bitmaps[0]
                .as_any()
                .downcast_ref::<crate::shared_frame::ProGpuSharedFrameBitmap>()
            {
                if let Some(direct) = frame.direct_external_binding() {
                    if direct.is_direct_planar_yuv {
                        direct_planar_binding = Some(direct);
                        bitmap_start = 1;
                    }
                }
            }
        }

        let mut resolved_textures = Vec::with_capacity(child_bitmaps.len().saturating_sub(bitmap_start));
        for &bitmap in &child_bitmaps[bitmap_start..] {
            let Some(tex) = Self::resolve_effect_graph_bitmap_texture(&gpu, bitmap) else {
                return false;
            };
            resolved_textures.push(tex);
        }

        let captured_backdrop = if uses_backdrop {
            self.capture_backdrop_snapshot(device_bounds)
        } else {
            None
        };

        let views: Vec<WGPUTextureView> = resolved_textures.iter().map(|t| t.view()).collect();
        let mut cursor = 0usize;
        let (planar_luma_view, planar_chroma_view) = if let Some(direct) = &direct_planar_binding {
            (
                uses_planar_luma.then_some(direct.primary_view),
                if uses_planar_chroma { direct.chroma_view } else { None },
            )
        } else {
            let luma = if uses_planar_luma {
                let v = views.get(cursor).copied();
                if v.is_some() {
                    cursor += 1;
                }
                v
            } else {
                None
            };
            let chroma = if uses_planar_chroma {
                let v = views.get(cursor).copied();
                if v.is_some() {
                    cursor += 1;
                }
                v
            } else {
                None
            };
            (luma, chroma)
        };
        let content_view = if uses_content {
            let v = views.get(cursor).copied();
            if v.is_some() {
                cursor += 1;
            }
            v
        } else {
            None
        };
        let backdrop_view = if uses_backdrop {
            if let Some(ref bd) = captured_backdrop {
                Some(bd.view())
            } else if !uses_child_image {
                let v = views.get(cursor).copied();
                if v.is_some() {
                    cursor += 1;
                }
                v
            } else {
                None
            }
        } else {
            None
        };
        let child_views: &[WGPUTextureView] = if uses_child_image && cursor < views.len() {
            &views[cursor..]
        } else {
            &[]
        };

        let output =
            Self::allocate_effect_graph_output_texture(&gpu, width, height, compiled.output_format);
        let executed = gpu.effect_graphs().borrow_mut().execute_compiled_with_planar(
            &engine,
            compiled,
            pass_uniform_overrides,
            width,
            height,
            content_view,
            backdrop_view,
            planar_luma_view,
            planar_chroma_view,
            output.view(),
            child_views,
        );
        // Keep input, backdrop, and planar textures alive until after GPU work is submitted.
        drop(resolved_textures);
        drop(captured_backdrop);
        drop(direct_planar_binding);
        if executed.is_err() {
            return false;
        }
        output.changed();
        self.composite_effect_graph_output(output, inflated_bounds, opacity.clamp(0.0, 1.0) as f32);
        true
    }

    fn draw_liquid_glass(&mut self, bounds: RoundedRect, material: &LiquidGlassMaterial) -> bool {
        if !bounds.rect.width.is_finite()
            || !bounds.rect.height.is_finite()
            || bounds.rect.width <= 0.0
            || bounds.rect.height <= 0.0
            || !material.opacity.is_finite()
            || material.opacity <= 0.0
        {
            return true;
        }
        let device_bounds = transform_bounds(bounds.rect, &self.current.transform);
        if self.clipped_out(device_bounds) {
            return true;
        }

        if material.uses_opaque_fallback() {
            let fallback_rrect = if material.shape == LiquidGlassShape::Capsule {
                let r = bounds.rect.width.min(bounds.rect.height) * 0.5;
                RoundedRect::from_radius(bounds.rect, r)
            } else if bounds.is_rounded() {
                bounds
            } else if material.corner_radii.iter().any(|&r| r > 0.0) {
                let c = material.corner_radii;
                RoundedRect::new(
                    bounds.rect,
                    Vector::new(f64::from(c[0]), f64::from(c[0])),
                    Vector::new(f64::from(c[1]), f64::from(c[1])),
                    Vector::new(f64::from(c[2]), f64::from(c[2])),
                    Vector::new(f64::from(c[3]), f64::from(c[3])),
                )
            } else {
                bounds
            };
            let fill = ImmutableSolidColorBrush::with_opacity(
                material.fallback_color,
                f64::from(material.opacity.clamp(0.0, 1.0)),
            );
            let border_pen = if material.increase_contrast {
                let border_color = if material.dark_mode {
                    Color::from_argb(0xCC, 0xFF, 0xFF, 0xFF)
                } else {
                    Color::from_argb(0xCC, 0x1C, 0x1C, 0x1E)
                };
                let brush = Rc::new(ImmutableSolidColorBrush::with_opacity(
                    border_color,
                    f64::from(material.opacity.clamp(0.0, 1.0)),
                ));
                Some(ferroui_rendering_contracts::media::immutable::ImmutablePen::new(
                    Some(brush),
                    1.0,
                    None,
                    ferroui_rendering_contracts::media::PenLineCap::Flat,
                    PenLineJoin::Miter,
                    10.0,
                ))
            } else {
                None
            };
            self.draw_rectangle(
                Some(&fill),
                border_pen.as_ref().map(|p| p as &dyn IPen),
                fallback_rrect,
                &BoxShadows::default(),
            );
            return true;
        }

        let Some(gpu) = self.gpu.clone() else {
            return false;
        };
        let Some(engine) = gpu.offscreen().cloned() else {
            return false;
        };
        // Capture live backdrop pixels underneath `device_bounds` before executing Liquid Glass.
        let backdrop = self.capture_backdrop_snapshot(device_bounds);
        let width = backdrop
            .as_ref()
            .map_or_else(|| (device_bounds.width.ceil().max(1.0) as u32).min(4096), |b| b.width());
        let height = backdrop
            .as_ref()
            .map_or_else(|| (device_bounds.height.ceil().max(1.0) as u32).min(4096), |b| b.height());

        // Honor explicit `bounds.is_rounded()` radii over preset defaults, and scale pixel-space
        // geometry/blur/rim/merge uniforms by the active HiDPI transform scale `(sx, sy)`.
        let (sx, sy) = (
            self.current.transform.m11.hypot(self.current.transform.m12),
            self.current.transform.m21.hypot(self.current.transform.m22),
        );
        let scale = (sx.min(sy) as f32).max(1e-4);
        let mut effective_material = material.clone();
        if material.shape == LiquidGlassShape::RoundedRect && bounds.is_rounded() {
            effective_material.corner_radii = [
                bounds.radii_top_left.x as f32,
                bounds.radii_top_right.x as f32,
                bounds.radii_bottom_right.x as f32,
                bounds.radii_bottom_left.x as f32,
            ];
        }
        for r in &mut effective_material.corner_radii {
            *r *= scale;
        }
        effective_material.blur_radius *= scale;
        effective_material.rim_thickness *= scale;
        effective_material.merge_smoothness *= scale;
        effective_material.secondary_corner_radius *= scale;

        let output = gpu.texture_of_size(width, height);
        let backdrop_view = backdrop
            .as_ref()
            .map_or(std::ptr::null_mut(), |tex| tex.view());
        let executed = gpu.effect_graphs().borrow_mut().execute_liquid_glass(
            &engine,
            &effective_material,
            WgslPixelFormat::Rgba8Unorm,
            width,
            height,
            backdrop_view,
            output.view(),
        );
        drop(backdrop);
        if executed.is_err() {
            return false;
        }
        output.changed();
        // `execute_liquid_glass` already applies `material.opacity` inside the WGSL shader; pass
        // `1.0` when compositing so opacity is applied once (never squared to `opacity^2`).
        self.composite_effect_graph_output(output, bounds.rect, 1.0);
        true
    }
}

#[cfg(test)]
mod snapped_scale_tests {
    use super::*;

    #[test]
    fn snapped_ui_scale_accepts_standard_quarter_steps_without_target_scaling() {
        for &scale in &[0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0] {
            assert!(is_snapped_ui_scale(scale, None), "standard scale {scale} should stay snapped");
        }
        for &scale in &[0.9, 1.1, 1.33, 1.8, 2.625, 2.8] {
            assert!(
                !is_snapped_ui_scale(scale, None),
                "arbitrary scale {scale} without matching target_scaling should stay Placement::Free"
            );
        }
    }

    #[test]
    fn snapped_ui_scale_accepts_fractional_browser_zoom_and_mobile_dpr_when_matching_target() {
        for &dpr in &[0.67, 0.8, 0.9, 1.1, 1.3333, 1.8, 2.2, 2.625, 2.75, 3.125] {
            assert!(
                is_snapped_ui_scale(dpr, Some(dpr)),
                "target DPR/zoom {dpr} must use crisp Placement::Snapped"
            );
            assert!(
                !is_snapped_ui_scale(dpr * 1.13, Some(dpr)),
                "continuous canvas zoom above target DPR {dpr} must keep Placement::Free"
            );
        }
        assert!(!is_snapped_ui_scale(7.0, Some(7.0)), "scales above 6x stay Placement::Free");
        assert!(!is_snapped_ui_scale(0.25, Some(0.25)), "scales below 0.5x stay Placement::Free");
    }

    #[test]
    fn create_layer_propagates_live_frame_target_scaling_to_layer_drawing_context() {
        let scaling = Rc::new(Cell::new(1.8));
        let mut root = ProGpuDrawingContext::new(SceneBuilder::new(), None)
            .with_frame_target_scaling(scaling.clone());
        assert_eq!(root.effective_target_scaling(), Some(1.8));

        let layer = root.create_layer(PixelSize::new(128, 64));
        let mut layer_ctx = layer.create_drawing_context();
        let progpu_ctx = layer_ctx
            .as_any_mut()
            .downcast_ref::<ProGpuDrawingContext>()
            .expect("ProGpuLayer creates ProGpuDrawingContext");
        assert_eq!(progpu_ctx.effective_target_scaling(), Some(1.8));

        // Live zoom update on the parent target updates subsequent frames on retained layers too.
        scaling.set(1.1);
        assert_eq!(progpu_ctx.effective_target_scaling(), Some(1.1));
    }

    #[test]
    fn push_clip_region_keeps_large_banded_pixel_region_on_fast_clip_region_path() {
        use ferroui_rendering_contracts::platform::LtrbPixelRect;

        let region = crate::region::ProGpuRegion::new();
        // 24 staggered overlapping rects expand into >32 canonical Y-X banded rects.
        for i in 0..24 {
            let x = i * 20;
            let y = i * 7;
            region.add_rect(LtrbPixelRect::new(x, y, x + 50, y + 30));
        }
        let expected_len = region.rects().len();
        assert!(expected_len > 32, "expected >32 Y-X bands, got {expected_len}");

        let mut ctx = ProGpuDrawingContext::new(SceneBuilder::new(), None)
            .with_viewport(PixelSize::new(1024, 1024));
        ctx.push_clip_region(&region);
        assert_eq!(ctx.current.mask, NO_INDEX, "must not fall back to vector_mask for canonical Y-X bands");
        assert_eq!(
            ctx.clip_region.as_ref().map(Vec::len),
            Some(expected_len),
            "canonical ProGpuRegion should populate fast clip_region directly"
        );
        ctx.pop_clip();
        assert!(ctx.clip_region.is_none());
    }
}

