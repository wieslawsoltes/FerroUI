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
use ferroui_base::media::imaging::BitmapEncoderOptions;
use ferroui_base::platform::{
    AlphaFormat, IBitmapImpl, IDrawingContextImpl, IDrawingContextLayerImpl, PixelFormat, SharedBitmapImpl,
};
use ferroui_base::{PixelSize, Rect, Vector};
#[cfg(target_os = "emscripten")]
use progpu_native_sys::webgpu::{WGPUTextureFormat_BGRA8Unorm, WGPUTextureFormat_RGBA8Unorm};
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
    size: PixelSize,
    dpi: Vector,
    failed: Cell<bool>,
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
                size,
                dpi,
                failed: Cell::new(false),
            }),
        }
    }

    /// A backing layer matching `format` (`BGRA8Unorm` or `RGBA8Unorm`) for direct
    /// `copyTextureToTexture` presentation onto the browser WebGPU swapchain using one shared
    /// engine instead of rendering through an `RGBA8` offscreen engine and blitting on a second
    /// swapchain engine.
    #[cfg(target_os = "emscripten")]
    pub(crate) fn new_with_format(gpu: Option<Rc<Gpu>>, size: PixelSize, dpi: Vector, format: TargetFormat) -> Self {
        let wgpu_format = match format {
            TargetFormat::Rgba8 => WGPUTextureFormat_RGBA8Unorm,
            TargetFormat::Bgra8 => WGPUTextureFormat_BGRA8Unorm,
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
                size,
                dpi,
                failed: Cell::new(false),
            }),
        }
    }

    /// The texture of the layer, if it has a device.
    pub(crate) fn texture(&self) -> Option<&Rc<GpuTexture>> {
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
        self.inner.texture.as_ref().map_or(0, |texture| texture.version() as i32)
    }

    /// The content of the layer, read back, encoded.
    fn save(&self, stream: &mut dyn io::Write, options: &BitmapEncoderOptions) -> io::Result<()> {
        let Some(texture) = &self.inner.texture else {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "a layer without a device has no content to encode"));
        };
        let (width, height) = (texture.width(), texture.height());
        #[cfg(target_os = "emscripten")]
        let format = match self.inner.format {
            TargetFormat::Rgba8 => PixelFormat::RGBA8888,
            TargetFormat::Bgra8 => PixelFormat::BGRA8888,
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
        progpu_ctx.try_set_browser_present_copy(texture.clone(), self.inner.format)
    }

    fn is_corrupted(&self) -> bool {
        self.inner.failed.get()
    }

    fn create_drawing_context(&self) -> Box<dyn IDrawingContextImpl> {
        let scene = self.inner.scene.borrow_mut().take().unwrap_or_default();
        let inner = self.inner.clone();
        let ctx = ProGpuDrawingContext::with_gpu(
            scene,
            self.inner.gpu.clone(),
            Some(Box::new(move |mut recording| {
                if let (Some(gpu), Some(texture)) = (&inner.gpu, &inner.texture) {
                    #[cfg(target_os = "emscripten")]
                    let engine = gpu.engine_for_format(inner.format);
                    #[cfg(not(target_os = "emscripten"))]
                    let engine = gpu.offscreen();
                    if let Some(engine) = engine {
                        match recording.render(engine, texture.view(), texture.width(), texture.height(), true) {
                            Ok(()) => texture.changed(),
                            Err(error) => {
                                inner.failed.set(true);
                                notes::failure(&format!("a layer was not drawn: {error}"));
                            }
                        }
                    }
                }
                *inner.scene.borrow_mut() = Some(recording.scene);
            })),
        )
        .with_viewport(self.inner.size);
        #[cfg(target_os = "emscripten")]
        let ctx = ctx.with_target_format(self.inner.format);
        Box::new(ctx)
    }

    fn create_shared_snapshot(&self) -> Arc<SharedBitmapImpl> {
        let size = self.inner.size;
        #[cfg(target_os = "emscripten")]
        let format = match self.inner.format {
            TargetFormat::Rgba8 => PixelFormat::RGBA8888,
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
}
