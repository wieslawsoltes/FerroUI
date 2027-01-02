//! The layers of the backend: offscreen targets on the device a drawing context draws into and
//! another scene of the same device samples (the layer of the compositor, the intermediate
//! surfaces of visual brushes and effects).

use crate::bitmap::{encode, ProGpuBitmap};
#[cfg(target_os = "emscripten")]
use crate::device::TargetFormat;
use crate::drawing_context::ProGpuDrawingContext;
use crate::gpu::{Gpu, GpuTexture};
use crate::notes;
use crate::scene::SceneBuilder;
use ferroui_rendering_contracts::media::imaging::BitmapEncoderOptions;
use ferroui_rendering_contracts::platform::{
    AlphaFormat, IBitmapImpl, IDrawingContextImpl, IDrawingContextLayerImpl, PixelFormat, SharedBitmapImpl,
};
use ferroui_rendering_contracts::{PixelSize, Rect, Vector};
#[cfg(target_os = "emscripten")]
use progpu_native_sys::webgpu::{
    WGPUTexture, WGPUTextureFormat_BGRA8Unorm, WGPUTextureFormat_RGBA8Unorm, WGPUTextureView,
};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::io;
use std::rc::Rc;
use std::sync::Arc;

struct Inner {
    gpu: Option<Rc<Gpu>>,
    texture: Option<Rc<GpuTexture>>,
    #[cfg(target_os = "emscripten")]
    format: TargetFormat,
    /// The builder of the layer's scenes, reused across its frames.
    scene: RefCell<Option<SceneBuilder>>,
    /// On browser WebGPU, defers rendering the recorded scene until either `blit_replacing`
    /// fuses it with the swapchain present copy into a single command buffer (`set_present_copy`),
    /// or another consumer reads/samples the layer texture. Enabled only for swapchain backing
    /// layers; temporary layers render immediately on `dispose()` so callers observe `is_corrupted`.
    #[cfg(target_os = "emscripten")]
    pending_recording: RefCell<Option<crate::gpu::Recording>>,
    #[cfg(target_os = "emscripten")]
    defer_present: bool,
    size: PixelSize,
    dpi: Vector,
    frame_target_scaling: Option<Rc<Cell<f64>>>,
    failed: Cell<bool>,
}

#[cfg(target_os = "emscripten")]
impl Inner {
    fn flush_pending_with_present(&self, present_dst: Option<(WGPUTexture, WGPUTextureView, u32, u32)>) {
        let Some(mut recording) = self.pending_recording.borrow_mut().take() else {
            if let (Some((dst_tex, dst_view, dst_w, dst_h)), Some(gpu), Some(texture)) =
                (present_dst, &self.gpu, &self.texture)
            {
                let copy_w = dst_w.min(texture.width());
                let copy_h = dst_h.min(texture.height());
                let needs_clear = dst_w > texture.width() || dst_h > texture.height();
                if needs_clear {
                    gpu.device().copy_texture_cleared(texture.raw(), dst_tex, dst_view, copy_w, copy_h);
                } else if copy_w > 0 && copy_h > 0 {
                    gpu.device().copy_texture(texture.raw(), dst_tex, copy_w, copy_h);
                }
            }
            return;
        };
        if let (Some(gpu), Some(texture)) = (&self.gpu, &self.texture) {
            if let Some(engine) = gpu.engine_for_format(self.format) {
                let (tw, th) = (texture.width(), texture.height());
                let mut deferred_resize_copy: Option<(WGPUTexture, WGPUTextureView, u32, u32, bool)> = None;
                if let Some((dst_tex, dst_view, dst_w, dst_h)) = present_dst {
                    if dst_w == tw && dst_h == th {
                        engine.set_present_copy(texture.raw(), dst_tex);
                    } else {
                        deferred_resize_copy =
                            Some((dst_tex, dst_view, dst_w.min(tw), dst_h.min(th), dst_w > tw || dst_h > th));
                    }
                }
                match recording.render(engine, texture.view(), tw, th, true) {
                    Ok(()) => {
                        self.failed.set(false);
                        texture.changed();
                        if let Some((dst_tex, dst_view, cw, ch, needs_clear)) = deferred_resize_copy {
                            if needs_clear {
                                gpu.device().copy_texture_cleared(texture.raw(), dst_tex, dst_view, cw, ch);
                            } else if cw > 0 && ch > 0 {
                                gpu.device().copy_texture(texture.raw(), dst_tex, cw, ch);
                            }
                        }
                    }
                    Err(error) => {
                        engine.clear_present_copy();
                        self.failed.set(true);
                        notes::failure(&format!("a layer was not drawn: {error}"));
                    }
                }
            }
        }
        *self.scene.borrow_mut() = Some(recording.scene);
    }
}

/// A layer: a texture of the device with premultiplied content. A frame drawn into it goes over
/// its content (a clear replaces it), so the layer of the compositor keeps what a frame does not
/// redraw.
///
/// The frames of all layers of a context render with one engine, which keeps one scene: a layer
/// sends its scene with every frame. A scene that samples the layer samples its content at the
/// time that scene is rendered.
pub struct ProGpuLayer {
    inner: Rc<Inner>,
}

impl Drop for Inner {
    /// Releases the engine's retained scene when the layer is dropped so GPU buffers are reclaimed.
    fn drop(&mut self) {
        #[cfg(target_os = "emscripten")]
        if let Some(pending) = self.pending_recording.get_mut().take() {
            *self.scene.get_mut() = Some(pending.scene);
        }
        if let (Some(gpu), Some(scene)) = (&self.gpu, self.scene.get_mut()) {
            #[cfg(target_os = "emscripten")]
            let engine = gpu.engine_for_format(self.format);
            #[cfg(not(target_os = "emscripten"))]
            let engine = gpu.offscreen();
            if let Some(engine) = engine {
                engine.release_scene(scene.scene_id());
            }
        }
    }
}

impl ProGpuLayer {
    /// A layer of `size` pixels on the device of `gpu`. Without a device the layer records and
    /// draws nothing.
    pub(crate) fn new(gpu: Option<Rc<Gpu>>, size: PixelSize, dpi: Vector) -> Self {
        Self::new_with_scaling(gpu, size, dpi, None)
    }

    pub(crate) fn new_with_scaling(
        gpu: Option<Rc<Gpu>>,
        size: PixelSize,
        dpi: Vector,
        frame_target_scaling: Option<Rc<Cell<f64>>>,
    ) -> Self {
        let texture = gpu
            .as_ref()
            .filter(|gpu| gpu.offscreen().is_some())
            .map(|gpu| GpuTexture::new(gpu.device(), size.width.max(1) as u32, size.height.max(1) as u32));
        ProGpuLayer {
            inner: Rc::new(Inner {
                gpu,
                texture,
                #[cfg(target_os = "emscripten")]
                format: TargetFormat::Rgba8,
                scene: RefCell::new(None),
                #[cfg(target_os = "emscripten")]
                pending_recording: RefCell::new(None),
                #[cfg(target_os = "emscripten")]
                defer_present: false,
                size,
                dpi,
                frame_target_scaling,
                failed: Cell::new(false),
            }),
        }
    }

    /// A backing layer matching `format` (`BGRA8Unorm` or `RGBA8Unorm`) for direct
    /// `copyTextureToTexture` presentation onto the browser WebGPU swapchain using one shared
    /// engine instead of rendering through an `RGBA8` offscreen engine and blitting on a second
    /// swapchain engine.
    #[cfg(target_os = "emscripten")]
    pub(crate) fn new_with_format(
        gpu: Option<Rc<Gpu>>,
        size: PixelSize,
        dpi: Vector,
        format: TargetFormat,
        frame_target_scaling: Option<Rc<Cell<f64>>>,
    ) -> Self {
        let wgpu_format = match format {
            TargetFormat::Rgba8 => WGPUTextureFormat_RGBA8Unorm,
            TargetFormat::Bgra8 => WGPUTextureFormat_BGRA8Unorm,
            TargetFormat::Rgba16Float | TargetFormat::Rgb10A2Unorm => format.texture_format(),
        };
        let texture = gpu
            .as_ref()
            .filter(|gpu| gpu.engine_for_format(format).is_some())
            .map(|gpu| GpuTexture::new_with_format(gpu.device(), size.width.max(1) as u32, size.height.max(1) as u32, wgpu_format));
        ProGpuLayer {
            inner: Rc::new(Inner {
                gpu,
                texture,
                format,
                scene: RefCell::new(None),
                pending_recording: RefCell::new(None),
                defer_present: true,
                size,
                dpi,
                frame_target_scaling,
                failed: Cell::new(false),
            }),
        }
    }

    /// The texture of the layer, if it has a device and its last render succeeded.
    pub(crate) fn texture(&self) -> Option<&Rc<GpuTexture>> {
        #[cfg(target_os = "emscripten")]
        self.inner.flush_pending_with_present(None);
        if self.inner.failed.get() {
            return None;
        }
        self.inner.texture.as_ref()
    }
}

impl IBitmapImpl for ProGpuLayer {
    fn dpi(&self) -> Vector {
        self.inner.dpi
    }

    fn pixel_size(&self) -> PixelSize {
        self.inner.size
    }

    fn version(&self) -> i32 {
        #[cfg(target_os = "emscripten")]
        self.inner.flush_pending_with_present(None);
        self.inner.texture.as_ref().map_or(0, |texture| texture.version() as i32)
    }

    /// The content of the layer, read back, encoded.
    fn save(&self, stream: &mut dyn io::Write, options: &BitmapEncoderOptions) -> io::Result<()> {
        #[cfg(target_os = "emscripten")]
        self.inner.flush_pending_with_present(None);
        let Some(texture) = &self.inner.texture else {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "a layer without a device has no content to encode"));
        };
        let (width, height) = (texture.width(), texture.height());
        #[cfg(target_os = "emscripten")]
        let format = match self.inner.format {
            TargetFormat::Rgba8 => PixelFormat::RGBA8888,
            TargetFormat::Bgra8 => PixelFormat::BGRA8888,
            TargetFormat::Rgba16Float | TargetFormat::Rgb10A2Unorm => {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "CPU 8-bit bitmap encoding is unsupported for HDR16F/RGB10A2 layers",
                ));
            }
        };
        #[cfg(not(target_os = "emscripten"))]
        let format = PixelFormat::RGBA8888;
        encode(&texture.read(), width, height, width as usize * 4, format, AlphaFormat::Premul, stream, options)
    }

    fn dispose(&self) {}

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDrawingContextLayerImpl for ProGpuLayer {
    fn blit(&self, context: &mut dyn IDrawingContextImpl) {
        #[cfg(target_os = "emscripten")]
        self.inner.flush_pending_with_present(None);
        let all = Rect::new(0.0, 0.0, self.inner.size.width as f64, self.inner.size.height as f64);
        context.draw_bitmap(self, 1.0, all, all);
    }

    fn can_blit(&self) -> bool {
        true
    }

    #[cfg(target_os = "emscripten")]
    fn blit_replacing(&self, context: &mut dyn IDrawingContextImpl) -> bool {
        let Some(progpu_ctx) = context.as_any_mut().downcast_mut::<ProGpuDrawingContext>() else {
            return false;
        };
        let Some(texture) = self.inner.texture.as_ref() else {
            return false;
        };
        if self.inner.pending_recording.borrow().is_some() {
            let inner = self.inner.clone();
            return progpu_ctx.try_set_browser_present_copy(
                crate::gpu::BrowserPresentBlit::RenderAndCopy(
                    texture.clone(),
                    Box::new(move |dst_tex, dst_view, dst_w, dst_h| {
                        inner.flush_pending_with_present(Some((dst_tex, dst_view, dst_w, dst_h)));
                    }),
                ),
                self.inner.format,
            );
        }
        progpu_ctx.try_set_browser_present_copy(
            crate::gpu::BrowserPresentBlit::Copy(texture.clone()),
            self.inner.format,
        )
    }

    fn is_corrupted(&self) -> bool {
        #[cfg(target_os = "emscripten")]
        self.inner.flush_pending_with_present(None);
        self.inner.failed.get()
    }

    fn create_drawing_context(&self) -> Box<dyn IDrawingContextImpl> {
        #[cfg(target_os = "emscripten")]
        self.inner.flush_pending_with_present(None);
        let scene = self.inner.scene.borrow_mut().take().unwrap_or_default();
        let inner = self.inner.clone();
        let ctx = ProGpuDrawingContext::with_gpu(
            scene,
            self.inner.gpu.clone(),
            Some(Box::new(move |recording| {
                #[cfg(target_os = "emscripten")]
                {
                    *inner.pending_recording.borrow_mut() = Some(recording);
                    if !inner.defer_present {
                        inner.flush_pending_with_present(None);
                    }
                }
                #[cfg(not(target_os = "emscripten"))]
                {
                    let mut recording = recording;
                    if let (Some(gpu), Some(texture)) = (&inner.gpu, &inner.texture) {
                        if let Some(engine) = gpu.offscreen() {
                            match recording.render(engine, texture.view(), texture.width(), texture.height(), true) {
                                Ok(()) => {
                                    inner.failed.set(false);
                                    texture.changed();
                                }
                                Err(error) => {
                                    inner.failed.set(true);
                                    notes::failure(&format!("a layer was not drawn: {error}"));
                                }
                            }
                        }
                    }
                    *inner.scene.borrow_mut() = Some(recording.scene);
                }
            })),
        )
        .with_viewport(self.inner.size);
        let ctx = if let Some(scaling) = &self.inner.frame_target_scaling {
            ctx.with_frame_target_scaling(scaling.clone())
        } else {
            ctx
        };
        #[cfg(target_os = "emscripten")]
        let ctx = ctx.with_target_format(self.inner.format);
        Box::new(ctx)
    }

    fn create_shared_snapshot(&self) -> Arc<SharedBitmapImpl> {
        #[cfg(target_os = "emscripten")]
        self.inner.flush_pending_with_present(None);
        let size = self.inner.size;
        #[cfg(target_os = "emscripten")]
        let format = match self.inner.format {
            TargetFormat::Rgba8 | TargetFormat::Rgba16Float | TargetFormat::Rgb10A2Unorm => {
                PixelFormat::RGBA8888
            }
            TargetFormat::Bgra8 => PixelFormat::BGRA8888,
        };
        #[cfg(not(target_os = "emscripten"))]
        let format = PixelFormat::RGBA8888;
        let bitmap = ProGpuBitmap::new(size, self.inner.dpi, format, AlphaFormat::Premul);
        if let Some(texture) = &self.inner.texture {
            if texture.width() == size.width as u32 && texture.height() == size.height as u32 {
                bitmap.set_pixels(&texture.read());
            }
        }
        Arc::new(bitmap)
    }

    fn as_layer_with_render_context_affinity(
        &self,
    ) -> Option<&dyn ferroui_rendering_contracts::platform::IDrawingContextLayerWithRenderContextAffinityImpl> {
        Some(self)
    }
}

impl ferroui_rendering_contracts::platform::IDrawingContextLayerWithRenderContextAffinityImpl for ProGpuLayer {
    fn has_render_context_affinity(&self) -> bool {
        self.inner.gpu.is_some() && self.inner.texture.is_some()
    }

    fn create_non_affined_snapshot(&self) -> Arc<SharedBitmapImpl> {
        self.create_shared_snapshot()
    }
}
