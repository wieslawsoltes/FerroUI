pub use ferroui_rendering_contracts::media::imaging::WriteableBitmap;

use crate::media::imaging::{Bitmap, BitmapEncoderOptions, IBitmap};
use crate::media::{DrawingContext, IImage};
use crate::utilities::RefCounted;
use crate::{PixelSize, Rect, Size, Vector};
use std::any::Any;
use std::io::Write;

impl IImage for WriteableBitmap {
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

impl IBitmap for WriteableBitmap {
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
