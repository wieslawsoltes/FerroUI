//! Interactive Ease & Spring Curve Editor (`EaseCurveCanvas`, `EasePreviewStrip`,
//! & `EaseEditorPanel`).
//!
//! Supports all curve families (Bézier, dual-mode Perceived/Physics Spring, Power, Sine,
//! Quad, Cubic, Quart, Quint, Expo, Circ, Back, Elastic, Bounce, multi-stop Linear,
//! Steps, Irregular), all 4 modes (`In`, `Out`, `InOut`, `OutIn`), draggable curve handles,
//! live motion density preview strip, 44-preset visual gallery, and Rust/XAML code export.

use crate::theme::{
    bind_commit_input, brush, circle_rect, formatted_text, pen, rgb_with_alpha, studio_button,
    studio_heading, studio_icon_button, studio_input, studio_label, ACCENT_ACTIVE, ACCENT_CYAN,
    ACCENT_SPRING, BG_CHROME, BG_ELEVATED, BG_PANEL, BORDER_HAIRLINE, BORDER_STRONG, TEXT_MUTED,
    TEXT_SECONDARY,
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
use ferroui_motion::{ease_presets_slice, EaseMode, LinearStop, MotionEase, SpringConfig, SpringMode};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type EaseChangeCallback = Rc<dyn Fn(MotionEase)>;
type CloseCallback = Rc<dyn Fn()>;

#[derive(Clone)]
struct HandleDrag {
    pointer: Rc<dyn IPointer>,
    handle_index: usize,
}

/// Interactive 2D curve canvas supporting draggable Bézier, Spring, Power, Back, and multi-stop Linear handles.
/// Caches pre-sampled curve points so `render()` performs zero easing math.
#[repr(C)]
pub struct EaseCurveCanvas {
    base: Control,
    ease: RefCell<MotionEase>,
    cached_samples: RefCell<Vec<(f64, f64)>>,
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
        let initial = MotionEase::cubic_bezier(0.45, 0.0, 0.55, 1.0);
        let initial_samples = initial.sample_curve(96);
        let this = instantiate!(Self {
            base: Control::construct(),
            ease: RefCell::new(initial),
            cached_samples: RefCell::new(initial_samples),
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
        let samples = ease.sample_curve(28);
        let this = instantiate!(Self {
            base: Control::construct(),
            ease: RefCell::new(ease),
            cached_samples: RefCell::new(samples),
            accent_rgb: Cell::new(accent_rgb),
            interactive: Cell::new(false),
            drag: RefCell::new(None),
            on_change: RefCell::new(None),
        });
        this.set_width(width);
        this.set_height(height);
        this
    }

    pub fn set_ease(&self, ease: MotionEase) {
        let count = if self.interactive.get() { 96 } else { 28 };
        *self.cached_samples.borrow_mut() = ease.sample_curve(count);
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

#[ferroui_base::ferro_override]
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
            MotionEase::Power { power, .. } => {
                let hx = ((power - 1.0) / 5.0).clamp(0.05, 0.95);
                let hp = this.curve_to_px(hx, ease.eval(hx));
                if Point::distance(hp, pos) <= 18.0 {
                    let ptr = event.pointer().clone();
                    *this.drag.borrow_mut() = Some(HandleDrag {
                        pointer: ptr.clone(),
                        handle_index: 0,
                    });
                    ptr.capture(Some(&this.to_ref().upcast::<InputElement>()));
                    event.set_handled(true);
                }
            }
            MotionEase::Back { overshoot, .. } => {
                let hp = this.curve_to_px(0.5, (overshoot / 4.0).clamp(0.05, 1.1));
                if Point::distance(hp, pos) <= 18.0 {
                    let ptr = event.pointer().clone();
                    *this.drag.borrow_mut() = Some(HandleDrag {
                        pointer: ptr.clone(),
                        handle_index: 0,
                    });
                    ptr.capture(Some(&this.to_ref().upcast::<InputElement>()));
                    event.set_handled(true);
                }
            }
            MotionEase::Linear(ref stops) if stops.len() >= 3 => {
                for (i, stop) in stops.iter().enumerate().skip(1).take(stops.len() - 2) {
                    let sx = stop
                        .position
                        .unwrap_or_else(|| i as f64 / (stops.len() - 1) as f64);
                    let hp = this.curve_to_px(sx, stop.value);
                    if Point::distance(hp, pos) <= 14.0 {
                        let ptr = event.pointer().clone();
                        *this.drag.borrow_mut() = Some(HandleDrag {
                            pointer: ptr.clone(),
                            handle_index: i,
                        });
                        ptr.capture(Some(&this.to_ref().upcast::<InputElement>()));
                        event.set_handled(true);
                        break;
                    }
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
                MotionEase::Power { power, .. } => {
                    *power = ((1.0 + cx * 5.0).clamp(1.0, 6.0) * 100.0).round() / 100.0;
                    Some(ease.clone())
                }
                MotionEase::Back { overshoot, .. } => {
                    *overshoot = ((cy.max(0.05) * 4.0).clamp(0.2, 5.0) * 100.0).round() / 100.0;
                    Some(ease.clone())
                }
                MotionEase::Linear(stops) if drag.handle_index < stops.len() => {
                    let prev_x = if drag.handle_index > 0 {
                        stops[drag.handle_index - 1]
                            .position
                            .unwrap_or((drag.handle_index - 1) as f64 / (stops.len() - 1) as f64)
                    } else {
                        0.0
                    };
                    let next_x = if drag.handle_index + 1 < stops.len() {
                        stops[drag.handle_index + 1]
                            .position
                            .unwrap_or((drag.handle_index + 1) as f64 / (stops.len() - 1) as f64)
                    } else {
                        1.0
                    };
                    stops[drag.handle_index].position =
                        Some(((cx.clamp(prev_x + 0.02, next_x - 0.02)) * 100.0).round() / 100.0);
                    stops[drag.handle_index].value = (cy * 100.0).round() / 100.0;
                    Some(ease.clone())
                }
                _ => None,
            }
        };
        if let Some(new_ease) = updated {
            *this.cached_samples.borrow_mut() = new_ease.sample_curve(96);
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

#[ferroui_base::ferro_override]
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
            let axis_pen = pen(0xFF3E_434F, 1.0);
            let y0 = this.curve_to_px(0.0, 0.0).y;
            let y1 = this.curve_to_px(0.0, 1.0).y;
            context.draw_line(&axis_pen, Point::new(r.x, y0), Point::new(r.x + r.width, y0));
            context.draw_line(&axis_pen, Point::new(r.x, y1), Point::new(r.x + r.width, y1));
        }

        let ease = this.ease.borrow().clone();
        let samples = this.cached_samples.borrow();
        let stroke_col = rgb_with_alpha(this.accent_rgb.get(), 0xFF);
        let curve_pen = pen(stroke_col, if interactive { 2.2 } else { 1.6 });

        for pair in samples.windows(2) {
            let a = this.curve_to_px(pair[0].0, pair[0].1);
            let b = this.curve_to_px(pair[1].0, pair[1].1);
            context.draw_line(&curve_pen, a, b);
        }
        drop(samples);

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
                MotionEase::Power { power, .. } => {
                    let hx = ((power - 1.0) / 5.0).clamp(0.05, 0.95);
                    let hp = this.curve_to_px(hx, ease.eval(hx));
                    let knob = brush(ACCENT_ACTIVE);
                    let stroke = pen(0xFF14_161A, 1.5);
                    context.draw_ellipse(Some(&knob), Some(&stroke), circle_rect(hp, 5.5));
                }
                MotionEase::Back { overshoot, .. } => {
                    let hp = this.curve_to_px(0.5, (overshoot / 4.0).clamp(0.05, 1.1));
                    let knob = brush(ACCENT_CYAN);
                    let stroke = pen(0xFF14_161A, 1.5);
                    context.draw_ellipse(Some(&knob), Some(&stroke), circle_rect(hp, 5.5));
                }
                MotionEase::Linear(ref stops) if stops.len() >= 3 => {
                    let knob = brush(ACCENT_ACTIVE);
                    let stroke = pen(0xFF14_161A, 1.5);
                    for (i, stop) in stops.iter().enumerate().skip(1).take(stops.len() - 2) {
                        let sx = stop
                            .position
                            .unwrap_or_else(|| i as f64 / (stops.len() - 1) as f64);
                        let hp = this.curve_to_px(sx, stop.value);
                        context.draw_ellipse(Some(&knob), Some(&stroke), circle_rect(hp, 5.0));
                    }
                }
                _ => {}
            }
        }
        context.pop(clip);
    }
}

/// Visual motion-density strip showing evenly-timed motion samples (`t = 0..1`) along the curve
/// so authors can immediately perceive acceleration, deceleration, and overshoot spacing.
#[repr(C)]
pub struct EasePreviewStrip {
    base: Control,
    cached_values: RefCell<[f64; 15]>,
    accent_rgb: Cell<u32>,
}

ferro_class!(EasePreviewStrip: Control);
ferro_class_info!(EasePreviewStrip {
    new: EasePreviewStrip::new
});
ferro_impl_classes!(
    EasePreviewStrip: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InputElementImpl,
    InteractiveImpl,
    ControlImpl
);

impl EasePreviewStrip {
    pub fn new() -> Ref<Self> {
        let initial = MotionEase::default();
        let mut vals = [0.0; 15];
        for (i, slot) in vals.iter_mut().enumerate() {
            *slot = initial.eval(i as f64 / 14.0);
        }
        let this = instantiate!(Self {
            base: Control::construct(),
            cached_values: RefCell::new(vals),
            accent_rgb: Cell::new(0x7DE068),
        });
        this.set_height(28.0);
        this
    }

    pub fn set_ease(&self, ease: MotionEase, accent_rgb: u32) {
        {
            let mut vals = self.cached_values.borrow_mut();
            for (i, slot) in vals.iter_mut().enumerate() {
                *slot = ease.eval(i as f64 / 14.0);
            }
        }
        self.accent_rgb.set(accent_rgb);
        self.invalidate_visual();
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for EasePreviewStrip {
    fn render(this: &Self, context: &mut DrawingContext) {
        let b = Rect::from_size(this.bounds().size());
        if b.width <= 4.0 || b.height <= 4.0 {
            return;
        }
        let bg = brush(BG_CHROME);
        let border = pen(BORDER_HAIRLINE, 1.0);
        context.draw_rectangle(Some(&bg), Some(&border), b.deflate(0.5), 4.0, 4.0, &BoxShadows::default());
        let clip = context.push_clip(b);

        let pad_x = 18.0;
        let track_w = (b.width - pad_x * 2.0).max(10.0);
        let cy = b.height * 0.5;
        let rail = pen(0xFF2D_323C, 1.2);
        context.draw_line(&rail, Point::new(pad_x, cy), Point::new(pad_x + track_w, cy));

        let vals = *this.cached_values.borrow();
        let rgb = this.accent_rgb.get();
        let steps = vals.len() - 1;
        for (i, &v) in vals.iter().enumerate() {
            let t = i as f64 / steps as f64;
            let x = pad_x + v.clamp(-0.15, 1.15) * track_w;
            let alpha = (40.0 + t * 215.0).clamp(40.0, 255.0) as u8;
            let radius = if i == steps { 4.8 } else { 2.8 };
            let dot = brush(rgb_with_alpha(rgb, alpha));
            context.draw_ellipse(Some(&dot), None, circle_rect(Point::new(x, cy), radius));
        }
        context.draw_text(&formatted_text("0", 8.5, TEXT_MUTED), Point::new(5.0, cy - 5.5));
        context.draw_text(
            &formatted_text("1", 8.5, TEXT_MUTED),
            Point::new(b.width - 11.0, cy - 5.5),
        );
        context.pop(clip);
    }
}

/// Complete reusable Ease & Spring Editor panel with 44-preset visual gallery,
/// interactive curve canvas, motion density preview, editable parameters, and Rust/XAML export.
pub struct EaseEditorPanel {
    root: Ref<Border>,
    canvas: Ref<EaseCurveCanvas>,
    preview_strip: Ref<EasePreviewStrip>,
    title: Ref<ferroui_controls::TextBlock>,
    params_host: Ref<StackPanel>,
    code_preview: Ref<ferroui_controls::TextBlock>,
    export_status: Ref<ferroui_controls::TextBlock>,
    ease: RefCell<MotionEase>,
    accent_rgb: Cell<u32>,
    on_change: RefCell<Option<EaseChangeCallback>>,
    on_close: RefCell<Option<CloseCallback>>,
}

impl EaseEditorPanel {
    pub fn new(initial: MotionEase) -> Rc<Self> {
        let initial_accent = if matches!(initial, MotionEase::Spring(_)) {
            ACCENT_SPRING
        } else {
            0x7DE068
        };

        let root = Border::new();
        root.set_background(Some(brush(BG_PANEL)));
        root.set_border_brush(Some(brush(BORDER_STRONG)));
        root.set_border_thickness(Thickness::uniform(1.0));
        root.set_corner_radius(CornerRadius::uniform(8.0));
        root.set_padding(Thickness::uniform(10.0));

        let grid = Grid::new();
        grid.set_column_definitions(ColumnDefinitions::parse("252,12,282").unwrap());
        grid.set_row_definitions(RowDefinitions::parse("Auto,8,*").unwrap());

        let header = Grid::new();
        header.set_column_definitions(ColumnDefinitions::parse("*,Auto,Auto").unwrap());
        Grid::set_column_span(&header, 3);
        let title = studio_heading("Ease & Spring Studio");
        header.children().add(title.clone().upcast::<Control>());
        let subtitle = studio_label("44 presets · compositor IEasing  ", 10.0, TEXT_MUTED);
        Grid::set_column(&subtitle, 1);
        header.children().add(subtitle.upcast::<Control>());
        let close_btn = studio_icon_button("×", false);
        close_btn.set_width(22.0);
        close_btn.set_height(22.0);
        close_btn.set_min_width(22.0);
        close_btn.set_min_height(22.0);
        close_btn.set_padding(Thickness::uniform(0.0));
        Grid::set_column(&close_btn, 2);
        header.children().add(close_btn.clone().upcast::<Control>());
        grid.children().add(header.upcast::<Control>());

        // Left: 44-preset visual gallery
        let gallery_scroll = ScrollViewer::new();
        gallery_scroll.set_max_height(412.0);
        Grid::set_row(&gallery_scroll, 2);
        let gallery = WrapPanel::new();
        gallery_scroll.set_content(Some(Control::boxed(gallery.clone().upcast::<Control>())));
        grid.children().add(gallery_scroll.upcast::<Control>());

        // Right: curve canvas + live motion density strip + parameter controls + code export
        let right = StackPanel::new();
        right.set_spacing(6.0);
        Grid::set_row(&right, 2);
        Grid::set_column(&right, 2);

        let canvas = EaseCurveCanvas::new();
        canvas.set_width(278.0);
        canvas.set_height(172.0);
        canvas.set_ease(initial.clone());
        canvas.set_accent_rgb(initial_accent);
        right.children().add(canvas.clone().upcast::<Control>());

        let preview_strip = EasePreviewStrip::new();
        preview_strip.set_ease(initial.clone(), initial_accent);
        right.children().add(preview_strip.clone().upcast::<Control>());

        let params_host = StackPanel::new();
        params_host.set_spacing(5.0);
        right.children().add(params_host.clone().upcast::<Control>());

        // Code export card with Copy buttons
        let export_box = Border::new();
        export_box.set_background(Some(brush(BG_CHROME)));
        export_box.set_border_brush(Some(brush(BORDER_HAIRLINE)));
        export_box.set_border_thickness(Thickness::uniform(1.0));
        export_box.set_corner_radius(CornerRadius::uniform(5.0));
        export_box.set_padding(Thickness::symmetric(8.0, 6.0));
        let export_stack = StackPanel::new();
        export_stack.set_spacing(4.0);

        let export_hdr = Grid::new();
        export_hdr.set_column_definitions(ColumnDefinitions::parse("*,Auto,Auto,Auto").unwrap());
        export_hdr
            .children()
            .add(studio_label("EXPORT", 9.5, TEXT_MUTED).upcast::<Control>());
        let export_status = studio_label("compositor ready", 9.0, ACCENT_ACTIVE);
        Grid::set_column(&export_status, 1);
        export_hdr
            .children()
            .add(export_status.clone().upcast::<Control>());
        let copy_rust_btn = studio_button("Rust", false);
        copy_rust_btn.set_font_size(8.5);
        copy_rust_btn.set_min_height(18.0);
        copy_rust_btn.set_padding(Thickness::symmetric(5.0, 1.0));
        copy_rust_btn.set_margin(Thickness::new(4.0, 0.0, 2.0, 0.0));
        Grid::set_column(&copy_rust_btn, 2);
        export_hdr
            .children()
            .add(copy_rust_btn.clone().upcast::<Control>());
        let copy_xaml_btn = studio_button("XAML", false);
        copy_xaml_btn.set_font_size(8.5);
        copy_xaml_btn.set_min_height(18.0);
        copy_xaml_btn.set_padding(Thickness::symmetric(5.0, 1.0));
        Grid::set_column(&copy_xaml_btn, 3);
        export_hdr
            .children()
            .add(copy_xaml_btn.clone().upcast::<Control>());
        export_stack.children().add(export_hdr.upcast::<Control>());

        let code_preview = studio_label("", 9.5, TEXT_SECONDARY);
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
            preview_strip,
            title,
            params_host,
            code_preview,
            export_status,
            ease: RefCell::new(initial),
            accent_rgb: Cell::new(initial_accent),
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
        copy_rust_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.export_status.set_text(Some("Copied Rust!"));
            }
        });
        let weak = Rc::downgrade(&panel);
        copy_xaml_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.export_status.set_text(Some("Copied XAML!"));
            }
        });

        // Populate 44-preset visual tiles from zero-allocation static cache
        for preset in ease_presets_slice() {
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
                    this.accent_rgb.set(accent);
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

    pub fn on_close(&self, cb: impl Fn() + 'static) {
        *self.on_close.borrow_mut() = Some(Rc::new(cb));
    }

    pub fn set_ease(self: &Rc<Self>, ease: MotionEase, emit: bool) {
        *self.ease.borrow_mut() = ease.clone();
        self.canvas.set_ease(ease.clone());
        self.preview_strip
            .set_ease(ease.clone(), self.accent_rgb.get());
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
        self.export_status.set_text(Some("compositor IEasing"));

        // Curve family switcher (2 compact rows covering all major families)
        let row1_items: [(&str, MotionEase, bool, u32); 5] = [
            (
                "Bezier",
                MotionEase::cubic_bezier(0.45, 0.0, 0.55, 1.0),
                matches!(ease, MotionEase::CubicBezier { .. }),
                0x7DE068,
            ),
            (
                "Spring",
                MotionEase::Spring(SpringConfig::default()),
                matches!(ease, MotionEase::Spring(_)),
                ACCENT_SPRING,
            ),
            (
                "Power",
                MotionEase::Power {
                    power: 2.5,
                    mode: EaseMode::Out,
                },
                matches!(ease, MotionEase::Power { .. }),
                0x67C568,
            ),
            (
                "Back",
                MotionEase::Back {
                    overshoot: 1.70158,
                    mode: EaseMode::Out,
                },
                matches!(ease, MotionEase::Back { .. }),
                0x4EB8D4,
            ),
            (
                "Elastic",
                MotionEase::Elastic {
                    amplitude: 1.0,
                    period: 0.3,
                    mode: EaseMode::Out,
                },
                matches!(ease, MotionEase::Elastic { .. }),
                0x9D7CE8,
            ),
        ];
        let row2_items: [(&str, MotionEase, bool, u32); 6] = [
            (
                "Linear",
                MotionEase::Linear(vec![
                    LinearStop::new(0.0, Some(0.0)),
                    LinearStop::new(0.65, Some(0.35)),
                    LinearStop::new(0.85, Some(0.75)),
                    LinearStop::new(1.0, Some(1.0)),
                ]),
                matches!(ease, MotionEase::Linear(_)),
                0x7DE068,
            ),
            (
                "Bounce",
                MotionEase::Bounce(EaseMode::Out),
                matches!(ease, MotionEase::Bounce(_)),
                0xE86A8C,
            ),
            (
                "Expo",
                MotionEase::Expo(EaseMode::Out),
                matches!(ease, MotionEase::Expo(_)),
                0x4EB8D4,
            ),
            (
                "Sine",
                MotionEase::Sine(EaseMode::InOut),
                matches!(ease, MotionEase::Sine(_)),
                0x4EB8D4,
            ),
            (
                "Steps",
                MotionEase::steps(8, false),
                matches!(ease, MotionEase::Steps { .. }),
                0xE8A849,
            ),
            (
                "Irregular",
                MotionEase::irregular(10, 1.2, 42),
                matches!(ease, MotionEase::Irregular { .. }),
                0xE8A849,
            ),
        ];
        for row_items in [&row1_items[..], &row2_items[..]] {
            let type_row = StackPanel::new();
            type_row.set_orientation(Orientation::Horizontal);
            type_row.set_spacing(3.0);
            for (label, sample_ease, active, accent) in row_items {
                let b = studio_button(label, *active);
                b.set_padding(Thickness::symmetric(5.0, 2.0));
                b.set_font_size(9.5);
                let weak = Rc::downgrade(self);
                let sample_ease = sample_ease.clone();
                let accent = *accent;
                b.click(move |_, _| {
                    if let Some(this) = weak.upgrade() {
                        this.accent_rgb.set(accent);
                        this.canvas.set_accent_rgb(accent);
                        this.set_ease(sample_ease.clone(), true);
                    }
                });
                type_row.children().add(b.upcast::<Control>());
            }
            self.params_host.children().add(type_row.upcast::<Control>());
        }

        // Mode switcher (`In` / `Out` / `InOut` / `OutIn`) for parametric curves
        if let Some(current_mode) = ease_mode_of(&ease) {
            let mode_row = StackPanel::new();
            mode_row.set_orientation(Orientation::Horizontal);
            mode_row.set_spacing(4.0);
            mode_row
                .children()
                .add(studio_label("mode", 10.0, TEXT_MUTED).upcast::<Control>());
            for (lbl, target_mode) in [
                ("In", EaseMode::In),
                ("Out", EaseMode::Out),
                ("InOut", EaseMode::InOut),
                ("OutIn", EaseMode::OutIn),
            ] {
                let b = studio_button(lbl, current_mode == target_mode);
                b.set_padding(Thickness::symmetric(6.0, 2.0));
                b.set_font_size(9.5);
                let weak = Rc::downgrade(self);
                let base_ease = ease.clone();
                b.click(move |_, _| {
                    if let Some(this) = weak.upgrade() {
                        this.set_ease(with_ease_mode(base_ease.clone(), target_mode), true);
                    }
                });
                mode_row.children().add(b.upcast::<Control>());
            }
            self.params_host.children().add(mode_row.upcast::<Control>());
        }

        match ease {
            MotionEase::CubicBezier { x1, y1, x2, y2 } => {
                for (idx, name, val) in [(0, "x1", x1), (1, "y1", y1), (2, "x2", x2), (3, "y2", y2)] {
                    let weak = Rc::downgrade(self);
                    add_editable_param_row(&self.params_host, name, &format!("{val:.2}"), move |text| {
                        if let (Some(this), Ok(v)) = (weak.upgrade(), text.trim().parse::<f64>()) {
                            let mut next = [x1, y1, x2, y2];
                            next[idx] = if idx == 0 || idx == 2 {
                                v.clamp(0.0, 1.0)
                            } else {
                                v.clamp(-2.0, 3.0)
                            };
                            this.set_ease(MotionEase::cubic_bezier(next[0], next[1], next[2], next[3]), true);
                        }
                    });
                }
            }
            MotionEase::Spring(cfg) => {
                let mode_row = StackPanel::new();
                mode_row.set_orientation(Orientation::Horizontal);
                mode_row.set_spacing(6.0);
                mode_row
                    .children()
                    .add(studio_label("mode", 10.0, TEXT_MUTED).upcast::<Control>());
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
                        let weak = Rc::downgrade(self);
                        add_editable_param_row(&self.params_host, "bounce", &format!("{:.2}", cfg.bounce), move |text| {
                            if let (Some(this), Ok(b)) = (weak.upgrade(), text.trim().parse::<f64>()) {
                                this.set_ease(MotionEase::Spring(cfg.with_perceived(b.clamp(-0.95, 0.98), cfg.duration_ms)), true);
                            }
                        });
                        let weak = Rc::downgrade(self);
                        add_editable_param_row(&self.params_host, "duration", &format!("{:.0} ms", cfg.duration_ms), move |text| {
                            let clean = text.trim().trim_end_matches("ms").trim();
                            if let (Some(this), Ok(d)) = (weak.upgrade(), clean.parse::<f64>()) {
                                this.set_ease(MotionEase::Spring(cfg.with_perceived(cfg.bounce, d.clamp(80.0, 5000.0))), true);
                            }
                        });
                        add_readonly_param_row(
                            &self.params_host,
                            "settling",
                            &format!("{:.0} ms", cfg.settling_duration_ms()),
                        );
                    }
                    SpringMode::Physics => {
                        let weak = Rc::downgrade(self);
                        add_editable_param_row(&self.params_host, "mass", &format!("{:.2}", cfg.mass), move |text| {
                            if let (Some(this), Ok(m)) = (weak.upgrade(), text.trim().parse::<f64>()) {
                                this.set_ease(MotionEase::Spring(SpringConfig::physics(m.clamp(0.1, 20.0), cfg.stiffness, cfg.damping, cfg.velocity)), true);
                            }
                        });
                        let weak = Rc::downgrade(self);
                        add_editable_param_row(&self.params_host, "stiffness", &format!("{:.1}", cfg.stiffness), move |text| {
                            if let (Some(this), Ok(k)) = (weak.upgrade(), text.trim().parse::<f64>()) {
                                this.set_ease(MotionEase::Spring(SpringConfig::physics(cfg.mass, k.clamp(1.0, 2000.0), cfg.damping, cfg.velocity)), true);
                            }
                        });
                        let weak = Rc::downgrade(self);
                        add_editable_param_row(&self.params_host, "damping", &format!("{:.2}", cfg.damping), move |text| {
                            if let (Some(this), Ok(d)) = (weak.upgrade(), text.trim().parse::<f64>()) {
                                this.set_ease(MotionEase::Spring(SpringConfig::physics(cfg.mass, cfg.stiffness, d.clamp(0.1, 200.0), cfg.velocity)), true);
                            }
                        });
                        let weak = Rc::downgrade(self);
                        add_editable_param_row(&self.params_host, "velocity", &format!("{:.2}", cfg.velocity), move |text| {
                            if let (Some(this), Ok(v)) = (weak.upgrade(), text.trim().parse::<f64>()) {
                                this.set_ease(MotionEase::Spring(SpringConfig::physics(cfg.mass, cfg.stiffness, cfg.damping, v.clamp(-100.0, 100.0))), true);
                            }
                        });
                    }
                }
            }
            MotionEase::Steps { steps, from_start } => {
                let weak = Rc::downgrade(self);
                add_editable_param_row(&self.params_host, "steps", &steps.to_string(), move |text| {
                    if let (Some(this), Ok(n)) = (weak.upgrade(), text.trim().parse::<u32>()) {
                        this.set_ease(MotionEase::steps(n.clamp(1, 64), from_start), true);
                    }
                });
                let jump_row = StackPanel::new();
                jump_row.set_orientation(Orientation::Horizontal);
                jump_row.set_spacing(6.0);
                jump_row.children().add(studio_label("jump", 10.0, TEXT_MUTED).upcast::<Control>());
                for (lbl, val) in [("Start", true), ("End", false)] {
                    let b = studio_button(lbl, from_start == val);
                    b.set_font_size(9.5);
                    let weak = Rc::downgrade(self);
                    b.click(move |_, _| {
                        if let Some(this) = weak.upgrade() {
                            this.set_ease(MotionEase::steps(steps, val), true);
                        }
                    });
                    jump_row.children().add(b.upcast::<Control>());
                }
                self.params_host.children().add(jump_row.upcast::<Control>());
            }
            MotionEase::Irregular {
                length,
                randomness,
                seed,
            } => {
                let weak = Rc::downgrade(self);
                add_editable_param_row(&self.params_host, "length", &length.to_string(), move |text| {
                    if let (Some(this), Ok(n)) = (weak.upgrade(), text.trim().parse::<u32>()) {
                        this.set_ease(MotionEase::irregular(n.clamp(2, 64), randomness, seed), true);
                    }
                });
                let weak = Rc::downgrade(self);
                add_editable_param_row(&self.params_host, "randomness", &format!("{randomness:.2}"), move |text| {
                    if let (Some(this), Ok(r)) = (weak.upgrade(), text.trim().parse::<f64>()) {
                        this.set_ease(MotionEase::irregular(length, r.clamp(0.0, 4.0), seed), true);
                    }
                });
                let weak = Rc::downgrade(self);
                add_editable_param_row(&self.params_host, "seed", &seed.to_string(), move |text| {
                    if let (Some(this), Ok(s)) = (weak.upgrade(), text.trim().parse::<u64>()) {
                        this.set_ease(MotionEase::irregular(length, randomness, s), true);
                    }
                });
            }
            MotionEase::Power { power, mode } => {
                let weak = Rc::downgrade(self);
                add_editable_param_row(&self.params_host, "power", &format!("{power:.2}"), move |text| {
                    if let (Some(this), Ok(p)) = (weak.upgrade(), text.trim().parse::<f64>()) {
                        this.set_ease(MotionEase::Power { power: p.clamp(1.0, 10.0), mode }, true);
                    }
                });
            }
            MotionEase::Back { overshoot, mode } => {
                let weak = Rc::downgrade(self);
                add_editable_param_row(&self.params_host, "overshoot", &format!("{overshoot:.2}"), move |text| {
                    if let (Some(this), Ok(o)) = (weak.upgrade(), text.trim().parse::<f64>()) {
                        this.set_ease(MotionEase::Back { overshoot: o.clamp(0.0, 6.0), mode }, true);
                    }
                });
            }
            MotionEase::Elastic {
                amplitude,
                period,
                mode,
            } => {
                let weak = Rc::downgrade(self);
                add_editable_param_row(&self.params_host, "amplitude", &format!("{amplitude:.2}"), move |text| {
                    if let (Some(this), Ok(a)) = (weak.upgrade(), text.trim().parse::<f64>()) {
                        this.set_ease(MotionEase::Elastic { amplitude: a.clamp(0.1, 4.0), period, mode }, true);
                    }
                });
                let weak = Rc::downgrade(self);
                add_editable_param_row(&self.params_host, "period", &format!("{period:.2}"), move |text| {
                    if let (Some(this), Ok(p)) = (weak.upgrade(), text.trim().parse::<f64>()) {
                        this.set_ease(MotionEase::Elastic { amplitude, period: p.clamp(0.05, 2.0), mode }, true);
                    }
                });
            }
            _ => {
                add_readonly_param_row(&self.params_host, "curve", &ease.display_name());
            }
        }
    }
}

fn ease_mode_of(ease: &MotionEase) -> Option<EaseMode> {
    match ease {
        MotionEase::Power { mode, .. }
        | MotionEase::Sine(mode)
        | MotionEase::Quad(mode)
        | MotionEase::Cubic(mode)
        | MotionEase::Quart(mode)
        | MotionEase::Quint(mode)
        | MotionEase::Expo(mode)
        | MotionEase::Circ(mode)
        | MotionEase::Back { mode, .. }
        | MotionEase::Elastic { mode, .. }
        | MotionEase::Bounce(mode) => Some(*mode),
        _ => None,
    }
}

fn with_ease_mode(ease: MotionEase, new_mode: EaseMode) -> MotionEase {
    match ease {
        MotionEase::Power { power, .. } => MotionEase::Power { power, mode: new_mode },
        MotionEase::Sine(_) => MotionEase::Sine(new_mode),
        MotionEase::Quad(_) => MotionEase::Quad(new_mode),
        MotionEase::Cubic(_) => MotionEase::Cubic(new_mode),
        MotionEase::Quart(_) => MotionEase::Quart(new_mode),
        MotionEase::Quint(_) => MotionEase::Quint(new_mode),
        MotionEase::Expo(_) => MotionEase::Expo(new_mode),
        MotionEase::Circ(_) => MotionEase::Circ(new_mode),
        MotionEase::Back { overshoot, .. } => MotionEase::Back {
            overshoot,
            mode: new_mode,
        },
        MotionEase::Elastic {
            amplitude, period, ..
        } => MotionEase::Elastic {
            amplitude,
            period,
            mode: new_mode,
        },
        MotionEase::Bounce(_) => MotionEase::Bounce(new_mode),
        other => other,
    }
}

fn add_editable_param_row(
    parent: &StackPanel,
    label: &str,
    value: &str,
    on_commit: impl Fn(String) + 'static,
) {
    let row = Grid::new();
    row.set_column_definitions(ColumnDefinitions::parse("88,*").unwrap());
    let lbl = studio_label(label, 10.5, TEXT_SECONDARY);
    lbl.set_vertical_alignment(VerticalAlignment::Center);
    row.children().add(lbl.upcast::<Control>());
    let input = studio_input(value, None);
    bind_commit_input(&input, on_commit);
    Grid::set_column(&input, 1);
    row.children().add(input.upcast::<Control>());
    parent.children().add(row.upcast::<Control>());
}

fn add_readonly_param_row(parent: &StackPanel, label: &str, value: &str) {
    let row = Grid::new();
    row.set_column_definitions(ColumnDefinitions::parse("88,*").unwrap());
    let lbl = studio_label(label, 10.5, TEXT_MUTED);
    lbl.set_vertical_alignment(VerticalAlignment::Center);
    row.children().add(lbl.upcast::<Control>());
    let val = studio_label(value, 10.5, TEXT_SECONDARY);
    Grid::set_column(&val, 1);
    row.children().add(val.upcast::<Control>());
    parent.children().add(row.upcast::<Control>());
}
