//! What the text menu (`TextMenu`, #1792) and the menus of the platform (`PlatformMenu`, #1857)
//! share: the menu service of the top level of an element, and anchors in the coordinates of
//! that top level.

use crate::{Control, TopLevel};
use ferroui_base::input::ContextRequestedEventArgs;
use ferroui_base::platform::IOptionalFeatureProvider;
use ferroui_base::{Rect, Visual};
use std::rc::Rc;

/// The service `T` of the platform implementation of the top level of `visual`, if it has one.
pub(crate) fn top_level_feature<T: ?Sized + 'static>(visual: &Visual) -> Option<Rc<T>> {
    let top_level = TopLevel::get_top_level(Some(visual))?;
    let platform = top_level.platform_impl()?;
    let provider: &dyn IOptionalFeatureProvider = &*platform;
    provider.try_get::<T>()
}

/// `rect` of `visual` in device-independent pixels of its top level.
pub(crate) fn to_top_level(visual: &Visual, rect: Rect) -> Option<Rect> {
    let top_level = TopLevel::get_top_level(Some(visual))?;
    let transform = visual.transform_to_visual(&top_level)?;
    Some(rect.transform_to_aabb(transform))
}

/// Where a menu for a context request on `control` opens, in its coordinates: at the pointer, at
/// the placement the control gave, or at `fallback` (the caret, the selection, the bounds) for
/// the keyboard.
pub(crate) fn context_request_anchor(control: &Control, e: &ContextRequestedEventArgs, fallback: Rect) -> Rect {
    match e.try_get_position(Some(control)) {
        Some(point) => Rect::new(point.x, point.y, 0.0, 0.0),
        None => e.try_get_placement_rect(control).unwrap_or(fallback),
    }
}
