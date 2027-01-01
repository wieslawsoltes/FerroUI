pub use ferroui_rendering_contracts::media::effects::{IEffect, IImmutableEffect, IMutableEffect};

use crate::media::effects::{
    BlurEffect, DropShadowDirectionEffect, DropShadowEffect, Effect, IBlurEffect, IDirectionDropShadowEffect,
    IDropShadowEffect, ImmutableCustomEffect,
};
use crate::media::ref_adapter::RefAdapter;
use crate::media::MediaObjectExt;
use crate::{FerroObject, ObjectType, Ref, Upcast};
use std::any::Any;
use std::rc::Rc;

impl MediaObjectExt for dyn IEffect {
    fn as_object(&self) -> Option<&FerroObject> {
        self.as_any().downcast_ref::<Effect>().map(|effect| effect.upcast())
    }
}

pub(crate) fn base_effect_adapter(effect: Ref<Effect>) -> Rc<dyn IEffect> {
    Rc::new(RefAdapter(effect))
}

pub(crate) fn blur_effect_adapter(effect: Ref<Effect>) -> Rc<dyn IEffect> {
    let blur = effect.downcast::<BlurEffect>().expect("blur_effect_adapter called on non-BlurEffect");
    Rc::new(RefAdapter(blur))
}

pub(crate) fn drop_shadow_effect_adapter(effect: Ref<Effect>) -> Rc<dyn IEffect> {
    let shadow = effect
        .downcast::<DropShadowEffect>()
        .expect("drop_shadow_effect_adapter called on non-DropShadowEffect");
    Rc::new(RefAdapter(shadow))
}

pub(crate) fn drop_shadow_direction_effect_adapter(effect: Ref<Effect>) -> Rc<dyn IEffect> {
    let shadow = effect
        .downcast::<DropShadowDirectionEffect>()
        .expect("drop_shadow_direction_effect_adapter called on non-DropShadowDirectionEffect");
    Rc::new(RefAdapter(shadow))
}

impl IEffect for RefAdapter<Effect> {
    fn as_any(&self) -> &dyn Any {
        &*self.0
    }

    fn as_mutable_effect(&self) -> Option<&dyn IMutableEffect> {
        if self.0.is_custom() { Some(self) } else { None }
    }

    fn to_custom_effect(&self) -> Option<ImmutableCustomEffect> {
        self.0.custom_snapshot()
    }

    fn reference_id(&self) -> *const () {
        RefAdapter::reference_id(self)
    }
}

impl IMutableEffect for RefAdapter<Effect> {
    fn to_immutable(&self) -> std::sync::Arc<dyn IImmutableEffect> {
        std::sync::Arc::new(
            self.0.custom_snapshot().expect("IMutableEffect::to_immutable called on non-custom Effect"),
        )
    }
}

impl IEffect for RefAdapter<BlurEffect> {
    fn as_any(&self) -> &dyn Any {
        Upcast::<Effect>::upcast(&*self.0)
    }

    fn as_blur_effect(&self) -> Option<&dyn IBlurEffect> {
        Some(self)
    }

    fn as_mutable_effect(&self) -> Option<&dyn IMutableEffect> {
        Some(self)
    }

    fn reference_id(&self) -> *const () {
        RefAdapter::reference_id(self)
    }
}

impl IMutableEffect for RefAdapter<BlurEffect> {
    fn to_immutable(&self) -> std::sync::Arc<dyn IImmutableEffect> {
        self.0.to_immutable()
    }
}

impl IEffect for RefAdapter<DropShadowEffect> {
    fn as_any(&self) -> &dyn Any {
        Upcast::<Effect>::upcast(&*self.0)
    }

    fn as_drop_shadow_effect(&self) -> Option<&dyn IDropShadowEffect> {
        Some(self)
    }

    fn as_mutable_effect(&self) -> Option<&dyn IMutableEffect> {
        Some(self)
    }

    fn reference_id(&self) -> *const () {
        RefAdapter::reference_id(self)
    }
}

impl IMutableEffect for RefAdapter<DropShadowEffect> {
    fn to_immutable(&self) -> std::sync::Arc<dyn IImmutableEffect> {
        self.0.to_immutable()
    }
}

impl IEffect for RefAdapter<DropShadowDirectionEffect> {
    fn as_any(&self) -> &dyn Any {
        Upcast::<Effect>::upcast(&*self.0)
    }

    fn as_drop_shadow_effect(&self) -> Option<&dyn IDropShadowEffect> {
        Some(self)
    }

    fn as_direction_drop_shadow_effect(&self) -> Option<&dyn IDirectionDropShadowEffect> {
        Some(self)
    }

    fn as_mutable_effect(&self) -> Option<&dyn IMutableEffect> {
        Some(self)
    }

    fn reference_id(&self) -> *const () {
        RefAdapter::reference_id(self)
    }
}

impl IMutableEffect for RefAdapter<DropShadowDirectionEffect> {
    fn to_immutable(&self) -> std::sync::Arc<dyn IImmutableEffect> {
        self.0.to_immutable()
    }
}

impl<T: ObjectType + Upcast<Effect>> From<Ref<T>> for Rc<dyn IEffect> {
    #[inline]
    fn from(value: Ref<T>) -> Self {
        let effect: Ref<Effect> = value.upcast();
        let make = effect.adapter;
        make(effect)
    }
}

impl<T: ObjectType + Upcast<Effect>> From<&Ref<T>> for Rc<dyn IEffect> {
    #[inline]
    fn from(value: &Ref<T>) -> Self {
        let effect: Ref<Effect> = value.clone().upcast();
        let make = effect.adapter;
        make(effect)
    }
}
