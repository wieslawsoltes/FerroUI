//! Pen & Stylus showcase and live diagnostics page in the `Interaction` section.
//!
//! Displays live digitizer telemetry (`PointerType`, `Pressure`, `XTilt`, `YTilt`, `Twist`,
//! `ContactRect`, `BarrelButton`, `Eraser`, `Inverted`, `InContact`), renders pressure- and
//! tilt-sensitive strokes alongside a live tilt reticle, and includes a built-in Pen Simulator
//! so users without physical stylus hardware can test the full `PenDevice` pipeline.

use super::input_diagnostics::{
    action_button, boxed_text, card, inject_pen_stroke, labeled_control, metric_tile, page_shell, set_badge_active,
    stage_box, status_badge, EventLog,
};
use ferroui_base::input::{
    InputElement, PointerCaptureLostEventArgs, PointerEventArgs, PointerPointProperties, PointerPressedEventArgs,
    PointerReleasedEventArgs, PointerType, RawInputModifiers,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{Color, DrawingContext, IBrush, IPen};
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect, Ref,
    StyledElementImpl, Thickness, VisualImpl,
};
use ferroui_controls::{
    CheckBox, ContentPage, Control, ControlImpl, ProgressBar, Slider, StackPanel, WrapPanel,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const MAX_STROKE_SEGMENTS: usize = 600;

#[derive(Clone, Copy)]
struct PenSegment {
    from: Point,
    to: Point,
    width: f64,
    color: Color,
}

#[repr(C)]
pub struct PenDiagnosticsPad {
    base: Control,
    segments: RefCell<Vec<PenSegment>>,
    active_point: Cell<Option<Point>>,
    tilt_x: Cell<f32>,
    tilt_y: Cell<f32>,
    twist: Cell<f32>,
    pressure: Cell<f32>,
}

ferro_class!(PenDiagnosticsPad: Control);
ferro_impl_classes!(PenDiagnosticsPad: FerroObjectImpl, StyledElementImpl, LayoutableImpl, InteractiveImpl, ferroui_base::input::InputElementImpl, ControlImpl);
ferro_class_info!(PenDiagnosticsPad { new: PenDiagnosticsPad::new });

impl PenDiagnosticsPad {
    pub fn new() -> Ref<Self> {
        let this = instantiate(Self {
            base: Control::construct(),
            segments: RefCell::new(Vec::new()),
            active_point: Cell::new(None),
            tilt_x: Cell::new(0.0),
            tilt_y: Cell::new(0.0),
            twist: Cell::new(0.0),
            pressure: Cell::new(0.0),
        });
        this.set_min_height(210.0);
        this.set_clip_to_bounds(true);
        this
    }

    pub fn push_sample(&self, pos: Point, props: &PointerPointProperties, in_contact: bool) {
        self.tilt_x.set(props.x_tilt);
        self.tilt_y.set(props.y_tilt);
        self.twist.set(props.twist);
        self.pressure.set(props.pressure);

        if in_contact {
            if let Some(prev) = self.active_point.get() {
                let color = if props.is_eraser || props.is_inverted {
                    Color::from_rgb(0xE0, 0x52, 0x63)
                } else if props.is_barrel_button_pressed {
                    Color::from_rgb(0xD9, 0x8A, 0x1E)
                } else {
                    Color::from_rgb(0x3B, 0x82, 0xF6)
                };
                let width = (1.5 + f64::from(props.pressure.clamp(0.0, 1.0)) * 9.0).max(1.5);
                let mut segs = self.segments.borrow_mut();
                if segs.len() >= MAX_STROKE_SEGMENTS {
                    segs.remove(0);
                }
                segs.push(PenSegment { from: prev, to: pos, width, color });
            }
            self.active_point.set(Some(pos));
        } else {
            self.active_point.set(None);
        }
        self.invalidate_visual();
    }

    pub fn end_stroke(&self) {
        self.active_point.set(None);
        self.invalidate_visual();
    }

    pub fn clear(&self) {
        self.segments.borrow_mut().clear();
        self.active_point.set(None);
        self.tilt_x.set(0.0);
        self.tilt_y.set(0.0);
        self.twist.set(0.0);
        self.pressure.set(0.0);
        self.invalidate_visual();
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for PenDiagnosticsPad {
    fn render(this: &Self, context: &mut DrawingContext) {
        let bounds = Rect::from_size(this.bounds().size());
        let bg: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(0x14, 0x80, 0x80, 0x90)));
        context.fill_rectangle(&bg, bounds, 6.0);

        // Draw accumulated pressure/tilt/mode strokes.
        for seg in this.segments.borrow().iter() {
            let pen: Rc<dyn IPen> = Rc::new(ImmutablePen::from_uint32(seg.color.to_uint32(), seg.width));
            context.draw_line(&pen, seg.from, seg.to);
        }

        // Draw tilt reticle in the top-right corner of the pad.
        let radius = 34.0;
        let center = Point::new((bounds.width - radius - 18.0).max(radius + 8.0), radius + 14.0);
        let ring_pen: Rc<dyn IPen> =
            Rc::new(ImmutablePen::from_uint32(Color::from_argb(0x80, 0x88, 0x92, 0xA8).to_uint32(), 1.25));
        let axis_pen: Rc<dyn IPen> =
            Rc::new(ImmutablePen::from_uint32(Color::from_argb(0x45, 0x88, 0x92, 0xA8).to_uint32(), 1.0));
        context.draw_ellipse(
            None,
            Some(&ring_pen),
            Rect::new(center.x - radius, center.y - radius, radius * 2.0, radius * 2.0),
        );
        context.draw_line(&axis_pen, Point::new(center.x - radius, center.y), Point::new(center.x + radius, center.y));
        context.draw_line(&axis_pen, Point::new(center.x, center.y - radius), Point::new(center.x, center.y + radius));

        let tx = f64::from((this.tilt_x.get() / 90.0).clamp(-1.0, 1.0)) * radius;
        let ty = f64::from((this.tilt_y.get() / 90.0).clamp(-1.0, 1.0)) * radius;
        let tip = Point::new(center.x + tx, center.y + ty);
        let vec_pen: Rc<dyn IPen> =
            Rc::new(ImmutablePen::from_uint32(Color::from_rgb(0x3B, 0x82, 0xF6).to_uint32(), 2.2));
        context.draw_line(&vec_pen, center, tip);
        let dot_brush: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(0x3B, 0x82, 0xF6)));
        context.draw_ellipse(Some(&dot_brush), None, Rect::new(tip.x - 4.0, tip.y - 4.0, 8.0, 8.0));
    }
}

pub(crate) fn page() -> Ref<ContentPage> {
    let body = StackPanel::new();
    body.set_spacing(14.0);
    body.set_name(Some("PenInputPageRoot".to_owned()));

    // -------------------------------------------------------------------------
    // 1. Live Pen & Digitizer Telemetry
    // -------------------------------------------------------------------------
    let (type_tile, type_val) = metric_tile("Pointer Type", "Waiting...");
    let (press_tile, press_val) = metric_tile("Pressure", "0.000");
    let (tilt_tile, tilt_val) = metric_tile("Tilt (X / Y)", "0.0° / 0.0°");
    let (twist_tile, twist_val) = metric_tile("Twist", "0.0°");
    let (rect_tile, rect_val) = metric_tile("Contact Rect", "0 × 0");
    let (pos_tile, pos_val) = metric_tile("Position", "0.0, 0.0");

    type_val.set_name(Some("PenDiagPointerType".to_owned()));
    press_val.set_name(Some("PenDiagPressure".to_owned()));
    tilt_val.set_name(Some("PenDiagTilt".to_owned()));
    twist_val.set_name(Some("PenDiagTwist".to_owned()));

    let metrics_wrap = WrapPanel::new();
    metrics_wrap.set_item_spacing(8.0);
    metrics_wrap.set_line_spacing(8.0);
    for tile in [type_tile, press_tile, tilt_tile, twist_tile, rect_tile, pos_tile] {
        metrics_wrap.children().add(tile);
    }

    let pressure_bar = ProgressBar::new();
    pressure_bar.set_minimum(0.0);
    pressure_bar.set_maximum(100.0);
    pressure_bar.set_range_value(0.0);
    pressure_bar.set_height(8.0);

    let (b_contact, l_contact) = status_badge("In Contact");
    let (b_barrel, l_barrel) = status_badge("Barrel Button");
    let (b_eraser, l_eraser) = status_badge("Eraser");
    let (b_inverted, l_inverted) = status_badge("Inverted");
    let (b_primary, l_primary) = status_badge("Primary");

    let badges_wrap = WrapPanel::new();
    badges_wrap.set_item_spacing(6.0);
    badges_wrap.set_line_spacing(6.0);
    for b in [&b_contact, &b_barrel, &b_eraser, &b_inverted, &b_primary] {
        badges_wrap.children().add(b.clone());
    }

    let diag_stack = StackPanel::new();
    diag_stack.set_spacing(10.0);
    diag_stack.children().add(metrics_wrap);
    diag_stack.children().add(pressure_bar.clone());
    diag_stack.children().add(badges_wrap);
    body.children().add(card(
        "Live Pen & Stylus Telemetry",
        Some("Blue = standard tip, Amber = barrel button pressed, Crimson = eraser / inverted. Top-right reticle shows live X/Y tilt."),
        &diag_stack.upcast(),
    ));

    let (log_card, log) = EventLog::new(28, "Draw with a stylus, hover near the pad, or run a simulated pen stroke below.");

    // -------------------------------------------------------------------------
    // 2. Pen Pad & Simulator Controls
    // -------------------------------------------------------------------------
    let pad = PenDiagnosticsPad::new();
    pad.set_name(Some("PenDiagnosticsPad".to_owned()));

    let sim_pressure = Slider::new();
    sim_pressure.set_width(110.0);
    sim_pressure.set_minimum(0.05);
    sim_pressure.set_maximum(1.0);
    sim_pressure.set_range_value(0.75);

    let sim_tilt_x = Slider::new();
    sim_tilt_x.set_width(110.0);
    sim_tilt_x.set_minimum(-60.0);
    sim_tilt_x.set_maximum(60.0);
    sim_tilt_x.set_range_value(25.0);

    let sim_tilt_y = Slider::new();
    sim_tilt_y.set_width(110.0);
    sim_tilt_y.set_minimum(-60.0);
    sim_tilt_y.set_maximum(60.0);
    sim_tilt_y.set_range_value(-15.0);

    let sim_twist = Slider::new();
    sim_twist.set_width(110.0);
    sim_twist.set_minimum(0.0);
    sim_twist.set_maximum(359.0);
    sim_twist.set_range_value(45.0);

    let sim_barrel = CheckBox::new();
    sim_barrel.set_name(Some("PenSimBarrelCheck".to_owned()));
    sim_barrel.set_content(Some(boxed_text("Barrel")));

    let sim_eraser = CheckBox::new();
    sim_eraser.set_name(Some("PenSimEraserCheck".to_owned()));
    sim_eraser.set_content(Some(boxed_text("Eraser / Inverted")));

    let sim_btn = action_button("Simulate Pen Stroke");
    sim_btn.set_name(Some("PenSimulateStrokeBtn".to_owned()));
    {
        let pad_weak = pad.downgrade();
        let sim_pressure = sim_pressure.clone();
        let sim_tilt_x = sim_tilt_x.clone();
        let sim_tilt_y = sim_tilt_y.clone();
        let sim_twist = sim_twist.clone();
        let sim_barrel = sim_barrel.clone();
        let sim_eraser = sim_eraser.clone();
        sim_btn.click(move |_, _| {
            let Some(pad) = pad_weak.upgrade() else { return };
            let b = pad.bounds();
            let w = if b.width > 40.0 { b.width - 110.0 } else { 240.0 };
            let h = if b.height > 40.0 { b.height } else { 180.0 };
            let max_p = sim_pressure.value() as f32;
            let tx = sim_tilt_x.value() as f32;
            let ty = sim_tilt_y.value() as f32;
            let tw = sim_twist.value() as f32;
            let mut mods = RawInputModifiers::NONE;
            if sim_barrel.is_checked() == Some(true) {
                mods |= RawInputModifiers::PEN_BARREL_BUTTON;
            }
            if sim_eraser.is_checked() == Some(true) {
                mods |= RawInputModifiers::PEN_ERASER | RawInputModifiers::PEN_INVERTED;
            }
            let steps = 16usize;
            let mut pts = Vec::with_capacity(steps);
            for i in 0..steps {
                let t = i as f64 / (steps - 1) as f64;
                let x = 24.0 + t * w.max(80.0);
                let y = h * 0.5 + (t * std::f64::consts::TAU).sin() * (h * 0.25);
                let p = (max_p * (0.3 + 0.7 * (t * std::f64::consts::PI).sin() as f32)).clamp(0.05, 1.0);
                pts.push((Point::new(x, y), p, tx, ty, tw));
            }
            inject_pen_stroke(&pad, &pts, mods);
        });
    }

    let clear_btn = action_button("Clear pad");
    {
        let pad_weak = pad.downgrade();
        clear_btn.click(move |_, _| {
            if let Some(pad) = pad_weak.upgrade() {
                pad.clear();
            }
        });
    }

    let sim_bar = WrapPanel::new();
    sim_bar.set_item_spacing(12.0);
    sim_bar.set_line_spacing(6.0);
    sim_bar.children().add(labeled_control("Pressure:", &sim_pressure.upcast()));
    sim_bar.children().add(labeled_control("Tilt X:", &sim_tilt_x.upcast()));
    sim_bar.children().add(labeled_control("Tilt Y:", &sim_tilt_y.upcast()));
    sim_bar.children().add(labeled_control("Twist:", &sim_twist.upcast()));
    sim_bar.children().add(sim_barrel);
    sim_bar.children().add(sim_eraser);
    sim_bar.children().add(sim_btn);
    sim_bar.children().add(clear_btn);

    let update_telemetry = Rc::new({
        let type_val = type_val.clone();
        let press_val = press_val.clone();
        let tilt_val = tilt_val.clone();
        let twist_val = twist_val.clone();
        let rect_val = rect_val.clone();
        let pos_val = pos_val.clone();
        let pressure_bar = pressure_bar.clone();
        let b_contact = b_contact.clone();
        let l_contact = l_contact.clone();
        let b_barrel = b_barrel.clone();
        let l_barrel = l_barrel.clone();
        let b_eraser = b_eraser.clone();
        let l_eraser = l_eraser.clone();
        let b_inverted = b_inverted.clone();
        let l_inverted = l_inverted.clone();
        let b_primary = b_primary.clone();
        let l_primary = l_primary.clone();
        move |ptr_type: PointerType, is_primary: bool, pos: Point, p: &PointerPointProperties, in_contact: bool| {
            type_val.set_text(Some(&format!("{ptr_type:?}")));
            press_val.set_text(Some(&format!("{:.3}", p.pressure)));
            tilt_val.set_text(Some(&format!("{:.1}° / {:.1}°", p.x_tilt, p.y_tilt)));
            twist_val.set_text(Some(&format!("{:.1}°", p.twist)));
            rect_val.set_text(Some(&format!("{:.1} × {:.1}", p.contact_rect.width, p.contact_rect.height)));
            pos_val.set_text(Some(&format!("{:.1}, {:.1}", pos.x, pos.y)));
            pressure_bar.set_range_value(f64::from(p.pressure.clamp(0.0, 1.0)) * 100.0);
            set_badge_active(&b_contact, &l_contact, in_contact);
            set_badge_active(&b_barrel, &l_barrel, p.is_barrel_button_pressed);
            set_badge_active(&b_eraser, &l_eraser, p.is_eraser);
            set_badge_active(&b_inverted, &l_inverted, p.is_inverted);
            set_badge_active(&b_primary, &l_primary, is_primary);
        }
    });

    {
        let pad_weak = pad.downgrade();
        let update = update_telemetry.clone();
        let log = log.clone();
        pad.add_handler(InputElement::pointer_pressed_event(), move |_, e: &PointerPressedEventArgs| {
            let Some(pad) = pad_weak.upgrade() else { return };
            let pt = e.get_current_point(Some(&pad));
            pad.push_sample(pt.position, &pt.properties, true);
            update(e.pointer().type_(), e.pointer().is_primary(), pt.position, &pt.properties, true);
            e.set_handled(true);
            e.prevent_gesture_recognition();
            log.push(format!(
                "[{:?}] Down P={:.2} Tilt=({:.0},{:.0}) Twist={:.0} Barrel={} Eraser={}",
                e.pointer().type_(),
                pt.properties.pressure,
                pt.properties.x_tilt,
                pt.properties.y_tilt,
                pt.properties.twist,
                pt.properties.is_barrel_button_pressed,
                pt.properties.is_eraser
            ));
        });
    }

    {
        let pad_weak = pad.downgrade();
        let update = update_telemetry.clone();
        pad.add_handler(InputElement::pointer_moved_event(), move |_, e: &PointerEventArgs| {
            let Some(pad) = pad_weak.upgrade() else { return };
            let pt = e.get_current_point(Some(&pad));
            let in_contact = pt.properties.is_left_button_pressed
                || pt.properties.is_right_button_pressed
                || pt.properties.is_eraser;
            pad.push_sample(pt.position, &pt.properties, in_contact);
            update(e.pointer().type_(), e.pointer().is_primary(), pt.position, &pt.properties, in_contact);
            if in_contact {
                e.set_handled(true);
                e.prevent_gesture_recognition();
            }
        });
    }

    {
        let pad_weak = pad.downgrade();
        let update = update_telemetry.clone();
        let log = log.clone();
        pad.add_handler(InputElement::pointer_released_event(), move |_, e: &PointerReleasedEventArgs| {
            let Some(pad) = pad_weak.upgrade() else { return };
            let pt = e.get_current_point(Some(&pad));
            pad.end_stroke();
            update(e.pointer().type_(), e.pointer().is_primary(), pt.position, &pt.properties, false);
            log.push(format!("[{:?}] Up at ({:.1}, {:.1})", e.pointer().type_(), pt.position.x, pt.position.y));
        });
    }

    {
        let pad_weak = pad.downgrade();
        let log = log.clone();
        pad.add_handler(InputElement::pointer_capture_lost_event(), move |_, _: &PointerCaptureLostEventArgs| {
            if let Some(pad) = pad_weak.upgrade() {
                pad.end_stroke();
            }
            log.push("[Pen] PointerCaptureLost");
        });
    }

    let pad_stack = StackPanel::new();
    pad_stack.set_spacing(10.0);
    pad_stack.children().add(sim_bar);
    pad_stack.children().add(stage_box(&pad.upcast(), Thickness::uniform(6.0)));

    body.children().add(card(
        "Interactive Stylus Canvas & Pen Simulator",
        Some("Draw directly with a stylus or mouse, or configure sliders and click Simulate Pen Stroke to test PenDevice."),
        &pad_stack.upcast(),
    ));

    body.children().add(log_card);

    page_shell(
        "Pen & Stylus",
        "Inspect stylus pressure, X/Y tilt, barrel twist, eraser/inverted modes, contact geometry, and pressure-modulated strokes.",
        body,
    )
}
