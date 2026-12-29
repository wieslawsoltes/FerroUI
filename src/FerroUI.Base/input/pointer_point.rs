use super::IPointer;
use crate::Point;
use std::rc::Rc;

pub use ferroui_windowing_contracts::input::PointerPointProperties;

/// Provides basic properties for the input pointer associated with a single
/// mouse, pen/stylus, or touch contact.
#[derive(Clone)]
pub struct PointerPoint {
    /// The pointer associated with this point.
    pub pointer: Rc<dyn IPointer>,
    /// Extended information about the input pointer.
    pub properties: PointerPointProperties,
    /// The location of the pointer input in client coordinates.
    pub position: Point,
}

impl PointerPoint {
    /// Creates a pointer point.
    pub fn new(pointer: Rc<dyn IPointer>, position: Point, properties: PointerPointProperties) -> Self {
        Self { pointer, properties, position }
    }
}

impl PartialEq for PointerPoint {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(Rc::as_ptr(&self.pointer), Rc::as_ptr(&other.pointer))
            && self.properties == other.properties
            && self.position == other.position
    }
}
