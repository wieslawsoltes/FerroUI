use crate::{DawnError, DawnTextureFormat, DawnTextureInfo, DawnTextureUsage, IDawnDevice};
use ferroui_rendering_contracts::PixelSize;
use std::ffi::c_void;
use std::sync::{Arc, Mutex};

type ReleaseFn = Box<dyn FnOnce(DawnTextureInfo) + Send>;

/// An offscreen 2D Dawn texture owned by FerroUI (e.g. for Skia Graphite pipelined band layers,
/// render-target bitmaps, or offscreen harnesses).
///
/// Mirrors `VulkanOffscreenImage`. Ownership of the underlying `WGPUTexture` is released exactly
/// once via [`dispose`](Self::dispose) or [`Drop`].
pub struct DawnOffscreenTexture {
    device: Arc<dyn IDawnDevice>,
    info: DawnTextureInfo,
    releaser: Mutex<Option<ReleaseFn>>,
}

impl DawnOffscreenTexture {
    /// Default usage flags for offscreen Graphite Dawn textures: render attachment, sampled
    /// texture, copy source, and copy destination.
    pub const DEFAULT_USAGE: DawnTextureUsage = DawnTextureUsage::GRAPHITE_DEFAULT;

    /// Wraps a newly allocated Dawn `WGPUTexture` with an optional release callback invoked when
    /// the texture is disposed or dropped.
    pub fn new(
        device: Arc<dyn IDawnDevice>,
        texture_handle: *mut c_void,
        size: PixelSize,
        format: DawnTextureFormat,
        usage: DawnTextureUsage,
        releaser: Option<Box<dyn FnOnce(DawnTextureInfo) + Send>>,
    ) -> Result<Self, DawnError> {
        if size.width <= 0 || size.height <= 0 {
            return Err(DawnError::new(format!(
                "An offscreen Dawn texture cannot have the size {size}"
            )));
        }
        if matches!(format, DawnTextureFormat::Undefined) {
            return Err(DawnError::new(
                "An offscreen Dawn texture cannot have an undefined format",
            ));
        }
        let info = DawnTextureInfo::from_texture(texture_handle, size, format, usage);
        Ok(Self { device, info, releaser: Mutex::new(releaser) })
    }

    /// Descriptor of the offscreen texture.
    pub fn texture_info(&self) -> DawnTextureInfo {
        self.info
    }

    /// Owning Dawn device.
    pub fn device(&self) -> &Arc<dyn IDawnDevice> {
        &self.device
    }

    /// Texture size in device pixels.
    pub fn size(&self) -> PixelSize {
        self.info.pixel_size
    }

    /// Texture pixel format.
    pub fn format(&self) -> DawnTextureFormat {
        self.info.format
    }

    /// Texture usage flags.
    pub fn usage(&self) -> DawnTextureUsage {
        self.info.usage
    }

    /// Releases the underlying Dawn texture immediately. Idempotent if called more than once.
    pub fn dispose(&self) {
        let releaser = self
            .releaser
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(release) = releaser {
            release(self.info);
        }
    }
}

impl Drop for DawnOffscreenTexture {
    fn drop(&mut self) {
        self.dispose();
    }
}

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<DawnOffscreenTexture>();
};
