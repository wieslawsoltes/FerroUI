//! Direct-scanout DRM/KMS output backend for ProGPU (`ferroui-progpu` and
//! `ferroui-progpu-rust`) and fullscreen Wayland client direct scanout in Ferro Desktop.
//!
//! [`ProGpuDrmOutput`] bypasses X11, Wayland, EGL, and `/dev/fb0` entirely:
//! - Allocates a triple-buffered KMS scanout ring (`DRM_FORMAT_XRGB8888` via PRIME-exported
//!   KMS buffers or GBM scanout BOs).
//! - Exposes [`IDirectScanoutPlatformSurface`] so ProGPU render targets render directly into
//!   primary-plane scanout slots (zero-copy Vulkan DMA-BUF import in `ferroui-progpu-rust`, or
//!   mapped KMS scanout fallback on software/vkms drivers and `ferroui-progpu`).
//! - Commits frames via [`DrmAtomicController`] (`DRM_MODE_ATOMIC_NONBLOCK |
//!   DRM_MODE_PAGE_FLIP_EVENT`, `FB_DAMAGE_CLIPS`, VRR, DPMS, async flip) with batched
//!   [`DrmHardwareCursorController`] updates and clean legacy KMS fallback.
//! - Provides external fullscreen buffer direct scanout (`present_external_dmabuf` and
//!   `present_external_rgba8888`) validated with `DRM_MODE_ATOMIC_TEST_ONLY` for Ferro Desktop.

use super::drm::lib_drm::{drmModeModeInfo, drm_mode_rect, gbm_color_formats};
use super::drm_atomic::{AtomicPlaneState, DrmAtomicController, DrmDpmsMode};
use super::drm_cursor::DrmHardwareCursorController;
use super::drm_output::rotated_size;
use super::output_backend_selection::{
    select_scanout_modifier_flags, DisplaySurfaceGeometry, DmaBufScanoutRing, DEFAULT_SCANOUT_SLOTS,
    DRM_FORMAT_MOD_INVALID, DRM_FORMAT_MOD_LINEAR,
};
use super::{DrmPlatformHandle, IOutputBackend};
use crate::DrmOutputOptions;
use ferroui_geometry::{PixelSize, SurfaceOrientation};
use ferroui_graphics_contracts::platform::surfaces::{
    DirectScanoutBufferKind, DirectScanoutDamageRect, DirectScanoutPixelFormat, DirectScanoutPresentOutcome,
    DirectScanoutStats, IDirectScanoutBuffer, IDirectScanoutPlatformSurface, IDirectScanoutRenderTarget,
    IPlatformRenderSurface, IPlatformRenderSurfaceRenderTarget,
};
use ferroui_graphics_contracts::platform::{
    ISurfaceOrientation, PlatformRenderTargetState, RenderTargetSceneInfo,
};
use ferroui_windowing_contracts::platform::IPlatformHandle;
use std::any::{Any, TypeId};
use std::cell::Cell;
use std::io;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Buffer allocation strategy for [`ProGpuDrmOutput`] primary-plane scanout slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ProGpuScanoutAllocationMode {
    /// Allocate CPU-mappable KMS dumb buffers and export PRIME DMA-BUF file descriptors when
    /// supported, enabling both zero-copy Vulkan DMA-BUF import and CPU-mapped fallback.
    #[default]
    Auto,
    /// Allocate scanout buffers directly from `libgbm` (`GBM_BO_USE_SCANOUT | GBM_BO_USE_RENDERING`)
    /// for GPU-only zero-copy DMA-BUF scanout, falling back to [`Auto`](Self::Auto) if GBM fails.
    PreferGbmDmaBuf,
    /// Allocate CPU-mappable KMS dumb buffers only (ideal for `vkms` and software/virtual GPUs).
    MappedDumbOnly,
}

/// Configuration options for [`ProGpuDrmOutput`].
#[derive(Clone, Debug, PartialEq)]
pub struct ProGpuDrmOutputOptions {
    /// Shared DRM connector, mode, scaling, orientation, atomic, VRR, and cursor options.
    pub drm_options: DrmOutputOptions,
    /// Scanout buffer allocation strategy.
    pub allocation_mode: ProGpuScanoutAllocationMode,
    /// Number of scanout slots in the ring buffer (clamped to `2..=4`, default `3`).
    pub slot_count: usize,
}

impl Default for ProGpuDrmOutputOptions {
    fn default() -> Self {
        Self {
            drm_options: DrmOutputOptions::default(),
            allocation_mode: ProGpuScanoutAllocationMode::Auto,
            slot_count: DEFAULT_SCANOUT_SLOTS,
        }
    }
}

/// External DMA-BUF buffer descriptor submitted by a fullscreen Wayland client for
/// zero-copy primary-plane direct scanout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExternalDmaBufDescriptor {
    /// Borrowed DMA-BUF file descriptor valid for the duration of the import call.
    pub fd: i32,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub offset: u32,
    pub drm_format: u32,
    pub modifier: u64,
}

/// Allocated primary-plane KMS scanout slot managed by [`ProGpuScanoutOps`].
#[derive(Debug)]
pub(crate) struct AllocatedScanoutSlot {
    pub slot_id: u64,
    pub fb_id: u32,
    pub width: u32,
    pub height: u32,
    pub format: DirectScanoutPixelFormat,
    pub kind: DirectScanoutBufferKind,
}

/// Imported KMS framebuffer handle for an external fullscreen DMA-BUF client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ImportedExternalFb {
    pub fb_id: u32,
    pub gem_handle: u32,
}

/// Low-level KMS scanout allocation and event-wait hooks, abstracted for unit testing.
pub(crate) trait ProGpuScanoutOps: Send + Sync {
    fn drm_fd(&self) -> i32;
    fn allocate_slot(
        &self,
        width: u32,
        height: u32,
        mode: ProGpuScanoutAllocationMode,
    ) -> io::Result<AllocatedScanoutSlot>;
    fn free_slot(&self, slot: AllocatedScanoutSlot);
    fn with_slot_mapped(&self, slot_id: u64, writer: &mut dyn FnMut(&mut [u8], u32)) -> bool;
    fn import_external_dmabuf(&self, desc: &ExternalDmaBufDescriptor) -> io::Result<ImportedExternalFb>;
    fn free_external_fb(&self, fb: ImportedExternalFb);
    fn wait_for_flip_event(&self, flip_pending: &AtomicBool);
}

struct RingRuntime {
    mode: drmModeModeInfo,
    slots: Vec<AllocatedScanoutSlot>,
    ring: DmaBufScanoutRing,
    overlays: Vec<AtomicPlaneState>,
    modeset_done: bool,
    external_active: bool,
    external_on_screen: Option<ImportedExternalFb>,
    external_queued: Option<ImportedExternalFb>,
    stats: DirectScanoutStats,
}

struct Inner {
    /// Declared before `ops` so cursor dumb buffers and atomic blobs are released before `DrmCard` closes.
    hardware_cursor: Option<Arc<DrmHardwareCursorController>>,
    atomic: Arc<DrmAtomicController>,
    ops: Arc<dyn ProGpuScanoutOps>,
    available_modes: Vec<drmModeModeInfo>,
    crtc_id: u32,
    options: Mutex<ProGpuDrmOutputOptions>,
    runtime: Mutex<RingRuntime>,
    /// Heap-stable flag passed as `user_data` to `drmModeAtomicCommit` / `drmModePageFlip`.
    /// `Drop` drains any pending flip before freeing `Inner`.
    flip_pending: Box<AtomicBool>,
    disposed: AtomicBool,
}

fn resolve_primary_dmabuf_fourcc(atomic: &DrmAtomicController, drm_format: u32, modifier: u64) -> Option<u32> {
    let Some(primary) = atomic.primary_plane() else {
        return Some(drm_format);
    };
    if primary.supports_format_modifier(drm_format, modifier) {
        return Some(drm_format);
    }
    // Many EGL/Vulkan clients allocate ARGB8888/ABGR8888 even for opaque fullscreen windows;
    // display controllers whose primary plane only advertises opaque XRGB/XBGR scan out the
    // identical memory layout cleanly when imported with the opaque fourcc.
    let opaque_fallback = match drm_format {
        gbm_color_formats::GBM_FORMAT_ARGB8888 => Some(gbm_color_formats::GBM_FORMAT_XRGB8888),
        gbm_color_formats::GBM_FORMAT_ABGR8888 => Some(gbm_color_formats::GBM_FORMAT_XBGR8888),
        _ => None,
    };
    opaque_fallback.filter(|&alt| primary.supports_format_modifier(alt, modifier))
}

impl Inner {
    fn current_mode(&self) -> drmModeModeInfo {
        self.runtime.lock().unwrap_or_else(PoisonError::into_inner).mode
    }

    fn geometry(&self) -> DisplaySurfaceGeometry {
        let resolution = self.current_mode().resolution();
        let opts = self.options.lock().unwrap_or_else(PoisonError::into_inner);
        DisplaySurfaceGeometry::compute(resolution, opts.drm_options.scaling, opts.drm_options.orientation)
    }

    fn ensure_slots_locked(&self, rt: &mut RingRuntime) -> io::Result<()> {
        if !rt.slots.is_empty() {
            return Ok(());
        }
        let opts = self.options.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let count = opts.slot_count.clamp(2, 4);
        let width = rt.mode.hdisplay.max(1) as u32;
        let height = rt.mode.vdisplay.max(1) as u32;
        let mut allocated = Vec::with_capacity(count);
        for _ in 0..count {
            match self.ops.allocate_slot(width, height, opts.allocation_mode) {
                Ok(slot) => allocated.push(slot),
                Err(err) => {
                    for s in allocated {
                        self.ops.free_slot(s);
                    }
                    return Err(err);
                }
            }
        }
        rt.slots = allocated;
        rt.ring = DmaBufScanoutRing::new(count);
        Ok(())
    }

    fn wait_for_pending_flip_locked(&self, rt: &mut RingRuntime) {
        if !self.flip_pending.load(Ordering::Acquire) {
            return;
        }
        self.ops.wait_for_flip_event(&self.flip_pending);
        rt.ring.complete_pending_flip();
        if let Some(promoted_ext) = rt.external_queued.take() {
            if let Some(old_ext) = rt.external_on_screen.replace(promoted_ext) {
                self.ops.free_external_fb(old_ext);
            }
        } else {
            // The completed flip presented a ring slot, replacing any previously scanned-out external FB.
            if let Some(old_ext) = rt.external_on_screen.take() {
                self.ops.free_external_fb(old_ext);
            }
        }
    }

    fn flip_user_data(&self) -> usize {
        (&*self.flip_pending as *const AtomicBool) as usize
    }

    fn convert_damage_rects(&self, mode: &drmModeModeInfo, damage: &[DirectScanoutDamageRect]) -> Vec<drm_mode_rect> {
        let max_w = mode.hdisplay as i32;
        let max_h = mode.vdisplay as i32;
        damage
            .iter()
            .filter_map(|r| r.clamp_to_bounds(max_w, max_h))
            .map(|r| drm_mode_rect {
                x1: r.x,
                y1: r.y,
                x2: r.x + r.width,
                y2: r.y + r.height,
            })
            .collect()
    }

    fn submit_slot(
        &self,
        slot_index: usize,
        damage: &[DirectScanoutDamageRect],
        zero_copy: bool,
        is_external: bool,
    ) -> DirectScanoutPresentOutcome {
        if self.disposed.load(Ordering::Acquire) {
            return DirectScanoutPresentOutcome::SurfaceLost;
        }
        let mut rt = self.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        if !is_external && rt.external_active {
            // An external fullscreen Wayland client owns the primary plane; do not let background
            // UI repaints clobber direct scanout.
            rt.ring.release_rendering_slot(slot_index);
            return DirectScanoutPresentOutcome::Busy;
        }
        let Some(fb_id) = rt.slots.get(slot_index).map(|s| s.fb_id) else {
            return DirectScanoutPresentOutcome::SurfaceLost;
        };

        let is_initial = !rt.modeset_done;
        let cursor_state = if is_initial {
            self.hardware_cursor.as_ref().and_then(|c| c.current_atomic_state())
        } else {
            self.hardware_cursor.as_ref().and_then(|c| c.take_pending_atomic_state())
        };

        if is_initial {
            match self.atomic.commit_modeset(fb_id, cursor_state.as_ref()) {
                Ok(()) => {
                    rt.modeset_done = true;
                    rt.external_active = is_external;
                    rt.ring.mark_initial_on_screen(slot_index);
                    record_present_stats(&mut rt.stats, &self.atomic, self.hardware_cursor.is_some(), zero_copy);
                    return DirectScanoutPresentOutcome::Presented;
                }
                Err(_) => {
                    rt.ring.release_rendering_slot(slot_index);
                    return DirectScanoutPresentOutcome::SurfaceLost;
                }
            }
        }

        self.wait_for_pending_flip_locked(&mut rt);

        let clips = self.convert_damage_rects(&rt.mode, damage);
        self.flip_pending.store(true, Ordering::Release);
        match self.atomic.commit_page_flip_with_overlays(
            fb_id,
            &clips,
            &rt.overlays,
            cursor_state.as_ref(),
            self.flip_user_data(),
            None,
        ) {
            Ok(()) => {
                rt.external_active = is_external;
                rt.ring.mark_flip_queued(slot_index);
                record_present_stats(&mut rt.stats, &self.atomic, self.hardware_cursor.is_some(), zero_copy);
                DirectScanoutPresentOutcome::Presented
            }
            Err(err) => {
                self.flip_pending.store(false, Ordering::Release);
                if let (Some(cursor), Some(state)) = (&self.hardware_cursor, cursor_state) {
                    cursor.restore_pending_atomic_state(state);
                }
                rt.ring.release_rendering_slot(slot_index);
                if err.kind() == io::ErrorKind::WouldBlock || err.raw_os_error() == Some(libc::EBUSY) {
                    DirectScanoutPresentOutcome::Busy
                } else {
                    DirectScanoutPresentOutcome::SurfaceLost
                }
            }
        }
    }

    fn abort_slot(&self, slot_index: usize) {
        let mut rt = self.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        rt.ring.release_rendering_slot(slot_index);
    }

    fn cleanup(&self) {
        if self.disposed.swap(true, Ordering::AcqRel) {
            return;
        }
        let mut rt = self.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        self.wait_for_pending_flip_locked(&mut rt);
        if let Some(ext) = rt.external_queued.take() {
            self.ops.free_external_fb(ext);
        }
        if let Some(ext) = rt.external_on_screen.take() {
            self.ops.free_external_fb(ext);
        }
        for slot in std::mem::take(&mut rt.slots) {
            self.ops.free_slot(slot);
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.cleanup();
    }
}

fn record_present_stats(
    stats: &mut DirectScanoutStats,
    atomic: &DrmAtomicController,
    has_hw_cursor: bool,
    zero_copy: bool,
) {
    let atomic_stats = atomic.stats();
    stats.frames_presented += 1;
    if zero_copy {
        stats.zero_copy_frames += 1;
    } else {
        stats.mapped_frames += 1;
    }
    stats.atomic_commits = atomic_stats.modeset_commits + atomic_stats.atomic_page_flips;
    stats.legacy_flips = atomic_stats.legacy_page_flips;
    stats.test_only_rejections = atomic_stats.test_only_rejections;
    stats.atomic_active = atomic.is_atomic();
    stats.hardware_cursor_active = has_hw_cursor;
}

/// Fullscreen DRM/KMS direct-scanout output backend for ProGPU and Ferro Desktop.
pub struct ProGpuDrmOutput {
    inner: Arc<Inner>,
}

impl ProGpuDrmOutput {
    /// Opens the DRM card `path` (or auto-discovers `/dev/dri/card[0-9]+`) and initializes
    /// atomic modesetting, optional hardware cursor plane, and a direct-scanout primary-plane ring.
    #[cfg(target_os = "linux")]
    pub fn new(
        path: Option<&str>,
        connectors_force_probe: bool,
        options: Option<ProGpuDrmOutputOptions>,
    ) -> io::Result<Arc<Self>> {
        use super::drm_bindings::DrmCard;
        use super::drm_output::{get_crtc, select_connector, select_mode};
        use crate::HardwareCursorPolicy;

        let options = options.unwrap_or_default();
        let card = DrmCard::new(path)?;
        let resources = card.get_resources(connectors_force_probe)?;

        let Some(connector) = select_connector(resources.connectors(), Some(&options.drm_options)) else {
            return Err(io::Error::new(io::ErrorKind::NotFound, "Unable to find connected DRM connector"));
        };
        let Some(mode) = select_mode(connector, Some(&options.drm_options)) else {
            return Err(io::Error::new(io::ErrorKind::NotFound, "Unable to find a usable DRM mode"));
        };
        let available_modes: Vec<drmModeModeInfo> = connector.modes().iter().map(|m| m.mode).collect();
        let crtc_id = get_crtc(&resources, connector)?;
        let crtc_index = resources.crtc_index(crtc_id).unwrap_or(0);
        let fd = card.fd();

        let atomic = Arc::new(DrmAtomicController::new_linux(
            fd,
            crtc_id,
            crtc_index,
            connector.id(),
            mode.mode,
            &options.drm_options,
        )?);
        let hardware_cursor = if options.drm_options.enable_hardware_cursor
            && options.drm_options.cursor_policy != HardwareCursorPolicy::Disabled
        {
            DrmHardwareCursorController::new_linux(fd, crtc_id, atomic.clone(), mode.resolution(), &options.drm_options)
                .ok()
        } else {
            None
        };

        let ops: Arc<dyn ProGpuScanoutOps> = Arc::new(linux_imp::LinuxProGpuScanoutOps::new(card)?);
        Ok(Self::from_parts_with_modes(
            ops,
            atomic,
            hardware_cursor,
            crtc_id,
            mode.mode,
            available_modes,
            options,
        ))
    }

    /// Constructs a [`ProGpuDrmOutput`] from injected KMS controllers and scanout ops (used in unit tests).
    #[cfg(test)]
    pub(crate) fn from_parts(
        ops: Arc<dyn ProGpuScanoutOps>,
        atomic: Arc<DrmAtomicController>,
        hardware_cursor: Option<Arc<DrmHardwareCursorController>>,
        crtc_id: u32,
        mode: drmModeModeInfo,
        options: ProGpuDrmOutputOptions,
    ) -> Arc<Self> {
        Self::from_parts_with_modes(ops, atomic, hardware_cursor, crtc_id, mode, vec![mode], options)
    }

    pub(crate) fn from_parts_with_modes(
        ops: Arc<dyn ProGpuScanoutOps>,
        atomic: Arc<DrmAtomicController>,
        hardware_cursor: Option<Arc<DrmHardwareCursorController>>,
        crtc_id: u32,
        mode: drmModeModeInfo,
        available_modes: Vec<drmModeModeInfo>,
        options: ProGpuDrmOutputOptions,
    ) -> Arc<Self> {
        let initial_stats = DirectScanoutStats {
            atomic_active: atomic.is_atomic(),
            hardware_cursor_active: hardware_cursor.is_some(),
            ..DirectScanoutStats::default()
        };
        let slot_count = options.slot_count.clamp(2, 4);
        Arc::new(Self {
            inner: Arc::new(Inner {
                hardware_cursor,
                atomic,
                ops,
                available_modes,
                crtc_id,
                options: Mutex::new(options),
                runtime: Mutex::new(RingRuntime {
                    mode,
                    slots: Vec::new(),
                    ring: DmaBufScanoutRing::new(slot_count),
                    overlays: Vec::new(),
                    modeset_done: false,
                    external_active: false,
                    external_on_screen: None,
                    external_queued: None,
                    stats: initial_stats,
                }),
                flip_pending: Box::new(AtomicBool::new(false)),
                disposed: AtomicBool::new(false),
            }),
        })
    }

    /// Physical display resolution in hardware scanout orientation.
    pub fn physical_resolution(&self) -> PixelSize {
        self.inner.current_mode().resolution()
    }

    /// Connector display modes discovered at output initialization.
    pub fn available_modes(&self) -> &[drmModeModeInfo] {
        &self.inner.available_modes
    }

    /// Switches the output to `new_mode` at runtime: drains any pending flip, allocates a fresh
    /// scanout ring for the new resolution, validates and commits via `DrmAtomicController::switch_mode`,
    /// frees the previous scanout ring and external FBs, and updates the hardware cursor plane geometry.
    pub fn switch_mode(&self, new_mode: drmModeModeInfo) -> io::Result<()> {
        if self.inner.disposed.load(Ordering::Acquire) {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "ProGpuDrmOutput is disposed"));
        }
        let width = new_mode.hdisplay.max(1) as u32;
        let height = new_mode.vdisplay.max(1) as u32;
        let opts = self
            .inner
            .options
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let count = opts.slot_count.clamp(2, 4);

        let mut new_slots = Vec::with_capacity(count);
        for _ in 0..count {
            match self.inner.ops.allocate_slot(width, height, opts.allocation_mode) {
                Ok(slot) => new_slots.push(slot),
                Err(err) => {
                    for s in new_slots {
                        self.inner.ops.free_slot(s);
                    }
                    return Err(err);
                }
            }
        }
        let new_fb0 = new_slots[0].fb_id;

        let mut rt = self.inner.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        self.inner.wait_for_pending_flip_locked(&mut rt);

        let cursor_state = self
            .inner
            .hardware_cursor
            .as_ref()
            .and_then(|c| c.current_atomic_state());
        if let Err(err) = self
            .inner
            .atomic
            .switch_mode(new_mode, new_fb0, cursor_state.as_ref())
        {
            for s in new_slots {
                self.inner.ops.free_slot(s);
            }
            return Err(err);
        }

        // Old scanout buffers and external FBs are no longer scanning out after synchronous modeset.
        if let Some(ext) = rt.external_queued.take() {
            self.inner.ops.free_external_fb(ext);
        }
        if let Some(ext) = rt.external_on_screen.take() {
            self.inner.ops.free_external_fb(ext);
        }
        for old_slot in std::mem::replace(&mut rt.slots, new_slots) {
            self.inner.ops.free_slot(old_slot);
        }
        rt.mode = new_mode;
        rt.ring = DmaBufScanoutRing::new(count);
        rt.ring.mark_initial_on_screen(0);
        rt.modeset_done = true;
        rt.external_active = false;
        drop(rt);

        if let Some(cursor) = &self.inner.hardware_cursor {
            cursor.set_physical_resolution(new_mode.resolution());
        }
        Ok(())
    }

    /// Updates display orientation and propagates it to the hardware cursor plane.
    pub fn set_orientation(&self, value: SurfaceOrientation) {
        self.inner
            .options
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drm_options
            .orientation = value;
        if let Some(cursor) = &self.inner.hardware_cursor {
            cursor.set_orientation(value);
        }
    }

    pub fn crtc_id(&self) -> u32 {
        self.inner.crtc_id
    }

    pub fn drm_fd(&self) -> i32 {
        self.inner.ops.drm_fd()
    }

    pub fn atomic_controller(&self) -> &Arc<DrmAtomicController> {
        &self.inner.atomic
    }

    pub fn hardware_cursor(&self) -> Option<&Arc<DrmHardwareCursorController>> {
        self.inner.hardware_cursor.as_ref()
    }

    pub fn set_dpms_mode(&self, mode: DrmDpmsMode) -> io::Result<()> {
        self.inner.atomic.set_dpms_mode(mode)
    }

    pub fn set_vrr_enabled(&self, enabled: bool) -> io::Result<bool> {
        self.inner.atomic.set_vrr_enabled(enabled)
    }

    /// Validates whether `overlays` can be scanned out atomically alongside the current primary plane.
    pub fn test_overlay_planes(&self, overlays: &[AtomicPlaneState]) -> io::Result<bool> {
        let rt = self.inner.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        let fb_id = rt
            .external_on_screen
            .map(|e| e.fb_id)
            .or_else(|| rt.slots.first().map(|s| s.fb_id))
            .unwrap_or(0);
        if fb_id == 0 {
            return Ok(false);
        }
        let cursor = self
            .inner
            .hardware_cursor
            .as_ref()
            .and_then(|c| c.current_atomic_state());
        self.inner.atomic.test_planes(
            fb_id,
            rt.mode.hdisplay as u32,
            rt.mode.vdisplay as u32,
            overlays,
            cursor.as_ref(),
        )
    }

    /// Configures hardware overlay planes batched onto subsequent atomic page flips.
    pub fn set_overlay_planes(&self, overlays: Vec<AtomicPlaneState>) {
        self.inner
            .runtime
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .overlays = overlays;
    }

    /// Clears any configured hardware overlay planes.
    pub fn clear_overlay_planes(&self) {
        self.inner
            .runtime
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .overlays
            .clear();
    }

    pub fn is_external_scanout_active(&self) -> bool {
        self.inner
            .runtime
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .external_active
    }

    /// Validates via `DRM_MODE_ATOMIC_TEST_ONLY` whether an external fullscreen DMA-BUF
    /// (for example from a Wayland client in Ferro Desktop) can be scanned out directly on
    /// the primary plane without compositor blending.
    pub fn test_external_dmabuf_scanout(&self, desc: &ExternalDmaBufDescriptor) -> io::Result<bool> {
        if !self.inner.atomic.is_atomic() {
            return Ok(false);
        }
        let phys = self.physical_resolution();
        if desc.width != phys.width as u32 || desc.height != phys.height as u32 {
            return Ok(false);
        }
        let Some(effective_fourcc) =
            resolve_primary_dmabuf_fourcc(&self.inner.atomic, desc.drm_format, desc.modifier)
        else {
            return Ok(false);
        };
        let effective_desc = ExternalDmaBufDescriptor { drm_format: effective_fourcc, ..*desc };
        let imported = self.inner.ops.import_external_dmabuf(&effective_desc)?;
        let cursor = self.inner.hardware_cursor.as_ref().and_then(|c| c.current_atomic_state());
        let accepted = self
            .inner
            .atomic
            .test_primary_fb(imported.fb_id, desc.width, desc.height, cursor.as_ref());
        self.inner.ops.free_external_fb(imported);
        accepted
    }

    /// Directly presents an external fullscreen DMA-BUF onto the DRM/KMS primary plane,
    /// bypassing FerroUI composition. Runs `DRM_MODE_ATOMIC_TEST_ONLY` first so incompatible
    /// client buffers fall back cleanly to normal composition with zero visual glitches.
    pub fn present_external_dmabuf(
        &self,
        desc: &ExternalDmaBufDescriptor,
    ) -> io::Result<DirectScanoutPresentOutcome> {
        if self.inner.disposed.load(Ordering::Acquire) {
            return Ok(DirectScanoutPresentOutcome::SurfaceLost);
        }
        let phys = self.physical_resolution();
        if desc.width != phys.width as u32 || desc.height != phys.height as u32 {
            return Ok(DirectScanoutPresentOutcome::AtomicTestRejected);
        }
        let Some(effective_fourcc) =
            resolve_primary_dmabuf_fourcc(&self.inner.atomic, desc.drm_format, desc.modifier)
        else {
            return Ok(DirectScanoutPresentOutcome::AtomicTestRejected);
        };
        let effective_desc = ExternalDmaBufDescriptor { drm_format: effective_fourcc, ..*desc };
        let imported = self.inner.ops.import_external_dmabuf(&effective_desc)?;

        let mut rt = self.inner.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        let test_cursor = self
            .inner
            .hardware_cursor
            .as_ref()
            .and_then(|c| c.current_atomic_state());

        if self.inner.atomic.is_atomic() {
            let ok = self
                .inner
                .atomic
                .test_planes(imported.fb_id, desc.width, desc.height, &rt.overlays, test_cursor.as_ref())
                .unwrap_or(false);
            if !ok {
                self.inner.ops.free_external_fb(imported);
                rt.stats.test_only_rejections = self.inner.atomic.stats().test_only_rejections;
                return Ok(DirectScanoutPresentOutcome::AtomicTestRejected);
            }
        }

        if !rt.modeset_done {
            match self.inner.atomic.commit_modeset(imported.fb_id, test_cursor.as_ref()) {
                Ok(()) => {
                    rt.modeset_done = true;
                    rt.external_active = true;
                    if let Some(old) = rt.external_on_screen.replace(imported) {
                        self.inner.ops.free_external_fb(old);
                    }
                    record_present_stats(&mut rt.stats, &self.inner.atomic, self.inner.hardware_cursor.is_some(), true);
                    return Ok(DirectScanoutPresentOutcome::Presented);
                }
                Err(_) => {
                    self.inner.ops.free_external_fb(imported);
                    return Ok(DirectScanoutPresentOutcome::SurfaceLost);
                }
            }
        }

        self.inner.wait_for_pending_flip_locked(&mut rt);
        // Only attach cursor state when a cursor update is actually pending, so unchanged
        // cursors do not needlessly suppress DRM_MODE_PAGE_FLIP_ASYNC on fullscreen clients.
        let pending_cursor = self
            .inner
            .hardware_cursor
            .as_ref()
            .and_then(|c| c.take_pending_atomic_state());
        self.inner.flip_pending.store(true, Ordering::Release);
        match self.inner.atomic.commit_page_flip_with_overlays(
            imported.fb_id,
            &[],
            &rt.overlays,
            pending_cursor.as_ref(),
            self.inner.flip_user_data(),
            None,
        ) {
            Ok(()) => {
                rt.external_active = true;
                rt.external_queued = Some(imported);
                record_present_stats(&mut rt.stats, &self.inner.atomic, self.inner.hardware_cursor.is_some(), true);
                Ok(DirectScanoutPresentOutcome::Presented)
            }
            Err(err) => {
                self.inner.flip_pending.store(false, Ordering::Release);
                if let (Some(cursor), Some(state)) = (&self.inner.hardware_cursor, pending_cursor) {
                    cursor.restore_pending_atomic_state(state);
                }
                self.inner.ops.free_external_fb(imported);
                if err.kind() == io::ErrorKind::WouldBlock || err.raw_os_error() == Some(libc::EBUSY) {
                    Ok(DirectScanoutPresentOutcome::Busy)
                } else {
                    Ok(DirectScanoutPresentOutcome::SurfaceLost)
                }
            }
        }
    }

    /// Presents a fullscreen client's straight `RGBA8888` pixel buffer directly into a mapped
    /// primary-plane KMS scanout slot, bypassing FerroUI UI composition.
    pub fn present_external_rgba8888(
        &self,
        width: u32,
        height: u32,
        rgba_pixels: &[u8],
    ) -> io::Result<DirectScanoutPresentOutcome> {
        let phys = self.physical_resolution();
        if width != phys.width as u32 || height != phys.height as u32 {
            return Ok(DirectScanoutPresentOutcome::AtomicTestRejected);
        }
        let expected_len = (width as usize).saturating_mul(height as usize).saturating_mul(4);
        if rgba_pixels.len() < expected_len {
            return Ok(DirectScanoutPresentOutcome::AtomicTestRejected);
        }

        let (slot_index, slot_id) = {
            let mut rt = self.inner.runtime.lock().unwrap_or_else(PoisonError::into_inner);
            self.inner.ensure_slots_locked(&mut rt)?;
            let idx = loop {
                if let Some(i) = rt.ring.try_acquire_free() {
                    break i;
                }
                if !self.inner.flip_pending.load(Ordering::Acquire) {
                    return Ok(DirectScanoutPresentOutcome::Busy);
                }
                self.inner.wait_for_pending_flip_locked(&mut rt);
            };
            (idx, rt.slots[idx].slot_id)
        };

        let mut uploaded = false;
        let mapped = self.inner.ops.with_slot_mapped(slot_id, &mut |dst, dst_stride| {
            let w = width as usize;
            let h = height as usize;
            let dst_stride = dst_stride as usize;
            for y in 0..h {
                let src_row = &rgba_pixels[y * w * 4..(y + 1) * w * 4];
                let dst_start = y * dst_stride;
                if dst_start + w * 4 > dst.len() {
                    break;
                }
                let dst_row = &mut dst[dst_start..dst_start + w * 4];
                for x in 0..w {
                    let s = x * 4;
                    // RGBA -> XRGB8888 (B, G, R, 0xFF in little-endian memory).
                    dst_row[s] = src_row[s + 2];
                    dst_row[s + 1] = src_row[s + 1];
                    dst_row[s + 2] = src_row[s];
                    dst_row[s + 3] = 0xFF;
                }
            }
            uploaded = true;
        });

        if !mapped || !uploaded {
            self.inner.abort_slot(slot_index);
            return Ok(DirectScanoutPresentOutcome::AtomicTestRejected);
        }

        Ok(self.inner.submit_slot(slot_index, &[], false, true))
    }

    /// Presents a fullscreen client's premultiplied `BGRA8888` / `XRGB8888` pixel buffer directly
    /// into a mapped primary-plane KMS scanout slot without per-pixel channel swizzling.
    pub fn present_external_bgra8888(
        &self,
        width: u32,
        height: u32,
        bgra_pixels: &[u8],
    ) -> io::Result<DirectScanoutPresentOutcome> {
        let phys = self.physical_resolution();
        if width != phys.width as u32 || height != phys.height as u32 {
            return Ok(DirectScanoutPresentOutcome::AtomicTestRejected);
        }
        let expected_len = (width as usize).saturating_mul(height as usize).saturating_mul(4);
        if bgra_pixels.len() < expected_len {
            return Ok(DirectScanoutPresentOutcome::AtomicTestRejected);
        }

        let (slot_index, slot_id) = {
            let mut rt = self.inner.runtime.lock().unwrap_or_else(PoisonError::into_inner);
            self.inner.ensure_slots_locked(&mut rt)?;
            let idx = loop {
                if let Some(i) = rt.ring.try_acquire_free() {
                    break i;
                }
                if !self.inner.flip_pending.load(Ordering::Acquire) {
                    return Ok(DirectScanoutPresentOutcome::Busy);
                }
                self.inner.wait_for_pending_flip_locked(&mut rt);
            };
            (idx, rt.slots[idx].slot_id)
        };

        let mut uploaded = false;
        let mapped = self.inner.ops.with_slot_mapped(slot_id, &mut |dst, dst_stride| {
            let row_bytes = (width as usize) * 4;
            let h = height as usize;
            let dst_stride = dst_stride as usize;
            for y in 0..h {
                let src_row = &bgra_pixels[y * row_bytes..(y + 1) * row_bytes];
                let dst_start = y * dst_stride;
                if dst_start + row_bytes > dst.len() {
                    break;
                }
                dst[dst_start..dst_start + row_bytes].copy_from_slice(src_row);
            }
            uploaded = true;
        });

        if !mapped || !uploaded {
            self.inner.abort_slot(slot_index);
            return Ok(DirectScanoutPresentOutcome::AtomicTestRejected);
        }

        Ok(self.inner.submit_slot(slot_index, &[], false, true))
    }

    /// Marks external fullscreen direct scanout as inactive so FerroUI composition resumes.
    pub fn end_external_scanout(&self) {
        self.inner
            .runtime
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .external_active = false;
    }
}

impl IPlatformRenderSurface for ProGpuDrmOutput {
    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind == TypeId::of::<dyn IDirectScanoutPlatformSurface>() {
            let view: Rc<dyn IDirectScanoutPlatformSurface> =
                Rc::new(ProGpuDrmOutput { inner: self.inner.clone() });
            return Some(Rc::new(view));
        }
        None
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn is_ready(&self) -> bool {
        !self.inner.disposed.load(Ordering::Acquire)
    }
}

impl IDirectScanoutPlatformSurface for ProGpuDrmOutput {
    fn is_direct_scanout_eligible(&self) -> bool {
        !self.inner.disposed.load(Ordering::Acquire)
    }

    fn create_direct_scanout_render_target(&self) -> Rc<dyn IDirectScanoutRenderTarget> {
        Rc::new(ProGpuDrmRenderTarget {
            inner: self.inner.clone(),
            disposed: Cell::new(false),
        })
    }

    fn direct_scanout_stats(&self) -> DirectScanoutStats {
        let rt = self.inner.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        let mut stats = rt.stats;
        let atomic_stats = self.inner.atomic.stats();
        stats.atomic_active = self.inner.atomic.is_atomic();
        stats.hardware_cursor_active = self.inner.hardware_cursor.is_some();
        stats.test_only_rejections = atomic_stats.test_only_rejections;
        stats
    }
}

impl IOutputBackend for ProGpuDrmOutput {
    fn pixel_size(&self) -> PixelSize {
        let geom = self.inner.geometry();
        rotated_size(geom.orientation, geom.physical_resolution)
    }

    fn scaling(&self) -> f64 {
        self.inner.geometry().scaling
    }

    fn set_scaling(&self, value: f64) {
        self.inner
            .options
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drm_options
            .scaling = value;
        if let Some(cursor) = &self.inner.hardware_cursor {
            cursor.set_scaling(value);
        }
    }

    fn as_render_surface(self: Arc<Self>) -> Arc<dyn IPlatformRenderSurface> {
        self
    }

    fn as_surface_orientation(&self) -> Option<&dyn ISurfaceOrientation> {
        Some(self)
    }

    fn platform_handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        Some(Rc::new(DrmPlatformHandle::new(self.inner.ops.drm_fd(), self.inner.crtc_id)))
    }

    fn atomic_controller(&self) -> Option<Arc<DrmAtomicController>> {
        Some(self.inner.atomic.clone())
    }

    fn hardware_cursor(&self) -> Option<Arc<DrmHardwareCursorController>> {
        self.inner.hardware_cursor.clone()
    }
}

impl ISurfaceOrientation for ProGpuDrmOutput {
    fn orientation(&self) -> SurfaceOrientation {
        self.inner.geometry().orientation
    }
}

struct ProGpuDrmRenderTarget {
    inner: Arc<Inner>,
    disposed: Cell<bool>,
}

impl IPlatformRenderSurfaceRenderTarget for ProGpuDrmRenderTarget {
    fn state(&self) -> PlatformRenderTargetState {
        if self.disposed.get() || self.inner.disposed.load(Ordering::Acquire) {
            PlatformRenderTargetState::DISPOSED
        } else {
            PlatformRenderTargetState::READY
        }
    }
}

impl IDirectScanoutRenderTarget for ProGpuDrmRenderTarget {
    fn acquire_next_buffer(&self, _scene_info: &RenderTargetSceneInfo) -> Option<Rc<dyn IDirectScanoutBuffer>> {
        if self.disposed.get() || self.inner.disposed.load(Ordering::Acquire) {
            return None;
        }
        let mut rt = self.inner.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        if rt.external_active {
            return None;
        }
        if self.inner.ensure_slots_locked(&mut rt).is_err() {
            return None;
        }

        let slot_index = loop {
            if let Some(idx) = rt.ring.try_acquire_free() {
                break idx;
            }
            if !self.inner.flip_pending.load(Ordering::Acquire) {
                return None;
            }
            self.inner.wait_for_pending_flip_locked(&mut rt);
        };

        let slot = &rt.slots[slot_index];
        let scaling = {
            let opts = self.inner.options.lock().unwrap_or_else(PoisonError::into_inner);
            DisplaySurfaceGeometry::compute(
                rt.mode.resolution(),
                opts.drm_options.scaling,
                opts.drm_options.orientation,
            )
            .scaling
        };
        Some(Rc::new(ProGpuDrmScanoutBuffer {
            inner: self.inner.clone(),
            slot_index,
            slot_id: slot.slot_id,
            size: PixelSize::new(slot.width as i32, slot.height as i32),
            scaling,
            format: slot.format,
            kind: slot.kind,
            zero_copy: Cell::new(false),
            finalized: Cell::new(None),
        }))
    }

    fn supports_zero_copy_dmabuf(&self) -> bool {
        let rt = self.inner.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(first) = rt.slots.first() {
            matches!(first.kind, DirectScanoutBufferKind::DmaBuf { .. })
        } else {
            self.inner
                .options
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .allocation_mode
                != ProGpuScanoutAllocationMode::MappedDumbOnly
                && self.inner.atomic.capabilities().prime
        }
    }

    fn supports_damage_clips(&self) -> bool {
        self.inner.atomic.supports_damage_clips()
    }

    fn required_rotation_for_orientation(&self) -> SurfaceOrientation {
        self.inner.geometry().orientation
    }

    fn dispose(&self) {
        self.disposed.set(true);
    }
}

struct ProGpuDrmScanoutBuffer {
    inner: Arc<Inner>,
    slot_index: usize,
    slot_id: u64,
    size: PixelSize,
    scaling: f64,
    format: DirectScanoutPixelFormat,
    kind: DirectScanoutBufferKind,
    zero_copy: Cell<bool>,
    finalized: Cell<Option<DirectScanoutPresentOutcome>>,
}

impl IDirectScanoutBuffer for ProGpuDrmScanoutBuffer {
    fn slot(&self) -> u32 {
        self.slot_index as u32
    }

    fn size(&self) -> PixelSize {
        self.size
    }

    fn scaling(&self) -> f64 {
        self.scaling
    }

    fn format(&self) -> DirectScanoutPixelFormat {
        self.format
    }

    fn buffer_kind(&self) -> DirectScanoutBufferKind {
        self.kind
    }

    fn with_mapped_data(&self, writer: &mut dyn FnMut(&mut [u8], u32)) -> bool {
        if self.finalized.get().is_some() {
            return false;
        }
        self.inner.ops.with_slot_mapped(self.slot_id, writer)
    }

    fn submit(&self, damage: &[DirectScanoutDamageRect]) -> DirectScanoutPresentOutcome {
        if let Some(prev) = self.finalized.get() {
            return prev;
        }
        let outcome = self.inner.submit_slot(self.slot_index, damage, self.zero_copy.get(), false);
        self.finalized.set(Some(outcome));
        outcome
    }

    fn mark_zero_copy_rendered(&self) {
        self.zero_copy.set(true);
    }

    fn abort(&self) {
        if self.finalized.get().is_none() {
            self.finalized.set(Some(DirectScanoutPresentOutcome::Busy));
            self.inner.abort_slot(self.slot_index);
        }
    }
}

impl Drop for ProGpuDrmScanoutBuffer {
    fn drop(&mut self) {
        if self.finalized.get().is_none() {
            self.inner.abort_slot(self.slot_index);
        }
    }
}

#[cfg(target_os = "linux")]
mod linux_imp {
    use super::*;
    use crate::output::drm::lib_drm::{
        drm_mode_create_dumb, drm_mode_destroy_dumb, DrmEventContext, GbmBoFlags, LibDrm, DRM_IOCTL_MODE_CREATE_DUMB,
        DRM_IOCTL_MODE_DESTROY_DUMB,
    };
    use crate::output::drm_bindings::DrmCard;
    use crate::output::drm_scanout::{drm_gem_close, drm_mode_map_dumb, DRM_IOCTL_GEM_CLOSE, DRM_IOCTL_MODE_MAP_DUMB};
    use std::collections::HashMap;
    use std::ffi::{c_int, c_uint, c_void};
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

    const DRM_CLOEXEC: u32 = libc::O_CLOEXEC as u32;
    const DRM_RDWR: u32 = libc::O_RDWR as u32;

    unsafe extern "C" fn progpu_flip_cb(
        _fd: c_int,
        _sequence: c_uint,
        _tv_sec: c_uint,
        _tv_usec: c_uint,
        user_data: *mut c_void,
    ) {
        if !user_data.is_null() {
            // SAFETY: `user_data` points to `Inner::flip_pending`, which stays alive until all flips drain.
            unsafe { (*user_data.cast::<AtomicBool>()).store(false, Ordering::Release) };
        }
    }

    enum SlotBacking {
        Dumb {
            handle: u32,
            pitch: u32,
            size: usize,
            mapped: usize,
            _dmabuf_fd: Option<OwnedFd>,
        },
        Gbm {
            bo: usize,
            _dmabuf_fd: OwnedFd,
        },
    }

    pub(crate) struct LinuxProGpuScanoutOps {
        card: DrmCard,
        lib: &'static LibDrm,
        gbm_device: Option<usize>,
        slots: Mutex<HashMap<u64, SlotBacking>>,
        next_slot_id: Mutex<u64>,
    }

    impl LinuxProGpuScanoutOps {
        pub(crate) fn new(card: DrmCard) -> io::Result<Self> {
            let lib = LibDrm::get()?;
            // SAFETY: open DRM fd; gbm_device is optional (for PreferGbmDmaBuf).
            let gbm = unsafe { lib.gbm_create_device(card.fd()) };
            let gbm_device = (!gbm.is_null()).then_some(gbm as usize);
            Ok(Self {
                card,
                lib,
                gbm_device,
                slots: Mutex::new(HashMap::new()),
                next_slot_id: Mutex::new(1),
            })
        }

        fn alloc_dumb_slot(&self, width: u32, height: u32, export_prime: bool) -> io::Result<AllocatedScanoutSlot> {
            let fd = self.card.fd();
            let mut create = drm_mode_create_dumb {
                height,
                width,
                bpp: 32,
                flags: 0,
                handle: 0,
                pitch: 0,
                size: 0,
            };
            // SAFETY: valid DRM fd and stack `drm_mode_create_dumb`.
            if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_CREATE_DUMB as _, &mut create) } < 0 {
                return Err(io::Error::last_os_error());
            }

            let mut map = drm_mode_map_dumb { handle: create.handle, pad: 0, offset: 0 };
            // SAFETY: valid DRM fd and dumb buffer handle.
            if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_MAP_DUMB as _, &mut map) } < 0 {
                let err = io::Error::last_os_error();
                let mut destroy = drm_mode_destroy_dumb { handle: create.handle };
                // SAFETY: cleaning up dumb buffer on error.
                unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_DESTROY_DUMB as _, &mut destroy) };
                return Err(err);
            }

            let size = create.size as usize;
            // SAFETY: mapping dumb buffer returned by kernel.
            let ptr = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    size,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_SHARED,
                    fd,
                    map.offset as libc::off_t,
                )
            };
            if ptr == libc::MAP_FAILED {
                let err = io::Error::last_os_error();
                let mut destroy = drm_mode_destroy_dumb { handle: create.handle };
                // SAFETY: cleaning up dumb buffer on error.
                unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_DESTROY_DUMB as _, &mut destroy) };
                return Err(err);
            }

            let handles = [create.handle, 0, 0, 0];
            let pitches = [create.pitch, 0, 0, 0];
            let offsets = [0u32; 4];
            let mut fb_id = 0u32;
            // SAFETY: open DRM fd and 4-element arrays for XRGB8888 framebuffer creation.
            let fb_rc = unsafe {
                self.lib.drm_mode_add_fb2(
                    fd,
                    width,
                    height,
                    gbm_color_formats::GBM_FORMAT_XRGB8888,
                    &handles,
                    &pitches,
                    &offsets,
                    &mut fb_id,
                    0,
                )
            };
            if fb_rc != 0 {
                let err = io::Error::other(format!("drmModeAddFB2 failed ({fb_rc})"));
                // SAFETY: tearing down mmap and dumb buffer on error.
                unsafe {
                    libc::munmap(ptr, size);
                    let mut destroy = drm_mode_destroy_dumb { handle: create.handle };
                    libc::ioctl(fd, DRM_IOCTL_MODE_DESTROY_DUMB as _, &mut destroy);
                }
                return Err(err);
            }

            let dmabuf_fd = if export_prime {
                let mut prime_fd: c_int = -1;
                // SAFETY: exporting our dumb buffer GEM handle as a PRIME DMA-BUF fd.
                let rc = unsafe {
                    self.lib
                        .drm_prime_handle_to_fd(fd, create.handle, DRM_CLOEXEC | DRM_RDWR, &mut prime_fd)
                };
                if rc == 0 && prime_fd >= 0 {
                    // SAFETY: kernel handed us ownership of `prime_fd`.
                    Some(unsafe { OwnedFd::from_raw_fd(prime_fd) })
                } else {
                    None
                }
            } else {
                None
            };

            let kind = match &dmabuf_fd {
                Some(owned) => DirectScanoutBufferKind::DmaBuf {
                    fd: owned.as_raw_fd(),
                    stride: create.pitch,
                    offset: 0,
                    modifier: DRM_FORMAT_MOD_LINEAR,
                    memory_size: create.size,
                    drm_format: gbm_color_formats::GBM_FORMAT_XRGB8888,
                },
                None => DirectScanoutBufferKind::MappedScanout {
                    stride: create.pitch,
                    format: DirectScanoutPixelFormat::Xrgb8888,
                },
            };

            let mut next = self.next_slot_id.lock().unwrap_or_else(PoisonError::into_inner);
            let slot_id = *next;
            *next += 1;
            self.slots.lock().unwrap_or_else(PoisonError::into_inner).insert(
                slot_id,
                SlotBacking::Dumb {
                    handle: create.handle,
                    pitch: create.pitch,
                    size,
                    mapped: ptr as usize,
                    _dmabuf_fd: dmabuf_fd,
                },
            );

            Ok(AllocatedScanoutSlot {
                slot_id,
                fb_id,
                width,
                height,
                format: DirectScanoutPixelFormat::Xrgb8888,
                kind,
            })
        }

        fn alloc_gbm_slot(&self, width: u32, height: u32) -> io::Result<AllocatedScanoutSlot> {
            let Some(dev) = self.gbm_device else {
                return Err(io::Error::new(io::ErrorKind::Unsupported, "GBM device unavailable"));
            };
            // SAFETY: live GBM device handle.
            let mut bo = unsafe {
                self.lib.gbm_bo_create(
                    dev as *mut c_void,
                    width,
                    height,
                    gbm_color_formats::GBM_FORMAT_XRGB8888,
                    GbmBoFlags::GBM_BO_USE_SCANOUT | GbmBoFlags::GBM_BO_USE_RENDERING | GbmBoFlags::GBM_BO_USE_LINEAR,
                )
            };
            if bo.is_null() {
                // SAFETY: retry without linear hint for tiled-only scanout drivers.
                bo = unsafe {
                    self.lib.gbm_bo_create(
                        dev as *mut c_void,
                        width,
                        height,
                        gbm_color_formats::GBM_FORMAT_XRGB8888,
                        GbmBoFlags::GBM_BO_USE_SCANOUT | GbmBoFlags::GBM_BO_USE_RENDERING,
                    )
                };
            }
            if bo.is_null() {
                return Err(io::Error::other("gbm_bo_create failed"));
            }

            // SAFETY: `bo` is a valid GBM BO created above.
            let raw_fd = unsafe { self.lib.gbm_bo_get_fd(bo) };
            if raw_fd < 0 {
                // SAFETY: freeing GBM BO on export failure.
                unsafe { self.lib.gbm_bo_destroy(bo) };
                return Err(io::Error::other("gbm_bo_get_fd failed"));
            }
            // SAFETY: `gbm_bo_get_fd` transferred ownership of `raw_fd`.
            let dmabuf_fd = unsafe { OwnedFd::from_raw_fd(raw_fd) };
            // SAFETY: querying metadata of live GBM BO.
            let (stride, offset, handle, modifier) = unsafe {
                (
                    self.lib.gbm_bo_get_stride(bo),
                    self.lib.gbm_bo_get_offset(bo, 0),
                    self.lib.gbm_bo_get_handle(bo).u32,
                    self.lib.gbm_bo_get_modifier(bo).unwrap_or(DRM_FORMAT_MOD_INVALID),
                )
            };

            let handles = [handle, 0, 0, 0];
            let pitches = [stride, 0, 0, 0];
            let offsets = [offset, 0, 0, 0];
            let modifiers = [modifier, 0, 0, 0];
            let (use_mod, mod_flags) = select_scanout_modifier_flags(modifier);
            let mut fb_id = 0u32;
            let fb_rc = if use_mod {
                // SAFETY: open DRM fd and 4-element arrays.
                unsafe {
                    self.lib
                        .drm_mode_add_fb2_with_modifiers(
                            self.card.fd(),
                            width,
                            height,
                            gbm_color_formats::GBM_FORMAT_XRGB8888,
                            &handles,
                            &pitches,
                            &offsets,
                            &modifiers,
                            &mut fb_id,
                            mod_flags,
                        )
                        .unwrap_or(-1)
                }
            } else {
                -1
            };
            let fb_rc = if fb_rc != 0 {
                // SAFETY: fallback without explicit modifiers.
                unsafe {
                    self.lib.drm_mode_add_fb2(
                        self.card.fd(),
                        width,
                        height,
                        gbm_color_formats::GBM_FORMAT_XRGB8888,
                        &handles,
                        &pitches,
                        &offsets,
                        &mut fb_id,
                        0,
                    )
                }
            } else {
                0
            };
            if fb_rc != 0 {
                drop(dmabuf_fd);
                // SAFETY: freeing GBM BO on framebuffer creation error.
                unsafe { self.lib.gbm_bo_destroy(bo) };
                return Err(io::Error::other(format!("drmModeAddFB2 failed for GBM BO ({fb_rc})")));
            }

            let memory_size = u64::from(stride) * u64::from(height) + u64::from(offset);
            let kind = DirectScanoutBufferKind::DmaBuf {
                fd: dmabuf_fd.as_raw_fd(),
                stride,
                offset,
                modifier,
                memory_size,
                drm_format: gbm_color_formats::GBM_FORMAT_XRGB8888,
            };

            let mut next = self.next_slot_id.lock().unwrap_or_else(PoisonError::into_inner);
            let slot_id = *next;
            *next += 1;
            self.slots.lock().unwrap_or_else(PoisonError::into_inner).insert(
                slot_id,
                SlotBacking::Gbm { bo: bo as usize, _dmabuf_fd: dmabuf_fd },
            );

            Ok(AllocatedScanoutSlot {
                slot_id,
                fb_id,
                width,
                height,
                format: DirectScanoutPixelFormat::Xrgb8888,
                kind,
            })
        }
    }

    impl ProGpuScanoutOps for LinuxProGpuScanoutOps {
        fn drm_fd(&self) -> i32 {
            self.card.fd()
        }

        fn allocate_slot(
            &self,
            width: u32,
            height: u32,
            mode: ProGpuScanoutAllocationMode,
        ) -> io::Result<AllocatedScanoutSlot> {
            match mode {
                ProGpuScanoutAllocationMode::PreferGbmDmaBuf => self
                    .alloc_gbm_slot(width, height)
                    .or_else(|_| self.alloc_dumb_slot(width, height, true)),
                ProGpuScanoutAllocationMode::Auto => self
                    .alloc_dumb_slot(width, height, true)
                    .or_else(|_| self.alloc_gbm_slot(width, height)),
                ProGpuScanoutAllocationMode::MappedDumbOnly => self.alloc_dumb_slot(width, height, false),
            }
        }

        fn free_slot(&self, slot: AllocatedScanoutSlot) {
            let fd = self.card.fd();
            // SAFETY: removing the DRM FB allocated for this slot once.
            unsafe {
                self.lib.drm_mode_rm_fb(fd, slot.fb_id);
            }
            let Some(backing) = self.slots.lock().unwrap_or_else(PoisonError::into_inner).remove(&slot.slot_id) else {
                return;
            };
            match backing {
                SlotBacking::Dumb { handle, size, mapped, .. } => {
                    // SAFETY: unmapping and destroying the dumb buffer once.
                    unsafe {
                        if mapped != 0 {
                            libc::munmap(mapped as *mut c_void, size);
                        }
                        let mut destroy = drm_mode_destroy_dumb { handle };
                        libc::ioctl(fd, DRM_IOCTL_MODE_DESTROY_DUMB as _, &mut destroy);
                    }
                }
                SlotBacking::Gbm { bo, .. } => {
                    // SAFETY: destroying the GBM BO once.
                    unsafe {
                        self.lib.gbm_bo_destroy(bo as *mut c_void);
                    }
                }
            }
        }

        fn with_slot_mapped(&self, slot_id: u64, writer: &mut dyn FnMut(&mut [u8], u32)) -> bool {
            let slots = self.slots.lock().unwrap_or_else(PoisonError::into_inner);
            match slots.get(&slot_id) {
                Some(SlotBacking::Dumb { mapped, size, pitch, .. }) if *mapped != 0 => {
                    // SAFETY: `mapped` points to `size` writable bytes owned while lock is held.
                    let slice = unsafe { std::slice::from_raw_parts_mut(*mapped as *mut u8, *size) };
                    writer(slice, *pitch);
                    true
                }
                _ => false,
            }
        }

        fn import_external_dmabuf(&self, desc: &ExternalDmaBufDescriptor) -> io::Result<ImportedExternalFb> {
            let fd = self.card.fd();
            let mut gem_handle = 0u32;
            // SAFETY: importing caller's live DMA-BUF fd into our DRM device.
            let rc = unsafe { self.lib.drm_prime_fd_to_handle(fd, desc.fd, &mut gem_handle) };
            if rc != 0 {
                return Err(io::Error::other(format!("drmPrimeFDToHandle failed ({rc})")));
            }

            let handles = [gem_handle, 0, 0, 0];
            let pitches = [desc.stride, 0, 0, 0];
            let offsets = [desc.offset, 0, 0, 0];
            let modifiers = [desc.modifier, 0, 0, 0];
            let (use_mod, mod_flags) = select_scanout_modifier_flags(desc.modifier);
            let mut fb_id = 0u32;

            let fb_rc = if use_mod {
                // SAFETY: open DRM fd and 4-element plane arrays.
                unsafe {
                    self.lib
                        .drm_mode_add_fb2_with_modifiers(
                            fd,
                            desc.width,
                            desc.height,
                            desc.drm_format,
                            &handles,
                            &pitches,
                            &offsets,
                            &modifiers,
                            &mut fb_id,
                            mod_flags,
                        )
                        .unwrap_or(-1)
                }
            } else {
                -1
            };
            let fb_rc = if fb_rc != 0 {
                // SAFETY: fallback without explicit modifiers.
                unsafe {
                    self.lib.drm_mode_add_fb2(
                        fd,
                        desc.width,
                        desc.height,
                        desc.drm_format,
                        &handles,
                        &pitches,
                        &offsets,
                        &mut fb_id,
                        0,
                    )
                }
            } else {
                0
            };

            if fb_rc != 0 {
                let mut close = drm_gem_close { handle: gem_handle, pad: 0 };
                // SAFETY: closing GEM handle imported above on failure.
                unsafe { libc::ioctl(fd, DRM_IOCTL_GEM_CLOSE as _, &mut close) };
                return Err(io::Error::other(format!("drmModeAddFB2 failed for external DMA-BUF ({fb_rc})")));
            }

            Ok(ImportedExternalFb { fb_id, gem_handle })
        }

        fn free_external_fb(&self, fb: ImportedExternalFb) {
            let fd = self.card.fd();
            // SAFETY: removing external FB and closing its imported GEM handle once.
            unsafe {
                self.lib.drm_mode_rm_fb(fd, fb.fb_id);
                let mut close = drm_gem_close { handle: fb.gem_handle, pad: 0 };
                libc::ioctl(fd, DRM_IOCTL_GEM_CLOSE as _, &mut close);
            }
        }

        fn wait_for_flip_event(&self, flip_pending: &AtomicBool) {
            let fd = self.card.fd();
            let mut ctx = DrmEventContext {
                version: 4,
                page_flip_handler: Some(progpu_flip_cb),
                ..Default::default()
            };
            while flip_pending.load(Ordering::Acquire) {
                let mut pfd = libc::pollfd { events: libc::POLLIN, fd, revents: 0 };
                // SAFETY: polling open DRM fd and processing its flip completion event.
                unsafe {
                    let rv = libc::poll(&mut pfd, 1, 200);
                    if rv > 0 {
                        self.lib.drm_handle_event(fd, &mut ctx);
                    } else if rv == 0
                        || (rv < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted)
                    {
                        // Avoid indefinite hang or spin on teardown / unplugged DRM card.
                        flip_pending.store(false, Ordering::Release);
                    }
                }
            }
        }
    }

    impl Drop for LinuxProGpuScanoutOps {
        fn drop(&mut self) {
            if let Some(dev) = self.gbm_device.take() {
                // SAFETY: `gbm_device` created in `new` is destroyed once before `card` drops.
                unsafe {
                    self.lib.gbm_device_destroy(dev as *mut c_void);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::drm_atomic::tests::MockKmsAtomicOps;
    use crate::output::drm_bindings::tests::mode;
    use crate::output::drm_cursor::tests::MockCursorPlaneOps;
    use ferroui_geometry::Point;
    use ferroui_graphics_contracts::platform::surfaces::try_get_direct_scanout_surface;
    use ferroui_graphics_contracts::platform::CompositionTransparencyLevel;
    use std::collections::HashMap;

    #[derive(Default)]
    struct MockScanoutState {
        next_slot: u64,
        next_fb: u32,
        slots: HashMap<u64, (u32, Vec<u8>)>,
        freed_slots: Vec<u64>,
        external_fbs: Vec<ImportedExternalFb>,
        imported_fourccs: Vec<u32>,
        freed_external_fbs: Vec<ImportedExternalFb>,
        wait_calls: u64,
    }

    struct MockProGpuScanoutOps {
        state: Mutex<MockScanoutState>,
    }

    impl MockProGpuScanoutOps {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                state: Mutex::new(MockScanoutState { next_slot: 1, next_fb: 800, ..Default::default() }),
            })
        }
    }

    impl ProGpuScanoutOps for MockProGpuScanoutOps {
        fn drm_fd(&self) -> i32 {
            42
        }

        fn allocate_slot(
            &self,
            width: u32,
            height: u32,
            mode: ProGpuScanoutAllocationMode,
        ) -> io::Result<AllocatedScanoutSlot> {
            let mut st = self.state.lock().unwrap();
            let slot_id = st.next_slot;
            st.next_slot += 1;
            let fb_id = st.next_fb;
            st.next_fb += 1;
            let stride = width * 4;
            let bytes = vec![0u8; (stride * height) as usize];
            st.slots.insert(slot_id, (stride, bytes));
            let kind = if mode == ProGpuScanoutAllocationMode::MappedDumbOnly {
                DirectScanoutBufferKind::MappedScanout {
                    stride,
                    format: DirectScanoutPixelFormat::Xrgb8888,
                }
            } else {
                DirectScanoutBufferKind::DmaBuf {
                    fd: 100 + slot_id as i32,
                    stride,
                    offset: 0,
                    modifier: DRM_FORMAT_MOD_LINEAR,
                    memory_size: u64::from(stride) * u64::from(height),
                    drm_format: gbm_color_formats::GBM_FORMAT_XRGB8888,
                }
            };
            Ok(AllocatedScanoutSlot {
                slot_id,
                fb_id,
                width,
                height,
                format: DirectScanoutPixelFormat::Xrgb8888,
                kind,
            })
        }

        fn free_slot(&self, slot: AllocatedScanoutSlot) {
            let mut st = self.state.lock().unwrap();
            st.slots.remove(&slot.slot_id);
            st.freed_slots.push(slot.slot_id);
        }

        fn with_slot_mapped(&self, slot_id: u64, writer: &mut dyn FnMut(&mut [u8], u32)) -> bool {
            let mut st = self.state.lock().unwrap();
            let Some((stride, buf)) = st.slots.get_mut(&slot_id) else {
                return false;
            };
            let stride = *stride;
            writer(buf, stride);
            true
        }

        fn import_external_dmabuf(&self, desc: &ExternalDmaBufDescriptor) -> io::Result<ImportedExternalFb> {
            let mut st = self.state.lock().unwrap();
            let fb_id = st.next_fb;
            st.next_fb += 1;
            let imported = ImportedExternalFb { fb_id, gem_handle: fb_id + 1000 };
            st.external_fbs.push(imported);
            st.imported_fourccs.push(desc.drm_format);
            Ok(imported)
        }

        fn free_external_fb(&self, fb: ImportedExternalFb) {
            self.state.lock().unwrap().freed_external_fbs.push(fb);
        }

        fn wait_for_flip_event(&self, flip_pending: &AtomicBool) {
            self.state.lock().unwrap().wait_calls += 1;
            flip_pending.store(false, Ordering::Release);
        }
    }

    #[test]
    fn progpu_drm_output_exposes_direct_scanout_ring_damage_clips_and_cursor_batching() {
        let kms = MockKmsAtomicOps::new_atomic_ready();
        let cursor_ops = MockCursorPlaneOps::new(true);
        let scanout_ops = MockProGpuScanoutOps::new();

        let opts = ProGpuDrmOutputOptions {
            drm_options: DrmOutputOptions {
                scaling: 1.5,
                orientation: SurfaceOrientation::Rotation90,
                ..Default::default()
            },
            ..Default::default()
        };
        let atomic =
            Arc::new(DrmAtomicController::new_with_ops(kms.clone(), 10, 0, 20, mode(1920, 1080, true), &opts.drm_options).unwrap());
        let cursor = DrmHardwareCursorController::new_with_ops(
            cursor_ops.clone(),
            10,
            PixelSize::new(1920, 1080),
            &opts.drm_options,
        )
        .unwrap();

        let output = ProGpuDrmOutput::from_parts(
            scanout_ops.clone(),
            atomic,
            Some(cursor.clone()),
            10,
            mode(1920, 1080, true),
            opts,
        );

        // Rotation90 exchanges scene width and height.
        assert_eq!(output.pixel_size(), PixelSize::new(1080, 1920));
        assert_eq!(output.orientation(), SurfaceOrientation::Rotation90);

        let surface = try_get_direct_scanout_surface(output.as_ref()).expect("IDirectScanoutPlatformSurface exposed");
        assert!(surface.is_direct_scanout_eligible());
        let target = surface.create_direct_scanout_render_target();
        assert!(target.supports_zero_copy_dmabuf());
        assert!(target.supports_damage_clips());
        assert_eq!(target.required_rotation_for_orientation(), SurfaceOrientation::Rotation90);

        let scene = RenderTargetSceneInfo::new(output.pixel_size(), 1.5, CompositionTransparencyLevel::None);

        // Frame 1: initial modeset via mapped write.
        let buf0 = target.acquire_next_buffer(&scene).unwrap();
        assert_eq!(buf0.slot(), 0);
        assert!(matches!(buf0.buffer_kind(), DirectScanoutBufferKind::DmaBuf { .. }));
        assert!(buf0.with_mapped_data(&mut |bytes, stride| {
            assert_eq!(stride, 1920 * 4);
            bytes[0..4].copy_from_slice(&[0x11, 0x22, 0x33, 0xFF]);
        }));
        assert_eq!(buf0.submit(&[]), DirectScanoutPresentOutcome::Presented);
        // Submit is idempotent.
        assert_eq!(buf0.submit(&[]), DirectScanoutPresentOutcome::Presented);

        // Trigger a deferred cursor state (EBUSY) so frame 2 batches it into the atomic flip.
        cursor_ops.state.lock().unwrap().fail_atomic_once = true;
        cursor.set_logical_position(Point::new(100.0, 100.0));

        // Frame 2: zero-copy GPU-rendered flip with damage clip.
        let buf1 = target.acquire_next_buffer(&scene).unwrap();
        assert_eq!(buf1.slot(), 1);
        buf1.mark_zero_copy_rendered();
        assert_eq!(
            buf1.submit(&[DirectScanoutDamageRect::new(0, 0, 400, 300)]),
            DirectScanoutPresentOutcome::Presented
        );

        let stats = surface.direct_scanout_stats();
        assert_eq!(stats.frames_presented, 2);
        assert_eq!(stats.mapped_frames, 1);
        assert_eq!(stats.zero_copy_frames, 1);
        assert!(stats.atomic_active);
        assert!(stats.hardware_cursor_active);
        assert_eq!(kms.state.lock().unwrap().atomic_commits.len(), 2);

        // Dropping buffer without submit aborts and returns slot cleanly.
        {
            let buf2 = target.acquire_next_buffer(&scene).unwrap();
            assert_eq!(buf2.slot(), 2);
        }
        let buf2_again = target.acquire_next_buffer(&scene).unwrap();
        assert_eq!(buf2_again.slot(), 2);
        buf2_again.abort();

        drop(buf0);
        drop(buf1);
        drop(buf2_again);
        target.dispose();
        drop(target);
        drop(surface);
        drop(output);
        let freed = scanout_ops.state.lock().unwrap().freed_slots.len();
        assert_eq!(freed, 3);
    }

    #[test]
    fn external_dmabuf_and_rgba_fullscreen_direct_scanout_validates_and_reclaims_fbs() {
        let kms = MockKmsAtomicOps::new_atomic_ready();
        let scanout_ops = MockProGpuScanoutOps::new();
        let opts = ProGpuDrmOutputOptions::default();
        let atomic =
            Arc::new(DrmAtomicController::new_with_ops(kms.clone(), 10, 0, 20, mode(1280, 720, true), &opts.drm_options).unwrap());

        let output = ProGpuDrmOutput::from_parts(scanout_ops.clone(), atomic, None, 10, mode(1280, 720, true), opts);
        let target = output.create_direct_scanout_render_target();
        let scene = RenderTargetSceneInfo::new(output.pixel_size(), 1.0, CompositionTransparencyLevel::None);

        // Size mismatch is rejected immediately without importing.
        let wrong_size = ExternalDmaBufDescriptor {
            fd: 9,
            width: 800,
            height: 600,
            stride: 800 * 4,
            offset: 0,
            drm_format: gbm_color_formats::GBM_FORMAT_XRGB8888,
            modifier: DRM_FORMAT_MOD_LINEAR,
        };
        assert!(!output.test_external_dmabuf_scanout(&wrong_size).unwrap());

        // Matching fullscreen DMA-BUF passes TEST_ONLY and presents directly.
        let fullscreen_dmabuf = ExternalDmaBufDescriptor {
            fd: 9,
            width: 1280,
            height: 720,
            stride: 1280 * 4,
            offset: 0,
            drm_format: gbm_color_formats::GBM_FORMAT_XRGB8888,
            modifier: DRM_FORMAT_MOD_LINEAR,
        };
        assert!(output.test_external_dmabuf_scanout(&fullscreen_dmabuf).unwrap());
        assert_eq!(
            output.present_external_dmabuf(&fullscreen_dmabuf).unwrap(),
            DirectScanoutPresentOutcome::Presented
        );
        assert!(output.is_external_scanout_active());
        let first_ext_fb = scanout_ops.state.lock().unwrap().external_fbs.last().unwrap().fb_id;

        // While external direct scanout owns the primary plane, internal FerroUI render targets
        // must not acquire scanout buffers and clobber the fullscreen client.
        assert!(target.acquire_next_buffer(&scene).is_none());

        // Reject next FB via TEST_ONLY -> returns AtomicTestRejected and frees the imported FB immediately.
        let next_fb_id = scanout_ops.state.lock().unwrap().next_fb;
        kms.state.lock().unwrap().reject_test_only_fbs.push(next_fb_id);
        assert_eq!(
            output.present_external_dmabuf(&fullscreen_dmabuf).unwrap(),
            DirectScanoutPresentOutcome::AtomicTestRejected
        );
        assert!(scanout_ops
            .state
            .lock()
            .unwrap()
            .freed_external_fbs
            .iter()
            .any(|fb| fb.fb_id == next_fb_id));

        // Fullscreen SHM RGBA direct scanout path transitions to a ring slot and reclaims the old external FB
        // once the next flip waits for completion.
        let rgba = vec![0xAAu8; 1280 * 720 * 4];
        assert_eq!(
            output.present_external_rgba8888(1280, 720, &rgba).unwrap(),
            DirectScanoutPresentOutcome::Presented
        );
        assert_eq!(
            output.present_external_bgra8888(1280, 720, &rgba).unwrap(),
            DirectScanoutPresentOutcome::Presented
        );
        assert!(
            scanout_ops
                .state
                .lock()
                .unwrap()
                .freed_external_fbs
                .iter()
                .any(|fb| fb.fb_id == first_ext_fb),
            "ring flip must reclaim previous external DMA-BUF FB even when external_active remains true"
        );

        // Ending external scanout immediately allows internal FerroUI rendering to resume.
        output.end_external_scanout();
        assert!(!output.is_external_scanout_active());
        let resumed = target.acquire_next_buffer(&scene).expect("internal target resumes after end_external_scanout");
        resumed.abort();
    }

    #[test]
    fn runtime_mode_switch_and_overlay_planes_reallocate_ring_and_update_cursor() {
        let kms = MockKmsAtomicOps::new_atomic_ready();
        let cursor_ops = MockCursorPlaneOps::new(true);
        let scanout_ops = MockProGpuScanoutOps::new();
        let opts = ProGpuDrmOutputOptions::default();
        let atomic =
            Arc::new(DrmAtomicController::new_with_ops(kms.clone(), 10, 0, 20, mode(1920, 1080, true), &opts.drm_options).unwrap());
        let cursor = DrmHardwareCursorController::new_with_ops(
            cursor_ops,
            10,
            PixelSize::new(1920, 1080),
            &opts.drm_options,
        )
        .unwrap();

        let output = ProGpuDrmOutput::from_parts_with_modes(
            scanout_ops.clone(),
            atomic,
            Some(cursor),
            10,
            mode(1920, 1080, true),
            vec![mode(1920, 1080, true), mode(1280, 720, false)],
            opts,
        );
        assert_eq!(output.available_modes().len(), 2);

        let target = output.create_direct_scanout_render_target();
        let scene = RenderTargetSceneInfo::new(output.pixel_size(), 1.0, CompositionTransparencyLevel::None);
        let buf = target.acquire_next_buffer(&scene).unwrap();
        assert_eq!(buf.submit(&[]), DirectScanoutPresentOutcome::Presented);

        // Validate and configure an overlay plane on the active primary plane.
        let overlay_id = output.atomic_controller().overlay_planes()[0].plane_id;
        let overlay = AtomicPlaneState::positioned(overlay_id, 10, 55, 20, 20, 320, 180);
        assert!(output.test_overlay_planes(&[overlay.clone()]).unwrap());
        output.set_overlay_planes(vec![overlay]);
        let buf2 = target.acquire_next_buffer(&scene).unwrap();
        assert_eq!(buf2.submit(&[]), DirectScanoutPresentOutcome::Presented);
        output.clear_overlay_planes();

        // Runtime mode switch frees the 3 old 1080p slots and allocates 3 new 720p slots.
        output.switch_mode(mode(1280, 720, false)).unwrap();
        assert_eq!(output.physical_resolution(), PixelSize::new(1280, 720));
        assert_eq!(scanout_ops.state.lock().unwrap().freed_slots.len(), 3);
        let next_buf = target.acquire_next_buffer(&scene).unwrap();
        assert_eq!(next_buf.size(), PixelSize::new(1280, 720));
        next_buf.abort();
    }
}
