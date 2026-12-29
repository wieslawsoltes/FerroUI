//! The Metal render target of a view: the drawables of its layer.

use super::{MetalDevice, MetalDrawingSession, SharedLayer, SurfaceShared};
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurfaceRenderTarget;
use ferroui_graphics_contracts::platform::PlatformGraphicsContextLostError;
use ferroui_geometry::PixelSize;
use ferroui_metal::{IMetalDevice, IMetalPlatformSurfaceRenderTarget, IMetalPlatformSurfaceRenderingSession};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_core_foundation::CGSize;
use objc2_foundation::NSThread;
use objc2_metal::{MTLCommandBuffer, MTLCommandQueue};
use objc2_quartz_core::CATransaction;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

/// The Metal render target of a view.
pub struct MetalRenderTarget {
    layer: Arc<SharedLayer>,
    device: Rc<dyn IMetalDevice>,
    shared: Arc<SurfaceShared>,
    last_layout: Cell<Option<(PixelSize, f64)>>,
    last_framebuffer_only: Cell<Option<bool>>,
}

impl MetalRenderTarget {
    pub(crate) fn new(layer: Arc<SharedLayer>, device: Rc<dyn IMetalDevice>, shared: Arc<SurfaceShared>) -> Self {
        Self { layer, device, shared, last_layout: Cell::new(None), last_framebuffer_only: Cell::new(None) }
    }

    /// The layout the next frame is drawn for: the size in pixels and the
    /// scaling of the last layout of the view.
    pub fn pending_layout(&self) -> (PixelSize, f64) {
        self.shared.pending_layout()
    }

    /// Sets the layout the next frame is drawn for. The reference's view
    /// sets it on its render target; the view of the port sets it in the
    /// state it shares with its surface (`layoutSubviews`), which is where
    /// this writes too.
    pub fn set_pending_layout(&self, value: (PixelSize, f64)) {
        self.shared.set_pending_layout(value);
    }
}

impl IPlatformRenderSurfaceRenderTarget for MetalRenderTarget {
    fn state(&self) -> ferroui_graphics_contracts::platform::PlatformRenderTargetState {
        let (size, _) = self.pending_layout();
        if size.width <= 0 || size.height <= 0 {
            return ferroui_graphics_contracts::platform::PlatformRenderTargetState::NOT_READY_TRY_LATER;
        }
        // Cooperative resize guard (matches macOS `IsReadyForCurrentThread()`): while the layer is
        // in synchronous main-thread transaction presentation (`presentsWithTransaction == true`),
        // only the main thread may acquire drawables; the render thread waits for the deferred
        // main-queue teardown so it never races a resize transaction (#2325).
        if !NSThread::isMainThread_class() && self.layer.0.presentsWithTransaction() {
            return ferroui_graphics_contracts::platform::PlatformRenderTargetState::NOT_READY_TRY_LATER;
        }
        ferroui_graphics_contracts::platform::PlatformRenderTargetState::READY
    }
}

impl IMetalPlatformSurfaceRenderTarget for MetalRenderTarget {
    /// # Panics
    /// Panics with the message of a lost graphics context when the layer
    /// gives no drawable.
    ///
    /// A frame begun on the main thread is the synchronous frame of a layout of the view
    /// (`layoutSubviews` paints): the work the render thread has queued is finished first, the
    /// layer is given the size of the new layout and the frame is presented with the current Core
    /// Animation transaction (`presentsWithTransaction`), the one that gives the view its new
    /// bounds, so the two appear together. The frames of the render thread are presented
    /// asynchronously, as before. The same as the Metal render target of macOS.
    fn begin_rendering(&self) -> Rc<dyn IMetalPlatformSurfaceRenderingSession> {
        self.shared.frame_begun();
        let (size, scaling) = self.pending_layout();
        let on_main_thread = NSThread::isMainThread_class();
        let layout_changed = self.last_layout.get() != Some((size, scaling));
        if !on_main_thread {
            self.shared.mark_off_thread_render();
        }
        // Only drain prior render-thread work when an off-thread frame has actually been submitted
        // since the last main-thread drain (avoids synchronous empty-command-buffer GPU stalls).
        if on_main_thread && self.shared.take_off_thread_render() {
            if let Some(buffer) = metal_queue(&self.device).and_then(|queue| queue.commandBuffer()) {
                buffer.commit();
                buffer.waitUntilCompleted();
            }
        }
        let transaction_gen = if layout_changed || on_main_thread {
            let gen = if on_main_thread { Some(self.shared.bump_transaction_generation()) } else { None };
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            if layout_changed {
                self.last_layout.set(Some((size, scaling)));
                let drawable_size = CGSize { width: f64::from(size.width), height: f64::from(size.height) };
                self.layer.0.setDrawableSize(drawable_size);
                if scaling > 0.0 {
                    self.layer.0.setContentsScale(scaling);
                }
            }
            if on_main_thread {
                self.layer.0.setPresentsWithTransaction(true);
            }
            CATransaction::commit();
            gen
        } else {
            None
        };

        // A frame whose pixels are asked for is drawn to a texture that
        // can be read back; restore `framebufferOnly = true` on subsequent normal frames
        // so tile-based framebuffer compression stays enabled. Cache the state to skip
        // redundant Objective-C setter calls on steady frames.
        let capturable = self.shared.capture_requested();
        if self.last_framebuffer_only.get() != Some(!capturable) {
            self.layer.0.setFramebufferOnly(!capturable);
            self.last_framebuffer_only.set(Some(!capturable));
        }

        let Some(drawable) = self.layer.0.nextDrawable() else {
            if on_main_thread {
                self.layer.0.setPresentsWithTransaction(false);
            }
            panic!("{}", PlatformGraphicsContextLostError);
        };
        Rc::new(MetalDrawingSession::new(
            self.device.clone(),
            drawable,
            size,
            scaling,
            self.shared.clone(),
            capturable,
            transaction_gen.map(|gen| (self.layer.clone(), gen)),
        ))
    }

    fn dispose(&self) {}
}

/// The command queue of the device, when it is the device of this backend.
fn metal_queue(device: &Rc<dyn IMetalDevice>) -> Option<Retained<ProtocolObject<dyn MTLCommandQueue>>> {
    device.as_any().downcast_ref::<MetalDevice>().map(MetalDevice::queue)
}
