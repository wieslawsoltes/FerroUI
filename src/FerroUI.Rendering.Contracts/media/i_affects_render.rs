use ferroui_system::IDisposable;
use std::rc::Rc;

/// Signals that a change of the object requires everything drawn with it to
/// be redrawn.
///
/// Implemented by the mutable media classes: brushes, pens, geometries,
/// transforms, effects and the images that can change.
pub trait IAffectsRender {
    /// Subscribes to invalidation of the object. Disposing the returned
    /// handle unsubscribes.
    fn invalidated(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable>;
}
