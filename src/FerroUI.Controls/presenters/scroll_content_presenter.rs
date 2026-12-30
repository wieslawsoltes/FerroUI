use super::{ContentPresenter, ItemsPresenter};
use crate::primitives::{
    as_logical_scrollable, as_scroll_snap_points_info, register_scroll_snap_points_info, ScrollBarVisibility,
    SnapPointsAlignment, SnapPointsChangedHandler, SnapPointsType,
};
use crate::{
    register_scroll_anchor_provider, Control, ControlImpl, IScrollAnchorProvider, ItemsControl,
    RequestBringIntoViewEventArgs, ScrollViewer, StackPanel,
};
use ferroui_base::data::BindingPriority;
use super::scroll_content_presenter_overscroll::Overscroll;
use ferroui_base::input::{
    IScrollable, InputElement, InputElementImpl, KeyModifiers, OverscrollEffect, PointerWheelEventArgs,
    PointerWheelGesture, ScrollGestureEndedEventArgs, ScrollGestureEventArgs, ScrollGestureInertiaStartingEventArgs,
    ScrollPhysics, StandardScrollPhysics,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutHelper, Layoutable, LayoutableImpl, LayoutableImplExt, Orientation};
use ferroui_base::media::FlowDirection;
use ferroui_base::reactive::{CompositeDisposable, IDisposable, ObservableExt, Subscription};
use ferroui_base::property_store::FollowRow;
use ferroui_base::utilities::MathUtilities;
use ferroui_base::visual_tree::TransformsTo;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_property, instantiate, AttachedProperty, BoxedValue, DirectProperty, FerroObject,
    FerroObjectExtensions, FerroObjectImpl, FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Matrix, Point,
    Rect, Ref, Size, StyledElementImpl, StyledProperty, StyledPropertyMetadata, Thickness, Vector, Visual, VisualImpl,
    VisualImplExt,
    VisualTreeAttachmentEventArgs, WeakRef,
};
use ferroui_base::cell::RefCell;
use std::cell::Cell;
use std::cmp::Ordering;
use rustc_hash::FxHashMap;
use std::collections::HashMap;
use std::rc::Rc;

const EDGE_DETECTION_TOLERANCE: f64 = 0.1;

/// Presents a scrolling view of content inside a [`ScrollViewer`].
#[repr(C)]
pub struct ScrollContentPresenter {
    base: ContentPresenter,
    arranging: Cell<bool>,
    extent: Cell<Size>,
    // Not upstream (docs/porting/desktop-performance.md, section 9.107): what is not read in every
    // layout pass, in a box of its own. In the element it was 432 bytes, which kept the presenter
    // in a block of 1,536.
    pub(super) state: Box<ScrollPresenterState>,
    viewport: Cell<Size>,
    /// The zoom of the content (WinUI's `ZoomFactor` of the scroll viewer, not upstream).
    zoom: Cell<f64>,
}

ferroui_base::ferro_cells!(ScrollContentPresenter { extent, viewport });

/// What a scroll content presenter keeps beside its extent, viewport and zoom: the logical
/// scrolling, the gestures, the scroll anchor, the snap points and the owner
/// (`ScrollContentPresenter::state`).
pub(super) struct ScrollPresenterState {
    logical_scroll_subscription: RefCell<Option<Subscription>>,
    updating_logical_scroll: Cell<bool>,
    active_logical_gesture_scrolls: RefCell<Option<HashMap<i32, Vector>>>,
    scroll_gesture_snap_points: RefCell<Option<HashMap<i32, Vector>>>,
    anchor_candidates: RefCell<Option<AnchorCandidates>>,
    anchor_element: RefCell<Option<Ref<Control>>>,
    anchor_element_bounds: Cell<Rect>,
    is_anchor_element_dirty: Cell<bool>,
    are_vertical_snap_points_regular: Cell<bool>,
    are_horizontal_snap_points_regular: Cell<bool>,
    horizontal_snap_points: RefCell<Option<Vec<f64>>>,
    horizontal_snap_point: Cell<f64>,
    vertical_snap_points: RefCell<Option<Vec<f64>>>,
    vertical_snap_point: Cell<f64>,
    vertical_snap_point_offset: Cell<f64>,
    horizontal_snap_point_offset: Cell<f64>,
    owner_subscriptions: RefCell<Option<Rc<dyn IDisposable>>>,
    owner: RefCell<Option<WeakRef<ScrollViewer>>>,
    scroll_snap_points_info: RefCell<Option<Ref<Control>>>,
    /// The snap points changed subscriptions on `scroll_snap_points_info`
    /// (vertical, then horizontal).
    scroll_snap_points_subscriptions: RefCell<Option<[Rc<dyn IDisposable>; 2]>>,
    is_snap_points_updated: Cell<bool>,
    /// The content pulled or flung past an edge (not upstream, #1840); `None` while it is within
    /// its edges, which is nearly always.
    pub(super) overscroll: RefCell<Option<Box<Overscroll>>>,
}

ferro_class!(ScrollContentPresenter: ContentPresenter);
ferroui_base::ferro_class_info!(ScrollContentPresenter { new: ScrollContentPresenter::new });
ferro_impl_classes!(ScrollContentPresenter: StyledElementImpl, InteractiveImpl, ControlImpl);

ferroui_base::ferro_overrides! { impl FerroObjectImpl for ScrollContentPresenter {
    // What the handler below compares with. A name added to the handler is added here.
    inherited_reactions: ferroui_base::InheritedReactions::NONE;
    binding_reactions: |property| {
        matches!(
            property.name(),
            "Offset" | "Child" | "HorizontalSnapPointsAlignment" | "VerticalSnapPointsAlignment" | "Extent"
                | "Viewport"
        )
        .into()
    };

    fn constructed(this: &Self) {
        Self::parent_constructed(this);

        this.add_handler(
            Control::request_bring_into_view_event(),
            |sender, e: &RequestBringIntoViewEventArgs| {
                if let Some(presenter) = sender.downcast_ref::<ScrollContentPresenter>() {
                    presenter.bring_into_view_requested(e);
                }
            },
        );
        this.add_handler(
            InputElement::scroll_gesture_event(),
            |sender, e: &ScrollGestureEventArgs| {
                if let Some(presenter) = sender.downcast_ref::<ScrollContentPresenter>() {
                    presenter.on_scroll_gesture(e);
                }
            },
        );
        this.add_handler(
            InputElement::scroll_gesture_ended_event(),
            |sender, e: &ScrollGestureEndedEventArgs| {
                if let Some(presenter) = sender.downcast_ref::<ScrollContentPresenter>() {
                    presenter.on_scroll_gesture_ended(e);
                }
            },
        );
        this.add_handler(
            InputElement::scroll_gesture_inertia_starting_event(),
            |sender, e: &ScrollGestureInertiaStartingEventArgs| {
                if let Some(presenter) = sender.downcast_ref::<ScrollContentPresenter>() {
                    presenter.on_scroll_gesture_inertia_starting_ended(e);
                }
            },
        );

        let weak = this.to_ref().downgrade();
        let _ = FerroObjectExtensions::get_observable(fo(&this), ContentPresenter::child_property()).subscribe_fn(
            move |child| {
                if let Some(this) = weak.upgrade() {
                    this.update_scrollable_subscription(child);
                }
            },
        );
    }

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        let property = change.property();

        if property == Self::offset_property().as_property() {
            let new_offset = change.get_new_value::<Vector>();
            if !this.arranging.get() {
                let old_offset = change.get_old_value::<Vector>().unwrap_or_default();
                if !this.try_apply_compositor_scroll_offset(old_offset, new_offset) {
                    this.invalidate_arrange();
                }
            }

            if let Some(owner) = this.owner() {
                owner.set_current_value(ScrollViewer::offset_property(), new_offset);
            }
        } else if property == ContentPresenter::child_property().as_property() {
            this.child_changed(change);
        } else if property == Self::horizontal_snap_points_alignment_property().as_property()
            || property == Self::vertical_snap_points_alignment_property().as_property()
        {
            this.update_snap_points();
        } else if property == Self::extent_property().as_property() {
            if let Some(owner) = this.owner() {
                owner.set_extent(change.get_new_value::<Size>());
            }
            this.coerce_value(Self::offset_property().as_property());
        } else if property == Self::viewport_property().as_property() {
            if let Some(owner) = this.owner() {
                owner.set_viewport(change.get_new_value::<Size>());
            }
            this.coerce_value(Self::offset_property().as_property());
        }

        Self::parent_on_property_changed(this, change);
    }
} }

#[ferroui_base::ferro_override]
impl VisualImpl for ScrollContentPresenter {
    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        this.attach_to_scroll_viewer();
    }

    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_detached_from_visual_tree(this, e);

        // A replaced template no longer has the ScrollViewer as an ancestor
        // and must release its content. Keep the bindings when the entire
        // owner is detached.
        if this.find_ancestor_of_type::<ScrollViewer>(false).is_none() {
            this.detach_from_scroll_viewer();
        }
        this.clear_overscroll();
    }
}

#[ferroui_base::ferro_override]
impl LayoutableImpl for ScrollContentPresenter {
    fn measure_hold_override(this: &Self, constraint: Size) -> Option<ferroui_base::layout::MeasureHold> {
        let child = match this.child() {
            Some(child) if this.state.logical_scroll_subscription.borrow().is_none() => child,
            _ => return Self::parent_measure_hold_override(this, constraint),
        };
        let padding = this.get_child_padding();
        let child_hold = child.measure_hold()?;
        let hold = if this.can_horizontally_scroll() && this.can_vertically_scroll() {
            ferroui_base::layout::MeasureHold::ANY
        } else if this.can_vertically_scroll() {
            ferroui_base::layout::MeasureHold::new(
                (child_hold.width.0 + padding.left + padding.right, child_hold.width.1 + padding.left + padding.right),
                (0.0, f64::INFINITY),
            )
        } else if this.can_horizontally_scroll() {
            ferroui_base::layout::MeasureHold::new(
                (0.0, f64::INFINITY),
                (child_hold.height.0 + padding.top + padding.bottom, child_hold.height.1 + padding.top + padding.bottom),
            )
        } else {
            child_hold.inflate(padding.left + padding.right, padding.top + padding.bottom)
        };
        // Desired size is clamped by `available_size` at line 212, so hold only while `available_size`
        // stays at or above the unconstrained child+padding size along non-scrolling axes.
        let desired = child.desired_size().inflate(padding);
        let w = if this.can_horizontally_scroll() {
            (desired.width.max(hold.width.0), f64::INFINITY)
        } else {
            (desired.width.max(hold.width.0), hold.width.1)
        };
        let h = if this.can_vertically_scroll() {
            (desired.height.max(hold.height.0), f64::INFINITY)
        } else {
            (desired.height.max(hold.height.0), hold.height.1)
        };
        Some(ferroui_base::layout::MeasureHold::new(w, h))
    }

    #[optimize(speed)]
    fn measure_override(this: &Self, available_size: Size) -> Size {
        let child = match this.child() {
            Some(child) if this.state.logical_scroll_subscription.borrow().is_none() => child,
            _ => return Self::parent_measure_override(this, available_size),
        };

        let padding = this.get_child_padding();
        let deflated = available_size.deflate(padding);

        let constraint = Size::new(
            if this.can_horizontally_scroll() {
                f64::INFINITY
            } else {
                deflated.width
            },
            if this.can_vertically_scroll() {
                f64::INFINITY
            } else {
                deflated.height
            },
        );

        child.measure(constraint);

        if !this.state.is_snap_points_updated.get() {
            this.state.is_snap_points_updated.set(true);
            this.update_snap_points();
        }

        child.desired_size().inflate(padding).constrain(available_size)
    }

    #[optimize(speed)]
    fn arrange_override(this: &Self, final_size: Size) -> Size {
        let child = match this.child() {
            Some(child) if this.state.logical_scroll_subscription.borrow().is_none() => child,
            _ => return Self::parent_arrange_override(this, final_size),
        };

        this.arrange_with_anchoring(&child, final_size)
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for ScrollContentPresenter {
    fn on_pointer_wheel_changed(this: &Self, e: &PointerWheelEventArgs) {
        // Not upstream: Ctrl and the wheel zoom the content of a scroll viewer whose `ZoomMode`
        // is enabled, about the point under the pointer.
        if e.key_modifiers().contains(KeyModifiers::CONTROL) {
            if let Some(owner) = this.owner().filter(|owner| owner.zoom_mode() == crate::ZoomMode::Enabled) {
                let delta = e.delta().y;
                if delta != 0.0 && this.state.logical_scroll_subscription.borrow().is_none() {
                    let old = this.zoom.get();
                    let zoom = owner.clamp_zoom_factor((old * 1.1f64.powf(delta)) as f32) as f64;
                    let anchor = e.get_position(Some(this));
                    let offset = this.offset();
                    let ratio = zoom / old;
                    let target = Vector::new(
                        (offset.x + anchor.x) * ratio - anchor.x,
                        (offset.y + anchor.y) * ratio - anchor.y,
                    );
                    this.set_zoom(zoom, target);
                }
                e.set_handled(true);
                return;
            }
        }

        let extent = this.extent();
        let viewport = this.viewport();

        if extent.height > viewport.height || extent.width > viewport.width {
            let child = this.child();
            let scrollable = child.as_ref().and_then(|child| as_logical_scrollable(child));
            let logical = scrollable.filter(|scrollable| scrollable.is_logical_scroll_enabled());

            let offset = this.offset();
            let mut x = offset.x;
            let mut y = offset.y;
            let mut delta = e.delta();

            // KeyModifiers.Shift should scroll in horizontal direction. This
            // does not work on every platform. If Shift-Key is pressed and X
            // is close to 0 we swap the Vector.
            if e.key_modifiers() == KeyModifiers::SHIFT && MathUtilities::is_zero(delta.x) {
                delta = Vector::new(delta.y, delta.x);
            } else {
                delta = Self::adjust_delta_for_flow_direction(delta, this.flow_direction());
            }

            // Not upstream (#1842): the scroll gesture of a trackpad (its contact, and the
            // momentum of the system, scrolled as it comes) goes past the edges as a touch
            // gesture does, where an edge effect is chosen. Not for logical scrolling.
            let gesture = e
                .gesture()
                .filter(|gesture| logical.is_none() && (gesture.phase.is_contact() || gesture.phase.is_momentum()))
                .map(|gesture| this.wheel_gesture_args(gesture, delta));
            let mut took_back = false;
            if let Some(args) = gesture.as_ref().filter(|args| !args.is_inertial() && this.has_overscroll()) {
                // A contact moving back first takes back its overscroll (in pixels, which are
                // 50 wheel units).
                let (rest, taken) = this.take_back_pull(args, Vector::new(-delta.x * 50.0, -delta.y * 50.0));
                delta = Vector::new(-rest.x / 50.0, -rest.y / 50.0);
                took_back = taken;
            }
            // What the offsets cannot take: the overscroll of a trackpad gesture.
            let mut excess = Vector::default();

            if extent.height > viewport.height {
                let height = match logical {
                    Some(scrollable) => scrollable.scroll_size().height,
                    None => 50.0,
                };
                y += -delta.y * height;
                let unclamped = y;
                y = y.max(0.0);
                y = y.min(extent.height - viewport.height);
                excess = excess.with_y(unclamped - y);
            }

            if extent.width > viewport.width {
                let width = match logical {
                    Some(scrollable) => scrollable.scroll_size().width,
                    None => 50.0,
                };
                x += -delta.x * width;
                let unclamped = x;
                x = x.max(0.0);
                x = x.min(extent.width - viewport.width);
                excess = excess.with_x(unclamped - x);
            }

            let new_offset = this.snap_offset(Vector::new(x, y), delta, true);

            let offset_changed = new_offset != this.offset();
            this.set_current_value(Self::offset_property(), new_offset);

            // Not upstream (#1842): the contact pulls past the edge; the momentum is absorbed at
            // the edge in the frame that reaches it (not when it runs on against the edge).
            let pulled = took_back
                || match &gesture {
                    Some(args) if excess != Vector::default() && (!args.is_inertial() || offset_changed) => {
                        this.overscroll(args, excess)
                    }
                    _ => false,
                };

            e.set_handled(!this.is_scroll_chaining_enabled() || offset_changed || pulled);
        }
    }

    fn as_scrollable(this: &Self) -> Option<&dyn IScrollable> {
        Some(this)
    }
}

impl IScrollable for ScrollContentPresenter {
    fn extent(&self) -> Size {
        ScrollContentPresenter::extent(self)
    }

    fn offset(&self) -> Vector {
        ScrollContentPresenter::offset(self)
    }

    fn set_offset(&self, value: Vector) {
        ScrollContentPresenter::set_offset(self, value)
    }

    fn viewport(&self) -> Size {
        ScrollContentPresenter::viewport(self)
    }

    fn can_horizontally_scroll(&self) -> bool {
        ScrollContentPresenter::can_horizontally_scroll(self)
    }

    fn can_vertically_scroll(&self) -> bool {
        ScrollContentPresenter::can_vertically_scroll(self)
    }

    fn scroll_physics(&self) -> Option<Rc<dyn ScrollPhysics>> {
        self.fling_physics()
    }

    fn can_overscroll(&self) -> bool {
        self.overscroll_effect() != OverscrollEffect::None
    }
}

impl IScrollAnchorProvider for ScrollContentPresenter {
    fn current_anchor(&self) -> Option<Ref<Control>> {
        self.ensure_anchor_element_selection();
        self.state.anchor_element.borrow().clone()
    }

    fn register_anchor_candidate(&self, element: &Ref<Control>) {
        if !self.is_visual_ancestor_of(element) {
            ferroui_base::refuse!(State, return, "An anchor control must be a visual descendent of the ScrollContentPresenter.");
        }

        self.state.anchor_candidates.borrow_mut().get_or_insert_with(AnchorCandidates::default).add(element);
        self.state.is_anchor_element_dirty.set(true);
    }

    fn unregister_anchor_candidate(&self, element: &Ref<Control>) {
        if let Some(candidates) = self.state.anchor_candidates.borrow_mut().as_mut() {
            candidates.remove(element);
        }
        self.state.is_anchor_element_dirty.set(true);

        let is_anchor = self.state.anchor_element.borrow().as_ref() == Some(element);
        if is_anchor {
            *self.state.anchor_element.borrow_mut() = None;
        }
    }
}

ferroui_base::ferro_properties! { impl ScrollContentPresenter {
    ferro_property!(
        /// Defines the `CanHorizontallyScroll` property.
        pub fn can_horizontally_scroll_property() -> StyledProperty<bool> {
            FerroProperty::register::<ScrollContentPresenter, _>("CanHorizontallyScroll", false)
        }
    );

    ferro_property!(
        /// Defines the `CanVerticallyScroll` property.
        pub fn can_vertically_scroll_property() -> StyledProperty<bool> {
            FerroProperty::register::<ScrollContentPresenter, _>("CanVerticallyScroll", false)
        }
    );

    ferro_property!(
        /// Defines the `Extent` property.
        pub fn extent_property() -> DirectProperty<ScrollContentPresenter, Size> {
            ScrollViewer::extent_property().add_owner::<ScrollContentPresenter>(|o| o.extent(), None, None)
        }
    );

    ferro_property!(
        /// Defines the `Offset` property.
        pub fn offset_property() -> StyledProperty<Vector> {
            ScrollViewer::offset_property().add_owner_with::<ScrollContentPresenter>(
                StyledPropertyMetadata::new(None).with_coerce(ScrollViewer::coerce_offset),
            )
        }
    );

    ferro_property!(
        /// Defines the `Viewport` property.
        pub fn viewport_property() -> DirectProperty<ScrollContentPresenter, Size> {
            ScrollViewer::viewport_property().add_owner::<ScrollContentPresenter>(|o| o.viewport(), None, None)
        }
    );

    ferro_property!(
        /// Defines the `HorizontalSnapPointsType` property.
        pub fn horizontal_snap_points_type_property() -> AttachedProperty<SnapPointsType> {
            ScrollViewer::horizontal_snap_points_type_property().add_owner::<ScrollContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `VerticalSnapPointsType` property.
        pub fn vertical_snap_points_type_property() -> AttachedProperty<SnapPointsType> {
            ScrollViewer::vertical_snap_points_type_property().add_owner::<ScrollContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `HorizontalSnapPointsAlignment` property.
        pub fn horizontal_snap_points_alignment_property() -> AttachedProperty<SnapPointsAlignment> {
            ScrollViewer::horizontal_snap_points_alignment_property().add_owner::<ScrollContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `VerticalSnapPointsAlignment` property.
        pub fn vertical_snap_points_alignment_property() -> AttachedProperty<SnapPointsAlignment> {
            ScrollViewer::vertical_snap_points_alignment_property().add_owner::<ScrollContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `IsScrollChainingEnabled` property.
        pub fn is_scroll_chaining_enabled_property() -> AttachedProperty<bool> {
            ScrollViewer::is_scroll_chaining_enabled_property().add_owner::<ScrollContentPresenter>()
        }
    );
} }

impl ScrollContentPresenter {
    /// Initializes static members of the class.
    fn static_constructor() {
        register_scroll_anchor_provider::<ScrollContentPresenter>();
        register_scroll_snap_points_info::<StackPanel>();

        Visual::clip_to_bounds_property().override_default_value::<ScrollContentPresenter>(true);
        Layoutable::affects_measure::<ScrollContentPresenter>(&[
            Self::can_horizontally_scroll_property().as_property(),
            Self::can_vertically_scroll_property().as_property(),
        ]);
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: ContentPresenter::construct(),
            state: Box::new(ScrollPresenterState {
                logical_scroll_subscription: RefCell::new(None),
                updating_logical_scroll: Cell::new(false),
                active_logical_gesture_scrolls: RefCell::new(None),
                scroll_gesture_snap_points: RefCell::new(None),
                anchor_candidates: RefCell::new(None),
                anchor_element: RefCell::new(None),
                anchor_element_bounds: Cell::new(Rect::default()),
                is_anchor_element_dirty: Cell::new(false),
                are_vertical_snap_points_regular: Cell::new(false),
                are_horizontal_snap_points_regular: Cell::new(false),
                horizontal_snap_points: RefCell::new(None),
                horizontal_snap_point: Cell::new(0.0),
                vertical_snap_points: RefCell::new(None),
                vertical_snap_point: Cell::new(0.0),
                vertical_snap_point_offset: Cell::new(0.0),
                horizontal_snap_point_offset: Cell::new(0.0),
                owner_subscriptions: RefCell::new(None),
                owner: RefCell::new(None),
                scroll_snap_points_info: RefCell::new(None),
                scroll_snap_points_subscriptions: RefCell::new(None),
                is_snap_points_updated: Cell::new(false),
                overscroll: RefCell::new(None),
            }),
            arranging: Cell::new(false),
            extent: Cell::new(Size::default()),
            viewport: Cell::new(Size::default()),
            zoom: Cell::new(1.0),
        }
    }

    /// Initializes a new instance of the class.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// Gets a value indicating whether the content can be scrolled
    /// horizontally.
    pub fn can_horizontally_scroll(&self) -> bool {
        self.get_value(Self::can_horizontally_scroll_property())
    }

    /// Sets a value indicating whether the content can be scrolled
    /// horizontally.
    pub fn set_can_horizontally_scroll(&self, value: bool) {
        self.set_value(Self::can_horizontally_scroll_property(), value)
    }

    /// Gets a value indicating whether the content can be scrolled
    /// vertically.
    pub fn can_vertically_scroll(&self) -> bool {
        self.get_value(Self::can_vertically_scroll_property())
    }

    /// Sets a value indicating whether the content can be scrolled
    /// vertically.
    pub fn set_can_vertically_scroll(&self, value: bool) {
        self.set_value(Self::can_vertically_scroll_property(), value)
    }

    /// Gets the extent of the scrollable content.
    pub fn extent(&self) -> Size {
        self.extent.get()
    }

    fn set_extent(&self, value: Size) {
        self.set_and_raise_cell(Self::extent_property(), &self.extent, value);
    }

    /// Gets the current scroll offset.
    pub fn offset(&self) -> Vector {
        self.get_value(Self::offset_property())
    }

    /// Sets the current scroll offset.
    pub fn set_offset(&self, value: Vector) {
        self.set_value(Self::offset_property(), value)
    }

    /// Gets the size of the viewport on the scrollable content.
    pub fn viewport(&self) -> Size {
        self.viewport.get()
    }

    fn set_viewport(&self, value: Size) {
        self.set_and_raise_cell(Self::viewport_property(), &self.viewport, value);
    }

    /// Gets how scroll gesture reacts to the snap points along the
    /// horizontal axis.
    pub fn horizontal_snap_points_type(&self) -> SnapPointsType {
        self.get_value(Self::horizontal_snap_points_type_property())
    }

    /// Sets how scroll gesture reacts to the snap points along the
    /// horizontal axis.
    pub fn set_horizontal_snap_points_type(&self, value: SnapPointsType) {
        self.set_value(Self::horizontal_snap_points_type_property(), value)
    }

    /// Gets how scroll gesture reacts to the snap points along the vertical
    /// axis.
    pub fn vertical_snap_points_type(&self) -> SnapPointsType {
        self.get_value(Self::vertical_snap_points_type_property())
    }

    /// Sets how scroll gesture reacts to the snap points along the vertical
    /// axis.
    pub fn set_vertical_snap_points_type(&self, value: SnapPointsType) {
        self.set_value(Self::vertical_snap_points_type_property(), value)
    }

    /// Gets how the existing snap points are horizontally aligned versus the
    /// initial viewport.
    pub fn horizontal_snap_points_alignment(&self) -> SnapPointsAlignment {
        self.get_value(Self::horizontal_snap_points_alignment_property())
    }

    /// Sets how the existing snap points are horizontally aligned versus the
    /// initial viewport.
    pub fn set_horizontal_snap_points_alignment(&self, value: SnapPointsAlignment) {
        self.set_value(Self::horizontal_snap_points_alignment_property(), value)
    }

    /// Gets how the existing snap points are vertically aligned versus the
    /// initial viewport.
    pub fn vertical_snap_points_alignment(&self) -> SnapPointsAlignment {
        self.get_value(Self::vertical_snap_points_alignment_property())
    }

    /// Sets how the existing snap points are vertically aligned versus the
    /// initial viewport.
    pub fn set_vertical_snap_points_alignment(&self, value: SnapPointsAlignment) {
        self.set_value(Self::vertical_snap_points_alignment_property(), value)
    }

    /// Gets if scroll chaining is enabled. The default value is true.
    ///
    /// After a user hits a scroll limit on an element that has been nested
    /// within another scrollable element, you can specify whether that
    /// parent element should continue the scrolling operation begun in its
    /// child element. This is called scroll chaining.
    pub fn is_scroll_chaining_enabled(&self) -> bool {
        self.get_value(Self::is_scroll_chaining_enabled_property())
    }

    /// Sets if scroll chaining is enabled.
    pub fn set_is_scroll_chaining_enabled(&self, value: bool) {
        self.set_value(Self::is_scroll_chaining_enabled_property(), value)
    }

    fn owner(&self) -> Option<Ref<ScrollViewer>> {
        self.state.owner.borrow().as_ref().and_then(WeakRef::upgrade)
    }

    /// Attempts to bring a portion of the target visual into view by
    /// scrolling the content.
    ///
    /// `target` is the target visual and `target_rect` the portion of the
    /// target visual to bring into view. Returns true if the scroll offset
    /// was changed; otherwise false.
    pub fn bring_descendant_into_view(&self, target: &Visual, target_rect: Rect) -> bool {
        self.bring_descendant_into_view_core(target, target_rect, None)
    }

    /// Brings a descendant rectangle to the top or bottom of the viewport.
    /// This uses extent coordinates, so repeated requests remain correct before
    /// the next arrange pass applies a changed offset. Logical scrolling stays
    /// delegated to the content's own scrolling contract.
    pub fn bring_descendant_into_view_aligned(
        &self,
        target: &Visual,
        target_rect: Rect,
        align_to_top: bool,
    ) -> bool {
        self.bring_descendant_into_view_core(target, target_rect, Some(align_to_top))
    }

    fn bring_descendant_into_view_core(
        &self,
        target: &Visual,
        target_rect: Rect,
        align_to_top: Option<bool>,
    ) -> bool {
        let child = match self.child() {
            Some(child) if child.is_effectively_visible() => child,
            _ => return false,
        };

        if let Some(scrollable) = as_logical_scrollable(&child) {
            if scrollable.is_logical_scroll_enabled() {
                if let Some(control) = target.to_ref().cast::<Control>() {
                    return scrollable.bring_into_view(&control, target_rect);
                }
            }
        }

        // The `viewport` rectangle computed below is in extent coordinates,
        // so transform `target_rect` into that space too. Going via the
        // child rather than via this + offset keeps the result independent
        // of the offset, which may have changed since the last arrange.
        let Some(transform) = target.transform_to_visual(&child) else {
            return false;
        };

        let child_padding = self.get_child_padding();
        let child_margin = self.get_child_margin();
        let child_content_origin = Vector::new(
            child_padding.left + child_margin.left,
            child_padding.top + child_margin.top,
        );
        let rectangle = target_rect.transform_to_aabb(transform).translate(child_content_origin);
        let current = self.offset();
        let viewport_size = self.viewport();
        let viewport = Rect::new(current.x, current.y, viewport_size.width, viewport_size.height);

        let min_x = Self::compute_scroll_offset_with_minimal_scroll(
            viewport.x,
            viewport.right(),
            rectangle.x,
            rectangle.right(),
        );
        let min_y = match align_to_top {
            Some(true) => rectangle.y,
            Some(false) => rectangle.bottom() - viewport_size.height,
            None => Self::compute_scroll_offset_with_minimal_scroll(
                viewport.y,
                viewport.bottom(),
                rectangle.y,
                rectangle.bottom(),
            ),
        };
        let offset = Vector::new(min_x, min_y);

        if self.offset().nearly_equals(offset) {
            return false;
        }

        let old_offset = self.offset();
        self.set_current_value(Self::offset_property(), offset);

        // It's possible that the offset coercion has changed the offset back
        // to its previous value, this is common for floating point rounding
        // errors.
        !self.offset().nearly_equals(old_offset)
    }

    /// Computes the closest offset to ensure most of the child is visible in
    /// the viewport along an axis.
    ///
    /// `viewport_start` is the left or top of the viewport, `viewport_end`
    /// the right or bottom of the viewport, `child_start` the left or top of
    /// the child and `child_end` the right or bottom of the child.
    pub(crate) fn compute_scroll_offset_with_minimal_scroll(
        viewport_start: f64,
        viewport_end: f64,
        child_start: f64,
        child_end: f64,
    ) -> f64 {
        // If child is at least partially above viewport, i.e. top of child is
        // above viewport top and bottom of child is above viewport bottom.
        let is_child_above =
            MathUtilities::less_than(child_start, viewport_start) && MathUtilities::less_than(child_end, viewport_end);

        // If child is at least partially below viewport, i.e. top of child is
        // below viewport top and bottom of child is below viewport bottom.
        let is_child_below = MathUtilities::greater_than(child_end, viewport_end)
            && MathUtilities::greater_than(child_start, viewport_start);
        let is_child_larger = (child_end - child_start) > (viewport_end - viewport_start);

        // Value if no updates is needed. The child is fully visible in the
        // viewport, or the viewport is completely within the child's bounds.
        let mut res = viewport_start;

        // The child is above the viewport and is smaller than the viewport,
        // or if the child's top is below the viewport top and is larger than
        // the viewport, we align the child top to the top of the viewport.
        if (is_child_above && !is_child_larger) || (is_child_below && is_child_larger) {
            res = child_start;
        }
        // The child is above the viewport and is larger than the viewport, or
        // if the child's smaller but is below the viewport, we align the
        // child's bottom to the bottom of the viewport.
        else if is_child_above || is_child_below {
            res = child_end - (viewport_end - viewport_start);
        }

        res
    }

    /// Locates the first [`ScrollViewer`] ancestor and binds to it.
    /// Properties which have been set through other means are not bound.
    ///
    /// This method is automatically called when the control is attached to a
    /// visual tree.
    pub(crate) fn attach_to_scroll_viewer(&self) {
        let Some(owner) = self.find_ancestor_of_type::<ScrollViewer>(false) else {
            self.detach_from_scroll_viewer();
            return;
        };

        if self.owner().as_ref() == Some(&owner) {
            return;
        }

        let old_subscriptions = self.state.owner_subscriptions.borrow_mut().take();
        if let Some(old_subscriptions) = old_subscriptions {
            old_subscriptions.dispose();
        }
        *self.state.owner.borrow_mut() = Some(owner.downgrade());

        /// Whether a visibility of a scroll bar lets the content scroll.
        fn scrolls(viewer: &FerroObject, visibility: &'static StyledProperty<ScrollBarVisibility>) -> BoxedValue {
            Rc::new(viewer.get_value(visibility) != ScrollBarVisibility::Disabled)
        }
        let same = |property: &'static FerroProperty, source: &'static FerroProperty| FollowRow { property, source, read: None };
        let rows = [
            FollowRow {
                property: Self::can_horizontally_scroll_property().as_property(),
                source: ScrollViewer::horizontal_scroll_bar_visibility_property().as_property(),
                read: Some(|_, viewer| scrolls(viewer, ScrollViewer::horizontal_scroll_bar_visibility_property())),
            },
            FollowRow {
                property: Self::can_vertically_scroll_property().as_property(),
                source: ScrollViewer::vertical_scroll_bar_visibility_property().as_property(),
                read: Some(|_, viewer| scrolls(viewer, ScrollViewer::vertical_scroll_bar_visibility_property())),
            },
            same(Self::offset_property().as_property(), ScrollViewer::offset_property().as_property()),
            same(
                Self::is_scroll_chaining_enabled_property().as_property(),
                ScrollViewer::is_scroll_chaining_enabled_property().as_property(),
            ),
            same(ContentPresenter::content_property().as_property(), ContentPresenter::content_property().as_property()),
        ];
        #[cfg(feature = "language-binding")]
        let shows_content = !self.is_set(ContentPresenter::content_property().as_property());
        let followed = self.follow_unset(fo(&owner), BindingPriority::Template, &rows);
        #[cfg(feature = "language-binding")]
        let followed: Rc<dyn IDisposable> = {
            let content = ContentPresenter::content_property().as_property();
            match shows_content.then(|| crate::language_binding::bind_beside(fo(self), content, fo(&owner))).flatten() {
                Some(beside) => Rc::new(CompositeDisposable::from_disposables([followed, beside])),
                None => followed,
            }
        };
        *self.state.owner_subscriptions.borrow_mut() = Some(followed);
    }

    /// Clears the owning [`ScrollViewer`] and disposes the bindings to it.
    fn detach_from_scroll_viewer(&self) {
        *self.state.owner.borrow_mut() = None;
        let subscriptions = self.state.owner_subscriptions.borrow_mut().take();
        if let Some(subscriptions) = subscriptions {
            subscriptions.dispose();
        }
    }

    fn arrange_with_anchoring(&self, child: &Ref<Control>, final_size: Size) -> Size {
        let padding = self.get_child_padding();
        let desired_size = child.desired_size().inflate(padding);

        let size = Size::new(
            if self.can_horizontally_scroll() {
                desired_size.width.max(final_size.width)
            } else {
                final_size.width
            },
            if self.can_vertically_scroll() {
                desired_size.height.max(final_size.height)
            } else {
                final_size.height
            },
        );

        let track_anchor = || -> Vector {
            // If we have an anchor and its position relative to the child
            // has changed during the arrange then that change wasn't just
            // due to scrolling (as scrolling doesn't adjust relative
            // positions within the child).
            let anchor_element = self.state.anchor_element.borrow().clone();
            if let Some(anchor_element) = anchor_element {
                if let Some(updated_bounds) = Self::try_translate_bounds(&anchor_element, child) {
                    let anchor_bounds = self.state.anchor_element_bounds.get();
                    if updated_bounds.position() != anchor_bounds.position() {
                        return (updated_bounds.position() - anchor_bounds.position()).into();
                    }
                }
            }

            Vector::default()
        };

        let offset = self.offset();
        let is_anchoring = offset.x >= EDGE_DETECTION_TOLERANCE || offset.y >= EDGE_DETECTION_TOLERANCE;

        if is_anchoring {
            // Calculate the new anchor element if necessary.
            self.ensure_anchor_element_selection();

            // Do the arrange.
            self.arrange_override_impl(size, -self.offset());

            // If the anchor moved during the arrange, we need to adjust the
            // offset and do another arrange.
            let anchor_shift = track_anchor();

            if anchor_shift != Vector::default() {
                let new_offset = self.offset() + anchor_shift;
                let extent = self.extent();
                let viewport = self.viewport();
                let mut new_extent = extent;
                let max_offset = Vector::new(extent.width - viewport.width, extent.height - viewport.height);

                if new_offset.x > max_offset.x {
                    new_extent = new_extent.with_width(new_offset.x + viewport.width);
                }

                if new_offset.y > max_offset.y {
                    new_extent = new_extent.with_height(new_offset.y + viewport.height);
                }

                self.set_extent(new_extent);

                {
                    struct Arranging<'a>(&'a Cell<bool>);

                    impl Drop for Arranging<'_> {
                        fn drop(&mut self) {
                            self.0.set(false);
                        }
                    }

                    self.arranging.set(true);
                    let _arranging = Arranging(&self.arranging);
                    self.set_current_value(Self::offset_property(), new_offset);
                }

                self.arrange_override_impl(size, -self.offset());
            }
        } else {
            self.arrange_override_impl(size, -self.offset());
        }

        self.set_viewport(final_size);
        self.set_extent(self.compute_extent(child, final_size, padding));
        if self.state.anchor_candidates.borrow().as_ref().is_some_and(|c| !c.items.is_empty()) {
            self.state.is_anchor_element_dirty.set(true);
        }

        final_size
    }

    /// O(1) composition-visual translation fast path for physical scrolling (#757).
    ///
    /// When no virtualized logical scroller, scroll anchoring, zoom, overscroll, or window-wide
    /// `EffectiveViewportChanged` listeners are active, translates the content host's dedicated
    /// pixel-snapped `CompositionVisual` and bounds directly without queuing a `LayoutManager`
    /// arrange pass or walking descendant rows.
    fn try_apply_compositor_scroll_offset(&self, old_offset: Vector, new_offset: Vector) -> bool {
        use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
        use ferroui_base::Point;

        if old_offset == new_offset {
            return true;
        }
        if !self.is_attached_to_visual_tree()
            || !self.is_measure_valid()
            || !self.is_arrange_valid()
            || self.zoom.get() != 1.0
            || self.state.logical_scroll_subscription.borrow().is_some()
            || self.state.overscroll.borrow().is_some()
            || self.state.anchor_candidates.borrow().as_ref().is_some_and(|c| !c.items.is_empty())
            || self.use_winui_measure_rounding()
        {
            return false;
        }
        let Some(manager) = self.get_layout_manager() else {
            return false;
        };
        if manager.has_effective_viewport_listeners() {
            return false;
        }
        let Some(child) = self.child() else {
            return false;
        };
        if !child.is_measure_valid()
            || !child.is_arrange_valid()
            || child.use_winui_measure_rounding()
            || child.margin() != Thickness::default()
        {
            return false;
        }
        let h_content = self.horizontal_content_alignment();
        let v_content = self.vertical_content_alignment();
        if !matches!(h_content, HorizontalAlignment::Stretch | HorizontalAlignment::Left)
            || !matches!(v_content, VerticalAlignment::Stretch | VerticalAlignment::Top)
        {
            return false;
        }
        let h_child = child.horizontal_alignment();
        let v_child = child.vertical_alignment();
        if !matches!(h_child, HorizontalAlignment::Stretch | HorizontalAlignment::Left)
            || !matches!(v_child, VerticalAlignment::Stretch | VerticalAlignment::Top)
        {
            return false;
        }
        let Some(prev_arrange) = child.previous_arrange() else {
            return false;
        };

        let use_rounding = self.use_layout_rounding();
        let scale = if use_rounding { LayoutHelper::get_layout_scale(self) } else { 1.0 };
        let mut old_origin = Point::new(-old_offset.x, -old_offset.y);
        let mut new_origin = Point::new(-new_offset.x, -new_offset.y);
        if use_rounding {
            old_origin = LayoutHelper::round_layout_point(old_origin, scale);
            new_origin = LayoutHelper::round_layout_point(new_origin, scale);
        }
        let dx = new_origin.x - old_origin.x;
        let dy = new_origin.y - old_origin.y;

        let cur_bounds = child.bounds();
        let next_bounds = Rect::new(cur_bounds.x + dx, cur_bounds.y + dy, cur_bounds.width, cur_bounds.height);
        if !child.apply_scroll_offset_fast_path(next_bounds) {
            return false;
        }
        let next_arrange = Rect::new(prev_arrange.x + dx, prev_arrange.y + dy, prev_arrange.width, prev_arrange.height);
        child.set_previous_arrange_for_scroll(next_arrange);
        true
    }

    fn get_child_padding(&self) -> Thickness {
        let mut padding = self.padding();
        let mut border_thickness = self.border_thickness();

        if self.use_layout_rounding() {
            let scale = LayoutHelper::get_layout_scale(self);
            padding = LayoutHelper::round_layout_thickness(padding, scale);
            border_thickness = LayoutHelper::round_layout_thickness(border_thickness, scale);
        }

        padding + border_thickness
    }

    fn get_child_margin(&self) -> Thickness {
        let Some(child) = self.child() else {
            return Thickness::default();
        };

        let mut margin = child.margin();

        if child.use_layout_rounding() {
            let scale = LayoutHelper::get_layout_scale(&child);
            margin = LayoutHelper::round_layout_thickness(margin, scale);
        }

        margin
    }

    /// The zoom of the content: 1 unless the scroll viewer was zoomed (not upstream).
    pub fn zoom_factor(&self) -> f64 {
        self.zoom.get()
    }

    /// The transform of the zoom on the content: a scale about its top left corner.
    pub(super) fn zoom_transform(&self) -> Option<Matrix> {
        let zoom = self.zoom.get();
        (zoom != 1.0).then(|| Matrix::create_scale(zoom, zoom))
    }

    /// Zooms the content to `zoom` and scrolls to `offset` (in zoomed units), as the
    /// `ChangeView` of WinUI's scroll viewer does (not upstream). The content keeps its layout:
    /// the presenter scales it ([`Visual::manipulation_transform`]) and the extent is its zoomed
    /// size. A content that scrolls logically (a virtualizing panel) is not zoomed.
    pub fn set_zoom(&self, zoom: f64, offset: Vector) {
        let zoom = if zoom.is_finite() && zoom > 0.0 { zoom } else { 1.0 };
        let child = self.child().filter(|_| self.state.logical_scroll_subscription.borrow().is_none());
        if let Some(child) = &child {
            if zoom != self.zoom.get() {
                self.zoom.set(zoom);
                child.set_manipulation_transform(self.content_transform());
                // The extent at the new zoom, before the offset is kept within it.
                self.set_extent(self.compute_extent(child, self.viewport(), self.get_child_padding()));
                self.invalidate_arrange();
            }
        }
        if let Some(owner) = self.owner() {
            owner.set_zoom_factor_internal(self.zoom.get() as f32);
        }
        let extent = self.extent();
        let viewport = self.viewport();
        let clamped = Vector::new(
            offset.x.clamp(0.0, (extent.width - viewport.width).max(0.0)),
            offset.y.clamp(0.0, (extent.height - viewport.height).max(0.0)),
        );
        self.set_current_value(Self::offset_property(), clamped);
    }

    fn compute_extent(&self, child: &Ref<Control>, viewport_size: Size, padding: Thickness) -> Size {
        let child_margin = self.get_child_margin();

        // Not upstream: the zoomed size of the content (its layout is not zoomed).
        let zoom = self.zoom.get();
        let child_size = child.bounds().size();
        let child_size = Size::new(child_size.width * zoom, child_size.height * zoom);
        let mut extent = child_size.inflate(child_margin).inflate(padding);

        if MathUtilities::are_close_eps(extent.width, viewport_size.width, LayoutHelper::LAYOUT_EPSILON) {
            extent = extent.with_width(viewport_size.width);
        }

        if MathUtilities::are_close_eps(extent.height, viewport_size.height, LayoutHelper::LAYOUT_EPSILON) {
            extent = extent.with_height(viewport_size.height);
        }

        extent
    }

    fn on_scroll_gesture(&self, e: &ScrollGestureEventArgs) {
        let extent = self.extent();
        let viewport = self.viewport();

        if extent.height > viewport.height || extent.width > viewport.width {
            let child = self.child();
            let scrollable = child.as_ref().and_then(|child| as_logical_scrollable(child));
            let is_logical = scrollable.is_some_and(|scrollable| scrollable.is_logical_scroll_enabled());
            let mut logical_scroll_item_size = Vector::new(1.0, 1.0);
            let mut can_x_scroll = false;
            let mut can_y_scroll = false;

            let offset = self.offset();
            let mut x = offset.x;
            let mut y = offset.y;

            let mut delta = Vector::default();
            if is_logical {
                if let Some(active) = self.state.active_logical_gesture_scrolls.borrow().as_ref() {
                    if let Some(value) = active.get(&e.id()) {
                        delta = *value;
                    }
                }
            }
            let mut gesture_delta = Self::adjust_delta_for_flow_direction(e.delta(), self.flow_direction());
            // Not upstream (#1840): a contact moving back first takes back its overscroll.
            let mut took_back = false;
            if !e.is_inertial() && self.has_overscroll() {
                (gesture_delta, took_back) = self.take_back_pull(e, gesture_delta);
            }
            delta += gesture_delta;
            // What the offsets cannot take, in pixels: the overscroll.
            let mut excess = Vector::default();

            if let Some(scrollable) = scrollable.filter(|_| is_logical) {
                logical_scroll_item_size = self.bounds().size() / scrollable.viewport();
            }

            if extent.height > viewport.height {
                let dy;
                if is_logical {
                    let logical_units = delta.y / logical_scroll_item_size.y;
                    delta = delta.with_y(delta.y - logical_units * logical_scroll_item_size.y);
                    dy = logical_units;
                } else {
                    dy = delta.y;
                }

                y += dy;
                let unclamped = y;
                y = y.max(0.0);
                y = y.min(extent.height - viewport.height);
                excess = excess.with_y((unclamped - y) * logical_scroll_item_size.y);

                can_y_scroll = dy != 0.0;
            }

            if extent.width > viewport.width {
                let dx;
                if is_logical {
                    let logical_units = delta.x / logical_scroll_item_size.x;
                    delta = delta.with_x(delta.x - logical_units * logical_scroll_item_size.x);
                    dx = logical_units;
                } else {
                    dx = delta.x;
                }
                x += dx;
                let unclamped = x;
                x = x.max(0.0);
                x = x.min(extent.width - viewport.width);
                excess = excess.with_x((unclamped - x) * logical_scroll_item_size.x);

                can_x_scroll = dx != 0.0;
            }

            if is_logical {
                self.state.active_logical_gesture_scrolls
                    .borrow_mut()
                    .get_or_insert_with(HashMap::new)
                    .insert(e.id(), delta);
            }

            let mut new_offset = Vector::new(x, y);

            let snap_point = self
                .state.scroll_gesture_snap_points
                .borrow()
                .as_ref()
                .and_then(|points| points.get(&e.id()).copied());
            if let Some(snap_point) = snap_point {
                let mut x_offset = x;
                let mut y_offset = y;

                if self.horizontal_snap_points_type() != SnapPointsType::None {
                    x_offset = if delta.x < 0.0 {
                        snap_point.x.max(new_offset.x)
                    } else {
                        snap_point.x.min(new_offset.x)
                    };
                }

                if self.vertical_snap_points_type() != SnapPointsType::None {
                    y_offset = if delta.y < 0.0 {
                        snap_point.y.max(new_offset.y)
                    } else {
                        snap_point.y.min(new_offset.y)
                    };
                }

                new_offset = Vector::new(x_offset, y_offset);
            }

            let offset_changed = new_offset != self.offset();
            self.set_current_value(Self::offset_property(), new_offset);

            // Not upstream (#1840): past an edge the content overscrolls, where an edge effect
            // is chosen. Nothing is read unless the offsets could not take the whole gesture.
            let pulled = took_back || (excess != Vector::default() && self.overscroll(e, excess));

            e.set_handled(!self.is_scroll_chaining_enabled() || offset_changed || pulled);

            if !e.handled() && !self.is_scroll_chaining_enabled() {
                // Gesture may cause an overscroll so we mark the event as
                // handled if it did.
                e.set_handled(can_x_scroll || can_y_scroll);
            }

            e.set_should_end_scroll_gesture(!self.is_scroll_chaining_enabled() && !offset_changed && !pulled);
        }
    }

    fn on_scroll_gesture_ended(&self, e: &ScrollGestureEndedEventArgs) {
        // Not upstream (#1840): a released pull returns.
        self.release_overscroll();
        if let Some(active) = self.state.active_logical_gesture_scrolls.borrow_mut().as_mut() {
            active.remove(&e.id());
        }
        if let Some(points) = self.state.scroll_gesture_snap_points.borrow_mut().as_mut() {
            points.remove(&e.id());
        }

        let offset = self.snap_offset(self.offset(), Vector::default(), false);
        self.set_current_value(Self::offset_property(), offset);
    }

    fn on_scroll_gesture_inertia_starting_ended(&self, e: &ScrollGestureInertiaStartingEventArgs) {
        // Not upstream (#1840): a released pull returns while the fling runs.
        self.release_overscroll();
        let mut scrollable = self.content().as_ref().and_then(Control::from_boxed);

        if let Some(items_control) = scrollable.as_ref().and_then(|content| content.downcast_ref::<ItemsControl>()) {
            scrollable = items_control.presenter().and_then(|presenter| presenter.panel()).map(Ref::upcast);
        }

        if !scrollable.is_some_and(|scrollable| as_scroll_snap_points_info(&scrollable).is_some()) {
            return;
        }

        self.state.scroll_gesture_snap_points
            .borrow_mut()
            .get_or_insert_with(HashMap::new);

        let mut offset = self.offset();

        if self.horizontal_snap_points_type() != SnapPointsType::None
            && self.vertical_snap_points_type() != SnapPointsType::None
        {
            return;
        }

        // Where the fling ends: by the physics of the scroll viewer (#1840). The standard one
        // integrates its decay until the end speed, as the recognizer moves it (#2038).
        let physics = self.fling_physics();
        let physics: &dyn ScrollPhysics = physics.as_deref().unwrap_or(&StandardScrollPhysics);
        let get_distance = |speed: f64| physics.fling_distance(speed);

        let mut x_distance = 0.0;
        let mut y_distance = 0.0;

        if self.horizontal_snap_points_type() != SnapPointsType::None {
            x_distance = if self.horizontal_snap_points_type() == SnapPointsType::Mandatory {
                get_distance(e.inertia().x)
            } else {
                0.0
            };
        }

        if self.vertical_snap_points_type() != SnapPointsType::None {
            y_distance = if self.vertical_snap_points_type() == SnapPointsType::Mandatory {
                get_distance(e.inertia().y)
            } else {
                0.0
            };
        }

        offset = Vector::new(offset.x + x_distance, offset.y + y_distance);

        let snapped = self.snap_offset(offset, Vector::default(), false);
        let mut points = self.state.scroll_gesture_snap_points.borrow_mut();
        let points = points.get_or_insert_with(HashMap::new);
        points.insert(e.id(), snapped);
    }

    fn bring_into_view_requested(&self, e: &RequestBringIntoViewEventArgs) {
        if let Some(target_object) = &e.target_object {
            e.set_handled(self.bring_descendant_into_view(target_object, e.target_rect()));
        }
    }

    fn child_changed(&self, e: &FerroPropertyChangedEventArgs<'_>) {
        let (old_value, new_value) = e.get_old_and_new_value::<Option<Ref<Control>>>();
        // Not upstream (#1840): an overscroll belongs to the content it moved.
        self.clear_overscroll();
        // The zoom moves with the content (not upstream).
        if let Some(old_value) = &old_value {
            old_value.set_manipulation_transform(None);
        }
        if let Some(new_value) = &new_value {
            new_value.set_manipulation_transform(self.zoom_transform());
        }
        self.update_scrollable_subscription(new_value);

        if old_value.is_some() {
            self.set_current_value(Self::offset_property(), Vector::default());
        }
    }

    fn update_scrollable_subscription(&self, child: Option<Ref<Control>>) {
        let old_subscription = self.state.logical_scroll_subscription.borrow_mut().take();
        if let Some(old_subscription) = old_subscription {
            old_subscription.dispose();
        }

        let Some(child) = child else { return };
        let Some(scrollable) = as_logical_scrollable(&child) else {
            return;
        };

        let weak_this = self.to_ref().downgrade();
        let weak_sender = child.downgrade();
        let scroll_invalidated = scrollable.scroll_invalidated(Rc::new(move || {
            if let (Some(this), Some(sender)) = (weak_this.upgrade(), weak_sender.upgrade()) {
                this.update_from_scrollable(&sender);
            }
        }));

        if scrollable.is_logical_scroll_enabled() {
            let target = child.clone();
            let can_horizontally_scroll =
                FerroObjectExtensions::get_observable(fo(&self), Self::can_horizontally_scroll_property())
                    .subscribe_fn(move |x| {
                        if let Some(scrollable) = as_logical_scrollable(&target) {
                            scrollable.set_can_horizontally_scroll(x);
                        }
                    });

            let target = child.clone();
            let can_vertically_scroll =
                FerroObjectExtensions::get_observable(fo(&self), Self::can_vertically_scroll_property()).subscribe_fn(
                    move |x| {
                        if let Some(scrollable) = as_logical_scrollable(&target) {
                            scrollable.set_can_vertically_scroll(x);
                        }
                    },
                );

            let target = child.clone();
            let skipped = Cell::new(false);
            let weak_this = self.to_ref().downgrade();
            let offset =
                FerroObjectExtensions::get_observable(fo(&self), Self::offset_property()).subscribe_fn(move |x| {
                    if !skipped.replace(true) {
                        return;
                    }
                    let Some(this) = weak_this.upgrade() else {
                        return;
                    };
                    if this.state.updating_logical_scroll.get()
                        || this.child().as_ref().is_none_or(|current| !current.ptr_eq(&target))
                    {
                        return;
                    }
                    if let Some(scrollable) = as_logical_scrollable(&target) {
                        if scrollable.offset() != x {
                            scrollable.set_offset(x);
                        }
                    }
                });

            let subscription: Rc<dyn IDisposable> = Rc::new(CompositeDisposable::from_disposables([
                can_horizontally_scroll,
                can_vertically_scroll,
                offset,
                scroll_invalidated,
            ]));
            *self.state.logical_scroll_subscription.borrow_mut() = Some(Subscription::new(subscription));
            self.update_from_scrollable(&child);
        }
    }

    fn update_from_scrollable(&self, child: &Ref<Control>) {
        if self.child().as_ref().is_none_or(|current| !current.ptr_eq(child)) {
            return;
        }
        if self.state.updating_logical_scroll.get() {
            // The active publication rechecks its source snapshot. A nested
            // invalidation must not feed a partially updated range back into
            // the child or let older metrics overwrite newer child state.
            return;
        }
        let Some(scrollable) = as_logical_scrollable(child) else {
            return;
        };
        let logical_scroll = self.state.logical_scroll_subscription.borrow().is_some();

        if logical_scroll != scrollable.is_logical_scroll_enabled() {
            self.update_scrollable_subscription(self.child());
            self.set_current_value(Self::offset_property(), Vector::default());
            self.invalidate_measure();
        } else if scrollable.is_logical_scroll_enabled() {
            // Compare snapshots without making a stable NaN loop forever;
            // the final offset still passes through normal finite coercion.
            let state_bits = |viewport: Size, extent: Size, offset: Vector| {
                [
                    viewport.width.to_bits(),
                    viewport.height.to_bits(),
                    extent.width.to_bits(),
                    extent.height.to_bits(),
                    offset.x.to_bits(),
                    offset.y.to_bits(),
                ]
            };
            let original_offset = self.offset();
            let was_updating = self.state.updating_logical_scroll.replace(true);
            let offset = loop {
                let viewport = scrollable.viewport();
                let extent = scrollable.extent();
                let offset = scrollable.offset();

                // Both setters coerce Offset and propagate metrics to the
                // owning ScrollViewer, whose binding can coerce it again.
                // Suppress that transient feedback until the range is whole.
                self.set_viewport(viewport);
                self.set_extent(extent);
                self.set_current_value(Self::offset_property(), offset);

                if self.child().as_ref().is_none_or(|current| !current.ptr_eq(child))
                    || !scrollable.is_logical_scroll_enabled()
                {
                    break None;
                }
                if state_bits(viewport, extent, offset)
                    == state_bits(scrollable.viewport(), scrollable.extent(), scrollable.offset())
                {
                    break Some(self.offset());
                }
            };
            self.state.updating_logical_scroll.set(was_updating);

            let Some(offset) = offset else {
                if let Some(current) = self.child() {
                    self.update_from_scrollable(&current);
                }
                return;
            };
            // A changed range can already have coerced Offset while feedback
            // was suppressed, so its final assignment need not raise a change.
            // If the effective offset is unchanged, preserve the child's
            // transient wrap/overscroll position: no property change would
            // normally have sent a scroll request back to the child.
            if self.child().as_ref().is_some_and(|current| current.ptr_eq(child))
                && original_offset != offset
                && offset != scrollable.offset()
            {
                scrollable.set_offset(offset);
            }
        }
    }

    fn ensure_anchor_element_selection(&self) {
        if !self.state.is_anchor_element_dirty.get() {
            return;
        }
        let candidates_guard = self.state.anchor_candidates.borrow();
        let Some(candidates) = candidates_guard.as_ref() else {
            return;
        };

        *self.state.anchor_element.borrow_mut() = None;
        self.state.anchor_element_bounds.set(Rect::default());
        self.state.is_anchor_element_dirty.set(false);

        let Some(child) = self.child() else {
            drop(candidates_guard);
            panic!("The scroll content presenter has anchor candidates but no child.");
        };

        let mut best_candidate: Option<&Ref<Control>> = None;
        let mut best_candidate_distance = f64::MAX;
        let this_bounds = Rect::from_size(self.bounds().size());
        let offset = self.offset();
        // Most candidates are children of one panel.
        let mut transforms = TransformsTo::new(&child);

        // Find the anchor candidate that is scrolled closest to the top-left
        // of this ScrollContentPresenter.
        for element in candidates.items.iter() {
            if !element.is_visible() {
                continue;
            }

            // We want the bounds relative to the new offset, regardless of
            // whether the child control has actually been arranged to this
            // offset yet, so translate first to the child control and then apply
            // the offset rather than translating directly to this control.
            let Some(transform) = transforms.of(element) else { continue };
            let position = Point::default().transform(transform) - offset;

            // The candidates that are in the viewport.
            if Rect::from_position_size(position, element.bounds().size()).intersects(this_bounds) {
                let distance: Vector = position.into();
                let candidate_distance = distance.length().abs();

                if candidate_distance < best_candidate_distance {
                    best_candidate = Some(element);
                    best_candidate_distance = candidate_distance;
                }
            }
        }

        let best_candidate = best_candidate.cloned();
        drop(candidates_guard);

        if let Some(best_candidate) = best_candidate {
            // We have a candidate, calculate its bounds relative to the
            // child. Because these bounds aren't relative to the
            // ScrollContentPresenter itself, if they change then we know it
            // wasn't just due to scrolling.
            let unscrolled_bounds = Self::translate_bounds(&best_candidate, &child);
            *self.state.anchor_element.borrow_mut() = Some(best_candidate);
            self.state.anchor_element_bounds.set(unscrolled_bounds);
        }
    }

    fn translate_bounds(control: &Ref<Control>, to: &Ref<Control>) -> Rect {
        match Self::try_translate_bounds(control, to) {
            Some(bounds) => bounds,
            None => ferroui_base::refuse!(State, Rect::default(), "The control's bounds could not be translated to the requested control."),
        }
    }

    fn try_translate_bounds(control: &Ref<Control>, to: &Ref<Control>) -> Option<Rect> {
        if !control.is_visible() {
            return None;
        }

        let p = control.translate_point(Default::default(), to)?;
        Some(Rect::from_position_size(p, control.bounds().size()))
    }

    fn update_snap_points(&self) {
        let content = self.content();
        let scrollable = self.get_scroll_snap_points_info(content.as_ref());

        if let Some(scroll_snap_points_info) = scrollable.as_ref().and_then(|s| as_scroll_snap_points_info(s)) {
            self.state.are_vertical_snap_points_regular
                .set(scroll_snap_points_info.are_vertical_snap_points_regular());
            self.state.are_horizontal_snap_points_regular
                .set(scroll_snap_points_info.are_horizontal_snap_points_regular());

            if !self.state.are_vertical_snap_points_regular.get() {
                let points = scroll_snap_points_info
                    .get_irregular_snap_points(Orientation::Vertical, self.vertical_snap_points_alignment());
                *self.state.vertical_snap_points.borrow_mut() = Some(points);
            } else {
                *self.state.vertical_snap_points.borrow_mut() = Some(Vec::new());
                let (snap_point, offset) = scroll_snap_points_info
                    .get_regular_snap_points(Orientation::Vertical, self.vertical_snap_points_alignment());
                self.state.vertical_snap_point.set(snap_point);
                self.state.vertical_snap_point_offset.set(offset);
            }

            if !self.state.are_horizontal_snap_points_regular.get() {
                let points = scroll_snap_points_info
                    .get_irregular_snap_points(Orientation::Horizontal, self.horizontal_snap_points_alignment());
                *self.state.horizontal_snap_points.borrow_mut() = Some(points);
            } else {
                *self.state.horizontal_snap_points.borrow_mut() = Some(Vec::new());
                let (snap_point, offset) = scroll_snap_points_info
                    .get_regular_snap_points(Orientation::Horizontal, self.horizontal_snap_points_alignment());
                self.state.horizontal_snap_point.set(snap_point);
                self.state.horizontal_snap_point_offset.set(offset);
            }
        } else {
            *self.state.horizontal_snap_points.borrow_mut() = Some(Vec::new());
            *self.state.vertical_snap_points.borrow_mut() = Some(Vec::new());
        }
    }

    fn snap_offset(&self, mut offset: Vector, direction: Vector, snap_to_next: bool) -> Vector {
        let content = self.content();
        let scrollable = self.get_scroll_snap_points_info(content.as_ref());

        if scrollable.is_none()
            || (self.vertical_snap_points_type() == SnapPointsType::None
                && self.horizontal_snap_points_type() == SnapPointsType::None)
        {
            return offset;
        }

        let diff = self.get_alignment_diff();

        let has_vertical_points = self
            .state.vertical_snap_points
            .borrow()
            .as_ref()
            .is_some_and(|points| !points.is_empty());
        if self.vertical_snap_points_type() != SnapPointsType::None
            && (self.state.are_vertical_snap_points_regular.get() || has_vertical_points)
            && (!snap_to_next || direction.y != 0.0)
        {
            let estimated_offset = Vector::new(offset.x, offset.y + diff.y);
            let mut previous_snap_point = 0.0;
            let mut next_snap_point = 0.0;
            let mut mid_point = 0.0;
            let mut has_snap = false;

            if self.state.are_vertical_snap_points_regular.get() {
                let snap_point = self.state.vertical_snap_point.get();
                if snap_point.is_finite() && snap_point > 0.0 {
                    let offset = self.state.vertical_snap_point_offset.get();
                    // FerroLean: regularSnap_fixed_brackets
                    previous_snap_point =
                        ((estimated_offset.y - offset) / snap_point).floor() * snap_point + offset;
                    next_snap_point = previous_snap_point + snap_point;
                    mid_point = (previous_snap_point + next_snap_point) / 2.0;
                    has_snap = true;
                }
            } else if has_vertical_points {
                if let Some(points) = self.state.vertical_snap_points.borrow().as_ref() {
                    (previous_snap_point, next_snap_point) = Self::find_nearest_snap_point(points, estimated_offset.y);
                }
                mid_point = (previous_snap_point + next_snap_point) / 2.0;
                has_snap = true;
            }

            if has_snap {
                let nearest_snap_point = if snap_to_next {
                    if direction.y > 0.0 {
                        previous_snap_point
                    } else {
                        next_snap_point
                    }
                } else if estimated_offset.y < mid_point {
                    previous_snap_point
                } else {
                    next_snap_point
                };

                offset = Vector::new(offset.x, nearest_snap_point - diff.y);
            }
        }

        let has_horizontal_points = self
            .state.horizontal_snap_points
            .borrow()
            .as_ref()
            .is_some_and(|points| !points.is_empty());
        if self.horizontal_snap_points_type() != SnapPointsType::None
            && (self.state.are_horizontal_snap_points_regular.get() || has_horizontal_points)
            && (!snap_to_next || direction.x != 0.0)
        {
            let estimated_offset = Vector::new(offset.x + diff.x, offset.y);
            let mut previous_snap_point = 0.0;
            let mut next_snap_point = 0.0;
            let mut mid_point = 0.0;
            let mut has_snap = false;

            if self.state.are_horizontal_snap_points_regular.get() {
                let snap_point = self.state.horizontal_snap_point.get();
                if snap_point.is_finite() && snap_point > 0.0 {
                    let offset = self.state.horizontal_snap_point_offset.get();
                    // FerroLean: regularSnap_fixed_brackets
                    previous_snap_point =
                        ((estimated_offset.x - offset) / snap_point).floor() * snap_point + offset;
                    next_snap_point = previous_snap_point + snap_point;
                    mid_point = (previous_snap_point + next_snap_point) / 2.0;
                    has_snap = true;
                }
            } else if has_horizontal_points {
                if let Some(points) = self.state.horizontal_snap_points.borrow().as_ref() {
                    (previous_snap_point, next_snap_point) = Self::find_nearest_snap_point(points, estimated_offset.x);
                }
                mid_point = (previous_snap_point + next_snap_point) / 2.0;
                has_snap = true;
            }

            if has_snap {
                let nearest_snap_point = if snap_to_next {
                    if direction.x > 0.0 {
                        previous_snap_point
                    } else {
                        next_snap_point
                    }
                } else if estimated_offset.x < mid_point {
                    previous_snap_point
                } else {
                    next_snap_point
                };

                offset = Vector::new(nearest_snap_point - diff.x, offset.y);
            }
        }

        offset
    }

    fn get_alignment_diff(&self) -> Vector {
        let mut vector = Vector::default();
        let viewport = self.viewport();

        match self.vertical_snap_points_alignment() {
            SnapPointsAlignment::Center => vector += Vector::new(0.0, viewport.height / 2.0),
            SnapPointsAlignment::Far => vector += Vector::new(0.0, viewport.height),
            SnapPointsAlignment::Near => {}
        }

        match self.horizontal_snap_points_alignment() {
            SnapPointsAlignment::Center => vector += Vector::new(viewport.width / 2.0, 0.0),
            SnapPointsAlignment::Far => vector += Vector::new(viewport.width, 0.0),
            SnapPointsAlignment::Near => {}
        }

        vector
    }

    /// The snap points before and after `value` in the sorted, non-empty
    /// `snap_points`.
    fn find_nearest_snap_point(snap_points: &[f64], value: f64) -> (f64, f64) {
        match snap_points.binary_search_by(|point| point.partial_cmp(&value).unwrap_or(Ordering::Equal)) {
            Err(point) => {
                let previous_snap_point = snap_points[point.saturating_sub(1)];
                let next_snap_point = if point >= snap_points.len() {
                    snap_points[snap_points.len() - 1]
                } else {
                    snap_points[point]
                };
                (previous_snap_point, next_snap_point)
            }
            Ok(point) => (snap_points[point], snap_points[point]),
        }
    }

    /// The content viewed as a provider of snap points, if it is one. Keeps
    /// the snap points changed subscriptions on the current provider.
    fn get_scroll_snap_points_info(&self, content: Option<&BoxedValue>) -> Option<Ref<Control>> {
        let mut scrollable = content.and_then(Control::from_boxed);

        let own_content = self.content().as_ref().and_then(Control::from_boxed);

        if let Some(items_control) = own_content.as_ref().and_then(|content| content.downcast_ref::<ItemsControl>()) {
            scrollable = items_control.presenter().and_then(|presenter| presenter.panel()).map(Ref::upcast);
        }

        if let Some(items_presenter) = own_content.as_ref().and_then(|content| content.downcast_ref::<ItemsPresenter>())
        {
            scrollable = items_presenter.panel().map(Ref::upcast);
        }

        let snap_points_info = scrollable.filter(|scrollable| as_scroll_snap_points_info(scrollable).is_some());

        let current = self.state.scroll_snap_points_info.borrow().clone();
        if snap_points_info != current {
            let old_subscriptions = self.state.scroll_snap_points_subscriptions.borrow_mut().take();
            if let Some([vertical, horizontal]) = old_subscriptions {
                vertical.dispose();
                horizontal.dispose();
            }

            *self.state.scroll_snap_points_info.borrow_mut() = snap_points_info.clone();

            if let Some(info) = snap_points_info
                .as_ref()
                .and_then(|info| as_scroll_snap_points_info(info))
            {
                let weak = self.to_ref().downgrade();
                let handler: SnapPointsChangedHandler = Rc::new(move |_, _| {
                    if let Some(this) = weak.upgrade() {
                        this.update_snap_points();
                    }
                });
                let vertical = info.vertical_snap_points_changed(handler.clone());
                let horizontal = info.horizontal_snap_points_changed(handler);
                *self.state.scroll_snap_points_subscriptions.borrow_mut() = Some([vertical, horizontal]);
            }
        }

        snap_points_info
    }

    /// The scroll gesture event of a wheel event of a trackpad gesture (not upstream, #1842), for
    /// the overscroll: the delta and the velocity in offsets (pixels), the velocity for the
    /// momentum of the system.
    fn wheel_gesture_args(&self, gesture: PointerWheelGesture, delta: Vector) -> ScrollGestureEventArgs {
        let delta = Vector::new(-delta.x * 50.0, -delta.y * 50.0);
        if gesture.phase.is_momentum() {
            let velocity = Self::adjust_delta_for_flow_direction(
                Vector::new(-gesture.velocity.x, -gesture.velocity.y),
                self.flow_direction(),
            );
            ScrollGestureEventArgs::new_inertial(gesture.id, delta, velocity)
        } else {
            ScrollGestureEventArgs::new(gesture.id, delta)
        }
    }

    fn adjust_delta_for_flow_direction(delta: Vector, flow_direction: FlowDirection) -> Vector {
        if flow_direction == FlowDirection::RightToLeft {
            return delta.with_x(-delta.x);
        }
        delta
    }
}

/// The object as its root class, for calls that would otherwise resolve to
/// a member of an intermediate class.
fn fo(object: &ferroui_base::FerroObject) -> &ferroui_base::FerroObject {
    object
}

/// The anchor candidates of a presenter (upstream's `HashSet<Control>`): the controls, and the
/// position of each in the list by its address, so that adding and removing one does not search
/// the list.
#[derive(Default)]
struct AnchorCandidates {
    items: Vec<Ref<Control>>,
    positions: FxHashMap<*const Control, usize>,
}

impl AnchorCandidates {
    fn add(&mut self, element: &Ref<Control>) {
        let key: *const Control = &**element;
        if !self.positions.contains_key(&key) {
            self.positions.insert(key, self.items.len());
            self.items.push(element.clone());
        }
    }

    fn remove(&mut self, element: &Ref<Control>) {
        let key: *const Control = &**element;
        let Some(position) = self.positions.remove(&key) else { return };
        self.items.swap_remove(position);
        if let Some(moved) = self.items.get(position) {
            let moved: *const Control = &**moved;
            self.positions.insert(moved, position);
        }
    }
}
