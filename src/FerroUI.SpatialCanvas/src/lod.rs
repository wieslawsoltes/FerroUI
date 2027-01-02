//! Multi-tier Level-of-Detail (LOD) policy with hysteresis to prevent zoom-boundary thrashing.
//!
//! Each visible item is classified using **both** camera zoom and its projected screen-space
//! pixel size so large artboards remain crisp at overview zoom while tiny PCB resistors drop
//! cleanly to lightweight GPU proxies.

use crate::geometry::{SpatialId, WorldRect};
use rustc_hash::FxHashMap;

/// Rendering fidelity tier for a spatial item in the current frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum LodLevel {
    /// Outside the visible frustum and preload margin; neither batched nor mounted.
    #[default]
    Culled = 0,
    /// Microscopic / extreme zoom-out: rendered as a single flat GPU proxy quad/dot.
    Dot = 1,
    /// Overview zoom: rendered as a simplified GPU proxy card/outline without text or widgets.
    Simplified = 2,
    /// Standard zoom: rendered via custom vector/detail pass (or lightweight visual).
    Detailed = 3,
    /// Interactive / close-up zoom: full native FerroUI `Control` hierarchy mounted via visual pool.
    Full = 4,
}

impl LodLevel {
    #[inline]
    pub const fn as_index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn is_visible(self) -> bool {
        !matches!(self, Self::Culled)
    }

    #[inline]
    pub const fn is_proxy_batched(self) -> bool {
        matches!(self, Self::Dot | Self::Simplified)
    }

    #[inline]
    pub const fn requires_mounted_visual(self) -> bool {
        matches!(self, Self::Full)
    }
}

/// Per-item override for LOD selection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LodOverride {
    /// Automatically determined by [`LodPolicy`].
    #[default]
    Auto,
    /// Forces a fixed LOD tier whenever the item is inside the frustum.
    Pinned(LodLevel),
    /// Keeps the item's native FerroUI visual mounted even outside normal LOD thresholds
    /// (e.g. a node whose inline `TextBox` currently holds keyboard focus).
    AlwaysMounted,
}

/// Configuration for LOD switching, screen-size promotion, hysteresis, and mount pacing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LodPolicy {
    /// Below this zoom (unless screen size overrides), items drop to `Dot`.
    pub dot_max_zoom: f64,
    /// Below this zoom (unless screen size overrides), items render as `Simplified` GPU proxies.
    pub simplified_max_zoom: f64,
    /// Below this zoom (unless screen size overrides), items render as `Detailed`.
    pub detailed_max_zoom: f64,
    /// Minimum projected max screen extent (DIPs) to promote from `Dot` to `Simplified`.
    pub min_screen_px_simplified: f64,
    /// Minimum projected max screen extent (DIPs) to promote from `Simplified` to `Detailed`.
    pub min_screen_px_detailed: f64,
    /// Minimum projected max screen extent (DIPs) to promote to `Full` mounted native control.
    pub min_screen_px_full: f64,
    /// Relative hysteresis band `[0.0..0.45]` around each threshold so zooming near a boundary
    /// never oscillates between tiers. Default `0.10` (±10%).
    pub hysteresis_ratio: f64,
    /// Screen-space preload margin (DIPs) around the viewport for proactive mounting.
    pub preload_margin_px: f64,
    /// Extra screen-space hysteresis margin (DIPs) beyond `preload_margin_px` before unmounting
    /// already-mounted visuals during panning.
    pub retain_hysteresis_px: f64,
    /// Maximum number of newly mounted native FerroUI visuals per frame (`0` = unlimited).
    /// Keeps sudden zoom-ins smooth by deferring excess mounts across consecutive frames.
    pub max_mounts_per_frame: usize,
}

impl Default for LodPolicy {
    fn default() -> Self {
        Self {
            dot_max_zoom: 0.08,
            simplified_max_zoom: 0.25,
            detailed_max_zoom: 0.55,
            min_screen_px_simplified: 8.0,
            min_screen_px_detailed: 36.0,
            min_screen_px_full: 72.0,
            hysteresis_ratio: 0.10,
            preload_margin_px: 160.0,
            retain_hysteresis_px: 96.0,
            max_mounts_per_frame: 0,
        }
    }
}

impl LodPolicy {
    /// Preset tuned for dense PCB layouts (tens of thousands of pads/vias/components).
    pub fn pcb_dense() -> Self {
        Self {
            dot_max_zoom: 0.15,
            simplified_max_zoom: 0.45,
            detailed_max_zoom: 1.0,
            min_screen_px_simplified: 6.0,
            min_screen_px_detailed: 24.0,
            min_screen_px_full: 96.0,
            hysteresis_ratio: 0.12,
            preload_margin_px: 128.0,
            retain_hysteresis_px: 64.0,
            max_mounts_per_frame: 32,
        }
    }

    /// Preset tuned for interactive node graphs (Grasshopper / Blender shader nodes).
    pub fn node_graph() -> Self {
        Self {
            dot_max_zoom: 0.10,
            simplified_max_zoom: 0.28,
            detailed_max_zoom: 0.45,
            min_screen_px_simplified: 10.0,
            min_screen_px_detailed: 40.0,
            min_screen_px_full: 64.0,
            hysteresis_ratio: 0.10,
            preload_margin_px: 200.0,
            retain_hysteresis_px: 120.0,
            max_mounts_per_frame: 0,
        }
    }

    /// Evaluates the target [`LodLevel`] for an item with `world_bounds` at camera `zoom`,
    /// incorporating hysteresis relative to `previous` if present.
    #[inline]
    #[optimize(speed)]
    pub fn evaluate(
        &self,
        world_bounds: WorldRect,
        zoom: f64,
        lod_override: LodOverride,
        previous: Option<LodLevel>,
    ) -> LodLevel {
        match lod_override {
            LodOverride::AlwaysMounted => return LodLevel::Full,
            LodOverride::Pinned(level) => return level,
            LodOverride::Auto => {}
        }

        let z = zoom.max(1e-6);
        let screen_extent = world_bounds.width.max(world_bounds.height) * z;
        let h = self.hysteresis_ratio.clamp(0.0, 0.45);

        let passes = |target_tier: LodLevel, z_thresh: f64, px_thresh: f64| -> bool {
            let factor = match previous {
                Some(prev) if prev >= target_tier => 1.0 - h,
                Some(_) => 1.0 + h,
                None => 1.0,
            };
            let z_ok = z >= z_thresh * factor;
            let px_ok = screen_extent >= px_thresh * factor;
            // Require sufficient screen size (so tiny 2px items never mount full widgets)
            // OR allow large artboards to stay crisp when their projected size is ample.
            (z_ok && px_ok) || screen_extent >= px_thresh * factor * 2.5
        };

        if passes(LodLevel::Full, self.detailed_max_zoom, self.min_screen_px_full) {
            LodLevel::Full
        } else if passes(
            LodLevel::Detailed,
            self.simplified_max_zoom,
            self.min_screen_px_detailed,
        ) {
            LodLevel::Detailed
        } else if passes(
            LodLevel::Simplified,
            self.dot_max_zoom,
            self.min_screen_px_simplified,
        ) {
            LodLevel::Simplified
        } else {
            LodLevel::Dot
        }
    }
}

/// Persistent per-item LOD tracker maintaining hysteresis history across frames.
#[derive(Clone, Debug, Default)]
pub struct LodTracker {
    levels: FxHashMap<SpatialId, LodLevel>,
}

impl LodTracker {
    pub fn new() -> Self {
        Self {
            levels: FxHashMap::default(),
        }
    }

    #[inline]
    pub fn current(&self, id: SpatialId) -> Option<LodLevel> {
        self.levels.get(&id).copied()
    }

    #[inline]
    pub fn update(
        &mut self,
        id: SpatialId,
        bounds: WorldRect,
        zoom: f64,
        lod_override: LodOverride,
        policy: &LodPolicy,
    ) -> LodLevel {
        let prev = self.levels.get(&id).copied();
        let next = policy.evaluate(bounds, zoom, lod_override, prev);
        self.levels.insert(id, next);
        next
    }

    #[inline]
    pub fn mark_culled(&mut self, id: SpatialId) {
        self.levels.remove(&id);
    }

    pub fn retain_ids(&mut self, mut keep: impl FnMut(SpatialId) -> bool) {
        self.levels.retain(|&id, _| keep(id));
    }

    pub fn clear(&mut self) {
        self.levels.clear();
    }
}
