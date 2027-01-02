//! The bitmaps of the backend: pixels in memory (writeable bitmaps, bitmaps made from pixels,
//! snapshots of layers, render-target bitmaps). A scene draws one as an image of its stream.
//!
//! Image files are decoded by the image module of ProGPU, which reads PNG, JPEG, GIF (its first
//! frame) and BMP: a file of another format (ICO, WebP, ...) reports `Unsupported`. The module has
//! no encoder yet: a bitmap is saved as PNG or JPEG with the `png` and `jpeg-encoder` crates, as
//! the Vello backend saves.

use crate::drawing_context::ProGpuDrawingContext;
use crate::gpu::{default_gpu, GpuTexture};
use crate::notes;
use crate::scene::SceneBuilder;
use ferroui_rendering_contracts::media::imaging::BitmapEncoderOptions;
use ferroui_rendering_contracts::platform::{
    AlphaFormat, IBitmapImpl, IDrawingContextImpl, ILockedFramebuffer, IReadableBitmapImpl, IRenderTargetBitmapImpl,
    IWriteableBitmapImpl, PixelFormat,
};
use ferroui_rendering_contracts::{PixelSize, Rect, Vector};
use std::any::Any;
use std::io;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

static NEXT_BITMAP_ID: AtomicU64 = AtomicU64::new(1);

const MAX_RETIRED_BITMAP_LOG: usize = 4096;
static RETIRED_BITMAP_GEN: AtomicU64 = AtomicU64::new(0);
static RETIRED_BITMAP_LOG: OnceLock<Mutex<std::collections::VecDeque<(u64, u64)>>> = OnceLock::new();

fn retired_bitmap_log() -> &'static Mutex<std::collections::VecDeque<(u64, u64)>> {
    RETIRED_BITMAP_LOG.get_or_init(|| Mutex::new(std::collections::VecDeque::with_capacity(256)))
}

pub(crate) fn retire_bitmap_id(id: u64) {
    let generation = RETIRED_BITMAP_GEN.fetch_add(1, Ordering::AcqRel) + 1;
    let mut log = retired_bitmap_log().lock().unwrap_or_else(|e| e.into_inner());
    if log.len() >= MAX_RETIRED_BITMAP_LOG {
        log.pop_front();
    }
    log.push_back((generation, id));
}

pub(crate) fn retired_bitmap_generation() -> u64 {
    RETIRED_BITMAP_GEN.load(Ordering::Acquire)
}

/// Collects retired bitmap IDs since `last_seen`, returning `true` if the ring overflowed.
pub(crate) fn collect_retired_bitmap_ids(last_seen: &mut u64, out: &mut Vec<u64>) -> bool {
    let current = retired_bitmap_generation();
    if current == *last_seen {
        return false;
    }
    let log = retired_bitmap_log().lock().unwrap_or_else(|e| e.into_inner());
    let overflowed = log.front().is_some_and(|&(oldest, _)| oldest > *last_seen + 1);
    if !overflowed {
        for &(generation, id) in log.iter() {
            if generation > *last_seen {
                out.push(id);
            }
        }
    }
    *last_seen = current;
    overflowed
}

/// Backing storage for `ProGpuBitmap` pixels.
///
/// Immutable bitmaps uploaded to the GPU drop their uncompressed CPU buffer to either their
/// compact original encoded bytes (`Encoded`, 0 ms cost) or a background-compressed lossless QOI
/// buffer (`CompressedQoi`, 0 ms render-thread stall), keeping total CPU+GPU memory far below
/// uncompressed dual-copy caches while remaining 100% bit-exact on `lock()`/`save()`/re-upload.
enum PixelBacking {
    Raw(Vec<u8>),
    Encoded(Arc<[u8]>),
    CompressedQoi(Vec<u8>),
    Disposed,
}

struct PixelState {
    backing: PixelBacking,
    cold_encoded: Option<Arc<[u8]>>,
    pin_count: usize,
    gpu_uploaded: bool,
    compaction_queued: bool,
    disposed: bool,
    width: u32,
    height: u32,
    row_bytes: usize,
    format: PixelFormat,
    mutable: bool,
}

impl PixelState {
    fn raw_len(&self) -> usize {
        self.row_bytes.saturating_mul(self.height as usize)
    }

    fn materialize_raw_in_place(&mut self) -> &mut Vec<u8> {
        let needs_materialize = !matches!(self.backing, PixelBacking::Raw(_));
        if needs_materialize {
            let expected = self.raw_len();
            let raw = match &self.backing {
                PixelBacking::Raw(_) => unreachable!(),
                PixelBacking::CompressedQoi(qoi) => {
                    crate::image_memory::qoi_decode(qoi, expected).unwrap_or_else(|| vec![0; expected])
                }
                PixelBacking::Encoded(encoded) => {
                    decode_file_to_raw_rgba(encoded).unwrap_or_else(|_| vec![0; expected])
                }
                PixelBacking::Disposed => Vec::new(),
            };
            if let PixelBacking::Encoded(enc) = &self.backing {
                self.cold_encoded = Some(Arc::clone(enc));
            }
            self.backing = PixelBacking::Raw(raw);
        }
        match &mut self.backing {
            PixelBacking::Raw(data) => data,
            _ => unreachable!(),
        }
    }
}

/// The pixels of a bitmap, shared with its locks and background lossless QOI compactor.
struct Pixels {
    state: Mutex<PixelState>,
    version: AtomicI32,
}

impl Pixels {
    fn state(&self) -> MutexGuard<'_, PixelState> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(not(target_os = "emscripten"))]
fn enqueue_qoi_compaction(weak: std::sync::Weak<Pixels>) {
    use std::sync::mpsc::{self, SyncSender};
    static COMPACTOR: OnceLock<SyncSender<std::sync::Weak<Pixels>>> = OnceLock::new();
    let tx = COMPACTOR.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<std::sync::Weak<Pixels>>(256);
        let _ = std::thread::Builder::new()
            .name("ferroui-progpu-qoi".into())
            .spawn(move || {
                while let Ok(weak) = rx.recv() {
                    let Some(pixels) = weak.upgrade() else {
                        continue;
                    };
                    let snapshot = {
                        let state = pixels.state();
                        if state.disposed || state.mutable || state.pin_count > 0 || !state.gpu_uploaded {
                            None
                        } else if let PixelBacking::Raw(ref data) = state.backing {
                            if data.len() >= crate::image_memory::COLD_COMPACT_MIN_BYTES
                                && state.format != PixelFormat::RGB565
                            {
                                Some((data.clone(), state.width, state.height))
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
                        let mut state = pixels.state();
                        if !state.disposed
                            && !state.mutable
                            && state.pin_count == 0
                            && state.gpu_uploaded
                            && matches!(state.backing, PixelBacking::Raw(_))
                        {
                            state.backing = PixelBacking::CompressedQoi(qoi);
                        }
                    }
                }
            });
        tx
    });
    let _ = tx.try_send(weak);
}

#[cfg(target_os = "emscripten")]
fn enqueue_qoi_compaction(_weak: std::sync::Weak<Pixels>) {}

/// A bitmap of pixels in memory: `RGBA8888` or `BGRA8888`, four bytes per pixel.
pub struct ProGpuBitmap {
    id: u64,
    size: PixelSize,
    dpi: Vector,
    format: PixelFormat,
    alpha_format: AlphaFormat,
    row_bytes: usize,
    /// True for writeable/render-target bitmaps whose `lock()` may mutate pixels; false for
    /// immutable decoded/copied bitmaps so read-only locks do not spuriously bust texture caches.
    mutable: bool,
    retired: AtomicBool,
    pixels: Arc<Pixels>,
}

/// Whether the backend keeps pixels of `format` (the formats a scene samples).
pub(crate) fn is_supported(format: PixelFormat) -> bool {
    format == PixelFormat::RGBA8888 || format == PixelFormat::BGRA8888 || format == PixelFormat::RGB565
}

fn bytes_per_pixel(format: PixelFormat) -> usize {
    if format == PixelFormat::RGB565 { 2 } else { 4 }
}

/// Expands little-endian `RGB565` pixels (rows of `row_bytes`) into tightly packed opaque
/// `RGBA8888` pixels (`width * height * 4` bytes).
pub(crate) fn rgb565_to_rgba8888(src: &[u8], width: usize, height: usize, row_bytes: usize) -> Vec<u8> {
    let mut out = vec![0u8; width * height * 4];
    for row in 0..height {
        let row_src = &src[row * row_bytes..row * row_bytes + width * 2];
        let row_dst = &mut out[row * width * 4..(row + 1) * width * 4];
        for (px, dst) in row_src.as_chunks::<2>().0.iter().zip(row_dst.as_chunks_mut::<4>().0.iter_mut()) {
            let v = u16::from_le_bytes([px[0], px[1]]);
            let r5 = ((v >> 11) & 0x1F) as u8;
            let g6 = ((v >> 5) & 0x3F) as u8;
            let b5 = (v & 0x1F) as u8;
            dst[0] = (r5 << 3) | (r5 >> 2);
            dst[1] = (g6 << 2) | (g6 >> 4);
            dst[2] = (b5 << 3) | (b5 >> 2);
            dst[3] = 255;
        }
    }
    out
}

impl ProGpuBitmap {
    /// A transparent bitmap. A format the backend does not keep becomes `RGBA8888`.
    pub fn new(size: PixelSize, dpi: Vector, format: PixelFormat, alpha_format: AlphaFormat) -> Self {
        let format = if is_supported(format) { format } else { PixelFormat::RGBA8888 };
        let (width, height) = (size.width.max(0) as usize, size.height.max(0) as usize);
        let bpp = bytes_per_pixel(format);
        let row_bytes = width * bpp;
        ProGpuBitmap {
            id: NEXT_BITMAP_ID.fetch_add(1, Ordering::Relaxed),
            size,
            dpi,
            format,
            alpha_format,
            row_bytes,
            mutable: true,
            retired: AtomicBool::new(false),
            pixels: Arc::new(Pixels {
                state: Mutex::new(PixelState {
                    backing: PixelBacking::Raw(vec![0; row_bytes * height]),
                    cold_encoded: None,
                    pin_count: 0,
                    gpu_uploaded: false,
                    compaction_queued: false,
                    disposed: false,
                    width: width as u32,
                    height: height as u32,
                    row_bytes,
                    format,
                    mutable: true,
                }),
                version: AtomicI32::new(0),
            }),
        }
    }

    /// Wraps an already-allocated tightly packed `RGBA8888` pixel buffer without an extra copy.
    pub(crate) fn from_owned_rgba8(
        data: Vec<u8>,
        size: PixelSize,
        dpi: Vector,
        alpha_format: AlphaFormat,
        mutable: bool,
    ) -> Self {
        let (width, height) = (size.width.max(0) as usize, size.height.max(0) as usize);
        let row_bytes = width * 4;
        ProGpuBitmap {
            id: NEXT_BITMAP_ID.fetch_add(1, Ordering::Relaxed),
            size,
            dpi,
            format: PixelFormat::RGBA8888,
            alpha_format,
            row_bytes,
            mutable,
            retired: AtomicBool::new(false),
            pixels: Arc::new(Pixels {
                state: Mutex::new(PixelState {
                    backing: PixelBacking::Raw(data),
                    cold_encoded: None,
                    pin_count: 0,
                    gpu_uploaded: false,
                    compaction_queued: false,
                    disposed: false,
                    width: width as u32,
                    height: height as u32,
                    row_bytes,
                    format: PixelFormat::RGBA8888,
                    mutable,
                }),
                version: AtomicI32::new(0),
            }),
        }
    }

    /// Marks this bitmap as writeable/mutable so `lock()` disposal advances its texture version
    /// and its raw CPU buffer is never cold-compacted.
    pub(crate) fn into_mutable(mut self) -> Self {
        self.mutable = true;
        {
            let mut state = self.pixels.state();
            state.mutable = true;
            state.cold_encoded = None;
            state.materialize_raw_in_place();
        }
        self
    }

    /// Whether this bitmap may be mutated through `lock()` (disables atlas packing & compaction).
    pub(crate) fn is_mutable(&self) -> bool {
        self.mutable
    }

    /// A bitmap of a copy of `data` (rows of `stride` bytes), or `None` for a format the backend
    /// does not keep or for too few bytes.
    pub fn from_pixels(format: PixelFormat, alpha_format: AlphaFormat, data: &[u8], size: PixelSize, dpi: Vector, stride: i32) -> Option<Self> {
        if !is_supported(format) {
            return None;
        }
        let (width, height) = (size.width.max(0) as usize, size.height.max(0) as usize);
        let row_bytes = width * bytes_per_pixel(format);
        let stride = stride.max(0) as usize;
        if stride < row_bytes || (height > 0 && data.len() < stride * (height - 1) + row_bytes) {
            return None;
        }
        let mut pixels = vec![0u8; row_bytes * height];
        for row in 0..height {
            pixels[row * row_bytes..(row + 1) * row_bytes].copy_from_slice(&data[row * stride..row * stride + row_bytes]);
        }
        Some(ProGpuBitmap {
            id: NEXT_BITMAP_ID.fetch_add(1, Ordering::Relaxed),
            size,
            dpi,
            format,
            alpha_format,
            row_bytes,
            mutable: false,
            retired: AtomicBool::new(false),
            pixels: Arc::new(Pixels {
                state: Mutex::new(PixelState {
                    backing: PixelBacking::Raw(pixels),
                    cold_encoded: None,
                    pin_count: 0,
                    gpu_uploaded: false,
                    compaction_queued: false,
                    disposed: false,
                    width: width as u32,
                    height: height as u32,
                    row_bytes,
                    format,
                    mutable: false,
                }),
                version: AtomicI32::new(0),
            }),
        })
    }

    /// Unique identity of this bitmap instance for GPU texture caching.
    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    /// The bytes of a row.
    pub fn row_bytes(&self) -> usize {
        self.row_bytes
    }

    /// The format of the pixels.
    pub fn pixel_format(&self) -> PixelFormat {
        self.format
    }

    /// The alpha format of the pixels.
    pub fn pixel_alpha_format(&self) -> AlphaFormat {
        self.alpha_format
    }

    /// Reads the pixels without permanently re-inflating cold-compressed CPU storage.
    pub fn with_pixels<R>(&self, read: impl FnOnce(&[u8]) -> R) -> R {
        self.with_pixels_for_upload(read)
    }

    /// Reads raw pixels for GPU upload or CPU resampling, transiently decoding cold storage if
    /// needed and dropping the temporary buffer immediately afterward.
    pub(crate) fn with_pixels_for_upload<R>(&self, read: impl FnOnce(&[u8]) -> R) -> R {
        enum Source {
            Qoi(Vec<u8>, usize),
            Encoded(Arc<[u8]>, usize),
            Empty,
        }
        let transient = {
            let state = self.pixels.state();
            match &state.backing {
                PixelBacking::Raw(data) => return read(data),
                PixelBacking::CompressedQoi(qoi) => Source::Qoi(qoi.clone(), state.raw_len()),
                PixelBacking::Encoded(enc) => Source::Encoded(Arc::clone(enc), state.raw_len()),
                PixelBacking::Disposed => Source::Empty,
            }
        };
        match transient {
            Source::Qoi(qoi, expected) => {
                let decoded = crate::image_memory::qoi_decode(&qoi, expected).unwrap_or_default();
                read(&decoded)
            }
            Source::Encoded(enc, expected) => {
                let decoded = decode_file_to_raw_rgba(&enc).unwrap_or_else(|_| vec![0; expected]);
                read(&decoded)
            }
            Source::Empty => read(&[]),
        }
    }

    /// Signals that this bitmap's pixels are now resident in a GPU texture, allowing immutable
    /// unpinned bitmaps to release their uncompressed CPU buffer to encoded bytes (0 ms) or
    /// enqueue background lossless QOI compaction (0 ms render-thread cost).
    pub(crate) fn note_gpu_uploaded(&self) {
        if self.mutable {
            return;
        }
        let should_compact = {
            let mut state = self.pixels.state();
            if state.disposed || state.mutable || state.pin_count > 0 {
                return;
            }
            state.gpu_uploaded = true;
            if let Some(encoded) = state.cold_encoded.take() {
                state.backing = PixelBacking::Encoded(encoded);
                false
            } else if !state.compaction_queued
                && state.format != PixelFormat::RGB565
                && matches!(&state.backing, PixelBacking::Raw(data) if data.len() >= crate::image_memory::COLD_COMPACT_MIN_BYTES)
            {
                state.compaction_queued = true;
                true
            } else {
                false
            }
        };
        if should_compact {
            enqueue_qoi_compaction(Arc::downgrade(&self.pixels));
        }
    }

    /// Replaces the pixels (as many bytes as the bitmap has) and advances the version.
    pub(crate) fn set_pixels(&self, data: &[u8]) {
        let mut state = self.pixels.state();
        let pixels = state.materialize_raw_in_place();
        if pixels.len() == data.len() {
            pixels.copy_from_slice(data);
            self.pixels.version.fetch_add(1, Ordering::Relaxed);
        }
    }
}

impl IBitmapImpl for ProGpuBitmap {
    fn dpi(&self) -> Vector {
        self.dpi
    }

    fn pixel_size(&self) -> PixelSize {
        self.size
    }

    fn version(&self) -> i32 {
        self.pixels.version.load(Ordering::Relaxed)
    }

    fn save(&self, stream: &mut dyn io::Write, options: &BitmapEncoderOptions) -> io::Result<()> {
        let (width, height) = (self.size.width.max(0) as u32, self.size.height.max(0) as u32);
        self.with_pixels(|pixels| encode(pixels, width, height, self.row_bytes, self.format, self.alpha_format, stream, options))
    }

    fn dispose(&self) {
        if !self.retired.swap(true, Ordering::AcqRel) {
            retire_bitmap_id(self.id);
        }
        let mut state = self.pixels.state();
        state.disposed = true;
        state.cold_encoded = None;
        if state.pin_count == 0 {
            state.backing = PixelBacking::Disposed;
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_readable_bitmap(&self) -> Option<&dyn IReadableBitmapImpl> {
        Some(self)
    }
}

impl Drop for ProGpuBitmap {
    fn drop(&mut self) {
        if !self.retired.swap(true, Ordering::AcqRel) {
            retire_bitmap_id(self.id);
        }
    }
}

/// Encodes pixels of `format` and `alpha_format` (rows of `row_bytes`) as PNG (colours not
/// premultiplied) or JPEG (the colours as they are drawn over black, as the Skia and Vello
/// backends write a JPEG).
#[allow(clippy::too_many_arguments)]
pub(crate) fn encode(
    pixels: &[u8],
    width: u32,
    height: u32,
    row_bytes: usize,
    format: PixelFormat,
    alpha_format: AlphaFormat,
    stream: &mut dyn io::Write,
    options: &BitmapEncoderOptions,
) -> io::Result<()> {
    use ferroui_rendering_contracts::media::imaging::CompressionLevel;
    let bpp = bytes_per_pixel(format);
    if width == 0 || height == 0 || !is_supported(format) || row_bytes < width as usize * bpp || pixels.len() < row_bytes * (height as usize - 1) + width as usize * bpp {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the bitmap has no pixels to encode"));
    }
    let straight = matches!(options, BitmapEncoderOptions::Png(_));
    let rgba = if format == PixelFormat::RGB565 {
        rgb565_to_rgba8888(pixels, width as usize, height as usize, row_bytes)
    } else {
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for row in 0..height as usize {
            for pixel in pixels[row * row_bytes..row * row_bytes + width as usize * 4].as_chunks::<4>().0 {
                let (r, g, b, a) = if format == PixelFormat::BGRA8888 { (pixel[2], pixel[1], pixel[0], pixel[3]) } else { (pixel[0], pixel[1], pixel[2], pixel[3]) };
                let a = if alpha_format == AlphaFormat::Opaque { 255 } else { a };
                let scale = |value: u8| match (alpha_format, straight) {
                    // Premultiplied to straight for a PNG.
                    (AlphaFormat::Premul, true) if a != 0 && a != 255 => ((value as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8,
                    // Straight to premultiplied for a JPEG.
                    (AlphaFormat::Unpremul, false) => ((value as u32 * a as u32 + 127) / 255) as u8,
                    _ => value,
                };
                rgba.extend_from_slice(&[scale(r), scale(g), scale(b), a]);
            }
        }
        rgba
    };
    use progpu_native_sys::image::*;
    let (mut output, mut size, mut error) = (std::ptr::null_mut(), 0usize, 0u32);
    // SAFETY: `rgba` is a live slice of the size given, and the out pointers are live locals.
    let written = unsafe {
        match options {
            BitmapEncoderOptions::Png(options) => {
                let level = match options.compression_level {
                    CompressionLevel::NoCompression => PROGPU_NATIVE_IMAGE_PNG_NO_COMPRESSION,
                    CompressionLevel::Fastest => PROGPU_NATIVE_IMAGE_PNG_FASTEST,
                    CompressionLevel::Optimal => PROGPU_NATIVE_IMAGE_PNG_OPTIMAL,
                    CompressionLevel::SmallestSize => PROGPU_NATIVE_IMAGE_PNG_SMALLEST,
                };
                progpu_native_image_encode_png(rgba.as_ptr(), rgba.len(), width, height, level, &mut output, &mut size, &mut error)
            }
            BitmapEncoderOptions::Jpeg(options) => {
                if !(0..=100).contains(&options.quality) {
                    return Err(io::Error::new(io::ErrorKind::InvalidInput, "Unknown quality"));
                }
                if width > u16::MAX as u32 || height > u16::MAX as u32 {
                    return Err(io::Error::other("Could not encode image: a JPEG is at most 65535 pixels wide and high"));
                }
                let quality = options.quality.clamp(1, 100) as u32;
                progpu_native_image_encode_jpeg(rgba.as_ptr(), rgba.len(), width, height, quality, &mut output, &mut size, &mut error)
            }
        }
    };
    if written == 0 {
        return Err(io::Error::other(format!("the image could not be encoded (image error {error})")));
    }
    // SAFETY: on success the encoder handed out `size` bytes at `output`; they are released once,
    // after the write, whatever its result.
    let result = stream.write_all(unsafe { std::slice::from_raw_parts(output, size) });
    unsafe { progpu_native_image_free(output) };
    result
}

/// The error of what the image module of ProGPU does not do, noted once.
pub(crate) fn unsupported_codec(what: &str) -> io::Error {
    let message = format!("{what} is not in the image module of ProGPU, which reads PNG, JPEG, GIF, BMP, ICO and WBMP");
    notes::note_once_quiet("image-codec", &message);
    io::Error::new(io::ErrorKind::Unsupported, message)
}

/// The most bytes the pixels of a decoded image may take: a file that asks for more is refused
/// before anything is allocated.
const DECODED_BYTES_LIMIT: usize = 1 << 30;

/// The name of a format of the image module, for the messages.
fn format_name(format: u32) -> &'static str {
    use progpu_native_sys::image::*;
    match format {
        PROGPU_NATIVE_IMAGE_FORMAT_PNG => "PNG",
        PROGPU_NATIVE_IMAGE_FORMAT_JPEG => "JPEG",
        PROGPU_NATIVE_IMAGE_FORMAT_GIF => "GIF",
        PROGPU_NATIVE_IMAGE_FORMAT_BMP => "BMP",
        _ => "image",
    }
}

const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

fn is_ico_or_cur(file: &[u8]) -> bool {
    if file.len() < 22 {
        return false;
    }
    let reserved = u16::from_le_bytes([file[0], file[1]]);
    let resource_type = u16::from_le_bytes([file[2], file[3]]);
    let count = u16::from_le_bytes([file[4], file[5]]);
    reserved == 0 && (resource_type == 1 || resource_type == 2) && count > 0
}

fn decode_ico_dib(dib: &[u8], entry_w: u32, entry_h: u32, decode_bmp: impl Fn(&[u8]) -> io::Result<ProGpuBitmap>) -> io::Result<ProGpuBitmap> {
    if dib.len() < 40 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "ICO DIB header is too short"));
    }
    let header_size = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]) as usize;
    if header_size < 40 || header_size > dib.len() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "ICO DIB header size is invalid"));
    }
    let dib_w = i32::from_le_bytes([dib[4], dib[5], dib[6], dib[7]]);
    let dib_h = i32::from_le_bytes([dib[8], dib[9], dib[10], dib[11]]);
    let bpp = u16::from_le_bytes([dib[14], dib[15]]);
    let clr_used = u32::from_le_bytes([dib[32], dib[33], dib[34], dib[35]]);
    let width = if dib_w > 0 { dib_w as u32 } else { entry_w };
    let abs_dib_h = dib_h.unsigned_abs();
    let actual_h = if abs_dib_h == entry_h.saturating_mul(2) {
        entry_h
    } else if abs_dib_h >= 2 {
        abs_dib_h / 2
    } else {
        entry_h
    };
    if width == 0 || actual_h == 0 || width > 4096 || actual_h > 4096 || bpp == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "ICO DIB dimensions are invalid"));
    }
    let palette_entries: usize = if bpp <= 8 {
        if clr_used > 0 { clr_used as usize } else { 1usize << bpp }
    } else {
        clr_used as usize
    };
    let palette_bytes = palette_entries.saturating_mul(4);
    let xor_row_bytes = (width as usize).saturating_mul(bpp as usize).div_ceil(32) * 4;
    let xor_bytes = xor_row_bytes.saturating_mul(actual_h as usize);
    let pixel_offset = header_size.saturating_add(palette_bytes);
    let xor_end = pixel_offset.saturating_add(xor_bytes);
    if xor_end > dib.len() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "ICO DIB pixel data is truncated"));
    }

    // Wrap the DIB (with height halved from XOR+AND to XOR-only) in a standard 14-byte BMP file header.
    let bmp_len = 14usize.saturating_add(xor_end);
    let mut bmp = Vec::with_capacity(bmp_len);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(bmp_len as u32).to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&((14 + pixel_offset) as u32).to_le_bytes());
    bmp.extend_from_slice(&dib[..xor_end]);
    let signed_h = if dib_h < 0 { -(actual_h as i32) } else { actual_h as i32 };
    bmp[14 + 8..14 + 12].copy_from_slice(&signed_h.to_le_bytes());
    bmp[14 + 20..14 + 24].copy_from_slice(&0u32.to_le_bytes());

    let bitmap = decode_bmp(&bmp)?;

    // Apply the trailing 1bpp AND transparency mask when bpp < 32 or all 32bpp alpha bytes are zero.
    let and_row_bytes = (width as usize).div_ceil(32) * 4;
    let and_bytes = and_row_bytes.saturating_mul(actual_h as usize);
    if xor_end.saturating_add(and_bytes) <= dib.len() {
        let and_mask = &dib[xor_end..xor_end + and_bytes];
        let mut state = bitmap.pixels.state();
        let pixels = state.materialize_raw_in_place();
        let has_alpha = bpp == 32 && pixels.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
        if !has_alpha {
            let bottom_up = dib_h >= 0;
            let w = width as usize;
            let h = actual_h as usize;
            for y in 0..h {
                let mask_y = if bottom_up { h - 1 - y } else { y };
                let mask_row = &and_mask[mask_y * and_row_bytes..];
                let dst_row = &mut pixels[y * bitmap.row_bytes..y * bitmap.row_bytes + w * 4];
                for x in 0..w {
                    let transparent = (mask_row[x / 8] & (0x80 >> (x % 8))) != 0;
                    if transparent {
                        dst_row[x * 4] = 0;
                        dst_row[x * 4 + 1] = 0;
                        dst_row[x * 4 + 2] = 0;
                        dst_row[x * 4 + 3] = 0;
                    } else if dst_row[x * 4 + 3] == 0 {
                        dst_row[x * 4 + 3] = 255;
                    }
                }
            }
        }
    }
    Ok(bitmap)
}

fn decode_file_to_raw_rgba(file: &[u8]) -> io::Result<Vec<u8>> {
    let bitmap = if is_ico_or_cur(file) {
        ProGpuBitmap::decode_ico(file)?
    } else {
        ProGpuBitmap::decode_raster(file)?
    };
    // Prevent Drop from pushing a transient re-decode ID into the retired-bitmap ring.
    bitmap.retired.store(true, Ordering::Release);
    let mut state = bitmap.pixels.state();
    match std::mem::replace(&mut state.backing, PixelBacking::Disposed) {
        PixelBacking::Raw(data) => Ok(data),
        _ => Ok(Vec::new()),
    }
}

impl ProGpuBitmap {
    fn decode_ico(file: &[u8]) -> io::Result<Self> {
        let count = u16::from_le_bytes([file[4], file[5]]) as usize;
        let dir_end = 6usize.saturating_add(count.saturating_mul(16));
        if dir_end > file.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "the ICO directory is truncated"));
        }
        let mut entries = Vec::with_capacity(count);
        for i in 0..count {
            let off = 6 + i * 16;
            let w = if file[off] == 0 { 256u32 } else { u32::from(file[off]) };
            let h = if file[off + 1] == 0 { 256u32 } else { u32::from(file[off + 1]) };
            let bpp = u16::from_le_bytes([file[off + 6], file[off + 7]]);
            let size = u32::from_le_bytes([file[off + 8], file[off + 9], file[off + 10], file[off + 11]]) as usize;
            let data_off = u32::from_le_bytes([file[off + 12], file[off + 13], file[off + 14], file[off + 15]]) as usize;
            if size > 0 && data_off.checked_add(size).is_some_and(|end| end <= file.len()) {
                entries.push((w.saturating_mul(h), bpp, size, w, h, data_off));
            }
        }
        entries.sort_by_key(|entry| std::cmp::Reverse((entry.0, entry.1, entry.2)));
        let mut last_err = None;
        for &(_, _, size, w, h, data_off) in &entries {
            let slice = &file[data_off..data_off + size];
            let decoded = if slice.starts_with(PNG_SIGNATURE) {
                Self::decode_raster(slice)
            } else {
                decode_ico_dib(slice, w, h, Self::decode_raster)
            };
            match decoded {
                Ok(bitmap) => return Ok(bitmap),
                Err(err) => last_err = Some(err),
            }
        }
        Err(last_err.unwrap_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "the ICO contains no decodable image")))
    }

    /// The bitmap of an image file: `RGBA8888` pixels that are not premultiplied, at 96 dpi.
    /// Recognises PNG, JPEG, GIF (the first frame), BMP, ICO/CUR containers, and WBMP. Another
    /// format is `Unsupported`, a damaged file is `InvalidData`.
    pub fn decode(file: &[u8]) -> io::Result<Self> {
        let mut bitmap = if is_ico_or_cur(file) {
            Self::decode_ico(file)?
        } else if wbmp_header(file).is_some() {
            Self::decode_wbmp(file)?
        } else {
            Self::decode_raster(file)?
        };
        bitmap.mutable = false;
        {
            let mut state = bitmap.pixels.state();
            state.mutable = false;
            let raw_len = state.raw_len();
            // Retain the compact encoded stream when it is <= 25% of raw RGBA size so uploading to
            // the GPU can immediately release the uncompressed CPU buffer at 0 ms cost.
            if !file.is_empty() && raw_len > 0 && file.len().saturating_mul(4) <= raw_len {
                state.cold_encoded = Some(Arc::from(file));
            }
        }
        Ok(bitmap)
    }

    fn decode_wbmp(file: &[u8]) -> io::Result<Self> {
        let (width, height, offset) = wbmp_header(file)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "the WBMP header is invalid"))?;
        let rgba_bytes = width.checked_mul(height).and_then(|n| n.checked_mul(4)).unwrap_or(usize::MAX);
        if width > i32::MAX as usize || height > i32::MAX as usize || rgba_bytes > DECODED_BYTES_LIMIT {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!("a WBMP of {width} x {height} pixels is too large")));
        }
        let mut raw = vec![0u8; rgba_bytes];
        let row_bytes = width * 4;
        let src_row_bytes = width.div_ceil(8);
        for (y, row) in file[offset..].chunks_exact(src_row_bytes).take(height).enumerate() {
            let dst_row = &mut raw[y * row_bytes..y * row_bytes + row_bytes];
            for x in 0..width {
                let v = if (row[x / 8] & (0x80 >> (x % 8))) != 0 { 255 } else { 0 };
                let dst = x * 4;
                dst_row[dst] = v;
                dst_row[dst + 1] = v;
                dst_row[dst + 2] = v;
                dst_row[dst + 3] = 255;
            }
        }
        Ok(Self::from_owned_rgba8(
            raw,
            PixelSize::new(width as i32, height as i32),
            Vector::new(96.0, 96.0),
            AlphaFormat::Unpremul,
            false,
        ))
    }

    fn decode_raster(file: &[u8]) -> io::Result<Self> {
        use progpu_native_sys::image::*;
        let (mut format, mut width, mut height, mut size, mut error) = (0u32, 0u32, 0u32, 0usize, 0u32);
        // SAFETY: `file` is a live slice and every out pointer is a live local.
        let read = unsafe { progpu_native_image_read_size(file.as_ptr(), file.len(), &mut format, &mut width, &mut height, &mut size, &mut error) };
        if read == 0 {
            if format == PROGPU_NATIVE_IMAGE_FORMAT_UNKNOWN {
                return Err(unsupported_codec("decoding an image that is not a PNG, JPEG, GIF, BMP, ICO or WBMP"));
            }
            if error == PROGPU_NATIVE_IMAGE_ERROR_UNSUPPORTED_FORMAT {
                return Err(unsupported_codec(&format!("decoding this kind of {}", format_name(format))));
            }
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!("the {} could not be decoded (image error {error})", format_name(format))));
        }
        let name = format_name(format);
        if width > i32::MAX as u32 || height > i32::MAX as u32 || size > DECODED_BYTES_LIMIT || size != width as usize * height as usize * 4 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!("a {name} of {width} x {height} pixels is too large")));
        }
        let mut raw = vec![0u8; size];
        // SAFETY: `file` is a live slice, and `raw` is `size` bytes, which the decoder is told.
        if unsafe { progpu_native_image_decode_rgba(file.as_ptr(), file.len(), raw.as_mut_ptr(), raw.len(), &mut error) } == 0 {
            if error == PROGPU_NATIVE_IMAGE_ERROR_UNSUPPORTED_FORMAT {
                // A variant of the format the module does not read (an arithmetic-coded JPEG, say).
                return Err(unsupported_codec(&format!("decoding this kind of {name}")));
            }
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!("the {name} could not be decoded (image error {error})")));
        }
        Ok(Self::from_owned_rgba8(
            raw,
            PixelSize::new(width as i32, height as i32),
            Vector::new(96.0, 96.0),
            AlphaFormat::Unpremul,
            false,
        ))
    }
}

/// Parses a WBMP type-0 header (`width`, `height`, `pixel_offset`) when `bytes` is a complete WBMP.
fn wbmp_header(bytes: &[u8]) -> Option<(usize, usize, usize)> {
    if bytes.len() < 4 || bytes[0] != 0 || (bytes[1] & 0x9f) != 0 {
        return None;
    }
    let mut offset = 2usize;
    let mut read_uintvar = || {
        let mut value = 0usize;
        loop {
            let byte = *bytes.get(offset)?;
            offset += 1;
            value = (value << 7) | usize::from(byte & 0x7f);
            if value > usize::from(u16::MAX) {
                return None;
            }
            if (byte & 0x80) == 0 {
                return Some(value);
            }
        }
    };
    let (width, height) = (read_uintvar()?, read_uintvar()?);
    let expected = width.div_ceil(8).checked_mul(height).and_then(|n| offset.checked_add(n))?;
    (width > 0 && height > 0 && bytes.len() == expected).then_some((width, height, offset))
}

/// A lock of the pixels of a bitmap. Pins `PixelBacking::Raw` in place for the lock's lifetime so
/// `address()` stays sound, and disposing or dropping advances the version for mutable bitmaps.
struct BitmapLock {
    pixels: Arc<Pixels>,
    size: PixelSize,
    row_bytes: usize,
    dpi: Vector,
    format: PixelFormat,
    alpha_format: AlphaFormat,
    mutable: bool,
    disposed: AtomicBool,
}

impl ILockedFramebuffer for BitmapLock {
    fn address(&self) -> *mut u8 {
        // The buffer is pinned as `PixelBacking::Raw` while `pin_count > 0` (this lock is alive).
        let mut state = self.pixels.state();
        state.materialize_raw_in_place().as_mut_ptr()
    }

    fn with_data(&self, access: &mut dyn FnMut(&mut [u8])) {
        let mut state = self.pixels.state();
        access(state.materialize_raw_in_place());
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

    fn dispose(&self) {
        if !self.disposed.swap(true, Ordering::AcqRel) {
            {
                let mut state = self.pixels.state();
                state.pin_count = state.pin_count.saturating_sub(1);
                if state.pin_count == 0 && state.disposed {
                    state.backing = PixelBacking::Disposed;
                }
            }
            if self.mutable {
                self.pixels.version.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

impl Drop for BitmapLock {
    fn drop(&mut self) {
        self.dispose();
    }
}

impl IReadableBitmapImpl for ProGpuBitmap {
    fn format(&self) -> Option<PixelFormat> {
        Some(self.format)
    }

    fn alpha_format(&self) -> Option<AlphaFormat> {
        Some(self.alpha_format)
    }

    fn lock(&self) -> Rc<dyn ILockedFramebuffer> {
        {
            let mut state = self.pixels.state();
            state.materialize_raw_in_place();
            state.pin_count = state.pin_count.saturating_add(1);
        }
        Rc::new(BitmapLock {
            pixels: self.pixels.clone(),
            size: self.size,
            row_bytes: self.row_bytes,
            dpi: self.dpi,
            format: self.format,
            alpha_format: self.alpha_format,
            mutable: self.mutable,
            disposed: AtomicBool::new(false),
        })
    }
}

impl IWriteableBitmapImpl for ProGpuBitmap {}

/// Premultiplied `RGBA` pixels of a frame written into pixels of `format` and `alpha_format`
/// (rows of `row_bytes`). False for a format the backend does not write.
pub(crate) fn write_frame(
    frame: &[u8],
    width: usize,
    height: usize,
    target: &mut [u8],
    row_bytes: usize,
    format: PixelFormat,
    alpha_format: AlphaFormat,
) -> bool {
    let bpp = bytes_per_pixel(format);
    if !is_supported(format) || row_bytes < width * bpp || frame.len() < width * height * 4 {
        return false;
    }
    if height > 0 && target.len() < row_bytes * (height - 1) + width * bpp {
        return false;
    }
    if format == PixelFormat::RGB565 {
        for row in 0..height {
            let source = &frame[row * width * 4..(row + 1) * width * 4];
            let destination = &mut target[row * row_bytes..row * row_bytes + width * 2];
            for (pixel, out) in source.as_chunks::<4>().0.iter().zip(destination.as_chunks_mut::<2>().0.iter_mut()) {
                let v = ((u16::from(pixel[0]) >> 3) << 11) | ((u16::from(pixel[1]) >> 2) << 5) | (u16::from(pixel[2]) >> 3);
                out.copy_from_slice(&v.to_le_bytes());
            }
        }
        return true;
    }
    let bgra = format == PixelFormat::BGRA8888;
    for row in 0..height {
        let source = &frame[row * width * 4..(row + 1) * width * 4];
        let destination = &mut target[row * row_bytes..row * row_bytes + width * 4];
        for (pixel, out) in source.as_chunks::<4>().0.iter().zip(destination.as_chunks_mut::<4>().0.iter_mut()) {
            let (mut r, mut g, mut b, mut a) = (pixel[0], pixel[1], pixel[2], pixel[3]);
            match alpha_format {
                AlphaFormat::Premul => {}
                AlphaFormat::Unpremul => {
                    if a != 0 && a != 255 {
                        let straight = |value: u8| ((value as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
                        (r, g, b) = (straight(r), straight(g), straight(b));
                    }
                }
                AlphaFormat::Opaque => a = 255,
            }
            if bgra {
                out.copy_from_slice(&[b, g, r, a]);
            } else {
                out.copy_from_slice(&[r, g, b, a]);
            }
        }
    }
    true
}

impl IRenderTargetBitmapImpl for ProGpuBitmap {
    /// A context drawing over the content of the bitmap: the frame is rendered on the device of
    /// the calling thread and read back into the pixels.
    fn create_drawing_context(&self) -> Box<dyn IDrawingContextImpl> {
        #[cfg(target_os = "emscripten")]
        let gpu = {
            // In multi-threaded browser builds the JS-WebGPU bridge lives on the render worker
            // thread. Avoid creating a dead engine against an absent bridge on the UI thread.
            if unsafe { progpu_native_sys::browser::progpu_native_browser_bridge_is_ready() } == 0 {
                notes::note_once(
                    "browser-rtb-no-bridge",
                    "render-target bitmap drawing in the browser requires an active WebGPU bridge on the calling thread",
                );
                None
            } else {
                default_gpu()
            }
        };
        #[cfg(not(target_os = "emscripten"))]
        let gpu = default_gpu();
        let (width, height) = (self.size.width.max(1) as u32, self.size.height.max(1) as u32);
        let (pixels, size, row_bytes, format, alpha_format) = (self.pixels.clone(), self.size, self.row_bytes, self.format, self.alpha_format);
        let target = gpu.clone();
        let backdrop_info = gpu
            .as_ref()
            .and_then(|g| g.offscreen().cloned().map(|engine| (engine, GpuTexture::new(g.device(), width, height))));
        let target_texture = backdrop_info.as_ref().map(|(_, tex)| tex.clone());
        let mut context = ProGpuDrawingContext::with_gpu(
            SceneBuilder::new(),
            gpu,
            Some(Box::new(move |mut recording| {
                let Some(gpu) = target else { return };
                let Some(engine) = gpu.offscreen() else { return };
                let texture = target_texture.unwrap_or_else(|| GpuTexture::new(gpu.device(), width, height));
                match recording.render(engine, texture.view(), width, height, false) {
                    Ok(()) => {
                        let frame = texture.read();
                        let mut state = pixels.state();
                        let data = state.materialize_raw_in_place();
                        if write_frame(&frame, size.width.max(0) as usize, size.height.max(0) as usize, data, row_bytes, format, alpha_format) {
                            pixels.version.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    Err(error) => notes::failure(&format!("a render-target bitmap was not drawn: {error}")),
                }
            })),
        )
        .with_viewport(self.size);
        if let Some((engine, tex)) = backdrop_info {
            context = context.with_backdrop_target(tex, engine, false);
        }
        // What was drawn before stays under what is drawn now.
        if self.version() != 0 {
            let all = Rect::new(0.0, 0.0, self.size.width as f64, self.size.height as f64);
            context.draw_bitmap(self, 1.0, all, all);
        }
        // The drawing is scaled to the DPI of the bitmap, as the Skia backend scales it.
        context.scale_drawing(Vector::new(self.dpi.x / 96.0, self.dpi.y / 96.0));
        Box::new(context)
    }
}
