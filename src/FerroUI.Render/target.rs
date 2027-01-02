//! Offscreen bitmap targets (PNG export + raw pixel readback), window [`Surface`], and [`Frame`].

use crate::canvas::Canvas;
use crate::error::Result;
use crate::renderer::Renderer;
use ferroui_geometry::{PixelSize, Vector};
use ferroui_graphics_contracts::{AlphaFormat, PixelFormat};
use ferroui_rendering_contracts::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_rendering_contracts::{
    IDrawingContextImpl, IRenderTarget, IRenderTargetBitmapImpl, RenderTargetDrawingContextProperties,
    RenderTargetSceneInfo,
};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

/// Owned CPU-accessible pixel buffer returned by [`OffscreenTarget::read_pixels`].
#[derive(Clone, Debug)]
pub struct PixelBuffer {
    pub width: u32,
    pub height: u32,
    pub stride: usize,
    pub format: PixelFormat,
    pub alpha_format: AlphaFormat,
    pub pixels: Vec<u8>,
}

impl PixelBuffer {
    /// Returns the `[R, G, B, A]` pixel at `(x, y)` (converting BGRA -> RGBA when needed).
    pub fn rgba_pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let offset = (y as usize) * self.stride + (x as usize) * 4;
        let slice = self.pixels.get(offset..offset + 4)?;
        if self.format == PixelFormat::BGRA8888 {
            Some([slice[2], slice[1], slice[0], slice[3]])
        } else {
            Some([slice[0], slice[1], slice[2], slice[3]])
        }
    }
}

/// Offscreen 2D render target supporting vector/text drawing, raw pixel readback, and PNG export.
pub struct OffscreenTarget {
    bitmap: Arc<dyn IRenderTargetBitmapImpl>,
    renderer: Renderer,
}

impl OffscreenTarget {
    pub(crate) fn new(bitmap: Arc<dyn IRenderTargetBitmapImpl>, renderer: Renderer) -> Self {
        Self { bitmap, renderer }
    }

    /// Physical pixel dimensions of this offscreen target.
    pub fn pixel_size(&self) -> PixelSize {
        self.bitmap.pixel_size()
    }

    /// DPI of this offscreen target (`96.0, 96.0` = 1 pixel per logical unit).
    pub fn dpi(&self) -> Vector {
        self.bitmap.dpi()
    }

    /// Opens a drawing context onto this offscreen target, runs `draw`, and flushes it.
    pub fn draw<R>(&self, draw: impl FnOnce(&mut Canvas<'_>) -> R) -> R {
        let mut ctx = self.bitmap.create_drawing_context();
        let result = {
            let mut canvas = Canvas::new(&mut *ctx, &self.renderer);
            draw(&mut canvas)
        };
        ctx.dispose();
        result
    }

    /// Locks the underlying framebuffer and copies out the raw pixel buffer.
    pub fn read_pixels(&self) -> PixelBuffer {
        let fb = self.bitmap.lock();
        let size = fb.size();
        let stride = fb.row_bytes().max(0) as usize;
        let format = fb.format();
        let alpha_format = fb.alpha_format();
        let mut pixels = Vec::new();
        fb.with_data(&mut |bytes| {
            pixels.extend_from_slice(bytes);
        });
        fb.dispose();
        PixelBuffer {
            width: size.width.max(0) as u32,
            height: size.height.max(0) as u32,
            stride,
            format,
            alpha_format,
            pixels,
        }
    }

    /// Encodes the offscreen image as PNG bytes in memory.
    pub fn encode_png(&self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.write_png(&mut bytes)?;
        Ok(bytes)
    }

    /// Encodes the offscreen image as PNG into `writer`.
    pub fn write_png(&self, writer: &mut dyn Write) -> Result<()> {
        let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
        self.bitmap.save(writer, &options)?;
        Ok(())
    }

    /// Saves the offscreen image directly to a PNG file at `path`.
    pub fn save_png(&self, path: impl AsRef<Path>) -> Result<()> {
        let file = File::create(path)?;
        let mut writer = BufWriter::new(file);
        self.write_png(&mut writer)?;
        writer.flush()?;
        Ok(())
    }

    /// Escape hatch exposing the raw [`IRenderTargetBitmapImpl`].
    pub fn raw_bitmap(&self) -> &Arc<dyn IRenderTargetBitmapImpl> {
        &self.bitmap
    }
}

/// Active frame acquired from a [`Surface`]; dropping or calling [`present`](Self::present) submits it.
pub struct Frame<'a> {
    ctx: Box<dyn IDrawingContextImpl>,
    properties: RenderTargetDrawingContextProperties,
    renderer: &'a Renderer,
    scale_factor: f64,
    presented: bool,
}

impl<'a> Frame<'a> {
    /// Returns an ergonomic [`Canvas`] bound to this frame's drawing context in logical DIP coordinates.
    pub fn canvas(&mut self) -> Canvas<'_> {
        Canvas::new_scaled(&mut *self.ctx, self.renderer, self.scale_factor)
    }

    /// Render target properties reported when this frame began (e.g. whether previous frame is retained).
    pub fn properties(&self) -> &RenderTargetDrawingContextProperties {
        &self.properties
    }

    /// Escape hatch returning direct mutable access to the underlying [`IDrawingContextImpl`].
    pub fn raw_context(&mut self) -> &mut dyn IDrawingContextImpl {
        &mut *self.ctx
    }

    /// Flushes and presents the frame to the underlying surface.
    pub fn present(mut self) {
        if !self.presented {
            self.presented = true;
            self.ctx.dispose();
        }
    }
}

impl Drop for Frame<'_> {
    fn drop(&mut self) {
        if !self.presented {
            self.presented = true;
            self.ctx.dispose();
        }
    }
}

/// Presentable render surface bound to native platform surfaces (e.g. a `ferroui-window::Window`).
pub struct Surface {
    render_target: Rc<dyn IRenderTarget>,
    renderer: Renderer,
    physical_size: PixelSize,
    scale_factor: f64,
}

impl Surface {
    pub(crate) fn new(
        render_target: Rc<dyn IRenderTarget>,
        renderer: Renderer,
        physical_size: PixelSize,
        scale_factor: f64,
    ) -> Self {
        Self { render_target, renderer, physical_size, scale_factor }
    }

    /// Updates the tracked physical pixel size and HiDPI scale factor used for subsequent frames.
    pub fn resize(&mut self, physical_size: PixelSize, scale_factor: f64) {
        self.physical_size = physical_size;
        self.scale_factor = scale_factor;
    }

    /// Physical pixel size of this surface.
    pub fn physical_size(&self) -> PixelSize {
        self.physical_size
    }

    /// Scale factor (HiDPI multiplier) of this surface.
    pub fn scale_factor(&self) -> f64 {
        self.scale_factor
    }

    /// Begins a new frame on this surface.
    pub fn begin_frame(&self) -> Result<Frame<'_>> {
        let scene_info = RenderTargetSceneInfo::new(
            self.physical_size,
            self.scale_factor,
            ferroui_graphics_contracts::platform::CompositionTransparencyLevel::default(),
        );
        let (ctx, properties) = self.render_target.try_create_drawing_context(&scene_info)?;
        Ok(Frame { ctx, properties, renderer: &self.renderer, scale_factor: self.scale_factor, presented: false })
    }

    /// Convenience helper that begins a frame, runs `draw`, and presents it.
    pub fn draw<R>(&self, draw: impl FnOnce(&mut Canvas<'_>) -> R) -> Result<R> {
        let mut frame = self.begin_frame()?;
        let result = {
            let mut canvas = frame.canvas();
            draw(&mut canvas)
        };
        frame.present();
        Ok(result)
    }

    /// Escape hatch exposing the underlying [`IRenderTarget`].
    pub fn raw_render_target(&self) -> &Rc<dyn IRenderTarget> {
        &self.render_target
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        self.render_target.dispose();
    }
}
