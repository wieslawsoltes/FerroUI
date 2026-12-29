//! Standalone [`Bitmap`] wrapper over [`SharedBitmapImpl`] with RGBA upload,
//! PNG/image decoding, PNG encoding, and safe reference-counted lifetime management.

use crate::error::{RenderError, Result};
use crate::renderer::Renderer;
use crate::target::PixelBuffer;
use ferroui_geometry::{PixelSize, Size, Vector};
use ferroui_graphics_contracts::{AlphaFormat, PixelFormat};
use ferroui_platform_core::utilities::RefCounted;
use ferroui_rendering_contracts::media::imaging::{
    Bitmap as ContractBitmap, BitmapEncoderOptions, PngBitmapEncoderOptions,
};
use ferroui_rendering_contracts::{IBitmapImpl, SharedBitmapImpl};
use std::fmt;
use std::io::{Cursor, Write};
use std::ops::Deref;
use std::sync::Arc;

/// Immutable standalone 2D bitmap image wrapping a backend [`SharedBitmapImpl`].
///
/// Cheaply cloneable and `Send + Sync`; underlying backend resources are disposed
/// automatically once the last clone (including any [`ImageBrush`](crate::ImageBrush)
/// referencing this bitmap) is dropped.
pub struct Bitmap {
    inner: Arc<SharedBitmapImpl>,
    counted: RefCounted<SharedBitmapImpl>,
}

impl Clone for Bitmap {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
            counted: self.counted.clone_ref(),
        }
    }
}

impl fmt::Debug for Bitmap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bitmap")
            .field("pixel_size", &self.pixel_size())
            .field("dpi", &self.dpi())
            .finish()
    }
}

impl Bitmap {
    /// Wraps a backend [`SharedBitmapImpl`] in a managed [`Bitmap`].
    pub fn from_raw(inner: Arc<SharedBitmapImpl>) -> Self {
        let temp = ContractBitmap::from_impl(Arc::clone(&inner));
        let counted = temp.platform_impl().clone_ref();
        drop(temp);
        Self { inner, counted }
    }

    /// Creates a [`Bitmap`] from straight (unpremultiplied) RGBA8888 pixel data at 96 DPI.
    ///
    /// `stride` is the number of bytes per row (`stride >= width * 4`) and
    /// `rgba.len()` must be at least `stride * height`. If the active rendering backend
    /// does not natively support `RGBA8888`, pixels are automatically transcoded to
    /// premultiplied `BGRA8888`.
    pub fn from_rgba(
        renderer: &Renderer,
        width: u32,
        height: u32,
        stride: usize,
        rgba: &[u8],
    ) -> Result<Self> {
        let (width_i32, height_i32, stride_i32) = validate_pixel_buffer(width, height, stride, 4, rgba.len())?;
        let pixel_size = PixelSize::new(width_i32, height_i32);
        let dpi = Vector::new(96.0, 96.0);
        let ri = renderer.render_interface();

        if ri.is_supported_bitmap_pixel_format(PixelFormat::RGBA8888) {
            let raw = ri.load_bitmap_from_pixels(
                PixelFormat::RGBA8888,
                AlphaFormat::Unpremul,
                rgba,
                pixel_size,
                dpi,
                stride_i32,
            );
            return Ok(Self::from_raw(raw));
        }

        // Transcode straight RGBA8888 -> premultiplied BGRA8888 for BGRA-only backends (e.g. Direct2D).
        let row_bytes = (width as usize) * 4;
        let mut bgra = vec![0u8; row_bytes * (height as usize)];
        for y in 0..(height as usize) {
            let src_row = &rgba[y * stride..y * stride + row_bytes];
            let dst_row = &mut bgra[y * row_bytes..(y + 1) * row_bytes];
            for (src, dst) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                let a = u16::from(src[3]);
                let premul = |c: u8| -> u8 { ((u16::from(c) * a + 127) / 255) as u8 };
                dst[0] = premul(src[2]);
                dst[1] = premul(src[1]);
                dst[2] = premul(src[0]);
                dst[3] = src[3];
            }
        }
        let raw = ri.load_bitmap_from_pixels(
            PixelFormat::BGRA8888,
            AlphaFormat::Premul,
            &bgra,
            pixel_size,
            dpi,
            row_bytes as i32,
        );
        Ok(Self::from_raw(raw))
    }

    /// Creates a [`Bitmap`] from raw pixel data with explicit [`PixelFormat`], [`AlphaFormat`], and DPI.
    #[allow(clippy::too_many_arguments)]
    pub fn from_pixels(
        renderer: &Renderer,
        format: PixelFormat,
        alpha_format: AlphaFormat,
        width: u32,
        height: u32,
        stride: usize,
        dpi: Vector,
        data: &[u8],
    ) -> Result<Self> {
        let bpp = ((format.bits_per_pixel() as usize) + 7) / 8;
        let (width_i32, height_i32, stride_i32) = validate_pixel_buffer(width, height, stride, bpp.max(1), data.len())?;
        let raw = renderer.render_interface().load_bitmap_from_pixels(
            format,
            alpha_format,
            data,
            PixelSize::new(width_i32, height_i32),
            dpi,
            stride_i32,
        );
        Ok(Self::from_raw(raw))
    }

    /// Decodes an encoded image (PNG, JPEG, WebP, BMP, etc. as supported by the backend) from bytes.
    pub fn decode(renderer: &Renderer, bytes: &[u8]) -> Result<Self> {
        let mut cursor = Cursor::new(bytes);
        let raw = renderer.render_interface().load_bitmap(&mut cursor)?;
        Ok(Self::from_raw(raw))
    }

    /// Encodes this bitmap as PNG bytes in memory.
    pub fn encode_png(&self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.write_png(&mut bytes)?;
        Ok(bytes)
    }

    /// Encodes this bitmap as PNG into `writer`.
    pub fn write_png(&self, writer: &mut dyn Write) -> Result<()> {
        let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
        self.inner.save(writer, &options)?;
        Ok(())
    }

    /// Logical size of the bitmap in device-independent pixels (DIPs), accounting for [`dpi`](Self::dpi).
    pub fn size(&self) -> Size {
        self.inner.pixel_size().to_size_with_dpi_vector(self.inner.dpi())
    }

    /// Physical pixel dimensions of the bitmap.
    pub fn pixel_size(&self) -> PixelSize {
        self.inner.pixel_size()
    }

    /// Dots-per-inch (DPI) of the bitmap (`96.0, 96.0` = 1:1 with logical DIPs).
    pub fn dpi(&self) -> Vector {
        self.inner.dpi()
    }

    /// Copies the bitmap's CPU-readable pixel data into a [`PixelBuffer`] when supported by the backend.
    pub fn read_pixels(&self) -> Option<PixelBuffer> {
        let readable = self.inner.as_readable_bitmap()?;
        let fb = readable.lock();
        let size = fb.size();
        let stride = fb.row_bytes().max(0) as usize;
        let format = fb.format();
        let alpha_format = fb.alpha_format();
        let mut pixels = Vec::new();
        fb.with_data(&mut |bytes| {
            pixels.extend_from_slice(bytes);
        });
        fb.dispose();
        Some(PixelBuffer {
            width: size.width.max(0) as u32,
            height: size.height.max(0) as u32,
            stride,
            format,
            alpha_format,
            pixels,
        })
    }

    /// Returns a shared contract [`ContractBitmap`] sharing this bitmap's reference count
    /// (for interop with [`ImmutableImageBrush`](ferroui_rendering_contracts::media::immutable::ImmutableImageBrush)).
    pub fn to_contract_bitmap(&self) -> ContractBitmap {
        ContractBitmap::from_ref(&self.counted)
    }

    /// Escape hatch exposing the underlying `Arc<SharedBitmapImpl>`.
    pub fn raw(&self) -> &Arc<SharedBitmapImpl> {
        &self.inner
    }

    /// Returns a trait-object reference to the underlying [`IBitmapImpl`].
    pub fn as_impl(&self) -> &dyn IBitmapImpl {
        &*self.inner
    }
}

impl Deref for Bitmap {
    type Target = dyn IBitmapImpl;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &*self.inner
    }
}

fn validate_pixel_buffer(
    width: u32,
    height: u32,
    stride: usize,
    bytes_per_pixel: usize,
    len: usize,
) -> Result<(i32, i32, i32)> {
    if width == 0 || height == 0 {
        return Err(RenderError::InvalidArgument(
            "bitmap width and height must both be greater than zero".to_string(),
        ));
    }
    let width_i32 = i32::try_from(width)
        .map_err(|_| RenderError::InvalidArgument(format!("bitmap width {width} exceeds i32::MAX")))?;
    let height_i32 = i32::try_from(height)
        .map_err(|_| RenderError::InvalidArgument(format!("bitmap height {height} exceeds i32::MAX")))?;
    let min_stride = (width as usize)
        .checked_mul(bytes_per_pixel)
        .ok_or_else(|| RenderError::InvalidArgument("bitmap row stride overflow".to_string()))?;
    if stride < min_stride {
        return Err(RenderError::InvalidArgument(format!(
            "bitmap stride {stride} is smaller than minimum row size {min_stride}"
        )));
    }
    let stride_i32 = i32::try_from(stride)
        .map_err(|_| RenderError::InvalidArgument(format!("bitmap stride {stride} exceeds i32::MAX")))?;
    let required = stride
        .checked_mul(height as usize)
        .ok_or_else(|| RenderError::InvalidArgument("bitmap buffer byte length overflow".to_string()))?;
    if len < required {
        return Err(RenderError::InvalidArgument(format!(
            "bitmap pixel buffer too small: expected at least {required} bytes, got {len}"
        )));
    }
    Ok((width_i32, height_i32, stride_i32))
}
