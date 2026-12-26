use crate::gpu::{draw_cached_image_with_token, drawable_image, needs_mipmaps, ISkiaGrContext};
use crate::helpers::image_saving_helper;
use crate::i_drawable_bitmap_impl::IDrawableBitmapImpl;
use crate::locked_framebuffer::LockedFramebuffer;
use crate::skia_sharp_extensions::{
    to_alpha_format, to_pixel_format_opt, to_sk_alpha_type, to_sk_color_type_or_panic, to_sk_sampling_options_scaled,
};
use ferroui_rendering_contracts::media::imaging::{BitmapEncoderOptions, BitmapInterpolationMode};
use ferroui_rendering_contracts::platform::{AlphaFormat, IBitmapImpl, ILockedFramebuffer, IReadableBitmapImpl, PixelFormat};
use ferroui_rendering_contracts::{PixelSize, Vector};
use skia_safe::canvas::SrcRectConstraint;
use skia_safe::{
    AlphaType, Bitmap, Canvas, Codec, ColorType, Data, Image, ImageInfo, Paint, Rect, SamplingOptions,
};
use std::any::Any;
use std::io::{self, Read, Write};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};

pub(crate) fn load_error() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Unable to load bitmap from provided data")
}

fn read_stream_bytes(stream: &mut dyn Read) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Allocates a bitmap for `info` and decodes the codec's image into it.
fn decode_with_info(codec: &mut Codec, info: &ImageInfo) -> Option<Bitmap> {
    let mut bitmap = Bitmap::new();
    if !bitmap.try_alloc_pixels_info(info, None) {
        return None;
    }

    let row_bytes = bitmap.row_bytes();
    let mut pixmap = bitmap.peek_pixels()?;
    let pixels = pixmap.bytes_mut()?;

    match codec.get_pixels_with_options(info, pixels, row_bytes, None) {
        skia_safe::codec::Result::Success | skia_safe::codec::Result::IncompleteInput => Some(bitmap),
        _ => None,
    }
}

fn decode_bitmap_from_bytes(bytes: &[u8]) -> io::Result<Bitmap> {
    let data = Data::new_copy(bytes);
    let mut codec = Codec::from_data(data).ok_or_else(load_error)?;

    let mut info = codec.info();
    if info.alpha_type() == AlphaType::Unpremul {
        info = info.with_alpha_type(AlphaType::Premul);
    }
    let info = info.with_color_space(None);

    decode_with_info(&mut codec, &info).ok_or_else(load_error)
}

/// Decodes an encoded image at its natural size.
pub(crate) fn decode_bitmap(stream: &mut dyn Read) -> io::Result<Bitmap> {
    let bytes = read_stream_bytes(stream)?;
    decode_bitmap_from_bytes(&bytes)
}

/// Decodes an encoded image so that its width (`horizontal`) or height is
/// `decode_size`, keeping the aspect ratio.
pub(crate) fn decode_bitmap_to_size(
    stream: &mut dyn Read,
    decode_size: i32,
    horizontal: bool,
    interpolation_mode: BitmapInterpolationMode,
) -> io::Result<Bitmap> {
    let bytes = read_stream_bytes(stream)?;
    let data = Data::new_copy(&bytes);
    let mut codec = Codec::from_data(data).ok_or_else(load_error)?;
    let info = codec.info();

    // Get the scale that is nearest to what we want (e.g. a jpg returns 512).
    let supported_scale = codec.get_scaled_dimensions(if horizontal {
        decode_size as f32 / info.width() as f32
    } else {
        decode_size as f32 / info.height() as f32
    });

    // Decode the bitmap at the nearest size.
    let nearest = ImageInfo::new_n32_premul((supported_scale.width, supported_scale.height), None);
    let bitmap = decode_with_info(&mut codec, &nearest).ok_or_else(load_error)?;

    // Now scale that to the size that we want.
    let real_scale = if horizontal {
        info.height() as f64 / info.width() as f64
    } else {
        info.width() as f64 / info.height() as f64
    };

    let desired = if horizontal {
        ImageInfo::new_n32_premul((decode_size, (real_scale * decode_size as f64) as i32), None)
    } else {
        ImageInfo::new_n32_premul(((real_scale * decode_size as f64) as i32, decode_size), None)
    };

    if bitmap.width() != desired.width() || bitmap.height() != desired.height() {
        let is_upscaling = desired.width() > bitmap.width() || desired.height() > bitmap.height();

        let mut scaled = Bitmap::new();
        if !scaled.try_alloc_pixels_info(&desired, None) {
            return Err(load_error());
        }

        let mut dst = scaled.peek_pixels().ok_or_else(load_error)?;
        let src = bitmap.peek_pixels().ok_or_else(load_error)?;
        if !src.scale_pixels(&mut dst, to_sk_sampling_options_scaled(interpolation_mode, is_upscaling)) {
            return Err(load_error());
        }

        return Ok(scaled);
    }

    Ok(bitmap)
}

/// A Skia bitmap held by an object that is shared between threads.
pub(crate) struct SendBitmap(pub Bitmap);

// SAFETY: a Skia bitmap owns its pixels through an atomically counted
// reference and has no affinity to the thread that created it; its holders
// keep it under a lock, so it is used by one thread at a time.
unsafe impl Send for SendBitmap {}

impl std::ops::Deref for SendBitmap {
    type Target = Bitmap;

    fn deref(&self) -> &Bitmap {
        &self.0
    }
}

#[derive(Clone, Copy)]
struct PixelMeta {
    width: i32,
    height: i32,
    color_type: ColorType,
    alpha_type: AlphaType,
}

impl PixelMeta {
    fn image_info(self) -> ImageInfo {
        ImageInfo::new((self.width, self.height), self.color_type, self.alpha_type, None)
    }

    fn is_four_bpp(self) -> bool {
        matches!(self.color_type, ColorType::BGRA8888 | ColorType::RGBA8888)
    }

    fn tight_raw_len(self) -> usize {
        self.image_info()
            .min_row_bytes()
            .saturating_mul(self.height.max(0) as usize)
    }
}

enum ColdBacking {
    Raw { image: Image, bitmap: Option<SendBitmap> },
    Encoded(Arc<[u8]>),
    CompressedQoi(Vec<u8>),
    Disposed,
}

struct BitmapState {
    backing: ColdBacking,
    cold_encoded: Option<Arc<[u8]>>,
    meta: Option<PixelMeta>,
    pin_count: usize,
    gpu_uploaded: bool,
    compaction_queued: bool,
    disposed: bool,
    allow_cold_compact: bool,
}

impl BitmapState {
    fn decode_cold_to_bitmap_and_image(&self) -> Option<(Bitmap, Image)> {
        let meta = self.meta?;
        match &self.backing {
            ColdBacking::Encoded(encoded) => {
                let mut bitmap = decode_bitmap_from_bytes(encoded).ok()?;
                bitmap.set_immutable();
                let image = skia_safe::images::raster_from_bitmap(&bitmap)?;
                Some((bitmap, image))
            }
            ColdBacking::CompressedQoi(qoi) => {
                let expected = meta.tight_raw_len();
                let raw = crate::image_memory::qoi_decode(qoi, expected)?;
                let info = meta.image_info();
                let mut bitmap = Bitmap::new();
                if !bitmap.try_alloc_pixels_info(&info, None) {
                    return None;
                }
                let row_bytes = bitmap.row_bytes();
                let tight_row = info.min_row_bytes();
                let height = meta.height.max(0) as usize;
                {
                    let mut pixmap = bitmap.peek_pixels()?;
                    let dst = pixmap.bytes_mut()?;
                    for row in 0..height {
                        dst[row * row_bytes..row * row_bytes + tight_row]
                            .copy_from_slice(&raw[row * tight_row..(row + 1) * tight_row]);
                    }
                }
                bitmap.set_immutable();
                let image = skia_safe::images::raster_from_bitmap(&bitmap)?;
                Some((bitmap, image))
            }
            ColdBacking::Raw { .. } | ColdBacking::Disposed => None,
        }
    }

    fn materialize_raw_in_place(&mut self) {
        if let ColdBacking::Raw { image, bitmap } = &mut self.backing {
            if bitmap.is_none() {
                let info = image.image_info();
                let mut raw = Bitmap::new();
                if raw.try_alloc_pixels_info(&info, None) {
                    let row_bytes = raw.row_bytes();
                    let ok = raw
                        .peek_pixels()
                        .and_then(|mut pm| {
                            pm.bytes_mut().map(|dst| {
                                image.read_pixels(
                                    &info,
                                    dst,
                                    row_bytes,
                                    (0, 0),
                                    skia_safe::image::CachingHint::Disallow,
                                )
                            })
                        })
                        .unwrap_or(false);
                    if ok {
                        raw.set_immutable();
                        if self.meta.is_none() {
                            self.meta = Some(PixelMeta {
                                width: info.width(),
                                height: info.height(),
                                color_type: info.color_type(),
                                alpha_type: info.alpha_type(),
                            });
                        }
                        *bitmap = Some(SendBitmap(raw));
                    }
                }
            }
            return;
        }
        if matches!(self.backing, ColdBacking::Disposed) {
            return;
        }
        if let ColdBacking::Encoded(enc) = &self.backing {
            self.cold_encoded = Some(Arc::clone(enc));
        }
        if let Some((bitmap, image)) = self.decode_cold_to_bitmap_and_image() {
            self.backing = ColdBacking::Raw { image, bitmap: Some(SendBitmap(bitmap)) };
        }
    }
}

#[cfg(not(target_os = "emscripten"))]
fn enqueue_skia_qoi_compaction(weak: std::sync::Weak<Mutex<BitmapState>>) {
    use std::collections::VecDeque;
    use std::sync::{Condvar, OnceLock};
    const MAX_PENDING_QOI_COMPACTIONS: usize = 256;
    static COMPACTOR: OnceLock<
        Arc<(Mutex<VecDeque<std::sync::Weak<Mutex<BitmapState>>>>, Condvar)>,
    > = OnceLock::new();
    let state = COMPACTOR.get_or_init(|| {
        let pair = Arc::new((
            Mutex::new(VecDeque::<std::sync::Weak<Mutex<BitmapState>>>::new()),
            Condvar::new(),
        ));
        let worker = Arc::clone(&pair);
        let _ = std::thread::Builder::new()
            .name("ferroui-skia-qoi".into())
            .spawn(move || {
                let (lock, cvar) = &*worker;
                loop {
                    let weak = {
                        let mut queue = lock.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            if let Some(item) = queue.pop_front() {
                                break item;
                            }
                            queue = cvar.wait(queue).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    let Some(state_arc) = weak.upgrade() else {
                        continue;
                    };
                    let snapshot = {
                        let state = state_arc.lock().unwrap_or_else(|e| e.into_inner());
                        if state.disposed
                            || !state.allow_cold_compact
                            || state.pin_count > 0
                            || !state.gpu_uploaded
                        {
                            None
                        } else if let (
                            Some(meta),
                            ColdBacking::Raw { bitmap: Some(bmp), .. },
                        ) = (state.meta, &state.backing)
                        {
                            let raw_len = meta.tight_raw_len();
                            if meta.is_four_bpp()
                                && raw_len >= crate::image_memory::COLD_COMPACT_MIN_BYTES
                                && meta.width > 0
                                && meta.height > 0
                            {
                                let pixmap = bmp.pixmap();
                                pixmap.bytes().map(|src| {
                                    let row_bytes = bmp.row_bytes();
                                    let tight_row = (meta.width as usize) * 4;
                                    let height = meta.height as usize;
                                    let mut tight = if row_bytes == tight_row && src.len() >= raw_len {
                                        src[..raw_len].to_vec()
                                    } else {
                                        let mut buf = vec![0u8; raw_len];
                                        for row in 0..height {
                                            buf[row * tight_row..(row + 1) * tight_row].copy_from_slice(
                                                &src[row * row_bytes..row * row_bytes + tight_row],
                                            );
                                        }
                                        buf
                                    };
                                    tight.truncate(raw_len);
                                    (tight, meta.width as u32, meta.height as u32)
                                })
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    };
                    let Some((raw, width, height)) = snapshot else {
                        continue;
                    };
                    if let Some(qoi) = crate::image_memory::qoi_encode_if_smaller(&raw, width, height) {
                        let mut state = state_arc.lock().unwrap_or_else(|e| e.into_inner());
                        if !state.disposed
                            && state.allow_cold_compact
                            && state.pin_count == 0
                            && state.gpu_uploaded
                            && matches!(state.backing, ColdBacking::Raw { .. })
                        {
                            state.backing = ColdBacking::CompressedQoi(qoi);
                        }
                    }
                }
            });
        pair
    });
    let (lock, cvar) = &**state;
    let notify = {
        let mut queue = lock.lock().unwrap_or_else(|e| e.into_inner());
        if queue.len() < MAX_PENDING_QOI_COMPACTIONS {
            queue.push_back(weak);
            true
        } else {
            false
        }
    };
    if notify {
        cvar.notify_one();
    }
}

#[cfg(target_os = "emscripten")]
fn enqueue_skia_qoi_compaction(_weak: std::sync::Weak<Mutex<BitmapState>>) {}

/// Immutable Skia bitmap.
pub struct ImmutableBitmap {
    cache_id: u32,
    liveness: Mutex<Option<Arc<()>>>,
    state: Arc<Mutex<BitmapState>>,
    custom_image_dispose: Mutex<Option<Box<dyn FnOnce(Image) + Send>>>,
    dpi: Vector,
    pixel_size: PixelSize,
    allow_cold_compact: bool,
}

impl ImmutableBitmap {
    fn lock_state(&self) -> MutexGuard<'_, BitmapState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn from_bitmap_with_encoded(
        mut bitmap: Bitmap,
        pixel_size: Option<PixelSize>,
        dpi: Vector,
        encoded: Option<Arc<[u8]>>,
    ) -> io::Result<Self> {
        bitmap.set_immutable();
        let image = skia_safe::images::raster_from_bitmap(&bitmap).ok_or_else(load_error)?;
        let cache_id = image.unique_id();
        let pixel_size = pixel_size.unwrap_or_else(|| PixelSize::new(image.width(), image.height()));
        let meta = PixelMeta {
            width: bitmap.width(),
            height: bitmap.height(),
            color_type: bitmap.color_type(),
            alpha_type: bitmap.alpha_type(),
        };
        let raw_len = meta.tight_raw_len();
        let cold_encoded = encoded.filter(|b| !b.is_empty() && raw_len > 0 && b.len().saturating_mul(4) <= raw_len);

        Ok(Self {
            cache_id,
            liveness: Mutex::new(Some(Arc::new(()))),
            state: Arc::new(Mutex::new(BitmapState {
                backing: ColdBacking::Raw { image, bitmap: Some(SendBitmap(bitmap)) },
                cold_encoded,
                meta: Some(meta),
                pin_count: 0,
                gpu_uploaded: false,
                compaction_queued: false,
                disposed: false,
                allow_cold_compact: true,
            })),
            custom_image_dispose: Mutex::new(None),
            dpi,
            pixel_size,
            allow_cold_compact: true,
        })
    }

    fn from_bitmap(bitmap: Bitmap, pixel_size: Option<PixelSize>, dpi: Vector) -> io::Result<Self> {
        Self::from_bitmap_with_encoded(bitmap, pixel_size, dpi, None)
    }

    /// Creates an immutable bitmap from the given stream.
    pub fn from_stream(stream: &mut dyn Read) -> io::Result<Self> {
        // Skia doesn't have an API for DPI.
        let bytes = read_stream_bytes(stream)?;
        let bitmap = decode_bitmap_from_bytes(&bytes)?;
        let encoded = Some(Arc::from(bytes.into_boxed_slice()));
        Self::from_bitmap_with_encoded(bitmap, None, Vector::new(96.0, 96.0), encoded)
    }

    /// Wraps a Skia image. `custom_image_dispose` replaces releasing the
    /// image when the bitmap is disposed: it is handed the image, to release
    /// it where that has to happen (with a graphics context current).
    pub fn from_image(image: Image, custom_image_dispose: Option<Box<dyn FnOnce(Image) + Send>>) -> Self {
        let cache_id = image.unique_id();
        let pixel_size = PixelSize::new(image.width(), image.height());

        Self {
            cache_id,
            liveness: Mutex::new(Some(Arc::new(()))),
            state: Arc::new(Mutex::new(BitmapState {
                backing: ColdBacking::Raw { image, bitmap: None },
                cold_encoded: None,
                meta: None,
                pin_count: 0,
                gpu_uploaded: false,
                compaction_queued: false,
                disposed: false,
                allow_cold_compact: false,
            })),
            custom_image_dispose: Mutex::new(custom_image_dispose),
            dpi: Vector::new(96.0, 96.0),
            pixel_size,
            allow_cold_compact: false,
        }
    }

    /// Creates a resized copy of `src`.
    pub fn resized(
        src: &ImmutableBitmap,
        destination_size: PixelSize,
        interpolation_mode: BitmapInterpolationMode,
    ) -> io::Result<Self> {
        let is_upscaling =
            destination_size.width > src.pixel_size.width || destination_size.height > src.pixel_size.height;
        let info = ImageInfo::new(
            (destination_size.width, destination_size.height),
            ColorType::BGRA8888,
            AlphaType::Premul,
            None,
        );

        let mut bitmap = Bitmap::new();
        if !bitmap.try_alloc_pixels_info(&info, None) {
            return Err(load_error());
        }

        let pixmap = bitmap.peek_pixels().ok_or_else(load_error)?;
        if !src.image().scale_pixels(&pixmap, to_sk_sampling_options_scaled(interpolation_mode, is_upscaling), None)
        {
            return Err(load_error());
        }

        Self::from_bitmap(bitmap, None, Vector::new(96.0, 96.0))
    }

    /// Creates an immutable bitmap from a stream, decoded so that its width
    /// (`horizontal`) or height is `decode_size`.
    pub fn from_stream_to_size(
        stream: &mut dyn Read,
        decode_size: i32,
        horizontal: bool,
        interpolation_mode: BitmapInterpolationMode,
    ) -> io::Result<Self> {
        let bitmap = decode_bitmap_to_size(stream, decode_size, horizontal, interpolation_mode)?;
        Self::from_bitmap(bitmap, None, Vector::new(96.0, 96.0))
    }

    /// Creates an immutable bitmap from raw pixel data, which is copied.
    ///
    /// `data` holds `|stride| * size.height` bytes. A negative stride means
    /// the rows are stored bottom-up: the first row of the image is the last
    /// row of `data`.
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

        let info = ImageInfo::new(
            (size.width, size.height),
            to_sk_color_type_or_panic(format),
            to_sk_alpha_type(alpha_format),
            None,
        );

        let mut bitmap = Bitmap::new();
        if !bitmap.try_alloc_pixels_info(&info, None) {
            return Err(create_error());
        }

        let row_bytes = bitmap.row_bytes();
        let height = size.height.max(0) as usize;
        let abs_stride = stride.unsigned_abs() as usize;
        let copy_bytes = info.min_row_bytes().min(abs_stride);

        if data.len() < abs_stride * height.saturating_sub(1) + if height > 0 { copy_bytes } else { 0 } {
            return Err(create_error());
        }

        if height > 0 {
            let mut pixmap = bitmap.peek_pixels().ok_or_else(create_error)?;
            let pixels = pixmap.bytes_mut().ok_or_else(create_error)?;

            for row in 0..height {
                let source_row = if stride < 0 { height - 1 - row } else { row };
                let source = &data[source_row * abs_stride..source_row * abs_stride + copy_bytes];
                pixels[row * row_bytes..row * row_bytes + copy_bytes].copy_from_slice(source);
            }
        }

        Self::from_bitmap(bitmap, Some(size), dpi)
    }

    /// Releases uncompressed CPU backing to compact `Encoded` bytes (0 ms) or schedules background
    /// lossless QOI compaction once pixels are resident on the GPU. Never runs on Raster-only draws
    /// or while any `ILockedFramebuffer` lock pins the buffer (`pin_count > 0`).
    fn note_gpu_uploaded(&self) {
        if !self.allow_cold_compact {
            return;
        }
        let should_compact = {
            let mut state = self.lock_state();
            if state.disposed || !state.allow_cold_compact || state.pin_count > 0 {
                return;
            }
            state.gpu_uploaded = true;
            if let Some(encoded) = state.cold_encoded.take() {
                state.backing = ColdBacking::Encoded(encoded);
                false
            } else if !state.compaction_queued
                && matches!(state.backing, ColdBacking::Raw { bitmap: Some(_), .. })
                && state
                    .meta
                    .is_some_and(|m| m.is_four_bpp() && m.tight_raw_len() >= crate::image_memory::COLD_COMPACT_MIN_BYTES)
            {
                state.compaction_queued = true;
                true
            } else {
                false
            }
        };
        if should_compact {
            enqueue_skia_qoi_compaction(Arc::downgrade(&self.state));
        }
    }

    /// Transiently produces a Skia `Image` without permanently re-inflating cold storage.
    fn transient_image(&self) -> Option<Image> {
        let state = self.lock_state();
        match &state.backing {
            ColdBacking::Raw { image, .. } => Some(image.clone()),
            ColdBacking::Encoded(_) | ColdBacking::CompressedQoi(_) => {
                state.decode_cold_to_bitmap_and_image().map(|(_, img)| img)
            }
            ColdBacking::Disposed => None,
        }
    }

    /// The Skia image.
    ///
    /// # Panics
    /// Panics when the bitmap has been disposed.
    pub fn image(&self) -> Image {
        self.transient_image().expect("ImmutableBitmap has been disposed")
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
        image_saving_helper::save_image(&self.image(), stream, options)
    }

    fn dispose(&self) {
        let had_token = self.liveness.lock().unwrap_or_else(|e| e.into_inner()).take().is_some();
        let (custom_image, retired_id) = {
            let mut state = self.lock_state();
            state.disposed = true;
            state.cold_encoded = None;
            let custom_img = if state.pin_count == 0 {
                match std::mem::replace(&mut state.backing, ColdBacking::Disposed) {
                    ColdBacking::Raw { image, .. } => Some(image),
                    _ => None,
                }
            } else {
                None
            };
            let id = if had_token || custom_img.is_some() {
                Some(self.cache_id)
            } else {
                None
            };
            (custom_img, id)
        };
        let custom_image_dispose = self.custom_image_dispose.lock().unwrap_or_else(|e| e.into_inner()).take();
        match (custom_image_dispose, custom_image) {
            (Some(custom_image_dispose), Some(image)) => custom_image_dispose(image),
            (_, image) => drop(image),
        }
        if let Some(id) = retired_id {
            crate::gpu::retire_image_id(id);
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_readable_bitmap(&self) -> Option<&dyn IReadableBitmapImpl> {
        Some(self)
    }
}

impl Drop for ImmutableBitmap {
    fn drop(&mut self) {
        self.dispose();
    }
}

impl IDrawableBitmapImpl for ImmutableBitmap {
    fn draw(
        &self,
        gr_context: Option<&dyn ISkiaGrContext>,
        canvas: &Canvas,
        source_rect: &Rect,
        dest_rect: &Rect,
        sampling_options: SamplingOptions,
        paint: &Paint,
    ) {
        let mipmapped = needs_mipmaps(&sampling_options);
        if self.allow_cold_compact && gr_context.is_some() {
            let Some(token) = self.liveness.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
                return;
            };
            let (drawn, freshly_uploaded) = draw_cached_image_with_token(
                gr_context,
                self.cache_id,
                &token,
                mipmapped,
                || self.image(),
            );
            if freshly_uploaded {
                self.note_gpu_uploaded();
            }
            canvas.draw_image_rect_with_sampling_options(
                drawn,
                Some((source_rect, SrcRectConstraint::Fast)),
                dest_rect,
                sampling_options,
                paint,
            );
            return;
        }
        canvas.draw_image_rect_with_sampling_options(
            drawable_image(gr_context, self.image(), mipmapped),
            Some((source_rect, SrcRectConstraint::Fast)),
            dest_rect,
            sampling_options,
            paint,
        );
    }
}

impl IReadableBitmapImpl for ImmutableBitmap {
    fn format(&self) -> Option<PixelFormat> {
        let state = self.lock_state();
        if state.disposed {
            return None;
        }
        state.meta.and_then(|meta| to_pixel_format_opt(meta.color_type))
    }

    fn alpha_format(&self) -> Option<AlphaFormat> {
        let state = self.lock_state();
        if state.disposed {
            return None;
        }
        state.meta.map(|meta| to_alpha_format(meta.alpha_type))
    }

    fn lock(&self) -> Rc<dyn ILockedFramebuffer> {
        let (addr, row_bytes, format, alpha_format) = {
            let mut state = self.lock_state();
            state.materialize_raw_in_place();
            let (addr, row_bytes, format, alpha_format) = match &state.backing {
                ColdBacking::Raw { bitmap: Some(bitmap), .. } => {
                    let format = to_pixel_format_opt(bitmap.color_type())
                        .unwrap_or_else(|| panic!("Unsupported format {:?}", bitmap.color_type()));
                    let alpha_format = to_alpha_format(bitmap.alpha_type());
                    (bitmap.pixmap().addr() as *mut u8, bitmap.row_bytes() as i32, format, alpha_format)
                }
                _ => panic!("A bitmap is needed for locking"),
            };
            state.pin_count = state.pin_count.saturating_add(1);
            (addr, row_bytes, format, alpha_format)
        };

        let state_arc = Arc::clone(&self.state);
        Rc::new(LockedFramebuffer::new(
            addr,
            self.pixel_size,
            row_bytes,
            self.dpi,
            format,
            alpha_format,
            Some(Box::new(move || {
                let mut state = state_arc.lock().unwrap_or_else(|e| e.into_inner());
                state.pin_count = state.pin_count.saturating_sub(1);
                if state.pin_count == 0 && state.disposed {
                    state.backing = ColdBacking::Disposed;
                }
            })),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constructor_from_pixels_copies_source_data(width: i32, height: i32, negative_stride: bool) {
        let size = PixelSize::new(width, height);
        let row_bytes = (width * 4) as usize;
        let abs_stride = row_bytes;
        let byte_size = abs_stride * height as usize;

        // Logical pixel byte: deterministic function of (row, byte index within row).
        let expected = |row: usize, x: usize| ((row * row_bytes + x) * 7 + 1) as u8;

        // Lay the logical rows out in physical memory. For a negative stride
        // the rows are stored bottom-up.
        let mut source = vec![0u8; byte_size];
        for row in 0..height as usize {
            let physical_row = if negative_stride { height as usize - 1 - row } else { row };
            for x in 0..row_bytes {
                source[physical_row * abs_stride + x] = expected(row, x);
            }
        }

        let stride = if negative_stride { -(abs_stride as i32) } else { abs_stride as i32 };

        let bitmap = ImmutableBitmap::from_pixels(
            size,
            Vector::new(96.0, 96.0),
            stride,
            PixelFormat::BGRA8888,
            AlphaFormat::Premul,
            &source,
        )
        .unwrap();

        // The constructor must take its own copy: corrupting the source
        // afterwards must not affect the bitmap's pixels.
        source.fill(0xCD);
        drop(source);

        assert_eq!(size, bitmap.pixel_size());

        let locked = bitmap.lock();
        assert_eq!(size, locked.size());

        let locked_row_bytes = locked.row_bytes() as usize;
        // SAFETY: the locked framebuffer is `row_bytes * height` bytes long
        // and stays valid while `bitmap` is alive.
        let dst = unsafe { std::slice::from_raw_parts(locked.address(), locked_row_bytes * height as usize) };

        for row in 0..height as usize {
            for x in 0..row_bytes {
                assert_eq!(expected(row, x), dst[row * locked_row_bytes + x]);
            }
        }

        locked.dispose();
        bitmap.dispose();
    }

    #[test]
    fn constructor_from_pixels_copies_source_data_cases() {
        for (width, height) in [(1, 1), (3, 5), (64, 64)] {
            constructor_from_pixels_copies_source_data(width, height, false);
            constructor_from_pixels_copies_source_data(width, height, true);
        }
    }

    #[test]
    fn cold_encoded_bitmap_preserves_pin_lock_and_save_after_gpu_upload() {
        let size = PixelSize::new(128, 128);
        let row_bytes = (size.width * 4) as usize;
        let mut raw = vec![0u8; row_bytes * size.height as usize];
        for y in 0..size.height as usize {
            for x in 0..size.width as usize {
                let i = y * row_bytes + x * 4;
                raw[i] = (x & 0xF0) as u8;
                raw[i + 1] = (y & 0xF0) as u8;
                raw[i + 2] = 0x90;
                raw[i + 3] = 0xFF;
            }
        }
        let seed = ImmutableBitmap::from_pixels(
            size,
            Vector::new(96.0, 96.0),
            row_bytes as i32,
            PixelFormat::RGBA8888,
            AlphaFormat::Premul,
            &raw,
        )
        .unwrap();
        let png_opts = BitmapEncoderOptions::Png(ferroui_rendering_contracts::media::imaging::PngBitmapEncoderOptions::default());
        let mut png = Vec::new();
        seed.save(&mut png, &png_opts).unwrap();
        seed.dispose();
        assert!(png.len() * 4 <= raw.len(), "PNG should be <= 25% of raw size");

        let mut cursor = std::io::Cursor::new(png.as_slice());
        let bmp = ImmutableBitmap::from_stream(&mut cursor).unwrap();

        // While locked (pin_count > 0), GPU upload compaction MUST NOT replace Raw backing.
        let lock1 = bmp.lock();
        bmp.note_gpu_uploaded();
        assert!(matches!(bmp.lock_state().backing, ColdBacking::Raw { .. }));
        let ptr1 = lock1.address();
        let bytes1 = unsafe { std::slice::from_raw_parts(ptr1, lock1.row_bytes() as usize * size.height as usize) }.to_vec();
        lock1.dispose();

        // Once unpinned, note_gpu_uploaded() drops uncompressed pixels immediately to Encoded.
        bmp.note_gpu_uploaded();
        assert!(matches!(bmp.lock_state().backing, ColdBacking::Encoded(_)));

        // Re-locking re-inflates bit-exact pixels and save() continues to work.
        let lock2 = bmp.lock();
        let bytes2 = unsafe { std::slice::from_raw_parts(lock2.address(), lock2.row_bytes() as usize * size.height as usize) };
        assert_eq!(bytes1, bytes2);
        let mut saved = Vec::new();
        bmp.save(&mut saved, &png_opts).unwrap();
        assert!(!saved.is_empty());

        // dispose() while pinned MUST keep Raw memory alive until lock2.dispose().
        bmp.dispose();
        assert!(matches!(bmp.lock_state().backing, ColdBacking::Raw { .. }));
        lock2.dispose();
        assert!(matches!(bmp.lock_state().backing, ColdBacking::Disposed));
    }

    #[test]
    fn cold_qoi_background_compaction_roundtrips_bit_exact() {
        let size = PixelSize::new(256, 256);
        let row_bytes = (size.width * 4) as usize;
        let mut raw = vec![0u8; row_bytes * size.height as usize];
        for y in 0..size.height as usize {
            for x in 0..size.width as usize {
                let i = y * row_bytes + x * 4;
                let tile = ((x / 16) ^ (y / 16)) & 3;
                raw[i] = (tile * 60) as u8;
                raw[i + 1] = ((x / 8) * 7) as u8;
                raw[i + 2] = ((y / 8) * 7) as u8;
                raw[i + 3] = 255;
            }
        }
        let bmp = ImmutableBitmap::from_pixels(
            size,
            Vector::new(96.0, 96.0),
            row_bytes as i32,
            PixelFormat::RGBA8888,
            AlphaFormat::Premul,
            &raw,
        )
        .unwrap();

        let before = {
            let l = bmp.lock();
            let v = unsafe { std::slice::from_raw_parts(l.address(), l.row_bytes() as usize * size.height as usize) }.to_vec();
            l.dispose();
            v
        };

        bmp.note_gpu_uploaded();

        // Wait up to 2s for background QOI worker to compact.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut compacted_len = None;
        while std::time::Instant::now() < deadline {
            if let ColdBacking::CompressedQoi(ref qoi) = bmp.lock_state().backing {
                compacted_len = Some(qoi.len());
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let qoi_len = compacted_len.expect("expected background QOI compaction for >= 64 KiB bitmap");
        assert!(qoi_len * 4 <= raw.len() * 3, "QOI payload {qoi_len} should be <= 75% of {}", raw.len());

        // Lock re-inflates exact pixels from CompressedQoi.
        let after = {
            let l = bmp.lock();
            let v = unsafe { std::slice::from_raw_parts(l.address(), l.row_bytes() as usize * size.height as usize) }.to_vec();
            l.dispose();
            v
        };
        assert_eq!(before, after);
        bmp.dispose();
    }
}
