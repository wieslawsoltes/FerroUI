//! Pure draw-order R-tree, subtree surface cache, lighting math, and render-scope hint contracts.

mod bounds_order_index;
mod light_math;
mod render_scope;
mod subtree_surface_cache;

pub use bounds_order_index::BoundsOrderIndex;
pub use light_math::{
    distant_light_incidence, point_light_incidence, spot_light_cone, LightAttenuation, LightColor, LightMap,
    LightSource, LightingMaterial, LIGHT_MAP_CELL, LIGHT_MAP_MAX_CELLS, LIGHT_MAP_MAX_SAMPLES, LIGHT_MAP_MAX_SCALE,
    LIGHT_MAP_SAMPLE_SPACING,
};
pub use render_scope::{perspective_bounds_hint, with_perspective_bounds_hint};
pub use subtree_surface_cache::{
    compute_band_mask, SubtreeCacheKey, SubtreeSurfaceCache, SubtreeSurfaceCacheStats, MAX_CACHED_SURFACE_SIDE,
    MAX_SUBTREE_CACHE_BYTES, MIN_SETTLED_FRAMES, MIN_SUBTREE_PRIMITIVES,
};
