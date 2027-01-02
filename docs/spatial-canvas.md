# FerroUI SpatialCanvas (`ferroui-spatial-canvas`)

`ferroui-spatial-canvas` is FerroUI's unified, ProGPU-backed infinite spatial canvas engine and
interactive control library. It extracts and generalizes the spatial viewport foundation shared by
visual editors—Figma-style design studios, Blender-style node/scene editors, PCB/CAD layout tools,
parametric node graphs (`ferroui-nodegraph`), and infinite whiteboards—into a single reusable crate.

## Capabilities

| Subsystem | Key Types | Highlights |
| --- | --- | --- |
| **Infinite `f64` Geometry** | `WorldPoint`, `WorldRect`, `Affine2D`, `SpatialId`, `LayerId` | Double-precision world coordinates across unbounded space; camera-relative `f32` projection at GPU upload eliminates far-from-origin jitter |
| **Camera & Physics** | `SpatialCamera`, `CameraPhysics`, `PointerVelocitySampler`, `WheelNavigationMode` | Cursor-anchored logarithmic zoom springs, trackpad pan-with-Ctrl-zoom mode, framerate-independent kinetic pan inertia, critically damped `fly_to` / `fit_all` flights, two-finger pinch zoom & rotation, optional elastic world bounds, and viewport-edge auto-panning during gestures |
| **Multi-Tier LOD** | `LodLevel`, `LodPolicy`, `LodOverride`, `LodTracker` | 5 tiers (`Culled`, `Dot`, `Simplified`, `Detailed`, `Full`) using both camera zoom and projected screen size, ±10% hysteresis band to eliminate boundary flicker, and per-frame mount pacing |
| **Virtualized Culling** | `SpatialIndex`, `CullingEngine`, `VirtualizationPlan`, `SpatialVisualPool` | Arena-allocated dynamic R-Tree with Sort-Tile-Recursive (STR) bulk load (`100k+` items, microsecond frustum queries), O(1) cached content bounds, layer visibility & locking, z-order stack operations (`bring_to_front`, `send_to_back`, `bring_forward`, `send_backward`), preload + retain hysteresis rings, and per-bucket FerroUI `Control` recycling |
| **ProGPU Rendering** | `SpatialBatchOp`, `SpatialBatchBuilder`, `SpatialGridShaderEffect` | Direct `ICustomDrawOperation` submission of coalesced `UiPrimitiveBatch::Quads` and `UiShadow` slices in strict painter order while preserving parent container transforms, plus a WGSL/SkSL procedural infinite grid shader |
| **Crisp Grid & Snapping** | `GridConfig`, `GridMetrics`, `SnapEngine`, `SnapGuide` | Adaptive power-of-N multi-scale grids (`Lines`, `Dots`, `Crosshairs`, `Isometric`), calibrated world-unit rulers (`ShowRulers`), device-pixel-aligned hairlines at any HiDPI scale, grid snapping, symmetric edge/center/equal-spacing object guides, origin axes, and `Shift` angle constraint |
| **Multi-Selection & Resize** | `SelectionModel`, `MarqueeSession`, `ResizeHandle`, `ItemResizeRecord`, `SpatialAlignMode` | Insertion-ordered selection with active/primary item, hover tracking & dynamic rotated cursors, exact rotated-camera OBB/SAT directional marquee, multi-item drag, interactive 8-handle single & proportional multi-item resize (`Shift` aspect lock, `Alt` center scale, smart snapping, `Escape` rollback), alignment, and exact-endpoint distribution |
| **Controls & Accessibility** | `SpatialCanvas`, `SpatialMinimap`, `SpatialCanvasAutomationPeer` | XAML-registered FerroUI controls (`xmlns="https://github.com/ferroui"`), `IScrollProvider` automation peer, optional `ferroui-view` `ViewClass` support, and semantic Light/Dark theme integration |

## Architecture

### Dual-Path ProGPU Rendering

`SpatialCanvas` layers three complementary paths so scenes scale cleanly from 10 to 100,000+ items:

1. **Coalesced ProGPU Analytic Batch (`SpatialBatchOp`)**:
   - Emits flat `#[repr(C)]` `UiQuad` and `UiShadow` records via `ICustomDrawOperation` directly
     into `IDrawingContextImpl::draw_primitive_batches`, hitting ProGPU's analytic GPU primitive
     buffers (as well as Vello, Quartz, Direct2D, and Skia).
   - Composes every batch against the active ancestor container transform (`platform.transform()`)
     and interleaves shadowed runs in exact z-painter order while coalescing contiguous quads into
     single GPU slices.
   - Handles device-pixel-snapped infinite grids (`GridRenderMode::BatchedAnalytic`), LOD 0 (`Dot`)
     and LOD 1 (`Simplified`) proxy items, and application-provided `BackgroundBatchHook` geometry
     (e.g. PCB copper traces, pads, artboard shadows).
2. **Single-Pass Procedural GPU Grid Shader (`SpatialGridShaderEffect`)**:
   - Opt-in via `GridRenderMode::GpuShader`. Implements `CustomEffect` with WGSL (ProGPU WebGPU &
     Vello), SkSL (Skia), and an exact analytical CPU reference.
   - Renders rotated or axis-aligned `Lines`, `Dots`, `Crosshairs`, `Isometric` lattices, and X/Y
     origin axes in O(1) GPU work regardless of viewport dimensions.
3. **Camera-Transformed Virtualized Native Controls (`SpatialVisualPool`)**:
   - Only items inside the expanded viewport that reach `LodLevel::Full` (or are pinned) mount real
     FerroUI `Control` trees inside a `MatrixTransform`-driven `Canvas` host.
   - Panning and zooming update the GPU `MatrixTransform` without re-measuring or invalidating
     unchanged child visuals, preserving ProGPU's retained `IDrawingFragment` spans.
   - Controls leaving the outer hysteresis ring detach into per-bucket recycle pools so subsequent
     mounts allocate zero new controls.

### Feature Flags

- `default = ["ferroui"]` — full interactive `SpatialCanvas`, `SpatialMinimap`, GPU grid shader,
  `SpatialBatchOp`, `SpatialVisualPool`, and XAML registration.
- `--no-default-features` — zero-UI headless core (`SpatialCamera`, `CameraPhysics`, `SpatialIndex`,
  `CullingEngine`, `LodPolicy`, `GridConfig`, `SnapEngine`, `SelectionModel`, `ResizeHandle`,
  `SpatialCanvasController`) for model layers, simulations, and headless crates such as
  `ferroui-nodegraph` without UI.
- `view` — implements `ferroui_view::ViewClass` for `SpatialCanvas` and `SpatialMinimap`.

## Quick Start (Rust)

```rust
use ferroui_spatial_canvas::prelude::*;
use ferroui_controls::{Border, Control};
use std::rc::Rc;

let canvas = SpatialCanvas::new();
canvas.set_grid_config(GridConfig::pcb_metric_mm());
canvas.set_lod_policy(LodPolicy::pcb_dense());
canvas.set_wheel_navigation_mode(WheelNavigationMode::Zoom);
canvas.set_snap_to_grid(true);
canvas.set_snap_to_objects(true);
canvas.set_show_rulers(true);
canvas.set_show_hud(true);

canvas.set_visual_builder(|_id, _lod| {
    let card = Border::new();
    Some(card.upcast::<Control>())
});

canvas.bulk_load_items((1..=10_000).map(|i| {
    let col = (i % 100) as f64;
    let row = (i / 100) as f64;
    SpatialItem::new(
        SpatialId::new(i),
        WorldRect::new(col * 160.0, row * 120.0, 120.0, 80.0),
    )
}));
canvas.fit_all();
```

## Quick Start (XAML)

Call `ferroui_spatial_canvas::register_types()` during application startup (or compile against
`ferroui-spatial-canvas` with `ferroui-build`), then use `SpatialCanvas` and `SpatialMinimap` in
the default FerroUI XML namespace:

```xml
<Grid xmlns="https://github.com/ferroui"
      xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
  <SpatialCanvas x:Name="Canvas"
                 GridStyle="Lines"
                 GridSpacing="20"
                 WheelNavigationMode="PanWithCtrlZoom"
                 SnapToObjects="True"
                 EnableCameraPhysics="True"
                 ShowRulers="True"
                 ShowHud="True" />
  <SpatialMinimap x:Name="Minimap"
                  Width="180" Height="112" Margin="12"
                  HorizontalAlignment="Right"
                  VerticalAlignment="Bottom" />
</Grid>
```

## Default Interactions

| Input | Action |
| --- | --- |
| Middle drag, Right drag, or `Space` + Left drag | Pan camera with kinetic fling inertia on release |
| Mouse wheel / trackpad scroll | Cursor-anchored logarithmic zoom (`WheelNavigationMode::Zoom`, `Shift` pans horizontally), or 2D pan with `Ctrl`/`Cmd` zoom (`WheelNavigationMode::PanWithCtrlZoom`) |
| Two-finger pinch | Anchor-pinned zoom (and rotation when `allow_rotation` is enabled) |
| Right click (without drag) | Emit context-menu callback `(screen, world, hit_item)` |
| Pointer hover | Track `hovered_item()`, emit `on_hover_changed`, draw hover outline, and update directional resize/pan cursors |
| Left click / `Shift` / `Ctrl` / `Ctrl+Shift` | Replace / Add / Remove / Toggle selection (configurable CAD or Figma modifier scheme); clicking an already-selected item in a multi-selection without dragging collapses selection to that item on release |
| Left drag on selected item(s) | Move multi-selection preserving relative layout, with live grid + smart alignment + symmetric equal-spacing guides (`Shift` constrains angle) and viewport-edge auto-panning |
| Left drag on any of the 8 selection handles | Resize single or proportionally scale multi-selected items (`Shift` locks aspect ratio, `Alt` scales from center, smart edge/grid snap, `min_item_size_world` clamp, `on_items_resized` / `on_items_resize_committed`) |
| Left drag on blank canvas | Exact rotated-camera OBB/SAT directional marquee (L→R window containment, R→L crossing intersection) with viewport-edge auto-panning |
| `F` / `Shift+F` / `Ctrl+0` / `Home` | Smooth fit all / fit selection / reset zoom / reset view |
| `Ctrl+A` / `Ctrl+Shift+I` / Arrow keys | Select all / invert selection / nudge selection (or pan camera when selection is empty) |
| `Delete` / `Backspace` | Emit `on_delete_requested` with the current selected item IDs |
| `Escape` | Cancel active pan, marquee, drag, or resize (restoring pre-gesture state and releasing capture); when idle, clear the current selection |
