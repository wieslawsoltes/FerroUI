//! The options of [`BitmapImage`](super::BitmapImage): WinUI's `DecodePixelType` and
//! `BitmapCreateOptions`.

use bitflags::bitflags;

/// How [`BitmapImage::decode_pixel_width`](super::BitmapImage::decode_pixel_width) and
/// [`decode_pixel_height`](super::BitmapImage::decode_pixel_height) are read (WinUI's
/// `DecodePixelType`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum DecodePixelType {
    /// The values are device pixels.
    #[default]
    Physical = 0,
    /// The values are device-independent pixels: they are multiplied by the render scaling of
    /// the `Image` that shows the bitmap.
    Logical = 1,
}

bitflags! {
    /// The options of the creation of a [`BitmapImage`](super::BitmapImage) (WinUI's
    /// `BitmapCreateOptions`).
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct BitmapCreateOptions: i32 {
        /// The image is not taken from, nor added to, the shared cache of decoded images.
        const IGNORE_IMAGE_CACHE = 8;
    }
}

impl BitmapCreateOptions {
    /// No option.
    pub const NONE: BitmapCreateOptions = BitmapCreateOptions::empty();
}

crate::ferro_markup_enum!(DecodePixelType { Physical, Logical }, { namespace: "FerroUI.Media.Imaging" });

crate::ferro_markup_enum!(flags BitmapCreateOptions {
    None = BitmapCreateOptions::NONE,
    IgnoreImageCache = BitmapCreateOptions::IGNORE_IMAGE_CACHE,
}, { namespace: "FerroUI.Media.Imaging" });
