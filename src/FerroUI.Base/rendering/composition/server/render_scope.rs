//! What the render walk tells the brushes it paints: the visual that paints
//! them and the root of the render, which a backdrop brush draws again up to
//! that visual, and the XAML lights a brush is targeted by
//! (winui-materials.md, the backdrop).

use super::ServerCompositionVisual;
use crate::platform::{IDrawingContextImpl, LtrbRect};
use crate::{Matrix, Rect, Vector};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// How deep a backdrop may be drawn inside another backdrop: a backdrop of
/// a deeper level is empty.
pub const MAX_BACKDROP_DEPTH: usize = 2;

/// A render of a subtree that is in progress: its root and how it was
/// begun, which a backdrop render repeats.
#[derive(Clone)]
pub(crate) struct RenderRoot {
    pub(crate) visual: Rc<ServerCompositionVisual>,
    /// The transform of the canvas when the render began.
    pub(crate) transform: Matrix,
    /// The clip of the render, in device pixels.
    pub(crate) clip: LtrbRect,
    /// Origin of this target in the original render's device coordinates.
    pub(crate) device_origin: Vector,
    pub(crate) skip_root_visual_transform: bool,
    pub(crate) rendering_to_bitmap_cache: bool,
}

crate::ferro_thread_local! {
    /// The renders in progress on this (render) thread, innermost last.
    static RENDER_ROOTS: RefCell<Vec<RenderRoot>> = const { RefCell::new(Vec::new()) };
    /// The visual whose own content is being drawn, or null: that of a handle [`with_painting_visual`] has borrowed.
    static PAINTING_VISUAL: Cell<*const ServerCompositionVisual> = const { Cell::new(std::ptr::null()) };
    /// The ids of the XAML lights that target the XAML brush being painted,
    /// innermost last.
    static BRUSH_LIGHT_IDS: RefCell<Vec<Arc<[String]>>> = const { RefCell::new(Vec::new()) };
    /// How many backdrops are being drawn inside each other.
    static BACKDROP_DEPTH: Cell<usize> = const { Cell::new(0) };
    /// The backdrops drawn since the last call of `take_backdrop_regions`:
    /// the visual that painted each and the area it covers, in device
    /// pixels.
    static BACKDROP_REGIONS: RefCell<Vec<(Weak<ServerCompositionVisual>, LtrbRect)>> = const { RefCell::new(Vec::new()) };
    /// How often something was drawn that shows or replaces what is behind it (`note_shows_what_is_behind`).
    static SHOWN_FROM_BEHIND: Cell<u64> = const { Cell::new(0) };
    /// Local-space subtree bounds hint for the visual whose projective
    /// (`contains_perspective()`) transform is currently being set on the canvas.
    static PERSPECTIVE_BOUNDS_HINTS: RefCell<Vec<Rect>> = const { RefCell::new(Vec::new()) };
}

/// Runs `f` with `root` as the innermost render.
pub(crate) fn with_render_root<R>(root: RenderRoot, f: impl FnOnce() -> R) -> R {
    RENDER_ROOTS.with(|roots| roots.borrow_mut().push(root));
    let result = f();
    RENDER_ROOTS.with(|roots| roots.borrow_mut().pop());
    result
}

/// Rebase backdrop replay into a bounded temporary target. Its dependencies
/// must still be recorded in the original target's device coordinates.
pub(crate) fn with_canvas_origin<R>(origin: Vector, f: impl FnOnce() -> R) -> R {
    let root = RENDER_ROOTS.with(|roots| roots.borrow().last().cloned());
    let Some(mut root) = root else { return f() };
    root.transform = root.transform * Matrix::create_translation(-origin.x, -origin.y);
    root.clip = LtrbRect::new(root.clip.left - origin.x, root.clip.top - origin.y,
        root.clip.right - origin.x, root.clip.bottom - origin.y);
    root.device_origin += origin;
    with_render_root(root, f)
}

/// Runs `f` while the own content of `visual` is drawn. The walk says so of every visual it draws, and only a brush that
/// shows what is behind it, or is lit, asks which one it is: that makes the handle ([`painting_visual`]).
pub(crate) fn with_painting_visual<R>(visual: &Rc<ServerCompositionVisual>, f: impl FnOnce() -> R) -> R {
    /// The visual that is drawn around this one, and again when `f` ends, by a panic too.
    struct Around(*const ServerCompositionVisual);

    impl Drop for Around {
        fn drop(&mut self) {
            PAINTING_VISUAL.with(|painting| painting.set(self.0));
        }
    }

    let _around = Around(PAINTING_VISUAL.with(|painting| painting.replace(Rc::as_ptr(visual))));
    f()
}

/// The visual whose own content is being drawn.
pub fn painting_visual() -> Option<Rc<ServerCompositionVisual>> {
    let visual = PAINTING_VISUAL.try_with(Cell::get).ok()?;
    // SAFETY: what is not null points to the visual of a handle that `with_painting_visual` borrows for as long as it is
    // there, on this thread.
    unsafe { visual.as_ref() }?.weak().upgrade()
}

/// Runs `f` while a visual's local-space subtree bounds are advertised to backends
/// setting a projective (`contains_perspective()`) transform.
pub(crate) fn with_perspective_bounds_hint<R>(bounds: Rect, f: impl FnOnce() -> R) -> R {
    PERSPECTIVE_BOUNDS_HINTS.with(|hints| hints.borrow_mut().push(bounds));
    let result = f();
    PERSPECTIVE_BOUNDS_HINTS.with(|hints| hints.borrow_mut().pop());
    result
}

/// Local-space subtree bounds of the visual whose projective transform is currently
/// being applied via `IDrawingContextImpl::set_transform`, if available.
pub fn perspective_bounds_hint() -> Option<Rect> {
    PERSPECTIVE_BOUNDS_HINTS.try_with(|hints| hints.borrow().last().copied()).ok().flatten()
}

/// Runs `f` while a XAML brush targeted by the lights `ids` is painted.
pub(crate) fn with_brush_light_ids<R>(ids: Arc<[String]>, f: impl FnOnce() -> R) -> R {
    BRUSH_LIGHT_IDS.with(|stack| stack.borrow_mut().push(ids));
    let result = f();
    BRUSH_LIGHT_IDS.with(|stack| stack.borrow_mut().pop());
    result
}

/// The ids of the XAML lights that target the XAML brush being painted
/// (empty outside a XAML brush).
pub fn brush_light_ids() -> Arc<[String]> {
    BRUSH_LIGHT_IDS
        .try_with(|stack| stack.borrow().last().cloned())
        .ok()
        .flatten()
        .unwrap_or_else(|| Arc::from(Vec::<String>::new()))
}

/// Says that what is being drawn shows what is behind it, or takes it away: another picture wherever something else is behind,
/// and none in a surface of its own, where nothing is. Everything that draws so says it here, before it looks at what there is
/// to draw, so that whoever wants to keep a drawing has one thing to ask ([`shown_from_behind`]) and no list of brushes.
pub(crate) fn note_shows_what_is_behind() {
    SHOWN_FROM_BEHIND.with(|shown| shown.set(shown.get().wrapping_add(1)));
}

/// How often [`note_shows_what_is_behind`] was called on this thread: a drawing after which this is the same number shows
/// nothing but itself.
pub(crate) fn shown_from_behind() -> u64 {
    SHOWN_FROM_BEHIND.with(Cell::get)
}

/// Whether `ancestor` is `visual` or one of its ancestors.
pub(crate) fn is_self_or_ancestor(ancestor: &ServerCompositionVisual, visual: &Rc<ServerCompositionVisual>) -> bool {
    let mut current = Some(visual.clone());
    let mut depth = 0;
    while let Some(candidate) = current {
        if std::ptr::eq(&*candidate, ancestor) {
            return true;
        }
        depth += 1;
        if depth > 1024 {
            return false;
        }
        current = candidate.parent();
    }
    false
}

/// The device rectangle (the axis-aligned bounds) of `rect` under
/// `transform`.
fn device_rect(rect: Rect, transform: Matrix) -> LtrbRect {
    let corners = [
        transform.transform(rect.top_left()),
        transform.transform(rect.top_right()),
        transform.transform(rect.bottom_left()),
        transform.transform(rect.bottom_right()),
    ];
    let (mut left, mut top, mut right, mut bottom) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for corner in corners {
        left = left.min(corner.x);
        top = top.min(corner.y);
        right = right.max(corner.x);
        bottom = bottom.max(corner.y);
    }
    LtrbRect::new(left.floor(), top.floor(), right.ceil(), bottom.ceil())
}

/// Draws the backdrop of the visual being painted into `rect` (in the
/// coordinates of `canvas`): the tree of the innermost render, from its
/// root, with the transform the render began with, cut to `rect`, up to
/// (and without) the visual. Returns whether anything was drawn.
///
/// Nothing is drawn outside a render, for a visual that is not in the tree
/// of the render, or deeper than [`MAX_BACKDROP_DEPTH`] backdrops.
pub fn draw_backdrop(canvas: &mut dyn IDrawingContextImpl, rect: Rect) -> bool {
    note_shows_what_is_behind();
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return false;
    }
    let depth = BACKDROP_DEPTH.with(Cell::get);
    if depth >= MAX_BACKDROP_DEPTH {
        return false;
    }
    let Some(visual) = painting_visual() else { return false };
    let Some(root) = RENDER_ROOTS.with(|roots| roots.borrow().last().cloned()) else { return false };
    if !is_self_or_ancestor(&root.visual, &visual) || Rc::ptr_eq(&root.visual, &visual) {
        return false;
    }

    let saved = canvas.transform();
    let device = device_rect(rect, saved);
    BACKDROP_REGIONS.with(|regions| {
        let mut regions = regions.borrow_mut();
        regions.retain(|(existing, _)| existing.upgrade().is_some_and(|existing| !Rc::ptr_eq(&existing, &visual)));
        let origin = root.device_origin;
        regions.push((Rc::downgrade(&visual), LtrbRect::new(device.left + origin.x, device.top + origin.y,
            device.right + origin.x, device.bottom + origin.y)));
    });

    canvas.push_clip(rect);
    canvas.set_transform(root.transform);
    BACKDROP_DEPTH.with(|value| value.set(depth + 1));
    let clip = root.clip.intersect_or_empty(device);
    root.visual.render_up_to(
        canvas,
        clip,
        &visual,
        root.skip_root_visual_transform,
        root.rendering_to_bitmap_cache,
        root.device_origin,
    );
    BACKDROP_DEPTH.with(|value| value.set(depth));
    canvas.set_transform(saved);
    canvas.pop_clip();
    true
}

/// Takes the backdrops drawn since the last call: the visual that painted
/// each and its area in device pixels. A visual that painted several times
/// keeps its last area.
pub(crate) fn take_backdrop_regions() -> Vec<(Weak<ServerCompositionVisual>, LtrbRect)> {
    BACKDROP_REGIONS.try_with(|regions| std::mem::take(&mut *regions.borrow_mut())).unwrap_or_default()
}
