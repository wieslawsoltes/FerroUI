//! Interactive Ease & Spring Curve Editor (`EaseCurveCanvas` & `EaseEditorPanel`).
//!
//! Supports all curve families (Bézier, dual-mode Perceived/Physics Spring, Power, Sine,
//! Quad, Cubic, Quart, Quint, Expo, Circ, Back, Elastic, Bounce, multi-stop Linear,
//! Steps, Irregular), draggable curve handles, 44-preset visual gallery, live motion
//! preview, and one-click Rust / XAML code export.

use crate::theme::{
    brush, circle_rect, pen, rgb_with_alpha, studio_button, studio_heading, studio_input,
    studio_label, ACCENT_SPRING, BG_CHROME, BG_ELEVATED, BG_PANEL, BORDER_HAIRLINE, BORDER_STRONG,
    TEXT_MUTED, TEXT_SECONDARY,
};
use ferroui_base::input::{
    IPointer, InputElement, InputElementImpl, InputElementImplExt, PointerCaptureLostEventArgs,
    PointerEventArgs, PointerPressedEventArgs, PointerReleasedEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{HorizontalAlignment, LayoutableImpl, Orientation, VerticalAlignment};
use ferroui_base::media::{BoxShadows, DrawingContext};
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, CornerRadius, FerroObjectImpl,
    Point, Rect, Ref, StyledElementImpl, Thickness, VisualImpl,
};
use ferroui_controls::{
    Border, ColumnDefinitions, Control, ControlImpl, Grid, RowDefinitions, ScrollViewer, StackPanel,
    WrapPanel,
};
use ferroui_motion::{ease_presets, EaseMode, MotionEase, SpringConfig, SpringMode};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type EaseChangeCallback = Rc<dyn Fn(MotionEase)>;

#[derive(Clone)]
struct HandleDrag {
    pointer: Rc<dyn IPointer>,
    handle_index: usize,
}

/// Interactive 2D curve canvas supporting draggable Bézier & Spring control handles.
#[repr(C)]
pub struct EaseCurveCanvas {
    base: Control,
    ease: RefCell<MotionEase>,
    accent_rgb: Cell<u32>,
    interactive: Cell<bool>,
    drag: RefCell<Option<HandleDrag>>,
    on_change: RefCell<Option<EaseChangeCallback>>,
}

ferro_class!(EaseCurveCanvas: Control);
ferro_class_info!(EaseCurveCanvas {
    new: EaseCurveCanvas::new
});
ferro_impl_classes!(
    EaseCurveCanvas: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    ControlImpl
);

impl EaseCurveCanvas {
    pub fn new() -> Ref<Self> {
        let this = instantiate(Self {
            base: Control::construct(),
            ease: RefCell::new(MotionEase::cubic_bezier(0.45, 0.0, 0.55, 1.0)),
            accent_rgb: Cell::new(0xE8EAEE),
            interactive: Cell::new(true),
            drag: RefCell::new(None),
            on_change: RefCell::new(None),
        });
        this.set_width(224.0);
        this.set_height(184.0);
        this.set_focusable(true);
        this
    }

    /// Compact non-interactive miniature thumbnail for the Inspector or preset tiles.
    pub fn mini(ease: MotionEase, accent_rgb: u32, width: f64, height: f64) -> Ref<Self> {
        let this = Self::new();
        this.set_width(width);
        this.set_height(height);
        this.interactive.set(false);
        this.accent_rgb.set(accent_rgb);
        *this.ease.borrow_mut() = ease;
        this
    }

    pub fn set_ease(&self, ease: MotionEase) {
        *self.ease.borrow_mut() = ease;
        self.invalidate_visual();
    }

    pub fn ease(&self) -> MotionEase {
        self.ease.borrow().clone()
    }

    pub fn set_accent_rgb(&self, rgb: u32) {
        self.accent_rgb.set(rgb);
        self.invalidate_visual();
    }

    pub fn on_change(&self, cb: impl Fn(MotionEase) + 'static) {
        *self.on_change.borrow_mut() = Some(Rc::new(cb));
    }

    fn plot_rect(&self) -> Rect {
        let b = Rect::from_size(self.bounds().size());
        let pad = if self.interactive.get() { 22.0 } else { 4.0 };
        Rect::new(
            pad,
            pad,
            (b.width - pad * 2.0).max(8.0),
            (b.height - pad * 2.0).max(8.0),
        )
    }

    fn curve_to_px(&self, x: f64, y: f64) -> Point {
        let r = self.plot_rect();
        // Reserve vertical overshoot headroom [-0.35..1.35] when interactive
        let (y_min, y_max) = if self.interactive.get() {
            (-0.32, 1.32)
        } else {
            (-0.2, 1.2)
        };
        let norm_y = (y - y_min) / (y_max - y_min);
        Point::new(r.x + x * r.width, r.y + (1.0 - norm_y) * r.height)
    }

    fn px_to_curve(&self, p: Point) -> (f64, f64) {
        let r = self.plot_rect();
        let (y_min, y_max) = (-0.32, 1.32);
        let x = ((p.x - r.x) / r.width).clamp(0.0, 1.0);
        let norm_y = 1.0 - (p.y - r.y) / r.height;
        let y = (y_min + norm_y * (y_max - y_min)).clamp(-1.0, 2.0);
        (x, y)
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

impl InputElementImpl for EaseCurveCanvas {
    fn on_pointer_pressed(this: &Self, event: &PointerPressedEventArgs) {
        if !this.interactive.get() || !event.properties().is_left_button_pressed {
            return Self::parent_on_pointer_pressed(this, event);
        }
        let pos = event.get_position(Some(this));
        let ease = this.ease.borrow().clone();
        match ease {
            MotionEase::CubicBezier { x1, y1, x2, y2 } => {
                let p1 = this.curve_to_px(x1, y1);
                let p2 = this.curve_to_px(x2, y2);
                let d1 = Point::distance(p1, pos);
                let d2 = Point::distance(p2, pos);
                let idx = usize::from(d2 < d1);
                if d1.min(d2) <= 16.0 {
                    let ptr = event.pointer().clone();
                    *this.drag.borrow_mut() = Some(HandleDrag {
                        pointer: ptr.clone(),
                        handle_index: idx,
                    });
                    ptr.capture(Some(&this.to_ref().upcast::<InputElement>()));
                    event.set_handled(true);
                }
            }
            MotionEase::Spring(cfg) => {
                let handle = this.curve_to_px(
                    (cfg.duration_ms / 1600.0).clamp(0.08, 0.92),
                    0.5 + cfg.bounce * 0.45,
                );
                if Point::distance(handle, pos) <= 18.0 {
                    let ptr = event.pointer().clone();
                    *this.drag.borrow_mut() = Some(HandleDrag {
                        pointer: ptr.clone(),
                        handle_index: 0,
                    });
                    ptr.capture(Some(&this.to_ref().upcast::<InputElement>()));
                    event.set_handled(true);
                }
            }
            _ => {}
        }
        Self::parent_on_pointer_pressed(this, event);
    }

    fn on_pointer_moved(this: &Self, event: &PointerEventArgs) {
        let Some(drag) = this.drag.borrow().clone() else {
            return Self::parent_on_pointer_moved(this, event);
        };
        let (cx, cy) = this.px_to_curve(event.get_position(Some(this)));
        let updated = {
            let mut ease = this.ease.borrow_mut();
            match &mut *ease {
                MotionEase::CubicBezier { x1, y1, x2, y2 } => {
                    if drag.handle_index == 0 {
                        *x1 = (cx * 100.0).round() / 100.0;
                        *y1 = (cy * 100.0).round() / 100.0;
                    } else {
                        *x2 = (cx * 100.0).round() / 100.0;
                        *y2 = (cy * 100.0).round() / 100.0;
                    }
                    Some(ease.clone())
                }
                MotionEase::Spring(cfg) => {
                    let duration_ms = (cx * 1600.0).clamp(120.0, 2000.0).round();
                    let bounce = ((cy - 0.5) / 0.45).clamp(-0.9, 0.95);
                    *cfg = cfg.with_perceived((bounce * 100.0).round() / 100.0, duration_ms);
                    Some(ease.clone())
                }
                _ => None,
            }
        };
        if let Some(new_ease) = updated {
            if let Some(cb) = this.on_change.borrow().clone() {
                cb(new_ease);
            }
            this.invalidate_visual();
            event.set_handled(true);
        }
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

impl VisualImpl for EaseCurveCanvas {
    fn render(this: &Self, context: &mut DrawingContext) {
        let bounds = Rect::from_size(this.bounds().size());
        if bounds.width <= 2.0 || bounds.height <= 2.0 {
            return;
        }
        let interactive = this.interactive.get();
        let bg = brush(if interactive { BG_CHROME } else { BG_ELEVATED });
        let border = pen(BORDER_HAIRLINE, 1.0);
        context.draw_rectangle(
            Some(&bg),
            Some(&border),
            bounds.deflate(0.5),
            4.0,
            4.0,
            &BoxShadows::default(),
        );
        let clip = context.push_clip(bounds);

        // Background grid lines for interactive view
        if interactive {
            let grid_pen = pen(0xFF23_262D, 1.0);
            let r = this.plot_rect();
            for i in 0..=8 {
                let f = i as f64 / 8.0;
                let gx = r.x + f * r.width;
                let gy = r.y + f * r.height;
                context.draw_line(&grid_pen, Point::new(gx, r.y), Point::new(gx, r.y + r.height));
                context.draw_line(&grid_pen, Point::new(r.x, gy), Point::new(r.x + r.width, gy));
            }
            // Baseline y=0 and target y=1 lines
            let axis_pen = pen(0xFF3E_434F, 1.0);
            let y0 = this.curve_to_px(0.0, 0.0).y;
            let y1 = this.curve_to_px(0.0, 1.0).y;
            context.draw_line(&axis_pen, Point::new(r.x, y0), Point::new(r.x + r.width, y0));
            context.draw_line(&axis_pen, Point::new(r.x, y1), Point::new(r.x + r.width, y1));
        }

        let ease = this.ease.borrow().clone();
        let samples = ease.sample_curve(if interactive { 96 } else { 32 });
        let stroke_col = rgb_with_alpha(this.accent_rgb.get(), 0xFF);
        let curve_pen = pen(stroke_col, if interactive { 2.2 } else { 1.6 });

        for pair in samples.windows(2) {
            let a = this.curve_to_px(pair[0].0, pair[0].1);
            let b = this.curve_to_px(pair[1].0, pair[1].1);
            context.draw_line(&curve_pen, a, b);
        }

        if interactive {
            match ease {
                MotionEase::CubicBezier { x1, y1, x2, y2 } => {
                    let s0 = this.curve_to_px(0.0, 0.0);
                    let s1 = this.curve_to_px(1.0, 1.0);
                    let p1 = this.curve_to_px(x1, y1);
                    let p2 = this.curve_to_px(x2, y2);
                    let tangent_pen = pen(0xFF8B_92A2, 1.2);
                    context.draw_line(&tangent_pen, s0, p1);
                    context.draw_line(&tangent_pen, s1, p2);
                    let knob_fill = brush(0xFFD5_D9E2);
                    let knob_stroke = pen(0xFF12_1418, 1.5);
                    for p in [p1, p2] {
                        context.draw_ellipse(
                            Some(&knob_fill),
                            Some(&knob_stroke),
                            circle_rect(p, 5.5),
                        );
                    }
                }
                MotionEase::Spring(cfg) => {
                    let hx = (cfg.duration_ms / 1600.0).clamp(0.08, 0.92);
                    let hy = 0.5 + cfg.bounce * 0.45;
                    let hp = this.curve_to_px(hx, hy);
                    let guide = pen(rgb_with_alpha(ACCENT_SPRING, 0x88), 1.0);
                    let r = this.plot_rect();
                    context.draw_line(&guide, Point::new(hp.x, r.y), Point::new(hp.x, r.y + r.height));
                    let knob = brush(rgb_with_alpha(ACCENT_SPRING, 0xFF));
                    let stroke = pen(0xFF14_161A, 1.5);
                    context.draw_ellipse(Some(&knob), Some(&stroke), circle_rect(hp, 6.0));
                }
                _ => {}
            }
        }
        context.pop(clip);
    }
}

/// Complete reusable Ease & Spring Editor panel with 44-preset visual gallery,
/// interactive curve canvas, parameter controls, and Rust/XAML code export.
pub struct EaseEditorPanel {
    root: Ref<Border>,
    canvas: Ref<EaseCurveCanvas>,
    title: Ref<ferroui_controls::TextBlock>,
    params_host: Ref<StackPanel>,
    code_preview: Ref<ferroui_controls::TextBlock>,
    ease: RefCell<MotionEase>,
    on_change: RefCell<Option<EaseChangeCallback>>,
}

impl EaseEditorPanel {
    pub fn new(initial: MotionEase) -> Rc<Self> {
        let root = Border::new();
        root.set_background(Some(brush(BG_PANEL)));
        root.set_border_brush(Some(brush(BORDER_STRONG)));
        root.set_border_thickness(Thickness::uniform(1.0));
        root.set_corner_radius(CornerRadius::uniform(8.0));
        root.set_padding(Thickness::uniform(10.0));

        let grid = Grid::new();
        grid.set_column_definitions(ColumnDefinitions::parse("252,12,268").unwrap());
        grid.set_row_definitions(RowDefinitions::parse("Auto,8,*").unwrap());

        let header = Grid::new();
        header.set_column_definitions(ColumnDefinitions::parse("*,Auto").unwrap());
        Grid::set_column_span(&header, 3);
        let title = studio_heading("Ease & Spring Studio");
        header.children().add(title.clone().upcast::<Control>());
        let subtitle = studio_label("44 presets · interactive curve · compositor IEasing", 10.0, TEXT_MUTED);
        Grid::set_column(&subtitle, 1);
        header.children().add(subtitle.upcast::<Control>());
        grid.children().add(header.upcast::<Control>());

        // Left: 44-preset visual gallery
        let gallery_scroll = ScrollViewer::new();
        gallery_scroll.set_max_height(380.0);
        Grid::set_row(&gallery_scroll, 2);
        let gallery = WrapPanel::new();
        gallery_scroll.set_content(Some(Control::boxed(gallery.clone().upcast::<Control>())));
        grid.children().add(gallery_scroll.upcast::<Control>());

        // Right: curve canvas + parameter controls + code export
        let right = StackPanel::new();
        right.set_spacing(8.0);
        Grid::set_row(&right, 2);
        Grid::set_column(&right, 2);

        let canvas = EaseCurveCanvas::new();
        canvas.set_width(264.0);
        canvas.set_height(190.0);
        canvas.set_ease(initial.clone());
        if matches!(initial, MotionEase::Spring(_)) {
            canvas.set_accent_rgb(ACCENT_SPRING);
        }
        right.children().add(canvas.clone().upcast::<Control>());

        let params_host = StackPanel::new();
        params_host.set_spacing(5.0);
        right.children().add(params_host.clone().upcast::<Control>());

        // Code export card
        let export_box = Border::new();
        export_box.set_background(Some(brush(BG_CHROME)));
        export_box.set_border_brush(Some(brush(BORDER_HAIRLINE)));
        export_box.set_border_thickness(Thickness::uniform(1.0));
        export_box.set_corner_radius(CornerRadius::uniform(5.0));
        export_box.set_padding(Thickness::symmetric(8.0, 6.0));
        let export_stack = StackPanel::new();
        export_stack.set_spacing(3.0);
        export_stack
            .children()
            .add(studio_label("EXPORT (RUST / XAML)", 9.5, TEXT_MUTED).upcast::<Control>());
        let code_preview = studio_label("", 10.0, TEXT_SECONDARY);
        code_preview.set_font_family(ferroui_base::media::FontFamily::from("monospace"));
        code_preview.set_text_wrapping(ferroui_base::media::TextWrapping::Wrap);
        export_stack
            .children()
            .add(code_preview.clone().upcast::<Control>());
        export_box.set_child(Some(export_stack.upcast::<Control>()));
        right.children().add(export_box.upcast::<Control>());

        grid.children().add(right.upcast::<Control>());
        root.set_child(Some(grid.upcast::<Control>()));

        let panel = Rc::new(Self {
            root,
            canvas,
            title,
            params_host,
            code_preview,
            ease: RefCell::new(initial),
            on_change: RefCell::new(None),
        });

        // Populate 44-preset visual tiles
        for preset in ease_presets() {
            let tile = Border::new();
            tile.set_width(58.0);
            tile.set_height(56.0);
            tile.set_margin(Thickness::uniform(2.0));
            tile.set_background(Some(brush(BG_ELEVATED)));
            tile.set_border_brush(Some(brush(BORDER_HAIRLINE)));
            tile.set_border_thickness(Thickness::uniform(1.0));
            tile.set_corner_radius(CornerRadius::uniform(5.0));
            tile.set_padding(Thickness::uniform(3.0));

            let tile_stack = StackPanel::new();
            tile_stack.set_spacing(2.0);
            let mini = EaseCurveCanvas::mini(preset.ease.clone(), preset.accent_rgb, 48.0, 32.0);
            tile_stack.children().add(mini.upcast::<Control>());
            let lbl = studio_label(preset.label, 8.0, rgb_with_alpha(preset.accent_rgb, 0xFF));
            lbl.set_horizontal_alignment(HorizontalAlignment::Center);
            tile_stack.children().add(lbl.upcast::<Control>());

            let btn = studio_button("", false);
            btn.set_padding(Thickness::uniform(0.0));
            btn.set_background(Some(brush(0x0000_0000)));
            btn.set_border_thickness(Thickness::uniform(0.0));
            btn.set_content(Some(Control::boxed(tile_stack.upcast::<Control>())));

            let weak = Rc::downgrade(&panel);
            let preset_ease = preset.ease.clone();
            let accent = preset.accent_rgb;
            btn.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.canvas.set_accent_rgb(accent);
                    this.set_ease(preset_ease.clone(), true);
                }
            });
            tile.set_child(Some(btn.upcast::<Control>()));
            gallery.children().add(tile.upcast::<Control>());
        }

        // Canvas drag updates panel state
        let weak = Rc::downgrade(&panel);
        panel.canvas.on_change(move |updated| {
            if let Some(this) = weak.upgrade() {
                this.set_ease(updated, true);
            }
        });

        panel.rebuild_params();
        panel
    }

    pub fn control(&self) -> Ref<Control> {
        self.root.clone().upcast::<Control>()
    }

    pub fn on_change(&self, cb: impl Fn(MotionEase) + 'static) {
        *self.on_change.borrow_mut() = Some(Rc::new(cb));
    }

    pub fn set_ease(self: &Rc<Self>, ease: MotionEase, emit: bool) {
        *self.ease.borrow_mut() = ease.clone();
        self.canvas.set_ease(ease.clone());
        self.rebuild_params();
        if emit {
            if let Some(cb) = self.on_change.borrow().clone() {
                cb(ease);
            }
        }
    }

    fn rebuild_params(self: &Rc<Self>) {
        self.params_host.children().clear();
        let ease = self.ease.borrow().clone();
        self.title
            .set_text(Some(&format!("Ease · {}", ease.display_name())));
        self.code_preview.set_text(Some(&format!(
            "{}\nXAML: {}",
            ease.to_rust_code(),
            ease.to_xaml_easing()
        )));

        // Type quick-switcher bar
        let type_row = StackPanel::new();
        type_row.set_orientation(Orientation::Horizontal);
        type_row.set_spacing(4.0);
        for (label, sample_ease, active) in [
            (
                "Bezier",
                MotionEase::cubic_bezier(0.45, 0.0, 0.55, 1.0),
                matches!(ease, MotionEase::CubicBezier { .. }),
            ),
            (
                "Spring",
                MotionEase::Spring(SpringConfig::default()),
                matches!(ease, MotionEase::Spring(_)),
            ),
            (
                "Steps",
                MotionEase::steps(8, false),
                matches!(ease, MotionEase::Steps { .. }),
            ),
            (
                "Irregular",
                MotionEase::irregular(10, 1.2, 42),
                matches!(ease, MotionEase::Irregular { .. }),
            ),
            (
                "Power",
                MotionEase::Power {
                    power: 2.5,
                    mode: EaseMode::Out,
                },
                matches!(ease, MotionEase::Power { .. }),
            ),
        ] {
            let b = studio_button(label, active);
            b.set_padding(Thickness::symmetric(6.0, 2.0));
            b.set_font_size(10.0);
            let weak = Rc::downgrade(self);
            b.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    if matches!(sample_ease, MotionEase::Spring(_)) {
                        this.canvas.set_accent_rgb(ACCENT_SPRING);
                    } else {
                        this.canvas.set_accent_rgb(0xE8EAEE);
                    }
                    this.set_ease(sample_ease.clone(), true);
                }
            });
            type_row.children().add(b.upcast::<Control>());
        }
        self.params_host.children().add(type_row.upcast::<Control>());

        match ease {
            MotionEase::CubicBezier { x1, y1, x2, y2 } => {
                for (name, val) in [("x1", x1), ("y1", y1), ("x2", x2), ("y2", y2)] {
                    add_param_row(&self.params_host, name, &format!("{val:.2}"));
                }
            }
            MotionEase::Spring(cfg) => {
                let mode_row = StackPanel::new();
                mode_row.set_orientation(Orientation::Horizontal);
                mode_row.set_spacing(6.0);
                mode_row
                    .children()
                    .add(studio_label("mode", 10.5, TEXT_MUTED).upcast::<Control>());
                for (lbl, target_mode) in [
                    ("Perceived", SpringMode::Perceived),
                    ("Physics", SpringMode::Physics),
                ] {
                    let b = studio_button(lbl, cfg.mode == target_mode);
                    b.set_font_size(10.0);
                    let weak = Rc::downgrade(self);
                    b.click(move |_, _| {
                        if let Some(this) = weak.upgrade() {
                            let mut next = cfg;
                            next.mode = target_mode;
                            this.set_ease(MotionEase::Spring(next), true);
                        }
                    });
                    mode_row.children().add(b.upcast::<Control>());
                }
                self.params_host.children().add(mode_row.upcast::<Control>());
                match cfg.mode {
                    SpringMode::Perceived => {
                        add_param_row(&self.params_host, "bounce", &format!("{:.2}", cfg.bounce));
                        add_param_row(
                            &self.params_host,
                            "duration",
                            &format!("{:.0} ms", cfg.duration_ms),
                        );
                        add_param_row(
                            &self.params_host,
                            "settling",
                            &format!("{:.0} ms", cfg.settling_duration_ms()),
                        );
                    }
                    SpringMode::Physics => {
                        add_param_row(&self.params_host, "mass", &format!("{:.2}", cfg.mass));
                        add_param_row(
                            &self.params_host,
                            "stiffness",
                            &format!("{:.1}", cfg.stiffness),
                        );
                        add_param_row(&self.params_host, "damping", &format!("{:.2}", cfg.damping));
                        add_param_row(
                            &self.params_host,
                            "velocity",
                            &format!("{:.2}", cfg.velocity),
                        );
                    }
                }
            }
            MotionEase::Steps { steps, from_start } => {
                add_param_row(&self.params_host, "steps", &steps.to_string());
                add_param_row(
                    &self.params_host,
                    "jump",
                    if from_start { "start" } else { "end" },
                );
            }
            MotionEase::Irregular {
                length,
                randomness,
                seed,
            } => {
                add_param_row(&self.params_host, "length", &length.to_string());
                add_param_row(&self.params_host, "randomness", &format!("{randomness:.2}"));
                add_param_row(&self.params_host, "seed", &seed.to_string());
            }
            MotionEase::Power { power, mode } => {
                add_param_row(&self.params_host, "power", &format!("{power:.2}"));
                add_param_row(&self.params_host, "mode", mode.as_str());
            }
            _ => {
                add_param_row(&self.params_host, "curve", &ease.display_name());
            }
        }
    }
}

fn add_param_row(parent: &StackPanel, label: &str, value: &str) {
    let row = Grid::new();
    row.set_column_definitions(ColumnDefinitions::parse("88,*").unwrap());
    let lbl = studio_label(label, 10.5, TEXT_SECONDARY);
    lbl.set_vertical_alignment(VerticalAlignment::Center);
    row.children().add(lbl.upcast::<Control>());
    let input = studio_input(value, None);
    Grid::set_column(&input, 1);
    row.children().add(input.upcast::<Control>());
    parent.children().add(row.upcast::<Control>());
}
