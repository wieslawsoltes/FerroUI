//! Backend-neutral contract for fullscreen direct scanout onto a display controller
//! (for example, Linux DRM/KMS primary plane via atomic modesetting).
//!
//! Render backends such as ProGPU (`ferroui-progpu` and `ferroui-progpu-rust`) discover
//! surfaces implementing [`IDirectScanoutPlatformSurface`] through
//! [`try_get_direct_scanout_surface`], render directly into acquired scanout buffers
//! (zero-copy DMA-BUF where supported by the GPU driver, or mapped KMS scanout buffers),
//! and submit them atomically to the display controller without an intermediate window
//! system or compositor copy.

use super::{IPlatformRenderSurface, IPlatformRenderSurfaceRenderTarget};
use crate::platform::{PixelFormat, RenderTargetSceneInfo};
use crate::{PixelSize, SurfaceOrientation};
use std::any::TypeId;
use std::rc::Rc;

/// DRM fourcc `XR24` (`DRM_FORMAT_XRGB8888`): B, G, R, X in little-endian memory order.
pub const DIRECT_SCANOUT_FOURCC_XRGB8888: u32 = 0x3432_5258;
/// DRM fourcc `AR24` (`DRM_FORMAT_ARGB8888`): B, G, R, A in little-endian memory order.
pub const DIRECT_SCANOUT_FOURCC_ARGB8888: u32 = 0x3432_5241;
/// DRM fourcc `XB24` (`DRM_FORMAT_XBGR8888`): R, G, B, X in little-endian memory order.
pub const DIRECT_SCANOUT_FOURCC_XBGR8888: u32 = 0x3432_4258;
/// DRM fourcc `AB24` (`DRM_FORMAT_ABGR8888`): R, G, B, A in little-endian memory order.
pub const DIRECT_SCANOUT_FOURCC_ABGR8888: u32 = 0x3432_4241;
/// DRM fourcc `XR30` (`DRM_FORMAT_XRGB2101010`): 10-bit per channel packed RGBX.
pub const DIRECT_SCANOUT_FOURCC_XRGB2101010: u32 = 0x3033_5258;
/// DRM fourcc `AR30` (`DRM_FORMAT_ARGB2101010`): 10-bit per channel packed RGBA.
pub const DIRECT_SCANOUT_FOURCC_ARGB2101010: u32 = 0x3033_5241;

/// Pixel format of a direct-scanout primary-plane buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DirectScanoutPixelFormat {
    /// 32-bit opaque B8G8R8X8 (`DRM_FORMAT_XRGB8888`).
    #[default]
    Xrgb8888,
    /// 32-bit premultiplied B8G8R8A8 (`DRM_FORMAT_ARGB8888`).
    Argb8888,
    /// 32-bit opaque R8G8B8X8 (`DRM_FORMAT_XBGR8888`).
    Xbgr8888,
    /// 32-bit premultiplied R8G8B8A8 (`DRM_FORMAT_ABGR8888`).
    Abgr8888,
    /// 32-bit 10bpc opaque XRGB2101010 (`DRM_FORMAT_XRGB2101010`).
    Xrgb2101010,
    /// 32-bit 10bpc ARGB2101010 (`DRM_FORMAT_ARGB2101010`).
    Argb2101010,
}

impl DirectScanoutPixelFormat {
    /// Returns the Linux DRM fourcc code corresponding to this pixel format.
    pub const fn to_drm_fourcc(self) -> u32 {
        match self {
            Self::Xrgb8888 => DIRECT_SCANOUT_FOURCC_XRGB8888,
            Self::Argb8888 => DIRECT_SCANOUT_FOURCC_ARGB8888,
            Self::Xbgr8888 => DIRECT_SCANOUT_FOURCC_XBGR8888,
            Self::Abgr8888 => DIRECT_SCANOUT_FOURCC_ABGR8888,
            Self::Xrgb2101010 => DIRECT_SCANOUT_FOURCC_XRGB2101010,
            Self::Argb2101010 => DIRECT_SCANOUT_FOURCC_ARGB2101010,
        }
    }

    /// Parses a Linux DRM fourcc code into a [`DirectScanoutPixelFormat`].
    pub const fn from_drm_fourcc(fourcc: u32) -> Option<Self> {
        match fourcc {
            DIRECT_SCANOUT_FOURCC_XRGB8888 => Some(Self::Xrgb8888),
            DIRECT_SCANOUT_FOURCC_ARGB8888 => Some(Self::Argb8888),
            DIRECT_SCANOUT_FOURCC_XBGR8888 => Some(Self::Xbgr8888),
            DIRECT_SCANOUT_FOURCC_ABGR8888 => Some(Self::Abgr8888),
            DIRECT_SCANOUT_FOURCC_XRGB2101010 => Some(Self::Xrgb2101010),
            DIRECT_SCANOUT_FOURCC_ARGB2101010 => Some(Self::Argb2101010),
            _ => None,
        }
    }

    /// Bytes per pixel for this scanout format.
    pub const fn bytes_per_pixel(self) -> u32 {
        4
    }

    /// Returns true if the scanout format carries no alpha channel (guaranteed opaque).
    pub const fn is_opaque(self) -> bool {
        matches!(self, Self::Xrgb8888 | Self::Xbgr8888 | Self::Xrgb2101010)
    }

    /// Returns true if red is in the lowest byte (`R8G8B8*`), false for BGRA byte order.
    pub const fn is_rgba_order(self) -> bool {
        matches!(self, Self::Xbgr8888 | Self::Abgr8888)
    }

    /// Maps 8-bit scanout formats to FerroUI's [`PixelFormat`] for software upload paths.
    pub const fn to_pixel_format(self) -> Option<PixelFormat> {
        match self {
            Self::Xrgb8888 | Self::Argb8888 => Some(PixelFormat::BGRA8888),
            Self::Xbgr8888 | Self::Abgr8888 => Some(PixelFormat::RGBA8888),
            Self::Xrgb2101010 | Self::Argb2101010 => None,
        }
    }
}

/// Backing storage descriptor of an acquired direct-scanout buffer slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectScanoutBufferKind {
    /// Zero-copy GPU DMA-BUF memory exported from the display/GBM allocator.
    ///
    /// Render backends that support Vulkan external DMA-BUF render attachments import `fd`
    /// directly and render straight into primary-plane scanout memory without CPU readback.
    DmaBuf {
        /// Borrowed PRIME DMA-BUF file descriptor valid for the lifetime of the scanout buffer.
        fd: i32,
        /// Row stride in bytes.
        stride: u32,
        /// Byte offset of plane 0 inside the DMA-BUF.
        offset: u32,
        /// Explicit DRM format modifier (`0` for `DRM_FORMAT_MOD_LINEAR`).
        modifier: u64,
        /// Total allocation size in bytes (at least `stride * height + offset`).
        memory_size: u64,
        /// Linux DRM fourcc code.
        drm_format: u32,
    },
    /// CPU-mappable KMS scanout buffer (for example, a DRM dumb buffer or linear GBM mapping).
    MappedScanout {
        /// Row stride in bytes.
        stride: u32,
        /// Scanout pixel format.
        format: DirectScanoutPixelFormat,
    },
}

/// Screen-space damage rectangle in physical scanout pixels for KMS `FB_DAMAGE_CLIPS`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirectScanoutDamageRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl DirectScanoutDamageRect {
    /// Creates a new damage rectangle.
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self { x, y, width, height }
    }

    /// Clamps this rectangle to `[0, max_width) x [0, max_height)`, returning `None` if empty.
    pub fn clamp_to_bounds(self, max_width: i32, max_height: i32) -> Option<Self> {
        if self.width <= 0 || self.height <= 0 || max_width <= 0 || max_height <= 0 {
            return None;
        }
        let x1 = self.x.clamp(0, max_width);
        let y1 = self.y.clamp(0, max_height);
        let x2 = self.x.saturating_add(self.width).clamp(0, max_width);
        let y2 = self.y.saturating_add(self.height).clamp(0, max_height);
        if x2 <= x1 || y2 <= y1 {
            return None;
        }
        Some(Self { x: x1, y: y1, width: x2 - x1, height: y2 - y1 })
    }
}

/// Result of submitting a direct-scanout buffer to the display controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectScanoutPresentOutcome {
    /// Frame was accepted by the display controller (atomic commit or legacy page flip queued).
    Presented,
    /// Atomic `TEST_ONLY` validation rejected the plane configuration; caller should fall back.
    AtomicTestRejected,
    /// Display surface or CRTC was lost/disposed.
    SurfaceLost,
    /// Display controller was temporarily busy (`EBUSY`); frame skipped cleanly.
    Busy,
}

/// Diagnostic counters reported by a direct-scanout output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirectScanoutStats {
    /// Total frames successfully submitted for direct scanout.
    pub frames_presented: u64,
    /// Frames presented via zero-copy GPU DMA-BUF scanout (no CPU readback).
    pub zero_copy_frames: u64,
    /// Frames presented via mapped KMS scanout fallback.
    pub mapped_frames: u64,
    /// Number of DRM/KMS atomic commits issued.
    pub atomic_commits: u64,
    /// Number of legacy DRM page flips issued.
    pub legacy_flips: u64,
    /// Number of `DRM_MODE_ATOMIC_TEST_ONLY` rejections.
    pub test_only_rejections: u64,
    /// Whether atomic modesetting is currently active on the display output.
    pub atomic_active: bool,
    /// Whether a hardware cursor plane is currently active on the display output.
    pub hardware_cursor_active: bool,
}

/// One acquired primary-plane scanout buffer from an [`IDirectScanoutRenderTarget`].
///
/// A caller renders into the slot (either directly via DMA-BUF GPU import or via
/// [`with_mapped_data`](Self::with_mapped_data)) and finalizes the frame by calling
/// [`submit`](Self::submit) or [`abort`](Self::abort). Dropping without calling `submit`
/// automatically aborts and releases the ring slot back to the output.
pub trait IDirectScanoutBuffer {
    /// Ring-buffer slot index (`0..slot_count`), stable across frames for GPU texture caching.
    fn slot(&self) -> u32;

    /// Physical scanout framebuffer dimensions in pixels.
    fn size(&self) -> PixelSize;

    /// Display DPI scaling factor.
    fn scaling(&self) -> f64;

    /// Pixel format of this scanout buffer.
    fn format(&self) -> DirectScanoutPixelFormat;

    /// Storage descriptor (`DmaBuf` or `MappedScanout`).
    fn buffer_kind(&self) -> DirectScanoutBufferKind;

    /// Gives mutable access to CPU-mapped scanout bytes and row stride when available.
    ///
    /// Returns `true` if the buffer was mappable and `writer` was invoked, or `false` for
    /// pure device-local DMA-BUF slots that must be rendered on the GPU.
    fn with_mapped_data(&self, writer: &mut dyn FnMut(&mut [u8], u32)) -> bool;

    /// Submits this buffer to the display controller with optional physical-pixel damage rects.
    ///
    /// Idempotent: calling `submit` more than once returns the first outcome without re-flipping.
    fn submit(&self, damage: &[DirectScanoutDamageRect]) -> DirectScanoutPresentOutcome;

    /// Marks this submission as zero-copy GPU-rendered (for telemetry counters).
    fn mark_zero_copy_rendered(&self) {}

    /// Aborts presentation and returns this slot cleanly to the scanout ring.
    fn abort(&self);
}

/// Render target managing a ring of direct-scanout buffers for a display output.
pub trait IDirectScanoutRenderTarget: IPlatformRenderSurfaceRenderTarget {
    /// Acquires the next available scanout buffer slot for the frame described by `scene_info`.
    fn acquire_next_buffer(&self, scene_info: &RenderTargetSceneInfo) -> Option<Rc<dyn IDirectScanoutBuffer>>;

    /// Whether the target provides DMA-BUF file descriptors suitable for zero-copy GPU import.
    fn supports_zero_copy_dmabuf(&self) -> bool {
        false
    }

    /// Whether the display controller accepts `FB_DAMAGE_CLIPS` on atomic commits.
    fn supports_damage_clips(&self) -> bool {
        false
    }

    /// Orientation transform the compositor must apply when rendering into the physical buffer.
    fn required_rotation_for_orientation(&self) -> SurfaceOrientation {
        SurfaceOrientation::Rotation0
    }

    /// Releases scanout buffers and disposes the render target.
    fn dispose(&self);
}

/// Platform render surface capable of direct fullscreen display scanout (such as DRM/KMS).
pub trait IDirectScanoutPlatformSurface: IPlatformRenderSurface {
    /// Whether this surface is currently eligible for direct primary-plane scanout.
    fn is_direct_scanout_eligible(&self) -> bool {
        self.is_ready()
    }

    /// Creates a direct-scanout render target bound to this display output.
    fn create_direct_scanout_render_target(&self) -> Rc<dyn IDirectScanoutRenderTarget>;

    /// Returns a snapshot of direct-scanout and atomic KMS statistics.
    fn direct_scanout_stats(&self) -> DirectScanoutStats {
        DirectScanoutStats::default()
    }
}

/// Recovers an [`IDirectScanoutPlatformSurface`] view from a generic [`IPlatformRenderSurface`].
pub fn try_get_direct_scanout_surface(
    surface: &dyn IPlatformRenderSurface,
) -> Option<Rc<dyn IDirectScanoutPlatformSurface>> {
    surface
        .try_get_surface_kind(TypeId::of::<dyn IDirectScanoutPlatformSurface>())?
        .downcast_ref::<Rc<dyn IDirectScanoutPlatformSurface>>()
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_scanout_pixel_format_roundtrips_drm_fourccs() {
        for format in [
            DirectScanoutPixelFormat::Xrgb8888,
            DirectScanoutPixelFormat::Argb8888,
            DirectScanoutPixelFormat::Xbgr8888,
            DirectScanoutPixelFormat::Abgr8888,
            DirectScanoutPixelFormat::Xrgb2101010,
            DirectScanoutPixelFormat::Argb2101010,
        ] {
            let fourcc = format.to_drm_fourcc();
            assert_eq!(DirectScanoutPixelFormat::from_drm_fourcc(fourcc), Some(format));
            assert_eq!(format.bytes_per_pixel(), 4);
        }
        assert_eq!(DirectScanoutPixelFormat::from_drm_fourcc(0), None);
        assert!(DirectScanoutPixelFormat::Xrgb8888.is_opaque());
        assert!(!DirectScanoutPixelFormat::Argb8888.is_opaque());
        assert!(DirectScanoutPixelFormat::Abgr8888.is_rgba_order());
        assert!(!DirectScanoutPixelFormat::Xrgb8888.is_rgba_order());
        assert_eq!(DirectScanoutPixelFormat::Xrgb8888.to_pixel_format(), Some(PixelFormat::BGRA8888));
        assert_eq!(DirectScanoutPixelFormat::Xbgr8888.to_pixel_format(), Some(PixelFormat::RGBA8888));
        assert_eq!(DirectScanoutPixelFormat::Xrgb2101010.to_pixel_format(), None);
    }

    #[test]
    fn damage_rect_clamps_to_scanout_bounds_and_rejects_empty() {
        let clamped = DirectScanoutDamageRect::new(-10, 20, 200, 100).clamp_to_bounds(150, 80);
        assert_eq!(clamped, Some(DirectScanoutDamageRect::new(0, 20, 150, 60)));
        assert_eq!(DirectScanoutDamageRect::new(200, 0, 10, 10).clamp_to_bounds(150, 80), None);
        assert_eq!(DirectScanoutDamageRect::new(0, 0, 0, 10).clamp_to_bounds(150, 80), None);
        assert_eq!(DirectScanoutDamageRect::new(0, 0, 10, -5).clamp_to_bounds(150, 80), None);
    }
}
