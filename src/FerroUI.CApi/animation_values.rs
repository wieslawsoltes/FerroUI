//! What the animation areas share (docs/c-abi.md, section 32): times in seconds and easings by
//! name. Compiled with any of the features `animations`, `transitions` and
//! `composition-animations`.

use crate::error::{Error, Result};
use crate::FERRO_INVALID_ARGUMENT;
use ferroui_base::animation::easings::Easing;
use std::ffi::c_char;

/// A time of `what` in seconds, from 0 to a day.
pub(crate) fn seconds(value: f64, what: &str) -> Result<f64> {
    if (0.0..86_400.0).contains(&value) {
        Ok(value)
    } else {
        Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{what} is a number of seconds from 0 to a day")))
    }
}

/// The easing of a name (`CubicEaseOut`, `LinearEasing`, any easing of the framework) or of the four
/// control points of a spline (`0.25,0.1,0.25,1`).
///
/// # Safety
/// `text` is a string as `ferro_set_str` documents.
pub(crate) unsafe fn easing(text: *const c_char, length: i64) -> Result<Option<Easing>> {
    if text.is_null() {
        return Ok(None);
    }
    // SAFETY: the caller passes a string as `ferro_set_str` documents.
    let text = unsafe { crate::strings::borrowed(text, length) }?.trim();
    if text.is_empty() {
        return Ok(None);
    }
    Easing::parse(text)
        .map(Some)
        .map_err(|error| Error::new(FERRO_INVALID_ARGUMENT, format!("{text} is not an easing: {error}")))
}
