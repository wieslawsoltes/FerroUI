//! The layers of the backend: offscreen targets on the device a drawing context draws into and
//! another scene of the same device samples (the layer of the compositor, the intermediate
//! surfaces of visual brushes and effects).

use crate::bitmap::{encode, ProGpuBitmap};
use crate::drawing_context::ProGpuDrawingContext;
use crate::gpu::{Gpu, GpuTexture};
use crate::notes;
use crate::scene::SceneBuilder;
use ferroui_rendering_contracts::media::imaging::BitmapEncoderOptions;
use ferroui_rendering_contracts::platform::{
    AlphaFormat, IBitmapImpl, IDrawingContextImpl, IDrawingContextLayerImpl, PixelFormat, SharedBitmapImpl,
};
use ferroui_rendering_contracts::{PixelSize, Rect, Vector};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::io;
use std::rc::Rc;
use std::sync::Arc;

struct Inner {
    gpu: Option<Rc<Gpu>>,
    texture: Option<Rc<GpuTexture>>,
    /// The builder of the layer's scenes, reused across its frames.
    scene: RefCell<Option<SceneBuilder>>,
    size: PixelSize,
    dpi: Vector,
    frame_target_scaling: Option<Rc<Cell<f64>>>,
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
            if let Some(engine) = gpu.offscreen() {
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
                scene: RefCell::new(None),
                size,
                dpi,
                frame_target_scaling,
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
        encode(&texture.read(), width, height, width as usize * 4, PixelFormat::RGBA8888, AlphaFormat::Premul, stream, options)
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
                    if let Some(engine) = gpu.offscreen() {
                        match recording.render(engine, texture.view(), Some(texture.raw()), texture.width(), texture.height(), true) {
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
            })),
        )
        .with_viewport(self.inner.size);
        let ctx = if let Some(scaling) = &self.inner.frame_target_scaling {
            ctx.with_frame_target_scaling(scaling.clone())
        } else {
            ctx
        };
        Box::new(ctx)
    }

    fn create_shared_snapshot(&self) -> Arc<SharedBitmapImpl> {
        let size = self.inner.size;
        let bitmap = ProGpuBitmap::new(size, self.inner.dpi, PixelFormat::RGBA8888, AlphaFormat::Premul);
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

#[cfg(test)]
mod affinity_tests {
    use super::*;
    use crate::ProGpuPlatformRenderInterface;
    use ferroui_rendering_contracts::platform::IPlatformRenderInterface;

    #[test]
    fn backend_name_and_layer_affinity_contract() {
        let iface = ProGpuPlatformRenderInterface::new();
        assert_eq!(iface.backend_name(), "ProGPU.Rust");

        let size = PixelSize::new(32, 16);
        let dpi = Vector::new(96.0, 96.0);
        let layer = ProGpuLayer::new(None, size, dpi);
        let affinity = layer
            .as_layer_with_render_context_affinity()
            .expect("ProGpuLayer exposes render context affinity interface");
        assert!(!affinity.has_render_context_affinity());
        let snap = affinity.create_non_affined_snapshot();
        assert_eq!(snap.pixel_size(), size);
        assert_eq!(snap.dpi(), dpi);
    }
}

