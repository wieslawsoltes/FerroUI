//! Interactive ProGPU-backed [`SpatialCanvas`] FerroUI control and top overlay layer.
//!
//! Combines:
//! - GPU-batched multi-scale infinite grid (`SpatialBatchOp` or `SpatialGridShaderEffect` WGSL/SkSL)
//! - GPU-batched LOD 0 (`Dot`) and LOD 1 (`Simplified`) proxy rendering via `UiPrimitiveBatch`
//! - Camera-transformed [`Canvas`] hosting virtualized native FerroUI `Control` visuals (LOD 3)
//! - Non-hit-testable top overlay drawing crisp selection outlines, 8 transform handles,
//!   smart snap alignment/spacing guides, directional marquee box, and optional telemetry HUD
//! - Smooth critically damped camera physics, kinetic fling inertia, pinch zoom/rotation,
//!   `Space`/middle/right pan, multi-item drag with snapping, and full `Escape` rollback.

use crate::batch_render::{resolve_theme_palette, SpatialBatchBuilder};
use crate::camera::{CameraPose, SpatialCamera};
use crate::controller::{ItemMoveRecord, SpatialCanvasController};
use crate::geometry::{
    ColorRgba, ScreenPoint, ScreenSize, SpatialId, WorldPoint, WorldRect, WorldVec,
};
use crate::grid::{GridConfig, GridRenderMode, GridStyle, SpatialThemePalette};
use crate::lod::LodPolicy;
use crate::selection::{
    MarqueeMode, SelectionMode, SelectionModifierScheme, SpatialAlignMode,
};
use crate::shader::SpatialGridShaderEffect;
use crate::snapping::{SnapAxis, SnapConfig, SnapGuide, SnapGuideKind};
use crate::spatial_index::{
    CullingStats, SpatialItem, VirtualizationPlan, VisibleSpatialEntry,
};
use crate::visual_pool::{
    FnSpatialVisualFactory, ISpatialVisualFactory, SpatialVisualPool, VisualPoolReconcileStats,
};
use ferroui_base::input::gesture_recognizers::PinchGestureRecognizer;
use ferroui_base::input::{
    IPointer, InputElement, InputElementImpl, InputElementImplExt, Key, KeyEventArgs, KeyModifiers,
    MouseButton, PointerCaptureLostEventArgs, PointerEventArgs, PointerPressedEventArgs,
    PointerReleasedEventArgs, PointerWheelEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::effects::{IEffect, ImmutableCustomEffect};
use ferroui_base::media::immutable::{ImmutableDashStyle, ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{
    BoxShadows, DrawingContext, FlowDirection, FormattedText, IBrush, IImmutableBrush, IPen,
    MatrixTransform, PenLineCap, Typeface,
};
use ferroui_base::rendering::scene_graph::ICustomDrawOperation;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::utilities::Locale;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, ferro_markup_enum, ferro_properties,
    ferro_property, instantiate, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, Point, Rect, Ref, RelativePoint, Size, StyledElementImpl,
    StyledProperty, Visual, VisualImpl, VisualImplExt, VisualTreeAttachmentEventArgs, WeakRef,
};
use ferroui_controls::automation::peers::AutomationPeer;
use ferroui_controls::{Application, Canvas, Control, ControlImpl, TopLevel};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

ferro_markup_enum!(GridStyle {
    None,
    Lines,
    Dots,
    Crosshairs,
    Isometric,
}, { namespace: "FerroUI.Controls" });

ferro_markup_enum!(GridRenderMode {
    BatchedAnalytic,
    GpuShader,
}, { namespace: "FerroUI.Controls" });

ferro_markup_enum!(MarqueeMode {
    Directional,
    AlwaysIntersect,
    AlwaysContain,
}, { namespace: "FerroUI.Controls" });

/// Input binding configuration for [`SpatialCanvas`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasInputPolicy {
    pub allow_pan: bool,
    pub allow_zoom: bool,
    pub allow_rotation: bool,
    pub allow_selection: bool,
    pub allow_item_drag: bool,
    /// Middle mouse button drags pan the camera.
    pub middle_drag_pans: bool,
    /// Right mouse button drags pan after `pan_drag_threshold_px` (shorter click triggers context menu).
    pub right_drag_pans: bool,
    /// Holding `Space` + left-drag pans (Figma / Photoshop convention).
    pub space_drag_pans: bool,
    /// Pixel drag distance before right-drag commits to panning instead of opening a context menu.
    pub pan_drag_threshold_px: f64,
    /// Keyboard arrow step in viewport DIPs when panning camera with no selection.
    pub keyboard_pan_step_px: f64,
    /// Keyboard arrow nudge distance in world units when items are selected.
    pub keyboard_nudge_world: f64,
}

impl Default for CanvasInputPolicy {
    fn default() -> Self {
        Self {
            allow_pan: true,
            allow_zoom: true,
            allow_rotation: false,
            allow_selection: true,
            allow_item_drag: true,
            middle_drag_pans: true,
            right_drag_pans: true,
            space_drag_pans: true,
            pan_drag_threshold_px: 3.0,
            keyboard_pan_step_px: 64.0,
            keyboard_nudge_world: 1.0,
        }
    }
}

/// Custom GPU batch hook invoked before LOD proxies are finalized.
///
/// Applications (e.g. PCB copper traces, artboard frames, schematic nets) can push thousands
/// of world-space quads/segments/shadows directly into the same coalesced ProGPU batch.
pub type BackgroundBatchHook = Rc<
    dyn Fn(&SpatialCanvasController, &mut SpatialBatchBuilder, &SpatialThemePalette),
>;

/// Custom world-space `DrawingContext` hook invoked for `LodLevel::Detailed` entries and
/// custom vector geometry (e.g. Bezier wires, PCB silkscreen arcs, rich labels).
pub type WorldRenderHook = Rc<
    dyn Fn(&SpatialCanvasController, &[VisibleSpatialEntry], &mut DrawingContext, &SpatialThemePalette),
>;

/// Custom screen-space overlay hook invoked above mounted controls and selection handles.
pub type OverlayRenderHook =
    Rc<dyn Fn(&SpatialCanvasController, &mut DrawingContext, &SpatialThemePalette)>;

/// Callback notified when the camera pose changes.
pub type CameraChangedCallback = Rc<dyn Fn(CameraPose)>;
/// Callback notified when the selection set changes.
pub type SelectionChangedCallback = Rc<dyn Fn(&[SpatialId])>;
/// Callback notified live during item dragging or after programmatic moves.
pub type ItemsMovedCallback = Rc<dyn Fn(&[ItemMoveRecord])>;
/// Callback notified when an item is double-clicked.
pub type ItemActivatedCallback = Rc<dyn Fn(SpatialId)>;
/// Callback notified on a non-drag right-click: `(screen, world, hit_item)`.
pub type ContextMenuCallback = Rc<dyn Fn(ScreenPoint, WorldPoint, Option<SpatialId>)>;

#[derive(Clone, Debug)]
enum CanvasGesture {
    Idle,
    Panning {
        pointer_id: i32,
        start_screen: ScreenPoint,
        last_screen: ScreenPoint,
        start_center: WorldPoint,
        moved: bool,
        context_on_click: bool,
    },
    Marquee {
        pointer_id: i32,
    },
    ItemDrag {
        pointer_id: i32,
    },
}

struct OverlayBrushes {
    selection_border: Rc<dyn IPen>,
    selection_fill: Rc<dyn IBrush>,
    window_fill: Rc<dyn IBrush>,
    window_border: Rc<dyn IPen>,
    crossing_fill: Rc<dyn IBrush>,
    crossing_border: Rc<dyn IPen>,
    guide_align: Rc<dyn IPen>,
    guide_spacing: Rc<dyn IPen>,
    handle_fill: Rc<dyn IBrush>,
    handle_border: Rc<dyn IPen>,
    hud_bg: Rc<dyn IBrush>,
    hud_border: Rc<dyn IPen>,
    hud_text: Rc<dyn IBrush>,
}

impl OverlayBrushes {
    fn from_palette(p: SpatialThemePalette) -> Self {
        let brush = |c: ColorRgba| -> Rc<dyn IBrush> {
            Rc::new(ImmutableSolidColorBrush::from_uint32(c.to_argb()))
        };
        let pen = |c: ColorRgba, width: f64| -> Rc<dyn IPen> {
            Rc::new(ImmutablePen::from_uint32(c.to_argb(), width))
        };
        let dashed = |c: ColorRgba, width: f64, pattern: &[f64]| -> Rc<dyn IPen> {
            let b: Rc<dyn IImmutableBrush> =
                Rc::new(ImmutableSolidColorBrush::from_uint32(c.to_argb()));
            Rc::new(ImmutablePen::new(
                Some(b),
                width,
                Some(Rc::new(ImmutableDashStyle::new(Some(pattern), 0.0))),
                PenLineCap::Round,
                Default::default(),
                4.0,
            ))
        };
        Self {
            selection_border: pen(p.selection_accent, 1.5),
            selection_fill: brush(p.selection_fill),
            window_fill: brush(p.marquee_window_fill),
            window_border: pen(p.selection_accent, 1.25),
            crossing_fill: brush(p.marquee_crossing_fill),
            crossing_border: dashed(p.selection_accent, 1.25, &[5.0, 3.5]),
            guide_align: pen(p.guide_alignment, 1.0),
            guide_spacing: dashed(p.guide_spacing, 1.0, &[3.0, 2.5]),
            handle_fill: brush(p.handle_fill),
            handle_border: pen(p.handle_border, 1.25),
            hud_bg: brush(p.hud_bg),
            hud_border: pen(p.hud_border, 1.0),
            hud_text: brush(p.hud_text),
        }
    }
}

/// Non-hit-testable overlay child sitting above mounted FerroUI visuals to paint crisp
/// selection boxes, transform handles, smart snap guides, directional marquee, and HUD.
#[repr(C)]
pub(crate) struct SpatialOverlayLayer {
    base: Control,
    owner: RefCell<Option<WeakRef<SpatialCanvas>>>,
    brushes: RefCell<Option<(SpatialThemePalette, OverlayBrushes)>>,
}

ferro_class!(SpatialOverlayLayer: Control);
ferro_impl_classes!(
    SpatialOverlayLayer: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl
);

impl SpatialOverlayLayer {
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            owner: RefCell::new(None),
            brushes: RefCell::new(None),
        }
    }

    pub fn new(owner: WeakRef<SpatialCanvas>) -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this.set_clip_to_bounds(true);
        *this.owner.borrow_mut() = Some(owner);
        this
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for SpatialOverlayLayer {
    #[optimize(speed)]
    fn render(this: &Self, dc: &mut DrawingContext) {
        let Some(canvas) = this.owner.borrow().as_ref().and_then(WeakRef::upgrade) else {
            return;
        };
        let size = this.bounds().size();
        if size.width <= 0.0 || size.height <= 0.0 {
            return;
        }
        let palette = canvas.resolved_palette();
        let mut cache = this.brushes.borrow_mut();
        if cache.as_ref().is_none_or(|(prev, _)| *prev != palette) {
            *cache = Some((palette, OverlayBrushes::from_palette(palette)));
        }
        let brushes = &cache.as_ref().unwrap().1;
        let ctrl = canvas.controller.borrow();
        let viewport = ScreenSize::new(size.width, size.height);

        // 1. Selection outlines on visible selected items.
        if !ctrl.selection.is_empty() {
            for id in ctrl.selection.iter() {
                if let Some(item) = ctrl.index.get(id) {
                    if !item.is_visible() || !ctrl.index.is_layer_visible(item.layer) {
                        continue;
                    }
                    let sr = ctrl.camera.world_rect_to_screen_aabb(item.bounds, viewport);
                    if sr.max_x() < -8.0
                        || sr.x > size.width + 8.0
                        || sr.max_y() < -8.0
                        || sr.y > size.height + 8.0
                    {
                        continue;
                    }
                    dc.draw_rectangle_outline(&brushes.selection_border, sr.to_ferro_rect(), 2.0);
                }
            }

            // Combined selection bounding box + 8 Figma-style resize handles.
            if canvas.show_selection_handles() {
                if let Some(union_world) = ctrl.selection.bounds(&ctrl.index) {
                    let sr = ctrl.camera.world_rect_to_screen_aabb(union_world, viewport);
                    if ctrl.selection.len() > 1 {
                        dc.draw_rectangle(
                            Some(&brushes.selection_fill),
                            Some(&brushes.selection_border),
                            sr.to_ferro_rect(),
                            0.0,
                            0.0,
                            &BoxShadows::default(),
                        );
                    }
                    let hs = 7.0;
                    let half = hs * 0.5;
                    let mid_x = sr.x + sr.width * 0.5;
                    let mid_y = sr.y + sr.height * 0.5;
                    let corners = [
                        (sr.x, sr.y),
                        (mid_x, sr.y),
                        (sr.max_x(), sr.y),
                        (sr.max_x(), mid_y),
                        (sr.max_x(), sr.max_y()),
                        (mid_x, sr.max_y()),
                        (sr.x, sr.max_y()),
                        (sr.x, mid_y),
                    ];
                    for (hx, hy) in corners {
                        dc.draw_rectangle(
                            Some(&brushes.handle_fill),
                            Some(&brushes.handle_border),
                            Rect::new(hx - half, hy - half, hs, hs),
                            1.5,
                            1.5,
                            &BoxShadows::default(),
                        );
                    }
                }
            }
        }

        // 2. Smart snap alignment & equal-spacing guides.
        for guide in ctrl.active_snap_guides() {
            draw_snap_guide(dc, &ctrl.camera, viewport, guide, brushes);
        }

        // 3. Directional window / crossing marquee rectangle.
        if let Some(marquee) = ctrl.active_marquee() {
            let rect = marquee.screen_rect().to_ferro_rect();
            if marquee.is_crossing() {
                dc.draw_rectangle(
                    Some(&brushes.crossing_fill),
                    Some(&brushes.crossing_border),
                    rect,
                    2.0,
                    2.0,
                    &BoxShadows::default(),
                );
            } else {
                dc.draw_rectangle(
                    Some(&brushes.window_fill),
                    Some(&brushes.window_border),
                    rect,
                    2.0,
                    2.0,
                    &BoxShadows::default(),
                );
            }
        }

        // 4. Optional custom overlay hook.
        if let Some(hook) = canvas.overlay_render_hook.borrow().as_ref() {
            hook(&ctrl, dc, &palette);
        }

        // 5. Optional crisp telemetry HUD pill (zoom %, visible/culled/mounted counts).
        if canvas.show_hud() {
            draw_hud_pill(dc, size, &ctrl, brushes);
        }
    }
}

fn draw_snap_guide(
    dc: &mut DrawingContext,
    camera: &SpatialCamera,
    viewport: ScreenSize,
    guide: &SnapGuide,
    brushes: &OverlayBrushes,
) {
    let pen = match guide.kind {
        SnapGuideKind::EqualSpacing => &brushes.guide_spacing,
        _ => &brushes.guide_align,
    };
    let (p0, p1) = match guide.axis {
        SnapAxis::Vertical => (
            camera.world_to_screen(WorldPoint::new(guide.world_coord, guide.span_start), viewport),
            camera.world_to_screen(WorldPoint::new(guide.world_coord, guide.span_end), viewport),
        ),
        SnapAxis::Horizontal => (
            camera.world_to_screen(WorldPoint::new(guide.span_start, guide.world_coord), viewport),
            camera.world_to_screen(WorldPoint::new(guide.span_end, guide.world_coord), viewport),
        ),
    };
    dc.draw_line(pen, p0.to_ferro_point(), p1.to_ferro_point());

    // Draw small end-caps for spacing guides + distance pill.
    if let Some(spacing) = guide.spacing_value {
        let mid = Point::new((p0.x + p1.x) * 0.5, (p0.y + p1.y) * 0.5);
        let label = format!("{:.0}", spacing.round());
        let text = FormattedText::new(
            &label,
            Locale::UNKNOWN,
            FlowDirection::LeftToRight,
            Typeface::default(),
            10.5,
            Some(brushes.hud_text.clone()),
        );
        let pill = Rect::new(
            mid.x - text.width() * 0.5 - 4.0,
            mid.y - text.height() * 0.5 - 2.0,
            text.width() + 8.0,
            text.height() + 4.0,
        );
        dc.draw_rectangle(
            Some(&brushes.hud_bg),
            Some(pen),
            pill,
            3.0,
            3.0,
            &BoxShadows::default(),
        );
        dc.draw_text(&text, Point::new(pill.x + 4.0, pill.y + 2.0));
    }
}

fn draw_hud_pill(
    dc: &mut DrawingContext,
    size: Size,
    ctrl: &SpatialCanvasController,
    brushes: &OverlayBrushes,
) {
    let stats = ctrl.stats();
    let zoom_pct = ctrl.camera.zoom * 100.0;
    let cursor_str = ctrl
        .last_pointer_screen
        .map(|s| {
            let w = ctrl.camera.screen_to_world(s, ScreenSize::new(size.width, size.height));
            format!(" · ({:.0}, {:.0})", w.x, w.y)
        })
        .unwrap_or_default();
    let text_str = format!(
        "{zoom_pct:.0}%{cursor_str} · {}/{} visible ({} mounted, {} proxy, {} culled) · {} sel",
        stats.visible_count,
        stats.total_items,
        stats.mounted_visual_count,
        stats.dot_count + stats.simplified_count,
        stats.culled_count,
        ctrl.selection.len()
    );
    let formatted = FormattedText::new(
        &text_str,
        Locale::UNKNOWN,
        FlowDirection::LeftToRight,
        Typeface::default(),
        11.0,
        Some(brushes.hud_text.clone()),
    );
    let w = (formatted.width() + 16.0).min((size.width - 16.0).max(40.0));
    let h = formatted.height() + 8.0;
    let box_rect = Rect::new(10.0, (size.height - h - 10.0).max(4.0), w, h);
    dc.draw_rectangle(
        Some(&brushes.hud_bg),
        Some(&brushes.hud_border),
        box_rect,
        6.0,
        6.0,
        &BoxShadows::default(),
    );
    let clip = dc.push_clip(box_rect);
    dc.scope(clip)
        .draw_text(&formatted, Point::new(box_rect.x + 8.0, box_rect.y + 4.0));
}

/// Reusable, ProGPU-backed infinite spatial canvas FerroUI control.
///
/// Hosts arbitrary world-space items with camera physics, multi-tier LOD switching,
/// R-Tree virtualized visual culling, crisp device-pixel-snapped or GPU-shader grids,
/// smart snapping with live alignment/spacing guides, and directional multi-selection.
#[repr(C)]
pub struct SpatialCanvas {
    base: Control,
    controller: Rc<RefCell<SpatialCanvasController>>,
    world_host: RefCell<Option<Ref<Canvas>>>,
    world_transform: RefCell<Option<Ref<MatrixTransform>>>,
    overlay: RefCell<Option<Ref<SpatialOverlayLayer>>>,
    visual_pool: RefCell<SpatialVisualPool>,
    visual_factory: RefCell<Option<Rc<dyn ISpatialVisualFactory>>>,
    input_policy: Cell<CanvasInputPolicy>,
    gesture: RefCell<CanvasGesture>,
    captured_pointer: RefCell<Option<Rc<dyn IPointer>>>,
    space_pressed: Cell<bool>,
    pinch_start_zoom: Cell<Option<f64>>,
    physics_timer: RefCell<Option<Rc<DispatcherTimer>>>,
    last_physics_ms: Cell<Option<f64>>,
    syncing_properties: Cell<bool>,
    background_batch_hook: RefCell<Option<BackgroundBatchHook>>,
    world_render_hook: RefCell<Option<WorldRenderHook>>,
    overlay_render_hook: RefCell<Option<OverlayRenderHook>>,
    camera_listeners: RefCell<Vec<CameraChangedCallback>>,
    selection_listeners: RefCell<Vec<SelectionChangedCallback>>,
    items_moved_listeners: RefCell<Vec<ItemsMovedCallback>>,
    drag_committed_listeners: RefCell<Vec<ItemsMovedCallback>>,
    item_activated_listeners: RefCell<Vec<ItemActivatedCallback>>,
    context_menu_listeners: RefCell<Vec<ContextMenuCallback>>,
    minimap_invalidators: RefCell<Vec<Rc<dyn Fn()>>>,
}

ferro_class!(SpatialCanvas: Control);
ferro_class_info!(SpatialCanvas {
    new: SpatialCanvas::new
});
ferro_impl_classes!(SpatialCanvas: StyledElementImpl, InteractiveImpl);

#[cfg(feature = "view")]
impl ferroui_view::ViewClass for SpatialCanvas {
    fn create() -> Ref<Self> {
        Self::new()
    }
}

ferro_properties! { impl SpatialCanvas {
    ferro_property!(
        /// Defines the `Zoom` property (viewport DIPs per world unit, `1.0` = 100%).
        pub fn zoom_property() -> StyledProperty<f64> {
            FerroProperty::register_with::<SpatialCanvas, _>(
                "Zoom",
                ferroui_base::StyledPropertyOptions::new(1.0_f64).coerce(|object, value: f64| {
                    let canvas = object.downcast_ref::<SpatialCanvas>();
                    let (min, max) = canvas.map_or(
                        (crate::camera::DEFAULT_MIN_ZOOM, crate::camera::DEFAULT_MAX_ZOOM),
                        |c| (c.min_zoom(), c.max_zoom()),
                    );
                    if value.is_finite() {
                        value.clamp(min.max(1e-6), max.max(min.max(1e-6)))
                    } else {
                        1.0
                    }
                }),
            )
        }
    );
    ferro_property!(
        /// Defines the `MinZoom` property.
        pub fn min_zoom_property() -> StyledProperty<f64> {
            FerroProperty::register::<SpatialCanvas, _>("MinZoom", crate::camera::DEFAULT_MIN_ZOOM)
        }
    );
    ferro_property!(
        /// Defines the `MaxZoom` property.
        pub fn max_zoom_property() -> StyledProperty<f64> {
            FerroProperty::register::<SpatialCanvas, _>("MaxZoom", crate::camera::DEFAULT_MAX_ZOOM)
        }
    );
    ferro_property!(
        /// Defines the `CenterX` property (world X coordinate centered in the viewport).
        pub fn center_x_property() -> StyledProperty<f64> {
            FerroProperty::register::<SpatialCanvas, _>("CenterX", 0.0_f64)
        }
    );
    ferro_property!(
        /// Defines the `CenterY` property (world Y coordinate centered in the viewport).
        pub fn center_y_property() -> StyledProperty<f64> {
            FerroProperty::register::<SpatialCanvas, _>("CenterY", 0.0_f64)
        }
    );
    ferro_property!(
        /// Defines the `Rotation` property (clockwise world rotation in degrees).
        pub fn rotation_property() -> StyledProperty<f64> {
            FerroProperty::register::<SpatialCanvas, _>("Rotation", 0.0_f64)
        }
    );
    ferro_property!(
        /// Defines the `GridStyle` property (`Lines`, `Dots`, `Crosshairs`, `Isometric`, `None`).
        pub fn grid_style_property() -> StyledProperty<GridStyle> {
            FerroProperty::register::<SpatialCanvas, _>("GridStyle", GridStyle::Lines)
        }
    );
    ferro_property!(
        /// Defines the `GridSpacing` property (base world unit spacing).
        pub fn grid_spacing_property() -> StyledProperty<f64> {
            FerroProperty::register::<SpatialCanvas, _>("GridSpacing", 16.0_f64)
        }
    );
    ferro_property!(
        /// Defines the `GridRenderMode` property (`BatchedAnalytic` or `GpuShader`).
        pub fn grid_render_mode_property() -> StyledProperty<GridRenderMode> {
            FerroProperty::register::<SpatialCanvas, _>("GridRenderMode", GridRenderMode::BatchedAnalytic)
        }
    );
    ferro_property!(
        /// Defines the `SnapToGrid` property.
        pub fn snap_to_grid_property() -> StyledProperty<bool> {
            FerroProperty::register::<SpatialCanvas, _>("SnapToGrid", false)
        }
    );
    ferro_property!(
        /// Defines the `SnapToObjects` property (Figma-style alignment & equal-spacing guides).
        pub fn snap_to_objects_property() -> StyledProperty<bool> {
            FerroProperty::register::<SpatialCanvas, _>("SnapToObjects", true)
        }
    );
    ferro_property!(
        /// Defines the `MarqueeMode` property (`Directional`, `AlwaysIntersect`, `AlwaysContain`).
        pub fn marquee_mode_property() -> StyledProperty<MarqueeMode> {
            FerroProperty::register::<SpatialCanvas, _>("MarqueeMode", MarqueeMode::Directional)
        }
    );
    ferro_property!(
        /// Defines the `EnableCameraPhysics` property (kinetic pan inertia + log-zoom springs).
        pub fn enable_camera_physics_property() -> StyledProperty<bool> {
            FerroProperty::register::<SpatialCanvas, _>("EnableCameraPhysics", true)
        }
    );
    ferro_property!(
        /// Defines the `ShowOriginAxes` property.
        pub fn show_origin_axes_property() -> StyledProperty<bool> {
            FerroProperty::register::<SpatialCanvas, _>("ShowOriginAxes", true)
        }
    );
    ferro_property!(
        /// Defines the `ShowSelectionHandles` property.
        pub fn show_selection_handles_property() -> StyledProperty<bool> {
            FerroProperty::register::<SpatialCanvas, _>("ShowSelectionHandles", true)
        }
    );
    ferro_property!(
        /// Defines the `ShowHud` property (optional diagnostic telemetry pill).
        pub fn show_hud_property() -> StyledProperty<bool> {
            FerroProperty::register::<SpatialCanvas, _>("ShowHud", false)
        }
    );
    ferro_property!(
        /// Defines the `PreloadMargin` property (viewport preload margin in DIPs for virtualization).
        pub fn preload_margin_property() -> StyledProperty<f64> {
            FerroProperty::register::<SpatialCanvas, _>("PreloadMargin", 160.0_f64)
        }
    );
} }

#[ferroui_base::ferro_override]
impl ControlImpl for SpatialCanvas {
    fn on_create_automation_peer(this: &Self) -> Ref<AutomationPeer> {
        crate::automation::SpatialCanvasAutomationPeer::new(this).upcast()
    }
}

#[ferroui_base::ferro_override]
impl FerroObjectImpl for SpatialCanvas {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);

        let world_host = Canvas::new();
        let tf = MatrixTransform::with_matrix(ferroui_base::Matrix::IDENTITY);
        world_host.set_render_transform_origin(RelativePoint::TOP_LEFT);
        world_host.set_render_transform(Some((&tf).into()));
        world_host.set_clip_to_bounds(false);

        let overlay = SpatialOverlayLayer::new(this.to_ref().downgrade());
        this.visual_children().add(world_host.clone().upcast());
        this.visual_children().add(overlay.clone().upcast());
        *this.world_host.borrow_mut() = Some(world_host);
        *this.world_transform.borrow_mut() = Some(tf);
        *this.overlay.borrow_mut() = Some(overlay);

        // Two-finger pinch zoom & optional rotation gesture recognizer.
        this.gesture_recognizers().add(PinchGestureRecognizer::new());
        this.add_handler(InputElement::pinch_event(), |sender, e| {
            if let Some(this) = sender.downcast_ref::<SpatialCanvas>() {
                this.handle_pinch(e.scale(), e.scale_origin(), e.angle_delta());
                e.set_handled(true);
            }
        });
        this.add_handler(InputElement::pinch_ended_event(), |sender, _| {
            if let Some(this) = sender.downcast_ref::<SpatialCanvas>() {
                this.pinch_start_zoom.set(None);
            }
        });
    }

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        if this.syncing_properties.get() {
            return;
        }
        let prop = change.property();
        let mut camera_changed = false;
        let mut visual_changed = false;
        {
            let mut ctrl = this.controller.borrow_mut();
            if prop == Self::min_zoom_property().as_property()
                || prop == Self::max_zoom_property().as_property()
            {
                ctrl.camera.set_zoom_limits(this.min_zoom(), this.max_zoom());
                drop(ctrl);
                this.coerce_value(Self::zoom_property().as_property());
                return;
            } else if prop == Self::zoom_property().as_property() {
                ctrl.camera.zoom = ctrl.camera.clamp_zoom(this.zoom());
                ctrl.mark_camera_changed();
                camera_changed = true;
            } else if prop == Self::center_x_property().as_property() {
                let x = this.center_x();
                if x.is_finite() {
                    ctrl.camera.center.x = x;
                    ctrl.mark_camera_changed();
                    camera_changed = true;
                }
            } else if prop == Self::center_y_property().as_property() {
                let y = this.center_y();
                if y.is_finite() {
                    ctrl.camera.center.y = y;
                    ctrl.mark_camera_changed();
                    camera_changed = true;
                }
            } else if prop == Self::rotation_property().as_property() {
                let deg = this.rotation();
                if deg.is_finite() {
                    ctrl.camera.rotation = crate::camera::normalize_angle(deg.to_radians());
                    ctrl.mark_camera_changed();
                    camera_changed = true;
                }
            } else if prop == Self::grid_style_property().as_property() {
                ctrl.grid.style = this.grid_style();
                visual_changed = true;
            } else if prop == Self::grid_spacing_property().as_property() {
                let spacing = this.grid_spacing();
                if spacing.is_finite() && spacing > 0.0 {
                    ctrl.grid.base_spacing = spacing;
                    visual_changed = true;
                }
            } else if prop == Self::grid_render_mode_property().as_property() {
                ctrl.grid.render_mode = this.grid_render_mode();
                visual_changed = true;
            } else if prop == Self::snap_to_grid_property().as_property() {
                ctrl.snap.snap_to_grid = this.snap_to_grid();
            } else if prop == Self::snap_to_objects_property().as_property() {
                let on = this.snap_to_objects();
                ctrl.snap.snap_to_objects = on;
                ctrl.snap.snap_to_centers = on;
                ctrl.snap.snap_to_equal_spacing = on;
            } else if prop == Self::marquee_mode_property().as_property() {
                ctrl.marquee_mode = this.marquee_mode();
            } else if prop == Self::enable_camera_physics_property().as_property() {
                ctrl.physics.config.enabled = this.enable_camera_physics();
                if !ctrl.physics.config.enabled {
                    ctrl.physics.stop();
                }
            } else if prop == Self::show_origin_axes_property().as_property() {
                ctrl.grid.show_origin_axes = this.show_origin_axes();
                visual_changed = true;
            } else if prop == Self::show_selection_handles_property().as_property()
                || prop == Self::show_hud_property().as_property()
            {
                visual_changed = true;
            } else if prop == Self::preload_margin_property().as_property() {
                ctrl.lod_policy.preload_margin_px = this.preload_margin().max(0.0);
                ctrl.mark_plan_dirty();
                visual_changed = true;
            }
        }
        if camera_changed {
            this.after_camera_mutated(false);
        } else if visual_changed {
            this.reconcile_virtualization(false);
            this.invalidate_all_layers();
        }
    }
}

#[ferroui_base::ferro_override]
impl LayoutableImpl for SpatialCanvas {
    #[optimize(speed)]
    fn measure_override(this: &Self, available_size: Size) -> Size {
        if let Some(host) = this.world_host.borrow().as_ref() {
            host.measure(Size::new(f64::INFINITY, f64::INFINITY));
        }
        if let Some(overlay) = this.overlay.borrow().as_ref() {
            overlay.measure(available_size);
        }
        Size::new(
            if available_size.width.is_finite() {
                available_size.width
            } else {
                0.0
            },
            if available_size.height.is_finite() {
                available_size.height
            } else {
                0.0
            },
        )
    }

    #[optimize(speed)]
    fn arrange_override(this: &Self, final_size: Size) -> Size {
        let dpi = this.detect_dpi_scale();
        {
            let mut ctrl = this.controller.borrow_mut();
            ctrl.set_viewport(ScreenSize::from_ferro_size(final_size), dpi);
        }
        this.sync_world_transform();
        this.reconcile_virtualization(false);

        let full = Rect::from_size(final_size);
        if let Some(host) = this.world_host.borrow().as_ref() {
            host.arrange(full);
        }
        if let Some(overlay) = this.overlay.borrow().as_ref() {
            overlay.arrange(full);
        }
        this.notify_minimaps();
        final_size
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for SpatialCanvas {
    #[optimize(speed)]
    fn render(this: &Self, dc: &mut DrawingContext) {
        let size = this.bounds().size();
        if size.width <= 0.0 || size.height <= 0.0 {
            return;
        }
        let dpi = this.detect_dpi_scale();
        {
            let mut ctrl = this.controller.borrow_mut();
            ctrl.set_viewport(ScreenSize::from_ferro_size(size), dpi);
        }
        this.reconcile_virtualization(false);

        let palette = this.resolved_palette();
        let ctrl = this.controller.borrow();
        let rect = Rect::from_size(size);
        let viewport = ScreenSize::from_ferro_size(size);
        let bg_color = ctrl.grid.background_color.unwrap_or(palette.surface);
        let bg_brush: Rc<dyn IBrush> =
            Rc::new(ImmutableSolidColorBrush::from_uint32(bg_color.to_argb()));

        let clip = dc.push_clip(rect);
        let mut dc = dc.scope(clip);

        // 1. Background surface + infinite grid (either GPU fragment shader or ProGPU analytic batch).
        match ctrl.grid.render_mode {
            GridRenderMode::GpuShader => {
                let effect: Rc<dyn IEffect> = Rc::new(ImmutableCustomEffect::new(
                    SpatialGridShaderEffect::from_camera(
                        &ctrl.camera,
                        viewport,
                        ctrl.dpi_scale,
                        &ctrl.grid,
                        &palette,
                    ),
                ));
                let eff_state = dc.push_effect(&effect, rect);
                dc.scope(eff_state).fill_rectangle(&bg_brush, rect, 0.0);
            }
            GridRenderMode::BatchedAnalytic => {
                dc.fill_rectangle(&bg_brush, rect, 0.0);
            }
        }

        // 2. Coalesced ProGPU `UiPrimitiveBatch`: analytic grid + user background hook + LOD 0/1 proxies.
        let plan = ctrl.last_plan();
        let mut batch = SpatialBatchBuilder::with_capacity(plan.proxy_entries.len() + 64, 16);
        if ctrl.grid.render_mode == GridRenderMode::BatchedAnalytic {
            batch.encode_grid(&ctrl.camera, viewport, ctrl.dpi_scale, &ctrl.grid, &palette);
        }
        if let Some(hook) = this.background_batch_hook.borrow().as_ref() {
            hook(&ctrl, &mut batch, &palette);
        }
        batch.encode_proxy_entries(
            &plan.proxy_entries,
            &ctrl.camera,
            viewport,
            &ctrl.selection,
            &palette,
        );
        let batch_op = batch.finish(rect);
        if !batch_op.is_empty() {
            let custom: Arc<dyn ICustomDrawOperation> = Arc::new(batch_op);
            dc.custom(&custom);
        }

        // 3. Optional world-space custom vector/detail pass (LOD 2 Detailed items, wires, PCB traces).
        if let Some(hook) = this.world_render_hook.borrow().as_ref() {
            let world_tf = dc.push_transform(ctrl.camera.world_to_screen_matrix(viewport).to_ferro_matrix());
            let mut world_dc = dc.scope(world_tf);
            hook(&ctrl, &plan.detailed_entries, &mut world_dc, &palette);
        }
    }

    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_detached_from_visual_tree(this, e);
        this.stop_physics_timer();
        this.cancel_interaction();
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for SpatialCanvas {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);
        if e.handled() {
            return;
        }
        this.focus();
        let pt_ferro = e.get_position(Some(this));
        let screen = ScreenPoint::from_ferro_point(pt_ferro);
        let props = e.properties();
        let policy = this.input_policy.get();
        let now_secs = Self::now_secs();

        {
            let mut ctrl = this.controller.borrow_mut();
            ctrl.last_pointer_screen = Some(screen);
        }

        let start_pan = policy.allow_pan
            && ((policy.middle_drag_pans && props.is_middle_button_pressed)
                || (policy.right_drag_pans && props.is_right_button_pressed)
                || (policy.space_drag_pans
                    && this.space_pressed.get()
                    && props.is_left_button_pressed));

        if start_pan {
            this.stop_physics_timer();
            let start_center = {
                let mut ctrl = this.controller.borrow_mut();
                ctrl.physics.begin_pan(now_secs, screen);
                ctrl.camera.center
            };
            this.capture_pointer(e.pointer());
            *this.gesture.borrow_mut() = CanvasGesture::Panning {
                pointer_id: e.pointer().id(),
                start_screen: screen,
                last_screen: screen,
                start_center,
                moved: false,
                context_on_click: props.is_right_button_pressed,
            };
            e.set_handled(true);
            return;
        }

        if !props.is_left_button_pressed || !policy.allow_selection {
            return;
        }

        let modifiers = e.key_modifiers();
        let shift = modifiers.contains(KeyModifiers::SHIFT);
        let ctrl_or_meta =
            modifiers.contains(KeyModifiers::CONTROL) || modifiers.contains(KeyModifiers::META);

        let (world, hit, mode) = {
            let ctrl = this.controller.borrow();
            let world = ctrl.camera.screen_to_world(screen, ctrl.viewport);
            let hit = ctrl.index.hit_test(world, true);
            let mode = SelectionMode::from_modifier_flags(shift, ctrl_or_meta, ctrl.modifier_scheme);
            (world, hit, mode)
        };

        if let Some(hit_id) = hit {
            if e.click_count() >= 2 && mode == SelectionMode::Replace {
                let changed = this
                    .controller
                    .borrow_mut()
                    .selection
                    .select_one(hit_id, SelectionMode::Replace);
                if changed {
                    this.notify_selection_changed();
                }
                this.notify_item_activated(hit_id);
                this.invalidate_overlay();
                e.set_handled(true);
                return;
            }

            let selection_changed = {
                let mut ctrl = this.controller.borrow_mut();
                // Keep an existing multi-selection intact on plain click so the user can drag all
                // selected items together immediately.
                if mode == SelectionMode::Replace && ctrl.selection.contains(hit_id) {
                    false
                } else {
                    ctrl.selection.select_one(hit_id, mode)
                }
            };
            if selection_changed {
                this.notify_selection_changed();
            }

            if policy.allow_item_drag
                && this.controller.borrow().selection.contains(hit_id)
                && this.controller.borrow_mut().begin_item_drag(world)
            {
                this.stop_physics_timer();
                this.capture_pointer(e.pointer());
                *this.gesture.borrow_mut() = CanvasGesture::ItemDrag {
                    pointer_id: e.pointer().id(),
                };
            }
            this.invalidate_all_layers();
            e.set_handled(true);
            return;
        }

        // Blank canvas left-drag -> start directional or intersection marquee.
        let prev_rev = this.controller.borrow().selection.revision();
        this.controller.borrow_mut().begin_marquee(screen, mode);
        if this.controller.borrow().selection.revision() != prev_rev {
            this.notify_selection_changed();
        }
        this.capture_pointer(e.pointer());
        *this.gesture.borrow_mut() = CanvasGesture::Marquee {
            pointer_id: e.pointer().id(),
        };
        this.invalidate_overlay();
        e.set_handled(true);
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_moved(this, e);
        let screen = ScreenPoint::from_ferro_point(e.get_position(Some(this)));
        {
            let mut ctrl = this.controller.borrow_mut();
            ctrl.last_pointer_screen = Some(screen);
        }

        let gesture = this.gesture.borrow().clone();
        match gesture {
            CanvasGesture::Idle => {
                if this.show_hud() {
                    this.invalidate_overlay();
                }
            }
            CanvasGesture::Panning {
                pointer_id,
                start_screen,
                last_screen,
                start_center,
                moved,
                context_on_click,
            } => {
                if e.pointer().id() != pointer_id {
                    return;
                }
                let threshold = this.input_policy.get().pan_drag_threshold_px;
                if !moved && start_screen.distance_squared(screen) < threshold * threshold {
                    return;
                }
                let dx = screen.x - last_screen.x;
                let dy = screen.y - last_screen.y;
                *this.gesture.borrow_mut() = CanvasGesture::Panning {
                    pointer_id,
                    start_screen,
                    last_screen: screen,
                    start_center,
                    moved: true,
                    context_on_click,
                };
                let now_secs = Self::now_secs();
                {
                    let mut ctrl = this.controller.borrow_mut();
                    ctrl.physics.sample_pan(now_secs, screen);
                    ctrl.pan_by_screen(dx, dy);
                }
                this.after_camera_mutated(true);
                e.set_handled(true);
            }
            CanvasGesture::Marquee { pointer_id } => {
                if e.pointer().id() != pointer_id {
                    return;
                }
                let sel_changed = this.controller.borrow_mut().update_marquee(screen);
                if sel_changed {
                    this.notify_selection_changed();
                }
                this.invalidate_all_layers();
                e.set_handled(true);
            }
            CanvasGesture::ItemDrag { pointer_id } => {
                if e.pointer().id() != pointer_id {
                    return;
                }
                let constrain_angle = e.key_modifiers().contains(KeyModifiers::SHIFT);
                let live_moves = {
                    let mut ctrl = this.controller.borrow_mut();
                    let world = ctrl.camera.screen_to_world(screen, ctrl.viewport);
                    let changed = ctrl.update_item_drag(world, constrain_angle);
                    if changed {
                        ctrl.active_drag().map(|d| {
                            d.originals
                                .iter()
                                .filter_map(|&(id, orig)| {
                                    let cur = ctrl.index.get(id)?.bounds;
                                    Some(ItemMoveRecord {
                                        id,
                                        old_origin: orig.origin(),
                                        new_origin: cur.origin(),
                                    })
                                })
                                .collect::<Vec<_>>()
                        })
                    } else {
                        None
                    }
                };
                if let Some(moves) = live_moves {
                    this.reconcile_virtualization(true);
                    this.notify_items_moved(&moves);
                }
                this.invalidate_all_layers();
                e.set_handled(true);
            }
        }
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        Self::parent_on_pointer_released(this, e);
        let gesture = std::mem::replace(&mut *this.gesture.borrow_mut(), CanvasGesture::Idle);
        this.release_pointer_capture();

        match gesture {
            CanvasGesture::Idle => {}
            CanvasGesture::Panning {
                moved,
                context_on_click,
                ..
            } => {
                if !moved && context_on_click {
                    let screen = ScreenPoint::from_ferro_point(e.get_position(Some(this)));
                    let (world, hit) = {
                        let ctrl = this.controller.borrow();
                        let w = ctrl.camera.screen_to_world(screen, ctrl.viewport);
                        let h = ctrl.index.hit_test(w, false);
                        (w, h)
                    };
                    this.notify_context_menu(screen, world, hit);
                } else if moved {
                    let now_secs = Self::now_secs();
                    let launched = this.controller.borrow_mut().physics.end_pan(now_secs);
                    if launched {
                        this.ensure_physics_timer();
                    }
                }
                e.set_handled(true);
            }
            CanvasGesture::Marquee { .. } => {
                this.controller.borrow_mut().finish_marquee();
                this.invalidate_overlay();
                e.set_handled(true);
            }
            CanvasGesture::ItemDrag { .. } => {
                if e.initial_press_mouse_button() == MouseButton::Left {
                    let records = this.controller.borrow_mut().finish_item_drag();
                    if !records.is_empty() {
                        this.reconcile_virtualization(true);
                        this.notify_drag_committed(&records);
                    }
                    this.invalidate_all_layers();
                    e.set_handled(true);
                }
            }
        }
    }

    fn on_pointer_capture_lost(this: &Self, _e: &PointerCaptureLostEventArgs) {
        this.cancel_interaction();
    }

    fn on_pointer_wheel_changed(this: &Self, e: &PointerWheelEventArgs) {
        Self::parent_on_pointer_wheel_changed(this, e);
        if e.handled() || !this.input_policy.get().allow_zoom {
            return;
        }
        let delta = e.delta();
        let anchor = ScreenPoint::from_ferro_point(e.get_position(Some(this)));
        {
            let mut ctrl = this.controller.borrow_mut();
            ctrl.last_pointer_screen = Some(anchor);
            if delta.y != 0.0 {
                ctrl.zoom_wheel(delta.y, anchor);
            }
        }
        this.after_camera_mutated(true);
        if this.controller.borrow().physics.is_active() {
            this.ensure_physics_timer();
        }
        e.set_handled(true);
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        Self::parent_on_key_down(this, e);
        if e.handled() {
            return;
        }
        let policy = this.input_policy.get();
        let ctrl_or_meta = e.key_modifiers.contains(KeyModifiers::CONTROL)
            || e.key_modifiers.contains(KeyModifiers::META);
        let shift = e.key_modifiers.contains(KeyModifiers::SHIFT);

        match e.key {
            Key::Space if policy.space_drag_pans => {
                this.space_pressed.set(true);
                e.set_handled(true);
            }
            Key::Escape => {
                if this.cancel_interaction() {
                    e.set_handled(true);
                }
            }
            Key::F if !ctrl_or_meta => {
                if shift {
                    this.fit_selection();
                } else {
                    this.fit_all();
                }
                e.set_handled(true);
            }
            Key::D0 | Key::NumPad0 if ctrl_or_meta => {
                this.reset_zoom();
                e.set_handled(true);
            }
            Key::Home => {
                this.reset_view();
                e.set_handled(true);
            }
            Key::A if ctrl_or_meta && policy.allow_selection => {
                if this.select_all() {
                    e.set_handled(true);
                }
            }
            Key::Add | Key::OemPlus if policy.allow_zoom => {
                let anchor = this.controller.borrow().viewport.center();
                this.zoom_by_factor_at(1.25, anchor);
                e.set_handled(true);
            }
            Key::Subtract | Key::OemMinus if policy.allow_zoom => {
                let anchor = this.controller.borrow().viewport.center();
                this.zoom_by_factor_at(0.8, anchor);
                e.set_handled(true);
            }
            Key::Left | Key::Right | Key::Up | Key::Down => {
                let has_selection = !this.controller.borrow().selection.is_empty();
                if has_selection && policy.allow_item_drag && !ctrl_or_meta {
                    let step = if shift {
                        policy.keyboard_nudge_world * 10.0
                    } else if this.snap_to_grid() {
                        this.grid_spacing()
                    } else {
                        policy.keyboard_nudge_world
                    };
                    let delta = match e.key {
                        Key::Left => WorldVec::new(-step, 0.0),
                        Key::Right => WorldVec::new(step, 0.0),
                        Key::Up => WorldVec::new(0.0, -step),
                        _ => WorldVec::new(0.0, step),
                    };
                    let records = this.nudge_selection(delta);
                    if !records.is_empty() {
                        e.set_handled(true);
                    }
                } else if ctrl_or_meta
                    && policy.allow_rotation
                    && matches!(e.key, Key::Left | Key::Right)
                {
                    let delta_deg: f64 = if e.key == Key::Left { -15.0 } else { 15.0 };
                    let anchor = this.controller.borrow().viewport.center();
                    this.rotate_about(delta_deg.to_radians(), anchor);
                    e.set_handled(true);
                } else if policy.allow_pan {
                    let step = policy.keyboard_pan_step_px;
                    let (dx, dy) = match e.key {
                        Key::Left => (step, 0.0),
                        Key::Right => (-step, 0.0),
                        Key::Up => (0.0, step),
                        _ => (0.0, -step),
                    };
                    this.pan_by_screen(dx, dy);
                    e.set_handled(true);
                }
            }
            _ => {}
        }
    }

    fn on_key_up(this: &Self, e: &KeyEventArgs) {
        Self::parent_on_key_up(this, e);
        if e.key == Key::Space {
            this.space_pressed.set(false);
        }
    }
}

impl SpatialCanvas {
    fn static_constructor() {
        InputElement::focusable_property().override_default_value::<SpatialCanvas>(true);
        Visual::clip_to_bounds_property().override_default_value::<SpatialCanvas>(true);
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            controller: Rc::new(RefCell::new(SpatialCanvasController::new())),
            world_host: RefCell::new(None),
            world_transform: RefCell::new(None),
            overlay: RefCell::new(None),
            visual_pool: RefCell::new(SpatialVisualPool::default()),
            visual_factory: RefCell::new(None),
            input_policy: Cell::new(CanvasInputPolicy::default()),
            gesture: RefCell::new(CanvasGesture::Idle),
            captured_pointer: RefCell::new(None),
            space_pressed: Cell::new(false),
            pinch_start_zoom: Cell::new(None),
            physics_timer: RefCell::new(None),
            last_physics_ms: Cell::new(None),
            syncing_properties: Cell::new(false),
            background_batch_hook: RefCell::new(None),
            world_render_hook: RefCell::new(None),
            overlay_render_hook: RefCell::new(None),
            camera_listeners: RefCell::new(Vec::new()),
            selection_listeners: RefCell::new(Vec::new()),
            items_moved_listeners: RefCell::new(Vec::new()),
            drag_committed_listeners: RefCell::new(Vec::new()),
            item_activated_listeners: RefCell::new(Vec::new()),
            context_menu_listeners: RefCell::new(Vec::new()),
            minimap_invalidators: RefCell::new(Vec::new()),
        }
    }

    /// Creates a new interactive infinite [`SpatialCanvas`].
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// Returns the shared internal [`SpatialCanvasController`] (also accepted by [`crate::SpatialMinimap`]).
    pub fn controller(&self) -> Rc<RefCell<SpatialCanvasController>> {
        self.controller.clone()
    }

    /// Returns the underlying camera-transformed [`Canvas`] hosting virtualized native controls.
    pub fn world_host(&self) -> Option<Ref<Canvas>> {
        self.world_host.borrow().clone()
    }

    // ---- StyledProperty accessors ----

    pub fn zoom(&self) -> f64 {
        self.get_value(Self::zoom_property())
    }
    pub fn set_zoom(&self, value: f64) {
        self.set_value(Self::zoom_property(), value);
    }
    pub fn min_zoom(&self) -> f64 {
        self.get_value(Self::min_zoom_property())
    }
    pub fn set_min_zoom(&self, value: f64) {
        self.set_value(Self::min_zoom_property(), value);
    }
    pub fn max_zoom(&self) -> f64 {
        self.get_value(Self::max_zoom_property())
    }
    pub fn set_max_zoom(&self, value: f64) {
        self.set_value(Self::max_zoom_property(), value);
    }
    pub fn center_x(&self) -> f64 {
        self.get_value(Self::center_x_property())
    }
    pub fn set_center_x(&self, value: f64) {
        self.set_value(Self::center_x_property(), value);
    }
    pub fn center_y(&self) -> f64 {
        self.get_value(Self::center_y_property())
    }
    pub fn set_center_y(&self, value: f64) {
        self.set_value(Self::center_y_property(), value);
    }
    pub fn rotation(&self) -> f64 {
        self.get_value(Self::rotation_property())
    }
    pub fn set_rotation(&self, value: f64) {
        self.set_value(Self::rotation_property(), value);
    }
    pub fn grid_style(&self) -> GridStyle {
        self.get_value(Self::grid_style_property())
    }
    pub fn set_grid_style(&self, value: GridStyle) {
        self.set_value(Self::grid_style_property(), value);
    }
    pub fn grid_spacing(&self) -> f64 {
        self.get_value(Self::grid_spacing_property())
    }
    pub fn set_grid_spacing(&self, value: f64) {
        self.set_value(Self::grid_spacing_property(), value);
    }
    pub fn grid_render_mode(&self) -> GridRenderMode {
        self.get_value(Self::grid_render_mode_property())
    }
    pub fn set_grid_render_mode(&self, value: GridRenderMode) {
        self.set_value(Self::grid_render_mode_property(), value);
    }
    pub fn snap_to_grid(&self) -> bool {
        self.get_value(Self::snap_to_grid_property())
    }
    pub fn set_snap_to_grid(&self, value: bool) {
        self.set_value(Self::snap_to_grid_property(), value);
    }
    pub fn snap_to_objects(&self) -> bool {
        self.get_value(Self::snap_to_objects_property())
    }
    pub fn set_snap_to_objects(&self, value: bool) {
        self.set_value(Self::snap_to_objects_property(), value);
    }
    pub fn marquee_mode(&self) -> MarqueeMode {
        self.get_value(Self::marquee_mode_property())
    }
    pub fn set_marquee_mode(&self, value: MarqueeMode) {
        self.set_value(Self::marquee_mode_property(), value);
    }
    pub fn enable_camera_physics(&self) -> bool {
        self.get_value(Self::enable_camera_physics_property())
    }
    pub fn set_enable_camera_physics(&self, value: bool) {
        self.set_value(Self::enable_camera_physics_property(), value);
    }
    pub fn show_origin_axes(&self) -> bool {
        self.get_value(Self::show_origin_axes_property())
    }
    pub fn set_show_origin_axes(&self, value: bool) {
        self.set_value(Self::show_origin_axes_property(), value);
    }
    pub fn show_selection_handles(&self) -> bool {
        self.get_value(Self::show_selection_handles_property())
    }
    pub fn set_show_selection_handles(&self, value: bool) {
        self.set_value(Self::show_selection_handles_property(), value);
    }
    pub fn show_hud(&self) -> bool {
        self.get_value(Self::show_hud_property())
    }
    pub fn set_show_hud(&self, value: bool) {
        self.set_value(Self::show_hud_property(), value);
    }
    pub fn preload_margin(&self) -> f64 {
        self.get_value(Self::preload_margin_property())
    }
    pub fn set_preload_margin(&self, value: f64) {
        self.set_value(Self::preload_margin_property(), value);
    }

    // ---- Policy & Configuration ----

    pub fn input_policy(&self) -> CanvasInputPolicy {
        self.input_policy.get()
    }

    pub fn set_input_policy(&self, policy: CanvasInputPolicy) {
        self.input_policy.set(policy);
        self.controller.borrow_mut().camera.allow_rotation = policy.allow_rotation;
    }

    pub fn set_grid_config(&self, config: GridConfig) {
        self.syncing_properties.set(true);
        self.set_grid_style(config.style);
        self.set_grid_spacing(config.base_spacing);
        self.set_grid_render_mode(config.render_mode);
        self.set_show_origin_axes(config.show_origin_axes);
        self.syncing_properties.set(false);
        self.controller.borrow_mut().grid = config;
        self.invalidate_all_layers();
    }

    pub fn set_lod_policy(&self, policy: LodPolicy) {
        self.syncing_properties.set(true);
        self.set_preload_margin(policy.preload_margin_px);
        self.syncing_properties.set(false);
        {
            let mut ctrl = self.controller.borrow_mut();
            ctrl.lod_policy = policy;
            ctrl.mark_plan_dirty();
        }
        self.reconcile_virtualization(true);
        self.invalidate_all_layers();
    }

    pub fn set_snap_config(&self, config: SnapConfig) {
        self.syncing_properties.set(true);
        self.set_snap_to_grid(config.snap_to_grid);
        self.set_snap_to_objects(config.snap_to_objects);
        self.syncing_properties.set(false);
        self.controller.borrow_mut().snap = config;
    }

    pub fn set_selection_modifier_scheme(&self, scheme: SelectionModifierScheme) {
        self.controller.borrow_mut().modifier_scheme = scheme;
    }

    // ---- Visual Factory & Custom Render Hooks ----

    pub fn set_visual_factory(&self, factory: Option<Rc<dyn ISpatialVisualFactory>>) {
        if let Some(host) = self.world_host.borrow().as_ref() {
            let old = self.visual_factory.borrow().clone();
            self.visual_pool
                .borrow_mut()
                .clear(host, old.as_deref());
        }
        *self.visual_factory.borrow_mut() = factory;
        self.reconcile_virtualization(true);
        self.invalidate_all_layers();
    }

    pub fn set_visual_builder<F>(&self, f: F)
    where
        F: Fn(SpatialId, crate::lod::LodLevel) -> Option<Ref<Control>> + 'static,
    {
        self.set_visual_factory(Some(Rc::new(FnSpatialVisualFactory::new(f))));
    }

    pub fn set_background_batch_hook(&self, hook: Option<BackgroundBatchHook>) {
        *self.background_batch_hook.borrow_mut() = hook;
        self.invalidate_visual();
    }

    pub fn set_world_render_hook(&self, hook: Option<WorldRenderHook>) {
        *self.world_render_hook.borrow_mut() = hook;
        self.invalidate_visual();
    }

    pub fn set_overlay_render_hook(&self, hook: Option<OverlayRenderHook>) {
        *self.overlay_render_hook.borrow_mut() = hook;
        self.invalidate_overlay();
    }

    // ---- Item Management ----

    pub fn insert_item(&self, item: SpatialItem) {
        self.controller.borrow_mut().insert_item(item);
        self.reconcile_virtualization(false);
        self.invalidate_all_layers();
    }

    pub fn bulk_load_items(&self, items: impl IntoIterator<Item = SpatialItem>) {
        self.controller.borrow_mut().bulk_load_items(items);
        self.reconcile_virtualization(true);
        self.invalidate_all_layers();
    }

    pub fn remove_item(&self, id: SpatialId) -> Option<SpatialItem> {
        let removed = self.controller.borrow_mut().remove_item(id);
        if removed.is_some() {
            self.reconcile_virtualization(true);
            self.invalidate_all_layers();
        }
        removed
    }

    pub fn set_item_bounds(&self, id: SpatialId, bounds: WorldRect) -> bool {
        if self.controller.borrow_mut().set_item_bounds(id, bounds) {
            self.reconcile_virtualization(false);
            self.invalidate_all_layers();
            true
        } else {
            false
        }
    }

    pub fn pin_item(&self, id: SpatialId) {
        self.controller.borrow_mut().pin_item(id);
        self.reconcile_virtualization(true);
    }

    pub fn unpin_item(&self, id: SpatialId) {
        self.controller.borrow_mut().unpin_item(id);
        self.reconcile_virtualization(true);
    }

    /// Returns the currently mounted FerroUI visual for `id`, if materialized.
    pub fn mounted_visual(&self, id: SpatialId) -> Option<Ref<Control>> {
        self.visual_pool.borrow().visual_of(id)
    }

    /// Returns the latest virtualization & culling telemetry counters.
    pub fn culling_stats(&self) -> CullingStats {
        let mut stats = self.controller.borrow().stats();
        stats.recycled_pool_count = self.visual_pool.borrow().recycled_count();
        stats
    }

    /// Forces a virtualization & visual-pool reconciliation pass and returns pool statistics.
    pub fn reconcile_virtualization(&self, force: bool) -> VisualPoolReconcileStats {
        let Some(host) = self.world_host.borrow().clone() else {
            return VisualPoolReconcileStats::default();
        };
        let mut pool = self.visual_pool.borrow_mut();
        let factory = self.visual_factory.borrow().clone();
        let plan_snapshot: VirtualizationPlan = {
            let mut ctrl = self.controller.borrow_mut();
            ctrl.update_virtualization_plan(pool.mounted_ids(), force)
                .clone()
        };
        let stats = pool.reconcile(&host, &plan_snapshot, factory.as_deref());
        // If mounts were paced by `max_mounts_per_frame`, keep the frame loop alive until drained.
        if plan_snapshot.stats.deferred_mount_count > 0 {
            drop(pool);
            self.controller.borrow_mut().mark_plan_dirty();
            self.ensure_physics_timer();
        }
        stats
    }

    // ---- Camera Navigation API ----

    pub fn camera(&self) -> SpatialCamera {
        self.controller.borrow().camera
    }

    pub fn world_to_screen(&self, world: WorldPoint) -> ScreenPoint {
        let ctrl = self.controller.borrow();
        ctrl.camera.world_to_screen(world, ctrl.viewport)
    }

    pub fn screen_to_world(&self, screen: ScreenPoint) -> WorldPoint {
        let ctrl = self.controller.borrow();
        ctrl.camera.screen_to_world(screen, ctrl.viewport)
    }

    pub fn pan_by_screen(&self, dx: f64, dy: f64) {
        self.controller.borrow_mut().pan_by_screen(dx, dy);
        self.after_camera_mutated(true);
    }

    pub fn zoom_by_factor_at(&self, factor: f64, anchor: ScreenPoint) {
        {
            let mut ctrl = self.controller.borrow_mut();
            let viewport = ctrl.viewport;
            let SpatialCanvasController {
                camera, physics, ..
            } = &mut *ctrl;
            physics.zoom_by_factor_smooth(camera, factor, anchor, viewport);
            ctrl.mark_camera_changed();
        }
        self.after_camera_mutated(true);
        if self.controller.borrow().physics.is_active() {
            self.ensure_physics_timer();
        }
    }

    pub fn rotate_about(&self, delta_radians: f64, anchor: ScreenPoint) {
        {
            let mut ctrl = self.controller.borrow_mut();
            let viewport = ctrl.viewport;
            ctrl.camera.rotate_about(delta_radians, anchor, viewport);
            ctrl.mark_camera_changed();
        }
        self.after_camera_mutated(true);
    }

    pub fn fly_to(&self, target: CameraPose) {
        {
            let mut ctrl = self.controller.borrow_mut();
            let SpatialCanvasController {
                camera, physics, ..
            } = &mut *ctrl;
            physics.fly_to(camera, target);
            ctrl.mark_camera_changed();
        }
        self.after_camera_mutated(true);
        if self.controller.borrow().physics.is_active() {
            self.ensure_physics_timer();
        }
    }

    pub fn fit_all(&self) {
        self.controller.borrow_mut().fit_all(48.0, Some(2.0));
        self.after_camera_mutated(true);
        if self.controller.borrow().physics.is_active() {
            self.ensure_physics_timer();
        }
    }

    pub fn fit_selection(&self) {
        self.controller.borrow_mut().fit_selection(48.0, Some(2.0));
        self.after_camera_mutated(true);
        if self.controller.borrow().physics.is_active() {
            self.ensure_physics_timer();
        }
    }

    pub fn reset_zoom(&self) {
        self.controller.borrow_mut().reset_zoom();
        self.after_camera_mutated(true);
        if self.controller.borrow().physics.is_active() {
            self.ensure_physics_timer();
        }
    }

    pub fn reset_view(&self) {
        self.fly_to(CameraPose::default());
    }

    // ---- Selection & Alignment API ----

    pub fn selected_ids(&self) -> Vec<SpatialId> {
        self.controller.borrow().selection.to_vec()
    }

    pub fn select_all(&self) -> bool {
        let changed = {
            let mut ctrl = self.controller.borrow_mut();
            let SpatialCanvasController {
                index, selection, ..
            } = &mut *ctrl;
            selection.select_all(index)
        };
        if changed {
            self.notify_selection_changed();
            self.invalidate_all_layers();
        }
        changed
    }

    pub fn clear_selection(&self) -> bool {
        let changed = self.controller.borrow_mut().selection.clear();
        if changed {
            self.notify_selection_changed();
            self.invalidate_all_layers();
        }
        changed
    }

    pub fn align_selection(&self, mode: SpatialAlignMode) -> Vec<ItemMoveRecord> {
        let records = self.controller.borrow_mut().align_selection(mode);
        if !records.is_empty() {
            self.reconcile_virtualization(true);
            self.notify_drag_committed(&records);
            self.invalidate_all_layers();
        }
        records
    }

    pub fn nudge_selection(&self, delta: WorldVec) -> Vec<ItemMoveRecord> {
        let records = self.controller.borrow_mut().nudge_selection(delta);
        if !records.is_empty() {
            self.reconcile_virtualization(true);
            self.notify_drag_committed(&records);
            self.invalidate_all_layers();
        }
        records
    }

    // ---- Event Subscriptions ----

    pub fn on_camera_changed(&self, cb: CameraChangedCallback) {
        self.camera_listeners.borrow_mut().push(cb);
    }

    pub fn on_selection_changed(&self, cb: SelectionChangedCallback) {
        self.selection_listeners.borrow_mut().push(cb);
    }

    pub fn on_items_moved(&self, cb: ItemsMovedCallback) {
        self.items_moved_listeners.borrow_mut().push(cb);
    }

    pub fn on_items_drag_committed(&self, cb: ItemsMovedCallback) {
        self.drag_committed_listeners.borrow_mut().push(cb);
    }

    pub fn on_item_activated(&self, cb: ItemActivatedCallback) {
        self.item_activated_listeners.borrow_mut().push(cb);
    }

    pub fn on_context_menu_requested(&self, cb: ContextMenuCallback) {
        self.context_menu_listeners.borrow_mut().push(cb);
    }

    pub(crate) fn register_minimap_invalidator(&self, cb: Rc<dyn Fn()>) {
        self.minimap_invalidators.borrow_mut().push(cb);
    }

    /// Cancels any active pan, marquee, or item-drag gesture and restores pre-gesture state.
    pub fn cancel_interaction(&self) -> bool {
        let gesture = std::mem::replace(&mut *this_gesture(self), CanvasGesture::Idle);
        self.release_pointer_capture();
        match gesture {
            CanvasGesture::Idle => false,
            CanvasGesture::Panning { start_center, .. } => {
                {
                    let mut ctrl = self.controller.borrow_mut();
                    ctrl.physics.stop();
                    ctrl.camera.center = start_center;
                    ctrl.mark_camera_changed();
                }
                self.after_camera_mutated(true);
                true
            }
            CanvasGesture::Marquee { .. } => {
                if self.controller.borrow_mut().cancel_marquee() {
                    self.notify_selection_changed();
                }
                self.invalidate_all_layers();
                true
            }
            CanvasGesture::ItemDrag { .. } => {
                if self.controller.borrow_mut().cancel_item_drag() {
                    self.reconcile_virtualization(true);
                    self.invalidate_all_layers();
                }
                true
            }
        }
    }

    // ---- Internal Helpers ----

    pub(crate) fn handle_pinch(&self, scale: f64, origin: Point, angle_delta_deg: f64) {
        let policy = self.input_policy.get();
        if !policy.allow_zoom && !policy.allow_rotation {
            return;
        }
        self.stop_physics_timer();
        let anchor = ScreenPoint::from_ferro_point(origin);
        let start_zoom = match self.pinch_start_zoom.get() {
            Some(z) => z,
            None => {
                let z = self.controller.borrow().camera.zoom;
                self.pinch_start_zoom.set(Some(z));
                z
            }
        };
        {
            let mut ctrl = self.controller.borrow_mut();
            ctrl.physics.stop();
            let viewport = ctrl.viewport;
            if policy.allow_zoom && scale.is_finite() && scale > 0.0 {
                ctrl.camera.zoom_at(start_zoom * scale, anchor, viewport);
            }
            if policy.allow_rotation && angle_delta_deg.is_finite() && angle_delta_deg != 0.0 {
                ctrl.camera
                    .rotate_about(angle_delta_deg.to_radians(), anchor, viewport);
            }
            ctrl.mark_camera_changed();
        }
        self.after_camera_mutated(true);
    }

    pub(crate) fn resolved_palette(&self) -> SpatialThemePalette {
        let is_dark = self
            .get_value(ThemeVariant::actual_theme_variant_property())
            .or_else(|| Application::current().and_then(|app| app.actual_theme_variant()))
            .map(|v| v == ThemeVariant::dark());
        resolve_theme_palette(is_dark)
    }

    fn detect_dpi_scale(&self) -> f64 {
        TopLevel::get_top_level(Some(self))
            .map(|tl| tl.render_scaling())
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(1.0)
    }

    fn now_secs() -> f64 {
        Dispatcher::ui_thread().now() as f64 * 0.001
    }

    fn capture_pointer(&self, pointer: &Rc<dyn IPointer>) {
        let input: Ref<InputElement> = self.to_ref().upcast();
        pointer.capture(Some(&input));
        *self.captured_pointer.borrow_mut() = Some(pointer.clone());
    }

    fn release_pointer_capture(&self) {
        if let Some(pointer) = self.captured_pointer.borrow_mut().take() {
            pointer.capture(None);
        }
    }

    fn sync_world_transform(&self) {
        let matrix = {
            let ctrl = self.controller.borrow();
            ctrl.camera
                .world_to_screen_matrix(ctrl.viewport)
                .to_ferro_matrix()
        };
        if let Some(tf) = self.world_transform.borrow().as_ref() {
            tf.set_matrix(matrix);
        }
    }

    pub(crate) fn after_camera_mutated(&self, sync_props: bool) {
        let pose = self.controller.borrow().camera.pose();
        if sync_props {
            self.syncing_properties.set(true);
            self.set_center_x(pose.center.x);
            self.set_center_y(pose.center.y);
            self.set_zoom(pose.zoom);
            self.set_rotation(pose.rotation.to_degrees());
            self.syncing_properties.set(false);
        }
        self.sync_world_transform();
        self.reconcile_virtualization(false);
        self.invalidate_all_layers();
        let listeners = self.camera_listeners.borrow().clone();
        for cb in listeners {
            cb(pose);
        }
    }

    pub(crate) fn invalidate_all_layers(&self) {
        self.invalidate_visual();
        self.invalidate_overlay();
        self.notify_minimaps();
    }

    fn invalidate_overlay(&self) {
        if let Some(overlay) = self.overlay.borrow().as_ref() {
            overlay.invalidate_visual();
        }
    }

    fn notify_minimaps(&self) {
        let list = self.minimap_invalidators.borrow().clone();
        for cb in list {
            cb();
        }
    }

    fn notify_selection_changed(&self) {
        let selected = self.selected_ids();
        let listeners = self.selection_listeners.borrow().clone();
        for cb in listeners {
            cb(&selected);
        }
    }

    fn notify_items_moved(&self, moves: &[ItemMoveRecord]) {
        let listeners = self.items_moved_listeners.borrow().clone();
        for cb in listeners {
            cb(moves);
        }
    }

    fn notify_drag_committed(&self, moves: &[ItemMoveRecord]) {
        let listeners = self.drag_committed_listeners.borrow().clone();
        for cb in listeners {
            cb(moves);
        }
    }

    fn notify_item_activated(&self, id: SpatialId) {
        let listeners = self.item_activated_listeners.borrow().clone();
        for cb in listeners {
            cb(id);
        }
    }

    fn notify_context_menu(&self, screen: ScreenPoint, world: WorldPoint, hit: Option<SpatialId>) {
        let listeners = self.context_menu_listeners.borrow().clone();
        for cb in listeners {
            cb(screen, world, hit);
        }
    }

    fn ensure_physics_timer(&self) {
        if self.physics_timer.borrow().is_some() {
            return;
        }
        self.last_physics_ms.set(Some(Dispatcher::ui_thread().now() as f64));
        let weak = self.to_ref().downgrade();
        let timer = DispatcherTimer::with_callback(
            Duration::from_millis(16),
            DispatcherPriority::RENDER,
            move |timer| {
                let Some(this) = weak.upgrade() else {
                    timer.stop();
                    return;
                };
                let now_ms = Dispatcher::ui_thread().now() as f64;
                let dt_secs = this
                    .last_physics_ms
                    .replace(Some(now_ms))
                    .map_or(1.0 / 60.0, |prev| ((now_ms - prev) * 0.001).clamp(0.001, 0.05));
                let step = this.controller.borrow_mut().step_physics(dt_secs);
                if step.changed {
                    this.after_camera_mutated(true);
                }
                let deferred = this.controller.borrow().stats().deferred_mount_count > 0;
                if deferred {
                    this.reconcile_virtualization(true);
                    this.invalidate_all_layers();
                }
                if !step.is_active && !deferred {
                    timer.stop();
                    this.physics_timer.borrow_mut().take();
                    this.last_physics_ms.set(None);
                }
            },
        );
        timer.start();
        *self.physics_timer.borrow_mut() = Some(timer);
    }

    fn stop_physics_timer(&self) {
        if let Some(timer) = self.physics_timer.borrow_mut().take() {
            timer.stop();
        }
        self.last_physics_ms.set(None);
    }
}

#[inline]
fn this_gesture(canvas: &SpatialCanvas) -> std::cell::RefMut<'_, CanvasGesture> {
    canvas.gesture.borrow_mut()
}
