//! Extensible image format decoders: [`IImageFormatDecoder`], [`ImageDecoderRegistry`],
//! [`RasterImageDecoder`] (decode-time downsampling), and optional [`SvgImageDecoder`] (`svg` feature).

use crate::handle::DecodedImageResult;
use crate::probe::ImageFormatProbe;
use crate::types::ImageLoadError;
use ferroui_base::media::imaging::{Bitmap, BitmapInterpolationMode};
use ferroui_base::media::IImage;
use ferroui_system::threading::CancellationToken;
use std::rc::Rc;

/// Context passed to an [`IImageFormatDecoder::decode`] invocation.
pub struct ImageDecodeContext<'a> {
    /// Raw encoded payload bytes.
    pub bytes: &'a [u8],
    /// Format probe constructed from the payload and metadata.
    pub probe: &'a ImageFormatProbe<'a>,
    /// Target maximum decode width in physical pixels (`0` if unconstrained).
    pub target_width: i32,
    /// Target maximum decode height in physical pixels (`0` if unconstrained).
    pub target_height: i32,
    /// Cancellation token checked before and after decoding.
    pub cancellation_token: &'a CancellationToken,
}

/// Extensible format decoder registered in [`ImageDecoderRegistry`].
pub trait IImageFormatDecoder {
    /// Canonical identifier of this decoder (e.g. `"raster"`, `"svg"`).
    fn format_id(&self) -> &str;

    /// Resolution priority: higher priority decoders are tried first (e.g. SVG = 200, raster = 0).
    fn priority(&self) -> i32;

    /// Returns `true` if this decoder can decode the probed image format.
    fn can_decode(&self, probe: &ImageFormatProbe<'_>) -> bool;

    /// Decodes the bytes in `context` into a FerroUI [`IImage`] wrapped in [`DecodedImageResult`].
    fn decode(&self, context: &ImageDecodeContext<'_>) -> Result<DecodedImageResult, ImageLoadError>;
}

/// Priority-ordered registry of [`IImageFormatDecoder`] implementations.
#[derive(Default)]
pub struct ImageDecoderRegistry {
    decoders: Vec<Rc<dyn IImageFormatDecoder>>,
}

impl ImageDecoderRegistry {
    /// Creates an empty decoder registry.
    pub fn new() -> Self {
        Self { decoders: Vec::new() }
    }

    /// Registers a decoder, maintaining descending [`IImageFormatDecoder::priority`] order.
    pub fn register(&mut self, decoder: Rc<dyn IImageFormatDecoder>) {
        self.decoders.push(decoder);
        self.decoders.sort_by(|a, b| b.priority().cmp(&a.priority()));
    }

    /// Resolves the highest-priority decoder that accepts `probe`.
    pub fn resolve(&self, probe: &ImageFormatProbe<'_>) -> Option<Rc<dyn IImageFormatDecoder>> {
        self.decoders
            .iter()
            .find(|decoder| decoder.can_decode(probe))
            .cloned()
    }

    /// Returns the number of registered decoders.
    pub fn len(&self) -> usize {
        self.decoders.len()
    }

    /// Returns `true` if no decoders are registered.
    pub fn is_empty(&self) -> bool {
        self.decoders.is_empty()
    }
}

/// Built-in raster decoder supporting PNG, JPEG, WebP, GIF, BMP, and ICO via FerroUI's active
/// rendering backend, using decode-time downsampling (`Bitmap::decode_to_width` / `decode_to_height`)
/// to avoid allocating full-resolution bitmaps for thumbnails.
pub struct RasterImageDecoder {
    interpolation: BitmapInterpolationMode,
}

impl Default for RasterImageDecoder {
    fn default() -> Self {
        Self::new(BitmapInterpolationMode::HighQuality)
    }
}

impl RasterImageDecoder {
    /// Creates a raster decoder using `interpolation` when downsampling at decode time.
    pub fn new(interpolation: BitmapInterpolationMode) -> Self {
        Self { interpolation }
    }
}

impl IImageFormatDecoder for RasterImageDecoder {
    fn format_id(&self) -> &str {
        "raster"
    }

    fn priority(&self) -> i32 {
        0
    }

    fn can_decode(&self, probe: &ImageFormatProbe<'_>) -> bool {
        // Explicitly reject SVG so missing SVG feature fails clearly instead of an opaque codec error.
        if probe.is_svg() {
            return false;
        }
        probe.is_webp()
            || probe.is_png()
            || probe.is_jpeg()
            || probe.is_gif()
            || probe.is_bmp()
            || probe.is_ico()
            || !probe.header().is_empty()
    }

    fn decode(&self, context: &ImageDecodeContext<'_>) -> Result<DecodedImageResult, ImageLoadError> {
        if context.cancellation_token.is_cancelled() {
            return Err(ImageLoadError::Canceled);
        }
        let mut cursor = context.bytes;
        let bitmap = match select_raster_decode_mode(
            crate::probe::probe_raster_dimensions(context.bytes),
            context.target_width,
            context.target_height,
        ) {
            RasterDecodeMode::Full => Bitmap::from_stream(&mut cursor),
            RasterDecodeMode::ToWidth(w) => Bitmap::decode_to_width(&mut cursor, w, self.interpolation),
            RasterDecodeMode::ToHeight(h) => Bitmap::decode_to_height(&mut cursor, h, self.interpolation),
        }
        .map_err(|e| ImageLoadError::Decode(e.to_string()))?;

        if context.cancellation_token.is_cancelled() {
            bitmap.dispose();
            return Err(ImageLoadError::Canceled);
        }

        let pixels = bitmap.pixel_size();
        let estimated_bytes = (u64::from(pixels.width.max(0) as u32)
            .saturating_mul(u64::from(pixels.height.max(0) as u32))
            .saturating_mul(4))
            .max(1024);
        let format_id = context.probe.detect_known_format_id().unwrap_or(self.format_id());
        let image: Rc<dyn IImage> = Rc::new(bitmap);
        Ok(DecodedImageResult::new(image, pixels, estimated_bytes, format_id))
    }
}

/// Chosen decode-time downsampling strategy for [`RasterImageDecoder`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RasterDecodeMode {
    Full,
    ToWidth(i32),
    ToHeight(i32),
}

/// Picks the tightest non-upscaling decode mode given optional intrinsic dimensions and target bounds.
pub(crate) fn select_raster_decode_mode(
    intrinsic: Option<(i32, i32)>,
    target_width: i32,
    target_height: i32,
) -> RasterDecodeMode {
    let tw = target_width.max(0);
    let th = target_height.max(0);
    if tw == 0 && th == 0 {
        return RasterDecodeMode::Full;
    }
    if let Some((iw, ih)) = intrinsic.filter(|&(w, h)| w > 0 && h > 0) {
        let fits_w = tw == 0 || iw <= tw;
        let fits_h = th == 0 || ih <= th;
        if fits_w && fits_h {
            return RasterDecodeMode::Full;
        }
        if tw > 0 && th > 0 {
            let lhs = i64::from(iw) * i64::from(th);
            let rhs = i64::from(ih) * i64::from(tw);
            return if lhs >= rhs {
                RasterDecodeMode::ToWidth(tw)
            } else {
                RasterDecodeMode::ToHeight(th)
            };
        }
    }
    if tw > 0 {
        RasterDecodeMode::ToWidth(tw)
    } else {
        RasterDecodeMode::ToHeight(th)
    }
}

/// Optional vector SVG decoder backed by `ferroui-svg` (`svg` feature).
///
/// Decodes untrusted SVG documents under [`ferroui_svg::SvgLimits`] directly into a resolution-independent
/// [`ferroui_base::media::DrawingImage`] (zero per-size raster pixel bloat).
#[cfg(feature = "svg")]
pub struct SvgImageDecoder {
    limits: ferroui_svg::SvgLimits,
}

#[cfg(feature = "svg")]
impl Default for SvgImageDecoder {
    fn default() -> Self {
        Self::new(ferroui_svg::SvgLimits::default())
    }
}

#[cfg(feature = "svg")]
impl SvgImageDecoder {
    /// Creates an SVG decoder bounded by `limits`.
    pub fn new(limits: ferroui_svg::SvgLimits) -> Self {
        Self { limits }
    }
}

#[cfg(feature = "svg")]
impl IImageFormatDecoder for SvgImageDecoder {
    fn format_id(&self) -> &str {
        "svg"
    }

    fn priority(&self) -> i32 {
        200
    }

    fn can_decode(&self, probe: &ImageFormatProbe<'_>) -> bool {
        probe.is_svg()
    }

    fn decode(&self, context: &ImageDecodeContext<'_>) -> Result<DecodedImageResult, ImageLoadError> {
        if context.cancellation_token.is_cancelled() {
            return Err(ImageLoadError::Canceled);
        }
        let doc = ferroui_svg::SvgDocument::parse_with_limits(context.bytes, &self.limits)
            .map_err(|e| ImageLoadError::Decode(e.to_string()))?;
        let drawing_image = doc.to_image();
        let size = drawing_image.size();
        let pixels = ferroui_base::PixelSize::new(
            size.width.ceil().max(1.0) as i32,
            size.height.ceil().max(1.0) as i32,
        );
        // Vector DrawingImage stays lightweight; estimate from encoded payload with a floor.
        let estimated_bytes = (context.bytes.len() as u64).saturating_mul(2).max(4096);
        let image: Rc<dyn IImage> = drawing_image.into();
        Ok(DecodedImageResult::new(image, pixels, estimated_bytes, self.format_id()))
    }
}
