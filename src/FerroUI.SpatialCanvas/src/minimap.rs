//! Interactive ProGPU-batched [`SpatialMinimap`] navigation control.
//!
//! Renders an aspect-preserving overview of all items in a bound [`SpatialCanvas`],
//! highlights the active selection and live viewport frustum (including rotated cameras),
//! and supports click-to-jump, drag-to-pan, wheel zoom, and `Escape` rollback.

use crate::batch_render::SpatialBatchBuilder;
use crate::canvas_control::SpatialCanvas;
use crate::controller::MinimapProjection;
use crate::geometry::{ColorRgba, ScreenPoint, ScreenRect, WorldPoint};
use crate::grid::SpatialThemePalette;
use ferroui_base::input::{
    IPointer, InputElement, InputElementImpl, Key, KeyEventArgs, MouseButton,
    PointerCaptureLostEventArgs, PointerEventArgs, PointerPressedEventArgs,
    PointerReleasedEventArgs, PointerWheelEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{BoxShadows, DrawingContext, IBrush, IPen};
use ferroui_base::rendering::scene_graph::ICustomDrawOperation;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect,
    Ref, StyledElementImpl, VisualImpl, WeakRef,
};
use ferroui_controls::{Control, ControlImpl};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

struct MinimapBrushes {
    background: Rc<dyn IBrush>,
    border: Rc<dyn IPen>,
    viewport_fill: Rc<dyn IBrush>,
    viewport_border: Rc<dyn IPen>,
}

impl MinimapBrushes {
    fn from_palette(p: SpatialThemePalette) -> Self {
        Self {
            background: Rc::new(ImmutableSolidColorBrush::from_uint32(p.minimap_bg.to_argb())),
            border: Rc::new(ImmutablePen::from_uint32(p.minimap_border.to_argb(), 1.0)),
            viewport_fill: Rc::new(ImmutableSolidColorBrush::from_uint32(
                p.selection_accent.with_alpha(26).to_argb(),
            )),
            viewport_border: Rc::new(ImmutablePen::from_uint32(
                p.selection_accent.to_argb(),
                1.4,
            )),
        }
    }
}

struct MinimapDrag {
    pointer_id: i32,
    original_center: WorldPoint,
    pointer: Rc<dyn IPointer>,
}

/// Interactive overview minimap bound to a [`SpatialCanvas`].
#[repr(C)]
pub struct SpatialMinimap {
    base: Control,
    canvas: RefCell<Option<WeakRef<SpatialCanvas>>>,
    drag: RefCell<Option<MinimapDrag>>,
    brushes: RefCell<Option<(SpatialThemePalette, MinimapBrushes)>>,
}

ferro_class!(SpatialMinimap: Control);
ferro_class_info!(SpatialMinimap {
    new: SpatialMinimap::new
});
ferro_impl_classes!(
    SpatialMinimap: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    ControlImpl
);

#[cfg(feature = "view")]
impl ferroui_view::ViewClass for SpatialMinimap {
    fn create() -> Ref<Self> {
        Self::new()
    }
}

impl SpatialMinimap {
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            canvas: RefCell::new(None),
            drag: RefCell::new(None),
            brushes: RefCell::new(None),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_clip_to_bounds(true);
        this.set_focusable(true);
        this
    }

    /// Binds this minimap to `canvas` so camera and item edits stay synchronized automatically.
    pub fn bind(&self, canvas: &Ref<SpatialCanvas>) {
        *self.canvas.borrow_mut() = Some(canvas.downgrade());
        let weak_map = self.to_ref().downgrade();
        canvas.register_minimap_invalidator(Rc::new(move || {
            if let Some(map) = weak_map.upgrade() {
                map.invalidate_visual();
            }
        }));
        self.invalidate_visual();
    }

    fn map_rect(&self) -> ScreenRect {
        let b = self.bounds();
        ScreenRect::new(
            4.0,
            4.0,
            (b.width - 8.0).max(1.0),
            (b.height - 8.0).max(1.0),
        )
    }

    fn jump_to(&self, canvas: &Ref<SpatialCanvas>, point: Point) {
        let map_rect = self.map_rect();
        let moved = canvas
            .controller()
            .borrow_mut()
            .jump_from_minimap(ScreenPoint::from_ferro_point(point), map_rect);
        if moved {
            canvas.after_camera_mutated(true);
        }
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for SpatialMinimap {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        if e.handled() || !e.properties().is_left_button_pressed {
            return;
        }
        let Some(canvas) = this.canvas.borrow().as_ref().and_then(WeakRef::upgrade) else {
            return;
        };
        this.focus();
        let start_center = canvas.camera().center;
        let input: Ref<InputElement> = this.to_ref().upcast();
        e.pointer().capture(Some(&input));
        *this.drag.borrow_mut() = Some(MinimapDrag {
            pointer_id: e.pointer().id(),
            original_center: start_center,
            pointer: e.pointer().clone(),
        });
        this.jump_to(&canvas, e.get_position(Some(this)));
        e.set_handled(true);
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        let active = this
            .drag
            .borrow()
            .as_ref()
            .is_some_and(|d| d.pointer_id == e.pointer().id());
        if !active {
            return;
        }
        let canvas = this.canvas.borrow().as_ref().and_then(WeakRef::upgrade);
        if let Some(canvas) = canvas {
            this.jump_to(&canvas, e.get_position(Some(this)));
            e.set_handled(true);
        }
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        if e.initial_press_mouse_button() != MouseButton::Left
            || !this
                .drag
                .borrow()
                .as_ref()
                .is_some_and(|d| d.pointer_id == e.pointer().id())
        {
            return;
        }
        this.drag.borrow_mut().take();
        e.pointer().capture(None);
        let canvas = this.canvas.borrow().as_ref().and_then(WeakRef::upgrade);
        if let Some(canvas) = canvas {
            canvas.focus();
        }
        e.set_handled(true);
    }

    fn on_pointer_capture_lost(this: &Self, _e: &PointerCaptureLostEventArgs) {
        let taken = this.drag.borrow_mut().take();
        if let Some(drag) = taken {
            let canvas = this.canvas.borrow().as_ref().and_then(WeakRef::upgrade);
            if let Some(canvas) = canvas {
                {
                    let controller = canvas.controller();
                    let mut ctrl = controller.borrow_mut();
                    ctrl.camera.center = drag.original_center;
                    ctrl.mark_camera_changed();
                }
                canvas.after_camera_mutated(true);
            }
        }
    }

    fn on_pointer_wheel_changed(this: &Self, e: &PointerWheelEventArgs) {
        if e.handled() {
            return;
        }
        let canvas = this.canvas.borrow().as_ref().and_then(WeakRef::upgrade);
        if let Some(canvas) = canvas {
            let anchor = canvas.controller().borrow().viewport.center();
            let factor = 1.12_f64.powf(e.delta().y.clamp(-20.0, 20.0));
            canvas.zoom_by_factor_at(factor, anchor);
            e.set_handled(true);
        }
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        if e.handled() {
            return;
        }
        if e.key == Key::Escape {
            let taken = this.drag.borrow_mut().take();
            if let Some(drag) = taken {
                drag.pointer.capture(None);
                let canvas = this.canvas.borrow().as_ref().and_then(WeakRef::upgrade);
                if let Some(canvas) = canvas {
                    {
                        let controller = canvas.controller();
                        let mut ctrl = controller.borrow_mut();
                        ctrl.camera.center = drag.original_center;
                        ctrl.mark_camera_changed();
                    }
                    canvas.after_camera_mutated(true);
                    canvas.focus();
                }
                e.set_handled(true);
            }
        }
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for SpatialMinimap {
    #[optimize(speed)]
    fn render(this: &Self, dc: &mut DrawingContext) {
        let bounds = this.bounds();
        if bounds.width < 12.0 || bounds.height < 12.0 {
            return;
        }
        let Some(canvas) = this.canvas.borrow().as_ref().and_then(WeakRef::upgrade) else {
            return;
        };
        let palette = canvas.resolved_palette();
        let mut cache = this.brushes.borrow_mut();
        if cache.as_ref().is_none_or(|(prev, _)| *prev != palette) {
            *cache = Some((palette, MinimapBrushes::from_palette(palette)));
        }
        let brushes = &cache.as_ref().unwrap().1;
        let frame = Rect::new(1.0, 1.0, bounds.width - 2.0, bounds.height - 2.0);
        dc.draw_rectangle(
            Some(&brushes.background),
            Some(&brushes.border),
            frame,
            7.0,
            7.0,
            &BoxShadows::default(),
        );

        let clip = dc.push_clip(frame);
        let mut dc = dc.scope(clip);

        let map_rect = this.map_rect();
        let controller = canvas.controller();
        let ctrl = controller.borrow();
        let Some(proj) = ctrl.minimap_projection(map_rect) else {
            return;
        };

        // Batch all minimap item blips into a single ProGPU `UiPrimitiveBatch::Quads` draw op.
        // Cap stride cleanly for 100k+ item scenes so minimap paint stays sub-millisecond.
        let total = ctrl.index.len();
        let stride = (total / 4096).max(1);
        let mut batch = SpatialBatchBuilder::with_capacity(total.min(4096), 0);
        for (idx, item) in ctrl.index.iter().enumerate() {
            let selected = ctrl.selection.contains(item.id);
            if !selected && idx % stride != 0 {
                continue;
            }
            if !item.is_visible() || !ctrl.index.is_layer_visible(item.layer) {
                continue;
            }
            let r = proj.world_rect_to_map(item.bounds);
            let color: ColorRgba = if selected {
                palette.selection_accent
            } else if item.proxy_style.fill.a > 0 {
                item.proxy_style.fill
            } else {
                palette.minimap_item
            };
            batch.push_screen_rect(
                r.x as f32,
                r.y as f32,
                r.width as f32,
                r.height as f32,
                color,
                1.0,
            );
        }
        let op = batch.finish(frame);
        if !op.is_empty() {
            let custom: Arc<dyn ICustomDrawOperation> = Arc::new(op);
            dc.custom(&custom);
        }

        // Draw live viewport frustum indicator.
        draw_viewport_frustum(&mut dc, &ctrl.camera, ctrl.viewport, &proj, brushes);
    }
}

fn draw_viewport_frustum(
    dc: &mut DrawingContext,
    camera: &crate::camera::SpatialCamera,
    viewport: crate::geometry::ScreenSize,
    proj: &MinimapProjection,
    brushes: &MinimapBrushes,
) {
    if viewport.is_empty() {
        return;
    }
    if camera.is_axis_aligned() {
        let vis = camera.visible_world_bounds(viewport);
        let r = proj.world_rect_to_map(vis);
        let clamped = Rect::new(
            r.x,
            r.y,
            r.width.max(6.0),
            r.height.max(6.0),
        );
        dc.draw_rectangle(
            Some(&brushes.viewport_fill),
            Some(&brushes.viewport_border),
            clamped,
            2.0,
            2.0,
            &BoxShadows::default(),
        );
    } else {
        let corners = [
            ScreenPoint::new(0.0, 0.0),
            ScreenPoint::new(viewport.width, 0.0),
            ScreenPoint::new(viewport.width, viewport.height),
            ScreenPoint::new(0.0, viewport.height),
        ]
        .map(|s| proj.world_to_map(camera.screen_to_world(s, viewport)).to_ferro_point());
        for i in 0..4 {
            dc.draw_line(&brushes.viewport_border, corners[i], corners[(i + 1) % 4]);
        }
    }
}
