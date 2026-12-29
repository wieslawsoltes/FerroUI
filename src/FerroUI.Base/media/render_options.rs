pub use ferroui_rendering_contracts::media::{IRenderOptionsHost, RenderOptions};

use crate::{ObjectType, Ref, Upcast, Visual};

impl IRenderOptionsHost for Visual {
    #[inline]
    fn render_options(&self) -> RenderOptions {
        Visual::render_options(self)
    }

    #[inline]
    fn set_render_options(&self, value: RenderOptions) {
        Visual::set_render_options(self, value)
    }
}

impl<T: ObjectType + Upcast<Visual>> IRenderOptionsHost for Ref<T> {
    #[inline]
    fn render_options(&self) -> RenderOptions {
        Upcast::<Visual>::upcast(&**self).render_options()
    }

    #[inline]
    fn set_render_options(&self, value: RenderOptions) {
        Upcast::<Visual>::upcast(&**self).set_render_options(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::imaging::{BitmapBlendingMode, BitmapInterpolationMode};
    use crate::media::{EdgeMode, TextRenderingMode};

    #[test]
    fn visual_accessors_update_one_option_each() {
        let visual = Visual::new();
        assert_eq!(BitmapInterpolationMode::Unspecified, RenderOptions::get_bitmap_interpolation_mode(&visual));

        RenderOptions::set_bitmap_interpolation_mode(&visual, BitmapInterpolationMode::LowQuality);
        RenderOptions::set_edge_mode(&visual, EdgeMode::Aliased);
        RenderOptions::set_bitmap_blending_mode(&visual, BitmapBlendingMode::Multiply);
        RenderOptions::set_text_rendering_mode(&visual, TextRenderingMode::Antialias);
        RenderOptions::set_requires_full_opacity_handling(&visual, Some(true));

        assert_eq!(BitmapInterpolationMode::LowQuality, RenderOptions::get_bitmap_interpolation_mode(&visual));
        assert_eq!(EdgeMode::Aliased, RenderOptions::get_edge_mode(&visual));
        assert_eq!(BitmapBlendingMode::Multiply, RenderOptions::get_bitmap_blending_mode(&visual));
        assert_eq!(TextRenderingMode::Antialias, RenderOptions::get_text_rendering_mode(&visual));
        assert_eq!(Some(true), RenderOptions::get_requires_full_opacity_handling(&visual));
    }
}
