pub use ferroui_rendering_contracts::media::effects::ImmutableCustomEffect;

use crate::ObjectType;

/// A mutable effect class whose values freeze into a custom effect: a class
/// deriving from [`Effect`](super::Effect) that constructs its base with
/// [`Effect::construct_custom`](super::Effect::construct_custom). Its handle
/// converts to `Rc<dyn IEffect>` as the built-in effect classes do; the
/// compositor sends its snapshot to the render thread and takes a new one
/// when the effect raises `invalidated`.
pub trait CustomEffectClass: ObjectType {
    /// The snapshot of the current values.
    fn to_custom_effect(&self) -> ImmutableCustomEffect;
}
