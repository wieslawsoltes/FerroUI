pub use ferroui_rendering_contracts::media::imaging::Bitmap;

use crate::media::effects::IEffectImageBitmap;
use crate::media::imaging::{BitmapEncoderOptions, IBitmap, RenderTargetBitmap};
use crate::media::{DrawingContext, IImage};
use crate::utilities::RefCounted;
use crate::{PixelSize, Rect, Size, Vector};
use std::any::Any;
use std::io::Write;

impl IImage for Bitmap {
    fn size(&self) -> Size {
        Bitmap::size(self)
    }

    fn draw(&self, context: &mut DrawingContext<'_>, source_rect: Rect, dest_rect: Rect) {
        context.draw_bitmap(self.platform_impl(), 1.0, source_rect, dest_rect);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_bitmap(&self) -> Option<&dyn IBitmap> {
        Some(self)
    }
}

impl IBitmap for Bitmap {
    fn dpi(&self) -> Vector {
        Bitmap::dpi(self)
    }

    fn pixel_size(&self) -> PixelSize {
        Bitmap::pixel_size(self)
    }

    fn platform_impl(&self) -> &RefCounted<crate::platform::SharedBitmapImpl> {
        Bitmap::platform_impl(self)
    }

    fn save(&self, stream: &mut dyn Write, options: &BitmapEncoderOptions) -> std::io::Result<()> {
        Bitmap::save(self, stream, options)
    }

    fn dispose(&self) {
        Bitmap::dispose(self)
    }
}

impl IEffectImageBitmap for dyn IBitmap {
    #[inline]
    fn effect_image_bitmap_ref(&self) -> &RefCounted<crate::platform::SharedBitmapImpl> {
        IBitmap::platform_impl(self)
    }
}

impl IEffectImageBitmap for RenderTargetBitmap {
    #[inline]
    fn effect_image_bitmap_ref(&self) -> &RefCounted<crate::platform::SharedBitmapImpl> {
        IBitmap::platform_impl(self)
    }
}
