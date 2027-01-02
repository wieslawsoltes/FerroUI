//! Retained visual-tree compositor engine backed by `ferroui-rendering-contracts`
//! (`PixelRegion`, `BoundsOrderIndex`, `UiPrimitiveBatch`, `IDrawingContextImpl`) and
//! `ferroui-render` (`Renderer`, `OffscreenTarget`, `Surface`).

use crate::abi::*;
use crate::renderer::{attach_platform_graphics, bitmap_mutation_epoch, HostBitmap, HostRenderer};
use crate::store::set_last_error;
use crate::windowing::HostWindow;
use ferroui_geometry::{
    LtrbPixelRect, Matrix, PixelRect, PixelSize, Point, Rect, RelativePoint, RelativeScalar,
    RelativeUnit, RoundedRect, Vector,
};
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_graphics_contracts::platform::{INativePlatformHandleSurface, IPlatformGraphics, IPlatformHandle};
use ferroui_graphics_contracts::{Color, PixelFormat};
use ferroui_render::{OffscreenTarget, Renderer, Surface};
use ferroui_rendering_contracts::media::effects::{ImmutableBlurEffect, ImmutableDropShadowEffect};
use ferroui_rendering_contracts::media::imaging::{Bitmap, BitmapBlendingMode};
use ferroui_rendering_contracts::media::immutable::{
    ImmutableDashStyle, ImmutableGradientStop, ImmutableImageBrush, ImmutableLinearGradientBrush,
    ImmutablePen, ImmutableRadialGradientBrush, ImmutableSolidColorBrush,
};
use ferroui_rendering_contracts::media::text_formatting::GlyphInfo;
use ferroui_rendering_contracts::media::{
    AlignmentX, AlignmentY, BoxShadow, BoxShadows, GradientSpreadMethod, IBrush, IImmutableBrush,
    IPen, PenLineCap, PenLineJoin, Stretch, TileMode,
};
use ferroui_rendering_contracts::platform::MovedPixels;
use ferroui_rendering_contracts::{
    BoundsOrderIndex, IDrawingContextImpl, IDrawingContextLayerImpl, IDrawingFragment, IGeometryImpl,
    IGlyphRunImpl, PixelRegion, UiPrimitiveBatch, UiQuad,
};
use raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, AppKitDisplayHandle, AppKitWindowHandle,
    RawDisplayHandle, RawWindowHandle, UiKitDisplayHandle, UiKitWindowHandle, WaylandDisplayHandle,
    WaylandWindowHandle, WebDisplayHandle, WebWindowHandle, Win32WindowHandle, WindowsDisplayHandle,
    XcbDisplayHandle, XcbWindowHandle, XlibDisplayHandle, XlibWindowHandle,
};
use rustc_hash::{FxHashMap, FxHashSet, FxHasher};
use smallvec::SmallVec;
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::ffi::c_void;
use std::hash::Hasher;
use std::num::{NonZeroIsize, NonZeroU32};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Instant;

// ============================================================================
// Compositor Configuration
// ============================================================================

#[derive(Clone)]
pub struct HostCompositor {
    #[allow(dead_code)]
    pub renderer_handle: FerroHostHandle,
    pub renderer: Renderer,
    pub enable_dirty_rects: bool,
    pub enable_occlusion: bool,
    pub force_full_redraw: bool,
    pub max_dirty_rects: usize,
}

impl HostCompositor {
    pub fn new(
        renderer_handle: FerroHostHandle,
        renderer: Renderer,
        cfg: Option<&FerroHostCompositorConfig>,
    ) -> Self {
        ferroui_compositor::ensure_compositor_hooks();
        let flags = cfg.map(|c| c.flags).unwrap_or(0);
        let max_dirty = cfg.map(|c| c.max_dirty_rects as usize).unwrap_or(0);
        Self {
            renderer_handle,
            renderer,
            enable_dirty_rects: (flags & FERRO_HOST_COMPOSITOR_FLAG_DISABLE_DIRTY_RECTS) == 0,
            enable_occlusion: (flags & FERRO_HOST_COMPOSITOR_FLAG_DISABLE_OCCLUSION) == 0,
            force_full_redraw: (flags & FERRO_HOST_COMPOSITOR_FLAG_FORCE_FULL_REDRAW) != 0,
            max_dirty_rects: if max_dirty == 0 { 64 } else { max_dirty },
        }
    }
}

// ============================================================================
// Retained Draw Commands, DisplayLists & Visual Tree Nodes
// ============================================================================

/// Immutable, reusable retained draw-list resource with lazy per-backend compiled GPU fragment.
pub struct HostDisplayListData {
    pub cmds: Vec<DrawCmd>,
    pub cached_fragment: RefCell<Option<(u64, Rc<dyn IDrawingFragment>)>>,
}

#[derive(Clone)]
pub struct HostDisplayList {
    pub inner: Rc<HostDisplayListData>,
}

impl HostDisplayList {
    pub fn new(cmds: Vec<DrawCmd>) -> Self {
        Self {
            inner: Rc::new(HostDisplayListData {
                cmds,
                cached_fragment: RefCell::new(None),
            }),
        }
    }
}

#[derive(Clone)]
pub struct LinearGradientRectData {
    pub rect: Rect,
    pub rx: f32,
    pub ry: f32,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub stops: Vec<ImmutableGradientStop>,
}

#[derive(Clone)]
pub struct RadialGradientRectData {
    pub rect: Rect,
    pub rx: f32,
    pub ry: f32,
    pub cx: f32,
    pub cy: f32,
    pub ox: f32,
    pub oy: f32,
    pub grad_rx: f32,
    pub grad_ry: f32,
    pub spread: GradientSpreadMethod,
    pub stops: Vec<ImmutableGradientStop>,
}

#[derive(Clone)]
pub struct GradientGeometryData {
    pub geometry: Arc<dyn IGeometryImpl>,
    pub is_radial: bool,
    pub spread: GradientSpreadMethod,
    pub p0: f32,
    pub p1: f32,
    pub p2: f32,
    pub p3: f32,
    pub p4: f32,
    pub p5: f32,
    pub stops: Vec<ImmutableGradientStop>,
}

#[derive(Clone)]
pub struct StrokeGeometryExtData {
    pub geometry: Arc<dyn IGeometryImpl>,
    pub color: Color,
    pub width: f32,
    pub cap: PenLineCap,
    pub join: PenLineJoin,
    pub miter_limit: f32,
    pub dash_offset: f32,
    pub dashes: Vec<f64>,
}

#[derive(Clone)]
pub struct RoundedRectExtData {
    pub rect: Rect,
    pub tl: f32,
    pub tr: f32,
    pub br: f32,
    pub bl: f32,
    pub fill: Option<Color>,
    pub stroke_color: Option<Color>,
    pub stroke_width: f32,
    pub cap: PenLineCap,
    pub join: PenLineJoin,
    pub miter_limit: f32,
    pub dash_offset: f32,
    pub dashes: Vec<f64>,
}

#[derive(Clone)]
pub struct OpacityMaskGradientData {
    pub bounds: Rect,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub spread: GradientSpreadMethod,
    pub stops: Vec<ImmutableGradientStop>,
}

#[derive(Clone)]
pub enum DrawCmd {
    Clear {
        color: Color,
    },
    Rect {
        rect: Rect,
        rx: f32,
        ry: f32,
        fill: Option<Color>,
        stroke: Option<(Color, f32)>,
    },
    Ellipse {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        fill: Option<Color>,
        stroke: Option<(Color, f32)>,
    },
    Line {
        p1: Point,
        p2: Point,
        stroke: Color,
        width: f32,
        cap: PenLineCap,
    },
    Geometry {
        geometry: Arc<dyn IGeometryImpl>,
        fill: Option<Color>,
        stroke: Option<(Color, f32)>,
    },
    Bitmap {
        bitmap: HostBitmap,
        src: Rect,
        dst: Rect,
        opacity: f32,
    },
    TextUtf8 {
        x: f32,
        y: f32,
        max_w: f32,
        font_size: f32,
        color: Color,
        weight: u32,
        slant: u32,
        family: Option<Arc<str>>,
        text: Arc<str>,
    },
    GlyphRun {
        glyph_run: Arc<dyn IGlyphRunImpl>,
        x: f32,
        y: f32,
        color: Color,
    },
    LinearGradientRect(Box<LinearGradientRectData>),
    RadialGradientRect(Box<RadialGradientRectData>),
    GradientGeometry(Box<GradientGeometryData>),
    StrokeGeometryExt(Box<StrokeGeometryExtData>),
    RoundedRectExt(Box<RoundedRectExtData>),
    UiQuads {
        quads: Vec<UiQuad>,
    },
    DisplayList {
        list: HostDisplayList,
        tx: f32,
        ty: f32,
        opacity: f32,
    },
    PushClipRect {
        rect: Rect,
        rx: f32,
        ry: f32,
    },
    PushClipGeometry {
        geometry: Arc<dyn IGeometryImpl>,
    },
    PushTransform {
        matrix: Matrix,
    },
    PushOpacity {
        opacity: f32,
    },
    PushBlendMode {
        mode: BitmapBlendingMode,
    },
    PushOpacityMaskGradient(Box<OpacityMaskGradientData>),
    PushOpacityMaskBitmap {
        bitmap: HostBitmap,
        bounds: Rect,
        opacity: f32,
    },
    Pop {
        count: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisualKind {
    Container,
    DrawList,
    SolidColor,
    Layer,
}

impl VisualKind {
    pub fn from_u32(v: u32) -> Self {
        match v {
            FERRO_HOST_VISUAL_DRAW_LIST => Self::DrawList,
            FERRO_HOST_VISUAL_SOLID_COLOR => Self::SolidColor,
            FERRO_HOST_VISUAL_LAYER => Self::Layer,
            _ => Self::Container,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct VisualDropShadow {
    pub dx: f32,
    pub dy: f32,
    pub blur: f32,
    pub color: Color,
}

pub struct VisualNode {
    pub id: u32,
    pub kind: VisualKind,
    pub parent: Option<u32>,
    /// `(child_id, z_index)` stably ordered by `z_index`.
    pub children: SmallVec<[(u32, i32); 4]>,
    pub bounds: Rect,
    pub transform: Matrix,
    pub opacity: f32,
    pub visible: bool,
    pub hit_test_visible: bool,
    pub user_tag: u64,
    pub clip_rect: Option<(Rect, f32, f32)>,
    pub clip_geometry: Option<Arc<dyn IGeometryImpl>>,
    pub solid_color: Color,
    pub blur_radius: f32,
    pub drop_shadow: Option<VisualDropShadow>,
    pub draw_list: Vec<DrawCmd>,
    /// Optional shared retained `HostDisplayList` bound via `OP_VISUAL_SET_DISPLAY_LIST`.
    pub display_list: Option<HostDisplayList>,
    /// Physical pixel bounds covered on the previous rendered frame.
    pub last_world_bounds: Option<PixelRect>,
    /// Cached world transform computed on the last traversal.
    pub cached_world_transform: Matrix,
    pub content_dirty: bool,
}

impl VisualNode {
    pub fn new(id: u32, kind: VisualKind) -> Self {
        Self {
            id,
            kind,
            parent: None,
            children: SmallVec::new(),
            bounds: Rect::new(0.0, 0.0, 0.0, 0.0),
            transform: Matrix::IDENTITY,
            opacity: 1.0,
            visible: true,
            hit_test_visible: true,
            user_tag: 0,
            clip_rect: None,
            clip_geometry: None,
            solid_color: Color::from_argb(0, 0, 0, 0),
            blur_radius: 0.0,
            drop_shadow: None,
            draw_list: Vec::new(),
            display_list: None,
            last_world_bounds: None,
            cached_world_transform: Matrix::IDENTITY,
            content_dirty: true,
        }
    }

    #[inline]
    fn local_to_parent_matrix(&self) -> Matrix {
        let t = Matrix::create_translation(self.bounds.x, self.bounds.y);
        if self.transform.is_identity() {
            t
        } else {
            self.transform * t
        }
    }

    fn local_content_bounds(&self) -> Rect {
        let mut r = Rect::new(0.0, 0.0, self.bounds.width.max(0.0), self.bounds.height.max(0.0));
        if let Some((clip, _, _)) = self.clip_rect {
            if r.width <= 0.0 || r.height <= 0.0 {
                r = clip;
            } else {
                r = r.intersect(clip);
            }
        }
        if self.blur_radius > 0.0 {
            let pad = (self.blur_radius as f64) * 3.0;
            r = r.inflate(pad);
        }
        if let Some(sh) = self.drop_shadow {
            let bs = BoxShadow {
                offset_x: sh.dx as f64,
                offset_y: sh.dy as f64,
                blur: sh.blur as f64,
                spread: 0.0,
                color: sh.color,
                is_inset: false,
            };
            r = r.union(bs.transform_bounds(r));
        }
        r
    }
}

// ============================================================================
// Declarative Animations (Scalar + Analytical Spring)
// ============================================================================

#[derive(Clone, Debug)]
enum AnimKind {
    Scalar {
        from: f32,
        to: f32,
        duration_sec: f64,
        easing: u32,
    },
    Spring {
        from: f32,
        to: f32,
        initial_velocity: f32,
        stiffness: f32,
        damping: f32,
        mass: f32,
    },
}

#[derive(Clone, Debug)]
struct ActiveAnimation {
    visual_id: u32,
    property_id: u32,
    start_time: Option<f64>,
    kind: AnimKind,
}

impl ActiveAnimation {
    /// Evaluates `(value, finished)` at `timestamp_sec`.
    fn evaluate(&mut self, timestamp_sec: f64) -> (f32, bool) {
        let start = *self.start_time.get_or_insert(timestamp_sec);
        let elapsed = (timestamp_sec - start).max(0.0);

        match self.kind {
            AnimKind::Scalar { from, to, duration_sec, easing } => {
                if duration_sec <= 0.0 || elapsed >= duration_sec {
                    return (to, true);
                }
                let t = (elapsed / duration_sec).clamp(0.0, 1.0);
                let e = eval_easing(easing, t);
                let val = from as f64 + (to as f64 - from as f64) * e;
                (val as f32, false)
            }
            AnimKind::Spring {
                from,
                to,
                initial_velocity,
                stiffness,
                damping,
                mass,
            } => {
                let m = (mass as f64).max(1e-4);
                let k = (stiffness as f64).max(1e-4);
                let c = (damping as f64).max(0.0);
                let x0 = (from - to) as f64;
                let v0 = initial_velocity as f64;

                let omega0 = (k / m).sqrt();
                let zeta = c / (2.0 * (k * m).sqrt());
                let t = elapsed;

                let (disp, vel) = if zeta < 1.0 - 1e-6 {
                    // Underdamped
                    let omega_d = omega0 * (1.0 - zeta * zeta).sqrt();
                    let decay = (-zeta * omega0 * t).exp();
                    let a = x0;
                    let b = (v0 + zeta * omega0 * x0) / omega_d;
                    let cos_t = (omega_d * t).cos();
                    let sin_t = (omega_d * t).sin();
                    let x = decay * (a * cos_t + b * sin_t);
                    let v = decay
                        * ((-zeta * omega0 * a + omega_d * b) * cos_t
                            + (-zeta * omega0 * b - omega_d * a) * sin_t);
                    (x, v)
                } else if (zeta - 1.0).abs() <= 1e-6 {
                    // Critically damped
                    let decay = (-omega0 * t).exp();
                    let a = x0;
                    let b = v0 + omega0 * x0;
                    let x = decay * (a + b * t);
                    let v = decay * (b - omega0 * (a + b * t));
                    (x, v)
                } else {
                    // Overdamped
                    let s = (zeta * zeta - 1.0).sqrt();
                    let r1 = -omega0 * (zeta - s);
                    let r2 = -omega0 * (zeta + s);
                    let c1 = (v0 - r2 * x0) / (r1 - r2);
                    let c2 = x0 - c1;
                    let e1 = (r1 * t).exp();
                    let e2 = (r2 * t).exp();
                    let x = c1 * e1 + c2 * e2;
                    let v = c1 * r1 * e1 + c2 * r2 * e2;
                    (x, v)
                };

                let settled = (disp.abs() < 1e-3 && vel.abs() < 1e-2) || t > 30.0;
                if settled {
                    (to, true)
                } else {
                    ((to as f64 + disp) as f32, false)
                }
            }
        }
    }
}

fn eval_easing(kind: u32, t: f64) -> f64 {
    match kind {
        FERRO_HOST_EASING_EASE_IN_QUAD => t * t,
        FERRO_HOST_EASING_EASE_OUT_QUAD => 1.0 - (1.0 - t) * (1.0 - t),
        FERRO_HOST_EASING_EASE_IN_OUT_QUAD => {
            if t < 0.5 {
                2.0 * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
            }
        }
        FERRO_HOST_EASING_EASE_IN_CUBIC => t * t * t,
        FERRO_HOST_EASING_EASE_OUT_CUBIC => 1.0 - (1.0 - t).powi(3),
        FERRO_HOST_EASING_EASE_IN_OUT_CUBIC => {
            if t < 0.5 {
                4.0 * t * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
            }
        }
        FERRO_HOST_EASING_EASE_OUT_EXPO => {
            if t >= 1.0 {
                1.0
            } else {
                1.0 - 2.0f64.powf(-10.0 * t)
            }
        }
        _ => t,
    }
}

// ============================================================================
// Render Target Backing (Window Surface or Offscreen Bitmap)
// ============================================================================

/// Maximum visual ID stored in direct-indexed dense tables before overflowing to hash maps.
const VISUAL_DENSE_LIMIT: usize = 131_072;

/// Hybrid direct-indexed visual table: O(1) array indexing for sequential visual IDs
/// `< VISUAL_DENSE_LIMIT`, with transparent `FxHashMap` overflow for arbitrary sparse IDs.
pub struct VisualTable {
    dense: Vec<Option<VisualNode>>,
    overflow: FxHashMap<u32, VisualNode>,
    len: usize,
}

impl Default for VisualTable {
    fn default() -> Self {
        Self::new()
    }
}

impl VisualTable {
    pub fn new() -> Self {
        Self {
            dense: Vec::new(),
            overflow: FxHashMap::default(),
            len: 0,
        }
    }

    #[allow(dead_code)]
    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[allow(dead_code)]
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn contains_key(&self, id: &u32) -> bool {
        let idx = *id as usize;
        if idx < VISUAL_DENSE_LIMIT {
            self.dense.get(idx).is_some_and(Option::is_some)
        } else {
            self.overflow.contains_key(id)
        }
    }

    #[inline]
    pub fn get(&self, id: &u32) -> Option<&VisualNode> {
        let idx = *id as usize;
        if idx < VISUAL_DENSE_LIMIT {
            self.dense.get(idx).and_then(Option::as_ref)
        } else {
            self.overflow.get(id)
        }
    }

    #[inline]
    pub fn get_mut(&mut self, id: &u32) -> Option<&mut VisualNode> {
        let idx = *id as usize;
        if idx < VISUAL_DENSE_LIMIT {
            self.dense.get_mut(idx).and_then(Option::as_mut)
        } else {
            self.overflow.get_mut(id)
        }
    }

    #[inline]
    pub fn insert(&mut self, id: u32, node: VisualNode) -> Option<VisualNode> {
        let idx = id as usize;
        if idx < VISUAL_DENSE_LIMIT {
            if idx >= self.dense.len() {
                self.dense.resize_with(idx + 1, || None);
            }
            let prev = self.dense[idx].replace(node);
            if prev.is_none() {
                self.len += 1;
            }
            prev
        } else {
            let prev = self.overflow.insert(id, node);
            if prev.is_none() {
                self.len += 1;
            }
            prev
        }
    }

    #[inline]
    pub fn remove(&mut self, id: &u32) -> Option<VisualNode> {
        let idx = *id as usize;
        if idx < VISUAL_DENSE_LIMIT {
            let prev = self.dense.get_mut(idx).and_then(Option::take);
            if prev.is_some() {
                self.len -= 1;
            }
            prev
        } else {
            let prev = self.overflow.remove(id);
            if prev.is_some() {
                self.len -= 1;
            }
            prev
        }
    }

    pub fn for_each(&self, mut f: impl FnMut(u32, &VisualNode)) {
        for (idx, slot) in self.dense.iter().enumerate() {
            if let Some(node) = slot {
                f(idx as u32, node);
            }
        }
        for (&id, node) in &self.overflow {
            f(id, node);
        }
    }
}

/// Generation-stamped O(1)-clear dense ID set with transparent `FxHashSet` overflow.
struct DenseIdSet {
    stamps: Vec<u32>,
    gen: u32,
    overflow: FxHashSet<u32>,
    count: usize,
}

impl Default for DenseIdSet {
    fn default() -> Self {
        Self::new()
    }
}

impl DenseIdSet {
    fn new() -> Self {
        Self {
            stamps: Vec::new(),
            gen: 1,
            overflow: FxHashSet::default(),
            count: 0,
        }
    }

    #[inline]
    fn clear(&mut self) {
        self.count = 0;
        if !self.overflow.is_empty() {
            self.overflow.clear();
        }
        self.gen = self.gen.wrapping_add(1);
        if self.gen == 0 {
            self.stamps.fill(0);
            self.gen = 1;
        }
    }

    #[inline]
    fn insert(&mut self, id: u32) -> bool {
        let idx = id as usize;
        if idx < VISUAL_DENSE_LIMIT {
            if idx >= self.stamps.len() {
                self.stamps.resize(idx + 1, 0);
            }
            if self.stamps[idx] == self.gen {
                return false;
            }
            self.stamps[idx] = self.gen;
            self.count += 1;
            true
        } else if self.overflow.insert(id) {
            self.count += 1;
            true
        } else {
            false
        }
    }

    #[inline]
    fn len(&self) -> usize {
        self.count
    }
}

/// Generation-stamped O(1)-clear dense `visual_id -> step_index` map with transparent overflow.
struct DenseStepIndex {
    stamps: Vec<u32>,
    values: Vec<u32>,
    gen: u32,
    overflow: FxHashMap<u32, usize>,
}

impl Default for DenseStepIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl DenseStepIndex {
    fn new() -> Self {
        Self {
            stamps: Vec::new(),
            values: Vec::new(),
            gen: 1,
            overflow: FxHashMap::default(),
        }
    }

    #[inline]
    fn clear(&mut self) {
        if !self.overflow.is_empty() {
            self.overflow.clear();
        }
        self.gen = self.gen.wrapping_add(1);
        if self.gen == 0 {
            self.stamps.fill(0);
            self.gen = 1;
        }
    }

    #[inline]
    fn insert(&mut self, id: u32, step_idx: usize) {
        let idx = id as usize;
        if idx < VISUAL_DENSE_LIMIT && step_idx <= u32::MAX as usize {
            if idx >= self.stamps.len() {
                self.stamps.resize(idx + 1, 0);
                self.values.resize(idx + 1, 0);
            }
            self.stamps[idx] = self.gen;
            self.values[idx] = step_idx as u32;
        } else {
            self.overflow.insert(id, step_idx);
        }
    }

    #[inline]
    fn get(&self, id: &u32) -> Option<usize> {
        let idx = *id as usize;
        if idx < VISUAL_DENSE_LIMIT {
            if self.stamps.get(idx).copied() == Some(self.gen) {
                Some(self.values[idx] as usize)
            } else {
                None
            }
        } else {
            self.overflow.get(id).copied()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct TextShapeCacheKey {
    family: Option<Arc<str>>,
    text: Arc<str>,
    font_size_bits: u32,
    weight: u32,
    slant: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct WrappedTextCacheKey {
    family: Option<Arc<str>>,
    text: Arc<str>,
    font_size_bits: u32,
    max_w_bits: u32,
    weight: u32,
    slant: u32,
}

/// Content-addressed entry for `OP_DRAW_POSITIONED_GLYPHS` normalized to `(0, 0)` origin so
/// `SkiaGraphite` (`SkTextBlob`) and `ProGPU` (`RunRaster`) reuse compiled GPU glyph runs across
/// dirty frames and translations without hash-collision risk.
struct PositionedGlyphRunEntry {
    font_handle: u64,
    em_bits: u64,
    flags: u32,
    glyph_count: u32,
    raw_bytes: Box<[u8]>,
    glyph_run: Arc<dyn IGlyphRunImpl>,
}

impl PositionedGlyphRunEntry {
    #[inline]
    fn matches(
        &self,
        font_handle: u64,
        em_bits: u64,
        flags: u32,
        glyph_count: u32,
        ids_bytes: &[u8],
        adv_bytes: &[u8],
        off_bytes: &[u8],
    ) -> bool {
        if self.font_handle != font_handle
            || self.em_bits != em_bits
            || self.flags != flags
            || self.glyph_count != glyph_count
        {
            return false;
        }
        let total = ids_bytes.len() + adv_bytes.len() + off_bytes.len();
        if self.raw_bytes.len() != total {
            return false;
        }
        let split1 = ids_bytes.len();
        let split2 = split1 + adv_bytes.len();
        &self.raw_bytes[..split1] == ids_bytes
            && &self.raw_bytes[split1..split2] == adv_bytes
            && &self.raw_bytes[split2..] == off_bytes
    }
}

#[inline]
pub(crate) fn hash_positioned_glyphs(
    font_handle: u64,
    em_bits: u64,
    flags: u32,
    glyph_count: u32,
    ids_bytes: &[u8],
    adv_bytes: &[u8],
    off_bytes: &[u8],
) -> u64 {
    let mut h = FxHasher::default();
    h.write_u64(font_handle);
    h.write_u64(em_bits);
    h.write_u32(flags);
    h.write_u32(glyph_count);
    h.write(ids_bytes);
    if !adv_bytes.is_empty() {
        h.write(adv_bytes);
    }
    if !off_bytes.is_empty() {
        h.write(off_bytes);
    }
    h.finish()
}

/// Two-generation bounded LRU-like text, positioned-glyph, & brush caches shared across decode and
/// replay passes (zero allocation on hits, zero sudden full-cache wipe cliffs).
#[derive(Default)]
pub(crate) struct ReplayCaches {
    single_cur: FxHashMap<TextShapeCacheKey, Arc<dyn IGlyphRunImpl>>,
    single_prev: FxHashMap<TextShapeCacheKey, Arc<dyn IGlyphRunImpl>>,
    wrapped_cur: FxHashMap<WrappedTextCacheKey, Arc<Vec<(f32, f32, Arc<dyn IGlyphRunImpl>)>>>,
    wrapped_prev: FxHashMap<WrappedTextCacheKey, Arc<Vec<(f32, f32, Arc<dyn IGlyphRunImpl>)>>>,
    positioned_cur: FxHashMap<u64, SmallVec<[PositionedGlyphRunEntry; 1]>>,
    positioned_prev: FxHashMap<u64, SmallVec<[PositionedGlyphRunEntry; 1]>>,
    positioned_cur_count: usize,
    solid_brushes: FxHashMap<u32, Rc<ImmutableSolidColorBrush>>,
}

impl ReplayCaches {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    #[inline]
    fn get_single(&mut self, key: &TextShapeCacheKey) -> Option<Arc<dyn IGlyphRunImpl>> {
        if let Some(run) = self.single_cur.get(key) {
            return Some(Arc::clone(run));
        }
        if let Some(run) = self.single_prev.get(key) {
            let cloned = Arc::clone(run);
            self.insert_single(key.clone(), Arc::clone(&cloned));
            return Some(cloned);
        }
        None
    }

    #[inline]
    fn insert_single(&mut self, key: TextShapeCacheKey, run: Arc<dyn IGlyphRunImpl>) {
        if self.single_cur.len() >= 8192 {
            std::mem::swap(&mut self.single_cur, &mut self.single_prev);
            self.single_cur.clear();
        }
        self.single_cur.insert(key, run);
    }

    #[inline]
    fn get_wrapped(
        &mut self,
        key: &WrappedTextCacheKey,
    ) -> Option<Arc<Vec<(f32, f32, Arc<dyn IGlyphRunImpl>)>>> {
        if let Some(lines) = self.wrapped_cur.get(key) {
            return Some(Arc::clone(lines));
        }
        if let Some(lines) = self.wrapped_prev.get(key) {
            let cloned = Arc::clone(lines);
            self.insert_wrapped(key.clone(), Arc::clone(&cloned));
            return Some(cloned);
        }
        None
    }

    #[inline]
    fn insert_wrapped(
        &mut self,
        key: WrappedTextCacheKey,
        lines: Arc<Vec<(f32, f32, Arc<dyn IGlyphRunImpl>)>>,
    ) {
        if self.wrapped_cur.len() >= 2048 {
            std::mem::swap(&mut self.wrapped_cur, &mut self.wrapped_prev);
            self.wrapped_cur.clear();
        }
        self.wrapped_cur.insert(key, lines);
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn get_positioned(
        &mut self,
        hash: u64,
        font_handle: u64,
        em_bits: u64,
        flags: u32,
        glyph_count: u32,
        ids_bytes: &[u8],
        adv_bytes: &[u8],
        off_bytes: &[u8],
    ) -> Option<Arc<dyn IGlyphRunImpl>> {
        if let Some(bucket) = self.positioned_cur.get(&hash) {
            for entry in bucket {
                if entry.matches(font_handle, em_bits, flags, glyph_count, ids_bytes, adv_bytes, off_bytes) {
                    return Some(Arc::clone(&entry.glyph_run));
                }
            }
        }
        let promoted = if let Some(bucket) = self.positioned_prev.get_mut(&hash) {
            let found_idx = bucket.iter().position(|entry| {
                entry.matches(font_handle, em_bits, flags, glyph_count, ids_bytes, adv_bytes, off_bytes)
            });
            found_idx.map(|i| bucket.swap_remove(i))
        } else {
            None
        };
        if let Some(entry) = promoted {
            let run = Arc::clone(&entry.glyph_run);
            self.insert_positioned_entry(hash, entry);
            return Some(run);
        }
        None
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn insert_positioned(
        &mut self,
        hash: u64,
        font_handle: u64,
        em_bits: u64,
        flags: u32,
        glyph_count: u32,
        ids_bytes: &[u8],
        adv_bytes: &[u8],
        off_bytes: &[u8],
        glyph_run: Arc<dyn IGlyphRunImpl>,
    ) {
        let total = ids_bytes.len() + adv_bytes.len() + off_bytes.len();
        let mut raw = Vec::with_capacity(total);
        raw.extend_from_slice(ids_bytes);
        raw.extend_from_slice(adv_bytes);
        raw.extend_from_slice(off_bytes);
        let entry = PositionedGlyphRunEntry {
            font_handle,
            em_bits,
            flags,
            glyph_count,
            raw_bytes: raw.into_boxed_slice(),
            glyph_run,
        };
        self.insert_positioned_entry(hash, entry);
    }

    #[inline]
    fn insert_positioned_entry(&mut self, hash: u64, entry: PositionedGlyphRunEntry) {
        if self.positioned_cur_count >= 8192 {
            std::mem::swap(&mut self.positioned_cur, &mut self.positioned_prev);
            self.positioned_cur.clear();
            self.positioned_cur_count = 0;
        }
        let bucket = self.positioned_cur.entry(hash).or_default();
        if let Some(existing) = bucket.iter_mut().find(|e| {
            e.font_handle == entry.font_handle
                && e.em_bits == entry.em_bits
                && e.flags == entry.flags
                && e.glyph_count == entry.glyph_count
                && e.raw_bytes == entry.raw_bytes
        }) {
            existing.glyph_run = entry.glyph_run;
        } else {
            bucket.push(entry);
            self.positioned_cur_count += 1;
        }
    }

    #[inline]
    fn solid_brush_concrete(&mut self, color: Color) -> Rc<ImmutableSolidColorBrush> {
        let key = ((color.r as u32) << 24)
            | ((color.g as u32) << 16)
            | ((color.b as u32) << 8)
            | (color.a as u32);
        if let Some(existing) = self.solid_brushes.get(&key) {
            return Rc::clone(existing);
        }
        if self.solid_brushes.len() >= 512 {
            self.solid_brushes.clear();
        }
        let created = Rc::new(ImmutableSolidColorBrush::new(color));
        self.solid_brushes.insert(key, Rc::clone(&created));
        created
    }

    #[inline]
    fn solid_immutable_brush(&mut self, color: Color) -> Rc<dyn IImmutableBrush> {
        self.solid_brush_concrete(color)
    }
}

/// Shared atomic dimensions for [`ExternalRawSurface`] so [`HostTarget::resize`] propagates
/// live metric updates to any renderer holding a cloned [`INativePlatformHandleSurface`] handle.
struct ExternalRawSurfaceMetrics {
    width: AtomicU32,
    height: AtomicU32,
    scale_bits: AtomicU32,
}

/// Externally hosted native surface adapter wrapping `FerroHostRawHandles` (Win32 HWND, X11 XID,
/// Wayland wl_surface, Android ANativeWindow*, AppKit NSView*, UIKit UIView*, CAMetalLayer*, WebCanvas)
/// as an `INativePlatformHandleSurface` for direct GPU target creation without an owned `HostWindow`.
struct ExternalRawSurface {
    handles: FerroHostRawHandles,
    metrics: Arc<ExternalRawSurfaceMetrics>,
}

impl ExternalRawSurface {
    fn new(handles: FerroHostRawHandles, width: u32, height: u32, scale: f32) -> Self {
        Self {
            handles,
            metrics: Arc::new(ExternalRawSurfaceMetrics {
                width: AtomicU32::new(width.max(1)),
                height: AtomicU32::new(height.max(1)),
                scale_bits: AtomicU32::new(scale.to_bits()),
            }),
        }
    }

    fn update_metrics(&self, width: u32, height: u32, scale: f32) {
        self.metrics.width.store(width.max(1), Ordering::Relaxed);
        self.metrics.height.store(height.max(1), Ordering::Relaxed);
        self.metrics.scale_bits.store(scale.to_bits(), Ordering::Relaxed);
    }
}

impl IPlatformHandle for ExternalRawSurface {
    fn handle(&self) -> isize {
        self.handles.window_ptr as usize as isize
    }

    fn handle_descriptor(&self) -> Option<&str> {
        match self.handles.window_kind {
            FERRO_HOST_RAW_WIN_WIN32 => Some("HWND"),
            FERRO_HOST_RAW_WIN_XLIB | FERRO_HOST_RAW_WIN_XCB => Some("XID"),
            FERRO_HOST_RAW_WIN_WAYLAND => Some("wl_surface"),
            FERRO_HOST_RAW_WIN_ANDROID_NDK => Some("SurfaceView"),
            FERRO_HOST_RAW_WIN_APPKIT => Some("NSView"),
            FERRO_HOST_RAW_WIN_UIKIT => Some("UIView"),
            FERRO_HOST_RAW_WIN_WEB_CANVAS | FERRO_HOST_RAW_WIN_WEB_SELECTOR => Some("WebCanvas"),
            FERRO_HOST_RAW_WIN_METAL_LAYER => Some("CAMetalLayer"),
            _ => None,
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn equals(&self, other: &dyn IPlatformHandle) -> bool {
        self.handle() == other.handle() && self.handle_descriptor() == other.handle_descriptor()
    }

    fn raw_window_handle(&self) -> Option<RawWindowHandle> {
        let ptr = self.handles.window_ptr as usize;
        match self.handles.window_kind {
            FERRO_HOST_RAW_WIN_WIN32 => {
                let hwnd = NonZeroIsize::new(ptr as isize)?;
                let mut h = Win32WindowHandle::new(hwnd);
                h.hinstance = NonZeroIsize::new(self.handles.extra_ptr as usize as isize);
                Some(RawWindowHandle::Win32(h))
            }
            FERRO_HOST_RAW_WIN_APPKIT => {
                let view = NonNull::new(ptr as *mut c_void)?;
                Some(RawWindowHandle::AppKit(AppKitWindowHandle::new(view)))
            }
            FERRO_HOST_RAW_WIN_UIKIT => {
                let view = NonNull::new(ptr as *mut c_void)?;
                let mut h = UiKitWindowHandle::new(view);
                h.ui_view_controller = NonNull::new(self.handles.extra_ptr as usize as *mut c_void);
                Some(RawWindowHandle::UiKit(h))
            }
            FERRO_HOST_RAW_WIN_WAYLAND => {
                let surface = NonNull::new(ptr as *mut c_void)?;
                Some(RawWindowHandle::Wayland(WaylandWindowHandle::new(surface)))
            }
            FERRO_HOST_RAW_WIN_XLIB => {
                let mut h = XlibWindowHandle::new(self.handles.window_ptr as _);
                h.visual_id = self.handles.extra_ptr as _;
                Some(RawWindowHandle::Xlib(h))
            }
            FERRO_HOST_RAW_WIN_XCB => {
                let win = NonZeroU32::new(self.handles.window_ptr as u32)?;
                let mut h = XcbWindowHandle::new(win);
                h.visual_id = NonZeroU32::new(self.handles.extra_ptr as u32);
                Some(RawWindowHandle::Xcb(h))
            }
            FERRO_HOST_RAW_WIN_METAL_LAYER => {
                // `window_ptr` holds CAMetalLayer* (exposed via `handle_descriptor() == "CAMetalLayer"`).
                // When callers supply the hosting UIView*/NSView* in `extra_ptr` (or fall back to
                // `window_ptr`), emit the matching Apple RawWindowHandle so wgpu/Metal/Skia surfaces
                // bind cleanly without dropping to software offscreen.
                let apple_ptr = if self.handles.extra_ptr != 0 {
                    self.handles.extra_ptr as usize
                } else {
                    ptr
                };
                let view = NonNull::new(apple_ptr as *mut c_void)?;
                match self.handles.display_kind {
                    FERRO_HOST_RAW_DISP_APPKIT => Some(RawWindowHandle::AppKit(AppKitWindowHandle::new(view))),
                    _ => Some(RawWindowHandle::UiKit(UiKitWindowHandle::new(view))),
                }
            }
            FERRO_HOST_RAW_WIN_ANDROID_NDK => {
                let win = NonNull::new(ptr as *mut c_void)?;
                Some(RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(win)))
            }
            FERRO_HOST_RAW_WIN_WEB_CANVAS | FERRO_HOST_RAW_WIN_WEB_SELECTOR => {
                Some(RawWindowHandle::Web(WebWindowHandle::new(self.handles.window_ptr as u32)))
            }
            _ => None,
        }
    }

    fn raw_display_handle(&self) -> Option<RawDisplayHandle> {
        let ptr = self.handles.display_ptr as usize;
        match self.handles.display_kind {
            FERRO_HOST_RAW_DISP_WINDOWS => Some(RawDisplayHandle::Windows(WindowsDisplayHandle::new())),
            FERRO_HOST_RAW_DISP_APPKIT => Some(RawDisplayHandle::AppKit(AppKitDisplayHandle::new())),
            FERRO_HOST_RAW_DISP_UIKIT => Some(RawDisplayHandle::UiKit(UiKitDisplayHandle::new())),
            FERRO_HOST_RAW_DISP_WAYLAND => {
                let disp = NonNull::new(ptr as *mut c_void)?;
                Some(RawDisplayHandle::Wayland(WaylandDisplayHandle::new(disp)))
            }
            FERRO_HOST_RAW_DISP_XLIB => {
                Some(RawDisplayHandle::Xlib(XlibDisplayHandle::new(NonNull::new(ptr as *mut c_void), 0)))
            }
            FERRO_HOST_RAW_DISP_XCB => {
                Some(RawDisplayHandle::Xcb(XcbDisplayHandle::new(NonNull::new(ptr as *mut c_void), 0)))
            }
            FERRO_HOST_RAW_DISP_ANDROID => Some(RawDisplayHandle::Android(AndroidDisplayHandle::new())),
            FERRO_HOST_RAW_DISP_WEB => Some(RawDisplayHandle::Web(WebDisplayHandle::new())),
            _ => None,
        }
    }
}

impl IPlatformRenderSurface for ExternalRawSurface {
    fn as_any(&self) -> &(dyn Any + 'static) {
        self
    }

    fn is_ready(&self) -> bool {
        self.handles.window_ptr != 0
    }

    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind == TypeId::of::<dyn INativePlatformHandleSurface>() {
            let cloned: Rc<dyn INativePlatformHandleSurface> = Rc::new(ExternalRawSurface {
                handles: self.handles,
                metrics: Arc::clone(&self.metrics),
            });
            return Some(Rc::new(cloned));
        }
        #[cfg(all(feature = "progpu", target_os = "emscripten"))]
        if kind == TypeId::of::<dyn ferroui_progpu::IBrowserWebGpuPlatformSurface>()
            && matches!(
                self.handles.window_kind,
                FERRO_HOST_RAW_WIN_WEB_CANVAS | FERRO_HOST_RAW_WIN_WEB_SELECTOR
            )
        {
            let cloned: Rc<dyn ferroui_progpu::IBrowserWebGpuPlatformSurface> =
                Rc::new(ExternalRawSurface {
                    handles: self.handles,
                    metrics: Arc::clone(&self.metrics),
                });
            return Some(Rc::new(cloned));
        }
        None
    }
}

#[cfg(all(feature = "progpu", target_os = "emscripten"))]
impl ferroui_progpu::IBrowserWebGpuPlatformSurface for ExternalRawSurface {
    fn target_id(&self) -> u32 {
        (self.handles.window_ptr as u32).max(1)
    }

    fn current_size(&self) -> (PixelSize, f64) {
        let w = self.metrics.width.load(Ordering::Relaxed).max(1) as i32;
        let h = self.metrics.height.load(Ordering::Relaxed).max(1) as i32;
        let s = f32::from_bits(self.metrics.scale_bits.load(Ordering::Relaxed));
        let s = if s.is_finite() && s > 0.0 { s as f64 } else { 1.0 };
        (PixelSize::new(w, h), s)
    }

    fn is_webgpu_ready(&self) -> bool {
        self.handles.window_ptr != 0
    }

    fn update_canvas_size(&self, _size: PixelSize) {}

    fn on_frame_presented(&self, _size: PixelSize, _scaling: f64) {}
}

impl INativePlatformHandleSurface for ExternalRawSurface {
    fn size(&self) -> PixelSize {
        PixelSize::new(
            self.metrics.width.load(Ordering::Relaxed) as i32,
            self.metrics.height.load(Ordering::Relaxed) as i32,
        )
    }

    fn scaling(&self) -> f64 {
        f32::from_bits(self.metrics.scale_bits.load(Ordering::Relaxed)).max(0.25) as f64
    }
}

enum TargetBacking {
    Offscreen(OffscreenTarget),
    /// Surface temporarily detached (e.g. Android `surfaceDestroyed` / backgrounding) while
    /// preserving the entire retained visual tree and animations for instant rebind.
    Detached,
    Window {
        surface: Surface,
        /// Headless/fallback readback bitmap when the window runs headless or has no direct readback.
        shadow_offscreen: Option<OffscreenTarget>,
        /// Retained external native surface handle when created via `target_create_for_raw_handle`.
        external_surface: Option<Arc<ExternalRawSurface>>,
        /// GPU-resident retained compositing layer enabling O(dirty) incremental rendering on
        /// non-retained swapchain surfaces (Skia Graphite, ProGPU.Rust, Vello, Direct2D, Quartz).
        retained_layer: Option<Rc<dyn IDrawingContextLayerImpl>>,
        retained_layer_size: (u32, u32),
    },
}

pub struct HostTarget {
    #[allow(dead_code)]
    pub compositor_handle: FerroHostHandle,
    pub renderer: Renderer,
    backing: TargetBacking,
    pub physical_width: u32,
    pub physical_height: u32,
    pub scale: f32,
    pub clear_color: Color,
    pub root_visual: Option<u32>,
    pub visuals: VisualTable,
    /// Immediate draw commands submitted outside `OP_VISUAL_BEGIN_DRAW_LIST`.
    pub immediate_draws: Vec<DrawCmd>,
    /// Currently open visual draw list recording during `'FHS1'` submission.
    pub recording_visual: Option<u32>,
    recording_visual_was_non_empty: bool,
    /// Banded Y-X dirty damage region in physical pixels.
    pub dirty_region: PixelRegion,
    pub dirty_mutation_count: u32,
    pub full_dirty: bool,
    pub has_rendered_once: bool,
    /// True once a live window surface reports `previous_frame_is_retained == true`.
    pub last_frame_retained: bool,
    /// True when `scratch_render_steps` matches the current scene topology and layout.
    render_steps_valid: bool,
    cached_culled_count: u32,
    cached_total_draw_visuals: u32,
    cached_unoccluded_draw_visuals: u32,
    animations: Vec<ActiveAnimation>,
    /// Reusable R-tree spatial draw-order index for `UiQuad` batches.
    bounds_order: BoundsOrderIndex,
    /// Reusable scratch buffers avoiding per-frame heap churn across render passes.
    scratch_render_steps: Vec<PreparedStep>,
    step_grid: StepSpatialGrid,
    scratch_step_index: DenseStepIndex,
    scratch_visited: DenseIdSet,
    scratch_dirty_visit: DenseIdSet,
    scratch_occluded: PixelRegion,
    scratch_rendered_ids: DenseIdSet,
    scratch_quads: Vec<UiQuad>,
    scratch_bounds_updates: Vec<(u32, Matrix, Option<PixelRect>)>,
    pub(crate) scratch_glyphs: Vec<GlyphInfo>,
    /// Queued hardware scroll-blit moves (from `OP_VISUAL_SCROLL_OFFSET`) applied to retained layers.
    pending_scroll_moves: SmallVec<[MovedPixels; 4]>,
    /// Last observed global bitmap mutation epoch (auto-dirties bitmap-referencing visuals on in-place update).
    last_bitmap_mutation_epoch: u64,
    /// Bounded two-generation UTF-8 glyph-run, positioned-glyph, wrapped-text, and solid-brush caches.
    pub(crate) replay_caches: ReplayCaches,
    /// Last render statistics (also updated by `OP_COMMIT_AND_RENDER`).
    pub last_stats: FerroHostFrameStats,
}

impl HostTarget {
    pub fn create_offscreen(
        compositor_handle: FerroHostHandle,
        renderer: Renderer,
        width: u32,
        height: u32,
        scale: f32,
    ) -> Result<Self, FerroHostStatus> {
        if width == 0 || height == 0 {
            set_last_error("offscreen target width and height must be > 0");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        let s = if scale > 0.0 && scale.is_finite() { scale } else { 1.0 };
        let dpi = Vector::new(96.0 * (s as f64), 96.0 * (s as f64));
        let offscreen =
            renderer.create_offscreen_with_dpi(PixelSize::new(width as i32, height as i32), dpi);
        Ok(Self::new_common(
            compositor_handle,
            renderer,
            TargetBacking::Offscreen(offscreen),
            width,
            height,
            s,
        ))
    }

    pub fn create_for_window(
        compositor_handle: FerroHostHandle,
        renderer: Renderer,
        host_window: &HostWindow,
    ) -> Result<Self, FerroHostStatus> {
        // Prefer the window's explicit `IPlatformGraphics` (ADR-3 locator-free path),
        // then fall back to any ambient `IPlatformGraphics` registered in `FerroLocator`.
        let mut renderer = if renderer.platform_graphics().is_none() {
            if let Some(gfx) = host_window.window.platform_graphics() {
                renderer.with_platform_graphics(gfx)
            } else {
                attach_platform_graphics(renderer)
            }
        } else {
            renderer
        };
        let phys = host_window.window.physical_size();
        let w = phys.width.max(1) as u32;
        let h = phys.height.max(1) as u32;
        let scale = host_window.window.scale_factor().max(0.25) as f32;
        let surfaces = host_window.window.render_surfaces();

        // On platforms with per-surface graphics (such as Browser WebGL2 / WebGPU canvases),
        // check whether one of the window's render surfaces exposes an `IPlatformGraphics`.
        if renderer.platform_graphics().is_none() {
            for s in &surfaces {
                if let Some(gfx_any) = s.try_get_surface_kind(TypeId::of::<Arc<dyn IPlatformGraphics>>()) {
                    if let Some(gfx) = gfx_any.downcast_ref::<Arc<dyn IPlatformGraphics>>() {
                        renderer = renderer.with_platform_graphics(Arc::clone(gfx));
                        break;
                    }
                }
            }
        }

        if surfaces.is_empty() || host_window.is_headless {
            // Headless windows always expose deterministic offscreen pixel readback;
            // hardware backends such as Direct2D require an OS HWND for `create_surface`,
            // so route headless windows directly to `TargetBacking::Offscreen`.
            let dpi = Vector::new(96.0 * (scale as f64), 96.0 * (scale as f64));
            let offscreen =
                renderer.create_offscreen_with_dpi(PixelSize::new(w as i32, h as i32), dpi);
            return Ok(Self::new_common(
                compositor_handle,
                renderer,
                TargetBacking::Offscreen(offscreen),
                w,
                h,
                scale,
            ));
        }

        let surface = renderer.create_surface(&surfaces, phys, scale as f64);
        Ok(Self::new_common(
            compositor_handle,
            renderer,
            TargetBacking::Window {
                surface,
                shadow_offscreen: None,
                external_surface: None,
                retained_layer: None,
                retained_layer_size: (0, 0),
            },
            w,
            h,
            scale,
        ))
    }

    /// Creates a GPU-accelerated `HostTarget` over an externally owned native window/surface
    /// handle (Win32 `HWND`, X11 `XID`, Wayland `wl_surface`, Android `ANativeWindow*`,
    /// AppKit `NSView*`, UIKit `UIView*`, or Browser `WebCanvas`).
    pub fn create_for_raw_handle(
        compositor_handle: FerroHostHandle,
        renderer: Renderer,
        raw_handles: FerroHostRawHandles,
        width: u32,
        height: u32,
        scale: f32,
    ) -> Result<Self, FerroHostStatus> {
        if raw_handles.window_kind == FERRO_HOST_RAW_WIN_NONE || raw_handles.window_ptr == 0 {
            set_last_error("raw_handles window_kind/window_ptr must be non-zero");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        if width == 0 || height == 0 {
            set_last_error("raw handle target width and height must be > 0");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        let s = if scale > 0.0 && scale.is_finite() { scale } else { 1.0 };
        let renderer = attach_platform_graphics(renderer);
        let backing = Self::build_raw_handle_backing(&renderer, raw_handles, width, height, s)?;
        Ok(Self::new_common(
            compositor_handle,
            renderer,
            backing,
            width,
            height,
            s,
        ))
    }

    fn build_raw_handle_backing(
        renderer: &Renderer,
        raw_handles: FerroHostRawHandles,
        width: u32,
        height: u32,
        scale: f32,
    ) -> Result<TargetBacking, FerroHostStatus> {
        let phys = PixelSize::new(width as i32, height as i32);
        let is_mobile_or_browser = matches!(
            raw_handles.window_kind,
            FERRO_HOST_RAW_WIN_WEB_CANVAS
                | FERRO_HOST_RAW_WIN_WEB_SELECTOR
                | FERRO_HOST_RAW_WIN_ANDROID_NDK
                | FERRO_HOST_RAW_WIN_UIKIT
                | FERRO_HOST_RAW_WIN_METAL_LAYER
        );
        if is_mobile_or_browser
            && matches!(
                renderer.backend_kind(),
                ferroui_render::RenderBackendKind::VelloCpu
                    | ferroui_render::RenderBackendKind::Headless
            )
        {
            // Software/CPU renderers have no native GPU swapchain for external mobile/browser
            // surfaces; route straight to retained offscreen compositing without triggering a
            // panic that cannot be caught under `profile = dist` (`panic = "abort"`).
            let dpi = Vector::new(96.0 * (scale as f64), 96.0 * (scale as f64));
            let offscreen = renderer.create_offscreen_with_dpi(phys, dpi);
            return Ok(TargetBacking::Offscreen(offscreen));
        }

        let ext = Arc::new(ExternalRawSurface::new(raw_handles, width, height, scale));
        let surfaces: [Arc<dyn IPlatformRenderSurface>; 1] = [ext.clone()];
        let surface_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            renderer.create_surface(&surfaces, phys, scale as f64)
        }));
        match surface_res {
            Ok(surface) => Ok(TargetBacking::Window {
                surface,
                shadow_offscreen: None,
                external_surface: Some(ext),
                retained_layer: None,
                retained_layer_size: (0, 0),
            }),
            Err(_) if is_mobile_or_browser => {
                // Hosted mobile/browser software fallback (e.g. VelloCpu in .NET WASM or Android
                // emulator without Vulkan swapchain): keep full retained compositing backed by an
                // offscreen surface that hosts can blit directly via `target_read_pixels_rgba`.
                let dpi = Vector::new(96.0 * (scale as f64), 96.0 * (scale as f64));
                let offscreen = renderer.create_offscreen_with_dpi(phys, dpi);
                Ok(TargetBacking::Offscreen(offscreen))
            }
            Err(_) => {
                set_last_error(format!(
                    "active render backend does not support raw window kind {}",
                    raw_handles.window_kind
                ));
                Err(FERRO_HOST_ERR_UNSUPPORTED)
            }
        }
    }

    /// Detaches (`raw_handles == None` or empty) or rebinds (`Some(raw_handles)`) the native
    /// presentation surface of this target while preserving the entire retained visual tree,
    /// animations, and clear color across mobile lifecycle transitions (`surfaceDestroyed` / `surfaceCreated`).
    pub fn set_raw_handle(
        &mut self,
        raw_handles: Option<FerroHostRawHandles>,
        width: u32,
        height: u32,
        scale: f32,
    ) -> FerroHostStatus {
        let should_detach = match raw_handles {
            None => true,
            Some(h) => h.window_kind == FERRO_HOST_RAW_WIN_NONE || h.window_ptr == 0,
        };
        if let TargetBacking::Window { retained_layer, .. } = &mut self.backing {
            if let Some(layer) = retained_layer.take() {
                layer.dispose();
            }
        }
        if should_detach {
            self.backing = TargetBacking::Detached;
            self.last_frame_retained = false;
            self.mark_full_dirty();
            return FERRO_HOST_OK;
        }
        let handles = raw_handles.unwrap();
        let w = if width > 0 { width } else { self.physical_width.max(1) };
        let h = if height > 0 { height } else { self.physical_height.max(1) };
        let s = if scale > 0.0 && scale.is_finite() { scale } else { self.scale };
        match Self::build_raw_handle_backing(&self.renderer, handles, w, h, s) {
            Ok(backing) => {
                self.backing = backing;
                self.physical_width = w;
                self.physical_height = h;
                self.scale = s;
                self.last_frame_retained = false;
                self.render_steps_valid = false;
                self.mark_full_dirty();
                FERRO_HOST_OK
            }
            Err(code) => code,
        }
    }

    fn new_common(
        compositor_handle: FerroHostHandle,
        renderer: Renderer,
        backing: TargetBacking,
        physical_width: u32,
        physical_height: u32,
        scale: f32,
    ) -> Self {
        Self {
            compositor_handle,
            renderer,
            backing,
            physical_width,
            physical_height,
            scale,
            clear_color: Color::from_argb(255, 0, 0, 0),
            root_visual: None,
            visuals: VisualTable::new(),
            immediate_draws: Vec::new(),
            recording_visual: None,
            recording_visual_was_non_empty: false,
            dirty_region: PixelRegion::from_rect(PixelRect::new(
                0,
                0,
                physical_width as i32,
                physical_height as i32,
            )),
            dirty_mutation_count: 0,
            full_dirty: true,
            has_rendered_once: false,
            last_frame_retained: false,
            render_steps_valid: false,
            cached_culled_count: 0,
            cached_total_draw_visuals: 0,
            cached_unoccluded_draw_visuals: 0,
            animations: Vec::new(),
            bounds_order: BoundsOrderIndex::new(),
            scratch_render_steps: Vec::with_capacity(256),
            step_grid: StepSpatialGrid::new(),
            scratch_step_index: DenseStepIndex::new(),
            scratch_visited: DenseIdSet::new(),
            scratch_dirty_visit: DenseIdSet::new(),
            scratch_occluded: PixelRegion::new(),
            scratch_rendered_ids: DenseIdSet::new(),
            scratch_quads: Vec::with_capacity(64),
            scratch_bounds_updates: Vec::with_capacity(256),
            scratch_glyphs: Vec::with_capacity(64),
            pending_scroll_moves: SmallVec::new(),
            last_bitmap_mutation_epoch: bitmap_mutation_epoch(),
            replay_caches: ReplayCaches::new(),
            last_stats: FerroHostFrameStats::default(),
        }
    }

    pub fn resize(&mut self, width: u32, height: u32, scale: f32) -> FerroHostStatus {
        if width == 0 || height == 0 {
            set_last_error("target resize width and height must be > 0");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let s = if scale > 0.0 && scale.is_finite() { scale } else { self.scale };
        let px_size = PixelSize::new(width as i32, height as i32);
        let dpi = Vector::new(96.0 * (s as f64), 96.0 * (s as f64));
        match &mut self.backing {
            TargetBacking::Offscreen(target) => {
                *target = self.renderer.create_offscreen_with_dpi(px_size, dpi);
            }
            TargetBacking::Detached => {}
            TargetBacking::Window {
                surface,
                shadow_offscreen,
                external_surface,
                retained_layer,
                retained_layer_size,
            } => {
                if let Some(ext) = external_surface {
                    ext.update_metrics(width, height, s);
                }
                if let Some(layer) = retained_layer.take() {
                    layer.dispose();
                }
                *retained_layer_size = (0, 0);
                surface.resize(px_size, s as f64);
                if let Some(off) = shadow_offscreen.as_mut() {
                    *off = self.renderer.create_offscreen_with_dpi(px_size, dpi);
                }
            }
        }
        self.physical_width = width;
        self.physical_height = height;
        self.scale = s;
        self.last_frame_retained = false;
        self.render_steps_valid = false;
        self.mark_full_dirty();
        FERRO_HOST_OK
    }

    #[inline]
    pub fn viewport_pixel_rect(&self) -> PixelRect {
        PixelRect::new(0, 0, self.physical_width as i32, self.physical_height as i32)
    }

    #[inline]
    pub fn mark_full_dirty(&mut self) {
        self.full_dirty = true;
        self.dirty_region.set_rect(self.viewport_pixel_rect());
    }

    fn compute_world_transform_of(&self, visual_id: u32) -> Matrix {
        let mut chain: SmallVec<[u32; 16]> = SmallVec::new();
        let mut cur = Some(visual_id);
        let mut guard = 0usize;
        while let Some(id) = cur {
            if guard > 1024 {
                break;
            }
            guard += 1;
            chain.push(id);
            cur = self.visuals.get(&id).and_then(|v| v.parent);
        }
        let mut world = Matrix::IDENTITY;
        for &id in chain.iter().rev() {
            if let Some(v) = self.visuals.get(&id) {
                world = v.local_to_parent_matrix() * world;
            }
        }
        world
    }

    fn visual_current_pixel_bounds(&self, visual_id: u32) -> Option<PixelRect> {
        let v = self.visuals.get(&visual_id)?;
        let local = v.local_content_bounds();
        if local.width <= 0.0 || local.height <= 0.0 {
            return None;
        }
        let world = self.compute_world_transform_of(visual_id);
        transform_rect_to_pixel_rect(local, world, self.scale as f64)
    }

    #[inline]
    fn dirty_tracking_active(&self) -> bool {
        if self.full_dirty || !self.has_rendered_once {
            return false;
        }
        match &self.backing {
            TargetBacking::Offscreen(_) => true,
            TargetBacking::Detached => false,
            TargetBacking::Window { shadow_offscreen: Some(_), .. } => true,
            TargetBacking::Window { shadow_offscreen: None, retained_layer, .. } => {
                self.last_frame_retained || retained_layer.is_some()
            }
        }
    }

    #[inline]
    fn record_dirty_rect(&mut self, rect: PixelRect) {
        self.dirty_mutation_count = self.dirty_mutation_count.saturating_add(1);
        if self.dirty_mutation_count > 16384 {
            self.mark_full_dirty();
            return;
        }
        self.dirty_region.add_rect(rect);
        // Bound banded region complexity during bulk scene-ring mutations so add_rect stays O(1),
        // collapsing to the union bounding box first instead of prematurely redrawing the full viewport.
        if self.dirty_region.rect_count() > 64 {
            let collapsed = self.dirty_region.bounds_pixel_rect();
            self.dirty_region.set_rect(collapsed);
        }
    }

    /// Marks `visual_id` (and optionally its entire subtree) dirty in `PixelRegion`,
    /// covering BOTH its previously rendered world bounds and its new world bounds.
    pub fn mark_visual_dirty(&mut self, visual_id: u32, include_subtree: bool) {
        if !self.dirty_tracking_active() {
            if let Some(v) = self.visuals.get_mut(&visual_id) {
                v.content_dirty = true;
            }
            return;
        }

        if !include_subtree {
            let old_bounds = self.visuals.get(&visual_id).and_then(|v| v.last_world_bounds);
            let new_bounds = self.visual_current_pixel_bounds(visual_id);
            if let Some(ob) = old_bounds {
                self.record_dirty_rect(ob);
            }
            if !self.full_dirty {
                if let Some(nb) = new_bounds {
                    self.record_dirty_rect(nb);
                }
            }
            if let Some(v) = self.visuals.get_mut(&visual_id) {
                v.content_dirty = true;
            }
            return;
        }

        let mut stack: SmallVec<[u32; 16]> = SmallVec::new();
        let mut visited = std::mem::take(&mut self.scratch_dirty_visit);
        visited.clear();
        stack.push(visual_id);

        while let Some(id) = stack.pop() {
            if self.full_dirty {
                break;
            }
            if !visited.insert(id) {
                continue;
            }
            let old_bounds = self.visuals.get(&id).and_then(|v| v.last_world_bounds);
            let new_bounds = self.visual_current_pixel_bounds(id);
            if let Some(ob) = old_bounds {
                self.record_dirty_rect(ob);
            }
            if !self.full_dirty {
                if let Some(nb) = new_bounds {
                    self.record_dirty_rect(nb);
                }
            }
            if let Some(v) = self.visuals.get_mut(&id) {
                v.content_dirty = true;
                for &(child_id, _) in &v.children {
                    stack.push(child_id);
                }
            }
        }
        self.scratch_dirty_visit = visited;
    }

    // ---- Scene Tree Mutation Operations (called by `'FHS1'` decoder) ----

    pub fn visual_create(&mut self, visual_id: u32, kind: u32) {
        if visual_id == 0 {
            return;
        }
        if self.visuals.contains_key(&visual_id) {
            self.visual_destroy(visual_id);
        }
        let node = VisualNode::new(visual_id, VisualKind::from_u32(kind));
        self.visuals.insert(visual_id, node);
        self.render_steps_valid = false;
    }

    pub fn visual_destroy(&mut self, visual_id: u32) {
        self.render_steps_valid = false;
        self.mark_visual_dirty(visual_id, true);
        if self.root_visual == Some(visual_id) {
            self.root_visual = None;
            self.mark_full_dirty();
        }
        if self.recording_visual == Some(visual_id) {
            self.recording_visual = None;
        }
        if let Some(node) = self.visuals.remove(&visual_id) {
            if let Some(parent_id) = node.parent {
                if let Some(parent) = self.visuals.get_mut(&parent_id) {
                    parent.children.retain(|entry| entry.0 != visual_id);
                }
            }
            for (child_id, _) in node.children {
                if let Some(child) = self.visuals.get_mut(&child_id) {
                    if child.parent == Some(visual_id) {
                        child.parent = None;
                    }
                }
            }
        }
        self.animations.retain(|a| a.visual_id != visual_id);
    }

    pub fn set_root(&mut self, visual_id: u32) {
        self.root_visual = if visual_id == 0 { None } else { Some(visual_id) };
        self.render_steps_valid = false;
        self.mark_full_dirty();
    }

    pub fn visual_clear_children(&mut self, parent_id: u32) {
        self.render_steps_valid = false;
        self.mark_visual_dirty(parent_id, true);
        let removed: Vec<u32> = if let Some(parent) = self.visuals.get_mut(&parent_id) {
            parent.children.drain(..).map(|(cid, _)| cid).collect()
        } else {
            return;
        };
        for cid in removed {
            if let Some(child) = self.visuals.get_mut(&cid) {
                if child.parent == Some(parent_id) {
                    child.parent = None;
                }
            }
        }
    }

    pub fn visual_add_child(&mut self, parent_id: u32, child_id: u32, z_index: i32) {
        if parent_id == 0 || child_id == 0 || parent_id == child_id {
            return;
        }
        if !self.visuals.contains_key(&parent_id) || !self.visuals.contains_key(&child_id) {
            return;
        }
        // Detach child from any prior parent first.
        let prev_parent = self.visuals.get(&child_id).and_then(|c| c.parent);
        if let Some(old_pid) = prev_parent {
            if let Some(old_parent) = self.visuals.get_mut(&old_pid) {
                old_parent.children.retain(|entry| entry.0 != child_id);
            }
        }
        if let Some(child) = self.visuals.get_mut(&child_id) {
            child.parent = Some(parent_id);
        }
        if let Some(parent) = self.visuals.get_mut(&parent_id) {
            let needs_sort = parent
                .children
                .last()
                .is_some_and(|&(_, last_z)| last_z > z_index);
            parent.children.push((child_id, z_index));
            if needs_sort {
                // Stable sort preserves insertion order for identical z-indices.
                parent.children.sort_by_key(|&(_, z)| z);
            }
        }
        self.render_steps_valid = false;
        self.mark_visual_dirty(child_id, true);
    }

    pub fn visual_remove_child(&mut self, parent_id: u32, child_id: u32) {
        self.render_steps_valid = false;
        self.mark_visual_dirty(child_id, true);
        if let Some(parent) = self.visuals.get_mut(&parent_id) {
            parent.children.retain(|entry| entry.0 != child_id);
        }
        if let Some(child) = self.visuals.get_mut(&child_id) {
            if child.parent == Some(parent_id) {
                child.parent = None;
            }
        }
    }

    /// Atomically replaces the child list of `parent_id` with `children` in a single dirty-mark
    /// pass (eliminating `ClearChildren` + N × `AddChild` churn on z-order / container updates).
    pub fn visual_set_children(&mut self, parent_id: u32, children: &[(u32, i32)]) {
        if parent_id == 0 || !self.visuals.contains_key(&parent_id) {
            return;
        }
        let mut next: SmallVec<[(u32, i32); 16]> = SmallVec::with_capacity(children.len());
        let mut needs_sort = false;
        for &(cid, z) in children {
            if cid == 0 || cid == parent_id || !self.visuals.contains_key(&cid) {
                continue;
            }
            if next.last().is_some_and(|&(_, last_z)| last_z > z) {
                needs_sort = true;
            }
            next.push((cid, z));
        }
        if needs_sort {
            next.sort_by_key(|&(_, z)| z);
        }
        if self.visuals.get(&parent_id).is_some_and(|p| p.children.as_slice() == next.as_slice()) {
            return;
        }

        self.render_steps_valid = false;

        let old_children: SmallVec<[(u32, i32); 16]> = if let Some(parent) = self.visuals.get_mut(&parent_id) {
            parent.children.drain(..).collect()
        } else {
            return;
        };
        // Diff old vs next children so adding/removing/reordering a subset only dirties
        // affected children instead of dirtying every unchanged sibling in parent_id.
        let mut dirty_ids: SmallVec<[u32; 16]> = SmallVec::new();
        for (idx, &(cid, z)) in old_children.iter().enumerate() {
            let same_spot = next.get(idx).copied() == Some((cid, z));
            if !same_spot && !dirty_ids.contains(&cid) {
                dirty_ids.push(cid);
            }
        }
        for (idx, &(cid, z)) in next.iter().enumerate() {
            let same_spot = old_children.get(idx).copied() == Some((cid, z));
            if !same_spot && !dirty_ids.contains(&cid) {
                dirty_ids.push(cid);
            }
        }
        // Mark removed/moved children at their old world bounds before detaching.
        for &cid in &dirty_ids {
            self.mark_visual_dirty(cid, true);
        }
        for (cid, _) in old_children {
            if let Some(child) = self.visuals.get_mut(&cid) {
                if child.parent == Some(parent_id) {
                    child.parent = None;
                }
            }
        }
        for &(cid, _) in &next {
            let prev_parent = self.visuals.get(&cid).and_then(|c| c.parent);
            if let Some(old_pid) = prev_parent {
                if old_pid != parent_id {
                    if let Some(old_p) = self.visuals.get_mut(&old_pid) {
                        old_p.children.retain(|entry| entry.0 != cid);
                    }
                }
            }
            if let Some(child) = self.visuals.get_mut(&cid) {
                child.parent = Some(parent_id);
            }
        }
        if let Some(parent) = self.visuals.get_mut(&parent_id) {
            parent.children.extend(next);
        }
        if !self.full_dirty {
            for &cid in &dirty_ids {
                self.mark_visual_dirty(cid, true);
            }
        }
    }

    /// Binds (or clears when `None`) an immutable reusable `HostDisplayList` onto `visual_id`.
    pub fn visual_set_display_list(&mut self, visual_id: u32, list: Option<HostDisplayList>) {
        let mut had_content = false;
        let mut has_content = false;
        let mut changed = false;
        if let Some(v) = self.visuals.get(&visual_id) {
            had_content = v.display_list.is_some() || !v.draw_list.is_empty();
            changed = match (&v.display_list, &list) {
                (None, None) => false,
                (Some(a), Some(b)) => !Rc::ptr_eq(&a.inner, &b.inner),
                _ => true,
            };
        }
        if !changed {
            return;
        }
        self.mark_visual_dirty(visual_id, false);
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            v.display_list = list;
            v.content_dirty = true;
            has_content = v.display_list.is_some() || !v.draw_list.is_empty();
        }
        if had_content != has_content {
            self.render_steps_valid = false;
        }
    }

    /// Records a scroll delta inside `clip_rect` (logical units in `visual_id`'s local space)
    /// so retained GPU layers can shift existing pixels via `move_pixels` and only redraw the
    /// newly exposed strip(s).
    #[allow(clippy::too_many_arguments)]
    pub fn visual_scroll_offset(
        &mut self,
        visual_id: u32,
        dx: f32,
        dy: f32,
        clip_x: f32,
        clip_y: f32,
        clip_w: f32,
        clip_h: f32,
    ) {
        if (dx == 0.0 && dy == 0.0) || clip_w <= 0.0 || clip_h <= 0.0 {
            return;
        }
        if !self.dirty_tracking_active() {
            return;
        }
        let world = self.compute_world_transform_of(visual_id);
        let scale = self.scale as f64;
        let local_clip = Rect::new(clip_x as f64, clip_y as f64, clip_w as f64, clip_h as f64);
        let Some(world_clip) = transform_rect_to_pixel_rect(local_clip, world, scale) else {
            return;
        };
        let viewport = self.viewport_pixel_rect();
        let Some(clipped) = intersect_pixel_rects(world_clip, viewport) else {
            return;
        };
        let dx_px = (dx as f64 * world.m11 * scale).round() as i32;
        let dy_px = (dy as f64 * world.m22 * scale).round() as i32;
        if (dx_px == 0 && dy_px == 0)
            || !is_axis_aligned_positive_scale(world)
            || dx_px.abs() >= clipped.width
            || dy_px.abs() >= clipped.height
        {
            self.record_dirty_rect(clipped);
            return;
        }
        let area = LtrbPixelRect::new(
            clipped.x,
            clipped.y,
            clipped.x.saturating_add(clipped.width),
            clipped.y.saturating_add(clipped.height),
        );
        self.pending_scroll_moves.push(MovedPixels { area, by: (dx_px, dy_px) });
        if dy_px > 0 {
            self.record_dirty_rect(PixelRect::new(clipped.x, clipped.y, clipped.width, dy_px));
        } else if dy_px < 0 {
            let h = -dy_px;
            self.record_dirty_rect(PixelRect::new(
                clipped.x,
                clipped.y + clipped.height - h,
                clipped.width,
                h,
            ));
        }
        if dx_px > 0 {
            self.record_dirty_rect(PixelRect::new(clipped.x, clipped.y, dx_px, clipped.height));
        } else if dx_px < 0 {
            let w = -dx_px;
            self.record_dirty_rect(PixelRect::new(
                clipped.x + clipped.width - w,
                clipped.y,
                w,
                clipped.height,
            ));
        }
    }

    /// Attempts O(1) in-place update of a simple leaf visual inside `scratch_render_steps`
    /// without invalidating the entire flattened scene traversal.
    fn try_update_leaf_in_place(&mut self, visual_id: u32, opacity_changed: bool) -> bool {
        if !self.render_steps_valid {
            return false;
        }
        let Some(v) = self.visuals.get(&visual_id) else {
            return false;
        };
        // Note: When `v.children.is_empty()`, `collect_visuals_imm` sets `use_clip_scope = false`
        // so `v.clip_rect` is applied purely locally inside `render_visual_node` and already
        // intersected inside `v.local_content_bounds()`. Leaf visuals with their own `clip_rect`
        // (e.g. WPF Border layout clip on a moving cursor) can therefore update in-place in O(1).
        let leaf_ok = v.children.is_empty()
            && v.clip_geometry.is_none()
            && v.blur_radius <= 0.0
            && v.drop_shadow.is_none()
            && v.kind != VisualKind::Layer
            && v.visible
            && v.opacity > 0.0;
        if !leaf_ok {
            return false;
        }
        let Some(step_idx) = self.scratch_step_index.get(&visual_id) else {
            return false;
        };
        let world = self.compute_world_transform_of(visual_id);
        let (local, new_opacity) = match self.visuals.get(&visual_id) {
            Some(v) => (v.local_content_bounds(), v.opacity),
            None => return false,
        };
        let viewport = self.viewport_pixel_rect();
        let world_px = if local.width > 0.0 && local.height > 0.0 {
            transform_rect_to_pixel_rect(local, world, self.scale as f64)
        } else {
            None
        };
        let Some(PreparedStep::DrawVisual(item)) = self.scratch_render_steps.get_mut(step_idx) else {
            return false;
        };
        if item.occluded || item.opaque_occluder_rect.is_some() || (opacity_changed && item.handled_by_enclosing_group) {
            return false;
        }
        let effective_wb = match (world_px, item.parent_clip_world) {
            (Some(wb), Some(pc)) => intersect_pixel_rects(wb, pc),
            (Some(wb), None) => Some(wb),
            (None, _) => None,
        };
        let in_scope = match (effective_wb, item.parent_clip_world) {
            (Some(wb), Some(pc)) => {
                pixel_rects_intersect(wb, viewport)
                    && wb.x >= pc.x
                    && wb.y >= pc.y
                    && wb.x + wb.width <= pc.x + pc.width
                    && wb.y + wb.height <= pc.y + pc.height
            }
            (Some(wb), None) => !item.has_enclosing_scope && pixel_rects_intersect(wb, viewport),
            _ => false,
        };
        if !in_scope {
            return false;
        }
        item.world_transform = world;
        item.world_pixel_bounds = effective_wb;
        let grid_unit = item.grid_unit;
        if opacity_changed {
            let mut parent_op = 1.0f32;
            let mut cur_parent = self.visuals.get(&visual_id).and_then(|n| n.parent);
            let mut guard = 0usize;
            while let Some(pid) = cur_parent {
                guard += 1;
                if guard > 128 {
                    break;
                }
                if let Some(p) = self.visuals.get(&pid) {
                    parent_op *= p.opacity;
                    cur_parent = p.parent;
                } else {
                    break;
                }
            }
            if let Some(PreparedStep::DrawVisual(item_op)) = self.scratch_render_steps.get_mut(step_idx) {
                item_op.effective_opacity = parent_op * new_opacity;
            }
        }
        if self.step_grid.active {
            if grid_unit != u32::MAX {
                self.step_grid.mark_dynamic(grid_unit, effective_wb);
            } else {
                self.step_grid.active = false;
            }
        }
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            v.cached_world_transform = world;
            v.last_world_bounds = effective_wb;
        }
        true
    }

    pub fn visual_set_bounds(&mut self, visual_id: u32, x: f32, y: f32, w: f32, h: f32) {
        let new_bounds = Rect::new(x as f64, y as f64, w as f64, h as f64);
        if self.visuals.get(&visual_id).is_some_and(|v| v.bounds == new_bounds) {
            return;
        }
        self.mark_visual_dirty(visual_id, true);
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            v.bounds = new_bounds;
        }
        if !self.full_dirty {
            self.mark_visual_dirty(visual_id, true);
        }
        if !self.try_update_leaf_in_place(visual_id, false) {
            self.render_steps_valid = false;
        }
    }

    pub fn visual_set_transform(
        &mut self,
        visual_id: u32,
        m11: f32,
        m12: f32,
        m21: f32,
        m22: f32,
        m31: f32,
        m32: f32,
    ) {
        let new_mat = Matrix::new(
            m11 as f64, m12 as f64, m21 as f64, m22 as f64, m31 as f64, m32 as f64,
        );
        if self.visuals.get(&visual_id).is_some_and(|v| v.transform == new_mat) {
            return;
        }
        self.mark_visual_dirty(visual_id, true);
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            v.transform = new_mat;
        }
        if !self.full_dirty {
            self.mark_visual_dirty(visual_id, true);
        }
        if !self.try_update_leaf_in_place(visual_id, false) {
            self.render_steps_valid = false;
        }
    }

    pub fn visual_set_opacity(&mut self, visual_id: u32, opacity: f32) {
        let clamped = opacity.clamp(0.0, 1.0);
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            if (v.opacity - clamped).abs() <= f32::EPSILON {
                return;
            }
            v.opacity = clamped;
        }
        self.mark_visual_dirty(visual_id, true);
        if !self.try_update_leaf_in_place(visual_id, true) {
            self.render_steps_valid = false;
        }
    }

    pub fn visual_set_visible(&mut self, visual_id: u32, visible: bool) {
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            if v.visible == visible {
                return;
            }
            v.visible = visible;
        }
        self.render_steps_valid = false;
        self.mark_visual_dirty(visual_id, true);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn visual_set_clip_rect(
        &mut self,
        visual_id: u32,
        has_clip: bool,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rx: f32,
        ry: f32,
    ) {
        let new_clip = if has_clip {
            Some((
                Rect::new(x as f64, y as f64, w.max(0.0) as f64, h.max(0.0) as f64),
                rx.max(0.0),
                ry.max(0.0),
            ))
        } else {
            None
        };
        if self.visuals.get(&visual_id).is_some_and(|v| v.clip_rect == new_clip) {
            return;
        }
        self.render_steps_valid = false;
        self.mark_visual_dirty(visual_id, true);
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            v.clip_rect = new_clip;
        }
        if !self.full_dirty {
            self.mark_visual_dirty(visual_id, true);
        }
    }

    pub fn visual_set_clip_geometry(
        &mut self,
        visual_id: u32,
        geometry: Option<Arc<dyn IGeometryImpl>>,
    ) {
        if let Some(v) = self.visuals.get(&visual_id) {
            match (&v.clip_geometry, &geometry) {
                (None, None) => return,
                (Some(a), Some(b)) if Arc::ptr_eq(a, b) => return,
                _ => {}
            }
        }
        self.render_steps_valid = false;
        self.mark_visual_dirty(visual_id, true);
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            v.clip_geometry = geometry;
        }
        if !self.full_dirty {
            self.mark_visual_dirty(visual_id, true);
        }
    }

    pub fn visual_set_solid_color(&mut self, visual_id: u32, rgba8: u32) {
        let color = unpack_rgba8(rgba8);
        let mut opacity_changed = false;
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            if v.solid_color == color {
                return;
            }
            opacity_changed = (v.solid_color.a == 255) != (color.a == 255);
            v.solid_color = color;
        }
        if opacity_changed {
            self.render_steps_valid = false;
        }
        self.mark_visual_dirty(visual_id, false);
    }

    pub fn visual_begin_draw_list(&mut self, visual_id: u32) {
        self.mark_visual_dirty(visual_id, false);
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            self.recording_visual_was_non_empty = !v.draw_list.is_empty();
            v.draw_list.clear();
            v.content_dirty = true;
            self.recording_visual = Some(visual_id);
        } else {
            self.recording_visual = None;
            self.recording_visual_was_non_empty = false;
        }
    }

    pub fn visual_end_draw_list(&mut self) {
        if let Some(vid) = self.recording_visual.take() {
            let is_non_empty = self.visuals.get(&vid).is_some_and(|v| !v.draw_list.is_empty());
            if is_non_empty != self.recording_visual_was_non_empty {
                self.render_steps_valid = false;
            }
            if !self.recording_visual_was_non_empty {
                self.mark_visual_dirty(vid, false);
            }
        }
    }

    /// Batched visual property update (`OP_VISUAL_UPDATE_BATCH`): applies all present fields in
    /// one hash lookup and one pre/post dirty mark.
    #[allow(clippy::too_many_arguments)]
    pub fn visual_update_batch(
        &mut self,
        visual_id: u32,
        bounds: Option<Rect>,
        transform: Option<Matrix>,
        opacity: Option<f32>,
        visible: Option<bool>,
        clip_rect: Option<Option<(Rect, f32, f32)>>,
        solid_color: Option<Color>,
        user_tag: Option<u64>,
        hit_test_visible: Option<bool>,
        clip_geometry: Option<Option<Arc<dyn IGeometryImpl>>>,
        blur_radius: Option<f32>,
        drop_shadow: Option<Option<VisualDropShadow>>,
        display_list: Option<Option<HostDisplayList>>,
    ) {
        let Some(v) = self.visuals.get(&visual_id) else {
            return;
        };
        let mut geom_changed = false;
        let mut struct_changed = false;
        let mut content_changed = false;
        let mut opacity_changed = false;

        if let Some(b) = bounds {
            if v.bounds != b {
                geom_changed = true;
            }
        }
        if let Some(t) = transform {
            if v.transform != t {
                geom_changed = true;
            }
        }
        if let Some(o) = opacity {
            if (v.opacity - o.clamp(0.0, 1.0)).abs() > f32::EPSILON {
                opacity_changed = true;
            }
        }
        if let Some(vis) = visible {
            if v.visible != vis {
                struct_changed = true;
            }
        }
        if let Some(cr) = clip_rect {
            if v.clip_rect != cr {
                struct_changed = true;
            }
        }
        if let Some(sc) = solid_color {
            if v.solid_color != sc {
                content_changed = true;
                if (v.solid_color.a == 255) != (sc.a == 255) || (v.solid_color.a == 0) != (sc.a == 0) {
                    struct_changed = true;
                }
            }
        }
        if let Some(ref cg) = clip_geometry {
            let same = match (&v.clip_geometry, cg) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                _ => false,
            };
            if !same {
                struct_changed = true;
            }
        }
        if let Some(br) = blur_radius {
            if (v.blur_radius - br.max(0.0)).abs() > f32::EPSILON {
                struct_changed = true;
            }
        }
        if let Some(ds) = drop_shadow {
            let same = match (v.drop_shadow, ds) {
                (None, None) => true,
                (Some(a), Some(b)) => {
                    a.dx == b.dx && a.dy == b.dy && a.blur == b.blur && a.color == b.color
                }
                _ => false,
            };
            if !same {
                struct_changed = true;
            }
        }
        if let Some(ref dl) = display_list {
            let same = match (&v.display_list, dl) {
                (None, None) => true,
                (Some(a), Some(b)) => Rc::ptr_eq(&a.inner, &b.inner),
                _ => false,
            };
            if !same {
                content_changed = true;
                if v.display_list.is_some() != dl.is_some() && v.draw_list.is_empty() {
                    struct_changed = true;
                }
            }
        }

        let any_visual_dirty = geom_changed || struct_changed || content_changed || opacity_changed;
        if any_visual_dirty {
            self.mark_visual_dirty(visual_id, geom_changed || struct_changed || opacity_changed);
        }
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            if let Some(b) = bounds {
                if v.bounds != b {
                    v.bounds = b;
                }
            }
            if let Some(t) = transform {
                if v.transform != t {
                    v.transform = t;
                }
            }
            if let Some(o) = opacity {
                v.opacity = o.clamp(0.0, 1.0);
            }
            if let Some(vis) = visible {
                v.visible = vis;
            }
            if let Some(cr) = clip_rect {
                v.clip_rect = cr;
            }
            if let Some(sc) = solid_color {
                v.solid_color = sc;
            }
            if let Some(tag) = user_tag {
                v.user_tag = tag;
            }
            if let Some(htv) = hit_test_visible {
                v.hit_test_visible = htv;
            }
            if let Some(cg) = clip_geometry {
                v.clip_geometry = cg;
            }
            if let Some(br) = blur_radius {
                v.blur_radius = br.max(0.0);
            }
            if let Some(ds) = drop_shadow {
                v.drop_shadow = ds;
            }
            if let Some(dl) = display_list {
                v.display_list = dl;
                v.content_dirty = true;
            }
        }
        if any_visual_dirty {
            if !self.full_dirty && (geom_changed || struct_changed) {
                self.mark_visual_dirty(visual_id, true);
            }
            if struct_changed || !self.try_update_leaf_in_place(visual_id, opacity_changed) {
                if struct_changed || geom_changed || opacity_changed {
                    self.render_steps_valid = false;
                }
            }
        }
    }

    pub fn visual_set_tag(&mut self, visual_id: u32, user_tag: u64) {
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            v.user_tag = user_tag;
        }
    }

    pub fn visual_set_hit_test_visible(&mut self, visual_id: u32, visible: bool) {
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            v.hit_test_visible = visible;
        }
    }

    pub fn visual_set_blur_effect(&mut self, visual_id: u32, radius: f32) {
        let clamped = if radius.is_finite() && radius > 0.0 { radius } else { 0.0 };
        if self.visuals.get(&visual_id).is_some_and(|v| (v.blur_radius - clamped).abs() <= f32::EPSILON) {
            return;
        }
        self.render_steps_valid = false;
        self.mark_visual_dirty(visual_id, true);
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            v.blur_radius = clamped;
        }
        if !self.full_dirty {
            self.mark_visual_dirty(visual_id, true);
        }
    }

    pub fn visual_set_drop_shadow(
        &mut self,
        visual_id: u32,
        dx: f32,
        dy: f32,
        blur: f32,
        rgba8: u32,
    ) {
        let new_shadow = if rgba8 == 0 {
            None
        } else {
            Some(VisualDropShadow {
                dx,
                dy,
                blur: blur.max(0.0),
                color: unpack_rgba8(rgba8),
            })
        };
        if let Some(v) = self.visuals.get(&visual_id) {
            let same = match (v.drop_shadow, new_shadow) {
                (None, None) => true,
                (Some(a), Some(b)) => a.dx == b.dx && a.dy == b.dy && a.blur == b.blur && a.color == b.color,
                _ => false,
            };
            if same {
                return;
            }
        }
        self.render_steps_valid = false;
        self.mark_visual_dirty(visual_id, true);
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            v.drop_shadow = new_shadow;
        }
        if !self.full_dirty {
            self.mark_visual_dirty(visual_id, true);
        }
    }

    pub fn set_clear_color(&mut self, rgba8: u32) {
        let color = unpack_rgba8(rgba8);
        if self.clear_color != color {
            self.clear_color = color;
            self.mark_full_dirty();
        }
    }

    pub fn push_draw_cmd(&mut self, cmd: DrawCmd) {
        if let Some(vid) = self.recording_visual {
            if let Some(v) = self.visuals.get_mut(&vid) {
                v.draw_list.push(cmd);
            }
        } else {
            self.immediate_draws.push(cmd);
            self.mark_full_dirty();
        }
    }

    // ---- Animations ----

    #[allow(clippy::too_many_arguments)]
    pub fn start_scalar_animation(
        &mut self,
        visual_id: u32,
        property_id: u32,
        from: f32,
        to: f32,
        duration_sec: f64,
        easing_kind: u32,
    ) -> FerroHostStatus {
        if !self.visuals.contains_key(&visual_id) || property_id == FERRO_HOST_ANIM_PROP_ALL {
            set_last_error("invalid visual_id or animation property_id");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        self.animations
            .retain(|a| !(a.visual_id == visual_id && a.property_id == property_id));
        self.animations.push(ActiveAnimation {
            visual_id,
            property_id,
            start_time: None,
            kind: AnimKind::Scalar {
                from,
                to,
                duration_sec: duration_sec.max(0.0),
                easing: easing_kind,
            },
        });
        FERRO_HOST_OK
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_spring_animation(
        &mut self,
        visual_id: u32,
        property_id: u32,
        from: f32,
        to: f32,
        initial_velocity: f32,
        stiffness: f32,
        damping: f32,
        mass: f32,
    ) -> FerroHostStatus {
        if !self.visuals.contains_key(&visual_id) || property_id == FERRO_HOST_ANIM_PROP_ALL {
            set_last_error("invalid visual_id or animation property_id");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        self.animations
            .retain(|a| !(a.visual_id == visual_id && a.property_id == property_id));
        self.animations.push(ActiveAnimation {
            visual_id,
            property_id,
            start_time: None,
            kind: AnimKind::Spring {
                from,
                to,
                initial_velocity,
                stiffness,
                damping,
                mass,
            },
        });
        FERRO_HOST_OK
    }

    pub fn stop_animation(&mut self, visual_id: u32, property_id: u32) -> FerroHostStatus {
        if property_id == FERRO_HOST_ANIM_PROP_ALL {
            self.animations.retain(|a| a.visual_id != visual_id);
        } else {
            self.animations
                .retain(|a| !(a.visual_id == visual_id && a.property_id == property_id));
        }
        FERRO_HOST_OK
    }

    fn tick_animations(&mut self, timestamp_sec: f64) -> u32 {
        if self.animations.is_empty() {
            return 0;
        }
        let mut updates: SmallVec<[(u32, u32, f32); 16]> = SmallVec::new();
        let mut i = 0;
        while i < self.animations.len() {
            let (val, finished) = self.animations[i].evaluate(timestamp_sec);
            let vid = self.animations[i].visual_id;
            let prop = self.animations[i].property_id;
            updates.push((vid, prop, val));
            if finished {
                self.animations.swap_remove(i);
            } else {
                i += 1;
            }
        }
        for (vid, prop, val) in updates {
            self.apply_animated_property(vid, prop, val);
        }
        self.animations.len() as u32
    }

    fn apply_animated_property(&mut self, visual_id: u32, property_id: u32, value: f32) {
        self.mark_visual_dirty(visual_id, true);
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            match property_id {
                FERRO_HOST_ANIM_PROP_X => v.bounds.x = value as f64,
                FERRO_HOST_ANIM_PROP_Y => v.bounds.y = value as f64,
                FERRO_HOST_ANIM_PROP_WIDTH => v.bounds.width = (value as f64).max(0.0),
                FERRO_HOST_ANIM_PROP_HEIGHT => v.bounds.height = (value as f64).max(0.0),
                FERRO_HOST_ANIM_PROP_OPACITY => v.opacity = value.clamp(0.0, 1.0),
                FERRO_HOST_ANIM_PROP_TRANSLATE_X => v.transform.m31 = value as f64,
                FERRO_HOST_ANIM_PROP_TRANSLATE_Y => v.transform.m32 = value as f64,
                FERRO_HOST_ANIM_PROP_SCALE_X => v.transform.m11 = value as f64,
                FERRO_HOST_ANIM_PROP_SCALE_Y => v.transform.m22 = value as f64,
                FERRO_HOST_ANIM_PROP_ROTATION_RAD => {
                    let tx = v.transform.m31;
                    let ty = v.transform.m32;
                    let sx = v.transform.m11.hypot(v.transform.m12);
                    let sy = v.transform.m21.hypot(v.transform.m22);
                    let sx = if sx > 1e-6 { sx } else { 1.0 };
                    let sy = if sy > 1e-6 { sy } else { 1.0 };
                    let (sin_r, cos_r) = (value as f64).sin_cos();
                    v.transform = Matrix::new(
                        sx * cos_r,
                        sx * sin_r,
                        -sy * sin_r,
                        sy * cos_r,
                        tx,
                        ty,
                    );
                }
                _ => {}
            }
        }
        let opacity_changed = property_id == FERRO_HOST_ANIM_PROP_OPACITY;
        if !self.full_dirty {
            self.mark_visual_dirty(visual_id, true);
        }
        if !self.try_update_leaf_in_place(visual_id, opacity_changed) {
            self.render_steps_valid = false;
        }
    }

    // ---- Rendering Pipeline (Dirty Rects + Occlusion Culling + IDrawingContextImpl) ----

    pub fn render_frame(
        &mut self,
        compositor: &HostCompositor,
        timestamp_sec: f64,
    ) -> Result<FerroHostFrameStats, FerroHostStatus> {
        let start_instant = Instant::now();

        let current_bmp_epoch = bitmap_mutation_epoch();
        if current_bmp_epoch != self.last_bitmap_mutation_epoch {
            self.last_bitmap_mutation_epoch = current_bmp_epoch;
            let mut bmp_visuals: SmallVec<[u32; 8]> = SmallVec::new();
            self.visuals.for_each(|vid, v| {
                let uses_bitmap = v.display_list.is_some()
                    || v.draw_list.iter().any(|c| {
                        matches!(
                            c,
                            DrawCmd::Bitmap { .. }
                                | DrawCmd::PushOpacityMaskBitmap { .. }
                                | DrawCmd::DisplayList { .. }
                        )
                    });
                if uses_bitmap {
                    bmp_visuals.push(vid);
                }
            });
            for vid in bmp_visuals {
                if let Some(v) = self.visuals.get_mut(&vid) {
                    v.content_dirty = true;
                }
                self.mark_visual_dirty(vid, false);
            }
        }

        let active_animations = self.tick_animations(timestamp_sec);
        let viewport = self.viewport_pixel_rect();
        let scale = self.scale as f64;

        // Reuse cached painter's-order `render_steps` when scene topology and layout
        // are unchanged (or updated in-place for leaf transform moves).
        let mut render_steps = std::mem::take(&mut self.scratch_render_steps);
        let mut step_grid = std::mem::take(&mut self.step_grid);
        let mut culled_count;
        let total_draw_visuals;
        let unoccluded_draw_visuals;
        if self.render_steps_valid {
            culled_count = self.cached_culled_count;
            total_draw_visuals = self.cached_total_draw_visuals;
            unoccluded_draw_visuals = self.cached_unoccluded_draw_visuals;
        } else {
            render_steps.clear();
            let mut visited = std::mem::take(&mut self.scratch_visited);
            visited.clear();
            let mut bounds_updates = std::mem::take(&mut self.scratch_bounds_updates);
            bounds_updates.clear();
            culled_count = 0u32;

            if let Some(root_id) = self.root_visual {
                let _ = collect_visuals_imm(
                    &self.visuals,
                    root_id,
                    Matrix::IDENTITY,
                    None,
                    true,
                    1.0,
                    0,
                    scale,
                    &viewport,
                    &mut visited,
                    &mut render_steps,
                    &mut bounds_updates,
                    &mut culled_count,
                );
            }
            for &(vid, world_t, last_wb) in &bounds_updates {
                if let Some(v) = self.visuals.get_mut(&vid) {
                    v.cached_world_transform = world_t;
                    v.last_world_bounds = last_wb;
                }
            }
            self.scratch_visited = visited;
            self.scratch_bounds_updates = bounds_updates;

            // Front-to-back opaque occlusion pass using reusable Y-X banded `PixelRegion`.
            // Nodes inside isolated compositor groups are never marked as global occluders.
            if compositor.enable_occlusion && !render_steps.is_empty() {
                self.scratch_occluded.clear();
                for step in render_steps.iter_mut().rev() {
                    if let PreparedStep::DrawVisual(item) = step {
                        if let Some(wb) = item.world_pixel_bounds {
                            if !self.scratch_occluded.is_empty() && self.scratch_occluded.contains_rect(wb) {
                                item.occluded = true;
                                culled_count += 1;
                                continue;
                            }
                        }
                        if let Some(opaque_rect) = item.opaque_occluder_rect {
                            if self.scratch_occluded.rect_count() < 64 {
                                self.scratch_occluded.add_rect(opaque_rect);
                            }
                        }
                    }
                }
            }

            let mut step_index = std::mem::take(&mut self.scratch_step_index);
            step_index.clear();
            let mut draw_count = 0u32;
            let mut unoccluded_count = 0u32;
            for (idx, step) in render_steps.iter().enumerate() {
                if let PreparedStep::DrawVisual(item) = step {
                    step_index.insert(item.visual_id, idx);
                    draw_count += 1;
                    if !item.occluded {
                        unoccluded_count += 1;
                    }
                }
            }
            // Defer spatial grid rebuild until a partial dirty-rect pass actually needs it.
            step_grid.mark_dirty();
            self.scratch_step_index = step_index;
            self.cached_culled_count = culled_count;
            self.cached_total_draw_visuals = draw_count;
            self.cached_unoccluded_draw_visuals = unoccluded_count;
            total_draw_visuals = draw_count;
            unoccluded_draw_visuals = unoccluded_count;
            self.render_steps_valid = true;
        }

        // Clip dirty region to viewport and decide full vs incremental dirty-rect pass.
        self.dirty_region.intersect_rect(viewport);
        if self.dirty_region.rect_count() > compositor.max_dirty_rects {
            let collapsed = self.dirty_region.bounds_pixel_rect();
            self.dirty_region.set_rect(collapsed);
        }

        let has_valid_retained_layer = match &self.backing {
            TargetBacking::Window {
                retained_layer: Some(layer),
                retained_layer_size,
                ..
            } => {
                *retained_layer_size == (self.physical_width, self.physical_height)
                    && !layer.is_corrupted()
            }
            _ => false,
        };

        let target_retains = match &self.backing {
            TargetBacking::Offscreen(_) => true,
            TargetBacking::Detached => false,
            TargetBacking::Window { shadow_offscreen: Some(_), .. } => true,
            TargetBacking::Window { shadow_offscreen: None, .. } => {
                self.last_frame_retained || has_valid_retained_layer
            }
        };

        let dirty_area_exceeds_threshold = if !self.full_dirty && !self.dirty_region.is_empty() {
            let vp_area = (viewport.width as i64).max(0) * (viewport.height as i64).max(0);
            if vp_area > 0 {
                let dirty_area: i64 = self
                    .dirty_region
                    .rects()
                    .map(|r| (r.width as i64).max(0) * (r.height as i64).max(0))
                    .sum();
                dirty_area * 100 >= vp_area * 65
            } else {
                false
            }
        } else {
            false
        };

        let need_full = !self.has_rendered_once
            || self.full_dirty
            || compositor.force_full_redraw
            || !compositor.enable_dirty_rects
            || !target_retains
            || !self.immediate_draws.is_empty()
            || dirty_area_exceeds_threshold
            || self.dirty_region.contains_rect(viewport);

        // Fast skip when nothing changed on a retained target.
        if !need_full && self.dirty_region.is_empty() {
            self.scratch_render_steps = render_steps;
            self.step_grid = step_grid;
            let stats = FerroHostFrameStats {
                dirty_rect_count: 0,
                visuals_rendered: 0,
                visuals_culled: culled_count + total_draw_visuals,
                draw_ops_executed: 0,
                frame_time_us: start_instant.elapsed().as_micros().min(u64::MAX as u128) as u64,
                active_animations,
                full_redraw: 0,
            };
            self.last_stats = stats;
            return Ok(stats);
        }

        let dirty_rects: SmallVec<[PixelRect; 16]> = if need_full {
            let mut v = SmallVec::new();
            v.push(viewport);
            v
        } else {
            self.dirty_region.rects().collect()
        };

        let mut visuals_rendered = 0u32;
        let mut draw_ops_executed = 0u32;
        let mut dirty_culled = 0u32;

        // Render into active target backing(s).
        let clear_color = self.clear_color;
        let renderer_clone = self.renderer.clone();
        let immediate_draws = std::mem::take(&mut self.immediate_draws);
        let logical_w = self.physical_width as f64 / scale;
        let logical_h = self.physical_height as f64 / scale;

        let mut rendered_ids = std::mem::take(&mut self.scratch_rendered_ids);
        let mut scratch_quads = std::mem::take(&mut self.scratch_quads);
        let mut replay_caches = std::mem::replace(&mut self.replay_caches, ReplayCaches::new());
        let pending_scroll_moves = std::mem::take(&mut self.pending_scroll_moves);
        let mut scroll_fallback_rects: SmallVec<[PixelRect; 4]> = SmallVec::new();

        // Execute queued scroll-blit pixel moves on retained GPU layers before the dirty pass.
        if !need_full && !pending_scroll_moves.is_empty() {
            let moved_ok = match &self.backing {
                TargetBacking::Window {
                    retained_layer: Some(layer),
                    retained_layer_size,
                    ..
                } if *retained_layer_size == (self.physical_width, self.physical_height)
                    && !layer.is_corrupted() =>
                {
                    layer.move_pixels(&pending_scroll_moves)
                }
                _ => false,
            };
            if !moved_ok {
                for m in &pending_scroll_moves {
                    scroll_fallback_rects.push(PixelRect::new(
                        m.area.left,
                        m.area.top,
                        (m.area.right - m.area.left).max(0),
                        (m.area.bottom - m.area.top).max(0),
                    ));
                }
            }
        }
        let dirty_rects: SmallVec<[PixelRect; 16]> = if !scroll_fallback_rects.is_empty() {
            for r in scroll_fallback_rects {
                self.dirty_region.add_rect(r);
            }
            self.dirty_region.intersect_rect(viewport);
            self.dirty_region.rects().collect()
        } else {
            dirty_rects
        };

        // Lazily rebuild the spatial acceleration grid only for partial dirty-rect passes.
        if !need_full && step_grid.dirty {
            step_grid.rebuild(&mut render_steps, viewport);
        }

        let mut render_pass = |ctx: &mut dyn IDrawingContextImpl,
                               visuals: &VisualTable,
                               bounds_order: &mut BoundsOrderIndex,
                               is_full: bool,
                               count_stats: bool,
                               coord_scale: f64| {
            let xform_scale = if (coord_scale - 1.0).abs() > 1e-4 {
                Matrix::create_scale(coord_scale, coord_scale)
            } else {
                Matrix::IDENTITY
            };
            let clip_div = (scale / coord_scale).max(0.25);

            if is_full {
                ctx.clear(clear_color);
                let mut scope_stack: SmallVec<[ScopePushState; 16]> = SmallVec::new();
                for step in &render_steps {
                    match step {
                        PreparedStep::PushClip(clip) => {
                            scope_stack.push(ScopePushState::Clip(push_visual_clip(ctx, clip, xform_scale)));
                        }
                        PreparedStep::PopClip => {
                            if let Some(ScopePushState::Clip(st)) = scope_stack.pop() {
                                pop_visual_clip(ctx, st);
                            }
                        }
                        PreparedStep::PushGroup(group) => {
                            scope_stack.push(ScopePushState::Group(push_visual_group(ctx, group, xform_scale)));
                        }
                        PreparedStep::PopGroup => {
                            if let Some(ScopePushState::Group(st)) = scope_stack.pop() {
                                pop_visual_group(ctx, st);
                            }
                        }
                        PreparedStep::DrawVisual(item) => {
                            if item.occluded {
                                continue;
                            }
                            if let Some(node) = visuals.get(&item.visual_id) {
                                let ops = render_visual_node(
                                    ctx,
                                    &renderer_clone,
                                    node,
                                    item,
                                    xform_scale,
                                    bounds_order,
                                    &mut scratch_quads,
                                    &mut replay_caches,
                                );
                                if count_stats {
                                    visuals_rendered += 1;
                                    draw_ops_executed += ops;
                                }
                            }
                        }
                    }
                }
                while let Some(state) = scope_stack.pop() {
                    pop_scope(ctx, state);
                }
            } else if dirty_rects.len() > 1
                && (clip_div - 1.0).abs() < 1e-4
                && renderer_clone.render_interface().supports_regions()
            {
                // Single-pass region-clipped dirty render (eliminates O(D * V) double-replay
                // across dirty bands; live HiDPI retained layers run with `clip_div == 1.0`).
                rendered_ids.clear();
                let region = renderer_clone.render_interface().create_region();
                let mut dirty_union: Option<PixelRect> = None;
                ctx.set_transform(Matrix::IDENTITY);
                for &dr in &dirty_rects {
                    region.add_rect(LtrbPixelRect::new(
                        dr.x,
                        dr.y,
                        dr.x.saturating_add(dr.width),
                        dr.y.saturating_add(dr.height),
                    ));
                    dirty_union = union_opt_pixel_rects(dirty_union, Some(dr));
                    let logical_dr = Rect::new(
                        dr.x as f64 / clip_div,
                        dr.y as f64 / clip_div,
                        dr.width as f64 / clip_div,
                        dr.height as f64 / clip_div,
                    );
                    ctx.push_clip(logical_dr);
                    ctx.draw_color(clear_color, BitmapBlendingMode::Source);
                    ctx.pop_clip();
                }
                let union_bounds = dirty_union.unwrap_or(viewport);
                ctx.push_clip_region(&*region);
                if step_grid.active {
                    let mut grid_hits = std::mem::take(&mut step_grid.scratch_hits);
                    step_grid.query_rects_into(&dirty_rects, &mut grid_hits);
                    let mut active_scopes: SmallVec<[(usize, ScopePushState); 8]> = SmallVec::new();
                    for &uid in &grid_hits {
                        let unit = &step_grid.units[uid as usize];
                        let unit_intersects = unit
                            .bounds
                            .map(|b| {
                                pixel_rects_intersect(b, union_bounds)
                                    && dirty_rects.iter().any(|&dr| pixel_rects_intersect(b, dr))
                            })
                            .unwrap_or(true);
                        if !unit_intersects {
                            continue;
                        }
                        reconcile_scopes(ctx, &render_steps, xform_scale, &mut active_scopes, &unit.enclosing_scopes);
                        replay_step_range_dirty_multi(
                            ctx,
                            &renderer_clone,
                            visuals,
                            &render_steps,
                            unit.start,
                            unit.end,
                            union_bounds,
                            &dirty_rects,
                            xform_scale,
                            bounds_order,
                            &mut scratch_quads,
                            &mut replay_caches,
                            count_stats,
                            &mut rendered_ids,
                            &mut draw_ops_executed,
                        );
                    }
                    while let Some((_, state)) = active_scopes.pop() {
                        pop_scope(ctx, state);
                    }
                    step_grid.scratch_hits = grid_hits;
                } else {
                    let mut scope_stack: SmallVec<[ScopePushState; 16]> = SmallVec::new();
                    let mut idx = 0usize;
                    while idx < render_steps.len() {
                        match &render_steps[idx] {
                            PreparedStep::PushClip(clip) => {
                                let intersects = clip
                                    .subtree_pixel_bounds
                                    .map(|sb| {
                                        pixel_rects_intersect(sb, union_bounds)
                                            && dirty_rects.iter().any(|&dr| pixel_rects_intersect(sb, dr))
                                    })
                                    .unwrap_or(true);
                                if !intersects {
                                    idx = clip.pop_index + 1;
                                    continue;
                                }
                                scope_stack.push(ScopePushState::Clip(push_visual_clip(ctx, clip, xform_scale)));
                            }
                            PreparedStep::PopClip => {
                                if let Some(ScopePushState::Clip(st)) = scope_stack.pop() {
                                    pop_visual_clip(ctx, st);
                                }
                            }
                            PreparedStep::PushGroup(group) => {
                                let intersects = group
                                    .subtree_pixel_bounds
                                    .map(|sb| {
                                        pixel_rects_intersect(sb, union_bounds)
                                            && dirty_rects.iter().any(|&dr| pixel_rects_intersect(sb, dr))
                                    })
                                    .unwrap_or(true);
                                if !intersects {
                                    idx = group.pop_index + 1;
                                    continue;
                                }
                                scope_stack.push(ScopePushState::Group(push_visual_group(ctx, group, xform_scale)));
                            }
                            PreparedStep::PopGroup => {
                                if let Some(ScopePushState::Group(st)) = scope_stack.pop() {
                                    pop_visual_group(ctx, st);
                                }
                            }
                            PreparedStep::DrawVisual(item) => {
                                if !item.occluded {
                                    let intersects = item
                                        .world_pixel_bounds
                                        .map(|wb| {
                                            pixel_rects_intersect(wb, union_bounds)
                                                && dirty_rects.iter().any(|&dr| pixel_rects_intersect(wb, dr))
                                        })
                                        .unwrap_or(true);
                                    if intersects {
                                        if let Some(node) = visuals.get(&item.visual_id) {
                                            let ops = render_visual_node(
                                                ctx,
                                                &renderer_clone,
                                                node,
                                                item,
                                                xform_scale,
                                                bounds_order,
                                                &mut scratch_quads,
                                                &mut replay_caches,
                                            );
                                            if count_stats {
                                                rendered_ids.insert(item.visual_id);
                                                draw_ops_executed += ops;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        idx += 1;
                    }
                    while let Some(state) = scope_stack.pop() {
                        pop_scope(ctx, state);
                    }
                }
                ctx.pop_clip();
                if count_stats {
                    visuals_rendered = rendered_ids.len() as u32;
                    dirty_culled = unoccluded_draw_visuals.saturating_sub(visuals_rendered);
                }
            } else {
                rendered_ids.clear();
                for &dr in &dirty_rects {
                    let logical_dr = Rect::new(
                        dr.x as f64 / clip_div,
                        dr.y as f64 / clip_div,
                        dr.width as f64 / clip_div,
                        dr.height as f64 / clip_div,
                    );
                    ctx.set_transform(Matrix::IDENTITY);
                    ctx.push_clip(logical_dr);
                    ctx.draw_color(clear_color, BitmapBlendingMode::Source);

                    if step_grid.active {
                        let single = [dr];
                        let mut grid_hits = std::mem::take(&mut step_grid.scratch_hits);
                        step_grid.query_rects_into(&single, &mut grid_hits);
                        let mut active_scopes: SmallVec<[(usize, ScopePushState); 8]> = SmallVec::new();
                        for &uid in &grid_hits {
                            let unit = &step_grid.units[uid as usize];
                            let unit_intersects = unit
                                .bounds
                                .map(|b| pixel_rects_intersect(b, dr))
                                .unwrap_or(true);
                            if !unit_intersects {
                                continue;
                            }
                            reconcile_scopes(ctx, &render_steps, xform_scale, &mut active_scopes, &unit.enclosing_scopes);
                            replay_step_range_dirty_multi(
                                ctx,
                                &renderer_clone,
                                visuals,
                                &render_steps,
                                unit.start,
                                unit.end,
                                dr,
                                &single,
                                xform_scale,
                                bounds_order,
                                &mut scratch_quads,
                                &mut replay_caches,
                                count_stats,
                                &mut rendered_ids,
                                &mut draw_ops_executed,
                            );
                        }
                        while let Some((_, state)) = active_scopes.pop() {
                            pop_scope(ctx, state);
                        }
                        step_grid.scratch_hits = grid_hits;
                    } else {
                        let mut scope_stack: SmallVec<[ScopePushState; 16]> = SmallVec::new();
                        let mut idx = 0usize;
                        while idx < render_steps.len() {
                            match &render_steps[idx] {
                                PreparedStep::PushClip(clip) => {
                                    let intersects_dirty = clip
                                        .subtree_pixel_bounds
                                        .map(|sb| pixel_rects_intersect(sb, dr))
                                        .unwrap_or(true);
                                    if !intersects_dirty {
                                        idx = clip.pop_index + 1;
                                        continue;
                                    }
                                    scope_stack.push(ScopePushState::Clip(push_visual_clip(ctx, clip, xform_scale)));
                                }
                                PreparedStep::PopClip => {
                                    if let Some(ScopePushState::Clip(st)) = scope_stack.pop() {
                                        pop_visual_clip(ctx, st);
                                    }
                                }
                                PreparedStep::PushGroup(group) => {
                                    let intersects_dirty = group
                                        .subtree_pixel_bounds
                                        .map(|sb| pixel_rects_intersect(sb, dr))
                                        .unwrap_or(true);
                                    if !intersects_dirty {
                                        idx = group.pop_index + 1;
                                        continue;
                                    }
                                    scope_stack.push(ScopePushState::Group(push_visual_group(ctx, group, xform_scale)));
                                }
                                PreparedStep::PopGroup => {
                                    if let Some(ScopePushState::Group(st)) = scope_stack.pop() {
                                        pop_visual_group(ctx, st);
                                    }
                                }
                                PreparedStep::DrawVisual(item) => {
                                    if !item.occluded {
                                        let intersects_dirty = item
                                            .world_pixel_bounds
                                            .map(|wb| pixel_rects_intersect(wb, dr))
                                            .unwrap_or(true);
                                        if intersects_dirty {
                                            if let Some(node) = visuals.get(&item.visual_id) {
                                                let ops = render_visual_node(
                                                    ctx,
                                                    &renderer_clone,
                                                    node,
                                                    item,
                                                    xform_scale,
                                                    bounds_order,
                                                    &mut scratch_quads,
                                                    &mut replay_caches,
                                                );
                                                if count_stats {
                                                    rendered_ids.insert(item.visual_id);
                                                    draw_ops_executed += ops;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            idx += 1;
                        }
                        while let Some(state) = scope_stack.pop() {
                            pop_scope(ctx, state);
                        }
                    }
                    ctx.pop_clip();
                }
                if count_stats {
                    visuals_rendered = rendered_ids.len() as u32;
                    dirty_culled = unoccluded_draw_visuals.saturating_sub(visuals_rendered);
                }
            }

            // Replay any immediate-mode overlay commands submitted outside visual draw lists.
            if !immediate_draws.is_empty() {
                ctx.set_transform(xform_scale);
                let ops = replay_draw_list(
                    ctx,
                    &renderer_clone,
                    &immediate_draws,
                    Rect::new(0.0, 0.0, logical_w, logical_h),
                    bounds_order,
                    &mut scratch_quads,
                    &mut replay_caches,
                );
                if count_stats {
                    draw_ops_executed += ops;
                }
            }
        };

        let mut reported_full_redraw = need_full;
        let phys_w = self.physical_width;
        let phys_h = self.physical_height;
        let render_result = match &mut self.backing {
            TargetBacking::Offscreen(offscreen) => {
                let mut ctx = offscreen.raw_bitmap().create_drawing_context();
                render_pass(&mut *ctx, &self.visuals, &mut self.bounds_order, need_full, true, 1.0);
                ctx.dispose();
                Ok(())
            }
            TargetBacking::Detached => {
                reported_full_redraw = false;
                Ok(())
            }
            TargetBacking::Window {
                surface,
                shadow_offscreen,
                retained_layer,
                retained_layer_size,
                ..
            } => {
                match surface.begin_frame() {
                    Ok(mut frame) => {
                        let frame_retained = frame.properties().previous_frame_is_retained;
                        let want_retained_layer = !frame_retained
                            && compositor.enable_dirty_rects
                            && !compositor.force_full_redraw
                            && phys_w > 0
                            && phys_h > 0;

                        if want_retained_layer {
                            let layer_stale = *retained_layer_size != (phys_w, phys_h)
                                || retained_layer.as_ref().is_none_or(|l| l.is_corrupted());
                            let mut effective_full = need_full;
                            if layer_stale {
                                if let Some(old) = retained_layer.take() {
                                    old.dispose();
                                }
                                let created = frame.raw_context().create_layer(PixelSize::new(
                                    phys_w as i32,
                                    phys_h as i32,
                                ));
                                *retained_layer = Some(created);
                                *retained_layer_size = (phys_w, phys_h);
                                effective_full = true;
                            }
                            reported_full_redraw = effective_full;

                            if let Some(layer) = retained_layer.as_ref() {
                                // `IDrawingContextLayerImpl::create_drawing_context` operates in
                                // physical pixel space (`scale_drawing_to_dpi = false`) across all
                                // FerroUI render backends (matching `ServerCompositionTarget`), so
                                // logical visual coordinates always scale by `self.scale`.
                                let mut layer_ctx = layer.create_drawing_context();
                                render_pass(
                                    &mut *layer_ctx,
                                    &self.visuals,
                                    &mut self.bounds_order,
                                    effective_full,
                                    shadow_offscreen.is_none(),
                                    scale,
                                );
                                layer_ctx.dispose();

                                let frame_ctx = frame.raw_context();
                                frame_ctx.set_transform(Matrix::IDENTITY);
                                let blits = layer.can_blit();
                                if !(blits && layer.blit_replacing(frame_ctx)) {
                                    frame_ctx.clear(Color::from_argb(0, 0, 0, 0));
                                    if blits {
                                        layer.blit(frame_ctx);
                                    } else {
                                        let rect = Rect::new(0.0, 0.0, phys_w as f64, phys_h as f64);
                                        frame_ctx.draw_bitmap(&**layer, 1.0, rect, rect);
                                    }
                                }
                            }
                        } else {
                            if let Some(old) = retained_layer.take() {
                                old.dispose();
                                *retained_layer_size = (0, 0);
                            }
                            let effective_full = need_full || !frame_retained;
                            reported_full_redraw = effective_full;
                            // `IRenderTarget::try_create_drawing_context` also operates in physical
                            // pixel space (`scale_drawing_to_dpi = false`) across all FerroUI render
                            // backends (matching `ServerCompositionTarget::render_root_to_context_with_clip`).
                            render_pass(
                                frame.raw_context(),
                                &self.visuals,
                                &mut self.bounds_order,
                                effective_full,
                                shadow_offscreen.is_none(),
                                scale,
                            );
                        }
                        frame.present();
                        self.last_frame_retained = frame_retained;

                        if let Some(offscreen) = shadow_offscreen.as_ref() {
                            let mut ctx = offscreen.raw_bitmap().create_drawing_context();
                            render_pass(&mut *ctx, &self.visuals, &mut self.bounds_order, need_full, true, 1.0);
                            ctx.dispose();
                        }
                        Ok(())
                    }
                    Err(err) => {
                        set_last_error(format!("begin_frame failed: {err}"));
                        Err(FERRO_HOST_ERR_BACKEND_ERROR)
                    }
                }
            }
        };

        // Always restore reusable scratch buffers before returning.
        self.scratch_render_steps = render_steps;
        self.step_grid = step_grid;
        self.scratch_rendered_ids = rendered_ids;
        self.scratch_quads = scratch_quads;
        self.replay_caches = replay_caches;

        render_result?;

        // Reset dirty flags after successful render.
        self.has_rendered_once = true;
        self.full_dirty = false;
        self.dirty_mutation_count = 0;
        self.dirty_region.clear();

        let stats = FerroHostFrameStats {
            dirty_rect_count: dirty_rects.len() as u32,
            visuals_rendered,
            visuals_culled: culled_count + dirty_culled,
            draw_ops_executed,
            frame_time_us: start_instant.elapsed().as_micros().min(u64::MAX as u128) as u64,
            active_animations,
            full_redraw: u32::from(reported_full_redraw),
        };
        self.last_stats = stats;
        Ok(stats)
    }

    // ---- Exact Front-to-Back Native Hit-Testing ----

    pub fn hit_test_point(
        &self,
        x: f32,
        y: f32,
        out_hits: *mut FerroHostHitResult,
        cap: u32,
        out_count: *mut u32,
    ) -> FerroHostStatus {
        let mut hits: SmallVec<[FerroHostHitResult; 16]> = SmallVec::new();
        let mut visited: FxHashSet<u32> = FxHashSet::default();
        if let Some(root_id) = self.root_visual {
            self.hit_test_recursive(
                root_id,
                Point::new(x as f64, y as f64),
                Matrix::IDENTITY,
                1.0,
                &mut visited,
                &mut hits,
            );
        }
        let total = hits.len().min(u32::MAX as usize) as u32;
        if !out_count.is_null() {
            // SAFETY: Caller supplies writable `out_count`.
            unsafe { *out_count = total };
        }
        if !out_hits.is_null() && cap > 0 {
            let n = hits.len().min(cap as usize);
            for (i, hit) in hits.iter().take(n).enumerate() {
                // SAFETY: `i < cap` and caller guarantees `out_hits` has `cap` elements.
                unsafe { out_hits.add(i).write(*hit) };
            }
        }
        FERRO_HOST_OK
    }

    fn hit_test_recursive(
        &self,
        visual_id: u32,
        world_pt: Point,
        parent_world: Matrix,
        parent_opacity: f32,
        visited: &mut FxHashSet<u32>,
        out: &mut SmallVec<[FerroHostHitResult; 16]>,
    ) {
        if !visited.insert(visual_id) {
            return;
        }
        let Some(v) = self.visuals.get(&visual_id) else {
            return;
        };
        let eff_opacity = parent_opacity * v.opacity;
        if !v.visible || eff_opacity <= 0.0 {
            return;
        }

        let world = v.local_to_parent_matrix() * parent_world;
        let Some(inv) = world.try_invert() else {
            return;
        };
        let local_pt = inv.transform(world_pt);

        // Clip test prunes both this visual AND its entire subtree.
        if let Some((clip, rx, ry)) = v.clip_rect {
            if !point_in_rounded_rect(local_pt, clip, rx as f64, ry as f64) {
                return;
            }
        }
        if let Some(ref geom) = v.clip_geometry {
            if !geom.fill_contains(local_pt) {
                return;
            }
        }

        // Front-to-back: visit children in REVERSE painter's order (highest z_index first).
        for &(child_id, _) in v.children.iter().rev() {
            self.hit_test_recursive(child_id, world_pt, world, eff_opacity, visited, out);
        }

        // Test this visual's local bounds `[0, bounds.width] x [0, bounds.height]`.
        if v.hit_test_visible
            && v.bounds.width > 0.0
            && v.bounds.height > 0.0
            && local_pt.x >= 0.0
            && local_pt.x <= v.bounds.width
            && local_pt.y >= 0.0
            && local_pt.y <= v.bounds.height
        {
            out.push(FerroHostHitResult {
                visual_id: v.id,
                _pad: 0,
                user_tag: v.user_tag,
                local_x: local_pt.x as f32,
                local_y: local_pt.y as f32,
            });
        }
    }

    // ---- Pixel Readback & PNG Export ----

    fn readable_offscreen(&self) -> Option<&OffscreenTarget> {
        match &self.backing {
            TargetBacking::Offscreen(off) => Some(off),
            TargetBacking::Detached => None,
            TargetBacking::Window { shadow_offscreen, .. } => shadow_offscreen.as_ref(),
        }
    }

    fn capture_live_window_snapshot(&mut self) -> OffscreenTarget {
        let s = self.scale.max(0.25) as f64;
        let dpi = Vector::new(96.0 * s, 96.0 * s);
        let offscreen = self.renderer.create_offscreen_with_dpi(
            PixelSize::new(self.physical_width.max(1) as i32, self.physical_height.max(1) as i32),
            dpi,
        );
        let viewport = self.viewport_pixel_rect();
        let mut render_steps: Vec<PreparedStep> = Vec::new();
        let mut culled_count = 0u32;
        let mut visited = DenseIdSet::new();
        let mut bounds_updates: Vec<(u32, Matrix, Option<PixelRect>)> = Vec::new();
        if let Some(root_id) = self.root_visual {
            let _ = collect_visuals_imm(
                &self.visuals,
                root_id,
                Matrix::IDENTITY,
                None,
                true,
                1.0,
                0,
                s,
                &viewport,
                &mut visited,
                &mut render_steps,
                &mut bounds_updates,
                &mut culled_count,
            );
        }
        let renderer_clone = self.renderer.clone();
        let clear_color = self.clear_color;
        let mut ctx = offscreen.raw_bitmap().create_drawing_context();
        ctx.clear(clear_color);
        let mut scope_stack: SmallVec<[ScopePushState; 16]> = SmallVec::new();
        let mut scratch_quads = std::mem::take(&mut self.scratch_quads);
        let mut replay_caches = std::mem::take(&mut self.replay_caches);
        for step in &render_steps {
            match step {
                PreparedStep::PushClip(clip) => {
                    scope_stack.push(ScopePushState::Clip(push_visual_clip(&mut *ctx, clip, Matrix::IDENTITY)));
                }
                PreparedStep::PopClip => {
                    if let Some(ScopePushState::Clip(st)) = scope_stack.pop() {
                        pop_visual_clip(&mut *ctx, st);
                    }
                }
                PreparedStep::PushGroup(group) => {
                    scope_stack.push(ScopePushState::Group(push_visual_group(&mut *ctx, group, Matrix::IDENTITY)));
                }
                PreparedStep::PopGroup => {
                    if let Some(ScopePushState::Group(st)) = scope_stack.pop() {
                        pop_visual_group(&mut *ctx, st);
                    }
                }
                PreparedStep::DrawVisual(item) => {
                    if let Some(node) = self.visuals.get(&item.visual_id) {
                        let _ = render_visual_node(
                            &mut *ctx,
                            &renderer_clone,
                            node,
                            item,
                            Matrix::IDENTITY,
                            &mut self.bounds_order,
                            &mut scratch_quads,
                            &mut replay_caches,
                        );
                    }
                }
            }
        }
        while let Some(state) = scope_stack.pop() {
            pop_scope(&mut *ctx, state);
        }
        self.scratch_quads = scratch_quads;
        self.replay_caches = replay_caches;
        ctx.dispose();
        offscreen
    }

    pub fn read_pixels_rgba(
        &mut self,
        out_rgba: *mut u8,
        capacity: u32,
        out_w: *mut u32,
        out_h: *mut u32,
        out_stride: *mut u32,
    ) -> FerroHostStatus {
        let on_demand = if self.readable_offscreen().is_none() {
            Some(self.capture_live_window_snapshot())
        } else {
            None
        };
        let offscreen = on_demand
            .as_ref()
            .or_else(|| self.readable_offscreen())
            .expect("snapshot or offscreen available");
        let buf = offscreen.read_pixels();
        let tight_stride = buf.width.saturating_mul(4);
        let needed = (tight_stride as usize).saturating_mul(buf.height as usize);

        if !out_w.is_null() {
            unsafe { *out_w = buf.width };
        }
        if !out_h.is_null() {
            unsafe { *out_h = buf.height };
        }
        if !out_stride.is_null() {
            unsafe { *out_stride = tight_stride };
        }
        if out_rgba.is_null() || (capacity as usize) < needed {
            return FERRO_HOST_ERR_BUFFER_TOO_SMALL;
        }

        let dst = unsafe { std::slice::from_raw_parts_mut(out_rgba, needed) };
        let is_bgra = buf.format == PixelFormat::BGRA8888;
        for row in 0..(buf.height as usize) {
            let src_start = row * buf.stride;
            let src_end = src_start + (tight_stride as usize);
            let dst_start = row * (tight_stride as usize);
            let dst_end = dst_start + (tight_stride as usize);
            if src_end > buf.pixels.len() {
                break;
            }
            let src_row = &buf.pixels[src_start..src_end];
            let dst_row = &mut dst[dst_start..dst_end];
            if is_bgra {
                for (s, d) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                    d[0] = s[2];
                    d[1] = s[1];
                    d[2] = s[0];
                    d[3] = s[3];
                }
            } else {
                dst_row.copy_from_slice(src_row);
            }
        }
        FERRO_HOST_OK
    }

    pub fn encode_png(
        &mut self,
        out_png: *mut u8,
        capacity: u32,
        out_len: *mut u32,
    ) -> FerroHostStatus {
        let on_demand = if self.readable_offscreen().is_none() {
            Some(self.capture_live_window_snapshot())
        } else {
            None
        };
        let offscreen = on_demand
            .as_ref()
            .or_else(|| self.readable_offscreen())
            .expect("snapshot or offscreen available");
        let bytes = match offscreen.encode_png() {
            Ok(b) => b,
            Err(err) => {
                set_last_error(format!("PNG encode failed: {err}"));
                return FERRO_HOST_ERR_BACKEND_ERROR;
            }
        };
        if !out_len.is_null() {
            unsafe { *out_len = bytes.len().min(u32::MAX as usize) as u32 };
        }
        if out_png.is_null() || (capacity as usize) < bytes.len() {
            return FERRO_HOST_ERR_BUFFER_TOO_SMALL;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_png, bytes.len());
        }
        FERRO_HOST_OK
    }
}

impl Drop for HostTarget {
    fn drop(&mut self) {
        if let TargetBacking::Window { retained_layer, .. } = &mut self.backing {
            if let Some(layer) = retained_layer.take() {
                layer.dispose();
            }
        }
    }
}

// ============================================================================
// Frame Preparation & Drawing Replay Helpers
// ============================================================================

enum PreparedStep {
    PushClip(PreparedClip),
    PopClip,
    PushGroup(PreparedGroup),
    DrawVisual(PreparedVisual),
    PopGroup,
}

struct PreparedClip {
    world_transform: Matrix,
    clip_rect: Option<(Rect, f32, f32)>,
    clip_geometry: Option<Arc<dyn IGeometryImpl>>,
    subtree_pixel_bounds: Option<PixelRect>,
    pop_index: usize,
}

struct ClipPushState {
    pushed_clip: bool,
    pushed_geom_clip: bool,
}

struct PreparedGroup {
    world_transform: Matrix,
    group_local_bounds: Option<Rect>,
    group_opacity: f32,
    is_layer: bool,
    blur_radius: f32,
    drop_shadow: Option<VisualDropShadow>,
    clip_rect: Option<(Rect, f32, f32)>,
    clip_geometry: Option<Arc<dyn IGeometryImpl>>,
    subtree_pixel_bounds: Option<PixelRect>,
    pop_index: usize,
}

struct GroupPushState {
    pushed_clip: bool,
    pushed_geom_clip: bool,
    pushed_layer: bool,
    pushed_compositing_layer: bool,
    pushed_opacity: bool,
    pushed_effects: u32,
}

enum ScopePushState {
    Clip(ClipPushState),
    Group(GroupPushState),
}

struct PreparedVisual {
    visual_id: u32,
    world_transform: Matrix,
    effective_opacity: f32,
    world_pixel_bounds: Option<PixelRect>,
    parent_clip_world: Option<PixelRect>,
    opaque_occluder_rect: Option<PixelRect>,
    occluded: bool,
    handled_by_enclosing_group: bool,
    clip_handled_by_scope: bool,
    has_enclosing_scope: bool,
    grid_unit: u32,
}

const SPATIAL_GRID_COLS: usize = 16;
const SPATIAL_GRID_ROWS: usize = 16;
const SPATIAL_GRID_CELLS: usize = SPATIAL_GRID_COLS * SPATIAL_GRID_ROWS;

struct StepGridUnit {
    start: usize,
    end: usize,
    bounds: Option<PixelRect>,
    enclosing_scopes: SmallVec<[usize; 6]>,
}

/// Uniform 16x16 spatial acceleration grid over flattened `PreparedStep`s so dirty-rect passes
/// on massive retained visual trees (e.g. 350k+ visuals) query only the intersecting cells in
/// O(dirty visuals) instead of linearly scanning every step in the scene.
struct StepSpatialGrid {
    active: bool,
    dirty: bool,
    vp_w: i32,
    vp_h: i32,
    units: Vec<StepGridUnit>,
    is_dynamic: Vec<u8>,
    cells: Vec<Vec<u32>>,
    unbounded: Vec<u32>,
    scratch_hits: Vec<u32>,
}

impl Default for StepSpatialGrid {
    fn default() -> Self {
        Self::new()
    }
}

#[inline]
fn spatial_cell_range(r: PixelRect, vp_w: i32, vp_h: i32) -> Option<(usize, usize, usize, usize)> {
    if r.width <= 0 || r.height <= 0 || vp_w <= 0 || vp_h <= 0 {
        return None;
    }
    let x0 = r.x.max(0);
    let y0 = r.y.max(0);
    let x1 = r.x.saturating_add(r.width).min(vp_w);
    let y1 = r.y.saturating_add(r.height).min(vp_h);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let cx0 = ((x0 as i64 * SPATIAL_GRID_COLS as i64) / vp_w as i64)
        .clamp(0, (SPATIAL_GRID_COLS - 1) as i64) as usize;
    let cx1 = (((x1 - 1) as i64 * SPATIAL_GRID_COLS as i64) / vp_w as i64)
        .clamp(0, (SPATIAL_GRID_COLS - 1) as i64) as usize;
    let cy0 = ((y0 as i64 * SPATIAL_GRID_ROWS as i64) / vp_h as i64)
        .clamp(0, (SPATIAL_GRID_ROWS - 1) as i64) as usize;
    let cy1 = (((y1 - 1) as i64 * SPATIAL_GRID_ROWS as i64) / vp_h as i64)
        .clamp(0, (SPATIAL_GRID_ROWS - 1) as i64) as usize;
    Some((cx0, cx1, cy0, cy1))
}

impl StepSpatialGrid {
    fn new() -> Self {
        Self {
            active: false,
            dirty: true,
            vp_w: 0,
            vp_h: 0,
            units: Vec::new(),
            is_dynamic: Vec::new(),
            cells: Vec::new(),
            unbounded: Vec::new(),
            scratch_hits: Vec::new(),
        }
    }

    #[inline]
    fn mark_dirty(&mut self) {
        self.active = false;
        self.dirty = true;
    }

    #[inline]
    fn cell_range(&self, r: PixelRect) -> Option<(usize, usize, usize, usize)> {
        spatial_cell_range(r, self.vp_w, self.vp_h)
    }

    fn insert_unit(&mut self, uid: u32, bounds: Option<PixelRect>) {
        match bounds {
            Some(b) => {
                if let Some((cx0, cx1, cy0, cy1)) = self.cell_range(b) {
                    for cy in cy0..=cy1 {
                        let row = cy * SPATIAL_GRID_COLS;
                        for cx in cx0..=cx1 {
                            self.cells[row + cx].push(uid);
                        }
                    }
                }
            }
            None => {
                if let Some(flag) = self.is_dynamic.get_mut(uid as usize) {
                    *flag = 1;
                }
                self.unbounded.push(uid);
            }
        }
    }

    fn rebuild(&mut self, steps: &mut [PreparedStep], viewport: PixelRect) {
        self.dirty = false;
        self.units.clear();
        self.is_dynamic.clear();
        self.unbounded.clear();
        for cell in &mut self.cells {
            cell.clear();
        }
        if steps.len() <= 1024 || viewport.width <= 0 || viewport.height <= 0 {
            self.active = false;
            return;
        }
        if self.cells.len() != SPATIAL_GRID_CELLS {
            self.cells = (0..SPATIAL_GRID_CELLS).map(|_| Vec::new()).collect();
        }
        self.active = true;
        self.vp_w = viewport.width;
        self.vp_h = viewport.height;

        let max_unit_area = ((viewport.width as i64) * (viewport.height as i64)) / 8;
        let mut scope_stack: SmallVec<[usize; 16]> = SmallVec::new();
        let mut idx = 0usize;
        while idx < steps.len() {
            match &mut steps[idx] {
                PreparedStep::PushClip(clip) => {
                    let sb = clip.subtree_pixel_bounds;
                    let pop_idx = clip.pop_index;
                    let atomic = sb.is_some_and(|b| {
                        (b.width as i64).max(0) * (b.height as i64).max(0) <= max_unit_area
                    }) && pop_idx > idx
                        && pop_idx < steps.len();
                    if atomic {
                        self.units.push(StepGridUnit {
                            start: idx,
                            end: pop_idx,
                            bounds: sb,
                            enclosing_scopes: scope_stack.iter().copied().collect(),
                        });
                        idx = pop_idx + 1;
                    } else {
                        scope_stack.push(idx);
                        idx += 1;
                    }
                }
                PreparedStep::PushGroup(group) => {
                    let sb = group.subtree_pixel_bounds;
                    let pop_idx = group.pop_index;
                    let atomic = sb.is_some_and(|b| {
                        (b.width as i64).max(0) * (b.height as i64).max(0) <= max_unit_area
                    }) && pop_idx > idx
                        && pop_idx < steps.len();
                    if atomic {
                        self.units.push(StepGridUnit {
                            start: idx,
                            end: pop_idx,
                            bounds: sb,
                            enclosing_scopes: scope_stack.iter().copied().collect(),
                        });
                        idx = pop_idx + 1;
                    } else {
                        scope_stack.push(idx);
                        idx += 1;
                    }
                }
                PreparedStep::PopClip | PreparedStep::PopGroup => {
                    scope_stack.pop();
                    idx += 1;
                }
                PreparedStep::DrawVisual(item) => {
                    if !item.occluded {
                        let uid = self.units.len() as u32;
                        item.grid_unit = uid;
                        let wb = item.world_pixel_bounds;
                        self.units.push(StepGridUnit {
                            start: idx,
                            end: idx,
                            bounds: wb,
                            enclosing_scopes: scope_stack.iter().copied().collect(),
                        });
                    }
                    idx += 1;
                }
            }
        }

        let unit_count = self.units.len();
        self.is_dynamic.resize(unit_count, 0);

        #[cfg(not(target_arch = "wasm32"))]
        if unit_count >= 2048 {
            let num_threads = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1)
                .clamp(1, 4);
            if num_threads > 1 {
                let vp_w = self.vp_w;
                let vp_h = self.vp_h;
                let chunk_size = unit_count.div_ceil(num_threads);
                let units = &self.units;
                let partial: Vec<(Vec<Vec<u32>>, Vec<u32>)> = std::thread::scope(|s| {
                    let mut handles = Vec::with_capacity(num_threads);
                    for (chunk_idx, chunk) in units.chunks(chunk_size).enumerate() {
                        let base_uid = (chunk_idx * chunk_size) as u32;
                        handles.push(s.spawn(move || {
                            let mut local_cells: Vec<Vec<u32>> =
                                (0..SPATIAL_GRID_CELLS).map(|_| Vec::new()).collect();
                            let mut local_unbounded: Vec<u32> = Vec::new();
                            for (offset, u) in chunk.iter().enumerate() {
                                let uid = base_uid + offset as u32;
                                match u.bounds {
                                    Some(b) => {
                                        if let Some((cx0, cx1, cy0, cy1)) = spatial_cell_range(b, vp_w, vp_h) {
                                            for cy in cy0..=cy1 {
                                                let row = cy * SPATIAL_GRID_COLS;
                                                for cx in cx0..=cx1 {
                                                    local_cells[row + cx].push(uid);
                                                }
                                            }
                                        }
                                    }
                                    None => local_unbounded.push(uid),
                                }
                            }
                            (local_cells, local_unbounded)
                        }));
                    }
                    handles.into_iter().map(|h| h.join().expect("spatial grid worker")).collect()
                });
                for (local_cells, local_unbounded) in partial {
                    for (dst, src) in self.cells.iter_mut().zip(local_cells.into_iter()) {
                        dst.extend_from_slice(&src);
                    }
                    for uid in local_unbounded {
                        self.is_dynamic[uid as usize] = 1;
                        self.unbounded.push(uid);
                    }
                }
                return;
            }
        }

        for uid in 0..unit_count {
            let bounds = self.units[uid].bounds;
            self.insert_unit(uid as u32, bounds);
        }
    }

    #[inline]
    fn mark_dynamic(&mut self, unit_idx: u32, new_bounds: Option<PixelRect>) {
        let idx = unit_idx as usize;
        if let Some(u) = self.units.get_mut(idx) {
            u.bounds = new_bounds;
        }
        if let Some(flag) = self.is_dynamic.get_mut(idx) {
            if *flag == 0 {
                *flag = 1;
                self.unbounded.push(unit_idx);
                if self.unbounded.len() >= 256 {
                    self.active = false;
                }
            }
        }
    }

    fn query_rects_into(&self, rects: &[PixelRect], out: &mut Vec<u32>) {
        out.clear();
        out.extend_from_slice(&self.unbounded);
        for &r in rects {
            if let Some((cx0, cx1, cy0, cy1)) = self.cell_range(r) {
                for cy in cy0..=cy1 {
                    let row = cy * SPATIAL_GRID_COLS;
                    for cx in cx0..=cx1 {
                        out.extend_from_slice(&self.cells[row + cx]);
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
    }
}

#[inline]
fn reconcile_scopes(
    ctx: &mut dyn IDrawingContextImpl,
    render_steps: &[PreparedStep],
    xform_scale: Matrix,
    active_scopes: &mut SmallVec<[(usize, ScopePushState); 8]>,
    target_scopes: &[usize],
) {
    let mut common = 0usize;
    let max_common = active_scopes.len().min(target_scopes.len());
    while common < max_common && active_scopes[common].0 == target_scopes[common] {
        common += 1;
    }
    while active_scopes.len() > common {
        if let Some((_, state)) = active_scopes.pop() {
            pop_scope(ctx, state);
        }
    }
    for &scope_idx in &target_scopes[common..] {
        match &render_steps[scope_idx] {
            PreparedStep::PushClip(clip) => {
                active_scopes.push((scope_idx, ScopePushState::Clip(push_visual_clip(ctx, clip, xform_scale))));
            }
            PreparedStep::PushGroup(group) => {
                active_scopes.push((scope_idx, ScopePushState::Group(push_visual_group(ctx, group, xform_scale))));
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn replay_step_range_dirty_multi(
    ctx: &mut dyn IDrawingContextImpl,
    renderer: &Renderer,
    visuals: &VisualTable,
    render_steps: &[PreparedStep],
    start: usize,
    end: usize,
    union_bounds: PixelRect,
    dirty_rects: &[PixelRect],
    xform_scale: Matrix,
    bounds_order: &mut BoundsOrderIndex,
    scratch_quads: &mut Vec<UiQuad>,
    replay_caches: &mut ReplayCaches,
    count_stats: bool,
    rendered_ids: &mut DenseIdSet,
    draw_ops_executed: &mut u32,
) {
    let mut scope_stack: SmallVec<[ScopePushState; 8]> = SmallVec::new();
    let mut idx = start;
    while idx <= end {
        match &render_steps[idx] {
            PreparedStep::PushClip(clip) => {
                let intersects = clip
                    .subtree_pixel_bounds
                    .map(|sb| {
                        pixel_rects_intersect(sb, union_bounds)
                            && dirty_rects.iter().any(|&dr| pixel_rects_intersect(sb, dr))
                    })
                    .unwrap_or(true);
                if !intersects {
                    idx = clip.pop_index + 1;
                    continue;
                }
                scope_stack.push(ScopePushState::Clip(push_visual_clip(ctx, clip, xform_scale)));
            }
            PreparedStep::PopClip => {
                if let Some(ScopePushState::Clip(st)) = scope_stack.pop() {
                    pop_visual_clip(ctx, st);
                }
            }
            PreparedStep::PushGroup(group) => {
                let intersects = group
                    .subtree_pixel_bounds
                    .map(|sb| {
                        pixel_rects_intersect(sb, union_bounds)
                            && dirty_rects.iter().any(|&dr| pixel_rects_intersect(sb, dr))
                    })
                    .unwrap_or(true);
                if !intersects {
                    idx = group.pop_index + 1;
                    continue;
                }
                scope_stack.push(ScopePushState::Group(push_visual_group(ctx, group, xform_scale)));
            }
            PreparedStep::PopGroup => {
                if let Some(ScopePushState::Group(st)) = scope_stack.pop() {
                    pop_visual_group(ctx, st);
                }
            }
            PreparedStep::DrawVisual(item) => {
                if !item.occluded {
                    let intersects = item
                        .world_pixel_bounds
                        .map(|wb| {
                            pixel_rects_intersect(wb, union_bounds)
                                && dirty_rects.iter().any(|&dr| pixel_rects_intersect(wb, dr))
                        })
                        .unwrap_or(true);
                    if intersects {
                        if let Some(node) = visuals.get(&item.visual_id) {
                            let ops = render_visual_node(
                                ctx,
                                renderer,
                                node,
                                item,
                                xform_scale,
                                bounds_order,
                                scratch_quads,
                                replay_caches,
                            );
                            if count_stats {
                                rendered_ids.insert(item.visual_id);
                                *draw_ops_executed += ops;
                            }
                        }
                    }
                }
            }
        }
        idx += 1;
    }
    while let Some(state) = scope_stack.pop() {
        pop_scope(ctx, state);
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_visuals_imm(
    visuals: &VisualTable,
    visual_id: u32,
    parent_world: Matrix,
    parent_clip_world: Option<PixelRect>,
    ancestor_clips_allow_occlusion: bool,
    parent_opacity: f32,
    group_depth: u32,
    scale: f64,
    viewport: &PixelRect,
    visited: &mut DenseIdSet,
    out: &mut Vec<PreparedStep>,
    bounds_updates: &mut Vec<(u32, Matrix, Option<PixelRect>)>,
    culled_count: &mut u32,
) -> Option<PixelRect> {
    if !visited.insert(visual_id) {
        return None;
    }

    let v = visuals.get(&visual_id)?;
    let effective_opacity = parent_opacity * v.opacity;
    if !v.visible || effective_opacity <= 0.0 {
        *culled_count += 1 + count_descendants(visuals, &v.children, visited);
        return None;
    }

    let local_to_parent = v.local_to_parent_matrix();
    let local_content = v.local_content_bounds();
    let world_transform = local_to_parent * parent_world;
    let world_px = if local_content.width > 0.0 && local_content.height > 0.0 {
        transform_rect_to_pixel_rect(local_content, world_transform, scale)
    } else {
        None
    };

    let own_clip_world = v.clip_rect.and_then(|(cr, _, _)| {
        transform_rect_to_pixel_rect(cr, world_transform, scale)
    });
    let combined_clip_world = match (parent_clip_world, own_clip_world) {
        (Some(a), Some(b)) => intersect_pixel_rects(a, b),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };

    let effective_bounds_px = match (world_px, parent_clip_world) {
        (Some(wb), Some(pc)) => intersect_pixel_rects(wb, pc),
        (Some(wb), None) => Some(wb),
        (None, _) => None,
    };
    bounds_updates.push((visual_id, world_transform, effective_bounds_px));

    // If this visual has a clip that yields an empty region against the viewport, cull entire subtree.
    if let Some(cw) = combined_clip_world {
        if !pixel_rects_intersect(cw, *viewport) {
            *culled_count += 1 + count_descendants(visuals, &v.children, visited);
            return None;
        }
    } else if v.clip_rect.is_some() && parent_clip_world.is_some() {
        *culled_count += 1 + count_descendants(visuals, &v.children, visited);
        return None;
    }

    let has_draw_content = v.solid_color.a > 0
        || !v.draw_list.is_empty()
        || v.display_list.is_some()
        || v.drop_shadow.is_some();

    let needs_group = !v.children.is_empty()
        && (v.kind == VisualKind::Layer
            || v.opacity < 0.9999
            || v.blur_radius > 0.0
            || v.drop_shadow.is_some());

    let mut subtree_px = effective_bounds_px;

    if needs_group {
        let group_push_idx = out.len();
        out.push(PreparedStep::PushGroup(PreparedGroup {
            world_transform,
            group_local_bounds: (local_content.width > 0.0 && local_content.height > 0.0)
                .then_some(local_content),
            group_opacity: effective_opacity,
            is_layer: v.kind == VisualKind::Layer,
            blur_radius: v.blur_radius,
            drop_shadow: v.drop_shadow,
            clip_rect: v.clip_rect,
            clip_geometry: v.clip_geometry.clone(),
            subtree_pixel_bounds: effective_bounds_px,
            pop_index: group_push_idx,
        }));

        let self_visible = has_draw_content
            && match effective_bounds_px {
                Some(wb) => pixel_rects_intersect(wb, *viewport),
                None => v.kind == VisualKind::DrawList,
            };
        if self_visible {
            out.push(PreparedStep::DrawVisual(PreparedVisual {
                visual_id,
                world_transform,
                effective_opacity: 1.0,
                world_pixel_bounds: effective_bounds_px,
                parent_clip_world,
                opaque_occluder_rect: None,
                occluded: false,
                handled_by_enclosing_group: true,
                clip_handled_by_scope: true,
                has_enclosing_scope: true,
                grid_unit: u32::MAX,
            }));
        } else if has_draw_content {
            *culled_count += 1;
        }

        for &(child_id, _) in &v.children {
            if let Some(child_px) = collect_visuals_imm(
                visuals,
                child_id,
                world_transform,
                combined_clip_world,
                false,
                1.0,
                group_depth + 1,
                scale,
                viewport,
                visited,
                out,
                bounds_updates,
                culled_count,
            ) {
                subtree_px = union_opt_pixel_rects(subtree_px, Some(child_px));
            }
        }

        let pop_idx = out.len();
        out.push(PreparedStep::PopGroup);

        if let PreparedStep::PushGroup(ref mut group) = out[group_push_idx] {
            group.pop_index = pop_idx;
            group.subtree_pixel_bounds = subtree_px;
            if let Some(sb) = subtree_px {
                if let Some(inv) = world_transform.try_invert() {
                    let world_rect = Rect::new(
                        sb.x as f64 / scale,
                        sb.y as f64 / scale,
                        sb.width as f64 / scale,
                        sb.height as f64 / scale,
                    );
                    if let Some(local_from_subtree) = transform_rect_to_rect(world_rect, inv) {
                        group.group_local_bounds = match group.group_local_bounds {
                            Some(existing) => Some(union_rects(existing, local_from_subtree)),
                            None => Some(local_from_subtree),
                        };
                    }
                }
            }
        }

        return subtree_px;
    }

    let has_own_clip = v.clip_rect.is_some() || v.clip_geometry.is_some();
    let use_clip_scope = has_own_clip && !v.children.is_empty();
    let own_clip_allows_occlusion = v.clip_geometry.is_none()
        && v.clip_rect.is_none_or(|(_, rx, ry)| {
            rx <= 0.0 && ry <= 0.0 && is_axis_aligned_positive_scale(world_transform)
        });
    let child_clips_allow_occlusion = ancestor_clips_allow_occlusion && own_clip_allows_occlusion;

    let clip_push_idx = if use_clip_scope {
        let idx = out.len();
        out.push(PreparedStep::PushClip(PreparedClip {
            world_transform,
            clip_rect: v.clip_rect,
            clip_geometry: v.clip_geometry.clone(),
            subtree_pixel_bounds: effective_bounds_px,
            pop_index: idx,
        }));
        Some(idx)
    } else {
        None
    };

    let self_visible = has_draw_content
        && match effective_bounds_px {
            Some(wb) => pixel_rects_intersect(wb, *viewport),
            None => v.kind == VisualKind::DrawList,
        };

    let has_opaque_fill_cover = (v.kind == VisualKind::SolidColor && v.solid_color.a == 255)
        || (v.kind == VisualKind::DrawList
            && local_content.width > 0.0
            && local_content.height > 0.0
            && v.draw_list.first().is_some_and(|cmd| matches!(
                cmd,
                DrawCmd::Rect { rect, rx, ry, fill: Some(c), .. }
                    if c.a == 255
                        && *rx <= 0.0
                        && *ry <= 0.0
                        && rect.x <= local_content.x + 1e-3
                        && rect.y <= local_content.y + 1e-3
                        && rect.right() >= local_content.right() - 1e-3
                        && rect.bottom() >= local_content.bottom() - 1e-3
            )));

    let opaque_occluder_rect = if group_depth == 0
        && self_visible
        && has_opaque_fill_cover
        && effective_opacity >= 0.999
        && v.blur_radius <= 0.0
        && v.drop_shadow.is_none()
        && is_axis_aligned_positive_scale(world_transform)
        && child_clips_allow_occlusion
    {
        effective_bounds_px.and_then(|wb| intersect_pixel_rects(wb, *viewport))
    } else {
        None
    };

    if self_visible {
        out.push(PreparedStep::DrawVisual(PreparedVisual {
            visual_id,
            world_transform,
            effective_opacity,
            world_pixel_bounds: effective_bounds_px,
            parent_clip_world,
            opaque_occluder_rect,
            occluded: false,
            handled_by_enclosing_group: false,
            clip_handled_by_scope: use_clip_scope,
            has_enclosing_scope: group_depth > 0 || parent_clip_world.is_some() || use_clip_scope,
            grid_unit: u32::MAX,
        }));
    } else if has_draw_content {
        *culled_count += 1;
    }

    #[cfg(not(target_arch = "wasm32"))]
    let mut handled_flat_parallel = false;
    #[cfg(not(target_arch = "wasm32"))]
    if v.children.len() >= 1024 {
        let num_threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .clamp(1, 4);
        if num_threads > 1 {
            #[derive(Clone, Copy)]
            struct FlatLeafInput {
                visual_id: u32,
                local_to_parent: Matrix,
                local_content: Rect,
                clip_rect: Option<(Rect, f32, f32)>,
                effective_opacity: f32,
                has_draw_content: bool,
                is_draw_list_kind: bool,
                has_opaque_fill_cover: bool,
                no_effects: bool,
            }

            let mut all_simple_leaves = true;
            let mut leaves: Vec<FlatLeafInput> = Vec::with_capacity(v.children.len());
            for &(child_id, _) in &v.children {
                let Some(cv) = visuals.get(&child_id) else {
                    all_simple_leaves = false;
                    break;
                };
                if !cv.children.is_empty()
                    || !cv.visible
                    || cv.clip_geometry.is_some()
                    || cv.opacity <= 0.0
                {
                    all_simple_leaves = false;
                    break;
                }
                let child_eff_op = effective_opacity * cv.opacity;
                if child_eff_op <= 0.0 {
                    all_simple_leaves = false;
                    break;
                }
                let local_content = cv.local_content_bounds();
                let has_draw_content = cv.solid_color.a > 0
                    || !cv.draw_list.is_empty()
                    || cv.display_list.is_some()
                    || cv.drop_shadow.is_some();
                let has_opaque_fill_cover = (cv.kind == VisualKind::SolidColor && cv.solid_color.a == 255)
                    || (cv.kind == VisualKind::DrawList
                        && local_content.width > 0.0
                        && local_content.height > 0.0
                        && cv.draw_list.first().is_some_and(|cmd| matches!(
                            cmd,
                            DrawCmd::Rect { rect, rx, ry, fill: Some(c), .. }
                                if c.a == 255
                                    && *rx <= 0.0
                                    && *ry <= 0.0
                                    && rect.x <= local_content.x + 1e-3
                                    && rect.y <= local_content.y + 1e-3
                                    && rect.right() >= local_content.right() - 1e-3
                                    && rect.bottom() >= local_content.bottom() - 1e-3
                        )));
                leaves.push(FlatLeafInput {
                    visual_id: child_id,
                    local_to_parent: cv.local_to_parent_matrix(),
                    local_content,
                    clip_rect: cv.clip_rect,
                    effective_opacity: child_eff_op,
                    has_draw_content,
                    is_draw_list_kind: cv.kind == VisualKind::DrawList,
                    has_opaque_fill_cover,
                    no_effects: cv.blur_radius <= 0.0 && cv.drop_shadow.is_none(),
                });
            }

            if all_simple_leaves && leaves.len() == v.children.len() {
                // Verify uniqueness via `visited` before emitting so duplicate/cyclic edges stay
                // identical to sequential traversal.
                let mut unique_leaves: Vec<FlatLeafInput> = Vec::with_capacity(leaves.len());
                for leaf in leaves {
                    if visited.insert(leaf.visual_id) {
                        unique_leaves.push(leaf);
                    }
                }
                let vp = *viewport;
                let has_enclosing = group_depth > 0 || combined_clip_world.is_some();
                let chunk_size = unique_leaves.len().div_ceil(num_threads);

                struct FlatLeafOut {
                    visual_id: u32,
                    world_transform: Matrix,
                    effective_bounds_px: Option<PixelRect>,
                    step: Option<PreparedVisual>,
                    culled: bool,
                }

                let chunks_out: Vec<(Vec<FlatLeafOut>, Option<PixelRect>, u32)> =
                    std::thread::scope(|s| {
                        let mut handles = Vec::with_capacity(num_threads);
                        for chunk in unique_leaves.chunks(chunk_size) {
                            handles.push(s.spawn(move || {
                                let mut chunk_res = Vec::with_capacity(chunk.len());
                                let mut chunk_subtree: Option<PixelRect> = None;
                                let mut chunk_culled = 0u32;
                                for leaf in chunk {
                                    let child_world = leaf.local_to_parent * world_transform;
                                    let world_px = if leaf.local_content.width > 0.0
                                        && leaf.local_content.height > 0.0
                                    {
                                        transform_rect_to_pixel_rect(
                                            leaf.local_content,
                                            child_world,
                                            scale,
                                        )
                                    } else {
                                        None
                                    };
                                    let own_clip_world = leaf.clip_rect.and_then(|(cr, _, _)| {
                                        transform_rect_to_pixel_rect(cr, child_world, scale)
                                    });
                                    let child_combined_clip = match (combined_clip_world, own_clip_world) {
                                        (Some(a), Some(b)) => intersect_pixel_rects(a, b),
                                        (Some(a), None) => Some(a),
                                        (None, Some(b)) => Some(b),
                                        (None, None) => None,
                                    };
                                    let effective_bounds_px = match (world_px, combined_clip_world) {
                                        (Some(wb), Some(pc)) => intersect_pixel_rects(wb, pc),
                                        (Some(wb), None) => Some(wb),
                                        (None, _) => None,
                                    };
                                    let clip_culled = if let Some(cw) = child_combined_clip {
                                        !pixel_rects_intersect(cw, vp)
                                    } else {
                                        leaf.clip_rect.is_some() && combined_clip_world.is_some()
                                    };
                                    if clip_culled {
                                        chunk_culled += 1;
                                        chunk_res.push(FlatLeafOut {
                                            visual_id: leaf.visual_id,
                                            world_transform: child_world,
                                            effective_bounds_px,
                                            step: None,
                                            culled: true,
                                        });
                                        continue;
                                    }
                                    chunk_subtree =
                                        union_opt_pixel_rects(chunk_subtree, effective_bounds_px);
                                    let self_vis = leaf.has_draw_content
                                        && match effective_bounds_px {
                                            Some(wb) => pixel_rects_intersect(wb, vp),
                                            None => leaf.is_draw_list_kind,
                                        };
                                    let step = if self_vis {
                                        let own_clip_ok = leaf.clip_rect.is_none_or(|(_, rx, ry)| {
                                            rx <= 0.0
                                                && ry <= 0.0
                                                && is_axis_aligned_positive_scale(child_world)
                                        });
                                        let opaque_occluder_rect = if group_depth == 0
                                            && leaf.has_opaque_fill_cover
                                            && leaf.effective_opacity >= 0.999
                                            && leaf.no_effects
                                            && is_axis_aligned_positive_scale(child_world)
                                            && child_clips_allow_occlusion
                                            && own_clip_ok
                                        {
                                            effective_bounds_px
                                                .and_then(|wb| intersect_pixel_rects(wb, vp))
                                        } else {
                                            None
                                        };
                                        Some(PreparedVisual {
                                            visual_id: leaf.visual_id,
                                            world_transform: child_world,
                                            effective_opacity: leaf.effective_opacity,
                                            world_pixel_bounds: effective_bounds_px,
                                            parent_clip_world: combined_clip_world,
                                            opaque_occluder_rect,
                                            occluded: false,
                                            handled_by_enclosing_group: false,
                                            clip_handled_by_scope: false,
                                            has_enclosing_scope: has_enclosing,
                                            grid_unit: u32::MAX,
                                        })
                                    } else {
                                        if leaf.has_draw_content {
                                            chunk_culled += 1;
                                        }
                                        None
                                    };
                                    chunk_res.push(FlatLeafOut {
                                        visual_id: leaf.visual_id,
                                        world_transform: child_world,
                                        effective_bounds_px,
                                        step,
                                        culled: false,
                                    });
                                }
                                (chunk_res, chunk_subtree, chunk_culled)
                            }));
                        }
                        handles
                            .into_iter()
                            .map(|h| h.join().expect("flat leaf prep worker"))
                            .collect()
                    });

                bounds_updates.reserve(unique_leaves.len());
                out.reserve(unique_leaves.len());
                for (chunk_res, chunk_subtree, chunk_culled) in chunks_out {
                    *culled_count += chunk_culled;
                    subtree_px = union_opt_pixel_rects(subtree_px, chunk_subtree);
                    for entry in chunk_res {
                        bounds_updates.push((
                            entry.visual_id,
                            entry.world_transform,
                            entry.effective_bounds_px,
                        ));
                        if !entry.culled {
                            if let Some(pv) = entry.step {
                                out.push(PreparedStep::DrawVisual(pv));
                            }
                        }
                    }
                }
                handled_flat_parallel = true;
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    let run_seq_children = !handled_flat_parallel;
    #[cfg(target_arch = "wasm32")]
    let run_seq_children = true;

    if run_seq_children {
        for &(child_id, _) in &v.children {
            if let Some(child_px) = collect_visuals_imm(
                visuals,
                child_id,
                world_transform,
                combined_clip_world,
                child_clips_allow_occlusion,
                effective_opacity,
                group_depth,
                scale,
                viewport,
                visited,
                out,
                bounds_updates,
                culled_count,
            ) {
                subtree_px = union_opt_pixel_rects(subtree_px, Some(child_px));
            }
        }
    }

    if let Some(push_idx) = clip_push_idx {
        let pop_idx = out.len();
        out.push(PreparedStep::PopClip);
        if let PreparedStep::PushClip(ref mut clip) = out[push_idx] {
            clip.pop_index = pop_idx;
            clip.subtree_pixel_bounds = subtree_px;
        }
    }

    subtree_px
}

fn push_visual_clip(
    ctx: &mut dyn IDrawingContextImpl,
    clip: &PreparedClip,
    xform_scale: Matrix,
) -> ClipPushState {
    ctx.set_transform(clip.world_transform * xform_scale);
    let pushed_clip = if let Some((rect, rx, ry)) = clip.clip_rect {
        if rx > 0.0 || ry > 0.0 {
            ctx.push_clip_rounded(make_rounded_rect(rect, rx, ry));
        } else {
            ctx.push_clip(rect);
        }
        true
    } else {
        false
    };
    let pushed_geom_clip = if let Some(ref geom) = clip.clip_geometry {
        ctx.push_geometry_clip(&**geom);
        true
    } else {
        false
    };
    ClipPushState { pushed_clip, pushed_geom_clip }
}

fn pop_visual_clip(ctx: &mut dyn IDrawingContextImpl, state: ClipPushState) {
    if state.pushed_geom_clip {
        ctx.pop_geometry_clip();
    }
    if state.pushed_clip {
        ctx.pop_clip();
    }
}

fn pop_scope(ctx: &mut dyn IDrawingContextImpl, state: ScopePushState) {
    match state {
        ScopePushState::Clip(st) => pop_visual_clip(ctx, st),
        ScopePushState::Group(st) => pop_visual_group(ctx, st),
    }
}

fn push_visual_group(
    ctx: &mut dyn IDrawingContextImpl,
    group: &PreparedGroup,
    xform_scale: Matrix,
) -> GroupPushState {
    ctx.set_transform(group.world_transform * xform_scale);

    let pushed_clip = if let Some((clip, rx, ry)) = group.clip_rect {
        if rx > 0.0 || ry > 0.0 {
            ctx.push_clip_rounded(make_rounded_rect(clip, rx, ry));
        } else {
            ctx.push_clip(clip);
        }
        true
    } else {
        false
    };

    let pushed_geom_clip = if let Some(ref geom) = group.clip_geometry {
        ctx.push_geometry_clip(&**geom);
        true
    } else {
        false
    };

    let eff_bounds = group
        .group_local_bounds
        .filter(|r| r.width > 0.0 && r.height > 0.0);

    let pushed_layer = if group.is_layer {
        if let Some(b) = eff_bounds {
            ctx.push_layer(b);
            true
        } else {
            false
        }
    } else {
        false
    };

    let mut pushed_compositing_layer = false;
    let mut pushed_opacity = false;
    if group.group_opacity < 0.9999 {
        let layer_bounds = eff_bounds.unwrap_or_else(|| Rect::new(0.0, 0.0, 4096.0, 4096.0));
        if ctx.try_push_compositing_layer(
            BitmapBlendingMode::SourceOver,
            group.group_opacity.clamp(0.0, 1.0) as f64,
            layer_bounds,
        ) {
            pushed_compositing_layer = true;
        } else {
            ctx.push_opacity(group.group_opacity as f64, eff_bounds);
            pushed_opacity = true;
        }
    }

    let mut pushed_effects = 0u32;
    if group.blur_radius > 0.0 {
        if let Some(eff_ctx) = ctx.as_drawing_context_impl_with_effects() {
            let blur = ImmutableBlurEffect::new(group.blur_radius as f64);
            let pad = (group.blur_radius as f64).max(0.0) * 3.0;
            let blur_bounds = eff_bounds.map(|r| {
                Rect::new(r.x - pad, r.y - pad, r.width + pad * 2.0, r.height + pad * 2.0)
            });
            eff_ctx.push_effect(blur_bounds, &blur);
            pushed_effects += 1;
        }
    }
    if let Some(sh) = group.drop_shadow {
        if let Some(eff_ctx) = ctx.as_drawing_context_impl_with_effects() {
            // `sh.color` already carries the requested shadow alpha; pass opacity = 1.0
            // so Skia/Vello (`drop.color().a * drop.opacity()`) do not square the alpha.
            let drop = ImmutableDropShadowEffect::new(
                sh.dx as f64,
                sh.dy as f64,
                sh.blur as f64,
                sh.color,
                1.0,
            );
            let pad = (sh.blur as f64).max(0.0) * 3.0;
            let sh_bounds = eff_bounds.map(|r| {
                let min_x = r.x.min(r.x + sh.dx as f64) - pad;
                let min_y = r.y.min(r.y + sh.dy as f64) - pad;
                let max_x = (r.x + r.width).max(r.x + r.width + sh.dx as f64) + pad;
                let max_y = (r.y + r.height).max(r.y + r.height + sh.dy as f64) + pad;
                Rect::new(min_x, min_y, (max_x - min_x).max(0.0), (max_y - min_y).max(0.0))
            });
            eff_ctx.push_effect(sh_bounds, &drop);
            pushed_effects += 1;
        }
    }

    GroupPushState {
        pushed_clip,
        pushed_geom_clip,
        pushed_layer,
        pushed_compositing_layer,
        pushed_opacity,
        pushed_effects,
    }
}

fn pop_visual_group(ctx: &mut dyn IDrawingContextImpl, state: GroupPushState) {
    for _ in 0..state.pushed_effects {
        if let Some(eff_ctx) = ctx.as_drawing_context_impl_with_effects() {
            eff_ctx.pop_effect();
        }
    }
    if state.pushed_opacity {
        ctx.pop_opacity();
    }
    if state.pushed_compositing_layer {
        ctx.pop_compositing_layer();
    }
    if state.pushed_layer {
        ctx.pop_layer();
    }
    if state.pushed_geom_clip {
        ctx.pop_geometry_clip();
    }
    if state.pushed_clip {
        ctx.pop_clip();
    }
}

fn count_descendants(
    visuals: &VisualTable,
    children: &[(u32, i32)],
    visited: &mut DenseIdSet,
) -> u32 {
    let mut total = 0u32;
    let mut stack: SmallVec<[u32; 16]> = children.iter().map(|&(id, _)| id).collect();
    while let Some(id) = stack.pop() {
        if !visited.insert(id) {
            continue;
        }
        total += 1;
        if let Some(v) = visuals.get(&id) {
            for &(cid, _) in &v.children {
                stack.push(cid);
            }
        }
    }
    total
}

fn render_visual_node(
    ctx: &mut dyn IDrawingContextImpl,
    renderer: &Renderer,
    node: &VisualNode,
    prepared: &PreparedVisual,
    xform_scale: Matrix,
    bounds_order: &mut BoundsOrderIndex,
    scratch_quads: &mut Vec<UiQuad>,
    caches: &mut ReplayCaches,
) -> u32 {
    if node.solid_color.a == 0
        && node.draw_list.is_empty()
        && node.display_list.is_none()
        && node.drop_shadow.is_none()
    {
        return 0;
    }

    let mut ops = 0u32;
    let local_rect = Rect::new(0.0, 0.0, node.bounds.width.max(0.0), node.bounds.height.max(0.0));

    ctx.set_transform(prepared.world_transform * xform_scale);

    let pushed_clip = if !prepared.handled_by_enclosing_group && !prepared.clip_handled_by_scope {
        if let Some((clip, rx, ry)) = node.clip_rect {
            if rx > 0.0 || ry > 0.0 {
                let r = Vector::new(rx as f64, ry as f64);
                ctx.push_clip_rounded(RoundedRect::new(clip, r, r, r, r));
                true
            } else if can_elide_leaf_axis_aligned_clip(node, local_rect, clip) {
                false
            } else {
                ctx.push_clip(clip);
                true
            }
        } else {
            false
        }
    } else {
        false
    };

    let pushed_geom_clip = if !prepared.handled_by_enclosing_group && !prepared.clip_handled_by_scope {
        if let Some(ref geom) = node.clip_geometry {
            ctx.push_geometry_clip(&**geom);
            true
        } else {
            false
        }
    } else {
        false
    };

    let pushed_layer = if !prepared.handled_by_enclosing_group
        && node.kind == VisualKind::Layer
        && local_rect.width > 0.0
        && local_rect.height > 0.0
    {
        ctx.push_layer(local_rect);
        true
    } else {
        false
    };

    let pushed_opacity = if !prepared.handled_by_enclosing_group && prepared.effective_opacity < 0.9999 {
        let opacity_bounds = (local_rect.width > 0.0 && local_rect.height > 0.0).then_some(local_rect);
        ctx.push_opacity(prepared.effective_opacity as f64, opacity_bounds);
        true
    } else {
        false
    };

    let mut pushed_effects = 0u32;
    let mut drop_shadow_for_box: Option<BoxShadows> = None;
    if !prepared.handled_by_enclosing_group {
        if node.blur_radius > 0.0 {
            if let Some(eff_ctx) = ctx.as_drawing_context_impl_with_effects() {
                let blur = ImmutableBlurEffect::new(node.blur_radius as f64);
                let pad = (node.blur_radius as f64).max(0.0) * 3.0;
                let eff_clip = (local_rect.width > 0.0 && local_rect.height > 0.0).then(|| {
                    Rect::new(
                        local_rect.x - pad,
                        local_rect.y - pad,
                        local_rect.width + pad * 2.0,
                        local_rect.height + pad * 2.0,
                    )
                });
                eff_ctx.push_effect(eff_clip, &blur);
                pushed_effects += 1;
            }
        }
        if let Some(sh) = node.drop_shadow {
            if let Some(eff_ctx) = ctx.as_drawing_context_impl_with_effects() {
                let drop = ImmutableDropShadowEffect::new(
                    sh.dx as f64,
                    sh.dy as f64,
                    sh.blur as f64,
                    sh.color,
                    1.0,
                );
                let pad = (sh.blur as f64).max(0.0) * 3.0;
                let min_x = local_rect.x.min(local_rect.x + sh.dx as f64) - pad;
                let min_y = local_rect.y.min(local_rect.y + sh.dy as f64) - pad;
                let max_x = (local_rect.x + local_rect.width).max(local_rect.x + local_rect.width + sh.dx as f64) + pad;
                let max_y = (local_rect.y + local_rect.height).max(local_rect.y + local_rect.height + sh.dy as f64) + pad;
                let eff_clip = (local_rect.width > 0.0 && local_rect.height > 0.0)
                    .then(|| Rect::new(min_x, min_y, (max_x - min_x).max(0.0), (max_y - min_y).max(0.0)));
                eff_ctx.push_effect(eff_clip, &drop);
                pushed_effects += 1;
            } else {
                drop_shadow_for_box = Some(BoxShadows::new(BoxShadow {
                    offset_x: sh.dx as f64,
                    offset_y: sh.dy as f64,
                    blur: sh.blur as f64,
                    spread: 0.0,
                    color: sh.color,
                    is_inset: false,
                }));
            }
        }
    }

    // Render solid color background if `SolidColor` kind (or non-transparent solid_color set).
    if node.solid_color.a > 0 && local_rect.width > 0.0 && local_rect.height > 0.0 {
        let brush = ImmutableSolidColorBrush::new(node.solid_color);
        let shadows = drop_shadow_for_box.unwrap_or_default();
        ctx.draw_rectangle(Some(&brush), None, RoundedRect::from_rect(local_rect), &shadows);
        ops += 1;
    }

    // Replay bound retained DisplayList (with lazy per-backend GPU fragment caching).
    if let Some(ref dl) = node.display_list {
        ops += replay_display_list(
            ctx,
            renderer,
            dl,
            local_rect,
            bounds_order,
            scratch_quads,
            caches,
            false,
        );
    }

    // Replay retained draw list directly into the active frame's drawing context so
    // backends like ProGPU preserve cross-visual analytic quad batching without duplicating
    // per-visual GroupContent streams. (Explicit opt-in fragment caching remains active on
    // shared immutable HostDisplayList resources via OP_VISUAL_SET_DISPLAY_LIST / OP_DRAW_DISPLAY_LIST.)
    if !node.draw_list.is_empty() {
        ops += replay_draw_list(
            ctx,
            renderer,
            &node.draw_list,
            local_rect,
            bounds_order,
            scratch_quads,
            caches,
        );
    }

    // Unwind visual-level state stack in strict reverse order.
    for _ in 0..pushed_effects {
        if let Some(eff_ctx) = ctx.as_drawing_context_impl_with_effects() {
            eff_ctx.pop_effect();
        }
    }
    if pushed_opacity {
        ctx.pop_opacity();
    }
    if pushed_layer {
        ctx.pop_layer();
    }
    if pushed_geom_clip {
        ctx.pop_geometry_clip();
    }
    if pushed_clip {
        ctx.pop_clip();
    }

    ops
}

enum DrawStateEntry {
    ClipRect,
    ClipGeometry,
    Transform(Matrix),
    Opacity,
    OpacityMask,
    CompositingLayer,
    BlendLayer,
    Noop,
}

#[allow(clippy::too_many_arguments)]
fn replay_display_list(
    ctx: &mut dyn IDrawingContextImpl,
    renderer: &Renderer,
    dl: &HostDisplayList,
    fallback_bounds: Rect,
    bounds_order: &mut BoundsOrderIndex,
    scratch_quads: &mut Vec<UiQuad>,
    caches: &mut ReplayCaches,
    in_fragment: bool,
) -> u32 {
    if dl.inner.cmds.is_empty() {
        return 0;
    }
    let cur_epoch = bitmap_mutation_epoch();
    if !in_fragment && dl.inner.cmds.len() >= 8 {
        let cached = dl.inner.cached_fragment.borrow().as_ref().and_then(|(ep, frag)| {
            (*ep == cur_epoch).then(|| Rc::clone(frag))
        });
        if let Some(frag) = cached {
            if let Some(frag_ctx) = ctx.as_drawing_context_impl_with_fragments() {
                if frag_ctx.draw_fragment(&frag) {
                    return 1;
                }
            }
        }
        let can_capture = ctx.as_drawing_context_impl_with_fragments().is_some();
        if can_capture {
            if let Some(frag_ctx) = ctx.as_drawing_context_impl_with_fragments() {
                frag_ctx.begin_fragment();
            }
        }
        let ops = replay_draw_list_inner(
            ctx,
            renderer,
            &dl.inner.cmds,
            fallback_bounds,
            bounds_order,
            scratch_quads,
            caches,
            can_capture,
        );
        if can_capture {
            let captured = ctx
                .as_drawing_context_impl_with_fragments()
                .and_then(|fc| fc.end_fragment());
            *dl.inner.cached_fragment.borrow_mut() = captured.map(|f| (cur_epoch, f));
        }
        ops
    } else {
        replay_draw_list_inner(
            ctx,
            renderer,
            &dl.inner.cmds,
            fallback_bounds,
            bounds_order,
            scratch_quads,
            caches,
            true,
        )
    }
}

fn replay_draw_list(
    ctx: &mut dyn IDrawingContextImpl,
    renderer: &Renderer,
    cmds: &[DrawCmd],
    fallback_bounds: Rect,
    bounds_order: &mut BoundsOrderIndex,
    scratch_quads: &mut Vec<UiQuad>,
    caches: &mut ReplayCaches,
) -> u32 {
    replay_draw_list_inner(ctx, renderer, cmds, fallback_bounds, bounds_order, scratch_quads, caches, false)
}

#[allow(clippy::too_many_arguments)]
fn replay_draw_list_inner(
    ctx: &mut dyn IDrawingContextImpl,
    renderer: &Renderer,
    cmds: &[DrawCmd],
    fallback_bounds: Rect,
    bounds_order: &mut BoundsOrderIndex,
    scratch_quads: &mut Vec<UiQuad>,
    caches: &mut ReplayCaches,
    in_fragment: bool,
) -> u32 {
    let mut ops = 0u32;
    let mut stack: SmallVec<[DrawStateEntry; 16]> = SmallVec::new();
    let empty_shadows = BoxShadows::default();

    for cmd in cmds {
        match cmd {
            DrawCmd::Clear { color } => {
                ctx.clear(*color);
                ops += 1;
            }
            DrawCmd::Rect { rect, rx, ry, fill, stroke } => {
                let fill_brush = fill.map(ImmutableSolidColorBrush::new);
                let pen = stroke.map(|(c, w)| make_pen(caches, c, w, PenLineCap::Flat));
                let rrect = make_rounded_rect(*rect, *rx, *ry);
                ctx.draw_rectangle(
                    fill_brush.as_ref().map(|b| b as &dyn IBrush),
                    pen.as_ref().map(|p| p as &dyn IPen),
                    rrect,
                    &empty_shadows,
                );
                ops += 1;
            }
            DrawCmd::Ellipse { cx, cy, rx, ry, fill, stroke } => {
                let fill_brush = fill.map(ImmutableSolidColorBrush::new);
                let pen = stroke.map(|(c, w)| make_pen(caches, c, w, PenLineCap::Flat));
                let bounds = Rect::new(
                    (*cx - *rx) as f64,
                    (*cy - *ry) as f64,
                    (*rx * 2.0) as f64,
                    (*ry * 2.0) as f64,
                );
                ctx.draw_ellipse(
                    fill_brush.as_ref().map(|b| b as &dyn IBrush),
                    pen.as_ref().map(|p| p as &dyn IPen),
                    bounds,
                );
                ops += 1;
            }
            DrawCmd::Line { p1, p2, stroke, width, cap } => {
                let pen = make_pen(caches, *stroke, *width, *cap);
                ctx.draw_line(Some(&pen), *p1, *p2);
                ops += 1;
            }
            DrawCmd::Geometry { geometry, fill, stroke } => {
                let fill_brush = fill.map(ImmutableSolidColorBrush::new);
                let pen = stroke.map(|(c, w)| make_pen(caches, c, w, PenLineCap::Flat));
                ctx.draw_geometry(
                    fill_brush.as_ref().map(|b| b as &dyn IBrush),
                    pen.as_ref().map(|p| p as &dyn IPen),
                    &**geometry,
                );
                ops += 1;
            }
            DrawCmd::Bitmap { bitmap, src, dst, opacity } => {
                let shared = bitmap.shared_bitmap();
                ctx.draw_bitmap(&*shared, (*opacity).clamp(0.0, 1.0) as f64, *src, *dst);
                ops += 1;
            }
            DrawCmd::TextUtf8 { x, y, max_w, font_size, color, weight, slant, family, text } => {
                if text.is_empty() {
                    continue;
                }
                let brush = ImmutableSolidColorBrush::new(*color);
                let em = if *font_size > 0.0 { *font_size } else { 14.0 };
                // Fast zero-String-alloc cached path for single-line unwrapped UTF-8 labels.
                if *max_w <= 0.0 && !text.contains('\n') {
                    let key = TextShapeCacheKey {
                        family: family.as_ref().map(Arc::clone),
                        text: Arc::clone(text),
                        font_size_bits: em.to_bits(),
                        weight: *weight,
                        slant: *slant,
                    };
                    let run = if let Some(cached) = caches.get_single(&key) {
                        Some(cached)
                    } else {
                        let host_helper = HostRenderer {
                            renderer: renderer.clone(),
                            active_backend: FERRO_HOST_REN_AUTO,
                        };
                        if let Ok(created) = host_helper.create_glyph_run_utf8(
                            family.as_deref(),
                            em,
                            *weight,
                            *slant,
                            text,
                            Point::new(0.0, 0.0),
                        ) {
                            caches.insert_single(key, Arc::clone(&created));
                            Some(created)
                        } else {
                            None
                        }
                    };
                    if let Some(run) = run {
                        let saved = ctx.transform();
                        if *x != 0.0 || *y != 0.0 {
                            ctx.set_transform(Matrix::create_translation(*x as f64, *y as f64) * saved);
                        }
                        ctx.draw_glyph_run(Some(&brush), &*run);
                        if *x != 0.0 || *y != 0.0 {
                            ctx.set_transform(saved);
                        }
                        ops += 1;
                    }
                    continue;
                }

                // Cached wrapped/multiline layout path: avoids O(words^2) HarfBuzz re-shaping per replay!
                let wrap_key = WrappedTextCacheKey {
                    family: family.as_ref().map(Arc::clone),
                    text: Arc::clone(text),
                    font_size_bits: em.to_bits(),
                    max_w_bits: (*max_w).to_bits(),
                    weight: *weight,
                    slant: *slant,
                };
                let lines = if let Some(cached) = caches.get_wrapped(&wrap_key) {
                    cached
                } else {
                    let host_helper = HostRenderer {
                        renderer: renderer.clone(),
                        active_backend: FERRO_HOST_REN_AUTO,
                    };
                    let metrics = host_helper.measure_text_utf8(
                        family.as_deref(),
                        em,
                        *weight,
                        *slant,
                        "M",
                        0.0,
                    );
                    let line_step = metrics.line_height.max(em * 1.15);
                    let mut cur_y = 0.0f32;
                    let mut built: Vec<(f32, f32, Arc<dyn IGlyphRunImpl>)> = Vec::new();
                    for raw_line in text.split('\n') {
                        let raw_line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
                        if *max_w > 0.0 && !raw_line.is_empty() {
                            let line_w = host_helper
                                .measure_text_utf8(family.as_deref(), em, *weight, *slant, raw_line, 0.0)
                                .width;
                            if line_w > *max_w {
                                let mut cur = String::new();
                                let mut cur_w = 0.0f32;
                                for token in raw_line.split_inclusive(char::is_whitespace) {
                                    let token_w = host_helper
                                        .measure_text_utf8(family.as_deref(), em, *weight, *slant, token, 0.0)
                                        .width;
                                    let token_trimmed = token.trim_end();
                                    let token_ink_w = if token_trimmed.len() == token.len() {
                                        token_w
                                    } else if token_trimmed.is_empty() {
                                        0.0
                                    } else {
                                        host_helper
                                            .measure_text_utf8(
                                                family.as_deref(),
                                                em,
                                                *weight,
                                                *slant,
                                                token_trimmed,
                                                0.0,
                                            )
                                            .width
                                    };
                                    if !cur.is_empty() && cur_w + token_ink_w > *max_w {
                                        if let Ok(run) = host_helper.create_glyph_run_utf8(
                                            family.as_deref(),
                                            em,
                                            *weight,
                                            *slant,
                                            cur.trim_end(),
                                            Point::new(0.0, 0.0),
                                        ) {
                                            built.push((0.0, cur_y, run));
                                        }
                                        cur_y += line_step;
                                        cur.clear();
                                        cur_w = 0.0;
                                    }
                                    cur.push_str(token);
                                    cur_w += token_w;
                                }
                                if !cur.is_empty() {
                                    if let Ok(run) = host_helper.create_glyph_run_utf8(
                                        family.as_deref(),
                                        em,
                                        *weight,
                                        *slant,
                                        cur.trim_end(),
                                        Point::new(0.0, 0.0),
                                    ) {
                                        built.push((0.0, cur_y, run));
                                    }
                                    cur_y += line_step;
                                }
                                continue;
                            }
                        }
                        if !raw_line.is_empty() {
                            if let Ok(run) = host_helper.create_glyph_run_utf8(
                                family.as_deref(),
                                em,
                                *weight,
                                *slant,
                                raw_line,
                                Point::new(0.0, 0.0),
                            ) {
                                built.push((0.0, cur_y, run));
                            }
                        }
                        cur_y += line_step;
                    }
                    let arc = Arc::new(built);
                    caches.insert_wrapped(wrap_key, Arc::clone(&arc));
                    arc
                };
                let saved = ctx.transform();
                for &(lx, ly, ref run) in lines.iter() {
                    let tx = *x + lx;
                    let ty = *y + ly;
                    if tx != 0.0 || ty != 0.0 {
                        ctx.set_transform(Matrix::create_translation(tx as f64, ty as f64) * saved);
                    } else {
                        ctx.set_transform(saved);
                    }
                    ctx.draw_glyph_run(Some(&brush), &**run);
                    ops += 1;
                }
                ctx.set_transform(saved);
            }
            DrawCmd::GlyphRun { glyph_run, x, y, color } => {
                let saved = ctx.transform();
                if *x != 0.0 || *y != 0.0 {
                    ctx.set_transform(Matrix::create_translation(*x as f64, *y as f64) * saved);
                }
                let brush = ImmutableSolidColorBrush::new(*color);
                ctx.draw_glyph_run(Some(&brush), &**glyph_run);
                if *x != 0.0 || *y != 0.0 {
                    ctx.set_transform(saved);
                }
                ops += 1;
            }
            DrawCmd::LinearGradientRect(d) => {
                let brush = ImmutableLinearGradientBrush::new(
                    &d.stops,
                    1.0,
                    None,
                    None,
                    GradientSpreadMethod::Pad,
                    Some(RelativePoint::new(d.x0 as f64, d.y0 as f64, RelativeUnit::Absolute)),
                    Some(RelativePoint::new(d.x1 as f64, d.y1 as f64, RelativeUnit::Absolute)),
                    None,
                );
                let rrect = make_rounded_rect(d.rect, d.rx, d.ry);
                ctx.draw_rectangle(Some(&brush), None, rrect, &empty_shadows);
                ops += 1;
            }
            DrawCmd::RadialGradientRect(d) => {
                let brush = ImmutableRadialGradientBrush::new(
                    &d.stops,
                    1.0,
                    None,
                    None,
                    d.spread,
                    Some(RelativePoint::new(d.cx as f64, d.cy as f64, RelativeUnit::Absolute)),
                    Some(RelativePoint::new(d.ox as f64, d.oy as f64, RelativeUnit::Absolute)),
                    Some(RelativeScalar::new(d.grad_rx as f64, RelativeUnit::Absolute)),
                    Some(RelativeScalar::new(d.grad_ry as f64, RelativeUnit::Absolute)),
                    None,
                );
                let rrect = make_rounded_rect(d.rect, d.rx, d.ry);
                ctx.draw_rectangle(Some(&brush), None, rrect, &empty_shadows);
                ops += 1;
            }
            DrawCmd::GradientGeometry(d) => {
                if d.is_radial {
                    let brush = ImmutableRadialGradientBrush::new(
                        &d.stops,
                        1.0,
                        None,
                        None,
                        d.spread,
                        Some(RelativePoint::new(d.p0 as f64, d.p1 as f64, RelativeUnit::Absolute)),
                        Some(RelativePoint::new(d.p2 as f64, d.p3 as f64, RelativeUnit::Absolute)),
                        Some(RelativeScalar::new(d.p4 as f64, RelativeUnit::Absolute)),
                        Some(RelativeScalar::new(d.p5 as f64, RelativeUnit::Absolute)),
                        None,
                    );
                    ctx.draw_geometry(Some(&brush), None, &*d.geometry);
                } else {
                    let brush = ImmutableLinearGradientBrush::new(
                        &d.stops,
                        1.0,
                        None,
                        None,
                        d.spread,
                        Some(RelativePoint::new(d.p0 as f64, d.p1 as f64, RelativeUnit::Absolute)),
                        Some(RelativePoint::new(d.p2 as f64, d.p3 as f64, RelativeUnit::Absolute)),
                        None,
                    );
                    ctx.draw_geometry(Some(&brush), None, &*d.geometry);
                }
                ops += 1;
            }
            DrawCmd::StrokeGeometryExt(d) => {
                let pen = make_pen_ext(
                    caches,
                    d.color,
                    d.width,
                    d.cap,
                    d.join,
                    d.miter_limit,
                    d.dash_offset,
                    &d.dashes,
                );
                ctx.draw_geometry(None, Some(&pen), &*d.geometry);
                ops += 1;
            }
            DrawCmd::RoundedRectExt(d) => {
                let fill_brush = d.fill.map(ImmutableSolidColorBrush::new);
                let pen = d.stroke_color.map(|c| {
                    make_pen_ext(
                        caches,
                        c,
                        d.stroke_width,
                        d.cap,
                        d.join,
                        d.miter_limit,
                        d.dash_offset,
                        &d.dashes,
                    )
                });
                let rrect = RoundedRect::new(
                    d.rect,
                    Vector::new(d.tl.max(0.0) as f64, d.tl.max(0.0) as f64),
                    Vector::new(d.tr.max(0.0) as f64, d.tr.max(0.0) as f64),
                    Vector::new(d.br.max(0.0) as f64, d.br.max(0.0) as f64),
                    Vector::new(d.bl.max(0.0) as f64, d.bl.max(0.0) as f64),
                );
                ctx.draw_rectangle(
                    fill_brush.as_ref().map(|b| b as &dyn IBrush),
                    pen.as_ref().map(|p| p as &dyn IPen),
                    rrect,
                    &empty_shadows,
                );
                ops += 1;
            }
            DrawCmd::UiQuads { quads } => {
                if !quads.is_empty() {
                    let current = ctx.transform();
                    scratch_quads.clear();
                    scratch_quads.reserve(quads.len());
                    let cur_arr = [
                        current.m11 as f32,
                        current.m12 as f32,
                        current.m21 as f32,
                        current.m22 as f32,
                        current.m31 as f32,
                        current.m32 as f32,
                    ];
                    for q in quads {
                        let mut copy = *q;
                        if copy.transform == [0.0; 6] {
                            copy.transform = cur_arr;
                        } else {
                            let q_mat = copy.matrix() * current;
                            copy.transform = [
                                q_mat.m11 as f32,
                                q_mat.m12 as f32,
                                q_mat.m21 as f32,
                                q_mat.m22 as f32,
                                q_mat.m31 as f32,
                                q_mat.m32 as f32,
                            ];
                        }
                        scratch_quads.push(copy);
                    }
                    let batch = [UiPrimitiveBatch::Quads(scratch_quads.as_slice())];
                    ctx.draw_primitive_batches(&batch);
                    ops += scratch_quads.len() as u32;
                }
            }
            DrawCmd::DisplayList { list, tx, ty, opacity } => {
                let saved = ctx.transform();
                let pushed_t = *tx != 0.0 || *ty != 0.0;
                if pushed_t {
                    ctx.set_transform(Matrix::create_translation(*tx as f64, *ty as f64) * saved);
                }
                let pushed_op = *opacity < 0.9999;
                if pushed_op {
                    let b = (fallback_bounds.width > 0.0 && fallback_bounds.height > 0.0)
                        .then_some(fallback_bounds);
                    ctx.push_opacity((*opacity).clamp(0.0, 1.0) as f64, b);
                }
                ops += replay_display_list(
                    ctx,
                    renderer,
                    list,
                    fallback_bounds,
                    bounds_order,
                    scratch_quads,
                    caches,
                    in_fragment,
                );
                if pushed_op {
                    ctx.pop_opacity();
                }
                if pushed_t {
                    ctx.set_transform(saved);
                }
            }
            DrawCmd::PushClipRect { rect, rx, ry } => {
                if *rx > 0.0 || *ry > 0.0 {
                    ctx.push_clip_rounded(make_rounded_rect(*rect, *rx, *ry));
                } else {
                    ctx.push_clip(*rect);
                }
                stack.push(DrawStateEntry::ClipRect);
            }
            DrawCmd::PushClipGeometry { geometry } => {
                ctx.push_geometry_clip(&**geometry);
                stack.push(DrawStateEntry::ClipGeometry);
            }
            DrawCmd::PushTransform { matrix } => {
                let saved = ctx.transform();
                ctx.set_transform(*matrix * saved);
                stack.push(DrawStateEntry::Transform(saved));
            }
            DrawCmd::PushOpacity { opacity } => {
                let b = (fallback_bounds.width > 0.0 && fallback_bounds.height > 0.0)
                    .then_some(fallback_bounds);
                ctx.push_opacity((*opacity).clamp(0.0, 1.0) as f64, b);
                stack.push(DrawStateEntry::Opacity);
            }
            DrawCmd::PushBlendMode { mode } => {
                let layer_bounds = if fallback_bounds.width > 0.0 && fallback_bounds.height > 0.0 {
                    fallback_bounds
                } else {
                    Rect::new(0.0, 0.0, 4096.0, 4096.0)
                };
                if ctx.try_push_compositing_layer(*mode, 1.0, layer_bounds) {
                    stack.push(DrawStateEntry::CompositingLayer);
                } else if let Some(le) = ctx.as_drawing_context_impl_with_layer_effects() {
                    le.push_blend_layer(layer_bounds, *mode);
                    stack.push(DrawStateEntry::BlendLayer);
                } else {
                    stack.push(DrawStateEntry::Noop);
                }
            }
            DrawCmd::PushOpacityMaskGradient(d) => {
                let brush = ImmutableLinearGradientBrush::new(
                    &d.stops,
                    1.0,
                    None,
                    None,
                    d.spread,
                    Some(RelativePoint::new(d.x0 as f64, d.y0 as f64, RelativeUnit::Absolute)),
                    Some(RelativePoint::new(d.x1 as f64, d.y1 as f64, RelativeUnit::Absolute)),
                    None,
                );
                let effective = if d.bounds.width > 0.0 && d.bounds.height > 0.0 {
                    d.bounds
                } else {
                    fallback_bounds
                };
                ctx.push_opacity_mask(&brush, effective);
                stack.push(DrawStateEntry::OpacityMask);
            }
            DrawCmd::PushOpacityMaskBitmap { bitmap, bounds, opacity } => {
                let bmp = Rc::new(Bitmap::from_impl(bitmap.shared_bitmap()));
                let brush = ImmutableImageBrush::new(
                    Some(bmp),
                    AlignmentX::Center,
                    AlignmentY::Center,
                    None,
                    (*opacity).clamp(0.0, 1.0) as f64,
                    None,
                    RelativePoint::default(),
                    None,
                    Stretch::Fill,
                    TileMode::None,
                    None,
                );
                let effective = if bounds.width > 0.0 && bounds.height > 0.0 {
                    *bounds
                } else {
                    fallback_bounds
                };
                ctx.push_opacity_mask(&brush, effective);
                stack.push(DrawStateEntry::OpacityMask);
            }
            DrawCmd::Pop { count } => {
                for _ in 0..*count {
                    if let Some(entry) = stack.pop() {
                        pop_draw_state(ctx, entry);
                    }
                }
            }
        }
    }

    // Automatically unwind any unpopped states so a visual can never corrupt sibling visuals.
    while let Some(entry) = stack.pop() {
        pop_draw_state(ctx, entry);
    }

    ops
}

fn pop_draw_state(ctx: &mut dyn IDrawingContextImpl, entry: DrawStateEntry) {
    match entry {
        DrawStateEntry::ClipRect => ctx.pop_clip(),
        DrawStateEntry::ClipGeometry => ctx.pop_geometry_clip(),
        DrawStateEntry::Transform(saved) => ctx.set_transform(saved),
        DrawStateEntry::Opacity => ctx.pop_opacity(),
        DrawStateEntry::OpacityMask => ctx.pop_opacity_mask(),
        DrawStateEntry::CompositingLayer => ctx.pop_compositing_layer(),
        DrawStateEntry::BlendLayer => {
            if let Some(le) = ctx.as_drawing_context_impl_with_layer_effects() {
                le.pop_blend_layer();
            }
        }
        DrawStateEntry::Noop => {}
    }
}

fn make_pen(caches: &mut ReplayCaches, color: Color, width: f32, cap: PenLineCap) -> ImmutablePen {
    ImmutablePen::new(
        Some(caches.solid_immutable_brush(color)),
        (width as f64).max(0.0),
        None,
        cap,
        PenLineJoin::Miter,
        10.0,
    )
}

fn make_pen_ext(
    caches: &mut ReplayCaches,
    color: Color,
    width: f32,
    cap: PenLineCap,
    join: PenLineJoin,
    miter_limit: f32,
    dash_offset: f32,
    dashes: &[f64],
) -> ImmutablePen {
    let dash_style = if dashes.is_empty() {
        None
    } else {
        Some(Rc::new(ImmutableDashStyle::new(Some(dashes), dash_offset as f64)))
    };
    ImmutablePen::new(
        Some(caches.solid_immutable_brush(color)),
        (width as f64).max(0.0),
        dash_style,
        cap,
        join,
        (miter_limit as f64).max(1.0),
    )
}

fn make_rounded_rect(rect: Rect, rx: f32, ry: f32) -> RoundedRect {
    if rx > 0.0 || ry > 0.0 {
        let r = Vector::new(rx.max(0.0) as f64, ry.max(0.0) as f64);
        RoundedRect::new(rect, r, r, r, r)
    } else {
        RoundedRect::from_rect(rect)
    }
}

/// Returns true when an axis-aligned rectangular `clip` on a simple leaf visual provably encloses
/// every emitted primitive (solid fill + up to 4 simple geometric draw commands), allowing the
/// compositor to skip redundant `push_clip`/`pop_clip` state switches and keep GPU batching intact.
#[inline]
fn can_elide_leaf_axis_aligned_clip(node: &VisualNode, local_rect: Rect, clip: Rect) -> bool {
    if clip.width <= 0.0
        || clip.height <= 0.0
        || node.display_list.is_some()
        || node.drop_shadow.is_some()
        || node.blur_radius > 0.0
        || node.draw_list.len() > 4
    {
        return false;
    }
    let clip_r = clip.right();
    let clip_b = clip.bottom();
    if !(clip.x.is_finite() && clip.y.is_finite() && clip_r.is_finite() && clip_b.is_finite()) {
        return false;
    }
    if node.solid_color.a > 0 && local_rect.width > 0.0 && local_rect.height > 0.0 {
        if !(local_rect.x >= clip.x
            && local_rect.y >= clip.y
            && local_rect.right() <= clip_r
            && local_rect.bottom() <= clip_b)
        {
            return false;
        }
    }
    for cmd in &node.draw_list {
        match cmd {
            DrawCmd::Rect { rect, stroke, .. } => {
                let pad = stroke.map(|(_, w)| (w.max(0.0) as f64) * 0.5).unwrap_or(0.0);
                if !(rect.width >= 0.0
                    && rect.height >= 0.0
                    && rect.x - pad >= clip.x
                    && rect.y - pad >= clip.y
                    && rect.right() + pad <= clip_r
                    && rect.bottom() + pad <= clip_b)
                {
                    return false;
                }
            }
            DrawCmd::Ellipse { cx, cy, rx, ry, stroke, .. } => {
                let pad = stroke.map(|(_, w)| (w.max(0.0) as f64) * 0.5).unwrap_or(0.0);
                let l = (*cx - *rx) as f64 - pad;
                let t = (*cy - *ry) as f64 - pad;
                let r = (*cx + *rx) as f64 + pad;
                let b = (*cy + *ry) as f64 + pad;
                if !(*rx >= 0.0 && *ry >= 0.0 && l >= clip.x && t >= clip.y && r <= clip_r && b <= clip_b) {
                    return false;
                }
            }
            DrawCmd::Line { p1, p2, width, .. } => {
                // 0.75 * width conservatively covers Butt, Round, and Square (0.5 * sqrt(2)) caps.
                let pad = (width.max(0.0) as f64) * 0.75;
                if !(p1.x.min(p2.x) - pad >= clip.x
                    && p1.y.min(p2.y) - pad >= clip.y
                    && p1.x.max(p2.x) + pad <= clip_r
                    && p1.y.max(p2.y) + pad <= clip_b)
                {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

fn transform_rect_to_pixel_rect(rect: Rect, matrix: Matrix, scale: f64) -> Option<PixelRect> {
    if !rect.x.is_finite()
        || !rect.y.is_finite()
        || !rect.width.is_finite()
        || !rect.height.is_finite()
        || rect.width <= 0.0
        || rect.height <= 0.0
    {
        return None;
    }
    if matrix.m12 == 0.0 && matrix.m21 == 0.0 && !matrix.contains_perspective() {
        let x0 = (rect.x * matrix.m11 + matrix.m31) * scale;
        let x1 = ((rect.x + rect.width) * matrix.m11 + matrix.m31) * scale;
        let y0 = (rect.y * matrix.m22 + matrix.m32) * scale;
        let y1 = ((rect.y + rect.height) * matrix.m22 + matrix.m32) * scale;
        let (min_x, max_x) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
        let (min_y, max_y) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
        if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
            return None;
        }
        let l = min_x.floor().clamp(-1_000_000.0, 1_000_000.0) as i32;
        let t = min_y.floor().clamp(-1_000_000.0, 1_000_000.0) as i32;
        let r = max_x.ceil().clamp(-1_000_000.0, 1_000_000.0) as i32;
        let b = max_y.ceil().clamp(-1_000_000.0, 1_000_000.0) as i32;
        if r <= l || b <= t {
            return None;
        }
        return Some(PixelRect::new(l, t, r - l, b - t));
    }
    let pts = [
        matrix.transform(Point::new(rect.x, rect.y)),
        matrix.transform(Point::new(rect.right(), rect.y)),
        matrix.transform(Point::new(rect.right(), rect.bottom())),
        matrix.transform(Point::new(rect.x, rect.bottom())),
    ];
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in pts {
        if !p.x.is_finite() || !p.y.is_finite() {
            return None;
        }
        min_x = min_x.min(p.x * scale);
        min_y = min_y.min(p.y * scale);
        max_x = max_x.max(p.x * scale);
        max_y = max_y.max(p.y * scale);
    }
    let l = min_x.floor().clamp(-1_000_000.0, 1_000_000.0) as i32;
    let t = min_y.floor().clamp(-1_000_000.0, 1_000_000.0) as i32;
    let r = max_x.ceil().clamp(-1_000_000.0, 1_000_000.0) as i32;
    let b = max_y.ceil().clamp(-1_000_000.0, 1_000_000.0) as i32;
    if r <= l || b <= t {
        return None;
    }
    Some(PixelRect::new(l, t, r - l, b - t))
}

#[inline]
fn pixel_rects_intersect(a: PixelRect, b: PixelRect) -> bool {
    a.width > 0
        && a.height > 0
        && b.width > 0
        && b.height > 0
        && a.x < b.x.saturating_add(b.width)
        && b.x < a.x.saturating_add(a.width)
        && a.y < b.y.saturating_add(b.height)
        && b.y < a.y.saturating_add(a.height)
}

#[inline]
fn intersect_pixel_rects(a: PixelRect, b: PixelRect) -> Option<PixelRect> {
    let l = a.x.max(b.x);
    let t = a.y.max(b.y);
    let r = a.x.saturating_add(a.width).min(b.x.saturating_add(b.width));
    let bot = a.y.saturating_add(a.height).min(b.y.saturating_add(b.height));
    if r > l && bot > t {
        Some(PixelRect::new(l, t, r - l, bot - t))
    } else {
        None
    }
}

#[inline]
fn union_opt_pixel_rects(a: Option<PixelRect>, b: Option<PixelRect>) -> Option<PixelRect> {
    match (a, b) {
        (Some(x), Some(y)) => {
            let l = x.x.min(y.x);
            let t = x.y.min(y.y);
            let r = x.x.saturating_add(x.width).max(y.x.saturating_add(y.width));
            let bot = x.y.saturating_add(x.height).max(y.y.saturating_add(y.height));
            if r > l && bot > t {
                Some(PixelRect::new(l, t, r - l, bot - t))
            } else {
                None
            }
        }
        (Some(x), None) => Some(x),
        (None, Some(y)) => Some(y),
        (None, None) => None,
    }
}

#[inline]
fn union_rects(a: Rect, b: Rect) -> Rect {
    let l = a.x.min(b.x);
    let t = a.y.min(b.y);
    let r = a.right().max(b.right());
    let bot = a.bottom().max(b.bottom());
    Rect::new(l, t, (r - l).max(0.0), (bot - t).max(0.0))
}

fn transform_rect_to_rect(rect: Rect, matrix: Matrix) -> Option<Rect> {
    if !rect.x.is_finite()
        || !rect.y.is_finite()
        || !rect.width.is_finite()
        || !rect.height.is_finite()
        || rect.width <= 0.0
        || rect.height <= 0.0
    {
        return None;
    }
    let pts = [
        matrix.transform(Point::new(rect.x, rect.y)),
        matrix.transform(Point::new(rect.right(), rect.y)),
        matrix.transform(Point::new(rect.right(), rect.bottom())),
        matrix.transform(Point::new(rect.x, rect.bottom())),
    ];
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in pts {
        if !p.x.is_finite() || !p.y.is_finite() {
            return None;
        }
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }
    let w = max_x - min_x;
    let h = max_y - min_y;
    (w > 0.0 && h > 0.0).then_some(Rect::new(min_x, min_y, w, h))
}

#[inline]
fn is_axis_aligned_positive_scale(m: Matrix) -> bool {
    !m.contains_perspective()
        && m.m12.abs() < 1e-6
        && m.m21.abs() < 1e-6
        && m.m11 > 0.0
        && m.m22 > 0.0
}

fn point_in_rounded_rect(pt: Point, rect: Rect, rx: f64, ry: f64) -> bool {
    if pt.x < rect.x || pt.x > rect.right() || pt.y < rect.y || pt.y > rect.bottom() {
        return false;
    }
    if rx <= 0.0 || ry <= 0.0 {
        return true;
    }
    let rx = rx.min(rect.width * 0.5);
    let ry = ry.min(rect.height * 0.5);
    let dx = if pt.x < rect.x + rx {
        (rect.x + rx) - pt.x
    } else if pt.x > rect.right() - rx {
        pt.x - (rect.right() - rx)
    } else {
        0.0
    };
    let dy = if pt.y < rect.y + ry {
        (rect.y + ry) - pt.y
    } else if pt.y > rect.bottom() - ry {
        pt.y - (rect.bottom() - ry)
    } else {
        0.0
    };
    if dx == 0.0 || dy == 0.0 {
        return true;
    }
    (dx * dx) / (rx * rx) + (dy * dy) / (ry * ry) <= 1.0
}

pub fn map_blend_mode(code: u32) -> BitmapBlendingMode {
    match code {
        1 => BitmapBlendingMode::SourceOver,
        2 => BitmapBlendingMode::Source,
        3 => BitmapBlendingMode::Destination,
        4 => BitmapBlendingMode::DestinationOver,
        5 => BitmapBlendingMode::SourceIn,
        6 => BitmapBlendingMode::DestinationIn,
        7 => BitmapBlendingMode::SourceOut,
        8 => BitmapBlendingMode::DestinationOut,
        9 => BitmapBlendingMode::SourceAtop,
        10 => BitmapBlendingMode::DestinationAtop,
        11 => BitmapBlendingMode::Xor,
        12 => BitmapBlendingMode::Plus,
        13 => BitmapBlendingMode::Screen,
        14 => BitmapBlendingMode::Overlay,
        15 => BitmapBlendingMode::Darken,
        16 => BitmapBlendingMode::Lighten,
        17 => BitmapBlendingMode::ColorDodge,
        18 => BitmapBlendingMode::ColorBurn,
        19 => BitmapBlendingMode::HardLight,
        20 => BitmapBlendingMode::SoftLight,
        21 => BitmapBlendingMode::Difference,
        22 => BitmapBlendingMode::Exclusion,
        23 => BitmapBlendingMode::Multiply,
        24 => BitmapBlendingMode::Hue,
        25 => BitmapBlendingMode::Saturation,
        26 => BitmapBlendingMode::Color,
        27 => BitmapBlendingMode::Luminosity,
        _ => BitmapBlendingMode::SourceOver,
    }
}

#[cfg(all(test, feature = "vello-cpu"))]
mod raw_handle_offscreen_tests {
    use super::*;

    #[test]
    fn vello_cpu_android_ndk_raw_handle_routes_to_offscreen_without_panicking() {
        let renderer = Renderer::vello_cpu();
        let handles = FerroHostRawHandles {
            window_kind: FERRO_HOST_RAW_WIN_ANDROID_NDK,
            display_kind: FERRO_HOST_RAW_DISP_ANDROID,
            window_ptr: 0x1000,
            display_ptr: 0,
            extra_ptr: 0,
        };
        let target = HostTarget::create_for_raw_handle(1, renderer, handles, 1080, 2400, 2.625)
            .expect("VelloCpu AndroidNdk raw handle must fall back cleanly to offscreen");
        assert!(matches!(target.backing, TargetBacking::Offscreen(_)));
        assert_eq!(target.physical_width, 1080);
        assert_eq!(target.physical_height, 2400);
    }

    struct TestLockedFb {
        pixels: Arc<std::sync::Mutex<Vec<u8>>>,
        size: PixelSize,
        dpi: Vector,
    }

    impl ferroui_graphics_contracts::platform::ILockedFramebuffer for TestLockedFb {
        fn address(&self) -> *mut u8 {
            let mut guard = self.pixels.lock().unwrap();
            guard.as_mut_ptr()
        }
        fn with_data(&self, access: &mut dyn FnMut(&mut [u8])) {
            let mut guard = self.pixels.lock().unwrap();
            access(&mut guard);
        }
        fn size(&self) -> PixelSize {
            self.size
        }
        fn row_bytes(&self) -> i32 {
            self.size.width * 4
        }
        fn dpi(&self) -> Vector {
            self.dpi
        }
        fn format(&self) -> ferroui_graphics_contracts::PixelFormat {
            ferroui_graphics_contracts::PixelFormat::RGBA8888
        }
        fn alpha_format(&self) -> ferroui_graphics_contracts::AlphaFormat {
            ferroui_graphics_contracts::AlphaFormat::Premul
        }
        fn dispose(&self) {}
    }

    struct TestFbSurface {
        pixels: Arc<std::sync::Mutex<Vec<u8>>>,
        size: PixelSize,
        dpi: Vector,
        retains: bool,
    }

    impl ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface for TestFbSurface {
        fn as_framebuffer_surface(
            &self,
        ) -> Option<&dyn ferroui_graphics_contracts::platform::surfaces::IFramebufferPlatformSurface> {
            Some(self)
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    impl ferroui_graphics_contracts::platform::surfaces::IFramebufferPlatformSurface for TestFbSurface {
        fn create_framebuffer_render_target(
            &self,
        ) -> Rc<dyn ferroui_graphics_contracts::platform::surfaces::IFramebufferRenderTarget> {
            let pixels = self.pixels.clone();
            let size = self.size;
            let dpi = self.dpi;
            let retains = self.retains;
            let locked_once = std::cell::Cell::new(false);
            Rc::new(
                ferroui_graphics_contracts::platform::surfaces::FuncFramebufferRenderTarget::with_scene_info(
                    move |_| {
                        let prev_retained = retains && locked_once.replace(true);
                        let fb: Rc<dyn ferroui_graphics_contracts::platform::ILockedFramebuffer> =
                            Rc::new(TestLockedFb { pixels: pixels.clone(), size, dpi });
                        (
                            fb,
                            ferroui_graphics_contracts::platform::surfaces::FramebufferLockProperties {
                                previous_frame_is_retained: prev_retained,
                            },
                        )
                    },
                    retains,
                ),
            )
        }
    }

    fn read_rgba(pixels: &Arc<std::sync::Mutex<Vec<u8>>>, width: usize, x: usize, y: usize) -> [u8; 4] {
        let guard = pixels.lock().unwrap();
        let idx = (y * width + x) * 4;
        [guard[idx], guard[idx + 1], guard[idx + 2], guard[idx + 3]]
    }

    /// Regression test for #2656: HiDPI 2x window targets must fill 100% of the physical
    /// framebuffer in BOTH the retained-layer path (`previous_frame_is_retained = false`,
    /// where backends like SkiaGraphite/Vello report `layer.dpi() = 192` while drawing in
    /// physical pixel coordinates) AND the direct retained-frame path
    /// (`previous_frame_is_retained = true`, e.g. Quartz Metal / VelloMetal).
    #[test]
    fn hidpi_2x_window_target_fills_full_physical_surface_across_retained_layer_and_direct_paths() {
        for (retains, force_full) in [(false, false), (true, false), (false, true)] {
            let phys_w = 200u32;
            let phys_h = 100u32;
            let scale = 2.0f32;
            let pixels = Arc::new(std::sync::Mutex::new(vec![0u8; (phys_w * phys_h * 4) as usize]));
            let fb_surface = Arc::new(TestFbSurface {
                pixels: pixels.clone(),
                size: PixelSize::new(phys_w as i32, phys_h as i32),
                dpi: Vector::new(192.0, 192.0),
                retains,
            });
            let renderer = Renderer::vello_cpu();
            let surfaces: [Arc<dyn ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface>; 1] =
                [fb_surface];
            let surface = renderer.create_surface(&surfaces, PixelSize::new(phys_w as i32, phys_h as i32), scale as f64);

            let mut target = HostTarget::new_common(
                1,
                renderer.clone(),
                TargetBacking::Window {
                    surface,
                    shadow_offscreen: None,
                    external_surface: None,
                    retained_layer: None,
                    retained_layer_size: (0, 0),
                },
                phys_w,
                phys_h,
                scale,
            );
            let mut compositor = HostCompositor::new(0, renderer, None);
            compositor.force_full_redraw = force_full;

            // Logical 100x50 opaque red root visual must cover all 200x100 physical pixels at 2x Retina.
            target.visual_create(1, 0);
            target.visual_set_bounds(1, 0.0, 0.0, 100.0, 50.0);
            target.visual_set_solid_color(1, 0xFF00_00FF);
            target.set_root(1);

            target.render_frame(&compositor, 0.0).expect("frame 1");
            // Frame 1: bottom-right physical quadrant (150, 75) MUST be opaque red (not black!).
            let p1_tl = read_rgba(&pixels, phys_w as usize, 20, 20);
            let p1_br = read_rgba(&pixels, phys_w as usize, 150, 75);
            assert_eq!(
                p1_tl, [255, 0, 0, 255],
                "retains={retains} force_full={force_full}: frame 1 top-left pixel must be red"
            );
            assert_eq!(
                p1_br, [255, 0, 0, 255],
                "retains={retains} force_full={force_full}: frame 1 bottom-right physical pixel must be red (full 2x fill)"
            );

            // Frame 2: dirty-rect update placing an opaque green child visual in logical (60..100, 30..50)
            // -> physical (120..200, 60..100) must paint physical (160, 80) on both retained & direct paths.
            target.visual_create(2, 0);
            target.visual_set_bounds(2, 60.0, 30.0, 40.0, 20.0);
            target.visual_set_solid_color(2, 0x00FF_00FF);
            target.visual_add_child(1, 2, 0);

            target.render_frame(&compositor, 0.016).expect("frame 2");
            let p2_tl = read_rgba(&pixels, phys_w as usize, 20, 20);
            let p2_br = read_rgba(&pixels, phys_w as usize, 160, 80);
            assert_eq!(
                p2_tl, [255, 0, 0, 255],
                "retains={retains} force_full={force_full}: untouched top-left stays red"
            );
            assert_eq!(
                p2_br, [0, 255, 0, 255],
                "retains={retains} force_full={force_full}: frame 2 bottom-right dirty update must land at 2x physical coords"
            );
        }
    }

    #[test]
    fn visual_table_dense_and_overflow_roundtrip() {
        let mut tbl = VisualTable::new();
        let ids = [1u32, 42, (VISUAL_DENSE_LIMIT - 1) as u32, VISUAL_DENSE_LIMIT as u32, u32::MAX];
        for &id in &ids {
            assert!(tbl.insert(id, VisualNode::new(id, VisualKind::SolidColor)).is_none());
        }
        assert_eq!(tbl.len(), ids.len());
        for &id in &ids {
            assert!(tbl.contains_key(&id));
            assert_eq!(tbl.get(&id).unwrap().id, id);
            tbl.get_mut(&id).unwrap().user_tag = id as u64;
        }
        let mut seen = Vec::new();
        tbl.for_each(|id, n| {
            assert_eq!(n.user_tag, id as u64);
            seen.push(id);
        });
        seen.sort_unstable();
        assert_eq!(seen, ids);
        for &id in &ids {
            assert_eq!(tbl.remove(&id).unwrap().id, id);
            assert!(!tbl.contains_key(&id));
        }
        assert!(tbl.is_empty());
    }

    #[test]
    fn dense_id_set_and_step_index_clear_wrap_and_overflow() {
        let mut set = DenseIdSet::new();
        let mut idx = DenseStepIndex::new();
        let hi = (VISUAL_DENSE_LIMIT as u32) + 99;
        assert!(set.insert(5));
        assert!(!set.insert(5));
        assert!(set.insert(hi));
        assert!(!set.insert(hi));
        assert_eq!(set.len(), 2);
        idx.insert(5, 11);
        idx.insert(hi, 22);
        assert_eq!(idx.get(&5), Some(11));
        assert_eq!(idx.get(&hi), Some(22));

        // Force generation wraparound through u32::MAX -> 0 -> 1.
        set.gen = u32::MAX;
        set.clear();
        assert_eq!(set.len(), 0);
        assert!(set.insert(5));
        assert!(set.insert(hi));

        idx.gen = u32::MAX;
        idx.clear();
        assert_eq!(idx.get(&5), None);
        assert_eq!(idx.get(&hi), None);
        idx.insert(5, 77);
        assert_eq!(idx.get(&5), Some(77));
    }

    #[test]
    fn positioned_glyph_cache_reuses_arc_and_handles_hash_collisions() {
        let renderer = Renderer::vello_cpu();
        let host = HostRenderer { renderer, active_backend: FERRO_HOST_REN_AUTO };
        let run_a = host
            .create_glyph_run_utf8(None, 14.0, 400, 0, "hello", Point::new(0.0, 0.0))
            .unwrap();
        let run_b = host
            .create_glyph_run_utf8(None, 14.0, 400, 0, "world", Point::new(0.0, 0.0))
            .unwrap();

        let mut caches = ReplayCaches::new();
        let em_bits = 14.0f64.to_bits();
        let ids_a = [1u8, 0, 2, 0];
        let ids_b = [3u8, 0, 4, 0];
        // Deliberately use the exact same hash bucket to verify collision safety.
        let forced_hash = 0xDEADBEEF_u64;
        caches.insert_positioned(forced_hash, 10, em_bits, 0, 2, &ids_a, &[], &[], Arc::clone(&run_a));
        caches.insert_positioned(forced_hash, 10, em_bits, 0, 2, &ids_b, &[], &[], Arc::clone(&run_b));

        let hit_a = caches.get_positioned(forced_hash, 10, em_bits, 0, 2, &ids_a, &[], &[]).unwrap();
        let hit_b = caches.get_positioned(forced_hash, 10, em_bits, 0, 2, &ids_b, &[], &[]).unwrap();
        assert!(Arc::ptr_eq(&hit_a, &run_a));
        assert!(Arc::ptr_eq(&hit_b, &run_b));
        // Different font_handle or em_bits must miss.
        assert!(caches.get_positioned(forced_hash, 11, em_bits, 0, 2, &ids_a, &[], &[]).is_none());
        assert!(caches.get_positioned(forced_hash, 10, 16.0f64.to_bits(), 0, 2, &ids_a, &[], &[]).is_none());

        // Move cur -> prev and verify promotion on hit.
        std::mem::swap(&mut caches.positioned_cur, &mut caches.positioned_prev);
        caches.positioned_cur.clear();
        caches.positioned_cur_count = 0;
        let promoted = caches.get_positioned(forced_hash, 10, em_bits, 0, 2, &ids_a, &[], &[]).unwrap();
        assert!(Arc::ptr_eq(&promoted, &run_a));
        assert_eq!(caches.positioned_cur_count, 1);
    }

    #[test]
    fn leaf_clip_elision_respects_bounds_stroke_and_nan() {
        let mut node = VisualNode::new(1, VisualKind::DrawList);
        let clip = Rect::new(0.0, 0.0, 100.0, 50.0);
        node.draw_list.push(DrawCmd::Rect {
            rect: Rect::new(1.0, 1.0, 98.0, 48.0),
            rx: 0.0,
            ry: 0.0,
            fill: Some(Color::from_argb(255, 10, 20, 30)),
            stroke: Some((Color::from_argb(255, 0, 0, 0), 2.0)),
        });
        assert!(can_elide_leaf_axis_aligned_clip(&node, clip, clip));
        // Stroke of 4.0 extends 2px past 1.0 -> outside clip.x = 0.0.
        node.draw_list[0] = DrawCmd::Rect {
            rect: Rect::new(1.0, 1.0, 98.0, 48.0),
            rx: 0.0,
            ry: 0.0,
            fill: None,
            stroke: Some((Color::from_argb(255, 0, 0, 0), 4.0)),
        };
        assert!(!can_elide_leaf_axis_aligned_clip(&node, clip, clip));
        // Empty clip must never elide.
        assert!(!can_elide_leaf_axis_aligned_clip(&node, clip, Rect::new(0.0, 0.0, 0.0, 50.0)));
        // NaN rect must never elide.
        node.draw_list[0] = DrawCmd::Rect {
            rect: Rect::new(f64::NAN, 1.0, 10.0, 10.0),
            rx: 0.0,
            ry: 0.0,
            fill: Some(Color::from_argb(255, 0, 0, 0)),
            stroke: None,
        };
        assert!(!can_elide_leaf_axis_aligned_clip(&node, clip, clip));
    }

    #[test]
    fn spatial_grid_lazy_rebuild_mark_dynamic_and_wide_parallel_prep() {
        let renderer = Renderer::vello_cpu();
        let mut target = HostTarget::create_offscreen(1, renderer.clone(), 400, 400, 1.0).unwrap();
        let compositor = HostCompositor::new(0, renderer, None);

        target.visual_create(1, FERRO_HOST_VISUAL_CONTAINER);
        target.visual_set_bounds(1, 0.0, 0.0, 400.0, 400.0);
        target.set_root(1);

        // 2,500 flat leaves exercise BOTH parallel flat leaf prep (>=1024) AND parallel spatial
        // grid rebuild (>=2048).
        let n = 2500u32;
        let mut children = Vec::with_capacity(n as usize);
        for i in 0..n {
            let vid = i + 2;
            target.visual_create(vid, FERRO_HOST_VISUAL_SOLID_COLOR);
            let x = ((i % 50) * 8) as f32;
            let y = ((i / 50) * 8) as f32;
            target.visual_set_bounds(vid, x, y, 6.0, 6.0);
            target.visual_set_solid_color(vid, 0xFF00_00FF);
            children.push((vid, i as i32));
        }
        target.visual_set_children(1, &children);

        // Frame 1 is a full redraw: spatial grid must stay deferred (dirty=true, active=false).
        let stats1 = target.render_frame(&compositor, 0.0).unwrap();
        assert_eq!(stats1.full_redraw, 1);
        assert_eq!(stats1.visuals_rendered, n);
        assert!(target.step_grid.dirty);
        assert!(!target.step_grid.active);

        // Verify strict deterministic child ordering preserved by parallel flat prep.
        let drawn_ids: Vec<u32> = target
            .scratch_render_steps
            .iter()
            .filter_map(|s| match s {
                PreparedStep::DrawVisual(pv) => Some(pv.visual_id),
                _ => None,
            })
            .collect();
        assert_eq!(drawn_ids.len(), n as usize);
        for (i, &vid) in drawn_ids.iter().enumerate() {
            assert_eq!(vid, (i as u32) + 2);
        }

        // Frame 2 dirties a single leaf: partial dirty pass lazily builds the spatial grid!
        target.visual_set_solid_color(2, 0x00FF_00FF);
        let stats2 = target.render_frame(&compositor, 0.016).unwrap();
        assert_eq!(stats2.full_redraw, 0);
        assert!(!target.step_grid.dirty);
        assert!(target.step_grid.active);
        assert!(stats2.visuals_rendered < 16);

        // Repeated mark_dynamic on the same unit is O(1) deduped; 256 distinct dynamic units disables grid.
        let unit0 = 0u32;
        target.step_grid.mark_dynamic(unit0, Some(PixelRect::new(0, 0, 6, 6)));
        target.step_grid.mark_dynamic(unit0, Some(PixelRect::new(1, 1, 6, 6)));
        assert_eq!(target.step_grid.unbounded.len(), 1);
        for u in 1..256u32 {
            target.step_grid.mark_dynamic(u, Some(PixelRect::new(0, 0, 6, 6)));
        }
        assert!(!target.step_grid.active);
    }
}


