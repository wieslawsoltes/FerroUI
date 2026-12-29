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

impl<T: ObjectType + Upcast<Effect>> IEffect for RefAdapter<T> {
    fn as_any(&self) -> &dyn Any {
        Upcast::<Effect>::upcast(&*self.0)
    }

    fn as_blur_effect(&self) -> Option<&dyn IBlurEffect> {
        if self.object().is::<BlurEffect>() { Some(self) } else { None }
    }

    fn as_drop_shadow_effect(&self) -> Option<&dyn IDropShadowEffect> {
        if self.object().is::<DropShadowEffect>() || self.object().is::<DropShadowDirectionEffect>() {
            Some(self)
        } else {
            None
        }
    }

    fn as_direction_drop_shadow_effect(&self) -> Option<&dyn IDirectionDropShadowEffect> {
        if self.object().is::<DropShadowDirectionEffect>() { Some(self) } else { None }
    }

    fn as_mutable_effect(&self) -> Option<&dyn IMutableEffect> {
        if self.object().is::<BlurEffect>()
            || self.object().is::<DropShadowEffect>()
            || self.object().is::<DropShadowDirectionEffect>()
            || Upcast::<Effect>::upcast(&*self.0).is_custom()
        {
            Some(self)
        } else {
            None
        }
    }

    fn to_custom_effect(&self) -> Option<ImmutableCustomEffect> {
        Upcast::<Effect>::upcast(&*self.0).custom_snapshot()
    }

    fn reference_id(&self) -> *const () {
        RefAdapter::reference_id(self)
    }
}

impl<T: ObjectType + Upcast<Effect>> IMutableEffect for RefAdapter<T> {
    fn to_immutable(&self) -> std::sync::Arc<dyn IImmutableEffect> {
        let object = self.object();
        if let Some(blur) = object.downcast_ref::<BlurEffect>() {
            blur.to_immutable()
        } else if let Some(shadow) = object.downcast_ref::<DropShadowEffect>() {
            shadow.to_immutable()
        } else if let Some(custom) = Upcast::<Effect>::upcast(&*self.0).custom_snapshot() {
            std::sync::Arc::new(custom)
        } else {
            self.class::<DropShadowDirectionEffect>().to_immutable()
        }
    }
}

impl<T: ObjectType + Upcast<Effect>> From<Ref<T>> for Rc<dyn IEffect> {
    #[inline]
    fn from(value: Ref<T>) -> Self {
        Rc::new(RefAdapter(value))
    }
}

impl<T: ObjectType + Upcast<Effect>> From<&Ref<T>> for Rc<dyn IEffect> {
    #[inline]
    fn from(value: &Ref<T>) -> Self {
        Rc::new(RefAdapter(value.clone()))
    }
}
