pub use ferroui_rendering_contracts::media::effects::{
    IDirectionDropShadowEffect, IDropShadowEffect, ImmutableDropShadowDirectionEffect, ImmutableDropShadowEffect,
};

use crate::media::effects::{DropShadowDirectionEffect, DropShadowEffect, DropShadowEffectBase};
use crate::media::ref_adapter::RefAdapter;
use crate::media::Color;
use crate::Upcast;

impl IDropShadowEffect for RefAdapter<DropShadowEffect> {
    #[inline]
    fn offset_x(&self) -> f64 {
        self.0.offset_x()
    }

    #[inline]
    fn offset_y(&self) -> f64 {
        self.0.offset_y()
    }

    #[inline]
    fn blur_radius(&self) -> f64 {
        Upcast::<DropShadowEffectBase>::upcast(&*self.0).blur_radius()
    }

    #[inline]
    fn color(&self) -> Color {
        Upcast::<DropShadowEffectBase>::upcast(&*self.0).color()
    }

    #[inline]
    fn opacity(&self) -> f64 {
        Upcast::<DropShadowEffectBase>::upcast(&*self.0).opacity()
    }
}

impl IDropShadowEffect for RefAdapter<DropShadowDirectionEffect> {
    #[inline]
    fn offset_x(&self) -> f64 {
        self.0.offset_x()
    }

    #[inline]
    fn offset_y(&self) -> f64 {
        self.0.offset_y()
    }

    #[inline]
    fn blur_radius(&self) -> f64 {
        Upcast::<DropShadowEffectBase>::upcast(&*self.0).blur_radius()
    }

    #[inline]
    fn color(&self) -> Color {
        Upcast::<DropShadowEffectBase>::upcast(&*self.0).color()
    }

    #[inline]
    fn opacity(&self) -> f64 {
        Upcast::<DropShadowEffectBase>::upcast(&*self.0).opacity()
    }
}

impl IDirectionDropShadowEffect for RefAdapter<DropShadowDirectionEffect> {
    #[inline]
    fn direction(&self) -> f64 {
        self.0.direction()
    }

    #[inline]
    fn shadow_depth(&self) -> f64 {
        self.0.shadow_depth()
    }
}
