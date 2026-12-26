pub use ferroui_rendering_contracts::media::effects::{
    IDirectionDropShadowEffect, IDropShadowEffect, ImmutableDropShadowDirectionEffect, ImmutableDropShadowEffect,
};

use crate::media::effects::{DropShadowDirectionEffect, DropShadowEffect, DropShadowEffectBase, Effect};
use crate::media::ref_adapter::RefAdapter;
use crate::media::Color;
use crate::{ObjectType, Upcast};

impl<T: ObjectType + Upcast<Effect>> IDropShadowEffect for RefAdapter<T> {
    fn offset_x(&self) -> f64 {
        match self.object().downcast_ref::<DropShadowEffect>() {
            Some(shadow) => shadow.offset_x(),
            None => self.class::<DropShadowDirectionEffect>().offset_x(),
        }
    }

    fn offset_y(&self) -> f64 {
        match self.object().downcast_ref::<DropShadowEffect>() {
            Some(shadow) => shadow.offset_y(),
            None => self.class::<DropShadowDirectionEffect>().offset_y(),
        }
    }

    #[inline]
    fn blur_radius(&self) -> f64 {
        self.class::<DropShadowEffectBase>().blur_radius()
    }

    #[inline]
    fn color(&self) -> Color {
        self.class::<DropShadowEffectBase>().color()
    }

    #[inline]
    fn opacity(&self) -> f64 {
        self.class::<DropShadowEffectBase>().opacity()
    }
}

impl<T: ObjectType + Upcast<Effect>> IDirectionDropShadowEffect for RefAdapter<T> {
    #[inline]
    fn direction(&self) -> f64 {
        self.class::<DropShadowDirectionEffect>().direction()
    }

    #[inline]
    fn shadow_depth(&self) -> f64 {
        self.class::<DropShadowDirectionEffect>().shadow_depth()
    }
}
