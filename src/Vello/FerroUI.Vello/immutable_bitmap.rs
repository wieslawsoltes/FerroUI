use crate::helpers::image_decoding_helper::{
    decode_bytes, jpeg_scaled_dimensions, reduce_by_area, DecodedImage, EncodedImageFormat,
};
use crate::helpers::image_saving_helper::{self, load_error};
use crate::helpers::pixel_format_helper::{to_image, to_premul_rgba, try_bytes_per_pixel};
use crate::i_drawable_bitmap_impl::IDrawableBitmapImpl;
use crate::image_memory::{qoi_decode, resample_rgba_premul, COLD_COMPACT_MIN_BYTES};
use ferroui_rendering_contracts::media::imaging::{BitmapEncoderOptions, BitmapInterpolationMode};
use ferroui_rendering_contracts::platform::{AlphaFormat, IBitmapImpl, ILockedFramebuffer, IReadableBitmapImpl, LentPixels, PixelFormat};
use ferroui_rendering_contracts::{PixelSize, Vector};
use peniko::{Blob, ImageAlphaType, ImageData, ImageFormat};
use std::any::Any;
use std::cell::RefCell;
use std::io::{self, Read, Write};
use std::rc::Rc;
use std::sync::{Arc, Mutex, Weak};

/// The pixels of a decoded image as an image.
fn decoded_to_image(rgba: Vec<u8>, width: u32, height: u32) -> io::Result<ImageData> {
    let size = PixelSize::new(i32::try_from(width).map_err(|_| load_error())?, i32::try_from(height).map_err(|_| load_error())?);

    Ok(to_image(rgba, size))
}

fn image_with_blob_id(rgba: Vec<u8>, size: PixelSize, blob_id: u64) -> ImageData {
    ImageData {
        data: Blob::from_raw_parts(Arc::new(rgba), blob_id),
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::AlphaPremultiplied,
        width: size.width.max(0) as u32,
        height: size.height.max(0) as u32,
    }
}

/// Decodes an encoded image at its natural size, and tells whether it has
/// no alpha.
pub(crate) fn decode_bitmap(stream: &mut dyn Read) -> io::Result<(ImageData, bool)> {
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes)?;
    let DecodedImage { rgba, width, height, opaque, .. } = decode_bytes(&bytes)?;

    Ok((decoded_to_image(rgba, width, height)?, opaque))
}

/// Decodes an encoded image so that its width (`horizontal`) or height is
/// `decode_size`, keeping the aspect ratio.
pub(crate) fn decode_bitmap_to_size(
    stream: &mut dyn Read,
    decode_size: i32,
    horizontal: bool,
    interpolation_mode: BitmapInterpolationMode,
) -> io::Result<ImageData> {
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes)?;
    let DecodedImage { mut rgba, mut width, mut height, format, .. } = decode_bytes(&bytes)?;
    if decode_size < 1 {
        return Err(load_error());
    }
    let (natural_width, natural_height) = (width, height);

    // Get the scale that is nearest to what we want: the codec of Skia
    // decodes a JPEG at a number of eighths of its size (and every other
    // format at its size), which is the mean of the pixels that fall into
    // one.
    if format == EncodedImageFormat::Jpeg {
        let scale = decode_size as f64 / if horizontal { width } else { height } as f64;
        let (scaled_width, scaled_height) = jpeg_scaled_dimensions(width, height, scale);
        if (scaled_width, scaled_height) != (width, height) {
            rgba = reduce_by_area(&rgba, width as usize, height as usize, scaled_width as usize, scaled_height as usize);
            (width, height) = (scaled_width, scaled_height);
        }
    }
    let image = decoded_to_image(rgba, width, height)?;

    // Now scale that to the size that we want.
    let real_scale = if horizontal {
        natural_height as f64 / natural_width as f64
    } else {
        natural_width as f64 / natural_height as f64
    };

    let desired = if horizontal {
        PixelSize::new(decode_size, (real_scale * decode_size as f64) as i32)
    } else {
        PixelSize::new((real_scale * decode_size as f64) as i32, decode_size)
    };

    if desired.width as u32 != image.width || desired.height as u32 != image.height {
        return scale_image(&image, desired, interpolation_mode);
    }

    Ok(image)
}

/// Scales an image to another size using a pure-CPU separable pre-filtered resampler,
/// avoiding `VelloCpuSceneSink` / `RenderContext` / worker-thread allocation overhead.
pub(crate) fn scale_image(
    image: &ImageData,
    destination_size: PixelSize,
    interpolation_mode: BitmapInterpolationMode,
) -> io::Result<ImageData> {
    if destination_size.width < 1
        || destination_size.height < 1
        || destination_size.width > u16::MAX as i32
        || destination_size.height > u16::MAX as i32
        || image.width == 0
        || image.height == 0
    {
        return Err(load_error());
    }

    let (src_w, src_h) = (image.width as usize, image.height as usize);
    let (dst_w, dst_h) = (destination_size.width as usize, destination_size.height as usize);
    let data = image.data.data();
    let expected = src_w.checked_mul(src_h).and_then(|n| n.checked_mul(4)).ok_or_else(load_error)?;
    if data.len() < expected {
        return Err(load_error());
    }
    let rgba = resample_rgba_premul(&data[..expected], src_w, src_h, dst_w, dst_h, interpolation_mode);
    Ok(to_image(rgba, destination_size))
}

/// The pixels a bitmap was created from, in their own format (only stored for non-bijective
/// source formats where premultiplied RGBA8 cannot losslessly reconstruct the exact input bytes).
struct SourcePixels {
    /// `row_bytes` bytes a row, without padding.
    data: Vec<u8>,
    row_bytes: usize,
    format: PixelFormat,
    alpha_format: AlphaFormat,
}

enum ColdBacking {
    Raw(ImageData),
    Encoded(Arc<[u8]>),
    CompressedQoi(Vec<u8>),
    Disposed,
}

struct BitmapState {
    backing: ColdBacking,
    cold_encoded: Option<Arc<[u8]>>,
    source: Option<SourcePixels>,
    disposed: bool,
    compaction_queued: bool,
    allow_cold_compact: bool,
}

impl BitmapState {
    fn decode_cold_to_image(&self, size: PixelSize, blob_id: u64) -> Option<ImageData> {
        match &self.backing {
            ColdBacking::Raw(img) => Some(img.clone()),
            ColdBacking::Encoded(bytes) => {
                let decoded = decode_bytes(bytes).ok()?;
                Some(image_with_blob_id(decoded.rgba, size, blob_id))
            }
            ColdBacking::CompressedQoi(qoi) => {
                let expected = (size.width.max(0) as usize)
                    .checked_mul(size.height.max(0) as usize)?
                    .checked_mul(4)?;
                let rgba = qoi_decode(qoi, expected)?;
                Some(image_with_blob_id(rgba, size, blob_id))
            }
            ColdBacking::Disposed => None,
        }
    }
}

#[cfg(not(target_family = "wasm"))]
fn enqueue_vello_qoi_compaction(state: Weak<Mutex<BitmapState>>) {
    use std::sync::mpsc;
    static TX: std::sync::OnceLock<mpsc::SyncSender<Weak<Mutex<BitmapState>>>> = std::sync::OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Weak<Mutex<BitmapState>>>(256);
        let _ = std::thread::Builder::new()
            .name("ferroui-vello-qoi".to_string())
            .spawn(move || {
                while let Ok(weak) = rx.recv() {
                    let Some(arc) = weak.upgrade() else {
                        continue;
                    };
                    let raw_snapshot = {
                        let guard = arc.lock().unwrap_or_else(|e| e.into_inner());
                        if guard.disposed || !guard.allow_cold_compact || guard.source.is_some() {
                            None
                        } else if let ColdBacking::Raw(ref img) = guard.backing {
                            let data = img.data.data();
                            (data.len() >= COLD_COMPACT_MIN_BYTES && data.len() % 4 == 0).then(|| data.to_vec())
                        } else {
                            None
                        }
                    };
                    let Some(raw) = raw_snapshot else {
                        continue;
                    };
                    let Some(qoi) = crate::image_memory::qoi_encode_if_smaller(&raw) else {
                        continue;
                    };
                    let mut guard = arc.lock().unwrap_or_else(|e| e.into_inner());
                    if !guard.disposed
                        && guard.allow_cold_compact
                        && guard.source.is_none()
                        && matches!(guard.backing, ColdBacking::Raw(_))
                    {
                        guard.backing = ColdBacking::CompressedQoi(qoi);
                    }
                }
            });
        tx
    });
    let _ = tx.try_send(state);
}

#[cfg(target_family = "wasm")]
fn enqueue_vello_qoi_compaction(_state: Weak<Mutex<BitmapState>>) {}

/// Immutable bitmap: pixels that never change.
///
/// The bitmap is drawn from an image of premultiplied RGBA pixels, the one
/// format the renderers draw. A bitmap that was created from pixels in
/// another format keeps those as well (except bijective `BGRA8888 + Premul`,
/// which reverses via an in-place R/B swap on `lock()` to halve CPU RAM):
/// it reports their format and is read in it, as a bitmap of the Skia backend,
/// which draws every format it has a color type for.
pub struct ImmutableBitmap {
    state: Arc<Mutex<BitmapState>>,
    /// Permanent `peniko::Blob::id()` preserved across cold compaction & re-inflation.
    blob_id: u64,
    /// Whether the bitmap was decoded from an image without alpha.
    opaque: bool,
    /// True when created from `(BGRA8888, Premul)` so `lock()` swaps R/B without storing a duplicate buffer.
    bgra_premul: bool,
    dpi: Vector,
    pixel_size: PixelSize,
}

impl ImmutableBitmap {
    /// Wraps an image of premultiplied RGBA pixels.
    pub fn from_image(image: ImageData) -> Self {
        let pixel_size = PixelSize::new(image.width as i32, image.height as i32);
        let blob_id = image.data.id();

        Self {
            state: Arc::new(Mutex::new(BitmapState {
                backing: ColdBacking::Raw(image),
                cold_encoded: None,
                source: None,
                disposed: false,
                compaction_queued: false,
                allow_cold_compact: false,
            })),
            blob_id,
            opaque: false,
            bgra_premul: false,
            dpi: Vector::new(96.0, 96.0),
            pixel_size,
        }
    }

    /// Creates an immutable bitmap from the given stream.
    pub fn from_stream(stream: &mut dyn Read) -> io::Result<Self> {
        let mut encoded = Vec::new();
        stream.read_to_end(&mut encoded)?;
        let DecodedImage { rgba, width, height, opaque, .. } = decode_bytes(&encoded)?;
        let raw_len = rgba.len();
        let image = decoded_to_image(rgba, width, height)?;
        let pixel_size = PixelSize::new(image.width as i32, image.height as i32);
        let blob_id = image.data.id();
        let cold_encoded = (encoded.len() > 0 && encoded.len().saturating_mul(4) <= raw_len)
            .then(|| Arc::<[u8]>::from(encoded));

        Ok(Self {
            state: Arc::new(Mutex::new(BitmapState {
                backing: ColdBacking::Raw(image),
                cold_encoded,
                source: None,
                disposed: false,
                compaction_queued: false,
                allow_cold_compact: true,
            })),
            blob_id,
            opaque,
            bgra_premul: false,
            dpi: Vector::new(96.0, 96.0),
            pixel_size,
        })
    }

    /// Creates an immutable bitmap from a stream, decoded so that its width
    /// (`horizontal`) or height is `decode_size`.
    pub fn from_stream_to_size(
        stream: &mut dyn Read,
        decode_size: i32,
        horizontal: bool,
        interpolation_mode: BitmapInterpolationMode,
    ) -> io::Result<Self> {
        let image = decode_bitmap_to_size(stream, decode_size, horizontal, interpolation_mode)?;
        let bitmap = Self::from_image(image);
        bitmap.state.lock().unwrap_or_else(|e| e.into_inner()).allow_cold_compact = true;
        Ok(bitmap)
    }

    /// Creates a resized copy of `src`.
    pub fn resized(
        src: &ImmutableBitmap,
        destination_size: PixelSize,
        interpolation_mode: BitmapInterpolationMode,
    ) -> io::Result<Self> {
        let image = src.image().ok_or_else(load_error)?;
        let bitmap = Self::from_image(scale_image(&image, destination_size, interpolation_mode)?);
        bitmap.state.lock().unwrap_or_else(|e| e.into_inner()).allow_cold_compact = true;
        Ok(bitmap)
    }

    /// Creates an immutable bitmap from raw pixel data, which is copied.
    ///
    /// `data` holds `|stride| * size.height` bytes. A negative stride means
    /// the rows are stored bottom-up: the first row of the image is the last
    /// row of `data`.
    ///
    /// # Panics
    /// Panics when the pixel format is unknown to the backend.
    pub fn from_pixels(
        size: PixelSize,
        dpi: Vector,
        stride: i32,
        format: PixelFormat,
        alpha_format: AlphaFormat,
        data: &[u8],
    ) -> io::Result<Self> {
        let create_error =
            || io::Error::new(io::ErrorKind::InvalidInput, "Unable to create bitmap from provided data");

        let pixel_bytes =
            try_bytes_per_pixel(format).unwrap_or_else(|| panic!("Unknown pixel format: {format}"));
        if size.width < 1 || size.height < 1 || size.width > u16::MAX as i32 || size.height > u16::MAX as i32 {
            return Err(create_error());
        }

        let (width, height) = (size.width as usize, size.height as usize);
        let row_bytes = width * pixel_bytes;
        let abs_stride = stride.unsigned_abs() as usize;
        let copy_bytes = row_bytes.min(abs_stride);

        if data.len() < abs_stride * (height - 1) + copy_bytes {
            return Err(create_error());
        }

        // The rows from the top down, without their padding; what a row of
        // the data lacks is zero.
        let mut pixels = vec![0u8; row_bytes * height];
        for row in 0..height {
            let source_row = if stride < 0 { height - 1 - row } else { row };
            let source = &data[source_row * abs_stride..source_row * abs_stride + copy_bytes];
            pixels[row * row_bytes..row * row_bytes + copy_bytes].copy_from_slice(source);
        }

        let is_rgba_premul = format == PixelFormat::RGBA8888 && alpha_format == AlphaFormat::Premul;
        let is_bgra_premul = format == PixelFormat::BGRA8888 && alpha_format == AlphaFormat::Premul;

        // Avoid allocating a second full pixel buffer for RGBA8888/BGRA8888 Premul!
        let (rgba, source) = if is_rgba_premul {
            (pixels, None)
        } else if is_bgra_premul {
            for px in pixels.chunks_exact_mut(4) {
                px.swap(0, 2);
            }
            (pixels, None)
        } else {
            let rgba = to_premul_rgba(&pixels, row_bytes, size, format, alpha_format);
            (rgba, Some(SourcePixels { data: pixels, row_bytes, format, alpha_format }))
        };

        let image = to_image(rgba, size);
        let blob_id = image.data.id();
        let allow_cold_compact = source.is_none();

        Ok(Self {
            state: Arc::new(Mutex::new(BitmapState {
                backing: ColdBacking::Raw(image),
                cold_encoded: None,
                source,
                disposed: false,
                compaction_queued: false,
                allow_cold_compact,
            })),
            blob_id,
            opaque: false,
            bgra_premul: is_bgra_premul,
            dpi,
            pixel_size: size,
        })
    }

    #[inline]
    pub(crate) fn blob_id(&self) -> u64 {
        self.blob_id
    }

    /// Returns a 0-byte `ImageData` carrying this bitmap's exact `blob_id` and dimensions for
    /// GPU sinks that already hold the uploaded texture in VRAM, avoiding CPU decompression.
    #[allow(dead_code)]
    pub(crate) fn gpu_placeholder_image(&self) -> Option<ImageData> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.disposed {
            return None;
        }
        static EMPTY: std::sync::OnceLock<Arc<[u8; 0]>> = std::sync::OnceLock::new();
        let empty = EMPTY.get_or_init(|| Arc::new([0u8; 0])).clone();
        Some(ImageData {
            data: Blob::from_raw_parts(empty, self.blob_id),
            format: ImageFormat::Rgba8,
            alpha_type: ImageAlphaType::AlphaPremultiplied,
            width: self.pixel_size.width.max(0) as u32,
            height: self.pixel_size.height.max(0) as u32,
        })
    }

    /// Called exclusively by GPU sinks (`Hybrid`, `Gpu`, `WebGl`) after the bitmap is uploaded
    /// to VRAM so uncompressed CPU pixels drop immediately to `Encoded` (0 ms) or compact in
    /// the background via lossless QOI. Never called by `VelloCpuSceneSink`.
    #[allow(dead_code)]
    pub(crate) fn note_gpu_uploaded(&self) {
        let should_compact = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.disposed || !state.allow_cold_compact || state.source.is_some() {
                return;
            }
            if let Some(encoded) = state.cold_encoded.take() {
                state.backing = ColdBacking::Encoded(encoded);
                false
            } else if !state.compaction_queued
                && matches!(state.backing, ColdBacking::Raw(ref img) if img.data.data().len() >= COLD_COMPACT_MIN_BYTES)
            {
                state.compaction_queued = true;
                true
            } else {
                false
            }
        };
        if should_compact {
            enqueue_vello_qoi_compaction(Arc::downgrade(&self.state));
        }
    }
}

impl IBitmapImpl for ImmutableBitmap {
    fn dpi(&self) -> Vector {
        self.dpi
    }

    fn pixel_size(&self) -> PixelSize {
        self.pixel_size
    }

    fn version(&self) -> i32 {
        1
    }

    fn save(&self, stream: &mut dyn Write, options: &BitmapEncoderOptions) -> io::Result<()> {
        let image = self.image().ok_or_else(|| io::Error::other("ImmutableBitmap has been disposed"))?;
        image_saving_helper::save_image(&image, stream, options)
    }

    fn dispose(&self) {
        let should_retire = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let was_disposed = state.disposed;
            state.disposed = true;
            state.cold_encoded = None;
            state.source = None;
            state.backing = ColdBacking::Disposed;
            !was_disposed
        };
        if should_retire {
            crate::scene::image_textures::retire_bitmap_blob_id(self.blob_id);
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_readable_bitmap(&self) -> Option<&dyn IReadableBitmapImpl> {
        Some(self)
    }
}

impl IDrawableBitmapImpl for ImmutableBitmap {
    fn image(&self) -> Option<ImageData> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.decode_cold_to_image(self.pixel_size, self.blob_id)
    }
}

impl IReadableBitmapImpl for ImmutableBitmap {
    fn format(&self) -> Option<PixelFormat> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(source) = state.source.as_ref() {
            return Some(source.format);
        }
        Some(if self.bgra_premul { PixelFormat::BGRA8888 } else { PixelFormat::RGBA8888 })
    }

    fn alpha_format(&self) -> Option<AlphaFormat> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(source) = state.source.as_ref() {
            return Some(source.alpha_format);
        }
        Some(if self.bgra_premul { AlphaFormat::Premul } else { self.decoded_alpha_format() })
    }

    fn lock(&self) -> Rc<dyn ILockedFramebuffer> {
        // The pixels of the bitmap do not change: the framebuffer is over a
        // copy of them, and what is written to it is dropped with it.
        {
            let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(source) = state.source.as_ref() {
                return Rc::new(PixelsFramebuffer {
                    pixels: RefCell::new(source.data.clone()),
                    lent: LentPixels::default(),
                    size: self.pixel_size,
                    row_bytes: source.row_bytes,
                    dpi: self.dpi,
                    format: source.format,
                    alpha_format: source.alpha_format,
                });
            }
        }

        let image = self.image().unwrap_or_else(|| panic!("ImmutableBitmap has been disposed"));
        let mut pixels = image.data.data().to_vec();
        if self.bgra_premul {
            for px in pixels.chunks_exact_mut(4) {
                px.swap(0, 2);
            }
        }

        Rc::new(PixelsFramebuffer {
            pixels: RefCell::new(pixels),
            lent: LentPixels::default(),
            size: self.pixel_size,
            row_bytes: self.pixel_size.width.max(0) as usize * 4,
            dpi: self.dpi,
            format: if self.bgra_premul { PixelFormat::BGRA8888 } else { PixelFormat::RGBA8888 },
            alpha_format: if self.bgra_premul { AlphaFormat::Premul } else { self.decoded_alpha_format() },
        })
    }
}

impl Drop for ImmutableBitmap {
    fn drop(&mut self) {
        self.dispose();
    }
}

impl ImmutableBitmap {
    /// The alpha format of the image of the bitmap: opaque for one that was
    /// decoded from an image without alpha, as the codec of Skia reports
    /// it.
    fn decoded_alpha_format(&self) -> AlphaFormat {
        if self.opaque {
            AlphaFormat::Opaque
        } else {
            AlphaFormat::Premul
        }
    }
}

/// A framebuffer over pixels of its own, without padding.
pub(crate) struct PixelsFramebuffer {
    pub pixels: RefCell<Vec<u8>>,
    pub lent: LentPixels,
    pub size: PixelSize,
    pub row_bytes: usize,
    pub dpi: Vector,
    pub format: PixelFormat,
    pub alpha_format: AlphaFormat,
}

impl ILockedFramebuffer for PixelsFramebuffer {
    fn address(&self) -> *mut u8 {
        self.lent.address().unwrap_or_else(|| self.pixels.borrow_mut().as_mut_ptr())
    }

    fn with_data(&self, access: &mut dyn FnMut(&mut [u8])) {
        self.lent.lend(&mut self.pixels.borrow_mut(), access);
    }

    fn size(&self) -> PixelSize {
        self.size
    }

    fn row_bytes(&self) -> i32 {
        self.row_bytes as i32
    }

    fn dpi(&self) -> Vector {
        self.dpi
    }

    fn format(&self) -> PixelFormat {
        self.format
    }

    fn alpha_format(&self) -> AlphaFormat {
        self.alpha_format
    }

    fn dispose(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgra_premul_eliminates_duplicate_source_and_roundtrips_lock() {
        let size = PixelSize::new(64, 64);
        let mut src = vec![0u8; 64 * 64 * 4];
        for (i, px) in src.chunks_exact_mut(4).enumerate() {
            px[0] = (i & 255) as u8;
            px[1] = ((i >> 3) & 255) as u8;
            px[2] = ((i >> 6) & 255) as u8;
            px[3] = 255;
        }
        let bmp = ImmutableBitmap::from_pixels(
            size,
            Vector::new(96.0, 96.0),
            64 * 4,
            PixelFormat::BGRA8888,
            AlphaFormat::Premul,
            &src,
        )
        .unwrap();
        assert!(bmp.state.lock().unwrap().source.is_none(), "BGRA8888 Premul must not keep a duplicate SourcePixels buffer");
        assert_eq!(bmp.format(), Some(PixelFormat::BGRA8888));
        assert_eq!(bmp.alpha_format(), Some(AlphaFormat::Premul));
        let fb = bmp.lock();
        let locked = unsafe { std::slice::from_raw_parts(fb.address(), src.len()) };
        assert_eq!(locked, src.as_slice());
        fb.dispose();
        bmp.dispose();
    }

    #[test]
    fn cold_encoded_and_qoi_backing_preserve_blob_id_lock_and_save() {
        let size = PixelSize::new(256, 256);
        let mut raw = vec![0u8; 256 * 256 * 4];
        for y in 0..256usize {
            for x in 0..256usize {
                let i = (y * 256 + x) * 4;
                raw[i] = ((x / 16) * 16) as u8;
                raw[i + 1] = ((y / 16) * 16) as u8;
                raw[i + 2] = 120;
                raw[i + 3] = 255;
            }
        }
        let bmp_px = ImmutableBitmap::from_pixels(
            size,
            Vector::new(96.0, 96.0),
            256 * 4,
            PixelFormat::RGBA8888,
            AlphaFormat::Premul,
            &raw,
        )
        .unwrap();
        let orig_id = bmp_px.blob_id();
        let mut png = Vec::new();
        bmp_px
            .save(&mut png, &BitmapEncoderOptions::Png(ferroui_rendering_contracts::media::imaging::PngBitmapEncoderOptions::default()))
            .unwrap();

        // Test Encoded cold backing (0 ms transition).
        let mut cursor = std::io::Cursor::new(png.as_slice());
        let bmp_enc = ImmutableBitmap::from_stream(&mut cursor).unwrap();
        let enc_id = bmp_enc.blob_id();
        bmp_enc.note_gpu_uploaded();
        assert!(matches!(bmp_enc.state.lock().unwrap().backing, ColdBacking::Encoded(_)));
        let reinflated = bmp_enc.image().unwrap();
        assert_eq!(reinflated.data.id(), enc_id, "re-inflated ImageData must keep exact blob_id");
        assert_eq!(reinflated.data.data(), raw.as_slice());
        bmp_enc.dispose();

        // Test background QOI compaction for >= 64 KiB from_pixels bitmap.
        bmp_px.note_gpu_uploaded();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            if matches!(bmp_px.state.lock().unwrap().backing, ColdBacking::CompressedQoi(_)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(matches!(bmp_px.state.lock().unwrap().backing, ColdBacking::CompressedQoi(_)));
        let img_after = bmp_px.image().unwrap();
        assert_eq!(img_after.data.id(), orig_id);
        assert_eq!(img_after.data.data(), raw.as_slice());
        bmp_px.dispose();
    }
}
