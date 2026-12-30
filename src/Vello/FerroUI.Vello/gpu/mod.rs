//! The graphics device of the hybrid and the GPU mode.
//!
//! Both modes draw with `wgpu`: [`VelloWgpuDevice`] is the device and the
//! queue with what the renderers keep on them. A device is made without a
//! surface (tests, scenes drawn into memory) or over the graphics device
//! of the platform ([`IVelloGpu`]; [`metal`]: the Metal device and the
//! drawables of a window of the macOS platform).
//!
//! Built with the features `hybrid` and `gpu` of the crate.

pub mod ahb_external_objects;
mod device_surface_render_target;
pub(crate) mod effect_passes;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod external_objects;
mod i_vello_gpu;
pub(crate) mod shared_frame;
pub(crate) mod shadow_blur;
#[cfg(feature = "media3d")]
pub mod scene3d_passes;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod metal;
#[cfg(target_os = "macos")]
pub mod metal_offscreen;
mod vello_wgpu_device;
mod window_frame;
#[cfg(any(target_os = "linux", target_os = "android", windows))]
pub mod gl_context_gpu;
#[cfg(any(target_os = "linux", target_os = "android", windows))]
pub mod gl_external_objects;
#[cfg(target_os = "linux")]
pub mod dma_buf_external_objects;
#[cfg(windows)]
pub mod d3d12_external_objects;
#[cfg(any(target_os = "linux", target_os = "android", windows))]
pub mod window_surface;


pub use device_surface_render_target::DeviceSurfaceRenderTarget;
pub use shared_frame::VelloSharedFrameBitmap;
#[cfg(feature = "media3d")]
pub use scene3d_passes::{scene3d_counters, VelloScene3DCounters};
pub use i_vello_gpu::{create_window_scene_sink, window_rendering_mode, IVelloGpu};
pub use vello_wgpu_device::{rank_vello_wgpu_adapter, VelloWgpuDevice, VelloWgpuDeviceError};

use ferroui_rendering_contracts::platform::IPlatformGraphicsContext;
use std::rc::Rc;

/// The GPU of the backend for a graphics context of a platform, or `None`
/// when the backend draws the windows of the platform in software: the
/// backend context then draws into their framebuffers.
///
/// On macOS the device is the Metal device of the platform ([`metal`]); on
/// Linux and Windows it is a device of the backend's own, whatever the
/// graphics context is, and the windows are drawn through surfaces of
/// `wgpu` ([`window_surface`]): `None` when the machine has no adapter for
/// it (the reason is logged).
///
/// # Panics
/// Panics on macOS when `wgpu` does not take the Metal device of the
/// platform.
pub fn create_gpu(graphics_context: &Rc<dyn IPlatformGraphicsContext>) -> Option<Rc<dyn IVelloGpu>> {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    if let Some(metal) = (&**graphics_context as &dyn ferroui_rendering_contracts::platform::IOptionalFeatureProvider)
        .try_get::<dyn ferroui_metal::IMetalDevice>()
    {
        return match metal::VelloMetalGpu::new(metal) {
            Ok(gpu) => Some(gpu),
            Err(error) => panic!("{error}"),
        };
    }

    // A device that is hardware on Vulkan or Direct3D 12; otherwise the
    // context of OpenGL of the platform; otherwise (Linux) OpenGL through
    // EGL on a device of the backend's own.
    #[cfg(any(target_os = "linux", windows))]
    {
        let mut reasons = Vec::new();
        match window_surface::VelloSurfaceGpu::new(graphics_context.clone(), window_surface::PRIMARY_BACKENDS) {
            Ok(gpu) => return Some(gpu),
            Err(error) => reasons.push(error.reason),
        }
        let features: &dyn ferroui_rendering_contracts::platform::IOptionalFeatureProvider = &**graphics_context;
        if let Some(gl_context) = features.try_get::<dyn ferroui_opengl::IGlContext>() {
            match gl_context_gpu::VelloGlGpu::new(gl_context) {
                Ok(gpu) => return Some(gpu),
                Err(error) => reasons.push(error.reason),
            }
        } else {
            #[cfg(target_os = "linux")]
            match window_surface::VelloSurfaceGpu::new(graphics_context.clone(), wgpu::Backends::GL) {
                Ok(gpu) => return Some(gpu),
                Err(error) => reasons.push(error.reason),
            }
        }
        if let Some(logger) = Logger::try_get(LogEventLevel::Warning, LogArea::VISUAL) {
            let reasons = reasons.join("; ");
            logger.log_with_values(None, "The Vello backend draws the windows in software: {Reason}", &[&reasons.as_str()]);
        }
        return None;
    }

    #[cfg(target_os = "android")]
    {
        let mut reasons = Vec::new();
        match window_surface::VelloSurfaceGpu::new(graphics_context.clone(), window_surface::PRIMARY_BACKENDS) {
            Ok(gpu) => return Some(gpu),
            Err(error) => reasons.push(error.reason),
        }
        let features: &dyn ferroui_rendering_contracts::platform::IOptionalFeatureProvider = &**graphics_context;
        if let Some(gl_context) = features.try_get::<dyn ferroui_opengl::IGlContext>() {
            match gl_context_gpu::VelloGlGpu::new(gl_context) {
                Ok(gpu) => return Some(gpu),
                Err(error) => reasons.push(error.reason),
            }
        }
        if let Some(logger) = Logger::try_get(LogEventLevel::Warning, LogArea::VISUAL) {
            let reasons = reasons.join("; ");
            logger.log_with_values(
                None,
                "The Vello backend draws Android windows in software: {Reason}",
                &[&reasons.as_str()],
            );
        }
        return None;
    }

    #[allow(unreachable_code)]
    None
}

/// Returns a standalone marker [`IPlatformGraphicsContext`] on Windows and Linux so callers
/// that explicitly request Vello GPU/Hybrid without an ANGLE/GL `IPlatformGraphics` provider
/// can pass `Some(ctx)` into `create_backend_context`, preserving `create_backend_context(None)`
/// as the strict software-rendering contract.
pub fn standalone_graphics_context() -> Option<Rc<dyn IPlatformGraphicsContext>> {
    #[cfg(any(target_os = "linux", target_os = "android", windows))]
    {
        return Some(Rc::new(window_surface::StandaloneSurfaceGraphicsContext));
    }
    #[allow(unreachable_code)]
    None
}

/// Creates a standalone `wgpu` surface GPU device on Windows, Linux, or Android when the windowing
/// platform did not register an OpenGL/ANGLE/Vulkan `IPlatformGraphicsContext` (for example
/// Win32 without ANGLE, Android raw `ANativeWindow`, or a host C ABI session with `VelloHybrid`/`VelloGpu`).
pub fn create_surface_gpu_standalone() -> Option<Rc<dyn IVelloGpu>> {
    #[cfg(any(target_os = "linux", target_os = "android", windows))]
    {
        let mut reasons = Vec::new();
        match window_surface::VelloSurfaceGpu::new_standalone(window_surface::PRIMARY_BACKENDS) {
            Ok(gpu) => return Some(gpu),
            Err(error) => reasons.push(error.reason),
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        match window_surface::VelloSurfaceGpu::new_standalone(wgpu::Backends::GL) {
            Ok(gpu) => return Some(gpu),
            Err(error) => reasons.push(error.reason),
        }
        if let Some(logger) = Logger::try_get(LogEventLevel::Warning, LogArea::VISUAL) {
            let reasons = reasons.join("; ");
            logger.log_with_values(
                None,
                "The Vello backend draws standalone windows in software: {Reason}",
                &[&reasons.as_str()],
            );
        }
        return None;
    }

    #[allow(unreachable_code)]
    None
}

#[cfg(all(test, feature = "hybrid"))]
mod layer_tests;
#[cfg(test)]
mod effect_pass_tests;
#[cfg(test)]
mod effect_route_tests;
#[cfg(test)]
mod shadow_route_tests;
#[cfg(all(test, any(feature = "hybrid", feature = "gpu")))]
mod svg_route_tests;
#[cfg(test)]
mod fragment_tests;
#[cfg(test)]
mod tests;

use ferroui_rendering_contracts::logging::{LogArea, LogEventLevel, Logger};

/// A texture of the device of a sink that a scene is rendered into: the
/// texture of the drawable of a window.
pub struct VelloGpuTexture<'a> {
    /// The texture. It can be rendered to (`RENDER_ATTACHMENT`); its format
    /// has four 8 bit channels.
    pub texture: &'a wgpu::Texture,
}

/// The pixels of an image as premultiplied RGBA, the form the renderers
/// sample.
#[cfg(feature = "hybrid")]
pub(crate) fn premultiplied_rgba(image: &peniko::ImageData) -> std::borrow::Cow<'_, [u8]> {
    use std::borrow::Cow;

    let data = image.data.data();
    let swap = matches!(image.format, peniko::ImageFormat::Bgra8);
    let premultiply = matches!(image.alpha_type, peniko::ImageAlphaType::Alpha);

    if !swap && !premultiply {
        return Cow::Borrowed(data);
    }

    let mut rgba = data.to_vec();
    for pixel in rgba.chunks_exact_mut(4) {
        if swap {
            pixel.swap(0, 2);
        }
        if premultiply {
            premultiply_pixel(pixel);
        }
    }
    Cow::Owned(rgba)
}

/// Computes the `source_region` extent along one axis for a `vello_gpu` (`vello_gpu_shaders 0.3`)
/// external texture.
///
/// `vello_gpu_shaders 0.3`'s `EXTEND_PAD` clamps sample coordinates to `max - 1.0` before the
/// bilinear/bicubic `- 0.5` texel-center shift, stopping `0.5` texels short of the far edge texel
/// (e.g. a 2x1 red->green bitmap stops at olive midpoint). Extending `source_region` by `+1` into a
/// duplicated edge texel lets bilinear/bicubic `Extend::Pad` reach the true far-edge color without
/// affecting `Nearest` (`ImageQuality::Low`), `Repeat`, or `Reflect` (#2323).
#[cfg(feature = "hybrid")]
pub(crate) fn hybrid_pad_extent(
    len: u32,
    max_dim: u32,
    extend: peniko::Extend,
    quality: peniko::ImageQuality,
) -> u16 {
    let can_pad = len > 0 && len < u32::from(u16::MAX) && len < max_dim;
    let padded = if can_pad && extend == peniko::Extend::Pad && quality != peniko::ImageQuality::Low {
        len + 1
    } else {
        len
    };
    padded.min(u32::from(u16::MAX)) as u16
}

/// Multiplies the color channels of a pixel by its alpha.
pub(crate) fn premultiply_pixel(pixel: &mut [u8]) {
    let alpha = u32::from(pixel[3]);
    if alpha == 255 {
        return;
    }
    for channel in &mut pixel[..3] {
        *channel = ((u32::from(*channel) * alpha + 127) / 255) as u8;
    }
}

/// Logs a scene that a renderer could not draw.
pub(crate) fn log_render_failure(mode: &str, error: &str) {
    if let Some(logger) = Logger::try_get(LogEventLevel::Error, LogArea::VISUAL) {
        logger.log_with_values(None, "The {Mode} mode of the Vello backend could not render a scene: {Error}", &[&mode, &error]);
    }
}

/// How the colors of a texture relate to its alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VelloTextureAlpha {
    /// The colors are multiplied by the alpha: what the hybrid renderer
    /// draws and samples.
    Premultiplied,
    /// The colors are not multiplied by the alpha: what the compute
    /// renderer of the GPU mode writes (design document, section 1.3) and
    /// takes for a texture it samples.
    Straight,
}

/// The number of a new texture of a device. The identities of textures are apart from the
/// identities of the pixels of images (`peniko::Blob::id`, which counts from one): a scene binds
/// both by number.
fn next_texture_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_ID: AtomicU64 = AtomicU64::new(1 << 63);
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// A texture of a device that scenes are rendered into and painted with:
/// what a layer of a GPU mode holds, so that what was drawn on the device
/// is drawn from without leaving it. `Rgba8Unorm`, in the alpha form of the
/// renderer that draws into it.
pub struct VelloDeviceTexture {
    device: std::sync::Arc<VelloWgpuDevice>,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    id: u64,
    alpha: VelloTextureAlpha,
    owned: bool,
}

impl Drop for VelloDeviceTexture {
    fn drop(&mut self) {
        if self.owned {
            self.texture.destroy();
        }
    }
}

impl std::fmt::Debug for VelloDeviceTexture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VelloDeviceTexture")
            .field("id", &self.id)
            .field("width", &self.texture.width())
            .field("height", &self.texture.height())
            .finish()
    }
}

impl VelloDeviceTexture {
    /// Creates a texture of `Rgba8Unorm` that can be rendered to, sampled
    /// and read back: by the hybrid renderer (a render attachment) when
    /// its alpha is premultiplied, by the compute renderer (a storage
    /// texture) when it is straight. It holds nothing until a scene is
    /// rendered into it.
    pub fn new(
        device: &std::sync::Arc<VelloWgpuDevice>,
        width: u32,
        height: u32,
        alpha: VelloTextureAlpha,
    ) -> std::sync::Arc<Self> {
        let usage = match alpha {
            VelloTextureAlpha::Premultiplied => wgpu::TextureUsages::RENDER_ATTACHMENT,
            VelloTextureAlpha::Straight => wgpu::TextureUsages::STORAGE_BINDING,
        };
        let texture = device.create_rgba_texture(width, height, usage | wgpu::TextureUsages::TEXTURE_BINDING);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        crate::perf::count(crate::perf::Phase::SurfaceOnDevice, u64::from(width.max(1)) * u64::from(height.max(1)) * 4);

        std::sync::Arc::new(Self {
            device: device.clone(),
            texture,
            view,
            id: next_texture_id(),
            alpha,
            owned: true,
        })
    }

    /// A texture of the device that wraps storage made outside of it (a frame of a video or a
    /// camera, imported from the platform): sampled, never rendered to by the renderers, in
    /// whatever format it has. The storage stays the producer's; whoever wraps it keeps the
    /// producer's lease until the device has read it.
    pub fn from_external(
        device: &std::sync::Arc<VelloWgpuDevice>,
        texture: wgpu::Texture,
        alpha: VelloTextureAlpha,
    ) -> std::sync::Arc<Self> {
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        std::sync::Arc::new(Self { device: device.clone(), texture, view, id: next_texture_id(), alpha, owned: false })
    }

    /// The format of the texture.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.texture.format()
    }

    /// The device of the texture.
    pub fn device(&self) -> &std::sync::Arc<VelloWgpuDevice> {
        &self.device
    }

    /// The texture.
    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    /// The view of the whole texture.
    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    /// How the colors of the texture relate to its alpha.
    pub fn alpha(&self) -> VelloTextureAlpha {
        self.alpha
    }

    /// The number a scene binds the texture by.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The width in pixels.
    pub fn width(&self) -> u32 {
        self.texture.width()
    }

    /// The height in pixels.
    pub fn height(&self) -> u32 {
        self.texture.height()
    }

    /// Reads the pixels back as premultiplied RGBA, `width * 4` bytes a row
    /// without padding, or `None` when the device did not hand them over
    /// (it is lost). Waits for the device.
    pub fn read_pixels(&self) -> Option<Vec<u8>> {
        let mut pixels = vec![0u8; self.width() as usize * self.height() as usize * 4];
        if !self.device.read_texture(&self.texture, &mut pixels) {
            return None;
        }
        if self.alpha == VelloTextureAlpha::Straight {
            pixels.chunks_exact_mut(4).for_each(premultiply_pixel);
        }
        Some(pixels)
    }
}

/// Runs `f` with an autorelease pool of its own, where there are such
/// pools: the objects of Metal that `wgpu` and the drivers autorelease
/// while commands are encoded end with `f`. The thread that renders is a
/// thread of the render loop, which has no pool: without one those objects
/// would never be released.
pub(crate) fn with_autorelease_pool<R>(f: impl FnOnce() -> R) -> R {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        objc2::rc::autoreleasepool(|_| f())
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    {
        f()
    }
}
