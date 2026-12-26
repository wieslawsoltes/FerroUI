use crate::Rect;
use std::cell::RefCell;

crate::ferro_thread_local! {
    /// Local-space subtree bounds hint for the visual whose projective
    /// (`contains_perspective()`) transform is currently being set on the canvas.
    static PERSPECTIVE_BOUNDS_HINTS: RefCell<Vec<Rect>> = const { RefCell::new(Vec::new()) };
}

/// Runs `f` while a visual's local-space subtree bounds are advertised to backends
/// setting a projective (`contains_perspective()`) transform.
pub fn with_perspective_bounds_hint<R>(bounds: Rect, f: impl FnOnce() -> R) -> R {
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
