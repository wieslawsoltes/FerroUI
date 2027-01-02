//! The bar on which the stops of a gradient are moved.

use super::solid;
use crate::tiles::subscribe;
use ferroui_base::input::{
    InputElement, InputElementImpl, InputElementImplExt, Key, KeyEventArgs, PointerEventArgs, PointerPressedEventArgs,
    PointerReleasedEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::immutable::{ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutablePen};
use ferroui_base::media::{Color, DrawingContext, GradientSpreadMethod, IBrush, IPen, PenLineCap, PenLineJoin};
use ferroui_base::reactive::Subscription;
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect, Ref, RelativePoint, RelativeUnit, Size,
    StyledElementImpl, VisualImpl,
};
use ferroui_controls::{Control, ControlImpl};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What is done to the stops with the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StopChange {
    /// A stop goes to another place, from 0 to 1.
    Move(usize, f64),
    Add(f64),
    Remove(usize),
}

const BAR: f64 = 16.0;
const HANDLE: f64 = 10.0;

/// A gradient with a handle for each of its stops. A double click on the bar adds one, and Delete or
/// a drag off the bar removes it.
#[repr(C)]
pub struct GradientBar {
    base: Control,
    stops: RefCell<Vec<(f64, Color)>>,
    chosen: Cell<usize>,
    dragged: Cell<bool>,
    selected: Rc<HandlerList<dyn Fn(usize)>>,
    changed: Rc<HandlerList<dyn Fn(StopChange)>>,
}

ferro_class!(GradientBar: Control);
ferroui_base::ferro_class_info!(GradientBar { new: GradientBar::new });
ferro_impl_classes!(GradientBar: StyledElementImpl, InteractiveImpl, ControlImpl, FerroObjectImpl);

fn pen(color: Color, width: f64) -> Rc<dyn IPen> {
    let brush = Rc::new(ferroui_base::media::immutable::ImmutableSolidColorBrush::new(color));
    Rc::new(ImmutablePen::new(Some(brush), width, None, PenLineCap::Flat, PenLineJoin::Miter, 10.0))
}

impl LayoutableImpl for GradientBar {
    fn measure_override(_this: &Self, available: Size) -> Size {
        let width = if available.width.is_finite() { available.width } else { 160.0 };
        Size::new(width, BAR + HANDLE + 4.0)
    }
}

impl VisualImpl for GradientBar {
    fn render(this: &Self, context: &mut DrawingContext) {
        let size = this.bounds().size();
        let clear = solid(Color::from_argb(0, 255, 255, 255));
        context.draw_rectangle(Some(&clear), None, Rect::from_size(size), 0.0, 0.0, &Default::default());
        let stops = this.stops.borrow();
        let mut sorted = stops.clone();
        sorted.sort_by(|one, two| one.0.total_cmp(&two.0));
        let point = |x: f64| RelativePoint::new(x, 0.0, RelativeUnit::Relative);
        let drawn: Vec<_> = sorted.iter().map(|(offset, color)| ImmutableGradientStop::new(*offset, *color)).collect();
        let brush: Rc<dyn IBrush> = Rc::new(ImmutableLinearGradientBrush::new(
            &drawn,
            1.0,
            None,
            None,
            GradientSpreadMethod::Pad,
            Some(point(0.0)),
            Some(point(1.0)),
            None,
        ));
        let bar = Rect::new(HANDLE / 2.0, 0.5, size.width - HANDLE, BAR);
        let edge = pen(Color::from_argb(0x80, 0x80, 0x80, 0x80), 1.0);
        context.draw_rectangle(Some(&brush), Some(&edge), bar, 2.0, 2.0, &Default::default());
        let chosen = this.chosen.get();
        for (index, (offset, color)) in stops.iter().enumerate() {
            let middle = bar.x + offset * bar.width;
            let handle = Rect::new(middle - HANDLE / 2.0, BAR + 3.0, HANDLE, HANDLE);
            let edge = match index == chosen {
                true => pen(Color::from_rgb(0x2B, 0x7C, 0xD3), 2.0),
                false => pen(Color::from_argb(0xC0, 0x60, 0x60, 0x60), 1.0),
            };
            context.draw_rectangle(Some(&solid(*color)), Some(&edge), handle, 2.0, 2.0, &Default::default());
        }
    }
}

impl InputElementImpl for GradientBar {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        let at = e.get_position(Some(this));
        this.focus();
        match this.stop_at(at) {
            Some(stop) => {
                this.dragged.set(true);
                e.pointer().capture(Some(&this.to_ref().upcast()));
                this.choose(stop);
            }
            None if e.click_count() == 2 => {
                let count = this.stops.borrow().len();
                this.change(StopChange::Add(this.offset_at(at)));
                this.choose(count);
            }
            None => {}
        }
        e.set_handled(true);
        Self::parent_on_pointer_pressed(this, e);
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        if this.dragged.get() {
            let at = e.get_position(Some(this));
            let stop = this.chosen.get();
            if at.y > BAR + HANDLE + 40.0 && this.stops.borrow().len() > 2 {
                this.dragged.set(false);
                this.change(StopChange::Remove(stop));
            } else {
                this.change(StopChange::Move(stop, this.offset_at(at)));
            }
        }
        Self::parent_on_pointer_moved(this, e);
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        if this.dragged.take() {
            e.pointer().capture(None);
        }
        Self::parent_on_pointer_released(this, e);
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        let (stop, count) = (this.chosen.get(), this.stops.borrow().len());
        let Some(offset) = this.stops.borrow().get(stop).map(|(offset, _)| *offset) else { return };
        match e.key {
            Key::Left => this.change(StopChange::Move(stop, (offset - 0.01).max(0.0))),
            Key::Right => this.change(StopChange::Move(stop, (offset + 0.01).min(1.0))),
            Key::Delete | Key::Back if count > 2 => this.change(StopChange::Remove(stop)),
            _ => return Self::parent_on_key_down(this, e),
        }
        e.set_handled(true);
    }
}

impl GradientBar {
    fn static_constructor() {
        InputElement::focusable_property().override_default_value::<GradientBar>(true);
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            stops: RefCell::default(),
            chosen: Cell::new(0),
            dragged: Cell::new(false),
            selected: Rc::new(HandlerList::new()),
            changed: Rc::new(HandlerList::new()),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The stops with their places from 0 to 1, and the one that is chosen.
    pub fn set_stops(&self, stops: Vec<(f64, Color)>, chosen: usize) {
        if *self.stops.borrow() != stops || self.chosen.get() != chosen {
            *self.stops.borrow_mut() = stops;
            self.chosen.set(chosen);
            self.invalidate_visual();
        }
    }

    /// Calls a handler when another stop is chosen.
    pub fn selected(&self, handler: impl Fn(usize) + 'static) -> Subscription {
        subscribe(&self.selected, Rc::new(handler))
    }

    /// Calls a handler with what is to be done to the stops.
    pub fn changed(&self, handler: impl Fn(StopChange) + 'static) -> Subscription {
        subscribe(&self.changed, Rc::new(handler))
    }

    fn offset_at(&self, at: Point) -> f64 {
        ((at.x - HANDLE / 2.0) / (self.bounds().width - HANDLE).max(1.0)).clamp(0.0, 1.0)
    }

    fn stop_at(&self, at: Point) -> Option<usize> {
        let place = |offset: f64| HANDLE / 2.0 + offset * (self.bounds().width - HANDLE);
        let stops = self.stops.borrow();
        let near = stops.iter().enumerate().map(|(index, (offset, _))| (index, (place(*offset) - at.x).abs()));
        let (index, distance) = near.min_by(|one, two| one.1.total_cmp(&two.1))?;
        (distance <= HANDLE && at.y > BAR).then_some(index)
    }

    fn choose(&self, stop: usize) {
        for (_, handler) in self.selected.snapshot().iter() {
            handler(stop);
        }
    }

    fn change(&self, change: StopChange) {
        for (_, handler) in self.changed.snapshot().iter() {
            handler(change);
        }
    }
}
