use crate::panel::PanelImplExt;
use crate::{Control, ControlImpl, Panel, PanelImpl};
use ferroui_base::collections::{NotifyCollectionChangedAction, NotifyCollectionChangedEventArgs};
use ferroui_base::input::{INavigableContainer, InputElement, InputElementImpl, NavigationDirection};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_property, instantiate, AttachedProperty, FerroObject, FerroObjectImpl, FerroProperty, Point, Rect, Ref, Size, StyledElementImpl, Visual, VisualImpl,
};
use std::cell::Cell;

/// What a child is known by among the children of a canvas.
fn address_of(child: &Control) -> usize {
    std::ptr::from_ref(child) as usize
}

/// A panel that displays child controls at arbitrary locations.
///
/// Unlike other [`Panel`] implementations, the canvas doesn't lay out its
/// children in any particular layout. Instead, the positioning of each child
/// control is defined by the `Canvas.Left`, `Canvas.Top`, `Canvas.Right` and
/// `Canvas.Bottom` attached properties.
#[repr(C)]
pub struct Canvas {
    base: Panel,
    /// The children that were given another place since the canvas was arranged, by address: they
    /// are compared with the children the canvas has then, and never followed.
    moved: Cell<Vec<usize>>,
    /// Whether every child is to be placed: the canvas was not arranged yet, or as many were given
    /// another place as there are.
    all_moved: Cell<bool>,
    /// Whether a child is placed from the right or the bottom: it moves with the size of the canvas.
    has_right_or_bottom: Cell<bool>,
    /// The size the canvas was arranged at last.
    arranged_size: Cell<Size>,
}

ferro_class! {
    Canvas: Panel, virtuals CanvasImpl: PanelImpl {
        /// Arranges a single child within the size allocated to the canvas.
        fn arrange_child(this, child: &Ref<Control>, final_size: Size);
    }
}
ferroui_base::ferro_class_info!(Canvas { new: Canvas::new });

ferro_impl_classes!(Canvas: StyledElementImpl, VisualImpl, InteractiveImpl, InputElementImpl, ControlImpl);

ferroui_base::ferro_impl_classes!(Canvas: FerroObjectImpl);

#[ferroui_base::ferro_override]
impl PanelImpl for Canvas {
    fn children_changed(this: &Self, e: &NotifyCollectionChangedEventArgs<'_, Ref<Control>>) {
        // The other children stay where they are, whatever comes, goes or changes its order.
        if e.action != NotifyCollectionChangedAction::Move {
            e.new_items.iter().for_each(|child| this.child_moved(child));
        }
        Self::parent_children_changed(this, e);
    }
}

#[ferroui_base::ferro_override]
impl LayoutableImpl for Canvas {
    /// The measure below gives every child an infinite size and wants none of its own, whatever
    /// it is offered: it holds at every size (desktop-performance.md, section 9.86).
    fn measure_hold_override(_this: &Self, _constraint: Size) -> Option<ferroui_base::layout::MeasureHold> {
        Some(ferroui_base::layout::MeasureHold::ANY)
    }

    #[optimize(speed)]
    fn measure_override(this: &Self, _available_size: Size) -> Size {
        let available_size = Size::new(f64::INFINITY, f64::INFINITY);

        for child in this.children().snapshot().iter() {
            child.measure(available_size);
        }

        Size::default()
    }

    #[optimize(speed)]
    fn arrange_override(this: &Self, final_size: Size) -> Size {
        // The reference arranges every child, which reads two to four properties of each to find
        // that it stays where it is. What a child is placed by is its offsets, its desired size
        // and, from the right or the bottom, the size of the canvas.
        let is_resized = this.arranged_size.replace(final_size) != final_size;
        let all = this.all_moved.replace(false) || (is_resized && this.has_right_or_bottom.get());
        if all {
            this.has_right_or_bottom.set(false);
        }
        let mut moved = this.moved.take();
        let children = this.children().snapshot();
        if all {
            for child in children.iter() {
                this.arrange_child(child, final_size);
            }
        } else if moved.is_empty() {
            for child in children.iter() {
                if !child.is_arranged_at_desired_size() {
                    this.arrange_child(child, final_size);
                }
            }
        } else {
            moved.sort_unstable();
            for child in children.iter() {
                if !child.is_arranged_at_desired_size() || moved.binary_search(&address_of(child)).is_ok() {
                    this.arrange_child(child, final_size);
                }
            }
        }

        // What was moved while the children were arranged is for the next arrangement.
        let moved_since = this.moved.take();
        moved.clear();
        this.moved.set(if moved_since.is_empty() { moved } else { moved_since });
        final_size
    }
}

#[ferroui_base::ferro_override]
impl CanvasImpl for Canvas {
    fn arrange_child(this: &Self, child: &Ref<Control>, final_size: Size) {
        let mut x = 0.0;
        let mut y = 0.0;
        let element_left = Self::get_left(child);

        if !element_left.is_nan() {
            x = element_left;
        } else {
            // Arrange with right.
            let element_right = Self::get_right(child);
            if !element_right.is_nan() {
                this.has_right_or_bottom.set(true);
                x = final_size.width - child.desired_size().width - element_right;
            }
        }

        let element_top = Self::get_top(child);
        if !element_top.is_nan() {
            y = element_top;
        } else {
            let element_bottom = Self::get_bottom(child);
            if !element_bottom.is_nan() {
                this.has_right_or_bottom.set(true);
                y = final_size.height - child.desired_size().height - element_bottom;
            }
        }

        child.arrange(Rect::from_position_size(Point::new(x, y), child.desired_size()));
    }
}

ferroui_base::ferro_properties! { impl Canvas {
    ferro_property!(
        /// Defines the `Left` attached property.
        pub fn left_property() -> AttachedProperty<f64> {
            FerroProperty::register_attached::<Canvas, Control, _>("Left", f64::NAN)
        }
    );

    ferro_property!(
        /// Defines the `Top` attached property.
        pub fn top_property() -> AttachedProperty<f64> {
            FerroProperty::register_attached::<Canvas, Control, _>("Top", f64::NAN)
        }
    );

    ferro_property!(
        /// Defines the `Right` attached property.
        pub fn right_property() -> AttachedProperty<f64> {
            FerroProperty::register_attached::<Canvas, Control, _>("Right", f64::NAN)
        }
    );

    ferro_property!(
        /// Defines the `Bottom` attached property.
        pub fn bottom_property() -> AttachedProperty<f64> {
            FerroProperty::register_attached::<Canvas, Control, _>("Bottom", f64::NAN)
        }
    );
} }

impl Canvas {
    fn static_constructor() {
        Visual::clip_to_bounds_property().override_default_value::<Canvas>(false);
        for property in [
            Self::left_property().as_property(),
            Self::top_property().as_property(),
            Self::right_property().as_property(),
            Self::bottom_property().as_property(),
        ] {
            property
                .changed()
                .subscribe(|e| {
                    let control = e.sender().downcast_ref::<Control>();
                    let parent = control.and_then(|c| c.visual_parent());
                    if let Some(canvas) = parent.as_ref().and_then(|p| p.downcast_ref::<Canvas>()) {
                        if let Some(child) = control {
                            canvas.child_moved(child);
                        }
                        canvas.invalidate_arrange();
                    }
                })
                .detach();
        }
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Panel::construct(),
            moved: Cell::new(Vec::new()),
            all_moved: Cell::new(true),
            has_right_or_bottom: Cell::new(false),
            arranged_size: Cell::new(Size::default()),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The child is placed anew in the next arrangement. The list is not longer than the children
    /// are many: a canvas that is not shown is not arranged, however often its children move.
    fn child_moved(&self, child: &Control) {
        if self.all_moved.get() {
            return;
        }
        let mut moved = self.moved.take();
        let child = address_of(child);
        if moved.last() != Some(&child) {
            if moved.len() < self.children().count() {
                moved.push(child);
            } else {
                moved.clear();
                self.all_moved.set(true);
            }
        }
        self.moved.set(moved);
    }

    /// How many moves the canvas has kept.
    #[cfg(test)]
    pub(crate) fn kept_moves(&self) -> usize {
        let moved = self.moved.take();
        let kept = moved.len();
        self.moved.set(moved);
        kept
    }

    /// Gets the value of the `Left` attached property for a control.
    pub fn get_left(element: &FerroObject) -> f64 {
        element.get_value(Self::left_property())
    }

    /// Sets the value of the `Left` attached property for a control.
    pub fn set_left(element: &FerroObject, value: f64) {
        element.set_value(Self::left_property(), value)
    }

    /// Gets the value of the `Top` attached property for a control.
    pub fn get_top(element: &FerroObject) -> f64 {
        element.get_value(Self::top_property())
    }

    /// Sets the value of the `Top` attached property for a control.
    pub fn set_top(element: &FerroObject, value: f64) {
        element.set_value(Self::top_property(), value)
    }

    /// Gets the value of the `Right` attached property for a control.
    pub fn get_right(element: &FerroObject) -> f64 {
        element.get_value(Self::right_property())
    }

    /// Sets the value of the `Right` attached property for a control.
    pub fn set_right(element: &FerroObject, value: f64) {
        element.set_value(Self::right_property(), value)
    }

    /// Gets the value of the `Bottom` attached property for a control.
    pub fn get_bottom(element: &FerroObject) -> f64 {
        element.get_value(Self::bottom_property())
    }

    /// Sets the value of the `Bottom` attached property for a control.
    pub fn set_bottom(element: &FerroObject, value: f64) {
        element.set_value(Self::bottom_property(), value)
    }
}

impl INavigableContainer for Canvas {
    /// Gets the next control in the specified direction.
    fn get_control(
        &self,
        _direction: NavigationDirection,
        _from: Option<&Ref<InputElement>>,
        _wrap: bool,
    ) -> Option<Ref<InputElement>> {
        // Not implemented by the reference either.
        None
    }
}
