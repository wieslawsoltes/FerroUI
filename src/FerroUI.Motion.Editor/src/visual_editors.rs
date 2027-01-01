//! Dedicated custom-rendered visual editors:
//! - `StaggerGraphControl` & `StaggerEditorPanel` (horizontal bar distribution visualizer)
//! - `RandomGraphControl` & `RandomEditorPanel` (seeded vertical bar distribution visualizer)
//! - `ScrollTriggerMapControl` & `ScrollEditorPanel` (interactive draggable viewport/target threshold map)
//! - `TransformGizmoOverlay` (on-canvas 2D/3D move/scale/rotate/pivot manipulator with live pose HUD)
//! - `MotionStatsHud` (compact live FPS + active compositor tweens HUD)

use crate::session::{GizmoMode, GizmoPose, GizmoSpace};
use crate::theme::{
    bind_commit_input, brush, circle_rect, formatted_text, formatted_text_bold, pen, studio_button,
    studio_heading, studio_icon_button, studio_input, studio_label, ACCENT_ACTIVE, ACCENT_BLUE,
    ACCENT_CYAN, ACCENT_DIRTY, ACCENT_GREEN, ACCENT_PLAYHEAD, ACCENT_SPRING, ACCENT_VIOLET,
    BG_CHROME, BG_PANEL, BORDER_HAIRLINE, BORDER_STRONG, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use ferroui_base::input::{
    IPointer, InputElement, InputElementImpl, InputElementImplExt, KeyModifiers,
    PointerCaptureLostEventArgs, PointerEventArgs, PointerPressedEventArgs,
    PointerReleasedEventArgs,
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
    MotionEase, RandomSpec, ScrollAxis, ScrollSyncMode, ScrollTrigger, StaggerAxis, StaggerOrigin,
    StaggerRange, StaggerSpec,
};
use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::rc::Rc;

type CloseCallback = Rc<dyn Fn()>;
type ChangeCallback<T> = Rc<dyn Fn(T)>;

// ---------------------------------------------------------------------------
// 1. Stagger Distribution Graph & Interactive Panel
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct StaggerGraphControl {
    base: Control,
    spec: RefCell<StaggerSpec>,
    cached_values: RefCell<Vec<f64>>,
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
        let initial = StaggerSpec::range(0.0, 700.0);
        let vals = initial.evaluate_all(12);
        let this = instantiate!(Self {
            base: Control::construct(),
            spec: RefCell::new(initial),
            cached_values: RefCell::new(vals),
            sample_count: Cell::new(12),
        });
        this.set_width(248.0);
        this.set_height(152.0);
        this
    }

    pub fn set_spec(&self, spec: StaggerSpec) {
        let count = spec.grid.map_or(12, |[c, r]| (c * r).clamp(4, 24));
        self.sample_count.set(count);
        *self.cached_values.borrow_mut() = spec.evaluate_all(count);
        *self.spec.borrow_mut() = spec;
        self.invalidate_visual();
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for StaggerGraphControl {
    fn render(this: &Self, context: &mut DrawingContext) {
        let b = Rect::from_size(this.bounds().size());
        let bg = brush(BG_CHROME);
        let border = pen(BORDER_HAIRLINE, 1.0);
        context.draw_rectangle(
            Some(&bg),
            Some(&border),
            b.deflate(0.5),
            5.0,
            5.0,
            &BoxShadows::default(),
        );
        let clip = context.push_clip(b);

        let pad = 14.0;
        let plot = Rect::new(
            pad,
            pad,
            (b.width - pad * 2.0).max(10.0),
            (b.height - pad * 2.0).max(10.0),
        );
        let grid_pen = pen(0xFF23_262D, 1.0);
        for i in 0..=6 {
            let f = i as f64 / 6.0;
            context.draw_line(
                &grid_pen,
                Point::new(plot.x + f * plot.width, plot.y),
                Point::new(plot.x + f * plot.width, plot.y + plot.height),
            );
            context.draw_line(
                &grid_pen,
                Point::new(plot.x, plot.y + f * plot.height),
                Point::new(plot.x + plot.width, plot.y + f * plot.height),
            );
        }

        let vals = this.cached_values.borrow();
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

/// Complete reusable Stagger Visual Editor panel with live editable controls.
pub struct StaggerEditorPanel {
    root: Ref<Border>,
    graph: Ref<StaggerGraphControl>,
    controls_host: Ref<StackPanel>,
    spec: RefCell<StaggerSpec>,
    on_change: RefCell<Option<ChangeCallback<StaggerSpec>>>,
    on_close: RefCell<Option<CloseCallback>>,
}

impl StaggerEditorPanel {
    pub fn new(initial: StaggerSpec) -> Rc<Self> {
        let root = Border::new();
        root.set_background(Some(brush(BG_PANEL)));
        root.set_border_brush(Some(brush(BORDER_STRONG)));
        root.set_border_thickness(Thickness::uniform(1.0));
        root.set_corner_radius(CornerRadius::uniform(8.0));
        root.set_padding(Thickness::uniform(10.0));
        root.set_width(274.0);

        let stack = StackPanel::new();
        stack.set_spacing(7.0);

        let header = Grid::new();
        header.set_column_definitions(ColumnDefinitions::parse("*,Auto").unwrap());
        header
            .children()
            .add(studio_heading("Stagger").upcast::<Control>());
        let close_btn = make_close_btn();
        Grid::set_column(&close_btn, 1);
        header.children().add(close_btn.clone().upcast::<Control>());
        stack.children().add(header.upcast::<Control>());

        let graph = StaggerGraphControl::new();
        graph.set_spec(initial.clone());
        stack.children().add(graph.clone().upcast::<Control>());

        let controls_host = StackPanel::new();
        controls_host.set_spacing(6.0);
        stack.children().add(controls_host.clone().upcast::<Control>());

        root.set_child(Some(stack.upcast::<Control>()));

        let panel = Rc::new(Self {
            root,
            graph,
            controls_host,
            spec: RefCell::new(initial),
            on_change: RefCell::new(None),
            on_close: RefCell::new(None),
        });

        let weak = Rc::downgrade(&panel);
        close_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                if let Some(cb) = this.on_close.borrow().clone() {
                    cb();
                }
            }
        });

        panel.rebuild_controls();
        panel
    }

    pub fn control(&self) -> Ref<Control> {
        self.root.clone().upcast::<Control>()
    }

    pub fn on_change(&self, cb: impl Fn(StaggerSpec) + 'static) {
        *self.on_change.borrow_mut() = Some(Rc::new(cb));
    }

    pub fn on_close(&self, cb: impl Fn() + 'static) {
        *self.on_close.borrow_mut() = Some(Rc::new(cb));
    }

    fn update(self: &Rc<Self>, spec: StaggerSpec) {
        *self.spec.borrow_mut() = spec.clone();
        self.graph.set_spec(spec.clone());
        self.rebuild_controls();
        if let Some(cb) = self.on_change.borrow().clone() {
            cb(spec);
        }
    }

    fn rebuild_controls(self: &Rc<Self>) {
        self.controls_host.children().clear();
        let spec = self.spec.borrow().clone();

        // Origin selector
        let from_row = StackPanel::new();
        from_row.set_orientation(Orientation::Horizontal);
        from_row.set_spacing(4.0);
        for (lbl, origin) in [
            ("First", StaggerOrigin::First),
            ("Center", StaggerOrigin::Center),
            ("Last", StaggerOrigin::Last),
            ("Random", StaggerOrigin::Random),
        ] {
            let b = studio_button(lbl, spec.from == origin);
            b.set_font_size(9.5);
            b.set_padding(Thickness::symmetric(6.0, 2.0));
            let weak = Rc::downgrade(self);
            b.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    let mut next = this.spec.borrow().clone();
                    next.from = origin;
                    this.update(next);
                }
            });
            from_row.children().add(b.upcast::<Control>());
        }
        self.controls_host
            .children()
            .add(from_row.upcast::<Control>());

        // Mode toggle (Range vs Step) + Reversed toggle
        let mode_row = StackPanel::new();
        mode_row.set_orientation(Orientation::Horizontal);
        mode_row.set_spacing(4.0);
        let is_range = matches!(spec.value, StaggerRange::Range(_, _));
        for (lbl, want_range) in [("Range", true), ("Step", false)] {
            let b = studio_button(lbl, is_range == want_range);
            b.set_font_size(9.5);
            b.set_padding(Thickness::symmetric(6.0, 2.0));
            let weak = Rc::downgrade(self);
            b.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    let mut next = this.spec.borrow().clone();
                    next.value = if want_range {
                        StaggerRange::Range(0.0, 700.0)
                    } else {
                        StaggerRange::Step(75.0)
                    };
                    this.update(next);
                }
            });
            mode_row.children().add(b.upcast::<Control>());
        }
        let rev_btn = studio_button(
            if spec.reversed { "Reversed: ON" } else { "Reversed: OFF" },
            spec.reversed,
        );
        rev_btn.set_font_size(9.5);
        rev_btn.set_padding(Thickness::symmetric(6.0, 2.0));
        let weak = Rc::downgrade(self);
        rev_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let mut next = this.spec.borrow().clone();
                next.reversed = !next.reversed;
                this.update(next);
            }
        });
        mode_row.children().add(rev_btn.upcast::<Control>());
        self.controls_host
            .children()
            .add(mode_row.upcast::<Control>());

        // Editable value field
        let range_text = match spec.value {
            StaggerRange::Step(s) => format!("{s:.0}"),
            StaggerRange::Range(a, b) => format!("{a:.0} .. {b:.0}"),
        };
        let weak = Rc::downgrade(self);
        add_editable_kv(&self.controls_host, "value", &range_text, move |text| {
            if let Some(this) = weak.upgrade() {
                let mut next = this.spec.borrow().clone();
                if let Some((a, b)) = text.split_once("..") {
                    if let (Ok(lo), Ok(hi)) = (
                        a.trim().trim_end_matches("ms").trim().parse::<f64>(),
                        b.trim().trim_end_matches("ms").trim().parse::<f64>(),
                    ) {
                        next.value = StaggerRange::Range(lo, hi);
                        this.update(next);
                    }
                } else if let Ok(step) = text.trim().trim_end_matches("ms").trim().parse::<f64>() {
                    next.value = StaggerRange::Step(step);
                    this.update(next);
                }
            }
        });

        let weak = Rc::downgrade(self);
        add_editable_kv(
            &self.controls_host,
            "start",
            &format!("{:.0} ms", spec.start),
            move |text| {
                if let (Some(this), Ok(ms)) = (
                    weak.upgrade(),
                    text.trim().trim_end_matches("ms").trim().parse::<f64>(),
                ) {
                    let mut next = this.spec.borrow().clone();
                    next.start = ms.max(0.0);
                    this.update(next);
                }
            },
        );

        // Grid presets (`1D`, `3×3`, `4×3`) + Axis (`None`, `X`, `Y`)
        let grid_row = StackPanel::new();
        grid_row.set_orientation(Orientation::Horizontal);
        grid_row.set_spacing(4.0);
        grid_row
            .children()
            .add(studio_label("grid", 10.0, TEXT_MUTED).upcast::<Control>());
        for (lbl, g) in [("1D", None), ("3×3", Some([3, 3])), ("4×3", Some([4, 3]))] {
            let b = studio_button(lbl, spec.grid == g);
            b.set_font_size(9.5);
            b.set_padding(Thickness::symmetric(6.0, 2.0));
            let weak = Rc::downgrade(self);
            b.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    let mut next = this.spec.borrow().clone();
                    next.grid = g;
                    this.update(next);
                }
            });
            grid_row.children().add(b.upcast::<Control>());
        }
        for (lbl, ax) in [("X", Some(StaggerAxis::X)), ("Y", Some(StaggerAxis::Y))] {
            let b = studio_button(lbl, spec.axis == ax);
            b.set_font_size(9.5);
            b.set_padding(Thickness::symmetric(5.0, 2.0));
            let weak = Rc::downgrade(self);
            b.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    let mut next = this.spec.borrow().clone();
                    next.axis = if next.axis == ax { None } else { ax };
                    this.update(next);
                }
            });
            grid_row.children().add(b.upcast::<Control>());
        }
        self.controls_host
            .children()
            .add(grid_row.upcast::<Control>());

        let weak = Rc::downgrade(self);
        add_editable_kv(
            &self.controls_host,
            "jitter",
            &format!("{:.1}", spec.jitter),
            move |text| {
                if let (Some(this), Ok(j)) = (weak.upgrade(), text.trim().parse::<f64>()) {
                    let mut next = this.spec.borrow().clone();
                    next.jitter = j.clamp(0.0, 500.0);
                    this.update(next);
                }
            },
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Seeded Random Distribution Graph & Interactive Panel
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct RandomGraphControl {
    base: Control,
    spec: RefCell<RandomSpec>,
    cached_samples: RefCell<Vec<f64>>,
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
        let initial = RandomSpec::new(-80.0, 80.0).with_seed(Some(42));
        let samples = initial.preview_samples(24);
        let this = instantiate!(Self {
            base: Control::construct(),
            spec: RefCell::new(initial),
            cached_samples: RefCell::new(samples),
        });
        this.set_width(248.0);
        this.set_height(152.0);
        this
    }

    pub fn set_spec(&self, spec: RandomSpec) {
        *self.cached_samples.borrow_mut() = spec.preview_samples(24);
        *self.spec.borrow_mut() = spec;
        self.invalidate_visual();
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for RandomGraphControl {
    fn render(this: &Self, context: &mut DrawingContext) {
        let b = Rect::from_size(this.bounds().size());
        let bg = brush(BG_CHROME);
        let border = pen(BORDER_HAIRLINE, 1.0);
        context.draw_rectangle(
            Some(&bg),
            Some(&border),
            b.deflate(0.5),
            5.0,
            5.0,
            &BoxShadows::default(),
        );
        let clip = context.push_clip(b);

        let pad = 14.0;
        let plot = Rect::new(
            pad,
            pad,
            (b.width - pad * 2.0).max(10.0),
            (b.height - pad * 2.0).max(10.0),
        );
        let grid_pen = pen(0xFF23_262D, 1.0);
        for i in 0..=6 {
            let f = i as f64 / 6.0;
            context.draw_line(
                &grid_pen,
                Point::new(plot.x + f * plot.width, plot.y),
                Point::new(plot.x + f * plot.width, plot.y + plot.height),
            );
            context.draw_line(
                &grid_pen,
                Point::new(plot.x, plot.y + f * plot.height),
                Point::new(plot.x + plot.width, plot.y + f * plot.height),
            );
        }

        let spec = *this.spec.borrow();
        let samples = this.cached_samples.borrow();
        let lo = spec.min.min(spec.max);
        let hi = spec.min.max(spec.max);
        let span = (hi - lo).max(1e-6);
        let zero_norm = ((0.0 - lo) / span).clamp(0.0, 1.0);
        let zero_y = plot.y + (1.0 - zero_norm) * plot.height;
        let axis_pen = pen(0xFF4B_5262, 1.0);
        context.draw_line(
            &axis_pen,
            Point::new(plot.x, zero_y),
            Point::new(plot.x + plot.width, zero_y),
        );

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

/// Complete reusable Random Value Editor panel with live editable parameters.
pub struct RandomEditorPanel {
    root: Ref<Border>,
    graph: Ref<RandomGraphControl>,
    controls_host: Ref<StackPanel>,
    spec: RefCell<RandomSpec>,
    on_change: RefCell<Option<ChangeCallback<RandomSpec>>>,
    on_close: RefCell<Option<CloseCallback>>,
}

impl RandomEditorPanel {
    pub fn new(initial: RandomSpec) -> Rc<Self> {
        let root = Border::new();
        root.set_background(Some(brush(BG_PANEL)));
        root.set_border_brush(Some(brush(BORDER_STRONG)));
        root.set_border_thickness(Thickness::uniform(1.0));
        root.set_corner_radius(CornerRadius::uniform(8.0));
        root.set_padding(Thickness::uniform(10.0));
        root.set_width(274.0);

        let stack = StackPanel::new();
        stack.set_spacing(7.0);

        let header = Grid::new();
        header.set_column_definitions(ColumnDefinitions::parse("*,Auto").unwrap());
        header
            .children()
            .add(studio_heading("Random").upcast::<Control>());
        let close_btn = make_close_btn();
        Grid::set_column(&close_btn, 1);
        header.children().add(close_btn.clone().upcast::<Control>());
        stack.children().add(header.upcast::<Control>());

        let graph = RandomGraphControl::new();
        graph.set_spec(initial);
        stack.children().add(graph.clone().upcast::<Control>());

        let controls_host = StackPanel::new();
        controls_host.set_spacing(6.0);
        stack.children().add(controls_host.clone().upcast::<Control>());
        root.set_child(Some(stack.upcast::<Control>()));

        let panel = Rc::new(Self {
            root,
            graph,
            controls_host,
            spec: RefCell::new(initial),
            on_change: RefCell::new(None),
            on_close: RefCell::new(None),
        });

        let weak = Rc::downgrade(&panel);
        close_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                if let Some(cb) = this.on_close.borrow().clone() {
                    cb();
                }
            }
        });

        panel.rebuild_controls();
        panel
    }

    pub fn control(&self) -> Ref<Control> {
        self.root.clone().upcast::<Control>()
    }

    pub fn on_change(&self, cb: impl Fn(RandomSpec) + 'static) {
        *self.on_change.borrow_mut() = Some(Rc::new(cb));
    }

    pub fn on_close(&self, cb: impl Fn() + 'static) {
        *self.on_close.borrow_mut() = Some(Rc::new(cb));
    }

    fn update(self: &Rc<Self>, spec: RandomSpec) {
        *self.spec.borrow_mut() = spec;
        self.graph.set_spec(spec);
        self.rebuild_controls();
        if let Some(cb) = self.on_change.borrow().clone() {
            cb(spec);
        }
    }

    fn rebuild_controls(self: &Rc<Self>) {
        self.controls_host.children().clear();
        let spec = *self.spec.borrow();

        let action_row = StackPanel::new();
        action_row.set_orientation(Orientation::Horizontal);
        action_row.set_spacing(5.0);
        let reseed = studio_button("Reseed", false);
        reseed.set_font_size(9.5);
        let weak = Rc::downgrade(self);
        reseed.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let mut next = *this.spec.borrow();
                next.seed = Some(next.seed.unwrap_or(1).wrapping_add(17));
                this.update(next);
            }
        });
        action_row.children().add(reseed.upcast::<Control>());

        let per_btn = studio_button(
            if spec.per_target {
                "Per Target: ON"
            } else {
                "Per Target: OFF"
            },
            spec.per_target,
        );
        per_btn.set_font_size(9.5);
        let weak = Rc::downgrade(self);
        per_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let mut next = *this.spec.borrow();
                next.per_target = !next.per_target;
                this.update(next);
            }
        });
        action_row.children().add(per_btn.upcast::<Control>());
        self.controls_host
            .children()
            .add(action_row.upcast::<Control>());

        let weak = Rc::downgrade(self);
        add_editable_kv(&self.controls_host, "min", &format!("{:.1}", spec.min), move |text| {
            if let (Some(this), Ok(v)) = (weak.upgrade(), text.trim().parse::<f64>()) {
                let mut next = *this.spec.borrow();
                next.min = v;
                this.update(next);
            }
        });
        let weak = Rc::downgrade(self);
        add_editable_kv(&self.controls_host, "max", &format!("{:.1}", spec.max), move |text| {
            if let (Some(this), Ok(v)) = (weak.upgrade(), text.trim().parse::<f64>()) {
                let mut next = *this.spec.borrow();
                next.max = v;
                this.update(next);
            }
        });
        let weak = Rc::downgrade(self);
        add_editable_kv(
            &self.controls_host,
            "decimals",
            &spec.decimals.to_string(),
            move |text| {
                if let (Some(this), Ok(d)) = (weak.upgrade(), text.trim().parse::<u8>()) {
                    let mut next = *this.spec.borrow();
                    next.decimals = d.min(6);
                    this.update(next);
                }
            },
        );
        let weak = Rc::downgrade(self);
        add_editable_kv(
            &self.controls_host,
            "seed",
            &spec
                .seed
                .map_or_else(|| "unseeded".into(), |s| s.to_string()),
            move |text| {
                if let Some(this) = weak.upgrade() {
                    let mut next = *this.spec.borrow();
                    let t = text.trim();
                    if t.is_empty() || t.eq_ignore_ascii_case("unseeded") {
                        next.seed = None;
                        this.update(next);
                    } else if let Ok(s) = t.parse::<u64>() {
                        next.seed = Some(s);
                        this.update(next);
                    }
                }
            },
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Interactive Scroll Trigger Threshold Map & Panel (Draggable C/T Handles)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScrollHandle {
    EnterContainer,
    EnterTarget,
    LeaveContainer,
    LeaveTarget,
}

#[derive(Clone)]
struct ScrollHandleDrag {
    pointer: Rc<dyn IPointer>,
    handle: ScrollHandle,
}

#[repr(C)]
pub struct ScrollTriggerMapControl {
    base: Control,
    trigger: RefCell<ScrollTrigger>,
    drag: RefCell<Option<ScrollHandleDrag>>,
    on_change: RefCell<Option<ChangeCallback<ScrollTrigger>>>,
}

ferro_class!(ScrollTriggerMapControl: Control);
ferro_class_info!(ScrollTriggerMapControl {
    new: ScrollTriggerMapControl::new
});
ferro_impl_classes!(
    ScrollTriggerMapControl: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    ControlImpl
);

impl ScrollTriggerMapControl {
    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self {
            base: Control::construct(),
            trigger: RefCell::new(ScrollTrigger::default()),
            drag: RefCell::new(None),
            on_change: RefCell::new(None),
        });
        this.set_width(248.0);
        this.set_height(156.0);
        this.set_focusable(true);
        this
    }

    pub fn set_trigger(&self, trigger: ScrollTrigger) {
        *self.trigger.borrow_mut() = trigger;
        self.invalidate_visual();
    }

    pub fn on_change(&self, cb: impl Fn(ScrollTrigger) + 'static) {
        *self.on_change.borrow_mut() = Some(Rc::new(cb));
    }

    fn boxes(&self) -> (Rect, Rect) {
        let b = Rect::from_size(self.bounds().size());
        let vp = Rect::new(22.0, 22.0, 84.0, (b.height - 44.0).max(40.0));
        let tgt = Rect::new(142.0, 42.0, 84.0, (b.height - 84.0).max(40.0));
        (vp, tgt)
    }

    fn handle_positions(&self) -> [(ScrollHandle, Point); 4] {
        let (vp, tgt) = self.boxes();
        let tr = self.trigger.borrow();
        match tr.axis {
            ScrollAxis::Y => [
                (
                    ScrollHandle::EnterContainer,
                    Point::new(vp.x + vp.width, vp.y + tr.enter.container.fraction * vp.height),
                ),
                (
                    ScrollHandle::EnterTarget,
                    Point::new(tgt.x, tgt.y + tr.enter.target.fraction * tgt.height),
                ),
                (
                    ScrollHandle::LeaveContainer,
                    Point::new(vp.x + vp.width, vp.y + tr.leave.container.fraction * vp.height),
                ),
                (
                    ScrollHandle::LeaveTarget,
                    Point::new(tgt.x, tgt.y + tr.leave.target.fraction * tgt.height),
                ),
            ],
            ScrollAxis::X => [
                (
                    ScrollHandle::EnterContainer,
                    Point::new(vp.x + tr.enter.container.fraction * vp.width, vp.y + vp.height),
                ),
                (
                    ScrollHandle::EnterTarget,
                    Point::new(tgt.x + tr.enter.target.fraction * tgt.width, tgt.y),
                ),
                (
                    ScrollHandle::LeaveContainer,
                    Point::new(vp.x + tr.leave.container.fraction * vp.width, vp.y),
                ),
                (
                    ScrollHandle::LeaveTarget,
                    Point::new(tgt.x + tr.leave.target.fraction * tgt.width, tgt.y + tgt.height),
                ),
            ],
        }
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

#[ferroui_base::ferro_override]
impl InputElementImpl for ScrollTriggerMapControl {
    fn on_pointer_pressed(this: &Self, event: &PointerPressedEventArgs) {
        if !event.properties().is_left_button_pressed {
            return Self::parent_on_pointer_pressed(this, event);
        }
        let pos = event.get_position(Some(this));
        let handles = this.handle_positions();
        if let Some((handle, _)) = handles
            .into_iter()
            .min_by(|a, b| Point::distance(a.1, pos).total_cmp(&Point::distance(b.1, pos)))
            .filter(|(_, pt)| Point::distance(*pt, pos) <= 14.0)
        {
            let ptr = event.pointer().clone();
            *this.drag.borrow_mut() = Some(ScrollHandleDrag {
                pointer: ptr.clone(),
                handle,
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
        let (vp, tgt) = this.boxes();
        let updated = {
            let mut tr = this.trigger.borrow_mut();
            let axis = tr.axis;
            let calc = |rect: Rect| {
                let raw = match axis {
                    ScrollAxis::Y => (pos.y - rect.y) / rect.height.max(1.0),
                    ScrollAxis::X => (pos.x - rect.x) / rect.width.max(1.0),
                };
                ((raw.clamp(0.0, 1.0)) * 20.0).round() / 20.0
            };
            match drag.handle {
                ScrollHandle::EnterContainer => tr.enter.container.fraction = calc(vp),
                ScrollHandle::EnterTarget => tr.enter.target.fraction = calc(tgt),
                ScrollHandle::LeaveContainer => tr.leave.container.fraction = calc(vp),
                ScrollHandle::LeaveTarget => tr.leave.target.fraction = calc(tgt),
            }
            tr.clone()
        };
        if let Some(cb) = this.on_change.borrow().clone() {
            cb(updated);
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

#[ferroui_base::ferro_override]
impl VisualImpl for ScrollTriggerMapControl {
    fn render(this: &Self, context: &mut DrawingContext) {
        let b = Rect::from_size(this.bounds().size());
        let bg = brush(BG_CHROME);
        let border = pen(BORDER_HAIRLINE, 1.0);
        context.draw_rectangle(
            Some(&bg),
            Some(&border),
            b.deflate(0.5),
            5.0,
            5.0,
            &BoxShadows::default(),
        );
        let clip = context.push_clip(b);

        let (vp_rect, tgt_rect) = this.boxes();
        let vp_fill = brush(0xFF20_252D);
        let vp_pen = pen(ACCENT_BLUE, 1.2);
        context.draw_rectangle(
            Some(&vp_fill),
            Some(&vp_pen),
            vp_rect,
            4.0,
            4.0,
            &BoxShadows::default(),
        );
        context.draw_text(
            &formatted_text("Container", 9.5, ACCENT_BLUE),
            Point::new(vp_rect.x + 12.0, 6.0),
        );

        let tgt_fill = brush(0xFF24_222F);
        let tgt_pen = pen(ACCENT_VIOLET, 1.2);
        context.draw_rectangle(
            Some(&tgt_fill),
            Some(&tgt_pen),
            tgt_rect,
            4.0,
            4.0,
            &BoxShadows::default(),
        );
        context.draw_text(
            &formatted_text("Target", 9.5, ACCENT_VIOLET),
            Point::new(tgt_rect.x + 22.0, 6.0),
        );

        let handles = this.handle_positions();
        let (ec, et, lc, lt) = (handles[0].1, handles[1].1, handles[2].1, handles[3].1);

        // Enter pair (green C -> T)
        let enter_pen = pen(ACCENT_GREEN, 1.6);
        let enter_fill = brush(ACCENT_GREEN);
        context.draw_line(&enter_pen, ec, et);
        context.draw_ellipse(Some(&enter_fill), None, circle_rect(ec, 7.5));
        context.draw_ellipse(Some(&enter_fill), None, circle_rect(et, 7.5));
        context.draw_text(
            &formatted_text_bold("C", 9.0, 0xFF0E_1210),
            Point::new(ec.x - 3.5, ec.y - 6.0),
        );
        context.draw_text(
            &formatted_text_bold("T", 9.0, 0xFF0E_1210),
            Point::new(et.x - 3.2, et.y - 6.0),
        );

        // Leave pair (red C -> T)
        let leave_pen = pen(ACCENT_PLAYHEAD, 1.6);
        let leave_fill = brush(ACCENT_PLAYHEAD);
        context.draw_line(&leave_pen, lc, lt);
        context.draw_ellipse(Some(&leave_fill), None, circle_rect(lc, 7.5));
        context.draw_ellipse(Some(&leave_fill), None, circle_rect(lt, 7.5));
        context.draw_text(
            &formatted_text_bold("C", 9.0, 0xFF14_0D0D),
            Point::new(lc.x - 3.5, lc.y - 6.0),
        );
        context.draw_text(
            &formatted_text_bold("T", 9.0, 0xFF14_0D0D),
            Point::new(lt.x - 3.2, lt.y - 6.0),
        );

        // Threshold percentage readouts
        let tr = this.trigger.borrow();
        let readout = formatted_text(
            &format!(
                "enter {:.0}%→{:.0}%   leave {:.0}%→{:.0}%",
                tr.enter.container.fraction * 100.0,
                tr.enter.target.fraction * 100.0,
                tr.leave.container.fraction * 100.0,
                tr.leave.target.fraction * 100.0,
            ),
            8.5,
            TEXT_MUTED,
        );
        context.draw_text(&readout, Point::new(14.0, b.height - 15.0));
        context.pop(clip);
    }
}

/// Complete reusable Scroll Trigger Editor panel with draggable map & editable parameters.
pub struct ScrollEditorPanel {
    root: Ref<Border>,
    map: Ref<ScrollTriggerMapControl>,
    controls_host: Ref<StackPanel>,
    trigger: RefCell<ScrollTrigger>,
    on_change: RefCell<Option<ChangeCallback<ScrollTrigger>>>,
    on_close: RefCell<Option<CloseCallback>>,
}

impl ScrollEditorPanel {
    pub fn new(initial: ScrollTrigger) -> Rc<Self> {
        let root = Border::new();
        root.set_background(Some(brush(BG_PANEL)));
        root.set_border_brush(Some(brush(BORDER_STRONG)));
        root.set_border_thickness(Thickness::uniform(1.0));
        root.set_corner_radius(CornerRadius::uniform(8.0));
        root.set_padding(Thickness::uniform(10.0));
        root.set_width(274.0);

        let stack = StackPanel::new();
        stack.set_spacing(7.0);

        let header = Grid::new();
        header.set_column_definitions(ColumnDefinitions::parse("*,Auto").unwrap());
        header
            .children()
            .add(studio_heading("Scroll Trigger").upcast::<Control>());
        let close_btn = make_close_btn();
        Grid::set_column(&close_btn, 1);
        header.children().add(close_btn.clone().upcast::<Control>());
        stack.children().add(header.upcast::<Control>());

        let map = ScrollTriggerMapControl::new();
        map.set_trigger(initial.clone());
        stack.children().add(map.clone().upcast::<Control>());

        let controls_host = StackPanel::new();
        controls_host.set_spacing(6.0);
        stack.children().add(controls_host.clone().upcast::<Control>());
        root.set_child(Some(stack.upcast::<Control>()));

        let panel = Rc::new(Self {
            root,
            map,
            controls_host,
            trigger: RefCell::new(initial),
            on_change: RefCell::new(None),
            on_close: RefCell::new(None),
        });

        let weak = Rc::downgrade(&panel);
        close_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                if let Some(cb) = this.on_close.borrow().clone() {
                    cb();
                }
            }
        });

        let weak = Rc::downgrade(&panel);
        panel.map.on_change(move |updated| {
            if let Some(this) = weak.upgrade() {
                *this.trigger.borrow_mut() = updated.clone();
                if let Some(cb) = this.on_change.borrow().clone() {
                    cb(updated);
                }
            }
        });

        panel.rebuild_controls();
        panel
    }

    pub fn control(&self) -> Ref<Control> {
        self.root.clone().upcast::<Control>()
    }

    pub fn on_change(&self, cb: impl Fn(ScrollTrigger) + 'static) {
        *self.on_change.borrow_mut() = Some(Rc::new(cb));
    }

    pub fn on_close(&self, cb: impl Fn() + 'static) {
        *self.on_close.borrow_mut() = Some(Rc::new(cb));
    }

    fn update(self: &Rc<Self>, trigger: ScrollTrigger) {
        *self.trigger.borrow_mut() = trigger.clone();
        self.map.set_trigger(trigger.clone());
        self.rebuild_controls();
        if let Some(cb) = self.on_change.borrow().clone() {
            cb(trigger);
        }
    }

    fn rebuild_controls(self: &Rc<Self>) {
        self.controls_host.children().clear();
        let tr = self.trigger.borrow().clone();

        let axis_row = StackPanel::new();
        axis_row.set_orientation(Orientation::Horizontal);
        axis_row.set_spacing(5.0);
        axis_row
            .children()
            .add(studio_label("axis", 10.0, TEXT_MUTED).upcast::<Control>());
        for (lbl, axis) in [("Y (Vertical)", ScrollAxis::Y), ("X (Horizontal)", ScrollAxis::X)] {
            let b = studio_button(lbl, tr.axis == axis);
            b.set_font_size(9.5);
            let weak = Rc::downgrade(self);
            b.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    let mut next = this.trigger.borrow().clone();
                    next.axis = axis;
                    this.update(next);
                }
            });
            axis_row.children().add(b.upcast::<Control>());
        }
        self.controls_host
            .children()
            .add(axis_row.upcast::<Control>());

        // Sync mode pills
        let sync_row = StackPanel::new();
        sync_row.set_orientation(Orientation::Horizontal);
        sync_row.set_spacing(3.0);
        for (lbl, mode, active) in [
            ("Direct", ScrollSyncMode::Direct, matches!(tr.sync, ScrollSyncMode::Direct)),
            ("Smooth", ScrollSyncMode::Smooth(0.2), matches!(tr.sync, ScrollSyncMode::Smooth(_))),
            ("Eased", ScrollSyncMode::Eased(MotionEase::OutQuad()), matches!(tr.sync, ScrollSyncMode::Eased(_))),
            ("Trigger", ScrollSyncMode::TriggerOnly, matches!(tr.sync, ScrollSyncMode::TriggerOnly)),
        ] {
            let b = studio_button(lbl, active);
            b.set_font_size(9.5);
            b.set_padding(Thickness::symmetric(6.0, 2.0));
            let weak = Rc::downgrade(self);
            b.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    let mut next = this.trigger.borrow().clone();
                    next.sync = mode.clone();
                    this.update(next);
                }
            });
            sync_row.children().add(b.upcast::<Control>());
        }
        self.controls_host
            .children()
            .add(sync_row.upcast::<Control>());

        let weak = Rc::downgrade(self);
        add_editable_kv(&self.controls_host, "container", &tr.container, move |text| {
            if let Some(this) = weak.upgrade() {
                let mut next = this.trigger.borrow().clone();
                next.container = text.trim().to_owned();
                this.update(next);
            }
        });
        let weak = Rc::downgrade(self);
        add_editable_kv(&self.controls_host, "target", &tr.target, move |text| {
            if let Some(this) = weak.upgrade() {
                let mut next = this.trigger.borrow().clone();
                next.target = text.trim().to_owned();
                this.update(next);
            }
        });

        let flags_row = StackPanel::new();
        flags_row.set_orientation(Orientation::Horizontal);
        flags_row.set_spacing(5.0);
        let rep_btn = studio_button(
            if tr.repeat { "Repeat: ON" } else { "Repeat: OFF" },
            tr.repeat,
        );
        rep_btn.set_font_size(9.5);
        let weak = Rc::downgrade(self);
        rep_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let mut next = this.trigger.borrow().clone();
                next.repeat = !next.repeat;
                this.update(next);
            }
        });
        flags_row.children().add(rep_btn.upcast::<Control>());

        let dbg_btn = studio_button(
            if tr.debug { "Debug Markers: ON" } else { "Debug Markers: OFF" },
            tr.debug,
        );
        dbg_btn.set_font_size(9.5);
        let weak = Rc::downgrade(self);
        dbg_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let mut next = this.trigger.borrow().clone();
                next.debug = !next.debug;
                this.update(next);
            }
        });
        flags_row.children().add(dbg_btn.upcast::<Control>());
        self.controls_host
            .children()
            .add(flags_row.upcast::<Control>());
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
    PivotPoint,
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
    on_pose_change: RefCell<Option<ChangeCallback<GizmoPose>>>,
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
        let this = instantiate!(Self {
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
        let pivot_offset_x = (p.pivot_x - 0.5) * 180.0;
        let pivot_offset_y = (p.pivot_y - 0.5) * 100.0;
        Point::new(
            b.width * 0.5 + p.x + pivot_offset_x,
            b.height * 0.5 + p.y + pivot_offset_y,
        )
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

#[ferroui_base::ferro_override]
impl InputElementImpl for TransformGizmoOverlay {
    fn on_pointer_pressed(this: &Self, event: &PointerPressedEventArgs) {
        if !this.active.get() || !event.properties().is_left_button_pressed {
            return Self::parent_on_pointer_pressed(this, event);
        }
        let pos = event.get_position(Some(this));
        let c = this.gizmo_center();
        let dist_center = Point::distance(pos, c);

        let handle = if this.mode.get() == GizmoMode::Pivot {
            if dist_center <= 20.0 {
                Some(GizmoHandle::PivotPoint)
            } else {
                None
            }
        } else {
            let x_tip = Point::new(c.x + 64.0, c.y);
            let y_tip = Point::new(c.x, c.y - 64.0);
            let scale_pt = Point::new(c.x + 46.0, c.y - 46.0);
            let z_tip = Point::new(c.x - 42.0, c.y + 34.0);
            if Point::distance(pos, x_tip) <= 12.0 {
                Some(GizmoHandle::AxisX)
            } else if Point::distance(pos, y_tip) <= 12.0 {
                Some(GizmoHandle::AxisY)
            } else if this.space.get() == GizmoSpace::ThreeD && Point::distance(pos, z_tip) <= 12.0
            {
                Some(GizmoHandle::AxisZ)
            } else if Point::distance(pos, scale_pt) <= 11.0 {
                Some(GizmoHandle::ScaleXY)
            } else if dist_center <= 12.0 {
                Some(GizmoHandle::CenterMove)
            } else if (dist_center - 52.0).abs() <= 8.0 {
                Some(GizmoHandle::RotateRing)
            } else {
                None
            }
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
        let snap = mods.contains(KeyModifiers::META) || mods.contains(KeyModifiers::CONTROL);
        let shift = mods.contains(KeyModifiers::SHIFT);
        let alt = mods.contains(KeyModifiers::ALT);
        let dx = pos.x - drag.start_pos.x;
        let dy = pos.y - drag.start_pos.y;
        let mut next = drag.start_pose;

        match drag.handle {
            GizmoHandle::CenterMove => {
                if shift {
                    if dx.abs() >= dy.abs() {
                        next.x += dx;
                    } else {
                        next.y += dy;
                    }
                } else {
                    next.x += dx;
                    next.y += dy;
                }
            }
            GizmoHandle::AxisX => next.x += dx,
            GizmoHandle::AxisY => next.y += dy,
            GizmoHandle::AxisZ => next.z += (dy - dx) * 0.5,
            GizmoHandle::ScaleXY => {
                if alt {
                    next.scale_x = (drag.start_pose.scale_x * (1.0 + dx * 0.008)).clamp(0.1, 8.0);
                    next.scale_y = (drag.start_pose.scale_y * (1.0 - dy * 0.008)).clamp(0.1, 8.0);
                } else {
                    let factor = (1.0 + (dx - dy) * 0.008).clamp(0.1, 8.0);
                    next.scale_x = (drag.start_pose.scale_x * factor).clamp(0.1, 8.0);
                    next.scale_y = (drag.start_pose.scale_y * factor).clamp(0.1, 8.0);
                }
            }
            GizmoHandle::RotateRing => {
                let c = this.gizmo_center();
                let a0 = (drag.start_pos.y - c.y).atan2(drag.start_pos.x - c.x);
                let a1 = (pos.y - c.y).atan2(pos.x - c.x);
                let mut deg = drag.start_pose.rotate_deg + (a1 - a0) * 180.0 / PI;
                if shift {
                    deg = (deg / 45.0).round() * 45.0;
                }
                next.rotate_deg = deg;
            }
            GizmoHandle::PivotPoint => {
                next.pivot_x = (drag.start_pose.pivot_x + dx / 180.0).clamp(0.0, 1.0);
                next.pivot_y = (drag.start_pose.pivot_y + dy / 100.0).clamp(0.0, 1.0);
            }
        }
        if snap {
            next.x = (next.x / 10.0).round() * 10.0;
            next.y = (next.y / 10.0).round() * 10.0;
            next.z = (next.z / 10.0).round() * 10.0;
            next.scale_x = (next.scale_x * 10.0).round() / 10.0;
            next.scale_y = (next.scale_y * 10.0).round() / 10.0;
            next.rotate_deg = (next.rotate_deg / 15.0).round() * 15.0;
            next.pivot_x = (next.pivot_x * 4.0).round() / 4.0;
            next.pivot_y = (next.pivot_y * 4.0).round() / 4.0;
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

#[ferroui_base::ferro_override]
impl VisualImpl for TransformGizmoOverlay {
    fn render(this: &Self, context: &mut DrawingContext) {
        if !this.active.get() {
            return;
        }
        let b = Rect::from_size(this.bounds().size());
        let c = this.gizmo_center();
        let mode = this.mode.get();
        let space = this.space.get();
        let pose = this.pose.get();

        if mode == GizmoMode::Pivot {
            // Pivot crosshair & origin ring
            let pivot_pen = pen(ACCENT_DIRTY, 1.8);
            context.draw_ellipse(None, Some(&pivot_pen), circle_rect(c, 14.0));
            context.draw_line(&pivot_pen, Point::new(c.x - 24.0, c.y), Point::new(c.x + 24.0, c.y));
            context.draw_line(&pivot_pen, Point::new(c.x, c.y - 24.0), Point::new(c.x, c.y + 24.0));
            let center_fill = brush(ACCENT_DIRTY);
            context.draw_ellipse(Some(&center_fill), None, circle_rect(c, 4.0));
            context.draw_text(
                &formatted_text_bold(
                    &format!("PIVOT ({:.0}%, {:.0}%)", pose.pivot_x * 100.0, pose.pivot_y * 100.0),
                    9.5,
                    ACCENT_DIRTY,
                ),
                Point::new(c.x + 18.0, c.y - 14.0),
            );
        } else {
            // Outer rotation ring
            let ring_pen = pen(0xAA60_A5FA, 1.8);
            context.draw_ellipse(None, Some(&ring_pen), circle_rect(c, 52.0));

            // X Axis (coral arrow)
            let x_tip = Point::new(c.x + 64.0, c.y);
            let x_pen = pen(ACCENT_PLAYHEAD, 2.2);
            let x_fill = brush(ACCENT_PLAYHEAD);
            context.draw_line(&x_pen, c, x_tip);
            context.draw_ellipse(Some(&x_fill), None, circle_rect(x_tip, 5.0));
            context.draw_text(&formatted_text_bold("X", 9.5, ACCENT_PLAYHEAD), Point::new(x_tip.x + 8.0, x_tip.y - 6.0));

            // Y Axis (green arrow)
            let y_tip = Point::new(c.x, c.y - 64.0);
            let y_pen = pen(ACCENT_ACTIVE, 2.2);
            let y_fill = brush(ACCENT_ACTIVE);
            context.draw_line(&y_pen, c, y_tip);
            context.draw_ellipse(Some(&y_fill), None, circle_rect(y_tip, 5.0));
            context.draw_text(&formatted_text_bold("Y", 9.5, ACCENT_ACTIVE), Point::new(y_tip.x - 4.0, y_tip.y - 18.0));

            // Z Axis when 3D space is active
            if space == GizmoSpace::ThreeD {
                let z_tip = Point::new(c.x - 42.0, c.y + 34.0);
                let z_pen = pen(ACCENT_BLUE, 2.0);
                let z_fill = brush(ACCENT_BLUE);
                context.draw_line(&z_pen, c, z_tip);
                context.draw_ellipse(Some(&z_fill), None, circle_rect(z_tip, 4.5));
                context.draw_text(&formatted_text_bold("Z", 9.5, ACCENT_BLUE), Point::new(z_tip.x - 14.0, z_tip.y + 4.0));
            }

            // Diagonal scale handle
            let scale_pt = Point::new(c.x + 46.0, c.y - 46.0);
            let scale_pen = pen(ACCENT_SPRING, 1.6);
            let scale_fill = brush(ACCENT_SPRING);
            context.draw_line(&scale_pen, c, scale_pt);
            context.draw_rectangle(
                Some(&scale_fill),
                None,
                Rect::new(scale_pt.x - 4.0, scale_pt.y - 4.0, 8.0, 8.0),
                1.5,
                1.5,
                &BoxShadows::default(),
            );

            // Center handle
            let center_fill = brush(TEXT_PRIMARY);
            let center_stroke = pen(0xFF14_161A, 1.8);
            context.draw_ellipse(Some(&center_fill), Some(&center_stroke), circle_rect(c, 6.5));
        }

        // Bottom live pose HUD bar on the stage
        if b.width > 240.0 && b.height > 80.0 {
            let hud_text = format!(
                "{} {}  ·  x {:.1}  y {:.1}  rot {:.1}°  scale {:.2}  op {:.2}",
                if mode == GizmoMode::Pivot { "PIVOT" } else { "TARGET" },
                if space == GizmoSpace::ThreeD { "3D" } else { "2D" },
                pose.x,
                pose.y,
                pose.rotate_deg,
                pose.scale_x,
                pose.opacity,
            );
            let pill_w = 342.0_f64.min(b.width - 20.0);
            let pill = Rect::new((b.width - pill_w) * 0.5, b.height - 30.0, pill_w, 22.0);
            let pill_bg = brush(0xCC1A_1D23);
            let pill_border = pen(BORDER_HAIRLINE, 1.0);
            context.draw_rectangle(Some(&pill_bg), Some(&pill_border), pill, 5.0, 5.0, &BoxShadows::default());
            context.draw_text(
                &formatted_text(&hud_text, 9.5, TEXT_SECONDARY),
                Point::new(pill.x + 10.0, pill.y + 4.5),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 5. Compact Live Motion Stats HUD
// ---------------------------------------------------------------------------

pub struct MotionStatsHud {
    root: Ref<Border>,
    fps_label: Ref<ferroui_controls::TextBlock>,
    tweens_label: Ref<ferroui_controls::TextBlock>,
}

impl MotionStatsHud {
    pub fn new() -> Rc<Self> {
        let root = Border::new();
        root.set_background(Some(brush(0xDD1A_1C21)));
        root.set_border_brush(Some(brush(BORDER_STRONG)));
        root.set_border_thickness(Thickness::uniform(1.0));
        root.set_corner_radius(CornerRadius::uniform(5.0));
        root.set_padding(Thickness::symmetric(8.0, 4.0));

        let row = StackPanel::new();
        row.set_orientation(Orientation::Horizontal);
        row.set_spacing(10.0);
        let fps_label = studio_label("60 fps", 10.5, ACCENT_ACTIVE);
        let tweens_label = studio_label("0 twn", 10.5, ACCENT_CYAN);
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
        self.tweens_label
            .set_text(Some(&format!("{active_tweens} twn")));
    }
}

fn make_close_btn() -> Ref<ferroui_controls::Button> {
    let b = studio_icon_button("×", false);
    b.set_width(22.0);
    b.set_height(22.0);
    b.set_min_width(22.0);
    b.set_min_height(22.0);
    b.set_padding(Thickness::uniform(0.0));
    b
}

fn add_editable_kv(
    parent: &StackPanel,
    key: &str,
    val: &str,
    on_commit: impl Fn(String) + 'static,
) {
    let row = Grid::new();
    row.set_column_definitions(ColumnDefinitions::parse("78,*").unwrap());
    let lbl = studio_label(key, 10.5, TEXT_MUTED);
    lbl.set_vertical_alignment(VerticalAlignment::Center);
    row.children().add(lbl.upcast::<Control>());
    let input = studio_input(val, None);
    bind_commit_input(&input, on_commit);
    Grid::set_column(&input, 1);
    row.children().add(input.upcast::<Control>());
    parent.children().add(row.upcast::<Control>());
}
