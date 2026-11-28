//! Embeddable FerroUI custom Visual Controls styled with the host's stock FerroUI theme:
//! - [`GraphMapperControl`]: Interactive Bezier / Sine / Parabola / Gaussian curve shaper
//! - [`MdSliderControl`]: Interactive 2D XY Multi-Dimensional joystick pad (`[0..1] × [0..1]`)

use crate::theme::NodePalette;
use crate::types::GraphCurveKind;
use ferroui_base::input::{
    IPointer, InputElement, InputElementImpl, Key, KeyEventArgs, KeyModifiers,
    PointerCaptureLostEventArgs, PointerEventArgs, PointerPressedEventArgs,
    PointerReleasedEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::immutable::{ImmutableDashStyle, ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{
    BoxShadows, DrawingContext, IBrush, IImmutableBrush, IPen, PenLineCap, StreamGeometry,
};
use ferroui_base::platform::IGeometryContext;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect,
    Ref, StyledElementImpl, VisualImpl,
};
use ferroui_controls::{Control, ControlImpl};
use ferroui_view::ViewClass;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Paint objects are shared between frames and rebuilt only when semantic colors change.
struct WidgetPaint {
    colors: NodePalette,
    background: Rc<dyn IBrush>,
    grid: Rc<dyn IPen>,
    border: Rc<dyn IPen>,
    curve: Rc<dyn IPen>,
    guide: Rc<dyn IPen>,
    handle_fill: Rc<dyn IBrush>,
    handle_ring: Rc<dyn IPen>,
    active_ring: Rc<dyn IPen>,
}

impl WidgetPaint {
    fn new(colors: NodePalette) -> Self {
        let guide_brush: Rc<dyn IImmutableBrush> =
            Rc::new(ImmutableSolidColorBrush::from_uint32(colors.secondary));
        Self {
            colors,
            background: Rc::new(ImmutableSolidColorBrush::from_uint32(colors.panel)),
            grid: Rc::new(ImmutablePen::from_uint32(colors.grid, 1.0)),
            border: Rc::new(ImmutablePen::from_uint32(colors.stroke, 1.0)),
            curve: Rc::new(ImmutablePen::from_uint32(colors.accent, 2.0)),
            guide: Rc::new(ImmutablePen::new(
                Some(guide_brush),
                1.0,
                Some(Rc::new(ImmutableDashStyle::new(Some(&[3.0, 3.0]), 0.0))),
                PenLineCap::Round,
                Default::default(),
                4.0,
            )),
            handle_fill: Rc::new(ImmutableSolidColorBrush::from_uint32(colors.surface)),
            handle_ring: Rc::new(ImmutablePen::from_uint32(colors.text, 1.5)),
            active_ring: Rc::new(ImmutablePen::from_uint32(colors.accent, 2.0)),
        }
    }
}

fn refresh_paint(cache: &RefCell<Option<WidgetPaint>>) {
    let colors = NodePalette::from_theme();
    let mut paint = cache.borrow_mut();
    if paint.as_ref().is_none_or(|paint| paint.colors != colors) {
        *paint = Some(WidgetPaint::new(colors));
    }
}

fn keyboard_position(mut point: [f64; 2], event: &KeyEventArgs, y_up: bool) -> Option<[f64; 2]> {
    let step = if event.key_modifiers.contains(KeyModifiers::SHIFT) {
        0.001
    } else {
        0.01
    };
    match event.key {
        Key::Left => point[0] -= step,
        Key::Right => point[0] += step,
        Key::Up => point[1] += if y_up { step } else { -step },
        Key::Down => point[1] += if y_up { -step } else { step },
        Key::Home => point = [0.0, 0.0],
        Key::End => point = [1.0, 1.0],
        _ => return None,
    }
    Some([point[0].clamp(0.0, 1.0), point[1].clamp(0.0, 1.0)])
}

fn release_capture(captured: &RefCell<Option<Rc<dyn IPointer>>>) {
    // Capture loss may synchronously reenter the control. Do not retain a RefMut.
    let pointer = captured.borrow_mut().take();
    if let Some(pointer) = pointer {
        pointer.capture(None);
    }
}

// =============================================================================
// 1. Interactive Graph Mapper Control
// =============================================================================

#[repr(C)]
pub struct GraphMapperControl {
    base: Control,
    curve: Cell<GraphCurveKind>,
    p1: Cell<[f64; 2]>,
    p2: Cell<[f64; 2]>,
    dragging_handle: Cell<Option<u8>>,
    drag_start: Cell<Option<([f64; 2], [f64; 2])>>,
    captured_pointer: RefCell<Option<Rc<dyn IPointer>>>,
    on_changed: RefCell<Option<Rc<dyn Fn(GraphCurveKind, [f64; 2], [f64; 2])>>>,
    on_edit_started: RefCell<Option<Rc<dyn Fn()>>>,
    selected_handle: Cell<u8>,
    paint: RefCell<Option<WidgetPaint>>,
}

ferro_class!(GraphMapperControl: Control);
ferro_impl_classes!(
    GraphMapperControl: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    ControlImpl
);
ferro_class_info!(GraphMapperControl {
    new: GraphMapperControl::new
});

impl ViewClass for GraphMapperControl {
    fn create() -> Ref<Self> {
        Self::new()
    }
}

impl GraphMapperControl {
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            curve: Cell::new(GraphCurveKind::Bezier),
            p1: Cell::new([0.25, 0.80]),
            p2: Cell::new([0.75, 0.20]),
            dragging_handle: Cell::new(None),
            drag_start: Cell::new(None),
            captured_pointer: RefCell::new(None),
            on_changed: RefCell::new(None),
            on_edit_started: RefCell::new(None),
            selected_handle: Cell::new(1),
            paint: RefCell::new(None),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.set_clip_to_bounds(true);
        this.set_focusable(true);
        this
    }

    pub fn configure(
        &self,
        curve: GraphCurveKind,
        p1: [f64; 2],
        p2: [f64; 2],
        on_changed: Rc<dyn Fn(GraphCurveKind, [f64; 2], [f64; 2])>,
    ) {
        self.curve.set(curve);
        self.p1.set(p1);
        self.p2.set(p2);
        *self.on_changed.borrow_mut() = Some(on_changed);
        self.invalidate_visual();
    }

    pub fn set_curve(&self, curve: GraphCurveKind) {
        self.curve.set(curve);
        self.invalidate_visual();
    }

    /// Records one transaction before a pointer gesture or keyboard adjustment.
    pub fn on_edit_started(&self, callback: Rc<dyn Fn()>) {
        *self.on_edit_started.borrow_mut() = Some(callback);
    }

    fn begin_edit(&self) {
        if let Some(callback) = self.on_edit_started.borrow().as_ref() {
            callback();
        }
    }

    fn cancel_drag(&self) -> bool {
        let start = self.drag_start.take();
        self.dragging_handle.set(None);
        release_capture(&self.captured_pointer);
        let Some((first, second)) = start else {
            return false;
        };
        if self.p1.get() != first || self.p2.get() != second {
            self.p1.set(first);
            self.p2.set(second);
            if let Some(callback) = self.on_changed.borrow().as_ref() {
                callback(self.curve.get(), first, second);
            }
            self.invalidate_visual();
        }
        true
    }

    fn norm_to_px(&self, p: [f64; 2]) -> Point {
        let b = self.bounds();
        let pad = 8.0;
        let w = (b.width - pad * 2.0).max(1.0);
        let h = (b.height - pad * 2.0).max(1.0);
        Point::new(
            pad + p[0].clamp(0.0, 1.0) * w,
            pad + (1.0 - p[1].clamp(0.0, 1.0)) * h,
        )
    }

    fn px_to_norm(&self, pt: Point) -> [f64; 2] {
        let b = self.bounds();
        let pad = 8.0;
        let w = (b.width - pad * 2.0).max(1.0);
        let h = (b.height - pad * 2.0).max(1.0);
        [
            ((pt.x - pad) / w).clamp(0.0, 1.0),
            (1.0 - (pt.y - pad) / h).clamp(0.0, 1.0),
        ]
    }
}

impl InputElementImpl for GraphMapperControl {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        if !e.properties().is_left_button_pressed {
            return;
        }
        e.set_handled(true);
        this.focus();
        let input: Ref<InputElement> = this.to_ref().upcast();
        e.pointer().capture(Some(&input));
        *this.captured_pointer.borrow_mut() = Some(e.pointer().clone());
        this.drag_start.set(Some((this.p1.get(), this.p2.get())));
        let pt = e.get_position(Some(this));
        let h1 = this.norm_to_px(this.p1.get());
        let h2 = this.norm_to_px(this.p2.get());
        let d1 = (pt.x - h1.x).powi(2) + (pt.y - h1.y).powi(2);
        let d2 = (pt.x - h2.x).powi(2) + (pt.y - h2.y).powi(2);
        let pick = if d1 <= d2 { 1 } else { 2 };
        this.dragging_handle.set(Some(pick));
        this.selected_handle.set(pick);
        this.begin_edit();
        let n = this.px_to_norm(pt);
        if pick == 1 {
            this.p1.set(n);
        } else {
            this.p2.set(n);
        }
        if let Some(cb) = this.on_changed.borrow().as_ref() {
            cb(this.curve.get(), this.p1.get(), this.p2.get());
        }
        this.invalidate_visual();
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        if let Some(pick) = this.dragging_handle.get() {
            e.set_handled(true);
            let n = this.px_to_norm(e.get_position(Some(this)));
            if pick == 1 {
                this.p1.set(n);
            } else {
                this.p2.set(n);
            }
            if let Some(cb) = this.on_changed.borrow().as_ref() {
                cb(this.curve.get(), this.p1.get(), this.p2.get());
            }
            this.invalidate_visual();
        }
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        if this.dragging_handle.take().is_some() {
            e.set_handled(true);
            this.drag_start.set(None);
            release_capture(&this.captured_pointer);
        }
    }

    fn on_pointer_capture_lost(this: &Self, _e: &PointerCaptureLostEventArgs) {
        this.dragging_handle.set(None);
        this.drag_start.set(None);
        this.captured_pointer.borrow_mut().take();
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        if e.handled() {
            return;
        }
        if e.key == Key::Escape {
            if this.cancel_drag() {
                e.set_handled(true);
            }
            return;
        }
        if e.key == Key::Space {
            this.selected_handle
                .set(if this.selected_handle.get() == 1 {
                    2
                } else {
                    1
                });
            this.invalidate_visual();
            e.set_handled(true);
            return;
        }
        let handle = if this.selected_handle.get() == 1 {
            &this.p1
        } else {
            &this.p2
        };
        let Some(next) = keyboard_position(handle.get(), e, true) else {
            return;
        };
        e.set_handled(true);
        if next != handle.get() {
            if this.drag_start.get().is_none() {
                this.begin_edit();
            }
            handle.set(next);
            if let Some(callback) = this.on_changed.borrow().as_ref() {
                callback(this.curve.get(), this.p1.get(), this.p2.get());
            }
            this.invalidate_visual();
        }
    }
}

impl VisualImpl for GraphMapperControl {
    fn render(this: &Self, dc: &mut DrawingContext) {
        let b = this.bounds();
        let w = b.width.max(20.0);
        let h = b.height.max(20.0);
        refresh_paint(&this.paint);
        let paint = this.paint.borrow();
        let paint = paint.as_ref().expect("paint initialized");
        let grid_pen = &paint.grid;
        let curve_pen = &paint.curve;
        dc.draw_rectangle(
            Some(&paint.background),
            Some(&paint.border),
            Rect::new(0.0, 0.0, w, h),
            0.0,
            0.0,
            &BoxShadows::default(),
        );

        // Crisp 4x4 Grasshopper drafting grid
        for i in 1..4 {
            let t = i as f64 / 4.0;
            let gx = 8.0 + (w - 16.0) * t;
            let gy = 8.0 + (h - 16.0) * t;
            dc.draw_line(grid_pen, Point::new(gx, 8.0), Point::new(gx, h - 8.0));
            dc.draw_line(grid_pen, Point::new(8.0, gy), Point::new(w - 8.0, gy));
        }

        let curve = this.curve.get();
        let p1 = this.p1.get();
        let p2 = this.p2.get();

        // Sampled smooth curve
        let geom = StreamGeometry::new();
        {
            let mut ctx = geom.open();
            for step in 0..=40 {
                let x = step as f64 / 40.0;
                let y = curve.evaluate(x, p1, p2);
                let pt = this.norm_to_px([x, y]);
                if step == 0 {
                    ctx.begin_figure(pt, false);
                } else {
                    ctx.line_to(pt, true);
                }
            }
            ctx.end_figure(false);
            ctx.dispose();
        }
        dc.draw_geometry(None, Some(curve_pen), &geom.upcast());

        let hp1 = this.norm_to_px(p1);
        let hp2 = this.norm_to_px(p2);
        if curve == GraphCurveKind::Bezier {
            dc.draw_line(&paint.guide, this.norm_to_px([0.0, 0.0]), hp1);
            dc.draw_line(&paint.guide, this.norm_to_px([1.0, 1.0]), hp2);
        }
        let first_ring = if this.selected_handle.get() == 1 {
            &paint.active_ring
        } else {
            &paint.handle_ring
        };
        let second_ring = if this.selected_handle.get() == 2 {
            &paint.active_ring
        } else {
            &paint.handle_ring
        };
        dc.draw_ellipse_at(Some(&paint.handle_fill), Some(first_ring), hp1, 5.0, 5.0);
        dc.draw_ellipse_at(Some(&paint.handle_fill), Some(second_ring), hp2, 5.0, 5.0);
    }
}

// =============================================================================
// 2. Authentic Rhino Grasshopper 2D MD Slider Control
// =============================================================================

#[repr(C)]
pub struct MdSliderControl {
    base: Control,
    pos: Cell<[f64; 2]>,
    dragging: Cell<bool>,
    drag_start: Cell<Option<[f64; 2]>>,
    captured_pointer: RefCell<Option<Rc<dyn IPointer>>>,
    on_changed: RefCell<Option<Rc<dyn Fn(f64, f64)>>>,
    on_edit_started: RefCell<Option<Rc<dyn Fn()>>>,
    paint: RefCell<Option<WidgetPaint>>,
}

ferro_class!(MdSliderControl: Control);
ferro_impl_classes!(
    MdSliderControl: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    ControlImpl
);
ferro_class_info!(MdSliderControl {
    new: MdSliderControl::new
});

impl ViewClass for MdSliderControl {
    fn create() -> Ref<Self> {
        Self::new()
    }
}

impl MdSliderControl {
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            pos: Cell::new([0.5, 0.5]),
            dragging: Cell::new(false),
            drag_start: Cell::new(None),
            captured_pointer: RefCell::new(None),
            on_changed: RefCell::new(None),
            on_edit_started: RefCell::new(None),
            paint: RefCell::new(None),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.set_clip_to_bounds(true);
        this.set_focusable(true);
        this
    }

    pub fn configure(&self, x: f64, y: f64, on_changed: Rc<dyn Fn(f64, f64)>) {
        self.pos.set([x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)]);
        *self.on_changed.borrow_mut() = Some(on_changed);
        self.invalidate_visual();
    }

    /// Records one transaction before a pointer gesture or keyboard adjustment.
    pub fn on_edit_started(&self, callback: Rc<dyn Fn()>) {
        *self.on_edit_started.borrow_mut() = Some(callback);
    }

    fn begin_edit(&self) {
        if let Some(callback) = self.on_edit_started.borrow().as_ref() {
            callback();
        }
    }

    fn cancel_drag(&self) -> bool {
        let start = self.drag_start.take();
        self.dragging.set(false);
        release_capture(&self.captured_pointer);
        let Some(start) = start else {
            return false;
        };
        if self.pos.get() != start {
            self.pos.set(start);
            if let Some(callback) = self.on_changed.borrow().as_ref() {
                callback(start[0], start[1]);
            }
            self.invalidate_visual();
        }
        true
    }

    fn update_from_px(&self, pt: Point) {
        let b = self.bounds();
        let pad = 7.0;
        let w = (b.width - pad * 2.0).max(1.0);
        let h = (b.height - pad * 2.0).max(1.0);
        let nx = ((pt.x - pad) / w).clamp(0.0, 1.0);
        let ny = ((pt.y - pad) / h).clamp(0.0, 1.0);
        self.pos.set([nx, ny]);
        if let Some(cb) = self.on_changed.borrow().as_ref() {
            cb(nx, ny);
        }
        self.invalidate_visual();
    }
}

impl InputElementImpl for MdSliderControl {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        if !e.properties().is_left_button_pressed {
            return;
        }
        e.set_handled(true);
        this.focus();
        let input: Ref<InputElement> = this.to_ref().upcast();
        e.pointer().capture(Some(&input));
        *this.captured_pointer.borrow_mut() = Some(e.pointer().clone());
        this.drag_start.set(Some(this.pos.get()));
        this.dragging.set(true);
        this.begin_edit();
        this.update_from_px(e.get_position(Some(this)));
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        if this.dragging.get() {
            e.set_handled(true);
            this.update_from_px(e.get_position(Some(this)));
        }
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        if this.dragging.replace(false) {
            e.set_handled(true);
            this.drag_start.set(None);
            release_capture(&this.captured_pointer);
        }
    }

    fn on_pointer_capture_lost(this: &Self, _e: &PointerCaptureLostEventArgs) {
        this.dragging.set(false);
        this.drag_start.set(None);
        this.captured_pointer.borrow_mut().take();
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        if e.handled() {
            return;
        }
        if e.key == Key::Escape {
            if this.cancel_drag() {
                e.set_handled(true);
            }
            return;
        }
        let Some(next) = keyboard_position(this.pos.get(), e, false) else {
            return;
        };
        e.set_handled(true);
        if next != this.pos.get() {
            if this.drag_start.get().is_none() {
                this.begin_edit();
            }
            this.pos.set(next);
            if let Some(callback) = this.on_changed.borrow().as_ref() {
                callback(next[0], next[1]);
            }
            this.invalidate_visual();
        }
    }
}

impl VisualImpl for MdSliderControl {
    fn render(this: &Self, dc: &mut DrawingContext) {
        let b = this.bounds();
        let w = b.width.max(20.0);
        let h = b.height.max(20.0);
        refresh_paint(&this.paint);
        let paint = this.paint.borrow();
        let paint = paint.as_ref().expect("paint initialized");
        let grid_pen = &paint.grid;
        let cross_pen = &paint.guide;
        dc.draw_rectangle(
            Some(&paint.background),
            Some(&paint.border),
            Rect::new(0.0, 0.0, w, h),
            0.0,
            0.0,
            &BoxShadows::default(),
        );

        for i in 1..4 {
            let t = i as f64 / 4.0;
            let gx = 7.0 + (w - 14.0) * t;
            let gy = 7.0 + (h - 14.0) * t;
            dc.draw_line(grid_pen, Point::new(gx, 7.0), Point::new(gx, h - 7.0));
            dc.draw_line(grid_pen, Point::new(7.0, gy), Point::new(w - 7.0, gy));
        }

        let [nx, ny] = this.pos.get();
        let px = 7.0 + nx * (w - 14.0);
        let py = 7.0 + ny * (h - 14.0);
        dc.draw_line(cross_pen, Point::new(px, 7.0), Point::new(px, h - 7.0));
        dc.draw_line(cross_pen, Point::new(7.0, py), Point::new(w - 7.0, py));
        dc.draw_ellipse_at(
            Some(&paint.handle_fill),
            Some(&paint.active_ring),
            Point::new(px, py),
            5.0,
            5.0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::input::{PointerPointProperties, PointerType};
    use std::any::Any;

    #[derive(Default)]
    struct CapturingPointer {
        captured: RefCell<Option<Ref<InputElement>>>,
    }

    impl IPointer for CapturingPointer {
        fn id(&self) -> i32 {
            1
        }
        fn capture(&self, target: Option<&Ref<InputElement>>) {
            *self.captured.borrow_mut() = target.cloned();
        }
        fn captured(&self) -> Option<Ref<InputElement>> {
            self.captured.borrow().clone()
        }
        fn type_(&self) -> PointerType {
            PointerType::Mouse
        }
        fn is_primary(&self) -> bool {
            true
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    fn press(control: &Control, pointer: Rc<dyn IPointer>) -> PointerPressedEventArgs {
        PointerPressedEventArgs::new(
            control.to_ref(),
            pointer,
            control,
            Point::new(20.0, 20.0),
            1,
            PointerPointProperties {
                is_left_button_pressed: true,
                ..PointerPointProperties::default()
            },
            KeyModifiers::empty(),
            1,
        )
    }

    fn key(key: Key, modifiers: KeyModifiers) -> KeyEventArgs {
        let mut event = KeyEventArgs::new();
        event.key = key;
        event.key_modifiers = modifiers;
        event
    }

    #[test]
    fn mapper_keyboard_edits_selected_handle_and_starts_undo_before_change() {
        let mapper = GraphMapperControl::new();
        let transactions = Rc::new(Cell::new(0));
        let changes = Rc::new(RefCell::new(Vec::new()));
        let transaction_count = transactions.clone();
        mapper.on_edit_started(Rc::new(move || {
            transaction_count.set(transaction_count.get() + 1)
        }));
        let observed = changes.clone();
        let transaction_count = transactions.clone();
        mapper.configure(
            GraphCurveKind::Bezier,
            [0.25, 0.8],
            [0.75, 0.2],
            Rc::new(move |_, first, second| {
                assert!(transaction_count.get() > 0);
                observed.borrow_mut().push((first, second));
            }),
        );

        let right = key(Key::Right, KeyModifiers::empty());
        <GraphMapperControl as InputElementImpl>::on_key_down(&mapper, &right);
        assert!(right.handled());
        assert_eq!(mapper.p1.get(), [0.26, 0.8]);
        assert_eq!(mapper.p2.get(), [0.75, 0.2]);

        let space = key(Key::Space, KeyModifiers::empty());
        <GraphMapperControl as InputElementImpl>::on_key_down(&mapper, &space);
        let up = key(Key::Up, KeyModifiers::SHIFT);
        <GraphMapperControl as InputElementImpl>::on_key_down(&mapper, &up);
        assert!((mapper.p2.get()[1] - 0.201).abs() < 1e-12);
        assert_eq!(transactions.get(), 2);
        assert_eq!(changes.borrow().len(), 2);
    }

    #[test]
    fn xy_keyboard_preserves_screen_y_direction_and_clamps_at_limits() {
        let slider = MdSliderControl::new();
        slider.configure(0.5, 0.5, Rc::new(|_, _| {}));
        let up = key(Key::Up, KeyModifiers::empty());
        <MdSliderControl as InputElementImpl>::on_key_down(&slider, &up);
        assert_eq!(slider.pos.get(), [0.5, 0.49]);
        let home = key(Key::Home, KeyModifiers::empty());
        <MdSliderControl as InputElementImpl>::on_key_down(&slider, &home);
        let left = key(Key::Left, KeyModifiers::SHIFT);
        <MdSliderControl as InputElementImpl>::on_key_down(&slider, &left);
        assert_eq!(slider.pos.get(), [0.0, 0.0]);
        let end = key(Key::End, KeyModifiers::empty());
        <MdSliderControl as InputElementImpl>::on_key_down(&slider, &end);
        assert_eq!(slider.pos.get(), [1.0, 1.0]);
    }

    #[test]
    fn mapper_escape_restores_drag_start_releases_capture_and_keeps_one_transaction() {
        let mapper = GraphMapperControl::new();
        let original = ([0.25, 0.8], [0.75, 0.2]);
        let edits = Rc::new(Cell::new(0));
        let counted = edits.clone();
        mapper.on_edit_started(Rc::new(move || counted.set(counted.get() + 1)));
        let changes = Rc::new(RefCell::new(Vec::new()));
        let observed = changes.clone();
        mapper.configure(
            GraphCurveKind::Bezier,
            original.0,
            original.1,
            Rc::new(move |_, first, second| observed.borrow_mut().push((first, second))),
        );
        let pointer = Rc::new(CapturingPointer::default());
        let pressed = press(&mapper, pointer.clone());
        <GraphMapperControl as InputElementImpl>::on_pointer_pressed(&mapper, &pressed);
        assert!(pointer.captured().is_some());
        assert_ne!((mapper.p1.get(), mapper.p2.get()), original);
        let right = key(Key::Right, KeyModifiers::SHIFT);
        <GraphMapperControl as InputElementImpl>::on_key_down(&mapper, &right);
        assert_eq!(edits.get(), 1);

        let escape = key(Key::Escape, KeyModifiers::empty());
        <GraphMapperControl as InputElementImpl>::on_key_down(&mapper, &escape);
        assert!(escape.handled());
        assert!(pointer.captured().is_none());
        assert!(mapper.dragging_handle.get().is_none());
        assert!(mapper.drag_start.get().is_none());
        assert_eq!((mapper.p1.get(), mapper.p2.get()), original);
        assert_eq!(changes.borrow().last(), Some(&original));
        assert_eq!(edits.get(), 1);
        let second_escape = key(Key::Escape, KeyModifiers::empty());
        <GraphMapperControl as InputElementImpl>::on_key_down(&mapper, &second_escape);
        assert!(!second_escape.handled());
    }

    #[test]
    fn xy_escape_restores_drag_start_through_callback_and_releases_capture() {
        let slider = MdSliderControl::new();
        let original = [0.4, 0.6];
        let edits = Rc::new(Cell::new(0));
        let counted = edits.clone();
        slider.on_edit_started(Rc::new(move || counted.set(counted.get() + 1)));
        let observed = Rc::new(Cell::new([0.0, 0.0]));
        let changed = observed.clone();
        slider.configure(
            original[0],
            original[1],
            Rc::new(move |x, y| changed.set([x, y])),
        );
        let pointer = Rc::new(CapturingPointer::default());
        let pressed = press(&slider, pointer.clone());
        <MdSliderControl as InputElementImpl>::on_pointer_pressed(&slider, &pressed);
        assert!(pointer.captured().is_some());
        assert_ne!(slider.pos.get(), original);
        let down = key(Key::Down, KeyModifiers::empty());
        <MdSliderControl as InputElementImpl>::on_key_down(&slider, &down);
        let escape = key(Key::Escape, KeyModifiers::empty());
        <MdSliderControl as InputElementImpl>::on_key_down(&slider, &escape);
        assert!(escape.handled());
        assert!(pointer.captured().is_none());
        assert!(!slider.dragging.get());
        assert!(slider.drag_start.get().is_none());
        assert_eq!(slider.pos.get(), original);
        assert_eq!(observed.get(), original);
        assert_eq!(edits.get(), 1);
    }
}
