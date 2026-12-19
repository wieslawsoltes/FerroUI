//! Native custom-control host and live Skia `ICustomDrawOperation` bridge for
//! `FerroUI.Avalonia` + `Avalonia.Skia` (`ISkiaSharpApiLeaseFeature`).
//!
//! Zero changes to `src/FerroUI.CApi`:
//! - Defines `AvaloniaCustomControl`, `AvaloniaCustomPanel`, `AvaloniaCustomDecorator`,
//!   and `AvaloniaCustomContentControl` directly via `ferro_class!` + `ferro_overrides!`.
//! - During `VisualImpl::render`, pushes `&mut DrawingContext<'_>` onto a thread-local
//!   stack with a unique negative monotonic context token (`-1, -2, ...`) guarded by an
//!   RAII drop guard so C# `FerroDrawingContext` can issue both standard draw primitives
//!   AND `DrawingContext.Custom(ICustomDrawOperation)` safely even on panic/re-entrancy.
//! - When FerroUI's Skia backend invokes `FerroManagedCustomDrawOp::render(imm_ctx)`,
//!   this bridge queries `imm_ctx.try_get_feature(TypeId::of::<dyn ISkiaApiLeaseFeature>())`,
//!   acquires the live lease, saves/restores the Skia canvas stack via RAII guards, and
//!   passes FerroUI's live `*mut skia_safe::Canvas` directly into C#'s trampoline.

use crate::backend::cached_solid_brush;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutableImpl, LayoutableImplExt};
use ferroui_base::media::immutable::{ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutablePen};
use ferroui_base::media::{
    BoxShadows, Color, DrawingContext, FlowDirection, FormattedText, Geometry, GradientSpreadMethod, IBrush,
    ImmediateDrawingContext, IPen,
    PushedState, Typeface,
};
use ferroui_base::rendering::scene_graph::ICustomDrawOperation;
use ferroui_base::utilities::Locale;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_overrides, instantiate, FerroObject, FerroObjectImpl, Matrix, Point, Rect,
    Ref, RelativePoint, RelativeUnit, RoundedRect, Size, StyledElementImpl, VisualImpl, VisualImplExt,
};
use ferroui_capi::{
    handle_of, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_OK,
};
use ferroui_controls::primitives::TemplatedControlImpl;
use ferroui_controls::{ContentControl, ContentControlImpl, Control, ControlImpl, Decorator, Panel, PanelImpl};
#[cfg(feature = "skia")]
use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub type FerroCustomReleaseFn = Option<unsafe extern "C" fn(data: *mut c_void)>;
pub type FerroCustomLayoutFn = Option<
    unsafe extern "C" fn(
        data: *mut c_void,
        object: FerroHandle,
        w_in: f64,
        h_in: f64,
        w_out: *mut f64,
        h_out: *mut f64,
    ) -> FerroStatus,
>;
pub type FerroCustomRenderFn =
    Option<unsafe extern "C" fn(data: *mut c_void, object: FerroHandle, context: i64) -> FerroStatus>;

/// Invoked when FerroUI renders a managed `ICustomDrawOperation`.
/// `sk_canvas_ptr` is FerroUI's live `*mut skia_safe::Canvas` (or null on non-Skia backends).
pub type FerroCustomDrawRenderFn =
    Option<unsafe extern "C" fn(op_id: i64, sk_canvas_ptr: *mut c_void, current_opacity: f64)>;

/// Invoked for `ICustomDrawOperation::hit_test(point)`.
pub type FerroCustomDrawHitTestFn = Option<unsafe extern "C" fn(op_id: i64, x: f64, y: f64) -> bool>;

/// Invoked once when `ICustomDrawOperation` is disposed or dropped.
pub type FerroCustomDrawDisposeFn = Option<unsafe extern "C" fn(op_id: i64)>;

struct CustomInstance {
    data: Cell<*mut c_void>,
    release: Cell<FerroCustomReleaseFn>,
    measure: Cell<FerroCustomLayoutFn>,
    arrange: Cell<FerroCustomLayoutFn>,
    render: Cell<FerroCustomRenderFn>,
    handle: Cell<FerroHandle>,
}

impl Default for CustomInstance {
    fn default() -> Self {
        Self {
            data: Cell::new(std::ptr::null_mut()),
            release: Cell::new(None),
            measure: Cell::new(None),
            arrange: Cell::new(None),
            render: Cell::new(None),
            handle: Cell::new(0),
        }
    }
}

impl Drop for CustomInstance {
    fn drop(&mut self) {
        if let Some(rel) = self.release.get() {
            unsafe { rel(self.data.get()) };
        }
    }
}

struct ActiveDrawFrame {
    token: i64,
    ptr: *mut DrawingContext<'static>,
    pushed: Vec<PushedState>,
}

ferroui_base::ferro_thread_local! {
    static AVALONIA_DRAWING: RefCell<Vec<ActiveDrawFrame>> = const { RefCell::new(Vec::new()) };
    static NEXT_DRAW_TOKEN: Cell<i64> = const { Cell::new(-1) };
    static PEN_CACHE: RefCell<HashMap<(u32, u64), Rc<dyn IPen>>> = RefCell::new(HashMap::new());
}

/// Executes `f` against the topmost active `DrawingContext` matching `token`,
/// dropping the `AVALONIA_DRAWING` `RefCell` borrow BEFORE invoking `f` so
/// re-entrant calls can never cause a `BorrowMutError` panic.
#[inline]
fn with_top_ctx<F: FnOnce(&mut DrawingContext<'_>) -> FerroStatus>(token: i64, f: F) -> FerroStatus {
    if token >= 0 {
        return FERRO_INVALID_STATE;
    }
    let ptr = AVALONIA_DRAWING.with(|cell| {
        let stack = cell.borrow();
        let top = stack.last()?;
        if top.token == token { Some(top.ptr) } else { None }
    });
    let Some(ptr) = ptr else {
        return FERRO_INVALID_STATE;
    };
    let ctx_ref = unsafe { &mut *ptr };
    f(ctx_ref)
}

#[inline]
fn with_top_ctx_push<F: FnOnce(&mut DrawingContext<'_>) -> PushedState>(token: i64, f: F) -> FerroStatus {
    if token >= 0 {
        return FERRO_INVALID_STATE;
    }
    let ptr = AVALONIA_DRAWING.with(|cell| {
        let stack = cell.borrow();
        let top = stack.last()?;
        if top.token == token { Some(top.ptr) } else { None }
    });
    let Some(ptr) = ptr else {
        return FERRO_INVALID_STATE;
    };
    let state = f(unsafe { &mut *ptr });
    AVALONIA_DRAWING.with(|cell| {
        let mut stack = cell.borrow_mut();
        if let Some(top) = stack.last_mut() {
            if top.token == token {
                top.pushed.push(state);
                return FERRO_OK;
            }
        }
        unsafe { (*ptr).pop(state) };
        FERRO_INVALID_STATE
    })
}

#[inline]
fn pop_top_ctx(token: i64) -> FerroStatus {
    if token >= 0 {
        return FERRO_INVALID_STATE;
    }
    let popped = AVALONIA_DRAWING.with(|cell| {
        let mut stack = cell.borrow_mut();
        let top = stack.last_mut()?;
        if top.token != token {
            return None;
        }
        let state = top.pushed.pop()?;
        Some((top.ptr, state))
    });
    match popped {
        Some((ptr, state)) => {
            unsafe { (*ptr).pop(state) };
            FERRO_OK
        }
        None => FERRO_INVALID_STATE,
    }
}

#[inline]
fn solid_brush(argb: u32) -> Option<Rc<dyn IBrush>> {
    if argb == 0 {
        None
    } else {
        Some(cached_solid_brush(argb))
    }
}

#[inline]
fn solid_pen(argb: u32, thickness: f64) -> Option<Rc<dyn IPen>> {
    if argb == 0 || !thickness.is_finite() || thickness <= 0.0 {
        return None;
    }
    let key = (argb, thickness.to_bits());
    PEN_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(existing) = map.get(&key) {
            return Some(existing.clone());
        }
        let pen: Rc<dyn IPen> = Rc::new(ImmutablePen::from_uint32(argb, thickness));
        if map.len() < 4096 {
            map.insert(key, pen.clone());
        }
        Some(pen)
    })
}

#[inline]
unsafe fn utf8_from_c<'a>(ptr: *const c_char, len: i64) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    let bytes = if len < 0 {
        std::ffi::CStr::from_ptr(ptr).to_bytes()
    } else if len > i32::MAX as i64 {
        return None;
    } else {
        std::slice::from_raw_parts(ptr.cast::<u8>(), len as usize)
    };
    std::str::from_utf8(bytes).ok()
}

struct DrawFrameGuard {
    expected_token: i64,
    ctx_ptr: *mut DrawingContext<'static>,
}

impl Drop for DrawFrameGuard {
    fn drop(&mut self) {
        let popped = AVALONIA_DRAWING.with(|cell| {
            let mut stack = cell.borrow_mut();
            if stack.last().map(|f| f.token) == Some(self.expected_token) {
                stack.pop().map(|f| f.pushed)
            } else {
                None
            }
        });
        if let Some(states) = popped {
            let ctx = unsafe { &mut *self.ctx_ptr };
            for s in states.into_iter().rev() {
                ctx.pop(s);
            }
        }
    }
}

fn run_custom_render(inst: &CustomInstance, context: &mut DrawingContext<'_>) {
    let Some(cb) = inst.render.get() else {
        return;
    };
    let ptr: *mut DrawingContext<'static> = (context as *mut DrawingContext<'_>).cast();
    let token = NEXT_DRAW_TOKEN.with(|c| {
        let t = c.get();
        let next = t.checked_sub(1).unwrap_or(-1);
        c.set(if next >= 0 { -1 } else { next });
        t
    });
    AVALONIA_DRAWING.with(|cell| {
        cell.borrow_mut().push(ActiveDrawFrame {
            token,
            ptr,
            pushed: Vec::new(),
        });
    });
    let _guard = DrawFrameGuard { expected_token: token, ctx_ptr: ptr };
    let _ = unsafe { cb(inst.data.get(), inst.handle.get(), token) };
}

macro_rules! avalonia_custom_class {
    ($name:ident : $base:ident, [$($defaults:ident),*]) => {
        #[repr(C)]
        pub(crate) struct $name {
            base: $base,
            inst: CustomInstance,
        }

        ferro_class!($name: $base);
        ferro_impl_classes!($name: FerroObjectImpl, StyledElementImpl, InteractiveImpl, InputElementImpl, ControlImpl $(, $defaults)*);

        impl $name {
            fn create_with(
                data: *mut c_void,
                release: FerroCustomReleaseFn,
                measure: FerroCustomLayoutFn,
                arrange: FerroCustomLayoutFn,
                render: FerroCustomRenderFn,
            ) -> FerroHandle {
                let obj: Ref<$name> = instantiate($name {
                    base: $base::construct(),
                    inst: CustomInstance {
                        data: Cell::new(data),
                        // Do NOT arm `release` until `handle_of` succeeds, preventing double-free
                        // when callers free `data` on a 0 handle return.
                        release: Cell::new(None),
                        measure: Cell::new(measure),
                        arrange: Cell::new(arrange),
                        render: Cell::new(render),
                        handle: Cell::new(0),
                    },
                });
                let base_ref: Ref<FerroObject> = obj.clone().upcast();
                let Some(handle) = handle_of(base_ref) else {
                    return 0;
                };
                obj.inst.handle.set(handle);
                obj.inst.release.set(release);
                handle
            }
        }

        ferro_overrides! { impl VisualImpl for $name {
            fn render(this: &Self, context: &mut DrawingContext) {
                Self::parent_render(this, context);
                run_custom_render(&this.inst, context);
            }
        } }

        ferro_overrides! { impl LayoutableImpl for $name {
            fn measure_override(this: &Self, available_size: Size) -> Size {
                if let Some(cb) = this.inst.measure.get() {
                    let mut w = f64::NAN;
                    let mut h = f64::NAN;
                    let st = unsafe {
                        cb(
                            this.inst.data.get(),
                            this.inst.handle.get(),
                            available_size.width,
                            available_size.height,
                            &mut w,
                            &mut h,
                        )
                    };
                    if st >= 0 && !w.is_nan() && !h.is_nan() {
                        return Size::new(w, h);
                    }
                }
                Self::parent_measure_override(this, available_size)
            }

            fn arrange_override(this: &Self, final_size: Size) -> Size {
                if let Some(cb) = this.inst.arrange.get() {
                    let mut w = f64::NAN;
                    let mut h = f64::NAN;
                    let st = unsafe {
                        cb(
                            this.inst.data.get(),
                            this.inst.handle.get(),
                            final_size.width,
                            final_size.height,
                            &mut w,
                            &mut h,
                        )
                    };
                    if st >= 0 && !w.is_nan() && !h.is_nan() {
                        return Size::new(w, h);
                    }
                }
                Self::parent_arrange_override(this, final_size)
            }
        } }
    };
}

avalonia_custom_class!(AvaloniaCustomControl: Control, []);
avalonia_custom_class!(AvaloniaCustomPanel: Panel, [PanelImpl]);
avalonia_custom_class!(AvaloniaCustomDecorator: Decorator, []);
avalonia_custom_class!(AvaloniaCustomContentControl: ContentControl, [TemplatedControlImpl, ContentControlImpl]);

/// Native FerroUI `ICustomDrawOperation` bridging directly into a managed C#
/// `Avalonia.Rendering.SceneGraph.ICustomDrawOperation` with live Skia canvas lease.
struct FerroManagedCustomDrawOp {
    bounds: Rect,
    op_id: i64,
    render_cb: FerroCustomDrawRenderFn,
    hit_test_cb: FerroCustomDrawHitTestFn,
    dispose_cb: FerroCustomDrawDisposeFn,
    disposed: AtomicBool,
}

// SAFETY: `op_id` is an integer key into a thread-safe managed table; function pointers
// are static `[UnmanagedCallersOnly]` entry points valid for the process lifetime.
unsafe impl Send for FerroManagedCustomDrawOp {}
unsafe impl Sync for FerroManagedCustomDrawOp {}

impl FerroManagedCustomDrawOp {
    #[inline]
    fn dispose_once(&self) {
        if !self.disposed.swap(true, Ordering::AcqRel) {
            if let Some(cb) = self.dispose_cb {
                unsafe { cb(self.op_id) };
            }
        }
    }
}

impl Drop for FerroManagedCustomDrawOp {
    fn drop(&mut self) {
        self.dispose_once();
    }
}

impl ICustomDrawOperation for FerroManagedCustomDrawOp {
    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn hit_test(&self, p: Point) -> bool {
        if let Some(cb) = self.hit_test_cb {
            unsafe { cb(self.op_id, p.x, p.y) }
        } else {
            self.bounds.contains(p)
        }
    }

    fn render(&self, context: &mut ImmediateDrawingContext<'_>) {
        let Some(cb) = self.render_cb else {
            return;
        };
        #[cfg(not(feature = "skia"))]
        let _ = context;

        #[cfg(feature = "skia")]
        if let Some(any_feat) = context.try_get_feature(TypeId::of::<dyn ferroui_skia::ISkiaApiLeaseFeature>()) {
            if let Some(feat) = any_feat.downcast_ref::<Rc<dyn ferroui_skia::ISkiaApiLeaseFeature>>() {
                let lease = feat.lease();
                struct LeaseGuard(Rc<dyn ferroui_skia::ISkiaApiLease>);
                impl Drop for LeaseGuard {
                    fn drop(&mut self) {
                        self.0.dispose();
                    }
                }
                let lease_guard = LeaseGuard(lease);
                let opacity = lease_guard.0.current_opacity();
                lease_guard.0.with_sk_canvas(&mut |sk_canvas: &skia_safe::Canvas| {
                    // Isolate custom draw save/clip/matrix stack on the shared live Skia canvas.
                    let saved = sk_canvas.save();
                    struct CanvasSaveGuard<'a>(&'a skia_safe::Canvas, usize);
                    impl Drop for CanvasSaveGuard<'_> {
                        fn drop(&mut self) {
                            self.0.restore_to_count(self.1);
                        }
                    }
                    let _save_guard = CanvasSaveGuard(sk_canvas, saved);
                    let canvas_ptr = sk_canvas as *const skia_safe::Canvas as *mut c_void;
                    unsafe { cb(self.op_id, canvas_ptr, opacity) };
                });
                return;
            }
        }

        // Fallback when backend has no ISkiaApiLeaseFeature (e.g. Vello or Headless stub).
        unsafe { cb(self.op_id, std::ptr::null_mut(), 1.0) };
    }

    fn equals(&self, other: &dyn ICustomDrawOperation) -> bool {
        std::ptr::eq(
            self as *const dyn ICustomDrawOperation as *const (),
            other as *const dyn ICustomDrawOperation as *const (),
        )
    }

    fn dispose(&self) {
        self.dispose_once();
    }
}

// ================================================================================================
// C ABI Exports (wired into FerroAvaloniaApiTable v3+)
// ================================================================================================

/// Creates a custom-renderable Avalonia control (`base_kind`: 1=Control, 2=Panel,
/// 3=Decorator, 4=ContentControl) supporting full `DrawingContext.Custom(ICustomDrawOperation)`
/// with live Skia `ISkiaApiLeaseFeature` access.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_custom_create(
    base_kind: i32,
    data: *mut c_void,
    release: FerroCustomReleaseFn,
    measure: FerroCustomLayoutFn,
    arrange: FerroCustomLayoutFn,
    render: FerroCustomRenderFn,
) -> FerroHandle {
    if !ferroui_capi::ferro_is_ui_thread() {
        return 0;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match base_kind {
        2 => AvaloniaCustomPanel::create_with(data, release, measure, arrange, render),
        3 => AvaloniaCustomDecorator::create_with(data, release, measure, arrange, render),
        4 => AvaloniaCustomContentControl::create_with(data, release, measure, arrange, render),
        _ => AvaloniaCustomControl::create_with(data, release, measure, arrange, render),
    }))
    .unwrap_or(0)
}

/// Pushes a managed `ICustomDrawOperation` onto the active `DrawingContext`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ctx_draw_custom(
    ctx_token: i64,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    op_id: i64,
    render_cb: FerroCustomDrawRenderFn,
    hit_test_cb: FerroCustomDrawHitTestFn,
    dispose_cb: FerroCustomDrawDisposeFn,
) -> FerroStatus {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        with_top_ctx(ctx_token, |ctx| {
            let op: Arc<dyn ICustomDrawOperation> = Arc::new(FerroManagedCustomDrawOp {
                bounds: Rect::new(x, y, w, h),
                op_id,
                render_cb,
                hit_test_cb,
                dispose_cb,
                disposed: AtomicBool::new(false),
            });
            ctx.custom(&op);
            FERRO_OK
        })
    }))
    .unwrap_or(FERRO_INVALID_STATE)
}

ferroui_base::ferro_thread_local! {
    /// The gradient the next filled shape is drawn with, in place of its color.
    static NEXT_FILL: RefCell<Option<Rc<dyn IBrush>>> = const { RefCell::new(None) };
    /// The gradients made so far, by their points, spread and stops: a control draws the same ones every frame.
    static GRADIENTS: RefCell<HashMap<Vec<u64>, Rc<dyn IBrush>>> = RefCell::new(HashMap::new());
}

/// The most gradients kept for the next frames.
const GRADIENTS_KEPT: usize = 512;

/// The fill of a shape: the gradient set for it, or the color.
fn fill_brush(argb: u32) -> Option<Rc<dyn IBrush>> {
    NEXT_FILL.with(|fill| fill.borrow_mut().take()).or_else(|| solid_brush(argb))
}

/// Sets the linear gradient the next rectangle, ellipse or path of this context is filled with.
/// `points` are the start and the end (`x, y, x, y`), each absolute or a share of the shape.
/// UI thread only.
///
/// # Safety
/// `points` has four values; `offsets` and `argb_colors` have `stop_count` values.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ctx_fill_linear_gradient(
    ctx_token: i64,
    points: *const f64,
    start_absolute: bool,
    end_absolute: bool,
    spread_method: i32,
    opacity: f64,
    offsets: *const f64,
    argb_colors: *const u32,
    stop_count: i32,
) -> FerroStatus {
    if ctx_token >= 0 || points.is_null() || offsets.is_null() || argb_colors.is_null() || !(1..=4096).contains(&stop_count) {
        return FERRO_INVALID_ARGUMENT;
    }
    let count = stop_count as usize;
    let (points, offsets, colors) = unsafe {
        (
            std::slice::from_raw_parts(points, 4),
            std::slice::from_raw_parts(offsets, count),
            std::slice::from_raw_parts(argb_colors, count),
        )
    };
    if !opacity.is_finite() || points.iter().chain(offsets).any(|value| !value.is_finite()) {
        return FERRO_INVALID_ARGUMENT;
    }
    let mut key = Vec::with_capacity(6 + 2 * count);
    key.push(u64::from(start_absolute) | u64::from(end_absolute) << 1 | u64::from(spread_method as u32) << 2);
    key.push(opacity.to_bits());
    key.extend(points.iter().chain(offsets).map(|value| value.to_bits()));
    key.extend(colors.iter().map(|color| u64::from(*color)));
    let brush = GRADIENTS.with(|gradients| {
        let mut gradients = gradients.borrow_mut();
        if let Some(brush) = gradients.get(&key) {
            return brush.clone();
        }
        let unit = |absolute| if absolute { RelativeUnit::Absolute } else { RelativeUnit::Relative };
        let stops: Vec<_> =
            offsets.iter().zip(colors).map(|(offset, color)| ImmutableGradientStop::new(*offset, Color::from_uint32(*color))).collect();
        let spread = match spread_method {
            1 => GradientSpreadMethod::Reflect,
            2 => GradientSpreadMethod::Repeat,
            _ => GradientSpreadMethod::Pad,
        };
        let brush: Rc<dyn IBrush> = Rc::new(ImmutableLinearGradientBrush::new(
            &stops,
            opacity,
            None,
            None,
            spread,
            Some(RelativePoint::new(points[0], points[1], unit(start_absolute))),
            Some(RelativePoint::new(points[2], points[3], unit(end_absolute))),
            None,
        ));
        if gradients.len() >= GRADIENTS_KEPT {
            gradients.clear();
        }
        gradients.insert(key, brush.clone());
        brush
    });
    NEXT_FILL.with(|fill| *fill.borrow_mut() = Some(brush));
    FERRO_OK
}

#[no_mangle]
pub extern "C" fn ferro_avalonia_ctx_draw_rect(
    ctx_token: i64,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    rx: f64,
    ry: f64,
    fill_argb: u32,
    stroke_argb: u32,
    thickness: f64,
) -> FerroStatus {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        with_top_ctx(ctx_token, |ctx| {
            let b = fill_brush(fill_argb);
            let p = solid_pen(stroke_argb, thickness);
            let rect = Rect::new(x, y, w, h);
            let shadows = BoxShadows::default();
            if rx > 0.0 || ry > 0.0 {
                ctx.draw_rounded_rectangle(
                    b.as_ref(),
                    p.as_ref(),
                    RoundedRect::from_radius_xy(rect, rx, ry),
                    &shadows,
                );
            } else {
                ctx.draw_rectangle(b.as_ref(), p.as_ref(), rect, 0.0, 0.0, &shadows);
            }
            FERRO_OK
        })
    }))
    .unwrap_or(FERRO_INVALID_ARGUMENT)
}

#[no_mangle]
pub extern "C" fn ferro_avalonia_ctx_draw_ellipse(
    ctx_token: i64,
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    fill_argb: u32,
    stroke_argb: u32,
    thickness: f64,
) -> FerroStatus {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        with_top_ctx(ctx_token, |ctx| {
            let b = fill_brush(fill_argb);
            let p = solid_pen(stroke_argb, thickness);
            ctx.draw_ellipse_at(b.as_ref(), p.as_ref(), Point::new(cx, cy), rx, ry);
            FERRO_OK
        })
    }))
    .unwrap_or(FERRO_INVALID_ARGUMENT)
}

#[no_mangle]
pub extern "C" fn ferro_avalonia_ctx_draw_line(
    ctx_token: i64,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    stroke_argb: u32,
    thickness: f64,
) -> FerroStatus {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        with_top_ctx(ctx_token, |ctx| {
            if let Some(p) = solid_pen(stroke_argb, thickness) {
                ctx.draw_line(&p, Point::new(x1, y1), Point::new(x2, y2));
            }
            FERRO_OK
        })
    }))
    .unwrap_or(FERRO_INVALID_ARGUMENT)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ctx_draw_path(
    ctx_token: i64,
    data: *const c_char,
    len: i64,
    fill_argb: u32,
    stroke_argb: u32,
    thickness: f64,
) -> FerroStatus {
    let Some(svg) = utf8_from_c(data, len) else {
        return FERRO_INVALID_ARGUMENT;
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        with_top_ctx(ctx_token, |ctx| {
            let b = fill_brush(fill_argb);
            if let Ok(geom) = Geometry::parse(svg) {
                let p = solid_pen(stroke_argb, thickness);
                ctx.draw_geometry(b.as_ref(), p.as_ref(), &geom);
            }
            FERRO_OK
        })
    }))
    .unwrap_or(FERRO_INVALID_ARGUMENT)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ctx_draw_text(
    ctx_token: i64,
    text: *const c_char,
    len: i64,
    x: f64,
    y: f64,
    font_size: f64,
    color_argb: u32,
) -> FerroStatus {
    if !font_size.is_finite() || font_size <= 0.0 || !x.is_finite() || !y.is_finite() {
        return FERRO_INVALID_ARGUMENT;
    }
    let Some(s) = utf8_from_c(text, len) else {
        return FERRO_INVALID_ARGUMENT;
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        with_top_ctx(ctx_token, |ctx| {
            let b = solid_brush(color_argb);
            let ft = FormattedText::new(
                s,
                Locale::UNKNOWN,
                FlowDirection::LeftToRight,
                Typeface::default_typeface(),
                font_size,
                b,
            );
            ctx.draw_text(&ft, Point::new(x, y));
            FERRO_OK
        })
    }))
    .unwrap_or(FERRO_INVALID_ARGUMENT)
}

#[no_mangle]
pub extern "C" fn ferro_avalonia_ctx_push_clip(
    ctx_token: i64,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) -> FerroStatus {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        with_top_ctx_push(ctx_token, |ctx| ctx.push_clip(Rect::new(x, y, w, h)))
    }))
    .unwrap_or(FERRO_INVALID_STATE)
}

#[no_mangle]
pub extern "C" fn ferro_avalonia_ctx_push_transform(
    ctx_token: i64,
    m11: f64,
    m12: f64,
    m21: f64,
    m22: f64,
    dx: f64,
    dy: f64,
) -> FerroStatus {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        with_top_ctx_push(ctx_token, |ctx| {
            ctx.push_transform(Matrix::new(m11, m12, m21, m22, dx, dy))
        })
    }))
    .unwrap_or(FERRO_INVALID_STATE)
}

#[no_mangle]
pub extern "C" fn ferro_avalonia_ctx_push_opacity(ctx_token: i64, opacity: f64) -> FerroStatus {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        with_top_ctx_push(ctx_token, |ctx| ctx.push_opacity(opacity))
    }))
    .unwrap_or(FERRO_INVALID_STATE)
}

#[no_mangle]
pub extern "C" fn ferro_avalonia_ctx_pop(ctx_token: i64) -> FerroStatus {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pop_top_ctx(ctx_token)))
        .unwrap_or(FERRO_INVALID_STATE)
}

/// Returns the unified `FerroSkiaApiTable` pointer from the same Skia C++ build
/// linked into `libferroui_avalonia.so` (or null if built without `skia` feature).
#[no_mangle]
pub extern "C" fn ferro_avalonia_skia_api_table() -> *const c_void {
    #[cfg(feature = "skia")]
    {
        ferroui_skia_capi::ferro_skia_api_table().cast::<c_void>()
    }
    #[cfg(not(feature = "skia"))]
    {
        std::ptr::null()
    }
}
