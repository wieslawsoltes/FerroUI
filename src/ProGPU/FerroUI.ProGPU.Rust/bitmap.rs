//! Pure-Rust bitmaps for `ferroui-progpu-rust`: PNG/JPEG encoding and PNG/JPEG/GIF/BMP decoding
//! via `progpu::image::native_codec` (zero C++ FFI).

use crate::drawing_context::ProGpuDrawingContext;
use crate::gpu::{default_gpu, GpuTexture};
use crate::notes;
use crate::scene::SceneBuilder;
use ferroui_rendering_contracts::media::imaging::{BitmapEncoderOptions, CompressionLevel};
use ferroui_rendering_contracts::platform::{
    AlphaFormat, IBitmapImpl, IDrawingContextImpl, ILockedFramebuffer, IReadableBitmapImpl,
    IRenderTargetBitmapImpl, IWriteableBitmapImpl, PixelFormat,
};
use ferroui_rendering_contracts::{PixelSize, Rect, Vector};
use progpu::image::native_codec::{
    decode_raster_image_rgba, encode_jpeg_rgba, encode_png_rgba, raster_image_size,
    NativeImageError, NativeImageFormat, PngCompression,
};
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

struct Pixels {
    state: Mutex<PixelState>,
    version: AtomicI32,
}

impl Pixels {
    fn state(&self) -> MutexGuard<'_, PixelState> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }
}

#[cfg(not(target_os = "emscripten"))]
fn enqueue_qoi_compaction(weak: std::sync::Weak<Pixels>) {
    use std::sync::mpsc::{self, SyncSender};
    static COMPACTOR: OnceLock<SyncSender<std::sync::Weak<Pixels>>> = OnceLock::new();
    let tx = COMPACTOR.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<std::sync::Weak<Pixels>>(256);
        let _ = std::thread::Builder::new()
            .name("ferroui-progpu-rust-qoi".into())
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

/// A bitmap of pixels in memory: `RGBA8888`, `BGRA8888`, or `RGB565`.
pub struct ProGpuBitmap {
    id: u64,
    size: PixelSize,
    dpi: Vector,
    format: PixelFormat,
    alpha_format: AlphaFormat,
    row_bytes: usize,
    mutable: bool,
    retired: AtomicBool,
    pixels: Arc<Pixels>,
}

pub(crate) fn is_supported(format: PixelFormat) -> bool {
    format == PixelFormat::RGBA8888
        || format == PixelFormat::BGRA8888
        || format == PixelFormat::RGB565
}

fn bytes_per_pixel(format: PixelFormat) -> usize {
    if format == PixelFormat::RGB565 { 2 } else { 4 }
}

pub(crate) fn rgb565_to_rgba8888(
    src: &[u8],
    width: usize,
    height: usize,
    row_bytes: usize,
) -> Vec<u8> {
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
    pub fn new(
        size: PixelSize,
        dpi: Vector,
        format: PixelFormat,
        alpha_format: AlphaFormat,
    ) -> Self {
        let format = if is_supported(format) {
            format
        } else {
            PixelFormat::RGBA8888
        };
        let (width, height) = (size.width.max(0) as usize, size.height.max(0) as usize);
        let row_bytes = width * bytes_per_pixel(format);
        Self {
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

    pub(crate) fn from_owned_rgba8(
        data: Vec<u8>,
        size: PixelSize,
        dpi: Vector,
        alpha_format: AlphaFormat,
        mutable: bool,
    ) -> Self {
        let (width, height) = (size.width.max(0) as usize, size.height.max(0) as usize);
        let row_bytes = width * 4;
        Self {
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

    pub(crate) fn is_mutable(&self) -> bool {
        self.mutable
    }

    pub fn from_pixels(
        format: PixelFormat,
        alpha_format: AlphaFormat,
        data: &[u8],
        size: PixelSize,
        dpi: Vector,
        stride: i32,
    ) -> Option<Self> {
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
            pixels[row * row_bytes..(row + 1) * row_bytes]
                .copy_from_slice(&data[row * stride..row * stride + row_bytes]);
        }
        Some(Self {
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

    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    pub fn row_bytes(&self) -> usize {
        self.row_bytes
    }

    pub fn pixel_format(&self) -> PixelFormat {
        self.format
    }

    pub fn pixel_alpha_format(&self) -> AlphaFormat {
        self.alpha_format
    }

    pub fn with_pixels<R>(&self, read: impl FnOnce(&[u8]) -> R) -> R {
        self.with_pixels_for_upload(read)
    }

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

    pub(crate) fn set_pixels(&self, data: &[u8]) {
        let mut state = self.pixels.state();
        let pixels = state.materialize_raw_in_place();
        if pixels.len() == data.len() {
            pixels.copy_from_slice(data);
            self.pixels.version.fetch_add(1, Ordering::Relaxed);
        }
    }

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

    /// Decodes PNG, JPEG, GIF, BMP, ICO/CUR, or WBMP containers using `progpu::image` (100% pure Rust).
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
        let format = progpu::image::native_codec::detect_image_format(file);
        if format == NativeImageFormat::Png {
            let decoder = progpu::image::PngDecoder::new(file).map_err(|err| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("PNG header could not be decoded: {err:?}"),
                )
            })?;
            let req = decoder.requirements();
            if req.width > i32::MAX as u32
                || req.height > i32::MAX as u32
                || req.rgba_bytes > DECODED_BYTES_LIMIT
                || req.rgba_bytes != req.width as usize * req.height as usize * 4
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("a PNG of {} x {} pixels is too large", req.width, req.height),
                ));
            }
            let mut raw = vec![0u8; req.rgba_bytes];
            let mut compressed = vec![0u8; req.compressed_bytes];
            let mut filtered = vec![0u8; req.filtered_bytes];
            decoder
                .decode_rgba_into(&mut compressed, &mut filtered, &mut raw)
                .map_err(|err| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("the PNG could not be decoded: {err:?}"),
                    )
                })?;
            return Ok(Self::from_owned_rgba8(
                raw,
                PixelSize::new(req.width as i32, req.height as i32),
                Vector::new(96.0, 96.0),
                AlphaFormat::Unpremul,
                false,
            ));
        }

        let info = match raster_image_size(file) {
            Ok(info) => info,
            Err(NativeImageError::UnsupportedFormat | NativeImageError::InvalidSignature) => {
                let what = if format == NativeImageFormat::Unknown {
                    "decoding an image that is not a PNG, JPEG, GIF, BMP, ICO or WBMP".to_owned()
                } else {
                    format!("decoding this kind of {}", format_name(format))
                };
                return Err(unsupported_codec(&what));
            }
            Err(err) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("image header could not be decoded: {err}"),
                ));
            }
        };
        let name = format_name(info.format);
        let size_bytes = info.rgba_bytes;
        if info.width > i32::MAX as u32
            || info.height > i32::MAX as u32
            || size_bytes > DECODED_BYTES_LIMIT
            || size_bytes != info.width as usize * info.height as usize * 4
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("a {name} of {} x {} pixels is too large", info.width, info.height),
            ));
        }
        let mut raw = vec![0u8; size_bytes];
        if let Err(err) = decode_raster_image_rgba(file, &mut raw) {
            if err == NativeImageError::UnsupportedFormat {
                return Err(unsupported_codec(&format!("decoding this kind of {name}")));
            }
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the {name} could not be decoded: {err}"),
            ));
        }
        Ok(Self::from_owned_rgba8(
            raw,
            PixelSize::new(info.width as i32, info.height as i32),
            Vector::new(96.0, 96.0),
            AlphaFormat::Unpremul,
            false,
        ))
    }
}

fn decode_file_to_raw_rgba(file: &[u8]) -> io::Result<Vec<u8>> {
    let bitmap = if is_ico_or_cur(file) {
        ProGpuBitmap::decode_ico(file)?
    } else {
        ProGpuBitmap::decode_raster(file)?
    };
    bitmap.retired.store(true, Ordering::Release);
    let mut state = bitmap.pixels.state();
    match std::mem::replace(&mut state.backing, PixelBacking::Disposed) {
        PixelBacking::Raw(data) => Ok(data),
        _ => Ok(Vec::new()),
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

const DECODED_BYTES_LIMIT: usize = 1 << 30;

fn format_name(format: NativeImageFormat) -> &'static str {
    match format {
        NativeImageFormat::Png => "PNG",
        NativeImageFormat::Jpeg => "JPEG",
        NativeImageFormat::Gif => "GIF",
        NativeImageFormat::Bmp => "BMP",
        NativeImageFormat::Unknown => "image",
    }
}

pub(crate) fn unsupported_codec(what: &str) -> io::Error {
    let message =
        format!("{what} is not in the image module of ProGPU, which reads PNG, JPEG, GIF, BMP, ICO and WBMP");
    notes::note_once_quiet("image-codec", &message);
    io::Error::new(io::ErrorKind::Unsupported, message)
}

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
    let bpp = bytes_per_pixel(format);
    if width == 0
        || height == 0
        || !is_supported(format)
        || row_bytes < width as usize * bpp
        || pixels.len() < row_bytes * (height as usize - 1) + width as usize * bpp
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the bitmap has no pixels to encode",
        ));
    }
    let straight = matches!(options, BitmapEncoderOptions::Png(_));
    let rgba = if format == PixelFormat::RGB565 {
        rgb565_to_rgba8888(pixels, width as usize, height as usize, row_bytes)
    } else {
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for row in 0..height as usize {
            for pixel in pixels[row * row_bytes..row * row_bytes + width as usize * 4].as_chunks::<4>().0
            {
                let (r, g, b, a) = if format == PixelFormat::BGRA8888 {
                    (pixel[2], pixel[1], pixel[0], pixel[3])
                } else {
                    (pixel[0], pixel[1], pixel[2], pixel[3])
                };
                let a = if alpha_format == AlphaFormat::Opaque { 255 } else { a };
                let scale = |value: u8| match (alpha_format, straight) {
                    (AlphaFormat::Premul, true) if a != 0 && a != 255 => {
                        ((value as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8
                    }
                    (AlphaFormat::Unpremul, false) => ((value as u32 * a as u32 + 127) / 255) as u8,
                    _ => value,
                };
                rgba.extend_from_slice(&[scale(r), scale(g), scale(b), a]);
            }
        }
        rgba
    };

    let encoded = match options {
        BitmapEncoderOptions::Png(opts) => {
            let level = match opts.compression_level {
                CompressionLevel::NoCompression => PngCompression::None,
                CompressionLevel::Fastest => PngCompression::Fastest,
                CompressionLevel::Optimal => PngCompression::Optimal,
                CompressionLevel::SmallestSize => PngCompression::Smallest,
            };
            encode_png_rgba(&rgba, width, height, level)
                .map_err(|e| io::Error::other(format!("PNG encode failed: {e}")))?
        }
        BitmapEncoderOptions::Jpeg(opts) => {
            if !(0..=100).contains(&opts.quality) {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "Unknown quality"));
            }
            if width > u16::MAX as u32 || height > u16::MAX as u32 {
                return Err(io::Error::other(
                    "Could not encode image: a JPEG is at most 65535 pixels wide and high",
                ));
            }
            let quality = opts.quality.clamp(1, 100) as u32;
            encode_jpeg_rgba(&rgba, width, height, quality)
                .map_err(|e| io::Error::other(format!("JPEG encode failed: {e}")))?
        }
    };
    stream.write_all(&encoded)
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
        self.with_pixels(|pixels| {
            encode(
                pixels,
                width,
                height,
                self.row_bytes,
                self.format,
                self.alpha_format,
                stream,
                options,
            )
        })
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
                let v = ((u16::from(pixel[0]) >> 3) << 11)
                    | ((u16::from(pixel[1]) >> 2) << 5)
                    | (u16::from(pixel[2]) >> 3);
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
                        let straight =
                            |value: u8| ((value as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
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
    fn create_drawing_context(&self) -> Box<dyn IDrawingContextImpl> {
        let gpu = default_gpu();
        let (width, height) = (self.size.width.max(1) as u32, self.size.height.max(1) as u32);
        let (pixels, size, row_bytes, format, alpha_format) = (
            self.pixels.clone(),
            self.size,
            self.row_bytes,
            self.format,
            self.alpha_format,
        );
        let target = gpu.clone();
        let mut context = ProGpuDrawingContext::with_gpu(
            SceneBuilder::new(),
            gpu,
            Some(Box::new(move |mut recording| {
                let Some(gpu) = target else { return };
                let Some(engine) = gpu.offscreen() else { return };
                let texture = GpuTexture::new(gpu.device(), width, height);
                match recording.render(
                    engine,
                    texture.view(),
                    Some(texture.raw()),
                    width,
                    height,
                    false,
                ) {
                    Ok(()) => {
                        let frame = texture.read();
                        let mut state = pixels.state();
                        let data = state.materialize_raw_in_place();
                        if write_frame(
                            &frame,
                            size.width.max(0) as usize,
                            size.height.max(0) as usize,
                            data,
                            row_bytes,
                            format,
                            alpha_format,
                        ) {
                            pixels.version.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    Err(error) => {
                        notes::failure(&format!("a render-target bitmap was not drawn: {error}"))
                    }
                }
            })),
        )
        .with_viewport(self.size);
        if self.version() != 0 {
            let all = Rect::new(0.0, 0.0, self.size.width as f64, self.size.height as f64);
            context.draw_bitmap(self, 1.0, all, all);
        }
        context.scale_drawing(Vector::new(self.dpi.x / 96.0, self.dpi.y / 96.0));
        Box::new(context)
    }
}
