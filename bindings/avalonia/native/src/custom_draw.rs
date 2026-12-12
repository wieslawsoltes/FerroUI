//! Native custom-control host and live Skia `ICustomDrawOperation` bridge for
//! `FerroUI.Avalonia` + `Avalonia.Skia` (`ISkiaSharpApiLeaseFeature`).
//!
//! Zero changes to `src/FerroUI.CApi`:
//! - Defines `AvaloniaCustomControl`, `AvaloniaCustomPanel`, `AvaloniaCustomDecorator`,
//!   and `AvaloniaCustomContentControl` directly via `ferro_class!` + `ferro_overrides!`.
//! - During `VisualImpl::render`, pushes `&mut DrawingContext<'_>` onto a thread-local
//!   stack with a negative context token (`-1, -2, ...`) so C# `FerroDrawingContext`
//!   can issue both standard draw primitives AND `DrawingContext.Custom(ICustomDrawOperation)`.
//! - When FerroUI's Skia backend invokes `FerroManagedCustomDrawOp::render(imm_ctx)`,
//!   this bridge queries `imm_ctx.try_get_feature(TypeId::of::<dyn ISkiaApiLeaseFeature>())`,
//!   acquires the live lease, and passes FerroUI's live `*mut skia_safe::Canvas` directly
//!   into C#'s `[UnmanagedCallersOnly]` trampoline so `FerroUI.SkiaSharp` replays its
//!   shared-memory `FerroSkiaRing` directly onto FerroUI's live Skia canvas with zero copies.

use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutableImpl, LayoutableImplExt};
use ferroui_base::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{
    BoxShadows, DrawingContext, FlowDirection, FormattedText, Geometry, IBrush, ImmediateDrawingContext, IPen,
    PushedState, Typeface,
};
use ferroui_base::rendering::scene_graph::ICustomDrawOperation;
use ferroui_base::utilities::Locale;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_overrides, instantiate, FerroObject, FerroObjectImpl, Matrix, Point, Rect,
    Ref, RoundedRect, Size, StyledElementImpl, VisualImpl, VisualImplExt,
};
use ferroui_capi::{
    handle_of, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_OK,
};
use ferroui_controls::primitives::TemplatedControlImpl;
use ferroui_controls::{ContentControl, ContentControlImpl, Control, ControlImpl, Decorator, Panel, PanelImpl};
use std::any::TypeId;
use std::cell::{Cell, RefCell};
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

ferroui_base::ferro_thread_local! {
    static AVALONIA_DRAWING: RefCell<Vec<(*mut DrawingContext<'static>, Vec<PushedState>)>> =
        const { RefCell::new(Vec::new()) };
}

#[inline]
fn with_ctx<F: FnOnce(&mut DrawingContext<'_>, &mut Vec<PushedState>) -> FerroStatus>(
    token: i64,
    f: F,
) -> FerroStatus {
    if token >= 0 {
        return FERRO_INVALID_STATE;
    }
    let idx = (-token - 1) as usize;
    AVALONIA_DRAWING.with(|cell| {
        let mut stack = cell.borrow_mut();
        let Some((ptr, pushed)) = stack.get_mut(idx) else {
            return FERRO_INVALID_STATE;
        };
        let ctx_ref = unsafe { &mut **ptr };
        f(ctx_ref, pushed)
    })
}

#[inline]
fn solid_brush(argb: u32) -> Option<Rc<dyn IBrush>> {
    if argb == 0 {
        None
    } else {
        Some(Rc::new(ImmutableSolidColorBrush::from_uint32(argb)))
    }
}

#[inline]
fn solid_pen(argb: u32, thickness: f64) -> Option<Rc<dyn IPen>> {
    if argb == 0 || thickness <= 0.0 {
        None
    } else {
        Some(Rc::new(ImmutablePen::from_uint32(argb, thickness)))
    }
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

fn run_custom_render(inst: &CustomInstance, context: &mut DrawingContext<'_>) {
    let Some(cb) = inst.render.get() else {
        return;
    };
    let ptr = context as *mut DrawingContext<'_> as *mut DrawingContext<'static>;
    let token = AVALONIA_DRAWING.with(|cell| {
        let mut stack = cell.borrow_mut();
        stack.push((ptr, Vec::new()));
        -(stack.len() as i64)
    });
    let _ = unsafe { cb(inst.data.get(), inst.handle.get(), token) };
    let pushed = AVALONIA_DRAWING.with(|cell| cell.borrow_mut().pop().map(|(_, p)| p));
    if let Some(states) = pushed {
        for s in states.into_iter().rev() {
            context.pop(s);
        }
    }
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
                        release: Cell::new(release),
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

        #[cfg(feature = "skia")]
        if let Some(any_feat) = context.try_get_feature(TypeId::of::<dyn ferroui_skia::ISkiaApiLeaseFeature>()) {
            if let Some(feat) = any_feat.downcast_ref::<Rc<dyn ferroui_skia::ISkiaApiLeaseFeature>>() {
                let lease = feat.lease();
                let opacity = lease.current_opacity();
                lease.with_sk_canvas(&mut |sk_canvas: &skia_safe::Canvas| {
                    let canvas_ptr = sk_canvas as *const skia_safe::Canvas as *mut c_void;
                    unsafe { cb(self.op_id, canvas_ptr, opacity) };
                });
                lease.dispose();
                return;
            }
        }

        // Fallback when backend has no ISkiaApiLeaseFeature (e.g. Vello or Headless stub).
        unsafe { cb(self.op_id, std::ptr::null_mut(), 1.0) };
    }

    fn equals(&self, other: &dyn ICustomDrawOperation) -> bool {
        std::ptr::eq(self as *const dyn ICustomDrawOperation as *const (), other as *const dyn ICustomDrawOperation as *const ())
    }

    fn dispose(&self) {
        self.dispose_once();
    }
}

// ================================================================================================
// C ABI Exports (wired into FerroAvaloniaApiTable v3)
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
    match base_kind {
        2 => AvaloniaCustomPanel::create_with(data, release, measure, arrange, render),
        3 => AvaloniaCustomDecorator::create_with(data, release, measure, arrange, render),
        4 => AvaloniaCustomContentControl::create_with(data, release, measure, arrange, render),
        _ => AvaloniaCustomControl::create_with(data, release, measure, arrange, render),
    }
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
    with_ctx(ctx_token, |ctx, _| {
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
    with_ctx(ctx_token, |ctx, _| {
        let b = solid_brush(fill_argb);
        let p = solid_pen(stroke_argb, thickness);
        let rect = Rect::new(x, y, w, h);
        let shadows = BoxShadows::default();
        if rx > 0.0 || ry > 0.0 {
            ctx.draw_rounded_rectangle(b.as_ref(), p.as_ref(), RoundedRect::from_radius_xy(rect, rx, ry), &shadows);
        } else {
            ctx.draw_rectangle(b.as_ref(), p.as_ref(), rect, 0.0, 0.0, &shadows);
        }
        FERRO_OK
    })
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
    with_ctx(ctx_token, |ctx, _| {
        let b = solid_brush(fill_argb);
        let p = solid_pen(stroke_argb, thickness);
        ctx.draw_ellipse_at(b.as_ref(), p.as_ref(), Point::new(cx, cy), rx, ry);
        FERRO_OK
    })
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
    with_ctx(ctx_token, |ctx, _| {
        if let Some(p) = solid_pen(stroke_argb, thickness) {
            ctx.draw_line(&p, Point::new(x1, y1), Point::new(x2, y2));
        }
        FERRO_OK
    })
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
    with_ctx(ctx_token, |ctx, _| {
        if let Ok(geom) = Geometry::parse(svg) {
            let b = solid_brush(fill_argb);
            let p = solid_pen(stroke_argb, thickness);
            ctx.draw_geometry(b.as_ref(), p.as_ref(), &geom);
        }
        FERRO_OK
    })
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
    let Some(s) = utf8_from_c(text, len) else {
        return FERRO_INVALID_ARGUMENT;
    };
    with_ctx(ctx_token, |ctx, _| {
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
}

#[no_mangle]
pub extern "C" fn ferro_avalonia_ctx_push_clip(
    ctx_token: i64,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) -> FerroStatus {
    with_ctx(ctx_token, |ctx, pushed| {
        pushed.push(ctx.push_clip(Rect::new(x, y, w, h)));
        FERRO_OK
    })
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
    with_ctx(ctx_token, |ctx, pushed| {
        pushed.push(ctx.push_transform(Matrix::new(m11, m12, m21, m22, dx, dy)));
        FERRO_OK
    })
}

#[no_mangle]
pub extern "C" fn ferro_avalonia_ctx_push_opacity(ctx_token: i64, opacity: f64) -> FerroStatus {
    with_ctx(ctx_token, |ctx, pushed| {
        pushed.push(ctx.push_opacity(opacity));
        FERRO_OK
    })
}

#[no_mangle]
pub extern "C" fn ferro_avalonia_ctx_pop(ctx_token: i64) -> FerroStatus {
    with_ctx(ctx_token, |ctx, pushed| {
        if let Some(state) = pushed.pop() {
            ctx.pop(state);
            FERRO_OK
        } else {
            FERRO_INVALID_STATE
        }
    })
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
