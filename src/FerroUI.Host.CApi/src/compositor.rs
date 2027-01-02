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
use ferroui_rendering_contracts::platform::{
    ISpatialHitTestTarget, MovedPixels, SpatialEntityKind, SpatialEntityRecord, SpatialMarqueeMode,
    SpatialMarqueeShape,
};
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
use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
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
    /// Cached per-visual compiled GPU fragment (`IDrawingContextImplWithFragments`) tagged with
    /// the global `bitmap_mutation_epoch()` at capture time.
    pub cached_fragment: RefCell<Option<(u64, Rc<dyn IDrawingFragment>)>>,
    /// Number of consecutive renders with unchanged draw list and transform; gates promotion to
    /// `cached_fragment` so animated/per-frame draw lists never allocate throwaway fragments.
    pub unchanged_render_count: std::cell::Cell<u16>,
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
            cached_fragment: RefCell::new(None),
            unchanged_render_count: std::cell::Cell::new(0),
            last_world_bounds: None,
            cached_world_transform: Matrix::IDENTITY,
            content_dirty: true,
        }
    }

    #[inline]
    pub fn invalidate_fragment(&self) {
        *self.cached_fragment.borrow_mut() = None;
        self.unchanged_render_count.set(0);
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

/// Two-generation bounded LRU-like text & brush caches shared across replay passes (zero String
/// cloning on hits, zero sudden full-cache wipe cliffs).
#[derive(Default)]
struct ReplayCaches {
    single_cur: FxHashMap<TextShapeCacheKey, Arc<dyn IGlyphRunImpl>>,
    single_prev: FxHashMap<TextShapeCacheKey, Arc<dyn IGlyphRunImpl>>,
    wrapped_cur: FxHashMap<WrappedTextCacheKey, Arc<Vec<(f32, f32, Arc<dyn IGlyphRunImpl>)>>>,
    wrapped_prev: FxHashMap<WrappedTextCacheKey, Arc<Vec<(f32, f32, Arc<dyn IGlyphRunImpl>)>>>,
    solid_brushes: FxHashMap<u32, Rc<ImmutableSolidColorBrush>>,
}

impl ReplayCaches {
    fn new() -> Self {
        Self {
            single_cur: FxHashMap::default(),
            single_prev: FxHashMap::default(),
            wrapped_cur: FxHashMap::default(),
            wrapped_prev: FxHashMap::default(),
            solid_brushes: FxHashMap::default(),
        }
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
        if self.single_cur.len() >= 2048 {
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
        if self.wrapped_cur.len() >= 512 {
            std::mem::swap(&mut self.wrapped_cur, &mut self.wrapped_prev);
            self.wrapped_cur.clear();
        }
        self.wrapped_cur.insert(key, lines);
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
    pub visuals: FxHashMap<u32, VisualNode>,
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
    scratch_step_index: FxHashMap<u32, usize>,
    scratch_visited: FxHashSet<u32>,
    scratch_dirty_visit: FxHashSet<u32>,
    scratch_occluded: PixelRegion,
    scratch_rendered_ids: FxHashSet<u32>,
    scratch_quads: Vec<UiQuad>,
    scratch_bounds_updates: Vec<(u32, Matrix, Option<PixelRect>)>,
    pub(crate) scratch_glyphs: Vec<GlyphInfo>,
    /// Queued hardware scroll-blit moves (from `OP_VISUAL_SCROLL_OFFSET`) applied to retained layers.
    pending_scroll_moves: SmallVec<[MovedPixels; 4]>,
    /// Last observed global bitmap mutation epoch (auto-dirties bitmap-referencing visuals on in-place update).
    last_bitmap_mutation_epoch: u64,
    /// Bounded two-generation UTF-8 glyph-run, wrapped-text, and solid-brush caches.
    replay_caches: ReplayCaches,
    /// Monotonic epoch incremented on any visual hierarchy, geometry, clip, visibility,
    /// opacity, tag, or `hit_test_visible` mutation so the spatial hit-test index rebuilds
    /// only when hit-testable state actually changes.
    hit_test_epoch: u64,
    /// Lazily built spatial acceleration grid for O(1) `hit_test_point` and `hit_test_rect`.
    hit_test_cache: RefCell<HitTestSpatialCache>,
    /// Optional ProGPU / backend-native spatial hit-test index (`ProGpuSpatialIndex`) wired when
    /// running on a live ProGPU backend; falls back to `hit_test_cache` on CPU/software.
    gpu_spatial_index: RefCell<Option<Arc<dyn ISpatialHitTestTarget>>>,
    /// Last hit-test epoch uploaded into `gpu_spatial_index`.
    gpu_spatial_epoch: Cell<u64>,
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
        let gpu_spatial = resolve_host_spatial_index(&renderer);
        Self {
            compositor_handle,
            renderer,
            backing,
            physical_width,
            physical_height,
            scale,
            clear_color: Color::from_argb(255, 0, 0, 0),
            root_visual: None,
            visuals: FxHashMap::default(),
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
            scratch_step_index: FxHashMap::default(),
            scratch_visited: FxHashSet::default(),
            scratch_dirty_visit: FxHashSet::default(),
            scratch_occluded: PixelRegion::new(),
            scratch_rendered_ids: FxHashSet::default(),
            scratch_quads: Vec::with_capacity(64),
            scratch_bounds_updates: Vec::with_capacity(256),
            scratch_glyphs: Vec::with_capacity(64),
            pending_scroll_moves: SmallVec::new(),
            last_bitmap_mutation_epoch: bitmap_mutation_epoch(),
            replay_caches: ReplayCaches::new(),
            hit_test_epoch: 1,
            hit_test_cache: RefCell::new(HitTestSpatialCache::new()),
            gpu_spatial_index: RefCell::new(gpu_spatial),
            gpu_spatial_epoch: Cell::new(0),
            last_stats: FerroHostFrameStats::default(),
        }
    }

    /// Returns `true` when this target has an active GPU/native `ISpatialHitTestTarget`
    /// (such as `ProGpuSpatialIndex`) attached for broadphase acceleration.
    #[cfg(test)]
    pub fn has_gpu_spatial_index(&self) -> bool {
        self.gpu_spatial_index.borrow().is_some()
    }

    #[inline]
    fn invalidate_hit_test_cache(&mut self) {
        self.hit_test_epoch = self.hit_test_epoch.wrapping_add(1).max(1);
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
        self.invalidate_hit_test_cache();
    }

    pub fn visual_destroy(&mut self, visual_id: u32) {
        self.render_steps_valid = false;
        self.invalidate_hit_test_cache();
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
        self.invalidate_hit_test_cache();
        self.mark_full_dirty();
    }

    pub fn visual_clear_children(&mut self, parent_id: u32) {
        self.render_steps_valid = false;
        self.invalidate_hit_test_cache();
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
        self.invalidate_hit_test_cache();
        self.mark_visual_dirty(child_id, true);
    }

    pub fn visual_remove_child(&mut self, parent_id: u32, child_id: u32) {
        self.render_steps_valid = false;
        self.invalidate_hit_test_cache();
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
        self.invalidate_hit_test_cache();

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
            v.invalidate_fragment();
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
        let Some(&step_idx) = self.scratch_step_index.get(&visual_id) else {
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
        self.invalidate_hit_test_cache();
        self.mark_visual_dirty(visual_id, true);
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            v.bounds = new_bounds;
            v.invalidate_fragment();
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
        self.invalidate_hit_test_cache();
        self.mark_visual_dirty(visual_id, true);
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            v.transform = new_mat;
            v.invalidate_fragment();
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
        self.invalidate_hit_test_cache();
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
        self.invalidate_hit_test_cache();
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
        self.invalidate_hit_test_cache();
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
        self.invalidate_hit_test_cache();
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
            v.invalidate_fragment();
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
            self.mark_visual_dirty(vid, false);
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

        let mut hit_meta_changed = false;
        if let Some(tag) = user_tag {
            if v.user_tag != tag {
                hit_meta_changed = true;
            }
        }
        if let Some(htv) = hit_test_visible {
            if v.hit_test_visible != htv {
                hit_meta_changed = true;
            }
        }

        let any_visual_dirty = geom_changed || struct_changed || content_changed || opacity_changed;
        if geom_changed || struct_changed || opacity_changed || hit_meta_changed {
            self.invalidate_hit_test_cache();
        }
        if any_visual_dirty {
            self.mark_visual_dirty(visual_id, geom_changed || struct_changed || opacity_changed);
        }
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            if let Some(b) = bounds {
                if v.bounds != b {
                    v.bounds = b;
                    v.invalidate_fragment();
                }
            }
            if let Some(t) = transform {
                if v.transform != t {
                    v.transform = t;
                    v.invalidate_fragment();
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
                v.invalidate_fragment();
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
        let mut changed = false;
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            if v.user_tag != user_tag {
                v.user_tag = user_tag;
                changed = true;
            }
        }
        if changed {
            self.invalidate_hit_test_cache();
        }
    }

    pub fn visual_set_hit_test_visible(&mut self, visual_id: u32, visible: bool) {
        let mut changed = false;
        if let Some(v) = self.visuals.get_mut(&visual_id) {
            if v.hit_test_visible != visible {
                v.hit_test_visible = visible;
                changed = true;
            }
        }
        if changed {
            self.invalidate_hit_test_cache();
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
        self.invalidate_hit_test_cache();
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
            for (&vid, v) in &self.visuals {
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
            }
            for vid in bmp_visuals {
                if let Some(v) = self.visuals.get_mut(&vid) {
                    v.invalidate_fragment();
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
            step_grid.rebuild(&mut render_steps, viewport);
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

        let mut render_pass = |ctx: &mut dyn IDrawingContextImpl,
                               visuals: &FxHashMap<u32, VisualNode>,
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

    // ---- Exact Front-to-Back Spatial-Accelerated Native Hit-Testing ----

    fn ensure_hit_test_cache(&self) {
        let mut cache = self.hit_test_cache.borrow_mut();
        if cache.built_epoch != self.hit_test_epoch {
            cache.rebuild(self.root_visual, &self.visuals, self.hit_test_epoch);
        }
        if self.gpu_spatial_epoch.get() != self.hit_test_epoch {
            let spatial_opt = self.gpu_spatial_index.borrow();
            if let Some(ref spatial) = *spatial_opt {
                // Upload clipped world AABBs with outward f32 padding so f64->f32 quantization
                // never drops boundary hits; narrow-phase checks remain exact f64.
                let records: Vec<SpatialEntityRecord> = cache
                    .entries
                    .iter()
                    .enumerate()
                    .map(|(idx, e)| {
                        let pad = 1e-3f64;
                        SpatialEntityRecord::new(
                            (e.world_aabb[0] - pad) as f32,
                            (e.world_aabb[1] - pad) as f32,
                            (e.world_aabb[2] + pad) as f32,
                            (e.world_aabb[3] + pad) as f32,
                            idx as u32,
                            e.visual_id,
                            e.paint_order,
                            SpatialEntityKind::Aabb,
                            0,
                        )
                    })
                    .collect();
                let _ = spatial.clear_groups();
                if spatial.upload_entities(&records, &[]).is_ok()
                    && spatial.build_or_refit(false, true).is_ok()
                {
                    self.gpu_spatial_epoch.set(self.hit_test_epoch);
                }
            }
        }
    }

    pub fn hit_test_point(
        &self,
        x: f32,
        y: f32,
        out_hits: *mut FerroHostHitResult,
        cap: u32,
        out_count: *mut u32,
    ) -> FerroHostStatus {
        let mut hits: SmallVec<[FerroHostHitResult; 16]> = SmallVec::new();
        if x.is_finite() && y.is_finite() && self.root_visual.is_some() {
            self.ensure_hit_test_cache();
            let cache = self.hit_test_cache.borrow();
            let world_pt = Point::new(x as f64, y as f64);
            let used_gpu = if self.gpu_spatial_epoch.get() == self.hit_test_epoch {
                if let Some(ref spatial) = *self.gpu_spatial_index.borrow() {
                    if !cache.entries.is_empty() {
                        let matches =
                            spatial.query_point(x, y, 0.0, 0, None, cache.entries.len());
                        let mut ordered: SmallVec<[(u32, FerroHostHitResult); 16]> =
                            SmallVec::new();
                        for m in matches {
                            let eidx = m.entity_id;
                            if (eidx as usize) < cache.entries.len() {
                                if let Some(hit) = cache.test_entry_point(eidx, world_pt) {
                                    ordered.push((cache.entries[eidx as usize].paint_order, hit));
                                }
                            }
                        }
                        ordered.sort_by(|a, b| b.0.cmp(&a.0));
                        hits.extend(ordered.into_iter().map(|(_, h)| h));
                    }
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if !used_gpu {
                cache.query_point_into(world_pt, &mut hits);
            }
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

    /// Executes a front-to-back rectangular marquee hit test over visible hit-testable visuals
    /// using `ProGpuSpatialIndex` (when active) or the cached CPU spatial acceleration grid.
    ///
    /// - `crossing_mode == false` (**Window**): visual's effective clipped polygon must lie
    ///   completely inside `[x, x + width] x [y, y + height]`.
    /// - `crossing_mode == true` (**Crossing**): visual's effective clipped polygon intersects or
    ///   touches `[x, x + width] x [y, y + height]`.
    ///
    /// Returns `(hits, total_matches)` in front-to-back painter's order, with `hits.len() <= max_results`
    /// and `total_matches` reporting the complete match count prior to truncation.
    pub fn hit_test_rect(
        &self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        crossing_mode: bool,
        max_results: usize,
    ) -> (Vec<FerroHostHitResult>, u32) {
        if !x.is_finite()
            || !y.is_finite()
            || !width.is_finite()
            || !height.is_finite()
            || self.root_visual.is_none()
        {
            return (Vec::new(), 0);
        }
        let rx0 = (x as f64).min((x + width) as f64);
        let rx1 = (x as f64).max((x + width) as f64);
        let ry0 = (y as f64).min((y + height) as f64);
        let ry1 = (y as f64).max((y + height) as f64);
        let qrect = [rx0, ry0, rx1, ry1];

        self.ensure_hit_test_cache();
        if self.gpu_spatial_epoch.get() == self.hit_test_epoch {
            if let Some(ref spatial) = *self.gpu_spatial_index.borrow() {
                let cache = self.hit_test_cache.borrow();
                if cache.entries.is_empty() {
                    return (Vec::new(), 0);
                }
                let pad = 1e-3f64;
                // Broadphase always uses Crossing so rotated/clipped visuals whose unclipped AABB
                // extends past qrect are never missed before exact polygon-clipped Window checks.
                let (matches, _) = spatial.query_marquee(
                    (rx0 - pad) as f32,
                    (ry0 - pad) as f32,
                    (rx1 + pad) as f32,
                    (ry1 + pad) as f32,
                    SpatialMarqueeMode::Crossing,
                    SpatialMarqueeShape::Rect,
                    0,
                    None,
                    cache.entries.len(),
                );
                let candidates: Vec<u32> = matches
                    .into_iter()
                    .filter_map(|m| ((m.entity_id as usize) < cache.entries.len()).then_some(m.entity_id))
                    .collect();
                return cache.evaluate_rect_candidates(&candidates, qrect, crossing_mode, max_results);
            }
        }
        let mut cache = self.hit_test_cache.borrow_mut();
        cache.query_rect(qrect, crossing_mode, max_results)
    }

    #[cfg(all(test, feature = "vello-cpu"))]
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
        let mut visited: FxHashSet<u32> = FxHashSet::default();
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
    vp_w: i32,
    vp_h: i32,
    units: Vec<StepGridUnit>,
    cells: Vec<Vec<u32>>,
    unbounded: Vec<u32>,
    scratch_hits: Vec<u32>,
}

impl Default for StepSpatialGrid {
    fn default() -> Self {
        Self::new()
    }
}

impl StepSpatialGrid {
    fn new() -> Self {
        Self {
            active: false,
            vp_w: 0,
            vp_h: 0,
            units: Vec::new(),
            cells: Vec::new(),
            unbounded: Vec::new(),
            scratch_hits: Vec::new(),
        }
    }

    #[inline]
    fn cell_range(&self, r: PixelRect) -> Option<(usize, usize, usize, usize)> {
        if r.width <= 0 || r.height <= 0 || self.vp_w <= 0 || self.vp_h <= 0 {
            return None;
        }
        let x0 = r.x.max(0);
        let y0 = r.y.max(0);
        let x1 = r.x.saturating_add(r.width).min(self.vp_w);
        let y1 = r.y.saturating_add(r.height).min(self.vp_h);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let cx0 = ((x0 as i64 * SPATIAL_GRID_COLS as i64) / self.vp_w as i64)
            .clamp(0, (SPATIAL_GRID_COLS - 1) as i64) as usize;
        let cx1 = (((x1 - 1) as i64 * SPATIAL_GRID_COLS as i64) / self.vp_w as i64)
            .clamp(0, (SPATIAL_GRID_COLS - 1) as i64) as usize;
        let cy0 = ((y0 as i64 * SPATIAL_GRID_ROWS as i64) / self.vp_h as i64)
            .clamp(0, (SPATIAL_GRID_ROWS - 1) as i64) as usize;
        let cy1 = (((y1 - 1) as i64 * SPATIAL_GRID_ROWS as i64) / self.vp_h as i64)
            .clamp(0, (SPATIAL_GRID_ROWS - 1) as i64) as usize;
        Some((cx0, cx1, cy0, cy1))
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
            None => self.unbounded.push(uid),
        }
    }

    fn rebuild(&mut self, steps: &mut [PreparedStep], viewport: PixelRect) {
        self.units.clear();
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
                        let uid = self.units.len() as u32;
                        self.units.push(StepGridUnit {
                            start: idx,
                            end: pop_idx,
                            bounds: sb,
                            enclosing_scopes: scope_stack.iter().copied().collect(),
                        });
                        self.insert_unit(uid, sb);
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
                        let uid = self.units.len() as u32;
                        self.units.push(StepGridUnit {
                            start: idx,
                            end: pop_idx,
                            bounds: sb,
                            enclosing_scopes: scope_stack.iter().copied().collect(),
                        });
                        self.insert_unit(uid, sb);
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
                        self.insert_unit(uid, wb);
                    }
                    idx += 1;
                }
            }
        }
    }

    #[inline]
    fn mark_dynamic(&mut self, unit_idx: u32, new_bounds: Option<PixelRect>) {
        if let Some(u) = self.units.get_mut(unit_idx as usize) {
            u.bounds = new_bounds;
        }
        if !self.unbounded.contains(&unit_idx) {
            self.unbounded.push(unit_idx);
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

const HIT_GRID_MAX_DIM: u32 = 128;
const HIT_GRID_MAX_CELLS_PER_ENTRY: u32 = 64;
const HIT_GRID_EPS: f64 = 1e-6;

struct HitClipScope {
    world_transform: Matrix,
    inv_world: Matrix,
    clip_rect: Option<(Rect, f32, f32)>,
    clip_geometry: Option<Arc<dyn IGeometryImpl>>,
}

struct HitTestEntry {
    visual_id: u32,
    user_tag: u64,
    paint_order: u32,
    bounds_w: f64,
    bounds_h: f64,
    world_transform: Matrix,
    inv_world: Matrix,
    /// Tight world-space AABB `[min_x, min_y, max_x, max_y]` intersected with ancestor clip rects.
    world_aabb: [f64; 4],
    clip_chain_start: u32,
    clip_chain_len: u16,
}

/// Cached adaptive CSR tiled spatial grid over visible hit-testable visuals in `HostTarget`.
///
/// Entries are binned in strictly descending `paint_order` so single-point hit queries perform a
/// zero-allocation 2-way merge of one grid cell and the overflow bucket, matching exact
/// front-to-back DFS order without O(N) traversal on large retained scenes.
struct HitTestSpatialCache {
    built_epoch: u64,
    #[cfg(all(test, feature = "vello-cpu"))]
    rebuild_count: u64,
    entries: Vec<HitTestEntry>,
    clip_scopes: Vec<HitClipScope>,
    clip_chains: Vec<u32>,
    grid_width: u32,
    grid_height: u32,
    scene_min: [f64; 2],
    scene_max: [f64; 2],
    cell_offsets: Vec<u32>,
    cell_entries: Vec<u32>,
    seen_stamp: Vec<u32>,
    query_stamp: u32,
}

impl HitTestSpatialCache {
    fn new() -> Self {
        Self {
            built_epoch: 0,
            #[cfg(all(test, feature = "vello-cpu"))]
            rebuild_count: 0,
            entries: Vec::new(),
            clip_scopes: Vec::new(),
            clip_chains: Vec::new(),
            grid_width: 0,
            grid_height: 0,
            scene_min: [0.0, 0.0],
            scene_max: [0.0, 0.0],
            cell_offsets: Vec::new(),
            cell_entries: Vec::new(),
            seen_stamp: Vec::new(),
            query_stamp: 0,
        }
    }

    fn rebuild(&mut self, root_visual: Option<u32>, visuals: &FxHashMap<u32, VisualNode>, epoch: u64) {
        self.entries.clear();
        self.clip_scopes.clear();
        self.clip_chains.clear();
        self.grid_width = 0;
        self.grid_height = 0;
        self.cell_offsets.clear();
        self.cell_entries.clear();
        self.built_epoch = epoch;
        #[cfg(all(test, feature = "vello-cpu"))]
        {
            self.rebuild_count = self.rebuild_count.saturating_add(1);
        }

        let Some(root_id) = root_visual else {
            self.scene_min = [0.0, 0.0];
            self.scene_max = [0.0, 0.0];
            return;
        };

        let mut visited = FxHashSet::default();
        let mut active_clips: SmallVec<[u32; 8]> = SmallVec::new();
        let mut next_order = 0u32;
        self.collect_dfs(
            visuals,
            root_id,
            Matrix::IDENTITY,
            1.0,
            None,
            &mut visited,
            &mut active_clips,
            &mut next_order,
        );

        let n = self.entries.len();
        if n == 0 {
            self.scene_min = [0.0, 0.0];
            self.scene_max = [0.0, 0.0];
            return;
        }

        let mut smin = [f64::INFINITY, f64::INFINITY];
        let mut smax = [f64::NEG_INFINITY, f64::NEG_INFINITY];
        for e in &self.entries {
            smin[0] = smin[0].min(e.world_aabb[0]);
            smin[1] = smin[1].min(e.world_aabb[1]);
            smax[0] = smax[0].max(e.world_aabb[2]);
            smax[1] = smax[1].max(e.world_aabb[3]);
        }
        self.scene_min = smin;
        self.scene_max = smax;

        let ext_x = (smax[0] - smin[0]).max(1e-6);
        let ext_y = (smax[1] - smin[1]).max(1e-6);
        let max_dim = HIT_GRID_MAX_DIM as f64;
        let target_cells = ((n as f64) / 4.0).clamp(1.0, max_dim * max_dim);
        let aspect = (ext_x / ext_y).clamp(0.125, 8.0);
        let gw = (target_cells * aspect).sqrt().round().clamp(1.0, max_dim) as u32;
        let gh = (target_cells / aspect).sqrt().round().clamp(1.0, max_dim) as u32;
        self.grid_width = gw;
        self.grid_height = gh;

        let overflow = (gw * gh) as usize;
        let buckets = overflow + 1;
        let mut counts = vec![0u32; buckets];
        let inv_x = gw as f64 / ext_x;
        let inv_y = gh as f64 / ext_y;

        for e in &self.entries {
            let (cx0, cy0, cx1, cy1) = self.aabb_cell_range(e.world_aabb, inv_x, inv_y);
            let span = (cx1 - cx0 + 1) * (cy1 - cy0 + 1);
            if span > HIT_GRID_MAX_CELLS_PER_ENTRY {
                counts[overflow] += 1;
            } else {
                for cy in cy0..=cy1 {
                    let row = (cy * gw) as usize;
                    for cx in cx0..=cx1 {
                        counts[row + cx as usize] += 1;
                    }
                }
            }
        }

        self.cell_offsets.resize(buckets + 1, 0);
        let mut total = 0u32;
        for i in 0..buckets {
            self.cell_offsets[i] = total;
            total += counts[i];
        }
        self.cell_offsets[buckets] = total;
        self.cell_entries.resize(total as usize, 0);
        let mut cursors = self.cell_offsets[..buckets].to_vec();

        // Scatter in strictly descending paint_order (`entries` is ascending) so every cell slice
        // and the overflow slice are pre-sorted front-to-back with zero query-time sorting!
        for eidx in (0..n).rev() {
            let aabb = self.entries[eidx].world_aabb;
            let (cx0, cy0, cx1, cy1) = self.aabb_cell_range(aabb, inv_x, inv_y);
            let span = (cx1 - cx0 + 1) * (cy1 - cy0 + 1);
            if span > HIT_GRID_MAX_CELLS_PER_ENTRY {
                let slot = cursors[overflow] as usize;
                cursors[overflow] += 1;
                self.cell_entries[slot] = eidx as u32;
            } else {
                for cy in cy0..=cy1 {
                    let row = (cy * gw) as usize;
                    for cx in cx0..=cx1 {
                        let cell = row + cx as usize;
                        let slot = cursors[cell] as usize;
                        cursors[cell] += 1;
                        self.cell_entries[slot] = eidx as u32;
                    }
                }
            }
        }

        if self.seen_stamp.len() < n {
            self.seen_stamp.resize(n, 0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_dfs(
        &mut self,
        visuals: &FxHashMap<u32, VisualNode>,
        visual_id: u32,
        parent_world: Matrix,
        parent_opacity: f32,
        parent_clip_aabb: Option<[f64; 4]>,
        visited: &mut FxHashSet<u32>,
        active_clips: &mut SmallVec<[u32; 8]>,
        next_order: &mut u32,
    ) {
        if !visited.insert(visual_id) {
            return;
        }
        let Some(v) = visuals.get(&visual_id) else {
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

        let mut cur_clip_aabb = parent_clip_aabb;
        let pushed_clip = v.clip_rect.is_some() || v.clip_geometry.is_some();
        if pushed_clip {
            if let Some((clip, _, _)) = v.clip_rect {
                if let Some(clip_world) = transform_rect_inclusive_aabb(clip, world) {
                    cur_clip_aabb = match cur_clip_aabb {
                        Some(prev) => intersect_inclusive_aabb(prev, clip_world),
                        None => Some(clip_world),
                    };
                    if cur_clip_aabb.is_none() {
                        return;
                    }
                } else {
                    return;
                }
            }
            if let Some(ref geom) = v.clip_geometry {
                let geom_bounds = geom.bounds();
                if let Some(geom_world) = transform_rect_inclusive_aabb(geom_bounds, world) {
                    cur_clip_aabb = match cur_clip_aabb {
                        Some(prev) => intersect_inclusive_aabb(prev, geom_world),
                        None => Some(geom_world),
                    };
                    if cur_clip_aabb.is_none() {
                        return;
                    }
                } else {
                    return;
                }
            }
            let scope_idx = self.clip_scopes.len() as u32;
            self.clip_scopes.push(HitClipScope {
                world_transform: world,
                inv_world: inv,
                clip_rect: v.clip_rect,
                clip_geometry: v.clip_geometry.clone(),
            });
            active_clips.push(scope_idx);
        }

        // Pre-order paint_order: reversing pre-order produces the exact post-order reverse-child
        // front-to-back sequence of `hit_test_recursive`.
        let paint_order = *next_order;
        *next_order = next_order.saturating_add(1);

        if v.hit_test_visible && v.bounds.width > 0.0 && v.bounds.height > 0.0 {
            let local_rect = Rect::new(0.0, 0.0, v.bounds.width, v.bounds.height);
            if let Some(raw_aabb) = transform_rect_inclusive_aabb(local_rect, world) {
                let effective_aabb = match cur_clip_aabb {
                    Some(ca) => intersect_inclusive_aabb(raw_aabb, ca),
                    None => Some(raw_aabb),
                };
                if let Some(world_aabb) = effective_aabb {
                    let clip_chain_start = self.clip_chains.len() as u32;
                    let clip_chain_len = active_clips.len().min(u16::MAX as usize) as u16;
                    self.clip_chains
                        .extend_from_slice(&active_clips[..clip_chain_len as usize]);
                    self.entries.push(HitTestEntry {
                        visual_id: v.id,
                        user_tag: v.user_tag,
                        paint_order,
                        bounds_w: v.bounds.width,
                        bounds_h: v.bounds.height,
                        world_transform: world,
                        inv_world: inv,
                        world_aabb,
                        clip_chain_start,
                        clip_chain_len,
                    });
                }
            }
        }

        for &(child_id, _) in &v.children {
            self.collect_dfs(
                visuals,
                child_id,
                world,
                eff_opacity,
                cur_clip_aabb,
                visited,
                active_clips,
                next_order,
            );
        }

        if pushed_clip {
            active_clips.pop();
        }
    }

    #[inline]
    fn aabb_cell_range(&self, aabb: [f64; 4], inv_x: f64, inv_y: f64) -> (u32, u32, u32, u32) {
        let max_cx = self.grid_width as i64 - 1;
        let max_cy = self.grid_height as i64 - 1;
        let cx0 = (((aabb[0] - HIT_GRID_EPS - self.scene_min[0]) * inv_x).floor() as i64)
            .clamp(0, max_cx) as u32;
        let cy0 = (((aabb[1] - HIT_GRID_EPS - self.scene_min[1]) * inv_y).floor() as i64)
            .clamp(0, max_cy) as u32;
        let cx1 = (((aabb[2] + HIT_GRID_EPS - self.scene_min[0]) * inv_x).floor() as i64)
            .clamp(0, max_cx) as u32;
        let cy1 = (((aabb[3] + HIT_GRID_EPS - self.scene_min[1]) * inv_y).floor() as i64)
            .clamp(0, max_cy) as u32;
        (cx0, cy0, cx1, cy1)
    }

    #[inline]
    fn passes_clip_chain(&self, entry: &HitTestEntry, world_pt: Point) -> bool {
        if entry.clip_chain_len == 0 {
            return true;
        }
        let start = entry.clip_chain_start as usize;
        let end = start + entry.clip_chain_len as usize;
        for &scope_idx in &self.clip_chains[start..end] {
            let scope = &self.clip_scopes[scope_idx as usize];
            let local_pt = scope.inv_world.transform(world_pt);
            if let Some((clip, rx, ry)) = scope.clip_rect {
                if !point_in_rounded_rect(local_pt, clip, rx as f64, ry as f64) {
                    return false;
                }
            }
            if let Some(ref geom) = scope.clip_geometry {
                if !geom.fill_contains(local_pt) {
                    return false;
                }
            }
        }
        true
    }

    #[inline]
    fn test_entry_point(&self, eidx: u32, world_pt: Point) -> Option<FerroHostHitResult> {
        let entry = &self.entries[eidx as usize];
        if world_pt.x < entry.world_aabb[0] - HIT_GRID_EPS
            || world_pt.x > entry.world_aabb[2] + HIT_GRID_EPS
            || world_pt.y < entry.world_aabb[1] - HIT_GRID_EPS
            || world_pt.y > entry.world_aabb[3] + HIT_GRID_EPS
        {
            return None;
        }
        let local_pt = entry.inv_world.transform(world_pt);
        if local_pt.x < 0.0
            || local_pt.x > entry.bounds_w
            || local_pt.y < 0.0
            || local_pt.y > entry.bounds_h
        {
            return None;
        }
        if !self.passes_clip_chain(entry, world_pt) {
            return None;
        }
        Some(FerroHostHitResult {
            visual_id: entry.visual_id,
            _pad: 0,
            user_tag: entry.user_tag,
            local_x: local_pt.x as f32,
            local_y: local_pt.y as f32,
        })
    }

    fn query_point_into(&self, world_pt: Point, out: &mut SmallVec<[FerroHostHitResult; 16]>) {
        if self.entries.is_empty() || self.grid_width == 0 || self.grid_height == 0 {
            return;
        }
        if world_pt.x < self.scene_min[0] - HIT_GRID_EPS
            || world_pt.x > self.scene_max[0] + HIT_GRID_EPS
            || world_pt.y < self.scene_min[1] - HIT_GRID_EPS
            || world_pt.y > self.scene_max[1] + HIT_GRID_EPS
        {
            return;
        }
        let ext_x = (self.scene_max[0] - self.scene_min[0]).max(1e-6);
        let ext_y = (self.scene_max[1] - self.scene_min[1]).max(1e-6);
        let cx = (((world_pt.x - self.scene_min[0]) * (self.grid_width as f64 / ext_x)).floor() as i64)
            .clamp(0, self.grid_width as i64 - 1) as usize;
        let cy = (((world_pt.y - self.scene_min[1]) * (self.grid_height as f64 / ext_y)).floor() as i64)
            .clamp(0, self.grid_height as i64 - 1) as usize;
        let cell = cy * (self.grid_width as usize) + cx;
        let cell_slice = &self.cell_entries
            [self.cell_offsets[cell] as usize..self.cell_offsets[cell + 1] as usize];
        let ov_bucket = (self.grid_width * self.grid_height) as usize;
        let ov_slice = &self.cell_entries
            [self.cell_offsets[ov_bucket] as usize..self.cell_offsets[ov_bucket + 1] as usize];

        // Disjoint 2-way merge in descending entry index (= descending paint_order).
        let mut i = 0usize;
        let mut j = 0usize;
        while i < cell_slice.len() && j < ov_slice.len() {
            let a = cell_slice[i];
            let b = ov_slice[j];
            let next_idx = if a > b {
                i += 1;
                a
            } else {
                j += 1;
                b
            };
            if let Some(hit) = self.test_entry_point(next_idx, world_pt) {
                out.push(hit);
            }
        }
        while i < cell_slice.len() {
            if let Some(hit) = self.test_entry_point(cell_slice[i], world_pt) {
                out.push(hit);
            }
            i += 1;
        }
        while j < ov_slice.len() {
            if let Some(hit) = self.test_entry_point(ov_slice[j], world_pt) {
                out.push(hit);
            }
            j += 1;
        }
    }

    fn query_rect(
        &mut self,
        qrect: [f64; 4],
        crossing_mode: bool,
        max_results: usize,
    ) -> (Vec<FerroHostHitResult>, u32) {
        if self.entries.is_empty() || self.grid_width == 0 || self.grid_height == 0 {
            return (Vec::new(), 0);
        }
        if qrect[2] < self.scene_min[0]
            || qrect[0] > self.scene_max[0]
            || qrect[3] < self.scene_min[1]
            || qrect[1] > self.scene_max[1]
        {
            return (Vec::new(), 0);
        }

        self.query_stamp = self.query_stamp.wrapping_add(1);
        if self.query_stamp == 0 {
            self.seen_stamp.fill(0);
            self.query_stamp = 1;
        }
        let stamp = self.query_stamp;

        let ext_x = (self.scene_max[0] - self.scene_min[0]).max(1e-6);
        let ext_y = (self.scene_max[1] - self.scene_min[1]).max(1e-6);
        let inv_x = self.grid_width as f64 / ext_x;
        let inv_y = self.grid_height as f64 / ext_y;
        let (cx0, cy0, cx1, cy1) = self.aabb_cell_range(qrect, inv_x, inv_y);
        let gw = self.grid_width as usize;

        let mut candidate_indices: Vec<u32> = Vec::new();

        for cy in cy0..=cy1 {
            let row = (cy as usize) * gw;
            for cx in cx0..=cx1 {
                let cell = row + (cx as usize);
                let s = self.cell_offsets[cell] as usize;
                let e = self.cell_offsets[cell + 1] as usize;
                for &eidx in &self.cell_entries[s..e] {
                    if self.seen_stamp[eidx as usize] != stamp {
                        self.seen_stamp[eidx as usize] = stamp;
                        candidate_indices.push(eidx);
                    }
                }
            }
        }
        let ov_bucket = (self.grid_width * self.grid_height) as usize;
        let os = self.cell_offsets[ov_bucket] as usize;
        let oe = self.cell_offsets[ov_bucket + 1] as usize;
        for &eidx in &self.cell_entries[os..oe] {
            if self.seen_stamp[eidx as usize] != stamp {
                self.seen_stamp[eidx as usize] = stamp;
                candidate_indices.push(eidx);
            }
        }

        self.evaluate_rect_candidates(&candidate_indices, qrect, crossing_mode, max_results)
    }

    fn evaluate_rect_candidates(
        &self,
        candidate_indices: &[u32],
        qrect: [f64; 4],
        crossing_mode: bool,
        max_results: usize,
    ) -> (Vec<FerroHostHitResult>, u32) {
        let mut matched: Vec<(u32, FerroHostHitResult)> = Vec::new();
        let mut seen_visuals: FxHashSet<u32> = FxHashSet::default();

        for &eidx in candidate_indices {
            let Some(entry) = self.entries.get(eidx as usize) else {
                continue;
            };
            if !seen_visuals.insert(eidx) {
                continue;
            }
            if entry.world_aabb[2] < qrect[0] - HIT_GRID_EPS
                || entry.world_aabb[0] > qrect[2] + HIT_GRID_EPS
                || entry.world_aabb[3] < qrect[1] - HIT_GRID_EPS
                || entry.world_aabb[1] > qrect[3] + HIT_GRID_EPS
            {
                continue;
            }
            let corners = [
                entry.world_transform.transform(Point::new(0.0, 0.0)),
                entry.world_transform.transform(Point::new(entry.bounds_w, 0.0)),
                entry
                    .world_transform
                    .transform(Point::new(entry.bounds_w, entry.bounds_h)),
                entry.world_transform.transform(Point::new(0.0, entry.bounds_h)),
            ];

            // Clip the visual's world quad against every ancestor clip rect and clip geometry
            // bounding quad BEFORE Window/Crossing checks to eliminate false positives on rotated
            // clipped-out quads and tighten Window-mode bounds accurately.
            let mut visible_poly: SmallVec<[Point; 16]> = SmallVec::from_slice(&corners);
            if entry.clip_chain_len > 0 {
                let start = entry.clip_chain_start as usize;
                let end = start + entry.clip_chain_len as usize;
                for &scope_idx in &self.clip_chains[start..end] {
                    let scope = &self.clip_scopes[scope_idx as usize];
                    if let Some((clip, _, _)) = scope.clip_rect {
                        let clip_quad = rect_world_quad(clip, scope.world_transform);
                        visible_poly = clip_polygon_by_convex_quad(&visible_poly, &clip_quad);
                        if visible_poly.is_empty() {
                            break;
                        }
                    }
                    if let Some(ref geom) = scope.clip_geometry {
                        let geom_quad = rect_world_quad(geom.bounds(), scope.world_transform);
                        visible_poly = clip_polygon_by_convex_quad(&visible_poly, &geom_quad);
                        if visible_poly.is_empty() {
                            break;
                        }
                    }
                }
            }
            let Some(visible_aabb) = polygon_aabb(&visible_poly) else {
                continue;
            };

            let overlap_poly = if crossing_mode {
                let clipped = clip_polygon_by_aabb(&visible_poly, qrect);
                if clipped.is_empty() {
                    continue;
                }
                clipped
            } else {
                let enclosed = visible_aabb[0] >= qrect[0] - HIT_GRID_EPS
                    && visible_aabb[2] <= qrect[2] + HIT_GRID_EPS
                    && visible_aabb[1] >= qrect[1] - HIT_GRID_EPS
                    && visible_aabb[3] <= qrect[3] + HIT_GRID_EPS;
                if !enclosed {
                    continue;
                }
                visible_poly
            };

            // Pick a surviving point inside `overlap_poly` that satisfies all rounded-rect and
            // arbitrary/concave `clip_geometry` predicates, and compute `local_pt` from that
            // surviving point (never from a rejected candidate!).
            let Some(hit_world) = self.find_surviving_point_in_polygon(entry, &overlap_poly) else {
                continue;
            };
            let local_pt = entry.inv_world.transform(hit_world);
            matched.push((
                entry.paint_order,
                FerroHostHitResult {
                    visual_id: entry.visual_id,
                    _pad: 0,
                    user_tag: entry.user_tag,
                    local_x: local_pt.x.clamp(0.0, entry.bounds_w) as f32,
                    local_y: local_pt.y.clamp(0.0, entry.bounds_h) as f32,
                },
            ));
        }

        matched.sort_by(|a, b| b.0.cmp(&a.0));
        let total = matched.len().min(u32::MAX as usize) as u32;
        let out = matched
            .into_iter()
            .take(max_results)
            .map(|(_, h)| h)
            .collect();
        (out, total)
    }

    fn find_surviving_point_in_polygon(
        &self,
        entry: &HitTestEntry,
        overlap_poly: &[Point],
    ) -> Option<Point> {
        let centroid = polygon_centroid(overlap_poly)?;
        if entry.clip_chain_len == 0 {
            return Some(centroid);
        }
        if self.passes_clip_chain(entry, centroid) {
            return Some(centroid);
        }
        // Test visual transformed center if it lies inside the overlap polygon.
        let center_world = entry
            .world_transform
            .transform(Point::new(entry.bounds_w * 0.5, entry.bounds_h * 0.5));
        if point_in_convex_polygon(center_world, overlap_poly)
            && self.passes_clip_chain(entry, center_world)
        {
            return Some(center_world);
        }
        // Test overlap polygon vertices (nudged slightly inward and exact) and edge midpoints.
        let n = overlap_poly.len();
        for i in 0..n {
            let v = overlap_poly[i];
            let inward = Point::new(
                v.x + (centroid.x - v.x) * 1e-4,
                v.y + (centroid.y - v.y) * 1e-4,
            );
            if self.passes_clip_chain(entry, inward) {
                return Some(inward);
            }
            if self.passes_clip_chain(entry, v) {
                return Some(v);
            }
            let next = overlap_poly[(i + 1) % n];
            let mid = Point::new(0.5 * (v.x + next.x), 0.5 * (v.y + next.y));
            if self.passes_clip_chain(entry, mid) {
                return Some(mid);
            }
        }
        // Deterministic interior grid sampling for concave / hollow `clip_geometry` or tight
        // rounded-corner clips where centroid and vertices fall outside the rounded/concave mask.
        if let Some(aabb) = polygon_aabb(overlap_poly) {
            let w = aabb[2] - aabb[0];
            let h = aabb[3] - aabb[1];
            if w > 1e-6 && h > 1e-6 {
                const GRID: usize = 5;
                for gy in 0..GRID {
                    let ty = (gy as f64 + 0.5) / GRID as f64;
                    let py = aabb[1] + h * ty;
                    for gx in 0..GRID {
                        let tx = (gx as f64 + 0.5) / GRID as f64;
                        let px = aabb[0] + w * tx;
                        let pt = Point::new(px, py);
                        if point_in_convex_polygon(pt, overlap_poly)
                            && self.passes_clip_chain(entry, pt)
                        {
                            return Some(pt);
                        }
                    }
                }
            }
        }
        None
    }
}

fn resolve_host_spatial_index(renderer: &Renderer) -> Option<Arc<dyn ISpatialHitTestTarget>> {
    let backend_ctx = renderer.backend_context();
    if let Some(feature_any) = backend_ctx.try_get_feature(TypeId::of::<dyn ISpatialHitTestTarget>())
    {
        if let Some(target) = feature_any
            .downcast_ref::<Arc<dyn ISpatialHitTestTarget>>()
            .cloned()
        {
            return Some(target);
        }
    }
    #[cfg(feature = "progpu")]
    if renderer.backend_kind() == ferroui_render::RenderBackendKind::ProGpu {
        if let Ok(index) = ferroui_progpu::ProGpuSpatialIndex::new() {
            return Some(Arc::new(index));
        }
    }
    None
}

fn transform_rect_inclusive_aabb(rect: Rect, matrix: Matrix) -> Option<[f64; 4]> {
    if !rect.x.is_finite()
        || !rect.y.is_finite()
        || !rect.width.is_finite()
        || !rect.height.is_finite()
        || rect.width < 0.0
        || rect.height < 0.0
    {
        return None;
    }
    let pts = rect_world_quad(rect, matrix);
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
    Some([min_x, min_y, max_x, max_y])
}

#[inline]
fn rect_world_quad(rect: Rect, matrix: Matrix) -> [Point; 4] {
    [
        matrix.transform(Point::new(rect.x, rect.y)),
        matrix.transform(Point::new(rect.right(), rect.y)),
        matrix.transform(Point::new(rect.right(), rect.bottom())),
        matrix.transform(Point::new(rect.x, rect.bottom())),
    ]
}

#[inline]
fn intersect_inclusive_aabb(a: [f64; 4], b: [f64; 4]) -> Option<[f64; 4]> {
    let min_x = a[0].max(b[0]);
    let min_y = a[1].max(b[1]);
    let max_x = a[2].min(b[2]);
    let max_y = a[3].min(b[3]);
    (min_x <= max_x && min_y <= max_y).then_some([min_x, min_y, max_x, max_y])
}

fn polygon_signed_area_2(poly: &[Point]) -> f64 {
    let n = poly.len();
    if n < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        sum += a.x * b.y - b.x * a.y;
    }
    sum
}

fn clip_polygon_half_plane(
    poly: &[Point],
    origin: Point,
    normal: Point,
) -> SmallVec<[Point; 16]> {
    let mut out: SmallVec<[Point; 16]> = SmallVec::new();
    let n = poly.len();
    if n == 0 {
        return out;
    }
    let eval = |p: Point| (p.x - origin.x) * normal.x + (p.y - origin.y) * normal.y;
    let eps = -1e-9;
    let mut prev = poly[n - 1];
    let mut prev_d = eval(prev);
    let mut prev_in = prev_d >= eps;
    for &cur in poly {
        let cur_d = eval(cur);
        let cur_in = cur_d >= eps;
        if cur_in != prev_in {
            let denom = prev_d - cur_d;
            if denom.abs() > 1e-15 {
                let t = (prev_d / denom).clamp(0.0, 1.0);
                out.push(Point::new(
                    prev.x + (cur.x - prev.x) * t,
                    prev.y + (cur.y - prev.y) * t,
                ));
            }
        }
        if cur_in {
            out.push(cur);
        }
        prev = cur;
        prev_d = cur_d;
        prev_in = cur_in;
    }
    out
}

fn clip_polygon_by_convex_quad(poly: &[Point], quad: &[Point; 4]) -> SmallVec<[Point; 16]> {
    let area2 = polygon_signed_area_2(quad);
    if area2.abs() <= 1e-12 {
        return SmallVec::new();
    }
    let sign = if area2 >= 0.0 { 1.0 } else { -1.0 };
    let mut cur: SmallVec<[Point; 16]> = SmallVec::from_slice(poly);
    for i in 0..4 {
        let a = quad[i];
        let b = quad[(i + 1) & 3];
        let ex = b.x - a.x;
        let ey = b.y - a.y;
        if ex.abs() <= 1e-12 && ey.abs() <= 1e-12 {
            continue;
        }
        // Inward normal for CCW quad (`sign > 0`) is `(-ey, ex)`; flipped for CW (`sign < 0`).
        let normal = Point::new(-sign * ey, sign * ex);
        cur = clip_polygon_half_plane(&cur, a, normal);
        if cur.is_empty() {
            return cur;
        }
    }
    cur
}

fn clip_polygon_by_aabb(poly: &[Point], aabb: [f64; 4]) -> SmallVec<[Point; 16]> {
    let mut cur = clip_polygon_half_plane(poly, Point::new(aabb[0], 0.0), Point::new(1.0, 0.0));
    if cur.is_empty() {
        return cur;
    }
    cur = clip_polygon_half_plane(&cur, Point::new(aabb[2], 0.0), Point::new(-1.0, 0.0));
    if cur.is_empty() {
        return cur;
    }
    cur = clip_polygon_half_plane(&cur, Point::new(0.0, aabb[1]), Point::new(0.0, 1.0));
    if cur.is_empty() {
        return cur;
    }
    clip_polygon_half_plane(&cur, Point::new(0.0, aabb[3]), Point::new(0.0, -1.0))
}

fn polygon_aabb(poly: &[Point]) -> Option<[f64; 4]> {
    if poly.is_empty() {
        return None;
    }
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for &p in poly {
        if !p.x.is_finite() || !p.y.is_finite() {
            return None;
        }
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }
    Some([min_x, min_y, max_x, max_y])
}

fn polygon_centroid(poly: &[Point]) -> Option<Point> {
    let n = poly.len();
    if n == 0 {
        return None;
    }
    if n >= 3 {
        let mut area2 = 0.0;
        let mut cx = 0.0;
        let mut cy = 0.0;
        for i in 0..n {
            let a = poly[i];
            let b = poly[(i + 1) % n];
            let cross = a.x * b.y - b.x * a.y;
            area2 += cross;
            cx += (a.x + b.x) * cross;
            cy += (a.y + b.y) * cross;
        }
        if area2.abs() > 1e-12 {
            let inv = 1.0 / (3.0 * area2);
            return Some(Point::new(cx * inv, cy * inv));
        }
    }
    let mut sx = 0.0;
    let mut sy = 0.0;
    for &p in poly {
        sx += p.x;
        sy += p.y;
    }
    Some(Point::new(sx / n as f64, sy / n as f64))
}

fn point_in_convex_polygon(pt: Point, poly: &[Point]) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let area2 = polygon_signed_area_2(poly);
    let sign = if area2 >= 0.0 { 1.0 } else { -1.0 };
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let cross = (b.x - a.x) * (pt.y - a.y) - (b.y - a.y) * (pt.x - a.x);
        if sign * cross < -1e-7 {
            return false;
        }
    }
    true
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
    visuals: &FxHashMap<u32, VisualNode>,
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
    rendered_ids: &mut FxHashSet<u32>,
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
    visuals: &FxHashMap<u32, VisualNode>,
    visual_id: u32,
    parent_world: Matrix,
    parent_clip_world: Option<PixelRect>,
    ancestor_clips_allow_occlusion: bool,
    parent_opacity: f32,
    group_depth: u32,
    scale: f64,
    viewport: &PixelRect,
    visited: &mut FxHashSet<u32>,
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
    visuals: &FxHashMap<u32, VisualNode>,
    children: &[(u32, i32)],
    visited: &mut FxHashSet<u32>,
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
            } else {
                ctx.push_clip(clip);
            }
            true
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
    if !in_fragment {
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
                if let Some(shared) = bitmap.shared_bitmap() {
                    let (orient, hdr_max_nits) = {
                        let data = bitmap.data.borrow();
                        match data.external_texture.as_ref() {
                            Some(ext) => {
                                let orient = external_texture_orientation_transform(ext, *dst);
                                let hdr_nits = if matches!(
                                    ext.frame_color(),
                                    ferroui_graphics_contracts::frames::FrameColor::Bt2020PqLimited
                                        | ferroui_graphics_contracts::frames::FrameColor::Bt2020PqFull
                                ) {
                                    ext.hdr_mastering().map(|m| m.max_cll_nits.max(200.0))
                                } else {
                                    None
                                };
                                (orient, hdr_nits)
                            }
                            None => (None, None),
                        }
                    };
                    let clamped_opacity = (*opacity).clamp(0.0, 1.0) as f64;
                    let (prev_transform, draw_dst) = if let Some((matrix, draw_dst)) = orient {
                        let prev = ctx.transform();
                        ctx.set_transform(matrix * prev);
                        (Some(prev), draw_dst)
                    } else {
                        (None, *dst)
                    };
                    let mut drew_hdr = false;
                    if let Some(max_nits) = hdr_max_nits {
                        if let Some(wgsl_ctx) = ctx.as_drawing_context_impl_with_effect_graph() {
                            use ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::{
                                compile_wgsl_effect_graph, WgslEffectGraphBuilder, WgslEffectNode,
                                WgslPixelFormat, WgslSamplerMode,
                            };
                            let mut b = WgslEffectGraphBuilder::new(
                                "HostExternalTextureHdrTonemap",
                                WgslPixelFormat::Rgba8Unorm,
                            );
                            let s = b.add(|id| WgslEffectNode::content(id, WgslSamplerMode::LinearClamp));
                            let tm = b.add(|id| {
                                WgslEffectNode::pq_tonemap(id, s, 200.0, max_nits, false)
                            });
                            if let Ok(compiled) = compile_wgsl_effect_graph(&b.build(tm)) {
                                if wgsl_ctx.supports_compiled_effect_graph(&compiled) {
                                    drew_hdr = wgsl_ctx.draw_compiled_effect_graph(
                                        draw_dst,
                                        &compiled,
                                        &[],
                                        &[&*shared],
                                        clamped_opacity,
                                    );
                                }
                            }
                        }
                    }
                    if !drew_hdr {
                        ctx.draw_bitmap(&*shared, clamped_opacity, *src, draw_dst);
                    }
                    if let Some(prev) = prev_transform {
                        ctx.set_transform(prev);
                    }
                }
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
                                for token in raw_line.split_inclusive(char::is_whitespace) {
                                    let prev_len = cur.len();
                                    cur.push_str(token);
                                    let cw = host_helper
                                        .measure_text_utf8(family.as_deref(), em, *weight, *slant, &cur, 0.0)
                                        .width;
                                    if prev_len > 0 && cw > *max_w {
                                        cur.truncate(prev_len);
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
                                        cur.push_str(token);
                                    }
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
                if let Some(shared) = bitmap.shared_bitmap() {
                    let bmp = Rc::new(Bitmap::from_impl(shared));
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
                } else {
                    ctx.push_opacity(1.0, None);
                    stack.push(DrawStateEntry::Opacity);
                }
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
}

#[cfg(all(test, feature = "vello-cpu"))]
mod spatial_hit_test_tests {
    use super::*;

    fn make_offscreen_target(w: u32, h: u32) -> HostTarget {
        HostTarget::create_offscreen(1, Renderer::vello_cpu(), w, h, 1.0)
            .expect("offscreen target creation should succeed")
    }

    fn query_spatial(target: &HostTarget, x: f32, y: f32) -> Vec<FerroHostHitResult> {
        let mut count = 0u32;
        let status = target.hit_test_point(x, y, std::ptr::null_mut(), 0, &mut count);
        assert_eq!(status, FERRO_HOST_OK);
        let mut buf = vec![
            FerroHostHitResult {
                visual_id: 0,
                _pad: 0,
                user_tag: 0,
                local_x: 0.0,
                local_y: 0.0,
            };
            count as usize
        ];
        let mut count2 = 0u32;
        let status2 = target.hit_test_point(x, y, buf.as_mut_ptr(), count, &mut count2);
        assert_eq!(status2, FERRO_HOST_OK);
        assert_eq!(count, count2);
        buf
    }

    fn query_recursive_ref(target: &HostTarget, x: f32, y: f32) -> Vec<FerroHostHitResult> {
        let mut out: SmallVec<[FerroHostHitResult; 16]> = SmallVec::new();
        if let Some(root_id) = target.root_visual {
            let mut visited = FxHashSet::default();
            target.hit_test_recursive(
                root_id,
                Point::new(x as f64, y as f64),
                Matrix::IDENTITY,
                1.0,
                &mut visited,
                &mut out,
            );
        }
        out.into_vec()
    }

    fn assert_hits_match(label: &str, got: &[FerroHostHitResult], expected: &[FerroHostHitResult]) {
        assert_eq!(
            got.len(),
            expected.len(),
            "{label}: hit count mismatch (got={got:?}, expected={expected:?})"
        );
        for (idx, (g, e)) in got.iter().zip(expected.iter()).enumerate() {
            assert_eq!(
                g.visual_id, e.visual_id,
                "{label}[{idx}]: visual_id mismatch (got={got:?}, expected={expected:?})"
            );
            assert_eq!(
                g.user_tag, e.user_tag,
                "{label}[{idx}]: user_tag mismatch"
            );
            assert!(
                (g.local_x - e.local_x).abs() <= 1e-3 && (g.local_y - e.local_y).abs() <= 1e-3,
                "{label}[{idx}]: local coords mismatch got=({}, {}), expected=({}, {})",
                g.local_x,
                g.local_y,
                e.local_x,
                e.local_y
            );
        }
    }

    #[test]
    fn spatial_hit_test_point_matches_recursive_reference_on_complex_tree() {
        let mut target = make_offscreen_target(800, 600);

        // Root visual (id=1)
        target.visual_create(1, 0);
        target.visual_set_bounds(1, 0.0, 0.0, 800.0, 600.0);
        target.visual_set_tag(1, 1001);
        target.set_root(1);

        // Two overlapping siblings with z_index ordering (id=2 z=10, id=3 z=5, id=4 z=10 inserted later).
        for &(id, x, y, w, h, z, tag) in &[
            (2u32, 50.0f32, 50.0f32, 160.0f32, 120.0f32, 10i32, 2002u64),
            (3, 100.0, 80.0, 160.0, 120.0, 5, 3003),
            (4, 120.0, 90.0, 120.0, 100.0, 10, 4004),
        ] {
            target.visual_create(id, 0);
            target.visual_set_bounds(id, x, y, w, h);
            target.visual_set_tag(id, tag);
            target.visual_add_child(1, id, z);
        }

        // Rotated + scaled container (id=10, hit_test_visible = false) with hit-testable child (id=11)
        // and rounded clip_rect.
        target.visual_create(10, 0);
        target.visual_set_bounds(10, 350.0, 120.0, 200.0, 140.0);
        target.visual_set_hit_test_visible(10, false);
        let theta = 35.0_f32.to_radians();
        let (s, c) = theta.sin_cos();
        target.visual_set_transform(10, c * 1.15, s * 1.15, -s * 0.9, c * 0.9, 12.0, -8.0);
        target.visual_set_clip_rect(10, true, 10.0, 10.0, 180.0, 120.0, 24.0, 24.0);
        target.visual_add_child(1, 10, 20);

        target.visual_create(11, 0);
        target.visual_set_bounds(11, 0.0, 0.0, 200.0, 140.0);
        target.visual_set_tag(11, 11011);
        target.visual_add_child(10, 11, 0);

        // Diamond clip_geometry container (id=20) with child (id=21).
        target.visual_create(20, 0);
        target.visual_set_bounds(20, 80.0, 300.0, 160.0, 160.0);
        target.visual_set_tag(20, 20020);
        let diamond = target.renderer.build_path(|pb| {
            pb.move_to(Point::new(80.0, 0.0));
            pb.line_to(Point::new(160.0, 80.0));
            pb.line_to(Point::new(80.0, 160.0));
            pb.line_to(Point::new(0.0, 80.0));
            pb.close();
        });
        target.visual_set_clip_geometry(20, Some(diamond));
        target.visual_add_child(1, 20, 15);

        target.visual_create(21, 0);
        target.visual_set_bounds(21, 0.0, 0.0, 160.0, 160.0);
        target.visual_set_tag(21, 21021);
        target.visual_add_child(20, 21, 0);

        // Invisible subtree (id=30 -> id=31) and zero-opacity subtree (id=40 -> id=41).
        target.visual_create(30, 0);
        target.visual_set_bounds(30, 50.0, 50.0, 200.0, 200.0);
        target.visual_set_visible(30, false);
        target.visual_add_child(1, 30, 100);
        target.visual_create(31, 0);
        target.visual_set_bounds(31, 0.0, 0.0, 200.0, 200.0);
        target.visual_add_child(30, 31, 0);

        target.visual_create(40, 0);
        target.visual_set_bounds(40, 50.0, 50.0, 200.0, 200.0);
        target.visual_set_opacity(40, 0.0);
        target.visual_add_child(1, 40, 101);
        target.visual_create(41, 0);
        target.visual_set_bounds(41, 0.0, 0.0, 200.0, 200.0);
        target.visual_add_child(40, 41, 0);

        // Sweep across a dense grid plus targeted overlap/clip/diamond corners.
        for gy in 0..24 {
            for gx in 0..32 {
                let px = -10.0 + (gx as f32) * 26.0;
                let py = -10.0 + (gy as f32) * 26.0;
                let got = query_spatial(&target, px, py);
                let expected = query_recursive_ref(&target, px, py);
                assert_hits_match(&format!("grid({px},{py})"), &got, &expected);
            }
        }
        // Specific assertions for Z-order and diamond clip.
        let overlap = query_spatial(&target, 150.0, 120.0);
        assert_eq!(
            overlap.iter().map(|h| h.visual_id).collect::<Vec<_>>(),
            vec![4, 2, 3, 1],
            "id=4 (z=10 later) must precede id=2 (z=10 earlier), then id=3 (z=5), then root id=1"
        );
        // Inside diamond center (80+80, 300+80) -> hits 21, 20, 1; corner (80+10, 300+10) clipped out -> hits only 1.
        assert_eq!(
            query_spatial(&target, 160.0, 380.0)
                .iter()
                .map(|h| h.visual_id)
                .collect::<Vec<_>>(),
            vec![21, 20, 1]
        );
        assert_eq!(
            query_spatial(&target, 90.0, 310.0)
                .iter()
                .map(|h| h.visual_id)
                .collect::<Vec<_>>(),
            vec![1]
        );

        // All static-tree queries must reuse the single cached spatial grid without rebuilding!
        assert_eq!(target.hit_test_cache.borrow().rebuild_count, 1);

        // Mutations must invalidate the spatial cache and preserve parity.
        target.visual_set_bounds(4, 500.0, 400.0, 80.0, 80.0);
        assert_hits_match("after_bounds", &query_spatial(&target, 150.0, 120.0), &query_recursive_ref(&target, 150.0, 120.0));
        assert_hits_match("after_bounds_new_pos", &query_spatial(&target, 520.0, 420.0), &query_recursive_ref(&target, 520.0, 420.0));
        assert_eq!(target.hit_test_cache.borrow().rebuild_count, 2);

        target.visual_set_tag(2, 9999);
        assert_hits_match("after_tag", &query_spatial(&target, 150.0, 120.0), &query_recursive_ref(&target, 150.0, 120.0));
        assert_eq!(query_spatial(&target, 150.0, 120.0)[0].user_tag, 9999);

        target.visual_set_hit_test_visible(2, false);
        assert_hits_match("after_htv", &query_spatial(&target, 150.0, 120.0), &query_recursive_ref(&target, 150.0, 120.0));
        assert_eq!(query_spatial(&target, 150.0, 120.0)[0].visual_id, 3);

        target.visual_set_visible(30, true);
        assert_hits_match("after_visible", &query_spatial(&target, 150.0, 120.0), &query_recursive_ref(&target, 150.0, 120.0));
        assert_eq!(query_spatial(&target, 150.0, 120.0)[0].visual_id, 31);
    }

    #[test]
    fn spatial_hit_test_point_matches_recursive_on_5000_visual_scene() {
        let mut target = make_offscreen_target(2000, 1000);
        target.visual_create(1, 0);
        target.visual_set_bounds(1, 0.0, 0.0, 2000.0, 1000.0);
        target.visual_set_tag(1, 1);
        target.set_root(1);

        // 5,000 leaf visuals arranged in a 100x50 grid plus 16 large spanning overlays
        // (exercises BOTH per-cell CSR slices AND the overflow bucket 2-way merge).
        let mut next_id = 2u32;
        for row in 0..50u32 {
            for col in 0..100u32 {
                let id = next_id;
                next_id += 1;
                target.visual_create(id, 0);
                target.visual_set_bounds(
                    id,
                    (col as f32) * 20.0 + 1.0,
                    (row as f32) * 20.0 + 1.0,
                    18.0,
                    18.0,
                );
                target.visual_set_tag(id, id as u64);
                target.visual_add_child(1, id, (row * 100 + col) as i32);
            }
        }
        for k in 0..16u32 {
            let id = next_id;
            next_id += 1;
            target.visual_create(id, 0);
            target.visual_set_bounds(id, (k as f32) * 80.0, 0.0, 600.0, 1000.0);
            target.visual_set_tag(id, 100_000 + k as u64);
            // Interleave some overlays below and some above the grid items.
            let z = if k % 2 == 0 { -10 + k as i32 } else { 10_000 + k as i32 };
            target.visual_add_child(1, id, z);
        }

        for i in 0..120u32 {
            let px = ((i * 73) % 1990) as f32 + 5.0;
            let py = ((i * 41) % 990) as f32 + 5.0;
            let got = query_spatial(&target, px, py);
            let expected = query_recursive_ref(&target, px, py);
            assert_hits_match(&format!("large_scene_{i}({px},{py})"), &got, &expected);
        }
        // Outside scene bounds returns empty cleanly.
        assert!(query_spatial(&target, -50.0, -50.0).is_empty());
        assert!(query_spatial(&target, 2500.0, 1500.0).is_empty());
        assert_eq!(target.hit_test_cache.borrow().rebuild_count, 1);
    }

    #[test]
    fn spatial_hit_test_rect_window_vs_crossing_and_transforms_and_clips() {
        let mut target = make_offscreen_target(1000, 800);
        target.visual_create(1, 0);
        target.visual_set_bounds(1, 0.0, 0.0, 1000.0, 800.0);
        target.visual_set_hit_test_visible(1, false);
        target.set_root(1);

        // id=2: completely inside [100..300, 100..300] (z=1)
        target.visual_create(2, 0);
        target.visual_set_bounds(2, 120.0, 120.0, 60.0, 60.0);
        target.visual_set_tag(2, 20);
        target.visual_add_child(1, 2, 1);

        // id=3: completely inside [100..300, 100..300], higher z (z=5)
        target.visual_create(3, 0);
        target.visual_set_bounds(3, 200.0, 150.0, 80.0, 80.0);
        target.visual_set_tag(3, 30);
        target.visual_add_child(1, 3, 5);

        // id=4: partially overlaps right edge of [100..300, 100..300] (z=3)
        target.visual_create(4, 0);
        target.visual_set_bounds(4, 260.0, 180.0, 100.0, 80.0);
        target.visual_set_tag(4, 40);
        target.visual_add_child(1, 4, 3);

        // id=5: completely outside [100..300, 100..300]
        target.visual_create(5, 0);
        target.visual_set_bounds(5, 500.0, 500.0, 80.0, 80.0);
        target.visual_set_tag(5, 50);
        target.visual_add_child(1, 5, 2);

        // id=6: invisible inside marquee -> must never match.
        target.visual_create(6, 0);
        target.visual_set_bounds(6, 130.0, 130.0, 40.0, 40.0);
        target.visual_set_visible(6, false);
        target.visual_add_child(1, 6, 99);

        // Window mode (crossing_mode = false): only fully contained visuals [3, 2] in front-to-back order.
        let (win_hits, win_total) = target.hit_test_rect(100.0, 100.0, 200.0, 200.0, false, 64);
        assert_eq!(win_total, 2);
        assert_eq!(
            win_hits.iter().map(|h| h.visual_id).collect::<Vec<_>>(),
            vec![3, 2]
        );

        // Negative width/height marquee normalizes to the exact same rectangle.
        let (win_neg_hits, win_neg_total) =
            target.hit_test_rect(300.0, 300.0, -200.0, -200.0, false, 64);
        assert_eq!(win_neg_total, 2);
        assert_eq!(
            win_neg_hits.iter().map(|h| h.visual_id).collect::<Vec<_>>(),
            vec![3, 2]
        );

        // Crossing mode (crossing_mode = true): includes partially overlapping id=4 -> [3, 4, 2].
        let (cross_hits, cross_total) = target.hit_test_rect(100.0, 100.0, 200.0, 200.0, true, 64);
        assert_eq!(cross_total, 3);
        assert_eq!(
            cross_hits.iter().map(|h| h.visual_id).collect::<Vec<_>>(),
            vec![3, 4, 2]
        );

        // Truncation preserves front-to-back top-K and reports full total_matches.
        let (trunc_hits, trunc_total) = target.hit_test_rect(100.0, 100.0, 200.0, 200.0, true, 2);
        assert_eq!(trunc_total, 3);
        assert_eq!(
            trunc_hits.iter().map(|h| h.visual_id).collect::<Vec<_>>(),
            vec![3, 4]
        );

        // Rotated 45-degree square centered at (700, 200) with side 100 (half-diagonal ~ 70.71).
        // World AABB spans ~[629.3..770.7, 129.3..270.7], but the corner [630..650, 130..150]
        // is OUTSIDE the rotated diamond!
        target.visual_create(7, 0);
        target.visual_set_bounds(7, 0.0, 0.0, 100.0, 100.0);
        let a = std::f32::consts::FRAC_PI_4;
        let (s, c) = a.sin_cos();
        // Translate local center (50, 50) to origin, rotate 45 deg, translate to (700, 200).
        // Point (x,y) -> (x*c - y*s + tx, x*s + y*c + ty); for (50,50) -> (700,200):
        let tx = 700.0 - (50.0 * c - 50.0 * s);
        let ty = 200.0 - (50.0 * s + 50.0 * c);
        target.visual_set_transform(7, c, s, -s, c, tx, ty);
        target.visual_add_child(1, 7, 10);

        // Corner of AABB outside rotated quad -> SAT Crossing MUST reject.
        let (corner_hits, corner_total) = target.hit_test_rect(630.0, 130.0, 15.0, 15.0, true, 16);
        assert_eq!(corner_total, 0);
        assert!(corner_hits.is_empty());

        // Box intersecting the rotated diamond body -> Crossing MUST match id=7.
        let (body_hits, body_total) = target.hit_test_rect(680.0, 180.0, 40.0, 40.0, true, 16);
        assert_eq!(body_total, 1);
        assert_eq!(body_hits[0].visual_id, 7);

        // Clipped container (id=8, clip_rect [0..50, 0..100]) with wide child (id=9, width 200).
        target.visual_create(8, 0);
        target.visual_set_bounds(8, 500.0, 600.0, 200.0, 100.0);
        target.visual_set_hit_test_visible(8, false);
        target.visual_set_clip_rect(8, true, 0.0, 0.0, 50.0, 100.0, 0.0, 0.0);
        target.visual_add_child(1, 8, 12);

        target.visual_create(9, 0);
        target.visual_set_bounds(9, 0.0, 0.0, 200.0, 100.0);
        target.visual_add_child(8, 9, 0);

        // Query in clipped-out right half [580..650, 610..690] -> must NOT hit id=9.
        let (clipped_out, clipped_out_total) =
            target.hit_test_rect(580.0, 610.0, 70.0, 80.0, true, 16);
        assert_eq!(clipped_out_total, 0);
        assert!(clipped_out.is_empty());

        // Query in visible left half [505..540, 610..690] -> Crossing matches id=9.
        let (clipped_in, clipped_in_total) =
            target.hit_test_rect(505.0, 610.0, 35.0, 80.0, true, 16);
        assert_eq!(clipped_in_total, 1);
        assert_eq!(clipped_in[0].visual_id, 9);

        // Rotated quad clipped out by ancestor clip (AABB overlaps clip AABB, but actual rotated
        // quad lies strictly outside the clip rect!) -> MUST be rejected in Crossing mode.
        target.visual_create(10, 0);
        target.visual_set_bounds(10, 100.0, 500.0, 120.0, 120.0);
        target.visual_set_hit_test_visible(10, false);
        // Clip only the top-left 20x20 corner of container 10: world [100..120, 500..520].
        target.visual_set_clip_rect(10, true, 0.0, 0.0, 20.0, 20.0, 0.0, 0.0);
        target.visual_add_child(1, 10, 15);

        // 45-degree diamond centered at local (60, 60) with side 100 (half-diagonal ~70.71):
        // its local AABB spans [-10.7..130.7] which overlaps [0..20, 0..20], while the actual
        // diamond boundary is at x + y >= 120 - 70.71 = 49.29, strictly outside [0..20, 0..20]!
        target.visual_create(11, 0);
        target.visual_set_bounds(11, 0.0, 0.0, 100.0, 100.0);
        let tx11 = 60.0 - (50.0 * c - 50.0 * s);
        let ty11 = 60.0 - (50.0 * s + 50.0 * c);
        target.visual_set_transform(11, c, s, -s, c, tx11, ty11);
        target.visual_add_child(10, 11, 0);

        let (rot_clipped, rot_clipped_total) =
            target.hit_test_rect(100.0, 500.0, 20.0, 20.0, true, 16);
        assert_eq!(
            rot_clipped_total, 0,
            "rotated quad lying strictly outside ancestor clip must not produce a false positive"
        );
        assert!(rot_clipped.is_empty());

        // Concave L-shaped clip_geometry (top bar [0..100, 0..20] + left bar [0..20, 0..100]):
        // centroid of [0..100, 0..100] at (50, 50) lies in the concave cutout!
        let l_geom = target.renderer.build_path(|pb| {
            pb.move_to(Point::new(0.0, 0.0));
            pb.line_to(Point::new(100.0, 0.0));
            pb.line_to(Point::new(100.0, 20.0));
            pb.line_to(Point::new(20.0, 20.0));
            pb.line_to(Point::new(20.0, 100.0));
            pb.line_to(Point::new(0.0, 100.0));
            pb.close();
        });
        target.visual_create(12, 0);
        target.visual_set_bounds(12, 300.0, 500.0, 200.0, 200.0);
        target.visual_set_hit_test_visible(12, false);
        target.visual_set_clip_geometry(12, Some(l_geom.clone()));
        target.visual_add_child(1, 12, 20);

        target.visual_create(13, 0);
        target.visual_set_bounds(13, 0.0, 0.0, 200.0, 200.0);
        target.visual_add_child(12, 13, 0);

        // Window mode around clip_geometry bounds [295..405, 495..605] MUST enclose id=13
        // (because clip_geometry tightens effective bounds from 200x200 to 100x100!),
        // AND returned local_pt MUST lie inside the L-shape (NOT at the rejected cutout centroid!).
        let (l_win, l_win_total) = target.hit_test_rect(295.0, 495.0, 110.0, 110.0, false, 16);
        assert_eq!(l_win_total, 1, "clip_geometry must tighten Window-mode bounds");
        assert_eq!(l_win[0].visual_id, 13);
        let surviving = Point::new(l_win[0].local_x as f64, l_win[0].local_y as f64);
        assert!(
            l_geom.fill_contains(surviving),
            "returned local_pt ({:?}) must come from the surviving clipped point inside L-geometry",
            surviving
        );

        // Crossing query strictly inside the concave cutout [340..390, 540..590] MUST NOT match.
        let (cutout_hits, cutout_total) =
            target.hit_test_rect(340.0, 540.0, 50.0, 50.0, true, 16);
        assert_eq!(cutout_total, 0);
        assert!(cutout_hits.is_empty());
        assert!(!target.has_gpu_spatial_index());
    }
}

fn external_texture_orientation_transform(
    ext: &crate::renderer::HostExternalTexture,
    dest: Rect,
) -> Option<(Matrix, Rect)> {
    use ferroui_graphics_contracts::frames::FrameRotation;
    let rotation = ext.rotation();
    let flip_x = ext.flip_x();
    let effective_flip_y = ext.flip_y() ^ !ext.top_left_origin();
    if rotation == FrameRotation::None && !flip_x && !effective_flip_y {
        return None;
    }

    let cx = dest.x + dest.width * 0.5;
    let cy = dest.y + dest.height * 0.5;
    let sx = if flip_x { -1.0 } else { 1.0 };
    let sy = if effective_flip_y { -1.0 } else { 1.0 };
    let (angle, draw_dest) = match rotation {
        FrameRotation::Clockwise90 => (
            std::f64::consts::FRAC_PI_2,
            Rect::new(
                cx - dest.height * 0.5,
                cy - dest.width * 0.5,
                dest.height,
                dest.width,
            ),
        ),
        FrameRotation::Clockwise180 => (std::f64::consts::PI, dest),
        FrameRotation::Clockwise270 => (
            -std::f64::consts::FRAC_PI_2,
            Rect::new(
                cx - dest.height * 0.5,
                cy - dest.width * 0.5,
                dest.height,
                dest.width,
            ),
        ),
        FrameRotation::None => (0.0, dest),
    };
    let to_origin = Matrix::create_translation(-cx, -cy);
    let scale = Matrix::create_scale(sx, sy);
    let rot = if angle != 0.0 {
        Matrix::create_rotation(angle)
    } else {
        Matrix::IDENTITY
    };
    let from_origin = Matrix::create_translation(cx, cy);
    Some((to_origin * scale * rot * from_origin, draw_dest))
}



