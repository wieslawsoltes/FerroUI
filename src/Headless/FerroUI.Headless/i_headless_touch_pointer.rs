//! Port of `IHeadlessTouchPointer.cs`.

use ferroui_platform_core::IDisposable;
use std::any::Any;

/// Represents an active touch contact simulated on a headless window/toplevel.
///
/// Disposing the touch pointer cancels the contact if it hasn't been
/// released yet.
///
/// Disposing the touch pointer cancels the contact if it hasn't been
/// released with `touch_end` yet.
///
/// Not client implementable: the extensions only accept the touch pointers
/// they created.
pub trait IHeadlessTouchPointer: IDisposable {
    /// The touch pointer as its concrete type.
    fn as_any(&self) -> &dyn Any;
}
