//! The Metal device of a platform as the device of the GPU modes, and the
//! surface of a top-level as their render target.
//!
//! The platform hands out a Metal device with its command queue and, for
//! each frame, a session with the texture of the drawable of the layer
//! (`ferroui_metal`); it presents the drawable itself when the session is
//! disposed, with a command buffer of its queue. The GPU modes therefore
//! draw with a `wgpu` device that is made **over that Metal device**
//! (`Adapter::create_device_from_hal`), into the texture of each session
//! wrapped as a texture of the device (`Device::create_texture_from_hal`),
//! and not with a surface of `wgpu` over the layer:
//!
//! * the layer is not part of the contract: its size, its drawables and
//!   its presentation (with a transaction while the window is resized) are
//!   the platform's, and a surface of `wgpu` would configure the layer and
//!   present on its own;
//! * the device belongs to the graphics context the compositor created on
//!   the thread that renders, like the Graphite context of the Skia
//!   backend, and ends with it.
//!
//! **The device draws with a command queue of its own, not with the queue
//! of the platform.** A command queue of Metal holds a number of command
//! buffers that are not complete (64 unless the queue was made with
//! another number, as the platform makes its queue), and the one who asks
//! for one more waits until one completes. `wgpu` makes a command buffer
//! for every render pass of a command encoder and commits none of them
//! before the encoder is submitted, and the hybrid renderer needs a pass
//! and more for every layer inside another: on the queue of the platform a
//! frame with two dozen nested layers or opacity masks waited for a command
//! buffer that could not complete because it was not committed, forever
//! and with the compositor lock held (the test
//! `a_frame_of_many_render_passes_is_drawn`; `wgpu` gives the queues it
//! makes itself 4096, for this reason). The queue of the device is made
//! with that number.
//!
//! Two queues are not ordered against each other. The frame is presented
//! by the platform on its queue when the session is disposed; before that
//! the render target orders the queue of the platform after its own
//! ([`VelloMetalGpu::order_platform_after_device`]): its queue signals a
//! shared event behind the frame, and a command buffer of the platform's
//! queue that waits for the event is committed ahead of the presentation.
//! The GPU waits, the processor does not. Without a shared event (or a
//! queue of the platform) the render target waits until the device has
//! **scheduled** what was committed to its own queue (`waitUntilScheduled`
//! on an empty command buffer behind the frame), which is what the platform
//! itself waits for before it presents a frame of the UI thread.
//!
//! This is the one file of the crate with `unsafe`: the raw handles of the
//! contract become objects of `wgpu`.

use crate::gpu::vello_wgpu_device::{block_on, device_descriptor};
use crate::gpu::window_frame::WindowFrames;
use crate::gpu::{with_autorelease_pool, IVelloGpu, VelloWgpuDevice, VelloWgpuDeviceError};
use crate::helpers::pixel_format_helper::scene_size;
use crate::vello_options::VelloRenderingMode;
use crate::vello_platform::VelloPlatform;
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_rendering_contracts::platform::{
    IDrawingContextImpl, IPlatformGraphicsContext, IRenderTarget, PlatformRenderTargetState,
    RenderTargetDrawingContextProperties, RenderTargetError, RenderTargetProperties, RenderTargetSceneInfo,
};
use ferroui_rendering_contracts::{PixelSize, RenderTargetCorruptedError, RenderTargetNotReadyError};
use ferroui_metal::{try_get_metal_surface, IMetalDevice, IMetalPlatformSurfaceRenderTarget};
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTLCommandBuffer, MTLCommandQueue, MTLDevice, MTLEvent, MTLPixelFormat, MTLSharedEvent, MTLTexture, MTLTextureType,
};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Arc;
use wgpu::hal;

fn unavailable(reason: impl Into<String>) -> VelloWgpuDeviceError {
    VelloWgpuDeviceError { reason: reason.into() }
}

/// The command buffers the queue of the device holds that are not
/// complete: what `wgpu` gives the queues it makes itself (`wgpu-hal`,
/// `metal/adapter.rs`, `MAX_COMMAND_BUFFERS`), and from which it refuses to
/// make another.
const COMMAND_BUFFERS: usize = 4096;

/// The GPU of the Vello backend on a Metal device of the platform.
pub struct VelloMetalGpu {
    metal: Rc<dyn IMetalDevice>,
    device: Arc<VelloWgpuDevice>,
    /// The command queue the device draws with: a queue of the Metal device
    /// of the platform that is the backend's own (see the module).
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    /// The command queue of the platform, which presents the frames.
    platform_queue: Option<Retained<ProtocolObject<dyn MTLCommandQueue>>>,
    /// The event the queue of the device signals and the queue of the
    /// platform waits for, and the value it was signaled with last.
    event: Option<Retained<ProtocolObject<dyn MTLSharedEvent>>>,
    signaled: Cell<u64>,
    /// The import of images and shared events of other devices, when the platform's Metal device
    /// can import them.
    external_objects: Option<Rc<crate::gpu::external_objects::VelloExternalObjectsFeature>>,
}

impl VelloMetalGpu {
    /// Makes the `wgpu` device over the Metal device of the platform, with
    /// a command queue of its own.
    ///
    /// Fails when `wgpu` has no adapter for the device or does not accept
    /// it.
    pub fn new(metal: Rc<dyn IMetalDevice>) -> Result<Rc<Self>, VelloWgpuDeviceError> {
        use wgpu::hal::Adapter as _;
        let _ = ferroui_metal::install_default_metal_libraries();
        let raw_device = metal.device();

        // SAFETY: the contract hands out a valid `id<MTLDevice>` (or null),
        // which lives at least as long as the platform device this call
        // borrows; `retain` takes a reference of its own, which the `wgpu`
        // device keeps until it is dropped.
        let mtl_device: Retained<ProtocolObject<dyn MTLDevice>> = unsafe { Retained::retain(raw_device.cast()) }
            .ok_or_else(|| unavailable("the platform has no Metal device"))?;
        // SAFETY: the contract hands out a valid `id<MTLCommandQueue>` of
        // the device (or null), which lives as long as the platform device;
        // `retain` takes a reference of its own.
        let platform_queue: Option<Retained<ProtocolObject<dyn MTLCommandQueue>>> =
            unsafe { Retained::retain(metal.command_queue().cast()) };
        let event = mtl_device.newSharedEvent();
        // A queue of its own, also when the platform has one (see the module): how many command
        // buffers the queue of the platform holds is not part of the contract, and Metal does
        // not say it. On a queue that holds 64, a frame of the hybrid mode with two dozen layers
        // inside each other waits forever for its 65th command buffer (#2030).
        let mtl_queue: Retained<ProtocolObject<dyn MTLCommandQueue>> = mtl_device
            .newCommandQueueWithMaxCommandBufferCount(COMMAND_BUFFERS)
            .ok_or_else(|| unavailable("the Metal device of the platform made no command queue"))?;
        let own_queue = mtl_queue.clone();

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::METAL,
            // Avoid wgpu-hal 31's unconditional Metal ICB startup probe (6 PSOs + 2 synchronous
            // GPU waitUntilCompleted stalls = 40-100 ms); Vello never uses multi-draw ICB lowering.
            flags: wgpu::InstanceFlags::STRICT_WEBGPU_COMPLIANCE,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });

        // The adapter of the device of the platform: the one whose Metal
        // device is the same device of the system.
        let registry_id = mtl_device.registryID();
        let adapter = block_on(instance.enumerate_adapters(wgpu::Backends::METAL))
            .into_iter()
            .find(|adapter| {
                // SAFETY: the adapter is only asked for the identifier of
                // its device; nothing of it is destroyed or kept.
                unsafe { adapter.as_hal::<hal::api::Metal>() }
                    .is_some_and(|adapter| adapter.raw_device().registryID() == registry_id)
            })
            .ok_or_else(|| unavailable("wgpu has no adapter for the Metal device of the platform"))?;

        let descriptor = device_descriptor(&adapter);
        // What `wgpu` itself assumes of the ticks of a timestamp when it
        // opens a device (`wgpu-hal`, `metal/adapter.rs`); the backend asks
        // for no timestamps.
        let timestamp_period = if adapter.get_info().name.starts_with("Intel") { 83.333 } else { 1.0 };

        // Open via the HAL adapter (honoring STRICT_WEBGPU_COMPLIANCE so IcbContext::new is
        // skipped), then substitute Vello's own 4096-slot MTLCommandQueue.
        let hal_device = unsafe {
            let opened = adapter
                .as_hal::<hal::api::Metal>()
                .and_then(|hal_adapter| {
                    hal_adapter
                        .open(descriptor.required_features, &descriptor.required_limits, &descriptor.memory_hints)
                        .ok()
                });
            match opened {
                Some(open) => open.device,
                None => hal::metal::Device::device_from_raw(
                    mtl_device,
                    descriptor.required_features,
                    &descriptor.required_limits,
                ),
            }
        };
        // SAFETY: the queue is a queue of that device: the device made it
        // above.
        let hal_queue = unsafe { hal::metal::Queue::queue_from_raw(mtl_queue, timestamp_period) };

        // SAFETY: `hal_device` wraps the Metal device the adapter was
        // chosen for (the same registry identifier: the same device of the
        // system), and the features of the descriptor are a subset of the
        // adapter's (`device_descriptor`).
        let (device, queue) = unsafe {
            adapter.create_device_from_hal(hal::OpenDevice::<hal::api::Metal> { device: hal_device, queue: hal_queue }, &descriptor)
        }
        .map_err(|error| unavailable(format!("wgpu did not accept the Metal device of the platform ({error})")))?;

        let device = VelloWgpuDevice::new(&adapter, device, queue);
        // Layers and bitmaps of the GPU modes are drawn on this device too.
        device.prefer();

        // The generation of the graphics resources of this device: frames made for an earlier
        // device are refused.
        static GENERATIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let generation = GENERATIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let features: &dyn ferroui_rendering_contracts::platform::IOptionalFeatureProvider = &*metal;
        let external_objects = features.try_get::<dyn ferroui_metal::IMetalExternalObjectsFeature>().map(|inner| {
            Rc::new(crate::gpu::external_objects::VelloExternalObjectsFeature::new(device.clone(), generation, inner))
        });

        Ok(Rc::new(Self {
            metal,
            device,
            queue: own_queue,
            platform_queue,
            event,
            signaled: Cell::new(0),
            external_objects,
        }))
    }

    /// Orders what the platform commits to its queue from now on (the
    /// presentation of a frame) after every command buffer that was
    /// committed to the queue of the device: the queue of the device
    /// signals the shared event with a new value, and the queue of the
    /// platform gets a command buffer that waits for that value. Neither
    /// waits on the processor. Without an event or a queue of the platform,
    /// waits until the device has scheduled what was committed instead
    /// ([`wait_until_scheduled`](Self::wait_until_scheduled)).
    pub fn order_platform_after_device(&self) {
        let (Some(event), Some(platform_queue)) = (&self.event, &self.platform_queue) else {
            self.wait_until_scheduled();
            return;
        };
        autoreleasepool(|_| {
            let value = self.signaled.get() + 1;
            let event: &ProtocolObject<dyn MTLEvent> = ProtocolObject::from_ref(&**event);
            let (Some(signal), Some(wait)) = (self.queue.commandBuffer(), platform_queue.commandBuffer()) else {
                self.wait_until_scheduled();
                return;
            };
            signal.encodeSignalEvent_value(event, value);
            signal.commit();
            wait.encodeWaitForEvent_value(event, value);
            wait.commit();
            self.signaled.set(value);
        });
    }

    /// Waits until the device has scheduled every command buffer that was
    /// committed to its queue: from then on the GPU runs them before what
    /// is scheduled later, on whatever queue, so a drawable they draw to
    /// can be presented. It does not wait for the GPU to run them.
    pub fn wait_until_scheduled(&self) {
        autoreleasepool(|_| {
            // The queue schedules its command buffers in the order they
            // were committed: when an empty one is scheduled, every one
            // before it is.
            if let Some(buffer) = self.queue.commandBuffer() {
                buffer.commit();
                buffer.waitUntilScheduled();
            }
        });
    }

    /// The texture of a session as a texture of the `wgpu` device, or why
    /// it cannot be drawn to.
    fn wrap_texture(&self, raw_texture: *mut c_void) -> Result<wgpu::Texture, String> {
        // SAFETY: the session hands out a valid `id<MTLTexture>` (or null)
        // that it keeps alive until it is disposed; `retain` takes a
        // reference of its own, which the wrapped texture releases when
        // `wgpu` drops it.
        let texture: Retained<ProtocolObject<dyn MTLTexture>> =
            unsafe { Retained::retain(raw_texture.cast()) }.ok_or("the session has no texture")?;

        let format = match texture.pixelFormat() {
            MTLPixelFormat::BGRA8Unorm => wgpu::TextureFormat::Bgra8Unorm,
            MTLPixelFormat::RGBA8Unorm => wgpu::TextureFormat::Rgba8Unorm,
            other => return Err(format!("the texture of the session has the pixel format {other:?}")),
        };
        let size = wgpu::Extent3d {
            width: texture.width() as u32,
            height: texture.height() as u32,
            depth_or_array_layers: 1,
        };
        // The texture of a drawable is a render target and nothing else
        // unless the layer says otherwise; a texture that is more can also
        // be read back.
        let usage = match texture.isFramebufferOnly() {
            true => wgpu::TextureUsages::RENDER_ATTACHMENT,
            false => wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        };

        // SAFETY: the object is a texture, of two dimensions with one
        // layer and one level (what a drawable has), in the format and
        // of the size it was just asked for.
        let hal_texture = unsafe {
            hal::metal::Device::texture_from_raw(
                texture,
                format,
                MTLTextureType::Type2D,
                1,
                1,
                hal::CopyExtent { width: size.width, height: size.height, depth: 1 },
                None,
            )
        };

        let descriptor = wgpu::TextureDescriptor {
            label: Some("FerroUI Vello drawable"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        };

        // SAFETY: the texture is a texture of the Metal device this `wgpu`
        // device was made over (the platform creates the drawables of the
        // render target for the device it was given), it matches the
        // descriptor (above), and a drawable is initialized memory whose
        // content the frame replaces: nothing is read from it before it is
        // cleared.
        Ok(unsafe {
            self.device.device().create_texture_from_hal::<hal::api::Metal>(
                hal_texture,
                &descriptor,
                wgpu::TextureUses::UNINITIALIZED,
            )
        })
    }
}

/// Wraps an `id<MTLTexture>` made outside of the backend (a frame of a video or a camera that
/// the platform imported) as a texture of `device` that is sampled: two dimensions, one layer and
/// one level, `BGRA8Unorm` or `RGBA8Unorm`. The wrapped texture retains the object.
///
/// # Errors
/// When the pointer is null or the texture is of another kind or format.
pub(crate) fn wrap_external_texture(device: &Arc<VelloWgpuDevice>, raw_texture: *mut c_void) -> Result<wgpu::Texture, String> {
    // SAFETY: the platform's imported texture hands out a valid `id<MTLTexture>` (or null) that it
    // keeps alive while it is imported; `retain` takes a reference of its own, which the wrapped
    // texture releases when `wgpu` drops it.
    let texture: Retained<ProtocolObject<dyn MTLTexture>> =
        unsafe { Retained::retain(raw_texture.cast()) }.ok_or("the imported image has no texture")?;
    if texture.textureType() != MTLTextureType::Type2D || texture.mipmapLevelCount() != 1 || texture.sampleCount() != 1 {
        return Err("the imported texture is not a two-dimensional texture of one level and one sample".into());
    }
    let format = match texture.pixelFormat() {
        MTLPixelFormat::BGRA8Unorm => wgpu::TextureFormat::Bgra8Unorm,
        MTLPixelFormat::RGBA8Unorm => wgpu::TextureFormat::Rgba8Unorm,
        other => return Err(format!("the imported texture has the pixel format {other:?}")),
    };
    let size = wgpu::Extent3d { width: texture.width() as u32, height: texture.height() as u32, depth_or_array_layers: 1 };
    // SAFETY: the object is a texture of two dimensions with one layer, one level and one sample,
    // in the format and of the size it was just asked for.
    let hal_texture = unsafe {
        hal::metal::Device::texture_from_raw(
            texture,
            format,
            MTLTextureType::Type2D,
            1,
            1,
            hal::CopyExtent { width: size.width, height: size.height, depth: 1 },
            None,
        )
    };
    let descriptor = wgpu::TextureDescriptor {
        label: Some("FerroUI Vello imported frame"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    };
    // SAFETY: the texture is a texture of the Metal device this `wgpu` device was made over (the
    // platform imports images into the device it hands out), it matches the descriptor, and its
    // content is the producer's frame, which was complete when it was handed over: it is read as
    // initialized memory.
    Ok(unsafe {
        device.device().create_texture_from_hal::<hal::api::Metal>(hal_texture, &descriptor, wgpu::TextureUses::RESOURCE)
    })
}

impl IVelloGpu for VelloMetalGpu {
    fn device(&self) -> &Arc<VelloWgpuDevice> {
        &self.device
    }

    /// The platform's Metal device, the handle wrapping feature of the device, and the external
    /// objects feature of the GPU when the device can import images.
    fn try_get_feature(&self, feature_type: std::any::TypeId) -> Option<Rc<dyn std::any::Any>> {
        use ferroui_rendering_contracts::platform::{
            IExternalObjectsHandleWrapRenderInterfaceContextFeature, IExternalObjectsRenderInterfaceContextFeature,
        };
        if feature_type == std::any::TypeId::of::<dyn IMetalDevice>() {
            return Some(Rc::new(self.metal.clone()));
        }
        if feature_type == std::any::TypeId::of::<dyn IExternalObjectsHandleWrapRenderInterfaceContextFeature>() {
            return self.metal.try_get_feature(feature_type);
        }
        if feature_type == std::any::TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>() {
            let feature: Rc<dyn IExternalObjectsRenderInterfaceContextFeature> = self.external_objects.clone()?;
            return Some(Rc::new(feature));
        }
        None
    }

    fn platform_graphics_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
        self.metal.clone()
    }

    fn try_create_render_target(
        self: Rc<Self>,
        surfaces: &[Arc<dyn IPlatformRenderSurface>],
        rendering_modes: &[VelloRenderingMode],
    ) -> Option<Rc<dyn IRenderTarget>> {
        self.try_create_render_target_with_opacity_save_layer(surfaces, rendering_modes, None)
    }

    fn try_create_render_target_with_opacity_save_layer(
        self: Rc<Self>,
        surfaces: &[Arc<dyn IPlatformRenderSurface>],
        rendering_modes: &[VelloRenderingMode],
        use_opacity_save_layer: Option<bool>,
    ) -> Option<Rc<dyn IRenderTarget>> {
        for surface in surfaces {
            if let Some(metal_surface) = try_get_metal_surface(&**surface) {
                let target = metal_surface.create_metal_render_target(self.metal.clone());
                return Some(Rc::new(VelloMetalRenderTarget::new_with_opacity_save_layer(
                    self,
                    target,
                    rendering_modes.to_vec(),
                    use_opacity_save_layer,
                )));
            }
        }

        None
    }

    fn is_ready_to_create_render_target(&self, surfaces: &[Arc<dyn IPlatformRenderSurface>]) -> bool {
        for surface in surfaces {
            if try_get_metal_surface(&**surface).is_some() {
                return surface.is_ready();
            }
        }

        false
    }

    fn dispose(&self) {
        // The device ends with the last scene that holds it; what the
        // renderers keep on it goes with it.
    }
}

/// The render target of a Metal surface: every frame is a session of the
/// platform, whose texture is given the frame of the window.
///
/// The frame of the window is a surface of the backend that lives from
/// frame to frame ([`WindowFrame`]): a texture of the device in the hybrid
/// and in the GPU mode, pixels in memory in the CPU mode. The render target
/// says that it retains its frame and can be rendered to directly
/// ([`RenderTargetProperties`]), so the compositor draws what changed
/// straight into it, clipped to the dirty rectangles, without a layer of
/// its own in between; the scene of a frame is composed over what the
/// surface holds, and the texture of the drawable, which holds nothing of
/// the frame before, gets a copy of the surface: one pass on the device
/// (for the CPU mode, an upload).
pub struct VelloMetalRenderTarget {
    gpu: Rc<VelloMetalGpu>,
    target: RefCell<Option<Rc<dyn IMetalPlatformSurfaceRenderTarget>>>,
    /// The frame of the window.
    frames: WindowFrames,
}

extern "C" {
    fn pthread_main_np() -> std::os::raw::c_int;
}

impl VelloMetalRenderTarget {
    #[cfg(test)]
    pub(crate) fn new(
        gpu: Rc<VelloMetalGpu>,
        target: Rc<dyn IMetalPlatformSurfaceRenderTarget>,
        rendering_modes: Vec<VelloRenderingMode>,
    ) -> Self {
        Self::new_with_opacity_save_layer(gpu, target, rendering_modes, None)
    }

    fn new_with_opacity_save_layer(
        gpu: Rc<VelloMetalGpu>,
        target: Rc<dyn IMetalPlatformSurfaceRenderTarget>,
        rendering_modes: Vec<VelloRenderingMode>,
        use_opacity_save_layer: Option<bool>,
    ) -> Self {
        let frames = WindowFrames::new(gpu.device.clone(), rendering_modes)
            .with_use_opacity_save_layer(use_opacity_save_layer);
        Self { gpu, target: RefCell::new(Some(target)), frames }
    }

    fn try_begin_frame(
        &self,
    ) -> Result<(Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties), RenderTargetError> {
        if self.gpu.device.is_lost() {
            return Err(RenderTargetCorruptedError::new_with_message("The Vello Metal device was lost.").into());
        }
        let Some(target) = self.target.borrow().clone() else {
            return Err(
                RenderTargetCorruptedError::new_with_message("VelloMetalRenderTarget has been disposed.").into(),
            );
        };
        let state = target.state();
        if state.is_corrupted {
            return Err(RenderTargetCorruptedError::new().into());
        }
        if !state.is_ready {
            return Err(RenderTargetNotReadyError::new().into());
        }

        let frame_start = crate::perf::frame_start();
        // SAFETY: `pthread_main_np` is a standard macOS libc query with no preconditions.
        let on_main_thread = unsafe { pthread_main_np() != 0 };

        // The session is the size of the layer at this moment: a window
        // that was resized gives a larger texture, and the frame of the
        // window is made for the texture.
        let session = target.begin_rendering();
        let scaling = session.scaling();

        if session.is_y_flipped() {
            session.dispose();
            return Err(RenderTargetCorruptedError::new_with_message(
                "The Vello backend does not draw to a Metal surface whose origin is its bottom-left corner",
            )
            .into());
        }

        let raw_texture = session.texture();
        let session_size = session.size();
        if raw_texture.is_null() || session_size.width <= 0 || session_size.height <= 0 {
            session.dispose();
            return Err(RenderTargetNotReadyError::new_with_message("The Metal surface has no drawable.").into());
        }

        let texture = match self.gpu.wrap_texture(raw_texture) {
            Ok(texture) => texture,
            Err(error) => {
                session.dispose();
                return Err(RenderTargetCorruptedError::new_with_message(format!(
                    "Unable to draw to the Metal texture: {error}."
                ))
                .into());
            }
        };

        let pixel_size = PixelSize::new(texture.width() as i32, texture.height() as i32);
        let (width, height) = scene_size(pixel_size);
        let frame = self.frames.frame_for(pixel_size, VelloPlatform::default_dpi() * scaling);
        let properties = RenderTargetDrawingContextProperties { previous_frame_is_retained: frame.has_content() };

        let (gpu, copied) = (self.gpu.clone(), frame.clone());
        let (frame_width, frame_height) = (u32::from(width), u32::from(height));
        let disposables: Vec<Box<dyn FnOnce()>> = vec![
            // The scene was rendered into the frame of the window: the
            // texture of the drawable gets a copy.
            Box::new(move || {
                // Objects of Metal that are autoreleased while the copy is
                // encoded end with it: the thread that renders has no pool
                // of its own.
                with_autorelease_pool(|| {
                    copied.copy_to(&gpu.device, &texture);
                    // The reference of the wrapped texture is given back
                    // before the session presents the drawable.
                    drop(texture);
                });
                // On the main thread (cooperative live resize with `presentsWithTransaction`),
                // ensure the device's own Metal command queue has scheduled the copy before the
                // platform queue calls `[_drawable present]` inside AppKit's `CATransaction`.
                if on_main_thread {
                    gpu.wait_until_scheduled();
                }
                // The platform presents on its own queue: it runs the
                // presentation after the frame.
                gpu.order_platform_after_device();
            }),
            // Disposing the session presents the frame, with a command
            // buffer of the queue of the platform.
            Box::new(move || {
                {
                    let _perf = crate::perf::scope(crate::perf::Phase::Present, 0);
                    session.dispose();
                }
                crate::perf::frame_end(frame_start, "window", frame_width, frame_height);
            }),
        ];

        Ok((Box::new(frame.create_drawing_context_with(disposables)), properties))
    }
}

impl IRenderTarget for VelloMetalRenderTarget {
    fn properties(&self) -> RenderTargetProperties {
        // The frame of the window is kept by the render target (a drawable
        // holds nothing of the frame before), and the compositor draws into
        // it directly.
        RenderTargetProperties { retains_previous_frame_contents: true, is_suitable_for_direct_rendering: true, ..Default::default() }
    }

    fn try_create_drawing_context(
        &self,
        _scene_info: &RenderTargetSceneInfo,
    ) -> Result<(Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties), RenderTargetError> {
        self.try_begin_frame()
    }

    fn create_drawing_context(
        &self,
        _scene_info: &RenderTargetSceneInfo,
    ) -> (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties) {
        self.try_begin_frame().unwrap_or_else(|error| panic!("{error}"))
    }

    fn platform_render_target_state(&self) -> PlatformRenderTargetState {
        if self.gpu.device.is_lost() {
            return PlatformRenderTargetState::CORRUPTED;
        }

        match &*self.target.borrow() {
            Some(target) => target.state(),
            None => PlatformRenderTargetState::DISPOSED,
        }
    }

    fn dispose(&self) {
        self.frames.dispose();
        if let Some(target) = self.target.borrow_mut().take() {
            target.dispose();
        }
    }
}

#[cfg(test)]
#[path = "metal_tests.rs"]
mod tests;
