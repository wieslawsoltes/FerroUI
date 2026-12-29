//! Pure bitmap encoder options shared by `IBitmapImpl` and rendering backends.

mod bitmap_encoder_options;
mod jpeg_bitmap_encoder_options;
mod png_bitmap_encoder_options;

pub use bitmap_encoder_options::BitmapEncoderOptions;
pub use jpeg_bitmap_encoder_options::JpegBitmapEncoderOptions;
pub use png_bitmap_encoder_options::{CompressionLevel, PngBitmapEncoderOptions};
