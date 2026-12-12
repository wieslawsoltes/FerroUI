//! The window (top level) of an element: what the areas that act on a window find from the element
//! a caller gives them (the services, the screens and windows, diagnostics).

use crate::error::{Error, Result};
use crate::{handles, FerroHandle, FERRO_INVALID_STATE, FERRO_TYPE_MISMATCH};
use ferroui_base::{Ref, Visual};
use ferroui_controls::TopLevel;

/// The top level (the window) `element` is in.
pub(crate) fn top_level_of(element: FerroHandle) -> Result<Ref<TopLevel>> {
    let object = handles::get(element)?;
    let visual = object
        .cast::<Visual>()
        .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not a visual", object.get_type().name())))?;
    TopLevel::get_top_level(Some(&*visual))
        .ok_or_else(|| Error::new(FERRO_INVALID_STATE, "the element is not in a window: show it first"))
}
