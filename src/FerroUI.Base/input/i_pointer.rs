use super::InputElement;
use crate::Ref;
use std::any::Any;

pub use ferroui_windowing_contracts::input::PointerType;

/// Identifies a specific input pointer, e.g. a mouse, a touch contact or a
/// pen.
pub trait IPointer {
    /// The unique identifier of the pointer.
    fn id(&self) -> i32;

    /// Captures pointer input to the specified control.
    fn capture(&self, control: Option<&Ref<InputElement>>);

    /// The control that is currently capturing the pointer, if any.
    fn captured(&self) -> Option<Ref<InputElement>>;

    /// The type of the pointer.
    fn type_(&self) -> PointerType;

    /// Whether the pointer is the primary pointer of its type.
    fn is_primary(&self) -> bool;

    /// The pointer as [`Any`], for downcasting to the concrete pointer.
    fn as_any(&self) -> &dyn Any;
}
