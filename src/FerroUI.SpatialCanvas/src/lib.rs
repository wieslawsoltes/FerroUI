//! **FerroUI SpatialCanvas** (`ferroui-spatial-canvas`) — Unified ProGPU-backed infinite
//! spatial canvas engine and interactive FerroUI control foundation for Figma-style design
//! tools, Blender-style node/scene canvases, PCB editors, CAD schematics, and whiteboards.
//!
//! ## Architecture
//! - **Double-precision infinite coordinate math** ([`WorldPoint`], [`WorldRect`], [`Affine2D`]):
//!   keeps world space in `f64` and converts camera-relative offsets to `f32` only at GPU upload
//!   time so canvases remain jitter-free across huge domains.
//! - **Infinite 2D Camera & Camera Physics** ([`SpatialCamera`], [`CameraPhysics`]):
//!   cursor-anchored logarithmic zoom springs, framerate-independent kinetic pan inertia with
//!   least-squares velocity sampling, critically damped camera flights (`fly_to` / `fit_all`),
//!   two-finger pinch zoom & rotation, and optional elastic world bounds.
//! - **Dynamic R-Tree & Virtualized Visual Culling** ([`SpatialIndex`], [`CullingEngine`],
//!   [`LodPolicy`], `SpatialVisualPool`): STR bulk-loadable dynamic R-Tree querying 100k+ items
//!   in microseconds, 5-tier LOD switching with zoom/pixel-size hysteresis, per-frame mount
//!   pacing, and per-bucket FerroUI `Control` recycling.
//! - **ProGPU-Backed Rendering** (`SpatialBatchOp`, `SpatialBatchBuilder`,
//!   `SpatialGridShaderEffect`): submits coalesced `UiPrimitiveBatch::Quads` and `UiShadow`
//!   slices directly into ProGPU's analytic GPU pipeline, plus an optional WGSL/SkSL procedural
//!   infinite grid shader (`Lines`, `Dots`, `Crosshairs`, `Isometric`, origin axes).
//! - **Crisp Grid, Smart Snapping & Multi-Selection** ([`GridConfig`], [`SnapEngine`],
//!   [`SelectionModel`], [`MarqueeSession`]): adaptive multi-scale device-pixel-snapped grids,
//!   edge/center/equal-spacing/origin/angle snapping with live visual guides, directional
//!   window-vs-crossing marquee, alignment/distribution, and an interactive `SpatialMinimap`.

extern crate self as ferroui_spatial_canvas;

pub mod camera;
pub mod controller;
pub mod geometry;
pub mod grid;
pub mod lod;
pub mod selection;
pub mod snapping;
pub mod spatial_index;

#[cfg(feature = "ferroui")]
pub mod automation;
#[cfg(feature = "ferroui")]
pub mod batch_render;
#[cfg(feature = "ferroui")]
pub mod canvas_control;
#[cfg(feature = "ferroui")]
pub mod minimap;
#[cfg(feature = "ferroui")]
mod register_types;
#[cfg(feature = "ferroui")]
mod rust_paths;
#[cfg(feature = "ferroui")]
pub mod shader;
#[cfg(feature = "ferroui")]
pub mod visual_pool;

#[cfg(test)]
mod tests;

pub mod prelude {
    pub use crate::camera::{
        critically_damped_spring, normalize_angle, shortest_angle_delta, CameraPhysics,
        CameraPhysicsConfig, CameraPose, CameraStepResult, PointerVelocitySampler, SpatialCamera,
        DEFAULT_MAX_ZOOM, DEFAULT_MIN_ZOOM,
    };
    pub use crate::controller::{
        ItemDragSession, ItemMoveRecord, ItemResizeRecord, ItemResizeSession, MinimapProjection,
        SpatialCanvasController,
    };
    pub use crate::geometry::{
        Affine2D, ColorRgba, LayerId, ScreenPoint, ScreenRect, ScreenSize, SpatialId, WorldPoint,
        WorldRect, WorldSize, WorldVec,
    };
    pub use crate::grid::{
        grid_screen_origin, snap_dip_to_device_pixel, GridConfig, GridMetrics, GridRenderMode,
        GridStyle, SpatialThemePalette,
    };
    pub use crate::lod::{LodLevel, LodOverride, LodPolicy, LodTracker};
    pub use crate::selection::{
        compute_alignment_moves, project_world_rect_quad, MarqueeMode, MarqueeSession,
        ResizeHandle, SelectionMode, SelectionModel, SelectionModifierScheme, SpatialAlignMode,
    };
    pub use crate::snapping::{
        SnapAxis, SnapConfig, SnapContext, SnapEngine, SnapGuide, SnapGuideKind, SnapResult,
    };
    pub use crate::spatial_index::{
        CullingContext, CullingEngine, CullingStats, SpatialIndex, SpatialItem, SpatialItemFlags,
        SpatialProxyStyle, VirtualizationPlan, VisibleSpatialEntry,
    };

    #[cfg(feature = "ferroui")]
    pub use crate::automation::SpatialCanvasAutomationPeer;
    #[cfg(feature = "ferroui")]
    pub use crate::batch_render::{
        resolve_theme_palette, SpatialBatchBuilder, SpatialBatchOp, WorldQuadStyle,
        WorldShadowStyle,
    };
    #[cfg(feature = "ferroui")]
    pub use crate::canvas_control::{
        BackgroundBatchHook, CameraChangedCallback, CanvasInputPolicy, ContextMenuCallback,
        DeleteRequestedCallback, HoverChangedCallback, ItemActivatedCallback, ItemsMovedCallback,
        ItemsResizedCallback, OverlayRenderHook, SelectionChangedCallback, SpatialCanvas,
        WheelNavigationMode, WorldRenderHook,
    };
    #[cfg(feature = "ferroui")]
    pub use crate::minimap::SpatialMinimap;
    #[cfg(feature = "ferroui")]
    pub use crate::register_types::{register_types, ASSEMBLY};
    #[cfg(feature = "ferroui")]
    pub use crate::shader::SpatialGridShaderEffect;
    #[cfg(feature = "ferroui")]
    pub use crate::visual_pool::{
        FnSpatialVisualFactory, ISpatialVisualFactory, SpatialVisualPool, VisualPoolReconcileStats,
    };
}

pub use prelude::*;
