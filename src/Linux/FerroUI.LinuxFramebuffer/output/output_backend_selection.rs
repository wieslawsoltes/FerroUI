//! Backend-neutral output selection, DRM/Vulkan display geometry calculations,
//! and scanout ring state machine (#2408).
//!
//! Pure logic compiled on every Unix host so output selection, mode/plane matching,
//! orientation geometry, and triple-buffered scanout transitions are unit-tested
//! without requiring live KMS hardware or the optional `vulkan` Cargo feature.

use super::drm_output::rotated_size;
use ferroui_base::platform::SurfaceOrientation;
use ferroui_base::{PixelSize, Size};
use std::io;

/// `DRM_FORMAT_XRGB8888` (`XR24`): B, G, R, X in memory.
pub const DRM_FORMAT_XRGB8888: u32 = 0x3432_5258;
/// `DRM_FORMAT_ARGB8888` (`AR24`): B, G, R, A in memory.
pub const DRM_FORMAT_ARGB8888: u32 = 0x3432_5241;
/// `DRM_FORMAT_XBGR8888` (`XB24`): R, G, B, X in memory.
pub const DRM_FORMAT_XBGR8888: u32 = 0x3432_4258;
/// `DRM_FORMAT_ABGR8888` (`AB24`): R, G, B, A in memory.
pub const DRM_FORMAT_ABGR8888: u32 = 0x3432_4241;

/// `DRM_FORMAT_MOD_LINEAR`: linear row-major pitch layout.
pub const DRM_FORMAT_MOD_LINEAR: u64 = 0;
/// `DRM_FORMAT_MOD_INVALID`: implicit driver-chosen layout (no explicit modifier flag).
pub const DRM_FORMAT_MOD_INVALID: u64 = 0x00ff_ffff_ffff_ffff;
/// `DRM_MODE_FB_MODIFIERS` flag passed to `drmModeAddFB2WithModifiers`.
pub const DRM_MODE_FB_MODIFIERS: u32 = 1 << 1;

/// Concrete output backend kinds supported by `ferroui-linuxframebuffer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OutputBackendKind {
    /// Direct-to-display Vulkan swapchain via `VK_KHR_display`.
    VulkanDisplayKhr,
    /// Vulkan-rendered DMA-BUF images scanned out through DRM/KMS `drmModePageFlip`.
    VulkanDrmDmaBuf,
    /// DRM/KMS + GBM + EGL/OpenGL ES (`DrmOutput`).
    DrmEglGbm,
    /// CPU software framebuffer device (`/dev/fb0`, `FbdevOutput`).
    Fbdev,
}

/// How the optional Vulkan DRM/KMS output backend presents frames to the display.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VulkanDrmPresentationMode {
    /// Try `VK_KHR_display` first, falling back to Vulkan-to-DRM/KMS DMA-BUF scanout.
    #[default]
    Auto,
    /// Require a `VK_KHR_display` direct-to-display swapchain.
    DisplayKhr,
    /// Render to Vulkan DMA-BUF images and present through DRM/KMS page flips.
    DrmKmsDmaBuf,
}

/// Policy ordering output backends during platform bring-up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DrmOutputBackendPreference {
    /// Existing default: DRM EGL/GBM first, then `/dev/fb0` software fallback.
    #[default]
    EglFirst,
    /// Vulkan DRM/KMS first, then DRM EGL/GBM, then `/dev/fb0` software fallback.
    VulkanFirst,
    /// Require Vulkan DRM/KMS only (fail rather than falling back to EGL or fbdev).
    VulkanOnly,
    /// Require DRM EGL/GBM only.
    EglOnly,
    /// Force `/dev/fb0` CPU software framebuffer only.
    FbdevOnly,
}

/// Computes the ordered list of output backend candidates to attempt given the caller's
/// preference, Vulkan presentation mode, and the active render interface's capabilities.
///
/// Decouples Vulkan candidates from `supports_open_gl` so Graphite/Vulkan-only render
/// interfaces select Vulkan DRM/KMS even when OpenGL is disabled.
pub fn resolve_output_backend_order(
    preference: DrmOutputBackendPreference,
    presentation_mode: VulkanDrmPresentationMode,
    supports_vulkan: bool,
    supports_open_gl: bool,
) -> Vec<OutputBackendKind> {
    let mut order = Vec::new();
    let push_vulkan = |order: &mut Vec<OutputBackendKind>| {
        if !supports_vulkan {
            return;
        }
        match presentation_mode {
            VulkanDrmPresentationMode::Auto => {
                order.push(OutputBackendKind::VulkanDisplayKhr);
                order.push(OutputBackendKind::VulkanDrmDmaBuf);
            }
            VulkanDrmPresentationMode::DisplayKhr => order.push(OutputBackendKind::VulkanDisplayKhr),
            VulkanDrmPresentationMode::DrmKmsDmaBuf => order.push(OutputBackendKind::VulkanDrmDmaBuf),
        }
    };

    match preference {
        DrmOutputBackendPreference::VulkanFirst => {
            push_vulkan(&mut order);
            if supports_open_gl {
                order.push(OutputBackendKind::DrmEglGbm);
            }
            order.push(OutputBackendKind::Fbdev);
        }
        DrmOutputBackendPreference::EglFirst => {
            if supports_open_gl {
                order.push(OutputBackendKind::DrmEglGbm);
            }
            order.push(OutputBackendKind::Fbdev);
        }
        DrmOutputBackendPreference::VulkanOnly => {
            push_vulkan(&mut order);
        }
        DrmOutputBackendPreference::EglOnly => {
            if supports_open_gl {
                order.push(OutputBackendKind::DrmEglGbm);
            }
        }
        DrmOutputBackendPreference::FbdevOnly => {
            order.push(OutputBackendKind::Fbdev);
        }
    }
    order
}

/// Walks `candidates` in order, returning the first backend that opens successfully, or an
/// `io::Error` summarizing all attempted failures.
pub fn select_output_backend<T, E, F>(
    candidates: &[OutputBackendKind],
    mut try_open: F,
) -> io::Result<(OutputBackendKind, T)>
where
    E: std::fmt::Display,
    F: FnMut(OutputBackendKind) -> Result<T, E>,
{
    if candidates.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "No compatible Linux framebuffer output backend is enabled for the current renderer",
        ));
    }
    let mut errors = Vec::new();
    for &kind in candidates {
        match try_open(kind) {
            Ok(backend) => return Ok((kind, backend)),
            Err(error) => errors.push(format!("{kind:?}: {error}")),
        }
    }
    Err(io::Error::other(format!("Unable to initialize any Linux framebuffer output backend ({})", errors.join("; "))))
}

/// Summary of a display mode exposed by `VK_KHR_display` or DRM/KMS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayModeCandidate {
    pub width: u32,
    pub height: u32,
    /// Refresh rate in millihertz (as reported by `VkDisplayModeParametersKHR::refresh_rate`).
    pub refresh_rate_mhz: u32,
    pub is_preferred: bool,
}

impl DisplayModeCandidate {
    pub fn resolution(&self) -> PixelSize {
        PixelSize::new(self.width as i32, self.height as i32)
    }

    fn area(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }
}

/// Selects the best display mode index among `modes`:
/// 1. If `requested_video_mode` matches one or more modes, picks the matching mode with the
///    highest refresh rate (ties preserve original order).
/// 2. Otherwise prefers `is_preferred`, then largest pixel area, then highest refresh rate
///    (ties preserve original order).
pub fn select_display_mode(modes: &[DisplayModeCandidate], requested_video_mode: Option<PixelSize>) -> Option<usize> {
    if modes.is_empty() {
        return None;
    }

    if let Some(requested) = requested_video_mode {
        if requested.width > 0 && requested.height > 0 {
            let mut best_match: Option<(usize, u32)> = None;
            for (index, mode) in modes.iter().enumerate() {
                if mode.width == requested.width as u32 && mode.height == requested.height as u32 {
                    if best_match.is_none_or(|(_, best_rate)| mode.refresh_rate_mhz > best_rate) {
                        best_match = Some((index, mode.refresh_rate_mhz));
                    }
                }
            }
            if let Some((index, _)) = best_match {
                return Some(index);
            }
        }
    }

    let mut indices: Vec<usize> = (0..modes.len()).collect();
    indices.sort_by(|&a, &b| {
        let ma = modes[a];
        let mb = modes[b];
        mb.is_preferred
            .cmp(&ma.is_preferred)
            .then_with(|| mb.area().cmp(&ma.area()))
            .then_with(|| mb.refresh_rate_mhz.cmp(&ma.refresh_rate_mhz))
    });
    indices.first().copied()
}

/// Summary of a display plane from `vkGetPhysicalDeviceDisplayPlanePropertiesKHR`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayPlaneCandidate {
    pub plane_index: u32,
    pub current_stack_index: u32,
    pub supports_target_display: bool,
    pub bound_to_target_display: bool,
    pub bound_to_other_display: bool,
}

/// Selects a `(plane_index, stack_index)` compatible with the target display.
///
/// Rejects planes currently bound to another display, preferring a plane already bound to the
/// target display before an unbound plane.
pub fn select_display_plane(planes: &[DisplayPlaneCandidate]) -> Option<(u32, u32)> {
    let compatible = |plane: &&DisplayPlaneCandidate| plane.supports_target_display && !plane.bound_to_other_display;

    if let Some(bound) = planes.iter().filter(compatible).find(|plane| plane.bound_to_target_display) {
        return Some((bound.plane_index, bound.current_stack_index));
    }

    planes
        .iter()
        .filter(compatible)
        .next()
        .map(|plane| (plane.plane_index, plane.current_stack_index))
}

/// Physical, scene (orientation-adjusted), and logical display geometry of an output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplaySurfaceGeometry {
    /// Physical framebuffer/display resolution in hardware scanout orientation.
    pub physical_resolution: PixelSize,
    /// Orientation-adjusted scene pixel size (sides exchanged for 90/270-degree rotation).
    pub scene_pixel_size: PixelSize,
    /// Logical top-level size (`scene_pixel_size / scaling`).
    pub logical_size: Size,
    /// Effective positive finite DPI scaling factor.
    pub scaling: f64,
    pub orientation: SurfaceOrientation,
}

impl DisplaySurfaceGeometry {
    pub fn compute(physical_resolution: PixelSize, scaling: f64, orientation: SurfaceOrientation) -> Self {
        let scaling = if scaling.is_finite() && scaling > 0.0 { scaling } else { 1.0 };
        let scene_pixel_size = rotated_size(orientation, physical_resolution);
        let logical_size = scene_pixel_size.to_size(scaling);
        Self { physical_resolution, scene_pixel_size, logical_size, scaling, orientation }
    }
}

/// Returns `(use_explicit_modifier, drm_fb_flags)` for `drmModeAddFB2WithModifiers`.
pub const fn select_scanout_modifier_flags(modifier: u64) -> (bool, u32) {
    if modifier == DRM_FORMAT_MOD_INVALID {
        (false, 0)
    } else {
        (true, DRM_MODE_FB_MODIFIERS)
    }
}

/// Lifecycle state of a single DMA-BUF scanout slot in a triple-buffered DRM/KMS ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanoutSlotState {
    /// Available for immediate rendering without waiting on KMS vblank.
    Free,
    /// Currently acquired by a render session.
    Rendering,
    /// Queued via `drmModePageFlip` and awaiting vblank completion.
    QueuedFlip,
    /// Currently being scanned out by the CRTC.
    OnScreen,
}

/// Default number of scanout buffers in the Vulkan DRM/KMS DMA-BUF ring (triple-buffered so
/// steady-state frames avoid per-frame CPU-GPU stalls while keeping bounded memory).
pub const DEFAULT_SCANOUT_SLOTS: usize = 3;

/// Pure triple/multi-buffered KMS scanout ring state machine tracking which slot is on screen,
/// which flip is queued, and which slot can be acquired next without blocking.
#[derive(Clone, Debug)]
pub struct DmaBufScanoutRing {
    slots: Vec<ScanoutSlotState>,
    next_cursor: usize,
    on_screen: Option<usize>,
    queued_flip: Option<usize>,
}

impl DmaBufScanoutRing {
    /// Creates a ring with `slot_count` buffers (clamped to at least 2).
    pub fn new(slot_count: usize) -> Self {
        let count = slot_count.max(2);
        Self {
            slots: vec![ScanoutSlotState::Free; count],
            next_cursor: 0,
            on_screen: None,
            queued_flip: None,
        }
    }

    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    pub fn slot_state(&self, index: usize) -> Option<ScanoutSlotState> {
        self.slots.get(index).copied()
    }

    pub fn on_screen_slot(&self) -> Option<usize> {
        self.on_screen
    }

    pub fn queued_flip_slot(&self) -> Option<usize> {
        self.queued_flip
    }

    /// Acquires the next [`ScanoutSlotState::Free`] slot in round-robin order, returning `None`
    /// only when every slot is currently busy (caller should wait for the queued page flip first).
    pub fn try_acquire_free(&mut self) -> Option<usize> {
        let len = self.slots.len();
        for offset in 0..len {
            let idx = (self.next_cursor + offset) % len;
            if self.slots[idx] == ScanoutSlotState::Free {
                self.slots[idx] = ScanoutSlotState::Rendering;
                self.next_cursor = (idx + 1) % len;
                return Some(idx);
            }
        }
        None
    }

    /// Marks the initial `drmModeSetCrtc` buffer as immediately on screen.
    pub fn mark_initial_on_screen(&mut self, index: usize) {
        if let Some(previous) = self.on_screen.replace(index) {
            if previous != index {
                self.slots[previous] = ScanoutSlotState::Free;
            }
        }
        self.slots[index] = ScanoutSlotState::OnScreen;
    }

    /// Marks a rendered slot as submitted to `drmModePageFlip`.
    pub fn mark_flip_queued(&mut self, index: usize) {
        self.queued_flip = Some(index);
        self.slots[index] = ScanoutSlotState::QueuedFlip;
    }

    /// Reverts a rendered slot back to [`ScanoutSlotState::Free`] if presenting was aborted or failed.
    pub fn release_rendering_slot(&mut self, index: usize) {
        if self.slots.get(index) == Some(&ScanoutSlotState::Rendering) {
            self.slots[index] = ScanoutSlotState::Free;
        }
    }

    /// Completes the pending page flip: promotes the queued slot to `OnScreen` and frees the
    /// previously scanned-out buffer.
    pub fn complete_pending_flip(&mut self) -> Option<usize> {
        let promoted = self.queued_flip.take()?;
        if let Some(previous) = self.on_screen.replace(promoted) {
            if previous != promoted {
                self.slots[previous] = ScanoutSlotState::Free;
            }
        }
        self.slots[promoted] = ScanoutSlotState::OnScreen;
        Some(promoted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_order_preserves_egl_default_and_supports_vulkan_fallback_chain() {
        // Default preference keeps EGL -> fbdev untouched.
        assert_eq!(
            resolve_output_backend_order(
                DrmOutputBackendPreference::EglFirst,
                VulkanDrmPresentationMode::Auto,
                true,
                true,
            ),
            vec![OutputBackendKind::DrmEglGbm, OutputBackendKind::Fbdev]
        );

        // VulkanFirst with Auto tries VK_KHR_display -> DMA-BUF -> EGL -> fbdev.
        assert_eq!(
            resolve_output_backend_order(
                DrmOutputBackendPreference::VulkanFirst,
                VulkanDrmPresentationMode::Auto,
                true,
                true,
            ),
            vec![
                OutputBackendKind::VulkanDisplayKhr,
                OutputBackendKind::VulkanDrmDmaBuf,
                OutputBackendKind::DrmEglGbm,
                OutputBackendKind::Fbdev,
            ]
        );

        // VulkanFirst when OpenGL is disabled still tries Vulkan and skips EGL.
        assert_eq!(
            resolve_output_backend_order(
                DrmOutputBackendPreference::VulkanFirst,
                VulkanDrmPresentationMode::DisplayKhr,
                true,
                false,
            ),
            vec![OutputBackendKind::VulkanDisplayKhr, OutputBackendKind::Fbdev]
        );

        // VulkanFirst when Vulkan is unsupported skips Vulkan and falls back to EGL -> fbdev.
        assert_eq!(
            resolve_output_backend_order(
                DrmOutputBackendPreference::VulkanFirst,
                VulkanDrmPresentationMode::Auto,
                false,
                true,
            ),
            vec![OutputBackendKind::DrmEglGbm, OutputBackendKind::Fbdev]
        );

        // Explicit VulkanOnly with DrmKmsDmaBuf.
        assert_eq!(
            resolve_output_backend_order(
                DrmOutputBackendPreference::VulkanOnly,
                VulkanDrmPresentationMode::DrmKmsDmaBuf,
                true,
                true,
            ),
            vec![OutputBackendKind::VulkanDrmDmaBuf]
        );

        // VulkanOnly when renderer lacks Vulkan yields empty candidate list.
        assert!(resolve_output_backend_order(
            DrmOutputBackendPreference::VulkanOnly,
            VulkanDrmPresentationMode::Auto,
            false,
            true,
        )
        .is_empty());

        // FbdevOnly ignores GPU capabilities.
        assert_eq!(
            resolve_output_backend_order(
                DrmOutputBackendPreference::FbdevOnly,
                VulkanDrmPresentationMode::Auto,
                true,
                true,
            ),
            vec![OutputBackendKind::Fbdev]
        );
    }

    #[test]
    fn select_output_backend_falls_back_in_order_and_reports_combined_errors() {
        let candidates = [
            OutputBackendKind::VulkanDisplayKhr,
            OutputBackendKind::VulkanDrmDmaBuf,
            OutputBackendKind::DrmEglGbm,
            OutputBackendKind::Fbdev,
        ];
        let mut attempted = Vec::new();
        let (chosen, label) = select_output_backend(&candidates, |kind| {
            attempted.push(kind);
            if kind == OutputBackendKind::DrmEglGbm {
                Ok("egl-gbm")
            } else {
                Err("unavailable")
            }
        })
        .unwrap();
        assert_eq!(chosen, OutputBackendKind::DrmEglGbm);
        assert_eq!(label, "egl-gbm");
        assert_eq!(
            attempted,
            vec![
                OutputBackendKind::VulkanDisplayKhr,
                OutputBackendKind::VulkanDrmDmaBuf,
                OutputBackendKind::DrmEglGbm,
            ]
        );

        let err = select_output_backend::<(), _, _>(&candidates[..2], |_| Err("no driver")).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("VulkanDisplayKhr"));
        assert!(msg.contains("VulkanDrmDmaBuf"));

        let empty_err = select_output_backend::<(), &str, _>(&[], |_| Ok(())).unwrap_err();
        assert_eq!(empty_err.kind(), io::ErrorKind::Unsupported);
    }

    #[test]
    fn select_display_mode_prefers_exact_match_highest_refresh_then_preferred_then_largest() {
        let modes = [
            DisplayModeCandidate { width: 1280, height: 720, refresh_rate_mhz: 60_000, is_preferred: false },
            DisplayModeCandidate { width: 1920, height: 1080, refresh_rate_mhz: 60_000, is_preferred: false },
            DisplayModeCandidate { width: 1920, height: 1080, refresh_rate_mhz: 120_000, is_preferred: false },
            DisplayModeCandidate { width: 1600, height: 900, refresh_rate_mhz: 60_000, is_preferred: true },
        ];

        // No explicit mode: preferred wins over larger resolution.
        assert_eq!(select_display_mode(&modes, None), Some(3));
        // Explicit 1920x1080: chooses highest refresh rate (120Hz at index 2).
        assert_eq!(select_display_mode(&modes, Some(PixelSize::new(1920, 1080))), Some(2));
        // Unmatched explicit mode: falls back to preferred mode.
        assert_eq!(select_display_mode(&modes, Some(PixelSize::new(3840, 2160))), Some(3));

        // No preferred mode: largest resolution + highest refresh rate wins.
        let unpreferred = &modes[..3];
        assert_eq!(select_display_mode(unpreferred, None), Some(2));
        assert_eq!(select_display_mode(&[], None), None);
    }

    #[test]
    fn select_display_plane_rejects_busy_planes_and_prefers_target_bound_plane() {
        let planes = [
            DisplayPlaneCandidate {
                plane_index: 0,
                current_stack_index: 0,
                supports_target_display: true,
                bound_to_target_display: false,
                bound_to_other_display: true,
            },
            DisplayPlaneCandidate {
                plane_index: 1,
                current_stack_index: 0,
                supports_target_display: true,
                bound_to_target_display: false,
                bound_to_other_display: false,
            },
            DisplayPlaneCandidate {
                plane_index: 2,
                current_stack_index: 1,
                supports_target_display: true,
                bound_to_target_display: true,
                bound_to_other_display: false,
            },
        ];
        assert_eq!(select_display_plane(&planes), Some((2, 1)));
        assert_eq!(select_display_plane(&planes[..2]), Some((1, 0)));
        assert_eq!(select_display_plane(&planes[..1]), None);
    }

    #[test]
    fn display_surface_geometry_computes_orientation_and_scaling() {
        let landscape = DisplaySurfaceGeometry::compute(PixelSize::new(1920, 1080), 1.5, SurfaceOrientation::Rotation0);
        assert_eq!(landscape.physical_resolution, PixelSize::new(1920, 1080));
        assert_eq!(landscape.scene_pixel_size, PixelSize::new(1920, 1080));
        assert_eq!(landscape.logical_size, Size::new(1280.0, 720.0));
        assert_eq!(landscape.scaling, 1.5);

        let portrait = DisplaySurfaceGeometry::compute(PixelSize::new(1920, 1080), 2.0, SurfaceOrientation::Rotation90);
        assert_eq!(portrait.physical_resolution, PixelSize::new(1920, 1080));
        assert_eq!(portrait.scene_pixel_size, PixelSize::new(1080, 1920));
        assert_eq!(portrait.logical_size, Size::new(540.0, 960.0));

        // Invalid scaling normalizes to 1.0.
        let fallback = DisplaySurfaceGeometry::compute(PixelSize::new(800, 600), 0.0, SurfaceOrientation::Rotation270);
        assert_eq!(fallback.scaling, 1.0);
        assert_eq!(fallback.scene_pixel_size, PixelSize::new(600, 800));
        assert_eq!(fallback.logical_size, Size::new(600.0, 800.0));
    }

    #[test]
    fn scanout_modifier_flags_and_triple_buffered_ring_lifecycle() {
        assert_eq!(select_scanout_modifier_flags(DRM_FORMAT_MOD_INVALID), (false, 0));
        assert_eq!(select_scanout_modifier_flags(DRM_FORMAT_MOD_LINEAR), (true, DRM_MODE_FB_MODIFIERS));

        let mut ring = DmaBufScanoutRing::new(DEFAULT_SCANOUT_SLOTS);
        assert_eq!(ring.slot_count(), 3);

        // Frame 0: initial CRTC set.
        let s0 = ring.try_acquire_free().unwrap();
        assert_eq!(s0, 0);
        ring.mark_initial_on_screen(s0);
        assert_eq!(ring.on_screen_slot(), Some(0));
        assert_eq!(ring.slot_state(0), Some(ScanoutSlotState::OnScreen));

        // Frame 1: queued page flip while slot 0 stays on screen.
        let s1 = ring.try_acquire_free().unwrap();
        assert_eq!(s1, 1);
        ring.mark_flip_queued(s1);
        assert_eq!(ring.queued_flip_slot(), Some(1));

        // Frame 2: third slot is still free immediately without waiting for vblank!
        let s2 = ring.try_acquire_free().unwrap();
        assert_eq!(s2, 2);
        // Now all 3 slots are occupied (0 OnScreen, 1 QueuedFlip, 2 Rendering).
        assert_eq!(ring.try_acquire_free(), None);

        // Completing flip 1 promotes slot 1 to OnScreen and frees slot 0.
        assert_eq!(ring.complete_pending_flip(), Some(1));
        assert_eq!(ring.on_screen_slot(), Some(1));
        assert_eq!(ring.queued_flip_slot(), None);
        assert_eq!(ring.slot_state(0), Some(ScanoutSlotState::Free));

        // Aborting slot 2 returns it to Free cleanly.
        ring.release_rendering_slot(s2);
        assert_eq!(ring.slot_state(2), Some(ScanoutSlotState::Free));
    }
}
