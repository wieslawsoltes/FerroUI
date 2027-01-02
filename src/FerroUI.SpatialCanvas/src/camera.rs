//! Infinite 2D spatial camera and physically based camera motion.
//!
//! [`SpatialCamera`] tracks an arbitrary world center, logarithmic zoom, and optional rotation
//! in double precision (`f64`). [`CameraPhysics`] provides framerate-independent kinetic pan
//! inertia (with least-squares pointer velocity sampling), logarithmic critically damped zoom
//! springs pinned to the pointer anchor, smooth animated camera flights (`fly_to` / `fit_bounds`),
//! and optional elastic rubber-band overscroll when world bounds are configured.

use crate::geometry::{Affine2D, ScreenPoint, ScreenRect, ScreenSize, WorldPoint, WorldRect, WorldVec};

/// Default minimum camera zoom (0.5% — suitable for huge PCB/city/diagram overviews).
pub const DEFAULT_MIN_ZOOM: f64 = 0.005;
/// Default maximum camera zoom (25600% — suitable for sub-mil PCB & pixel-grid inspection).
pub const DEFAULT_MAX_ZOOM: f64 = 256.0;

/// Immutable pose snapshot for camera transitions and undo/bookmarks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraPose {
    pub center: WorldPoint,
    pub zoom: f64,
    pub rotation: f64,
}

impl Default for CameraPose {
    fn default() -> Self {
        Self {
            center: WorldPoint::ZERO,
            zoom: 1.0,
            rotation: 0.0,
        }
    }
}

/// Infinite 2D spatial camera with double-precision world coordinates, zoom clamping,
/// optional rotation, and exact cursor-anchored transforms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialCamera {
    /// World coordinate positioned at the center of the viewport.
    pub center: WorldPoint,
    /// Scale factor in viewport DIPs per world unit (`1.0` = 100%).
    pub zoom: f64,
    /// Clockwise world rotation in radians (`0.0` = axis-aligned).
    pub rotation: f64,
    /// Minimum permitted zoom factor (`> 0`).
    pub min_zoom: f64,
    /// Maximum permitted zoom factor (`>= min_zoom`).
    pub max_zoom: f64,
    /// Whether interactive rotation is allowed.
    pub allow_rotation: bool,
    /// Optional world bounds for bounded canvases/maps/artboards. `None` = infinite canvas.
    pub world_bounds: Option<WorldRect>,
}

impl Default for SpatialCamera {
    fn default() -> Self {
        Self {
            center: WorldPoint::ZERO,
            zoom: 1.0,
            rotation: 0.0,
            min_zoom: DEFAULT_MIN_ZOOM,
            max_zoom: DEFAULT_MAX_ZOOM,
            allow_rotation: false,
            world_bounds: None,
        }
    }
}

impl SpatialCamera {
    #[inline]
    pub fn new(center: WorldPoint, zoom: f64) -> Self {
        let mut cam = Self::default();
        cam.center = if center.is_finite() { center } else { WorldPoint::ZERO };
        cam.zoom = cam.clamp_zoom(zoom);
        cam
    }

    #[inline]
    pub fn pose(&self) -> CameraPose {
        CameraPose {
            center: self.center,
            zoom: self.zoom,
            rotation: self.rotation,
        }
    }

    #[inline]
    pub fn set_pose(&mut self, pose: CameraPose) {
        if pose.center.is_finite() {
            self.center = pose.center;
        }
        self.zoom = self.clamp_zoom(pose.zoom);
        if pose.rotation.is_finite() {
            self.rotation = normalize_angle(pose.rotation);
        }
    }

    #[inline]
    pub fn clamp_zoom(&self, zoom: f64) -> f64 {
        let min = self.min_zoom.max(1e-6);
        let max = self.max_zoom.max(min);
        if zoom.is_finite() {
            zoom.clamp(min, max)
        } else {
            self.zoom.clamp(min, max)
        }
    }

    /// Sets zoom limits and clamps the active zoom into range.
    pub fn set_zoom_limits(&mut self, min_zoom: f64, max_zoom: f64) {
        if min_zoom.is_finite() && min_zoom > 0.0 {
            self.min_zoom = min_zoom;
        }
        if max_zoom.is_finite() && max_zoom >= self.min_zoom {
            self.max_zoom = max_zoom;
        } else {
            self.max_zoom = self.min_zoom;
        }
        self.zoom = self.clamp_zoom(self.zoom);
    }

    /// Returns whether the camera is unrotated (enables fast axis-aligned paths).
    #[inline]
    pub fn is_axis_aligned(&self) -> bool {
        self.rotation.abs() < 1e-12
    }

    /// Returns the world-to-screen 2D affine matrix for the given viewport size.
    #[inline]
    #[optimize(speed)]
    pub fn world_to_screen_matrix(&self, viewport: ScreenSize) -> Affine2D {
        let z = self.zoom;
        let half_w = viewport.width * 0.5;
        let half_h = viewport.height * 0.5;
        if self.is_axis_aligned() {
            Affine2D::new(
                z,
                0.0,
                0.0,
                z,
                half_w - self.center.x * z,
                half_h - self.center.y * z,
            )
        } else {
            let (sin, cos) = self.rotation.sin_cos();
            let m11 = z * cos;
            let m12 = z * sin;
            let m21 = -z * sin;
            let m22 = z * cos;
            Affine2D::new(
                m11,
                m12,
                m21,
                m22,
                half_w - (self.center.x * m11 + self.center.y * m21),
                half_h - (self.center.x * m12 + self.center.y * m22),
            )
        }
    }

    /// Projects a world-space point into viewport DIP coordinates.
    #[inline]
    #[optimize(speed)]
    pub fn world_to_screen(&self, world: WorldPoint, viewport: ScreenSize) -> ScreenPoint {
        let dx = (world.x - self.center.x) * self.zoom;
        let dy = (world.y - self.center.y) * self.zoom;
        let half_w = viewport.width * 0.5;
        let half_h = viewport.height * 0.5;
        if self.is_axis_aligned() {
            ScreenPoint::new(half_w + dx, half_h + dy)
        } else {
            let (sin, cos) = self.rotation.sin_cos();
            ScreenPoint::new(
                half_w + dx * cos - dy * sin,
                half_h + dx * sin + dy * cos,
            )
        }
    }

    /// Unprojects a viewport DIP point into double-precision world coordinates.
    #[inline]
    #[optimize(speed)]
    pub fn screen_to_world(&self, screen: ScreenPoint, viewport: ScreenSize) -> WorldPoint {
        let dx = screen.x - viewport.width * 0.5;
        let dy = screen.y - viewport.height * 0.5;
        let inv_z = 1.0 / self.zoom.max(1e-9);
        if self.is_axis_aligned() {
            WorldPoint::new(self.center.x + dx * inv_z, self.center.y + dy * inv_z)
        } else {
            let (sin, cos) = self.rotation.sin_cos();
            let ux = dx * cos + dy * sin;
            let uy = -dx * sin + dy * cos;
            WorldPoint::new(self.center.x + ux * inv_z, self.center.y + uy * inv_z)
        }
    }

    /// Converts a screen-space displacement vector `(dx, dy)` into the corresponding world delta
    /// (such that dragging an item by `(dx, dy)` on screen moves it by the returned `WorldVec`).
    #[inline]
    pub fn screen_delta_to_world(&self, dx: f64, dy: f64) -> WorldVec {
        let inv_z = 1.0 / self.zoom.max(1e-9);
        if self.is_axis_aligned() {
            WorldVec::new(dx * inv_z, dy * inv_z)
        } else {
            let (sin, cos) = self.rotation.sin_cos();
            WorldVec::new((dx * cos + dy * sin) * inv_z, (-dx * sin + dy * cos) * inv_z)
        }
    }

    /// Projects a world-space rectangle into its screen-space axis-aligned bounding box.
    #[inline]
    pub fn world_rect_to_screen_aabb(&self, rect: WorldRect, viewport: ScreenSize) -> ScreenRect {
        if self.is_axis_aligned() {
            let tl = self.world_to_screen(rect.origin(), viewport);
            ScreenRect::new(tl.x, tl.y, rect.width * self.zoom, rect.height * self.zoom)
        } else {
            let corners = rect.corners().map(|c| self.world_to_screen(c, viewport));
            let min_x = corners.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
            let min_y = corners.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
            let max_x = corners.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
            let max_y = corners.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
            ScreenRect::new(min_x, min_y, max_x - min_x, max_y - min_y)
        }
    }

    /// Exact axis-aligned bounding box in world space covering the entire viewport
    /// (expanded tightly around all 4 viewport corners when rotated).
    #[inline]
    pub fn visible_world_bounds(&self, viewport: ScreenSize) -> WorldRect {
        self.visible_world_bounds_padded(viewport, 0.0)
    }

    /// Axis-aligned world bounds covering the viewport expanded by `screen_margin_px` on every side.
    #[inline]
    #[optimize(speed)]
    pub fn visible_world_bounds_padded(
        &self,
        viewport: ScreenSize,
        screen_margin_px: f64,
    ) -> WorldRect {
        let m = screen_margin_px.max(0.0);
        if self.is_axis_aligned() {
            let inv_z = 1.0 / self.zoom.max(1e-9);
            let half_w = (viewport.width * 0.5 + m) * inv_z;
            let half_h = (viewport.height * 0.5 + m) * inv_z;
            WorldRect::new(
                self.center.x - half_w,
                self.center.y - half_h,
                half_w * 2.0,
                half_h * 2.0,
            )
        } else {
            let corners = [
                ScreenPoint::new(-m, -m),
                ScreenPoint::new(viewport.width + m, -m),
                ScreenPoint::new(viewport.width + m, viewport.height + m),
                ScreenPoint::new(-m, viewport.height + m),
            ]
            .map(|pt| self.screen_to_world(pt, viewport));
            let min_x = corners.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
            let min_y = corners.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
            let max_x = corners.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
            let max_y = corners.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
            WorldRect::from_min_max(min_x, min_y, max_x, max_y)
        }
    }

    /// Returns the top-left screen translation offset `[pan_x, pan_y]` where
    /// `screen = world * zoom + pan` (for axis-aligned consumers like `ferroui-nodegraph`).
    #[inline]
    pub fn pan_offset(&self, viewport: ScreenSize) -> [f64; 2] {
        let origin = self.world_to_screen(WorldPoint::ZERO, viewport);
        [origin.x, origin.y]
    }

    /// Configures `center` and `zoom` from a top-left `[pan_x, pan_y]` and `zoom` convention
    /// (`screen = world * zoom + pan`, as used by `ferroui-nodegraph`).
    #[inline]
    pub fn set_from_pan_zoom(&mut self, pan: [f64; 2], zoom: f64, viewport: ScreenSize) {
        let z = self.clamp_zoom(zoom);
        self.zoom = z;
        self.rotation = 0.0;
        self.center = WorldPoint::new(
            (viewport.width * 0.5 - pan[0]) / z,
            (viewport.height * 0.5 - pan[1]) / z,
        );
    }

    /// Translates the camera so content moves by `(dx, dy)` viewport DIPs (the canvas follows
    /// a dragged pointer).
    #[inline]
    pub fn pan_by_screen(&mut self, dx: f64, dy: f64) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        let delta = self.screen_delta_to_world(-dx, -dy);
        self.center += delta;
    }

    /// Zooms to `target_zoom` while pinning the world coordinate under `anchor` to `anchor`.
    pub fn zoom_at(&mut self, target_zoom: f64, anchor: ScreenPoint, viewport: ScreenSize) {
        let new_zoom = self.clamp_zoom(target_zoom);
        if (new_zoom - self.zoom).abs() < 1e-12 {
            return;
        }
        let world_under_anchor = self.screen_to_world(anchor, viewport);
        let dx = anchor.x - viewport.width * 0.5;
        let dy = anchor.y - viewport.height * 0.5;
        let (ux, uy) = if self.is_axis_aligned() {
            (dx, dy)
        } else {
            let (sin, cos) = self.rotation.sin_cos();
            (dx * cos + dy * sin, -dx * sin + dy * cos)
        };
        self.zoom = new_zoom;
        self.center = WorldPoint::new(
            world_under_anchor.x - ux / new_zoom,
            world_under_anchor.y - uy / new_zoom,
        );
    }

    /// Multiplies zoom by `factor` while keeping `anchor` pinned to its world coordinate.
    #[inline]
    pub fn zoom_by_factor_at(&mut self, factor: f64, anchor: ScreenPoint, viewport: ScreenSize) {
        if factor.is_finite() && factor > 0.0 {
            self.zoom_at(self.zoom * factor, anchor, viewport);
        }
    }

    /// Rotates the camera clockwise by `delta_radians` about the viewport point `anchor`.
    pub fn rotate_about(&mut self, delta_radians: f64, anchor: ScreenPoint, viewport: ScreenSize) {
        if !self.allow_rotation || !delta_radians.is_finite() || delta_radians == 0.0 {
            return;
        }
        let world_under_anchor = self.screen_to_world(anchor, viewport);
        self.rotation = normalize_angle(self.rotation + delta_radians);
        let dx = anchor.x - viewport.width * 0.5;
        let dy = anchor.y - viewport.height * 0.5;
        let (sin, cos) = self.rotation.sin_cos();
        let ux = dx * cos + dy * sin;
        let uy = -dx * sin + dy * cos;
        self.center = WorldPoint::new(
            world_under_anchor.x - ux / self.zoom,
            world_under_anchor.y - uy / self.zoom,
        );
    }

    /// Computes the target [`CameraPose`] that frames `bounds` cleanly inside `viewport` with
    /// adaptive padding so narrow or shallow viewports stay readable.
    pub fn compute_fit_pose(
        &self,
        bounds: WorldRect,
        viewport: ScreenSize,
        padding_px: f64,
        max_fit_zoom: Option<f64>,
    ) -> CameraPose {
        if viewport.is_empty() {
            return CameraPose {
                center: bounds.center(),
                zoom: self.zoom,
                rotation: 0.0,
            };
        }
        let pad_x = padding_px.max(0.0).min(viewport.width * 0.2);
        let pad_y = padding_px.max(0.0).min(viewport.height * 0.2);
        let avail_w = (viewport.width - pad_x * 2.0).max(1.0);
        let avail_h = (viewport.height - pad_y * 2.0).max(1.0);
        let content_w = bounds.width.max(1.0);
        let content_h = bounds.height.max(1.0);
        let raw_zoom = (avail_w / content_w).min(avail_h / content_h);
        let upper = max_fit_zoom.map_or(self.max_zoom, |cap| cap.min(self.max_zoom));
        let zoom = raw_zoom.clamp(self.min_zoom, upper.max(self.min_zoom));
        CameraPose {
            center: bounds.center(),
            zoom,
            rotation: 0.0,
        }
    }

    /// Immediately fits `bounds` inside `viewport`.
    pub fn fit_bounds(
        &mut self,
        bounds: WorldRect,
        viewport: ScreenSize,
        padding_px: f64,
        max_fit_zoom: Option<f64>,
    ) {
        let pose = self.compute_fit_pose(bounds, viewport, padding_px, max_fit_zoom);
        self.set_pose(pose);
    }

    /// Clamps `center` inside `world_bounds` if configured.
    pub fn clamp_to_world_bounds(&mut self) {
        if let Some(bounds) = self.world_bounds {
            self.center.x = self.center.x.clamp(bounds.min_x(), bounds.max_x());
            self.center.y = self.center.y.clamp(bounds.min_y(), bounds.max_y());
        }
    }

    /// Resets center to origin, zoom to `1.0`, and rotation to `0.0`.
    pub fn reset(&mut self) {
        self.center = WorldPoint::ZERO;
        self.zoom = self.clamp_zoom(1.0);
        self.rotation = 0.0;
    }
}

/// Normalizes an angle in radians into `(-PI, PI]`.
#[inline]
pub fn normalize_angle(radians: f64) -> f64 {
    let two_pi = std::f64::consts::TAU;
    let mut a = (radians + std::f64::consts::PI).rem_euclid(two_pi) - std::f64::consts::PI;
    if a <= -std::f64::consts::PI {
        a += two_pi;
    }
    a
}

/// Shortest signed angular delta from `from` to `to` in `(-PI, PI]`.
#[inline]
pub fn shortest_angle_delta(from: f64, to: f64) -> f64 {
    normalize_angle(to - from)
}

/// Exact analytical step of a critically damped 1D spring (`zeta = 1.0`).
///
/// Unconditionally stable for any non-negative `dt` with zero overshoot from rest.
#[inline]
pub fn critically_damped_spring(
    current: f64,
    target: f64,
    velocity: f64,
    omega: f64,
    dt: f64,
) -> (f64, f64) {
    if dt <= 0.0 || !dt.is_finite() || omega <= 0.0 {
        return (current, velocity);
    }
    let e0 = current - target;
    let exp = (-omega * dt).exp();
    let c1 = e0;
    let c2 = velocity + omega * e0;
    let next_e = (c1 + c2 * dt) * exp;
    let next_v = (c2 - omega * (c1 + c2 * dt)) * exp;
    (target + next_e, next_v)
}

/// Tuning parameters for [`CameraPhysics`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraPhysicsConfig {
    /// Master switch for kinetic inertia and spring animations.
    pub enabled: bool,
    /// Viscous pan deceleration rate in `1/seconds` (`v(t) = v0 * exp(-pan_friction * dt)`).
    pub pan_friction: f64,
    /// Minimum fling launch speed in viewport DIPs/second.
    pub min_fling_velocity: f64,
    /// Maximum fling launch speed in viewport DIPs/second.
    pub max_fling_velocity: f64,
    /// Speed threshold (DIPs/second) below which pan inertia snaps to rest.
    pub pan_stop_threshold: f64,
    /// Angular frequency (`rad/s`) of the logarithmic zoom spring. Higher = snappier.
    pub zoom_spring_omega: f64,
    /// Angular frequency (`rad/s`) of animated camera flights (`fly_to`, `fit_bounds`).
    pub flight_spring_omega: f64,
    /// Angular frequency (`rad/s`) of rubber-band return when `world_bounds` is exceeded.
    pub bounds_spring_omega: f64,
    /// Zoom factor multiplier per wheel notch (`1.12` = 12% per notch, matching `NodeGraph`).
    pub wheel_zoom_factor: f64,
}

impl Default for CameraPhysicsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            pan_friction: 7.5,
            min_fling_velocity: 45.0,
            max_fling_velocity: 6000.0,
            pan_stop_threshold: 8.0,
            zoom_spring_omega: 26.0,
            flight_spring_omega: 16.0,
            bounds_spring_omega: 18.0,
            wheel_zoom_factor: 1.12,
        }
    }
}

/// Ring-buffered pointer velocity estimator using weighted recency over a 100ms window.
#[derive(Clone, Debug)]
pub struct PointerVelocitySampler {
    samples: [(f64, f64, f64); 12],
    count: usize,
    cursor: usize,
}

impl Default for PointerVelocitySampler {
    fn default() -> Self {
        Self::new()
    }
}

impl PointerVelocitySampler {
    const HORIZON_SECS: f64 = 0.100;
    const STOP_TIMEOUT_SECS: f64 = 0.045;

    pub fn new() -> Self {
        Self {
            samples: [(0.0, 0.0, 0.0); 12],
            count: 0,
            cursor: 0,
        }
    }

    pub fn clear(&mut self) {
        self.count = 0;
        self.cursor = 0;
    }

    /// Records a pointer position `(x, y)` in viewport DIPs at monotonic `time_secs`.
    pub fn record(&mut self, time_secs: f64, x: f64, y: f64) {
        if !time_secs.is_finite() || !x.is_finite() || !y.is_finite() {
            return;
        }
        self.samples[self.cursor] = (time_secs, x, y);
        self.cursor = (self.cursor + 1) % self.samples.len();
        if self.count < self.samples.len() {
            self.count += 1;
        }
    }

    /// Estimates instantaneous screen velocity `(vx, vy)` in DIPs/second at `now_secs`.
    pub fn estimate_velocity(&self, now_secs: f64) -> (f64, f64) {
        if self.count < 2 {
            return (0.0, 0.0);
        }
        let newest_idx = (self.cursor + self.samples.len() - 1) % self.samples.len();
        let (newest_t, newest_x, newest_y) = self.samples[newest_idx];
        if now_secs - newest_t > Self::STOP_TIMEOUT_SECS {
            return (0.0, 0.0);
        }

        // Ordinary least-squares slope over samples within the horizon window.
        let mut n = 0.0_f64;
        let mut sum_t = 0.0_f64;
        let mut sum_tt = 0.0_f64;
        let mut sum_x = 0.0_f64;
        let mut sum_y = 0.0_f64;
        let mut sum_tx = 0.0_f64;
        let mut sum_ty = 0.0_f64;

        for i in 0..self.count {
            let idx = (newest_idx + self.samples.len() - i) % self.samples.len();
            let (t, x, y) = self.samples[idx];
            let age = newest_t - t;
            if age < 0.0 || age > Self::HORIZON_SECS {
                break;
            }
            let rt = t - newest_t;
            let rx = x - newest_x;
            let ry = y - newest_y;
            n += 1.0;
            sum_t += rt;
            sum_tt += rt * rt;
            sum_x += rx;
            sum_y += ry;
            sum_tx += rt * rx;
            sum_ty += rt * ry;
        }

        let denom = n * sum_tt - sum_t * sum_t;
        if n < 2.0 || denom.abs() < 1e-9 {
            return (0.0, 0.0);
        }
        let vx = (n * sum_tx - sum_t * sum_x) / denom;
        let vy = (n * sum_ty - sum_t * sum_y) / denom;
        if vx.is_finite() && vy.is_finite() {
            (vx, vy)
        } else {
            (0.0, 0.0)
        }
    }
}

/// Outcome of advancing [`CameraPhysics`] by one frame delta.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CameraStepResult {
    /// True if camera pose changed during this step (visuals need repaint/re-culling).
    pub changed: bool,
    /// True if momentum, zoom spring, flight, or elastic bounds remain active.
    pub is_active: bool,
}

#[derive(Clone, Copy, Debug)]
struct ZoomSpringState {
    target_ln_zoom: f64,
    ln_velocity: f64,
    anchor: ScreenPoint,
}

#[derive(Clone, Copy, Debug)]
struct FlightState {
    target: CameraPose,
    vel_x: f64,
    vel_y: f64,
    vel_ln_zoom: f64,
    vel_rotation: f64,
}

/// Framerate-independent camera physics engine: pan inertia, log-zoom springs,
/// critically damped flights, and optional rubber-band overscroll.
#[derive(Clone, Debug)]
pub struct CameraPhysics {
    pub config: CameraPhysicsConfig,
    /// Pan velocity in viewport DIPs/second.
    pan_velocity: (f64, f64),
    zoom_spring: Option<ZoomSpringState>,
    flight: Option<FlightState>,
    bounds_velocity: (f64, f64),
    velocity_sampler: PointerVelocitySampler,
}

impl Default for CameraPhysics {
    fn default() -> Self {
        Self::new(CameraPhysicsConfig::default())
    }
}

impl CameraPhysics {
    pub fn new(config: CameraPhysicsConfig) -> Self {
        Self {
            config,
            pan_velocity: (0.0, 0.0),
            zoom_spring: None,
            flight: None,
            bounds_velocity: (0.0, 0.0),
            velocity_sampler: PointerVelocitySampler::new(),
        }
    }

    /// Returns whether any velocity, zoom spring, or flight is currently active.
    #[inline]
    pub fn is_active(&self) -> bool {
        self.pan_velocity.0.hypot(self.pan_velocity.1) > self.config.pan_stop_threshold
            || self.zoom_spring.is_some()
            || self.flight.is_some()
            || self.bounds_velocity.0.hypot(self.bounds_velocity.1) > 1e-3
    }

    /// Returns whether `camera.center` currently lies outside configured `world_bounds`.
    #[inline]
    pub fn is_outside_bounds(camera: &SpatialCamera) -> bool {
        let Some(bounds) = camera.world_bounds else {
            return false;
        };
        let cx = camera.center.x.clamp(bounds.min_x(), bounds.max_x());
        let cy = camera.center.y.clamp(bounds.min_y(), bounds.max_y());
        (camera.center.x - cx).abs() > 1e-4 || (camera.center.y - cy).abs() > 1e-4
    }

    /// Returns whether any physics motion OR elastic bounds return is active for `camera`.
    #[inline]
    pub fn is_active_for(&self, camera: &SpatialCamera) -> bool {
        self.is_active() || (self.config.enabled && Self::is_outside_bounds(camera))
    }

    /// Immediately cancels all inertia, zoom springs, and flights.
    pub fn stop(&mut self) {
        self.pan_velocity = (0.0, 0.0);
        self.zoom_spring = None;
        self.flight = None;
        self.bounds_velocity = (0.0, 0.0);
        self.velocity_sampler.clear();
    }

    /// Begins a user pan gesture, stopping active springs and resetting velocity sampling.
    pub fn begin_pan(&mut self, time_secs: f64, screen_pt: ScreenPoint) {
        self.stop();
        self.velocity_sampler.record(time_secs, screen_pt.x, screen_pt.y);
    }

    /// Samples a pointer position during an active pan gesture.
    pub fn sample_pan(&mut self, time_secs: f64, screen_pt: ScreenPoint) {
        self.velocity_sampler.record(time_secs, screen_pt.x, screen_pt.y);
    }

    /// Releases a pan gesture and launches kinetic inertia if the velocity exceeds threshold.
    pub fn end_pan(&mut self, now_secs: f64) -> bool {
        if !self.config.enabled {
            self.velocity_sampler.clear();
            return false;
        }
        let (vx, vy) = self.velocity_sampler.estimate_velocity(now_secs);
        self.velocity_sampler.clear();
        self.launch_fling(vx, vy)
    }

    /// Directly injects a pan fling velocity in viewport DIPs/second.
    pub fn launch_fling(&mut self, vx: f64, vy: f64) -> bool {
        if !self.config.enabled || !vx.is_finite() || !vy.is_finite() {
            return false;
        }
        let speed = vx.hypot(vy);
        if speed < self.config.min_fling_velocity {
            self.pan_velocity = (0.0, 0.0);
            return false;
        }
        let clamped = speed.min(self.config.max_fling_velocity);
        let scale = clamped / speed;
        self.flight = None;
        self.pan_velocity = (vx * scale, vy * scale);
        true
    }

    /// Returns the current pan velocity in viewport DIPs/second.
    #[inline]
    pub fn pan_velocity(&self) -> (f64, f64) {
        self.pan_velocity
    }

    /// Accumulates a smooth cursor-anchored wheel zoom impulse.
    ///
    /// When physics is disabled, applies immediately to `camera`.
    pub fn zoom_wheel(
        &mut self,
        camera: &mut SpatialCamera,
        wheel_delta: f64,
        anchor: ScreenPoint,
        viewport: ScreenSize,
    ) {
        if !wheel_delta.is_finite() || wheel_delta == 0.0 {
            return;
        }
        let factor = self.config.wheel_zoom_factor.powf(wheel_delta.clamp(-20.0, 20.0));
        self.zoom_by_factor_smooth(camera, factor, anchor, viewport);
    }

    /// Sets or updates a smooth logarithmic zoom spring anchored at `anchor`.
    pub fn zoom_by_factor_smooth(
        &mut self,
        camera: &mut SpatialCamera,
        factor: f64,
        anchor: ScreenPoint,
        viewport: ScreenSize,
    ) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        if !self.config.enabled {
            camera.zoom_by_factor_at(factor, anchor, viewport);
            return;
        }
        self.flight = None;
        let base_zoom = self
            .zoom_spring
            .map_or(camera.zoom, |s| s.target_ln_zoom.exp());
        let target_zoom = camera.clamp_zoom(base_zoom * factor);
        let ln_velocity = self.zoom_spring.map_or(0.0, |s| s.ln_velocity);
        self.zoom_spring = Some(ZoomSpringState {
            target_ln_zoom: target_zoom.ln(),
            ln_velocity,
            anchor,
        });
    }

    /// Smoothly animates the camera to `target` using a critically damped spring.
    pub fn fly_to(&mut self, camera: &mut SpatialCamera, target: CameraPose) {
        let clamped_target = CameraPose {
            center: if target.center.is_finite() {
                target.center
            } else {
                camera.center
            },
            zoom: camera.clamp_zoom(target.zoom),
            rotation: if camera.allow_rotation && target.rotation.is_finite() {
                normalize_angle(target.rotation)
            } else {
                camera.rotation
            },
        };
        if !self.config.enabled {
            camera.set_pose(clamped_target);
            self.stop();
            return;
        }
        self.pan_velocity = (0.0, 0.0);
        self.zoom_spring = None;
        self.bounds_velocity = (0.0, 0.0);
        self.flight = Some(FlightState {
            target: clamped_target,
            vel_x: 0.0,
            vel_y: 0.0,
            vel_ln_zoom: 0.0,
            vel_rotation: 0.0,
        });
    }

    /// Advances active camera physics by `dt_secs` (clamped safely to `[0, 0.1]` seconds).
    #[optimize(speed)]
    pub fn step(
        &mut self,
        camera: &mut SpatialCamera,
        viewport: ScreenSize,
        dt_secs: f64,
    ) -> CameraStepResult {
        if !dt_secs.is_finite() || dt_secs <= 0.0 {
            return CameraStepResult {
                changed: false,
                is_active: self.is_active(),
            };
        }
        let dt = dt_secs.clamp(0.0, 0.1);
        let mut changed = false;

        // 1. Animated camera flight (takes precedence over inertia/zoom spring).
        if let Some(mut flight) = self.flight {
            let omega = self.config.flight_spring_omega.max(1.0);
            let (nx, vx) = critically_damped_spring(
                camera.center.x,
                flight.target.center.x,
                flight.vel_x,
                omega,
                dt,
            );
            let (ny, vy) = critically_damped_spring(
                camera.center.y,
                flight.target.center.y,
                flight.vel_y,
                omega,
                dt,
            );
            let (n_ln_z, v_ln_z) = critically_damped_spring(
                camera.zoom.ln(),
                flight.target.zoom.ln(),
                flight.vel_ln_zoom,
                omega,
                dt,
            );
            let rot_err = shortest_angle_delta(camera.rotation, flight.target.rotation);
            let (n_rot, v_rot) = critically_damped_spring(
                camera.rotation,
                camera.rotation + rot_err,
                flight.vel_rotation,
                omega,
                dt,
            );

            camera.center = WorldPoint::new(nx, ny);
            camera.zoom = camera.clamp_zoom(n_ln_z.exp());
            if camera.allow_rotation {
                camera.rotation = normalize_angle(n_rot);
            }
            changed = true;

            let screen_pos_err =
                camera.center.distance(flight.target.center) * camera.zoom.max(1e-6);
            let zoom_err = (camera.zoom.ln() - flight.target.zoom.ln()).abs();
            let angle_err = shortest_angle_delta(camera.rotation, flight.target.rotation).abs();
            let speed_small = vx.hypot(vy) * camera.zoom < 0.5
                && v_ln_z.abs() < 1e-3
                && v_rot.abs() < 1e-3;

            if screen_pos_err < 0.25 && zoom_err < 1e-4 && angle_err < 1e-4 && speed_small {
                camera.set_pose(flight.target);
                self.flight = None;
            } else {
                flight.vel_x = vx;
                flight.vel_y = vy;
                flight.vel_ln_zoom = v_ln_z;
                flight.vel_rotation = v_rot;
                self.flight = Some(flight);
            }
        }

        // 2. Kinetic pan inertia with exact exponential decay integral.
        let pan_speed = self.pan_velocity.0.hypot(self.pan_velocity.1);
        if pan_speed > self.config.pan_stop_threshold {
            let k = self.config.pan_friction.max(0.1);
            let decay = (-k * dt).exp();
            // Exact integral of v0 * exp(-k*t) over [0, dt] is v0 * (1 - exp(-k*dt)) / k.
            let step_factor = (1.0 - decay) / k;
            let dx = self.pan_velocity.0 * step_factor;
            let dy = self.pan_velocity.1 * step_factor;
            camera.pan_by_screen(dx, dy);
            self.pan_velocity.0 *= decay;
            self.pan_velocity.1 *= decay;
            if self.pan_velocity.0.hypot(self.pan_velocity.1) <= self.config.pan_stop_threshold {
                self.pan_velocity = (0.0, 0.0);
            }
            changed = true;
        } else if pan_speed > 0.0 {
            self.pan_velocity = (0.0, 0.0);
        }

        // 3. Smooth anchored logarithmic zoom spring.
        if let Some(mut zs) = self.zoom_spring {
            let omega = self.config.zoom_spring_omega.max(1.0);
            let cur_ln = camera.zoom.ln();
            let (next_ln, next_vel) =
                critically_damped_spring(cur_ln, zs.target_ln_zoom, zs.ln_velocity, omega, dt);
            let settled =
                (next_ln - zs.target_ln_zoom).abs() < 1e-4 && next_vel.abs() < 5e-3;
            let applied_zoom = if settled {
                zs.target_ln_zoom.exp()
            } else {
                next_ln.exp()
            };
            camera.zoom_at(applied_zoom, zs.anchor, viewport);
            changed = true;
            if settled {
                self.zoom_spring = None;
            } else {
                zs.ln_velocity = next_vel;
                self.zoom_spring = Some(zs);
            }
        }

        // 4. Optional elastic return to configured world bounds.
        if let Some(bounds) = camera.world_bounds {
            let clamped_x = camera.center.x.clamp(bounds.min_x(), bounds.max_x());
            let clamped_y = camera.center.y.clamp(bounds.min_y(), bounds.max_y());
            let out_x = (camera.center.x - clamped_x).abs();
            let out_y = (camera.center.y - clamped_y).abs();
            if out_x > 1e-4 || out_y > 1e-4 {
                let omega = self.config.bounds_spring_omega.max(1.0);
                let (nx, vx) = critically_damped_spring(
                    camera.center.x,
                    clamped_x,
                    self.bounds_velocity.0,
                    omega,
                    dt,
                );
                let (ny, vy) = critically_damped_spring(
                    camera.center.y,
                    clamped_y,
                    self.bounds_velocity.1,
                    omega,
                    dt,
                );
                camera.center = WorldPoint::new(nx, ny);
                self.bounds_velocity = (vx, vy);
                // Damp outward pan velocity strongly when beyond bounds.
                self.pan_velocity.0 *= 0.5;
                self.pan_velocity.1 *= 0.5;
                if (nx - clamped_x).hypot(ny - clamped_y) * camera.zoom < 0.25
                    && vx.hypot(vy) * camera.zoom < 0.5
                {
                    camera.center = WorldPoint::new(clamped_x, clamped_y);
                    self.bounds_velocity = (0.0, 0.0);
                }
                changed = true;
            } else {
                self.bounds_velocity = (0.0, 0.0);
            }
        }

        CameraStepResult {
            changed,
            is_active: self.is_active_for(camera),
        }
    }
}
