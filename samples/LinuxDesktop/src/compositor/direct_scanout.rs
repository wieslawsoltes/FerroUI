//! Fullscreen direct-scanout eligibility planner and telemetry for Ferro Desktop.
//!
//! When Ferro Desktop runs directly on DRM/KMS (`--platform=drm`) with its
//! embedded Wayland compositor (`--compositor=ferro`), any single fullscreen
//! client covering the entire display while no shell overlay/panel/popup is
//! visible can bypass FerroUI UI composition and scan out directly on the
//! KMS primary plane (`ProGpuDrmOutput::present_external_dmabuf` for
//! `zwp_linux_dmabuf_v1` clients, or `present_external_rgba8888` for SHM).
//!
//! The instant a shell sheet, notification banner, popup, or panel opens—or if
//! `DRM_MODE_ATOMIC_TEST_ONLY` rejects the client's buffer—the planner drops
//! cleanly back to FerroUI composition on the very next frame.

use crate::compositor_server::Scene;

/// Why a frame was composed by FerroUI instead of bypassing directly to KMS primary-plane scanout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DirectScanoutRejectionReason {
    /// Direct scanout was explicitly disabled (`--no-direct-scanout`).
    Disabled,
    /// Active host platform does not expose a DRM/KMS direct-scanout output.
    NoDrmOutput,
    /// A shell overlay (Applications, Workspaces, Notifications, QuickSettings, banner, or panel) is visible.
    ShellOverlayVisible,
    /// Zero or multiple surfaces are visible on the current workspace (for example, a popup or subsurface).
    MultipleOrNoVisibleSurfaces,
    /// The visible client window is not in the active fullscreen state.
    NoFullscreenWindow,
    /// Surface position or dimensions do not match `(0, 0, output_width, output_height)` exactly.
    GeometryMismatch,
    /// Display output is rotated and requires compositor-side rotation.
    OutputRotated,
    /// Surface buffer carries non-opaque alpha without an opaque region.
    NonOpaqueSurface,
    /// Kernel `DRM_MODE_ATOMIC_TEST_ONLY` or scanout presentation rejected the client buffer.
    AtomicTestRejected,
}

/// Planner decision for a single compositor frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectScanoutDecision {
    /// Scan out the fullscreen client's `zwp_linux_dmabuf_v1` buffer zero-copy on the KMS primary plane.
    ScanoutDmaBuf {
        window_id: u64,
        surface_id: u64,
        revision: u64,
    },
    /// Scan out the fullscreen client's SHM pixels directly into a mapped KMS primary-plane slot.
    ScanoutShm {
        window_id: u64,
        surface_id: u64,
        revision: u64,
    },
    /// Compose normally through FerroUI's scene graph.
    Compose(DirectScanoutRejectionReason),
}

impl DirectScanoutDecision {
    #[allow(dead_code)]
    pub const fn is_direct_scanout(self) -> bool {
        matches!(self, Self::ScanoutDmaBuf { .. } | Self::ScanoutShm { .. })
    }
}

/// Diagnostic counters tracking direct-scanout transitions and fallback reasons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirectScanoutTelemetry {
    pub enabled: bool,
    pub active: bool,
    pub active_window_id: Option<u64>,
    pub dmabuf_scanout_frames: u64,
    pub shm_scanout_frames: u64,
    pub composed_frames: u64,
    pub transitions_to_scanout: u64,
    pub transitions_to_compose: u64,
    pub atomic_rejections: u64,
    pub last_rejection: Option<DirectScanoutRejectionReason>,
}

/// Evaluates whether the current compositor scene can bypass FerroUI composition
/// directly onto the DRM/KMS primary plane.
#[derive(Clone, Debug)]
pub struct DirectScanoutPlanner {
    enabled: bool,
    active: bool,
    active_window_id: Option<u64>,
    rejected_revision: Option<(u64, u64)>,
    telemetry: DirectScanoutTelemetry,
}

impl DirectScanoutPlanner {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            active: false,
            active_window_id: None,
            rejected_revision: None,
            telemetry: DirectScanoutTelemetry {
                enabled,
                ..DirectScanoutTelemetry::default()
            },
        }
    }

    #[allow(dead_code)]
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    #[allow(dead_code)]
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        self.telemetry.enabled = enabled;
        if !enabled && self.active {
            self.active = false;
            self.active_window_id = None;
            self.telemetry.active = false;
            self.telemetry.active_window_id = None;
            self.telemetry.transitions_to_compose += 1;
            self.telemetry.last_rejection = Some(DirectScanoutRejectionReason::Disabled);
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn telemetry(&self) -> DirectScanoutTelemetry {
        self.telemetry
    }

    /// Evaluates direct-scanout eligibility for `scene` on an output with
    /// `logical_size` (Wayland logical coordinates) and `physical_size` (KMS mode pixels).
    pub fn evaluate(
        &self,
        scene: &Scene,
        logical_size: (i32, i32),
        physical_size: (i32, i32),
        overlay_visible: bool,
        output_rotated: bool,
        has_drm_backend: bool,
    ) -> DirectScanoutDecision {
        if !self.enabled {
            return DirectScanoutDecision::Compose(DirectScanoutRejectionReason::Disabled);
        }
        if !has_drm_backend {
            return DirectScanoutDecision::Compose(DirectScanoutRejectionReason::NoDrmOutput);
        }
        if overlay_visible {
            return DirectScanoutDecision::Compose(DirectScanoutRejectionReason::ShellOverlayVisible);
        }
        if output_rotated {
            return DirectScanoutDecision::Compose(DirectScanoutRejectionReason::OutputRotated);
        }
        if scene.surfaces.len() != 1 {
            return DirectScanoutDecision::Compose(
                DirectScanoutRejectionReason::MultipleOrNoVisibleSurfaces,
            );
        }

        let surface = &scene.surfaces[0];
        let Some(window) = scene.windows.iter().find(|w| {
            w.id == surface.window
                && w.workspace == scene.current_workspace
                && !w.minimized
                && w.fullscreen
        }) else {
            return DirectScanoutDecision::Compose(DirectScanoutRejectionReason::NoFullscreenWindow);
        };

        let (out_w, out_h) = logical_size;
        let (phys_w, phys_h) = physical_size;
        if out_w <= 0
            || out_h <= 0
            || phys_w <= 0
            || phys_h <= 0
            || surface.x != 0
            || surface.y != 0
            || surface.width != out_w
            || surface.height != out_h
        {
            return DirectScanoutDecision::Compose(DirectScanoutRejectionReason::GeometryMismatch);
        }

        let physical_matches = match &surface.dmabuf {
            Some(dmabuf) => dmabuf.width == phys_w as u32 && dmabuf.height == phys_h as u32,
            None => surface.pixels.width == phys_w && surface.pixels.height == phys_h,
        };
        if !physical_matches {
            return DirectScanoutDecision::Compose(DirectScanoutRejectionReason::GeometryMismatch);
        }

        if !surface.opaque {
            return DirectScanoutDecision::Compose(DirectScanoutRejectionReason::NonOpaqueSurface);
        }

        let revision = surface.dmabuf.as_ref().map_or(surface.pixels.revision, |d| d.revision);
        if self.rejected_revision == Some((surface.id, revision)) {
            return DirectScanoutDecision::Compose(DirectScanoutRejectionReason::AtomicTestRejected);
        }

        if surface.dmabuf.is_some() {
            DirectScanoutDecision::ScanoutDmaBuf {
                window_id: window.id,
                surface_id: surface.id,
                revision,
            }
        } else {
            DirectScanoutDecision::ScanoutShm {
                window_id: window.id,
                surface_id: surface.id,
                revision,
            }
        }
    }

    /// Records the result of executing `decision` and updates transition telemetry.
    pub fn record_outcome(&mut self, decision: DirectScanoutDecision, presented_direct: bool) {
        match decision {
            DirectScanoutDecision::ScanoutDmaBuf {
                window_id,
                surface_id,
                revision,
            } if presented_direct => {
                if !self.active {
                    self.telemetry.transitions_to_scanout += 1;
                }
                self.active = true;
                self.active_window_id = Some(window_id);
                self.rejected_revision = None;
                self.telemetry.active = true;
                self.telemetry.active_window_id = Some(window_id);
                self.telemetry.dmabuf_scanout_frames += 1;
                self.telemetry.last_rejection = None;
                let _ = (surface_id, revision);
            }
            DirectScanoutDecision::ScanoutShm {
                window_id,
                surface_id,
                revision,
            } if presented_direct => {
                if !self.active {
                    self.telemetry.transitions_to_scanout += 1;
                }
                self.active = true;
                self.active_window_id = Some(window_id);
                self.rejected_revision = None;
                self.telemetry.active = true;
                self.telemetry.active_window_id = Some(window_id);
                self.telemetry.shm_scanout_frames += 1;
                self.telemetry.last_rejection = None;
                let _ = (surface_id, revision);
            }
            DirectScanoutDecision::ScanoutDmaBuf {
                surface_id,
                revision,
                ..
            }
            | DirectScanoutDecision::ScanoutShm {
                surface_id,
                revision,
                ..
            } => {
                if self.active {
                    self.telemetry.transitions_to_compose += 1;
                }
                self.active = false;
                self.active_window_id = None;
                self.rejected_revision = Some((surface_id, revision));
                self.telemetry.active = false;
                self.telemetry.active_window_id = None;
                self.telemetry.atomic_rejections += 1;
                self.telemetry.composed_frames += 1;
                self.telemetry.last_rejection = Some(DirectScanoutRejectionReason::AtomicTestRejected);
            }
            DirectScanoutDecision::Compose(reason) => {
                if self.active {
                    self.telemetry.transitions_to_compose += 1;
                }
                self.active = false;
                self.active_window_id = None;
                self.telemetry.active = false;
                self.telemetry.active_window_id = None;
                self.telemetry.composed_frames += 1;
                self.telemetry.last_rejection = Some(reason);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compositor_server::{ClientWindow, CursorState, DmaBufSurface, Pixels, Surface};
    use std::os::fd::OwnedFd;
    use std::sync::Arc;

    fn sample_scaled_scene(
        fullscreen: bool,
        opaque: bool,
        logical_w: i32,
        logical_h: i32,
        buffer_w: i32,
        buffer_h: i32,
        with_dmabuf: bool,
    ) -> Scene {
        let pixels = Arc::new(Pixels {
            width: buffer_w,
            height: buffer_h,
            bytes: vec![0xFF; (buffer_w * buffer_h * 4) as usize],
            revision: 7,
        });
        let dmabuf = if with_dmabuf {
            let file = std::fs::File::open("/dev/null").unwrap();
            Some(Arc::new(DmaBufSurface {
                fd: Arc::new(OwnedFd::from(file)),
                width: buffer_w as u32,
                height: buffer_h as u32,
                stride: (buffer_w * 4) as u32,
                offset: 0,
                drm_format: 0x3432_5258,
                modifier: 0,
                revision: 7,
            }))
        } else {
            None
        };
        Scene {
            serial: 1,
            surfaces: vec![Surface {
                id: 10,
                window: 1,
                x: 0,
                y: 0,
                width: logical_w,
                height: logical_h,
                opaque,
                pixels,
                dmabuf,
            }],
            windows: vec![ClientWindow {
                id: 1,
                title: "Cluster HMI".into(),
                app_id: "org.ferro.hmi".into(),
                x: 0,
                y: 0,
                width: logical_w,
                height: logical_h,
                focused: true,
                last_activation: 1,
                minimized: false,
                maximized: false,
                fullscreen,
                above: false,
                workspace: 0,
            }],
            workspace_count: 1,
            current_workspace: 0,
            cursor: CursorState::Default,
        }
    }

    fn sample_scene(fullscreen: bool, opaque: bool, width: i32, height: i32, with_dmabuf: bool) -> Scene {
        sample_scaled_scene(fullscreen, opaque, width, height, width, height, with_dmabuf)
    }

    #[test]
    fn planner_admits_fullscreen_dmabuf_and_shm_and_falls_back_on_overlays_or_rejection() {
        let mut planner = DirectScanoutPlanner::new(true);
        let dmabuf_scene = sample_scene(true, true, 1920, 1080, true);

        let d = planner.evaluate(&dmabuf_scene, (1920, 1080), (1920, 1080), false, false, true);
        assert_eq!(
            d,
            DirectScanoutDecision::ScanoutDmaBuf {
                window_id: 1,
                surface_id: 10,
                revision: 7,
            }
        );
        planner.record_outcome(d, true);
        assert!(planner.is_active());
        assert_eq!(planner.telemetry().dmabuf_scanout_frames, 1);
        assert_eq!(planner.telemetry().transitions_to_scanout, 1);

        // Opening a shell overlay immediately reverts to composition.
        let overlay = planner.evaluate(&dmabuf_scene, (1920, 1080), (1920, 1080), true, false, true);
        assert_eq!(
            overlay,
            DirectScanoutDecision::Compose(DirectScanoutRejectionReason::ShellOverlayVisible)
        );
        planner.record_outcome(overlay, false);
        assert!(!planner.is_active());
        assert_eq!(planner.telemetry().transitions_to_compose, 1);

        // Atomic TEST_ONLY rejection suppresses retry for the exact rejected revision.
        let retry = planner.evaluate(&dmabuf_scene, (1920, 1080), (1920, 1080), false, false, true);
        assert!(retry.is_direct_scanout());
        planner.record_outcome(retry, false);
        assert_eq!(
            planner.evaluate(&dmabuf_scene, (1920, 1080), (1920, 1080), false, false, true),
            DirectScanoutDecision::Compose(DirectScanoutRejectionReason::AtomicTestRejected)
        );

        // Next buffer revision on a fullscreen SHM client scans out via mapped KMS slot.
        let mut shm_scene = sample_scene(true, true, 1280, 720, false);
        Arc::make_mut(&mut shm_scene.surfaces[0].pixels).revision = 8;
        let shm_dec = planner.evaluate(&shm_scene, (1280, 720), (1280, 720), false, false, true);
        assert_eq!(
            shm_dec,
            DirectScanoutDecision::ScanoutShm {
                window_id: 1,
                surface_id: 10,
                revision: 8,
            }
        );
        planner.record_outcome(shm_dec, true);
        assert!(planner.is_enabled());
        planner.set_enabled(false);
        assert!(!planner.is_enabled());
        assert!(!planner.is_active());
    }

    #[test]
    fn planner_admits_hidpi_native_resolution_and_rejects_buffer_size_mismatch() {
        let planner = DirectScanoutPlanner::new(true);
        // 4K KMS panel at 2x scale: logical 1920x1080, physical DMA-BUF 3840x2160 -> admitted!
        let hidpi_ok = sample_scaled_scene(true, true, 1920, 1080, 3840, 2160, true);
        assert_eq!(
            planner.evaluate(&hidpi_ok, (1920, 1080), (3840, 2160), false, false, true),
            DirectScanoutDecision::ScanoutDmaBuf {
                window_id: 1,
                surface_id: 10,
                revision: 7,
            }
        );

        // 1x client buffer (1920x1080) on a 4K panel -> must compose & scale instead of cropping.
        let hidpi_lowres = sample_scaled_scene(true, true, 1920, 1080, 1920, 1080, true);
        assert_eq!(
            planner.evaluate(&hidpi_lowres, (1920, 1080), (3840, 2160), false, false, true),
            DirectScanoutDecision::Compose(DirectScanoutRejectionReason::GeometryMismatch)
        );
    }

    #[test]
    fn planner_rejects_non_fullscreen_mismatched_rotated_transparent_and_multi_surface_scenes() {
        let planner = DirectScanoutPlanner::new(true);
        let windowed = sample_scene(false, true, 1920, 1080, false);
        assert_eq!(
            planner.evaluate(&windowed, (1920, 1080), (1920, 1080), false, false, true),
            DirectScanoutDecision::Compose(DirectScanoutRejectionReason::NoFullscreenWindow)
        );

        let transparent = sample_scene(true, false, 1920, 1080, false);
        assert_eq!(
            planner.evaluate(&transparent, (1920, 1080), (1920, 1080), false, false, true),
            DirectScanoutDecision::Compose(DirectScanoutRejectionReason::NonOpaqueSurface)
        );

        let wrong_size = sample_scene(true, true, 1280, 720, false);
        assert_eq!(
            planner.evaluate(&wrong_size, (1920, 1080), (1920, 1080), false, false, true),
            DirectScanoutDecision::Compose(DirectScanoutRejectionReason::GeometryMismatch)
        );

        let ok = sample_scene(true, true, 1920, 1080, false);
        assert_eq!(
            planner.evaluate(&ok, (1920, 1080), (1920, 1080), false, true, true),
            DirectScanoutDecision::Compose(DirectScanoutRejectionReason::OutputRotated)
        );
        assert_eq!(
            planner.evaluate(&ok, (1920, 1080), (1920, 1080), false, false, false),
            DirectScanoutDecision::Compose(DirectScanoutRejectionReason::NoDrmOutput)
        );

        let mut two_surfaces = ok.clone();
        two_surfaces.surfaces.push(ok.surfaces[0].clone());
        assert_eq!(
            planner.evaluate(&two_surfaces, (1920, 1080), (1920, 1080), false, false, true),
            DirectScanoutDecision::Compose(DirectScanoutRejectionReason::MultipleOrNoVisibleSurfaces)
        );

        let disabled = DirectScanoutPlanner::new(false);
        assert_eq!(
            disabled.evaluate(&ok, (1920, 1080), (1920, 1080), false, false, true),
            DirectScanoutDecision::Compose(DirectScanoutRejectionReason::Disabled)
        );
    }
}
