//! Dedicated custom-rendered visual editors:
//! - `StaggerGraphControl` & `StaggerEditorPanel` (horizontal bar distribution visualizer)
//! - `RandomGraphControl` & `RandomEditorPanel` (seeded vertical bar distribution visualizer)
//! - `ScrollTriggerMapControl` & `ScrollEditorPanel` (interactive viewport/target threshold map)
//! - `TransformGizmoOverlay` (on-canvas 2D/3D move/scale/rotate/pivot manipulator)
//! - `MotionStatsHud` (compact live FPS + active compositor tweens HUD)

use crate::session::{GizmoMode, GizmoPose, GizmoSpace};
use crate::theme::{
    brush, circle_rect, formatted_text, formatted_text_bold, pen, studio_button, studio_heading,
    studio_input, studio_label, ACCENT_ACTIVE, ACCENT_BLUE, ACCENT_CYAN, ACCENT_DIRTY,
    ACCENT_GREEN, ACCENT_PLAYHEAD, ACCENT_SPRING, ACCENT_VIOLET, BG_CHROME, BG_PANEL,
    BORDER_HAIRLINE, BORDER_STRONG, TEXT_MUTED, TEXT_SECONDARY,
};
use ferroui_base::input::{
    IPointer, InputElement, InputElementImpl, InputElementImplExt, PointerCaptureLostEventArgs,
    PointerEventArgs, PointerPressedEventArgs, PointerReleasedEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutableImpl, Orientation, VerticalAlignment};
use ferroui_base::media::{BoxShadows, DrawingContext};
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, CornerRadius, FerroObjectImpl,
    Point, Rect, Ref, StyledElementImpl, Thickness, VisualImpl,
};
use ferroui_controls::{Border, ColumnDefinitions, Control, ControlImpl, Grid, StackPanel};
use ferroui_motion::{
    RandomSpec, ScrollAxis, ScrollSyncMode, ScrollTrigger, StaggerOrigin, StaggerRange, StaggerSpec,
};
use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// 1. Stagger Distribution Graph & Panel
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct StaggerGraphControl {
    base: Control,
    spec: RefCell<StaggerSpec>,
    sample_count: Cell<usize>,
}

ferro_class!(StaggerGraphControl: Control);
ferro_class_info!(StaggerGraphControl {
    new: StaggerGraphControl::new
});
ferro_impl_classes!(
    StaggerGraphControl: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InputElementImpl,
    InteractiveImpl,
    ControlImpl
);

impl StaggerGraphControl {
    pub fn new() -> Ref<Self> {
        let this = instantiate(Self {
            base: Control::construct(),
            spec: RefCell::new(StaggerSpec::range(0.0, 700.0)),
            sample_count: Cell::new(12),
        });
        this.set_width(240.0);
        this.set_height(156.0);
        this
    }

    pub fn set_spec(&self, spec: StaggerSpec) {
        *self.spec.borrow_mut() = spec;
        self.invalidate_visual();
    }
}

impl VisualImpl for StaggerGraphControl {
    fn render(this: &Self, context: &mut DrawingContext) {
        let b = Rect::from_size(this.bounds().size());
        let bg = brush(BG_CHROME);
        let border = pen(BORDER_HAIRLINE, 1.0);
        context.draw_rectangle(Some(&bg), Some(&border), b.deflate(0.5), 5.0, 5.0, &BoxShadows::default());
        let clip = context.push_clip(b);

        let pad = 14.0;
        let plot = Rect::new(pad, pad, (b.width - pad * 2.0).max(10.0), (b.height - pad * 2.0).max(10.0));
        let grid_pen = pen(0xFF23_262D, 1.0);
        for i in 0..=6 {
            let f = i as f64 / 6.0;
            context.draw_line(&grid_pen, Point::new(plot.x + f * plot.width, plot.y), Point::new(plot.x + f * plot.width, plot.y + plot.height));
            context.draw_line(&grid_pen, Point::new(plot.x, plot.y + f * plot.height), Point::new(plot.x + plot.width, plot.y + f * plot.height));
        }

        let spec = this.spec.borrow().clone();
        let vals = spec.evaluate_all(this.sample_count.get());
        let min_v = vals.iter().copied().fold(0.0_f64, f64::min);
        let max_v = vals.iter().copied().fold(1.0_f64, f64::max);
        let span = (max_v - min_v).max(1e-6);

        let row_h = plot.height / vals.len().max(1) as f64;
        let bar_brush = brush(0xFFD6_DCE8);
        let accent_dot = brush(ACCENT_ACTIVE);
        for (i, &val) in vals.iter().enumerate() {
            let norm = ((val - min_v) / span).clamp(0.02, 1.0);
            let y = plot.y + i as f64 * row_h + row_h * 0.28;
            let bar_w = norm * plot.width;
            let rect = Rect::new(plot.x, y, bar_w.max(3.0), (row_h * 0.42).max(2.0));
            context.draw_rectangle(Some(&bar_brush), None, rect, 2.0, 2.0, &BoxShadows::default());
            context.draw_ellipse(
                Some(&accent_dot),
                None,
                circle_rect(Point::new(plot.x + bar_w, y + rect.height * 0.5), 2.5),
            );
        }
        context.pop(clip);
    }
}

/// Complete reusable Stagger Visual Editor panel.
pub struct StaggerEditorPanel {
    root: Ref<Border>,
    graph: Ref<StaggerGraphControl>,
    spec: RefCell<StaggerSpec>,
    on_change: RefCell<Option<Rc<dyn Fn(StaggerSpec)>>>,
}

impl StaggerEditorPanel {
    pub fn new(initial: StaggerSpec) -> Rc<Self> {
        let root = Border::new();
        root.set_background(Some(brush(BG_PANEL)));
        root.set_border_brush(Some(brush(BORDER_STRONG)));
        root.set_border_thickness(Thickness::uniform(1.0));
        root.set_corner_radius(CornerRadius::uniform(8.0));
        root.set_padding(Thickness::uniform(10.0));
        root.set_width(268.0);

        let stack = StackPanel::new();
        stack.set_spacing(7.0);
        stack.children().add(studio_heading("Stagger").upcast::<Control>());

        let graph = StaggerGraphControl::new();
        graph.set_spec(initial.clone());
        stack.children().add(graph.clone().upcast::<Control>());

        let panel = Rc::new(Self {
            root: root.clone(),
            graph,
            spec: RefCell::new(initial.clone()),
            on_change: RefCell::new(None),
        });

        // Origin quick-select row
        let from_row = StackPanel::new();
        from_row.set_orientation(Orientation::Horizontal);
        from_row.set_spacing(4.0);
        for (lbl, origin) in [
            ("First", StaggerOrigin::First),
            ("Center", StaggerOrigin::Center),
            ("Last", StaggerOrigin::Last),
            ("Random", StaggerOrigin::Random),
        ] {
            let b = studio_button(lbl, initial.from == origin);
            b.set_font_size(10.0);
            b.set_padding(Thickness::symmetric(6.0, 2.0));
            let weak = Rc::downgrade(&panel);
            b.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    let mut next = this.spec.borrow().clone();
                    next.from = origin;
                    this.update(next);
                }
            });
            from_row.children().add(b.upcast::<Control>());
        }
        stack.children().add(from_row.upcast::<Control>());

        let range_text = match initial.value {
            StaggerRange::Step(s) => format!("{s:.0} ms step"),
            StaggerRange::Range(a, b) => format!("{a:.0} .. {b:.0} ms"),
        };
        add_kv(&stack, "value", &range_text);
        add_kv(&stack, "start", &format!("{:.0} ms", initial.start));
        add_kv(
            &stack,
            "grid",
            &initial
                .grid
                .map_or_else(|| "auto".into(), |[c, r]| format!("[{c}, {r}]")),
        );
        add_kv(&stack, "reversed", if initial.reversed { "true" } else { "false" });
        add_kv(&stack, "jitter", &format!("{:.1}", initial.jitter));

        root.set_child(Some(stack.upcast::<Control>()));
        panel
    }

    pub fn control(&self) -> Ref<Control> {
        self.root.clone().upcast::<Control>()
    }

    pub fn on_change(&self, cb: impl Fn(StaggerSpec) + 'static) {
        *self.on_change.borrow_mut() = Some(Rc::new(cb));
    }

    fn update(&self, spec: StaggerSpec) {
        *self.spec.borrow_mut() = spec.clone();
        self.graph.set_spec(spec.clone());
        if let Some(cb) = self.on_change.borrow().clone() {
            cb(spec);
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Seeded Random Distribution Graph & Panel
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct RandomGraphControl {
    base: Control,
    spec: RefCell<RandomSpec>,
}

ferro_class!(RandomGraphControl: Control);
ferro_class_info!(RandomGraphControl {
    new: RandomGraphControl::new
});
ferro_impl_classes!(
    RandomGraphControl: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InputElementImpl,
    InteractiveImpl,
    ControlImpl
);

impl RandomGraphControl {
    pub fn new() -> Ref<Self> {
        let this = instantiate(Self {
            base: Control::construct(),
            spec: RefCell::new(RandomSpec::new(-80.0, 80.0).with_seed(Some(42))),
        });
        this.set_width(240.0);
        this.set_height(156.0);
        this
    }

    pub fn set_spec(&self, spec: RandomSpec) {
        *self.spec.borrow_mut() = spec;
        self.invalidate_visual();
    }
}

impl VisualImpl for RandomGraphControl {
    fn render(this: &Self, context: &mut DrawingContext) {
        let b = Rect::from_size(this.bounds().size());
        let bg = brush(BG_CHROME);
        let border = pen(BORDER_HAIRLINE, 1.0);
        context.draw_rectangle(Some(&bg), Some(&border), b.deflate(0.5), 5.0, 5.0, &BoxShadows::default());
        let clip = context.push_clip(b);

        let pad = 14.0;
        let plot = Rect::new(pad, pad, (b.width - pad * 2.0).max(10.0), (b.height - pad * 2.0).max(10.0));
        let grid_pen = pen(0xFF23_262D, 1.0);
        for i in 0..=6 {
            let f = i as f64 / 6.0;
            context.draw_line(&grid_pen, Point::new(plot.x + f * plot.width, plot.y), Point::new(plot.x + f * plot.width, plot.y + plot.height));
            context.draw_line(&grid_pen, Point::new(plot.x, plot.y + f * plot.height), Point::new(plot.x + plot.width, plot.y + f * plot.height));
        }

        let spec = *this.spec.borrow();
        let samples = spec.preview_samples(24);
        let lo = spec.min.min(spec.max);
        let hi = spec.min.max(spec.max);
        let span = (hi - lo).max(1e-6);
        let zero_norm = ((0.0 - lo) / span).clamp(0.0, 1.0);
        let zero_y = plot.y + (1.0 - zero_norm) * plot.height;
        let axis_pen = pen(0xFF4B_5262, 1.0);
        context.draw_line(&axis_pen, Point::new(plot.x, zero_y), Point::new(plot.x + plot.width, zero_y));

        let col_w = plot.width / samples.len().max(1) as f64;
        let bar_pos = brush(ACCENT_CYAN);
        let bar_neg = brush(ACCENT_VIOLET);
        for (i, &val) in samples.iter().enumerate() {
            let norm = ((val - lo) / span).clamp(0.0, 1.0);
            let y = plot.y + (1.0 - norm) * plot.height;
            let top = y.min(zero_y);
            let h = (y - zero_y).abs().max(2.0);
            let x = plot.x + i as f64 * col_w + col_w * 0.25;
            let bar_brush = if val >= 0.0 { &bar_pos } else { &bar_neg };
            context.draw_rectangle(
                Some(bar_brush),
                None,
                Rect::new(x, top, (col_w * 0.5).max(2.0), h),
                1.5,
                1.5,
                &BoxShadows::default(),
            );
        }
        context.pop(clip);
    }
}

/// Complete reusable Random Value Editor panel.
pub struct RandomEditorPanel {
    root: Ref<Border>,
    graph: Ref<RandomGraphControl>,
    spec: RefCell<RandomSpec>,
    on_change: RefCell<Option<Rc<dyn Fn(RandomSpec)>>>,
}

impl RandomEditorPanel {
    pub fn new(initial: RandomSpec) -> Rc<Self> {
        let root = Border::new();
        root.set_background(Some(brush(BG_PANEL)));
        root.set_border_brush(Some(brush(BORDER_STRONG)));
        root.set_border_thickness(Thickness::uniform(1.0));
        root.set_corner_radius(CornerRadius::uniform(8.0));
        root.set_padding(Thickness::uniform(10.0));
        root.set_width(268.0);

        let stack = StackPanel::new();
        stack.set_spacing(7.0);
        stack.children().add(studio_heading("Random").upcast::<Control>());

        let graph = RandomGraphControl::new();
        graph.set_spec(initial);
        stack.children().add(graph.clone().upcast::<Control>());

        let panel = Rc::new(Self {
            root: root.clone(),
            graph,
            spec: RefCell::new(initial),
            on_change: RefCell::new(None),
        });

        let reseed_row = StackPanel::new();
        reseed_row.set_orientation(Orientation::Horizontal);
        reseed_row.set_spacing(6.0);
        let reseed = studio_button("Reseed", false);
        reseed.set_font_size(10.0);
        let weak = Rc::downgrade(&panel);
        reseed.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let mut next = *this.spec.borrow();
                next.seed = Some(next.seed.unwrap_or(1).wrapping_add(17));
                *this.spec.borrow_mut() = next;
                this.graph.set_spec(next);
                if let Some(cb) = this.on_change.borrow().clone() {
                    cb(next);
                }
            }
        });
        reseed_row.children().add(reseed.upcast::<Control>());
        let per_lbl = studio_label(
            if initial.per_target {
                "Per target: ON"
            } else {
                "Per target: OFF"
            },
            10.0,
            TEXT_SECONDARY,
        );
        reseed_row.children().add(per_lbl.upcast::<Control>());
        stack.children().add(reseed_row.upcast::<Control>());

        add_kv(&stack, "min", &format!("{:.1}", initial.min));
        add_kv(&stack, "max", &format!("{:.1}", initial.max));
        add_kv(&stack, "decimals", &initial.decimals.to_string());
        add_kv(
            &stack,
            "seed",
            &initial
                .seed
                .map_or_else(|| "unseeded".into(), |s| s.to_string()),
        );

        root.set_child(Some(stack.upcast::<Control>()));
        panel
    }

    pub fn control(&self) -> Ref<Control> {
        self.root.clone().upcast::<Control>()
    }

    pub fn on_change(&self, cb: impl Fn(RandomSpec) + 'static) {
        *self.on_change.borrow_mut() = Some(Rc::new(cb));
    }
}

// ---------------------------------------------------------------------------
// 3. Interactive Scroll Trigger Threshold Map & Panel
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct ScrollTriggerMapControl {
    base: Control,
    trigger: RefCell<ScrollTrigger>,
}

ferro_class!(ScrollTriggerMapControl: Control);
ferro_class_info!(ScrollTriggerMapControl {
    new: ScrollTriggerMapControl::new
});
ferro_impl_classes!(
    ScrollTriggerMapControl: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InputElementImpl,
    InteractiveImpl,
    ControlImpl
);

impl ScrollTriggerMapControl {
    pub fn new() -> Ref<Self> {
        let this = instantiate(Self {
            base: Control::construct(),
            trigger: RefCell::new(ScrollTrigger::default()),
        });
        this.set_width(240.0);
        this.set_height(156.0);
        this
    }

    pub fn set_trigger(&self, trigger: ScrollTrigger) {
        *self.trigger.borrow_mut() = trigger;
        self.invalidate_visual();
    }
}

impl VisualImpl for ScrollTriggerMapControl {
    fn render(this: &Self, context: &mut DrawingContext) {
        let b = Rect::from_size(this.bounds().size());
        let bg = brush(BG_CHROME);
        let border = pen(BORDER_HAIRLINE, 1.0);
        context.draw_rectangle(Some(&bg), Some(&border), b.deflate(0.5), 5.0, 5.0, &BoxShadows::default());
        let clip = context.push_clip(b);

        let trigger = this.trigger.borrow().clone();
        // Viewport box (left) and Target box (right)
        let vp_rect = Rect::new(22.0, 22.0, 82.0, b.height - 44.0);
        let tgt_rect = Rect::new(136.0, 42.0, 82.0, b.height - 84.0);

        let vp_fill = brush(0xFF20_252D);
        let vp_pen = pen(ACCENT_BLUE, 1.2);
        context.draw_rectangle(Some(&vp_fill), Some(&vp_pen), vp_rect, 4.0, 4.0, &BoxShadows::default());
        context.draw_text(&formatted_text("Container", 9.5, ACCENT_BLUE), Point::new(vp_rect.x + 12.0, 6.0));

        let tgt_fill = brush(0xFF24_222F);
        let tgt_pen = pen(ACCENT_VIOLET, 1.2);
        context.draw_rectangle(Some(&tgt_fill), Some(&tgt_pen), tgt_rect, 4.0, 4.0, &BoxShadows::default());
        context.draw_text(&formatted_text("Target", 9.5, ACCENT_VIOLET), Point::new(tgt_rect.x + 22.0, 6.0));

        // Enter pair (green C -> T)
        let c_enter_y = vp_rect.y + trigger.enter.container.fraction * vp_rect.height;
        let t_enter_y = tgt_rect.y + trigger.enter.target.fraction * tgt_rect.height;
        let enter_pen = pen(ACCENT_GREEN, 1.6);
        let enter_fill = brush(ACCENT_GREEN);
        context.draw_line(
            &enter_pen,
            Point::new(vp_rect.x + vp_rect.width, c_enter_y),
            Point::new(tgt_rect.x, t_enter_y),
        );
        context.draw_ellipse(
            Some(&enter_fill),
            None,
            circle_rect(Point::new(vp_rect.x + vp_rect.width, c_enter_y), 7.5),
        );
        context.draw_ellipse(
            Some(&enter_fill),
            None,
            circle_rect(Point::new(tgt_rect.x, t_enter_y), 7.5),
        );
        context.draw_text(&formatted_text_bold("C", 9.0, 0xFF0E_1210), Point::new(vp_rect.x + vp_rect.width - 3.5, c_enter_y - 6.0));
        context.draw_text(&formatted_text_bold("T", 9.0, 0xFF0E_1210), Point::new(tgt_rect.x - 3.2, t_enter_y - 6.0));

        // Leave pair (red C -> T)
        let c_leave_y = vp_rect.y + trigger.leave.container.fraction * vp_rect.height;
        let t_leave_y = tgt_rect.y + trigger.leave.target.fraction * tgt_rect.height;
        let leave_pen = pen(ACCENT_PLAYHEAD, 1.6);
        let leave_fill = brush(ACCENT_PLAYHEAD);
        context.draw_line(
            &leave_pen,
            Point::new(vp_rect.x + vp_rect.width, c_leave_y),
            Point::new(tgt_rect.x, t_leave_y),
        );
        context.draw_ellipse(
            Some(&leave_fill),
            None,
            circle_rect(Point::new(vp_rect.x + vp_rect.width, c_leave_y), 7.5),
        );
        context.draw_ellipse(
            Some(&leave_fill),
            None,
            circle_rect(Point::new(tgt_rect.x, t_leave_y), 7.5),
        );
        context.draw_text(&formatted_text_bold("C", 9.0, 0xFF14_0D0D), Point::new(vp_rect.x + vp_rect.width - 3.5, c_leave_y - 6.0));
        context.draw_text(&formatted_text_bold("T", 9.0, 0xFF14_0D0D), Point::new(tgt_rect.x - 3.2, t_leave_y - 6.0));
        context.pop(clip);
    }
}

/// Complete reusable Scroll Trigger Editor panel.
pub struct ScrollEditorPanel {
    root: Ref<Border>,
    map: Ref<ScrollTriggerMapControl>,
    trigger: RefCell<ScrollTrigger>,
    on_change: RefCell<Option<Rc<dyn Fn(ScrollTrigger)>>>,
}

impl ScrollEditorPanel {
    pub fn new(initial: ScrollTrigger) -> Rc<Self> {
        let root = Border::new();
        root.set_background(Some(brush(BG_PANEL)));
        root.set_border_brush(Some(brush(BORDER_STRONG)));
        root.set_border_thickness(Thickness::uniform(1.0));
        root.set_corner_radius(CornerRadius::uniform(8.0));
        root.set_padding(Thickness::uniform(10.0));
        root.set_width(268.0);

        let stack = StackPanel::new();
        stack.set_spacing(7.0);
        stack.children().add(studio_heading("Scroll Trigger").upcast::<Control>());

        let map = ScrollTriggerMapControl::new();
        map.set_trigger(initial.clone());
        stack.children().add(map.clone().upcast::<Control>());

        let panel = Rc::new(Self {
            root: root.clone(),
            map,
            trigger: RefCell::new(initial.clone()),
            on_change: RefCell::new(None),
        });

        let axis_row = StackPanel::new();
        axis_row.set_orientation(Orientation::Horizontal);
        axis_row.set_spacing(6.0);
        axis_row.children().add(studio_label("axis", 10.5, TEXT_MUTED).upcast::<Control>());
        for (lbl, axis) in [("Y (Vertical)", ScrollAxis::Y), ("X (Horizontal)", ScrollAxis::X)] {
            let b = studio_button(lbl, initial.axis == axis);
            b.set_font_size(10.0);
            let weak = Rc::downgrade(&panel);
            b.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    let mut next = this.trigger.borrow().clone();
                    next.axis = axis;
                    *this.trigger.borrow_mut() = next.clone();
                    this.map.set_trigger(next.clone());
                    if let Some(cb) = this.on_change.borrow().clone() {
                        cb(next);
                    }
                }
            });
            axis_row.children().add(b.upcast::<Control>());
        }
        stack.children().add(axis_row.upcast::<Control>());

        let sync_label = match initial.sync {
            ScrollSyncMode::TriggerOnly => "trigger",
            ScrollSyncMode::Direct => "direct (1:1)",
            ScrollSyncMode::Smooth(_) => "smooth",
            ScrollSyncMode::Eased(_) => "eased",
        };
        add_kv(&stack, "container", &initial.container);
        add_kv(&stack, "target", &initial.target);
        add_kv(&stack, "sync", sync_label);
        add_kv(&stack, "repeat", if initial.repeat { "true" } else { "false" });

        root.set_child(Some(stack.upcast::<Control>()));
        panel
    }

    pub fn control(&self) -> Ref<Control> {
        self.root.clone().upcast::<Control>()
    }

    pub fn on_change(&self, cb: impl Fn(ScrollTrigger) + 'static) {
        *self.on_change.borrow_mut() = Some(Rc::new(cb));
    }
}

// ---------------------------------------------------------------------------
// 4. On-Canvas 2D/3D Transform & Pivot Gizmo Overlay
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum GizmoHandle {
    CenterMove,
    AxisX,
    AxisY,
    AxisZ,
    ScaleXY,
    RotateRing,
}

#[derive(Clone)]
struct GizmoDrag {
    pointer: Rc<dyn IPointer>,
    handle: GizmoHandle,
    start_pos: Point,
    start_pose: GizmoPose,
}

#[repr(C)]
pub struct TransformGizmoOverlay {
    base: Control,
    pose: Cell<GizmoPose>,
    mode: Cell<GizmoMode>,
    space: Cell<GizmoSpace>,
    active: Cell<bool>,
    drag: RefCell<Option<GizmoDrag>>,
    on_pose_change: RefCell<Option<Rc<dyn Fn(GizmoPose)>>>,
}

ferro_class!(TransformGizmoOverlay: Control);
ferro_class_info!(TransformGizmoOverlay {
    new: TransformGizmoOverlay::new
});
ferro_impl_classes!(
    TransformGizmoOverlay: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    ControlImpl
);

impl TransformGizmoOverlay {
    pub fn new() -> Ref<Self> {
        let this = instantiate(Self {
            base: Control::construct(),
            pose: Cell::new(GizmoPose::default()),
            mode: Cell::new(GizmoMode::Target),
            space: Cell::new(GizmoSpace::TwoD),
            active: Cell::new(true),
            drag: RefCell::new(None),
            on_pose_change: RefCell::new(None),
        });
        this.set_is_hit_test_visible(true);
        this
    }

    pub fn set_state(&self, pose: GizmoPose, mode: GizmoMode, space: GizmoSpace, active: bool) {
        self.pose.set(pose);
        self.mode.set(mode);
        self.space.set(space);
        self.active.set(active);
        self.invalidate_visual();
    }

    pub fn on_pose_change(&self, cb: impl Fn(GizmoPose) + 'static) {
        *self.on_pose_change.borrow_mut() = Some(Rc::new(cb));
    }

    fn gizmo_center(&self) -> Point {
        let b = self.bounds();
        let p = self.pose.get();
        Point::new(b.width * 0.5 + p.x, b.height * 0.5 + p.y)
    }

    fn clear_drag(&self) {
        if let Some(drag) = self.drag.borrow_mut().take() {
            if drag.pointer.captured().as_ref() == Some(&self.to_ref().upcast::<InputElement>()) {
                drag.pointer.capture(None);
            }
            self.invalidate_visual();
        }
    }
}

impl InputElementImpl for TransformGizmoOverlay {
    fn on_pointer_pressed(this: &Self, event: &PointerPressedEventArgs) {
        if !this.active.get() || !event.properties().is_left_button_pressed {
            return Self::parent_on_pointer_pressed(this, event);
        }
        let pos = event.get_position(Some(this));
        let c = this.gizmo_center();
        let x_tip = Point::new(c.x + 64.0, c.y);
        let y_tip = Point::new(c.x, c.y - 64.0);
        let scale_pt = Point::new(c.x + 46.0, c.y - 46.0);
        let z_tip = Point::new(c.x - 42.0, c.y + 34.0);
        let dist_center = Point::distance(pos, c);

        let handle = if Point::distance(pos, x_tip) <= 12.0 {
            Some(GizmoHandle::AxisX)
        } else if Point::distance(pos, y_tip) <= 12.0 {
            Some(GizmoHandle::AxisY)
        } else if this.space.get() == GizmoSpace::ThreeD && Point::distance(pos, z_tip) <= 12.0 {
            Some(GizmoHandle::AxisZ)
        } else if Point::distance(pos, scale_pt) <= 11.0 {
            Some(GizmoHandle::ScaleXY)
        } else if dist_center <= 12.0 {
            Some(GizmoHandle::CenterMove)
        } else if (dist_center - 52.0).abs() <= 8.0 {
            Some(GizmoHandle::RotateRing)
        } else {
            None
        };

        if let Some(handle) = handle {
            let ptr = event.pointer().clone();
            *this.drag.borrow_mut() = Some(GizmoDrag {
                pointer: ptr.clone(),
                handle,
                start_pos: pos,
                start_pose: this.pose.get(),
            });
            ptr.capture(Some(&this.to_ref().upcast::<InputElement>()));
            event.set_handled(true);
            this.invalidate_visual();
        }
        Self::parent_on_pointer_pressed(this, event);
    }

    fn on_pointer_moved(this: &Self, event: &PointerEventArgs) {
        let Some(drag) = this.drag.borrow().clone() else {
            return Self::parent_on_pointer_moved(this, event);
        };
        let pos = event.get_position(Some(this));
        let mods = event.key_modifiers();
        let snap = mods.contains(ferroui_base::input::KeyModifiers::META)
            || mods.contains(ferroui_base::input::KeyModifiers::CONTROL);
        let dx = pos.x - drag.start_pos.x;
        let dy = pos.y - drag.start_pos.y;
        let mut next = drag.start_pose;

        match drag.handle {
            GizmoHandle::CenterMove => {
                next.x += dx;
                next.y += dy;
            }
            GizmoHandle::AxisX => {
                next.x += dx;
            }
            GizmoHandle::AxisY => {
                next.y += dy;
            }
            GizmoHandle::AxisZ => {
                next.z += (dy - dx) * 0.5;
            }
            GizmoHandle::ScaleXY => {
                let factor = (1.0 + (dx - dy) * 0.008).clamp(0.1, 8.0);
                next.scale_x = (drag.start_pose.scale_x * factor).clamp(0.1, 8.0);
                next.scale_y = (drag.start_pose.scale_y * factor).clamp(0.1, 8.0);
            }
            GizmoHandle::RotateRing => {
                let c = this.gizmo_center();
                let a0 = (drag.start_pos.y - c.y).atan2(drag.start_pos.x - c.x);
                let a1 = (pos.y - c.y).atan2(pos.x - c.x);
                next.rotate_deg = drag.start_pose.rotate_deg + (a1 - a0) * 180.0 / PI;
            }
        }
        if snap {
            next.x = (next.x / 10.0).round() * 10.0;
            next.y = (next.y / 10.0).round() * 10.0;
            next.scale_x = (next.scale_x * 10.0).round() / 10.0;
            next.scale_y = (next.scale_y * 10.0).round() / 10.0;
            next.rotate_deg = (next.rotate_deg / 15.0).round() * 15.0;
        }
        this.pose.set(next);
        if let Some(cb) = this.on_pose_change.borrow().clone() {
            cb(next);
        }
        this.invalidate_visual();
        event.set_handled(true);
        Self::parent_on_pointer_moved(this, event);
    }

    fn on_pointer_released(this: &Self, event: &PointerReleasedEventArgs) {
        if this.drag.borrow().is_some() {
            this.clear_drag();
            event.set_handled(true);
        }
        Self::parent_on_pointer_released(this, event);
    }

    fn on_pointer_capture_lost(this: &Self, event: &PointerCaptureLostEventArgs) {
        this.clear_drag();
        Self::parent_on_pointer_capture_lost(this, event);
    }
}

impl VisualImpl for TransformGizmoOverlay {
    fn render(this: &Self, context: &mut DrawingContext) {
        if !this.active.get() {
            return;
        }
        let c = this.gizmo_center();
        let mode = this.mode.get();
        let space = this.space.get();

        // Outer rotation ring
        let ring_pen = pen(0xBB60_A5FA, 1.8);
        context.draw_ellipse(None, Some(&ring_pen), circle_rect(c, 52.0));

        // X Axis (red/coral arrow)
        let x_tip = Point::new(c.x + 64.0, c.y);
        let x_pen = pen(ACCENT_PLAYHEAD, 2.2);
        let x_fill = brush(ACCENT_PLAYHEAD);
        context.draw_line(&x_pen, c, x_tip);
        context.draw_ellipse(Some(&x_fill), None, circle_rect(x_tip, 5.0));
        context.draw_text(&formatted_text_bold("X", 9.5, ACCENT_PLAYHEAD), Point::new(x_tip.x + 7.0, x_tip.y - 6.0));

        // Y Axis (green arrow)
        let y_tip = Point::new(c.x, c.y - 64.0);
        let y_pen = pen(ACCENT_ACTIVE, 2.2);
        let y_fill = brush(ACCENT_ACTIVE);
        context.draw_line(&y_pen, c, y_tip);
        context.draw_ellipse(Some(&y_fill), None, circle_rect(y_tip, 5.0));
        context.draw_text(&formatted_text_bold("Y", 9.5, ACCENT_ACTIVE), Point::new(y_tip.x - 4.0, y_tip.y - 17.0));

        // Z Axis when 3D space active
        if space == GizmoSpace::ThreeD {
            let z_tip = Point::new(c.x - 42.0, c.y + 34.0);
            let z_pen = pen(ACCENT_BLUE, 2.2);
            let z_fill = brush(ACCENT_BLUE);
            context.draw_line(&z_pen, c, z_tip);
            context.draw_ellipse(Some(&z_fill), None, circle_rect(z_tip, 5.0));
            context.draw_text(&formatted_text_bold("Z", 9.5, ACCENT_BLUE), Point::new(z_tip.x - 14.0, z_tip.y + 4.0));
        }

        // Uniform scale square handle
        let scale_pt = Point::new(c.x + 46.0, c.y - 46.0);
        let scale_pen = pen(ACCENT_SPRING, 1.4);
        context.draw_line(&scale_pen, c, scale_pt);
        let scale_fill = brush(ACCENT_SPRING);
        context.draw_rectangle(
            Some(&scale_fill),
            Some(&pen(0xFF14_161A, 1.0)),
            Rect::new(scale_pt.x - 4.5, scale_pt.y - 4.5, 9.0, 9.0),
            1.5,
            1.5,
            &BoxShadows::default(),
        );

        // Center Target / Pivot ring
        let center_fill = brush(if mode == GizmoMode::Pivot { ACCENT_DIRTY } else { 0xFFE8_EAEE });
        let center_stroke = pen(0xFF12_1418, 1.5);
        context.draw_ellipse(Some(&center_fill), Some(&center_stroke), circle_rect(c, 6.5));
        if mode == GizmoMode::Pivot {
            let cross = pen(0xFF12_1418, 1.2);
            context.draw_line(&cross, Point::new(c.x - 4.0, c.y), Point::new(c.x + 4.0, c.y));
            context.draw_line(&cross, Point::new(c.x, c.y - 4.0), Point::new(c.x, c.y + 4.0));
        }
    }
}

// ---------------------------------------------------------------------------
// 5. Live Motion Stats HUD
// ---------------------------------------------------------------------------

pub struct MotionStatsHud {
    root: Ref<Border>,
    fps_label: Ref<ferroui_controls::TextBlock>,
    tweens_label: Ref<ferroui_controls::TextBlock>,
}

impl MotionStatsHud {
    pub fn new() -> Rc<Self> {
        let root = Border::new();
        root.set_background(Some(brush(0xDE16_171A)));
        root.set_border_brush(Some(brush(BORDER_STRONG)));
        root.set_border_thickness(Thickness::uniform(1.0));
        root.set_corner_radius(CornerRadius::uniform(6.0));
        root.set_padding(Thickness::symmetric(10.0, 5.0));

        let row = StackPanel::new();
        row.set_orientation(Orientation::Horizontal);
        row.set_spacing(12.0);
        let fps_label = studio_label("60 fps", 10.5, ACCENT_ACTIVE);
        fps_label.set_font_family(ferroui_base::media::FontFamily::from("monospace"));
        let tweens_label = studio_label("0 twn", 10.5, ACCENT_CYAN);
        tweens_label.set_font_family(ferroui_base::media::FontFamily::from("monospace"));
        row.children().add(fps_label.clone().upcast::<Control>());
        row.children().add(tweens_label.clone().upcast::<Control>());
        root.set_child(Some(row.upcast::<Control>()));

        Rc::new(Self {
            root,
            fps_label,
            tweens_label,
        })
    }

    pub fn control(&self) -> Ref<Control> {
        self.root.clone().upcast::<Control>()
    }

    pub fn update(&self, fps: f64, active_tweens: usize) {
        self.fps_label.set_text(Some(&format!("{fps:.0} fps")));
        self.tweens_label.set_text(Some(&format!("{active_tweens} twn")));
    }
}

fn add_kv(parent: &StackPanel, key: &str, value: &str) {
    let row = Grid::new();
    row.set_column_definitions(ColumnDefinitions::parse("84,*").unwrap());
    let lbl = studio_label(key, 10.5, TEXT_MUTED);
    lbl.set_vertical_alignment(VerticalAlignment::Center);
    row.children().add(lbl.upcast::<Control>());
    let input = studio_input(value, None);
    Grid::set_column(&input, 1);
    row.children().add(input.upcast::<Control>());
    parent.children().add(row.upcast::<Control>());
}
