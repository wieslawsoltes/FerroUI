//! Drawing of .NET controls and live Skia `ICustomDrawOperation` bridge for
//! `FerroUI.Avalonia` + `Avalonia.Skia` (`ISkiaSharpApiLeaseFeature`).
//!
//! Zero changes to `src/FerroUI.CApi`:
//! - While a .NET control draws (`managed.rs`), pushes `&mut DrawingContext<'_>` onto a thread-local
//!   stack with a unique negative monotonic context token (`-1, -2, ...`) guarded by an
//!   RAII drop guard so C# `FerroDrawingContext` can issue both standard draw primitives
//!   AND `DrawingContext.Custom(ICustomDrawOperation)` safely even on panic/re-entrancy.
//! - When FerroUI's Skia backend invokes `FerroManagedCustomDrawOp::render(imm_ctx)`,
//!   this bridge queries `imm_ctx.try_get_feature(TypeId::of::<dyn ISkiaApiLeaseFeature>())`,
//!   acquires the live lease, saves/restores the Skia canvas stack via RAII guards, and
//!   passes FerroUI's live `*mut skia_safe::Canvas` directly into C#'s trampoline.

use ferroui_base::media::immutable::ImmutablePen;
use ferroui_base::media::{DrawingContext, IPen, ImmediateDrawingContext, PushedState};
use ferroui_base::rendering::scene_graph::ICustomDrawOperation;
use ferroui_base::{Point, Rect};
use ferroui_capi::{FerroStatus, FERRO_INVALID_STATE, FERRO_OK};
use crate::managed_media::guarded;
#[cfg(feature = "skia")]
use {
    ferroui_base::media::PlatformDrawingContext,
    ferroui_base::platform::IDrawingContextImpl,
    ferroui_base::rendering::ImmediateRenderer,
    ferroui_base::{Vector, Visual},
    ferroui_capi::{object_of, FerroHandle, FERRO_BAD_HANDLE, FERRO_INVALID_VALUE},
};
#[cfg(feature = "skia")]
use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Invoked when FerroUI renders a managed `ICustomDrawOperation`.
/// `sk_canvas_ptr` is FerroUI's live `*mut skia_safe::Canvas` (or null on non-Skia backends).
pub type FerroCustomDrawRenderFn =
    Option<unsafe extern "C" fn(op_id: i64, sk_canvas_ptr: *mut c_void, current_opacity: f64)>;

/// Invoked for `ICustomDrawOperation::hit_test(point)`.
pub type FerroCustomDrawHitTestFn = Option<unsafe extern "C" fn(op_id: i64, x: f64, y: f64) -> bool>;

/// Invoked once when `ICustomDrawOperation` is disposed or dropped.
pub type FerroCustomDrawDisposeFn = Option<unsafe extern "C" fn(op_id: i64)>;

/// A drawing that .NET gives its calls to by its token.
struct ActiveDrawFrame {
    token: i64,
    ptr: *mut DrawingContext<'static>,
    pushed: Vec<PushedState>,
    /// The context of a drawing that .NET began itself (a bitmap, a group of drawings), and what to do at its end.
    own: Option<OwnDrawing>,
}

type OwnDrawing = (Box<DrawingContext<'static>>, Box<dyn FnOnce()>);

ferroui_base::ferro_thread_local! {
    static AVALONIA_DRAWING: RefCell<Vec<ActiveDrawFrame>> = const { RefCell::new(Vec::new()) };
    static NEXT_DRAW_TOKEN: Cell<i64> = const { Cell::new(-1) };
    static PEN_CACHE: RefCell<HashMap<(u32, u64), Rc<dyn IPen>>> = RefCell::new(HashMap::new());
}

/// The context of a token. The list is not borrowed while the context draws, which can begin another drawing.
fn context_of(token: i64) -> Option<*mut DrawingContext<'static>> {
    AVALONIA_DRAWING.with(|cell| cell.borrow().iter().rev().find(|frame| frame.token == token).map(|frame| frame.ptr))
}

fn with_frame<T>(token: i64, f: impl FnOnce(&mut ActiveDrawFrame) -> T) -> Option<T> {
    AVALONIA_DRAWING.with(|cell| cell.borrow_mut().iter_mut().rev().find(|frame| frame.token == token).map(f))
}

/// Draws with the context of a token.
pub(crate) fn with_context(token: i64, draw: impl FnOnce(&mut DrawingContext<'_>)) -> FerroStatus {
    let Some(context) = context_of(token) else {
        return FERRO_INVALID_STATE;
    };
    // SAFETY: a context stays until its token is taken off the list.
    draw(unsafe { &mut *context });
    FERRO_OK
}

/// Pushes a state on the context of a token, until `pop_drawing`.
pub(crate) fn with_context_push(token: i64, push: impl FnOnce(&mut DrawingContext<'_>) -> PushedState) -> FerroStatus {
    let Some(context) = context_of(token) else {
        return FERRO_INVALID_STATE;
    };
    // SAFETY: as in `with_context`.
    let state = push(unsafe { &mut *context });
    with_frame(token, |frame| frame.pushed.push(state)).map_or(FERRO_INVALID_STATE, |()| FERRO_OK)
}

/// Takes the last state off a drawing.
pub(crate) fn pop_drawing(token: i64) -> FerroStatus {
    let Some((ptr, state)) = with_frame(token, |frame| frame.pushed.pop().map(|state| (frame.ptr, state))).flatten() else {
        return FERRO_INVALID_STATE;
    };
    // SAFETY: as in `with_context`.
    unsafe { (*ptr).pop(state) };
    FERRO_OK
}

fn next_token() -> i64 {
    NEXT_DRAW_TOKEN.with(|next| next.replace(next.get() - 1))
}

/// Keeps a context that .NET draws with until `end_drawing`; `ended` runs then.
pub(crate) fn begin_drawing(context: DrawingContext<'static>, ended: impl FnOnce() + 'static) -> i64 {
    let mut context = Box::new(context);
    let (token, ptr): (_, *mut DrawingContext<'static>) = (next_token(), &mut *context);
    AVALONIA_DRAWING
        .with(|cell| cell.borrow_mut().push(ActiveDrawFrame { token, ptr, pushed: Vec::new(), own: Some((context, Box::new(ended))) }));
    token
}

/// Ends a drawing of `begin_drawing`, with what is still pushed.
pub(crate) fn end_drawing(token: i64) -> FerroStatus {
    let frame = AVALONIA_DRAWING.with(|cell| {
        let mut frames = cell.borrow_mut();
        let at = frames.iter().position(|frame| frame.token == token && frame.own.is_some())?;
        Some(frames.remove(at))
    });
    let Some(ActiveDrawFrame { pushed, own: Some((mut context, ended)), .. }) = frame else {
        return FERRO_INVALID_STATE;
    };
    for state in pushed.into_iter().rev() {
        context.pop(state);
    }
    context.dispose();
    ended();
    FERRO_OK
}

#[inline]
pub(crate) fn solid_pen(argb: u32, thickness: f64) -> Option<Rc<dyn IPen>> {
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

struct DrawFrameGuard {
    expected_token: i64,
    ctx_ptr: *mut DrawingContext<'static>,
}

impl Drop for DrawFrameGuard {
    fn drop(&mut self) {
        let popped = AVALONIA_DRAWING.with(|cell| {
            let mut stack = cell.borrow_mut();
            let at = stack.iter().rposition(|frame| frame.token == self.expected_token)?;
            Some(stack.remove(at).pushed)
        });
        if let Some(states) = popped {
            let ctx = unsafe { &mut *self.ctx_ptr };
            for s in states.into_iter().rev() {
                ctx.pop(s);
            }
        }
    }
}

/// Runs `draw` with the token of `context`, which the drawing functions below take while it runs.
pub(crate) fn run_managed_render(context: &mut DrawingContext<'_>, draw: impl FnOnce(i64)) {
    let ptr: *mut DrawingContext<'static> = (context as *mut DrawingContext<'_>).cast();
    let token = next_token();
    AVALONIA_DRAWING.with(|cell| {
        cell.borrow_mut().push(ActiveDrawFrame { token, ptr, pushed: Vec::new(), own: None });
    });
    let _guard = DrawFrameGuard { expected_token: token, ctx_ptr: ptr };
    draw(token);
    // What .NET recorded waits in the ring still: it does not call for that.
    crate::ring::settle();
}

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
    guarded(FERRO_INVALID_STATE, || {
        with_context(ctx_token, |ctx| {
            let op: Arc<dyn ICustomDrawOperation> = Arc::new(FerroManagedCustomDrawOp {
                bounds: Rect::new(x, y, w, h),
                op_id,
                render_cb,
                hit_test_cb,
                dispose_cb,
                disposed: AtomicBool::new(false),
            });
            ctx.custom(&op);
        })
    })
}

/// Draws the part of a visual inside a rectangle (`x, y, width, height`) into a canvas of Skia a caller has, as that of a document. The
/// operations an application draws itself get a canvas too. UI thread only.
///
/// # Safety
/// `canvas` is a canvas of the Skia of this library, and `clip` has four numbers.
#[cfg(feature = "skia")]
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_canvas_render(canvas: *mut c_void, visual: FerroHandle, clip: *const f64, dpi_x: f64, dpi_y: f64) -> FerroStatus {
    use ferroui_skia::{CanvasSource, CreateInfo, DrawingContextImpl, RecordedLeases};
    let Some(visual) = object_of(visual).and_then(|object| object.cast::<Visual>()).filter(|_| !canvas.is_null() && !clip.is_null()) else {
        return FERRO_BAD_HANDLE;
    };
    // SAFETY: as the caller says; a canvas of `skia_safe` is one of Skia.
    let (canvas, &[x, y, width, height]) = unsafe { (&*canvas.cast::<skia_safe::Canvas>(), &*clip.cast::<[f64; 4]>()) };
    guarded(FERRO_INVALID_VALUE, || {
        let bounds = skia_safe::Rect::from_wh(width as f32, height as f32);
        let mut recorder = skia_safe::PictureRecorder::new();
        recorder.begin_recording(bounds, false);
        let picture = Rc::new(RefCell::new(None));
        let recorded = picture.clone();
        let mut drawing = DrawingContextImpl::new(
            CreateInfo {
                canvas: Some(CanvasSource::Recorder {
                    recorder,
                    on_finished: Box::new(move |picture| *recorded.borrow_mut() = picture),
                    leases: Some(Rc::new(RecordedLeases::new(bounds))),
                }),
                dpi: Vector::new(dpi_x, dpi_y),
                disable_subpixel_text_rendering: true,
                ..CreateInfo::default()
            },
            Vec::new(),
        );
        {
            let mut core = PlatformDrawingContext::borrowed(&mut drawing);
            let mut context = DrawingContext::new(&mut core);
            ImmediateRenderer::render_clipped(&mut context, &visual, Rect::new(x, y, width, height));
            context.dispose();
        }
        drawing.dispose();
        if let Some(picture) = picture.take() {
            canvas.draw_picture(picture, None, None);
        }
        FERRO_OK
    })
}

/// Returns the unified `FerroSkiaApiTable` pointer from the same Skia C++ build
/// linked into `libferroui_avalonia.so` (or null if built without `skia` feature).
#[no_mangle]
pub extern "C" fn ferro_avalonia_skia_api_table() -> *const c_void {
    let _leaf = crate::managed::leaf();
    #[cfg(feature = "skia")]
    {
        ferroui_skia_capi::ferro_skia_api_table().cast::<c_void>()
    }
    #[cfg(not(feature = "skia"))]
    {
        std::ptr::null()
    }
}
