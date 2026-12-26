use crate::media::effects::{
    IBlurEffect, IDirectionDropShadowEffect, IDropShadowEffect, ImmutableCustomEffect,
};
use std::any::Any;
use std::rc::Rc;

/// A bitmap effect.
///
/// Implemented by the immutable effect types and, in `ferroui-base`, through
/// an adapter by every class deriving from `Effect`. The `as_*` members replace
/// interface casts (`effect as IBlurEffect`).
pub trait IEffect: 'static {
    /// The implementing value, for downcasts to concrete effect types.
    fn as_any(&self) -> &dyn Any;

    /// The effect viewed as [`IBlurEffect`], when it is one.
    fn as_blur_effect(&self) -> Option<&dyn IBlurEffect> {
        None
    }

    /// The effect viewed as [`IDropShadowEffect`], when it is one.
    fn as_drop_shadow_effect(&self) -> Option<&dyn IDropShadowEffect> {
        None
    }

    /// The effect viewed as [`IDirectionDropShadowEffect`], when it is one.
    fn as_direction_drop_shadow_effect(&self) -> Option<&dyn IDirectionDropShadowEffect> {
        None
    }

    /// The effect viewed as [`IMutableEffect`], when it is one.
    fn as_mutable_effect(&self) -> Option<&dyn IMutableEffect> {
        None
    }

    /// The effect as the snapshot of a custom effect, when it is one (#455,
    /// not from upstream).
    fn as_custom_effect(&self) -> Option<&ImmutableCustomEffect> {
        None
    }

    /// The snapshot of the effect as a custom effect, when it is either an
    /// [`ImmutableCustomEffect`] or a mutable custom effect class.
    fn to_custom_effect(&self) -> Option<ImmutableCustomEffect> {
        self.as_custom_effect().cloned()
    }

    /// The effect viewed as [`IImmutableEffect`], when it is one.
    fn as_immutable_effect(&self) -> Option<&dyn IImmutableEffect> {
        None
    }

    /// The effect as an [`IImmutableEffect`] handle, when it is immutable: a
    /// copy in a handle that can be shared with the render thread (immutable
    /// effects are values and compare structurally).
    fn into_immutable_effect(self: Rc<Self>) -> Option<std::sync::Arc<dyn IImmutableEffect>> {
        None
    }

    /// The identity of the effect, used for reference equality.
    #[doc(hidden)]
    fn reference_id(&self) -> *const () {
        self as *const Self as *const ()
    }
}

/// Effects compare by reference; structural comparison of immutable effects
/// is [`IImmutableEffect::equals`].
impl PartialEq for dyn IEffect {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.reference_id() == other.reference_id()
    }
}

impl std::fmt::Debug for dyn IEffect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(blur) = self.as_blur_effect() {
            write!(f, "IEffect(blur({}))", blur.radius())
        } else if let Some(shadow) = self.as_drop_shadow_effect() {
            write!(
                f,
                "IEffect(drop-shadow({} {} {} {}))",
                shadow.offset_x(),
                shadow.offset_y(),
                shadow.blur_radius(),
                shadow.color()
            )
        } else if let Some(custom) = self.as_custom_effect() {
            write!(f, "IEffect({custom})")
        } else {
            f.write_str("IEffect")
        }
    }
}

/// A mutable effect which can return an immutable clone of itself.
pub trait IMutableEffect: IEffect {
    /// Creates an immutable clone of the effect.
    fn to_immutable(&self) -> std::sync::Arc<dyn IImmutableEffect>;
}

/// An immutable effect, which compares structurally.
pub trait IImmutableEffect: IEffect + Send + Sync {
    /// Whether the effect has the same parameters as `other`.
    fn equals(&self, other: Option<&dyn IEffect>) -> bool;
}
