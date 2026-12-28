use super::popup_positioning::{
    CustomPopupPlacementCallback, PopupAnchor, PopupGravity, PopupPositionRequest, PopupPositionerConstraintAdjustment,
};
use super::{
    IPopupHost, LightDismissOverlayLayer, OverlayPopupHost, PopupRoot, TemplateAppliedEventArgs, TemplatedControl,
};
use crate::diagnostics::IPopupHostProvider;
use std::sync::atomic::{AtomicU64, Ordering};
use crate::presenters::ContentPresenter;
use crate::utils::HeardProperties;
use ferroui_base::input::text_input::TransformTrackingHelper;
use ferroui_base::data::core::ValueTypes;
use ferroui_base::utilities::CancelEventArgs;
use ferroui_base::ElementRef;
use crate::{Control, ControlImpl, PixelPointEventArgs, PlacementMode, TopLevel, Window, WindowBase};
use ferroui_base::data::BindingPriority;
use ferroui_base::input::raw::{IRawInputEventArgs, RawPointerEventArgs, RawPointerEventType};
use ferroui_base::input::{FocusManager, InputElement, InputElementImpl, InputManager, PointerPressedEventArgs};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{Layoutable, LayoutableImpl};
use ferroui_base::logical_tree::LogicalTreeAttachmentEventArgs;
use ferroui_base::media::{ScaleTransform, Transform};
use ferroui_base::reactive::{AnonymousObserver, CompositeDisposable, Disposable, IDisposable, ObservableExt, Subscription};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_property, instantiate, AttachedProperty, DirectProperty,
    FerroObject, FerroObjectExtensions, FerroObjectImpl, FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs,
    IFerroDependencyResolver, Matrix, Nullable, PixelPoint, Point, Rect, Ref, Size, StyledElement,
    StyledElementImpl, StyledElementImplExt, StyledProperty, Visual, VisualImpl, VisualImplExt,
    VisualTreeAttachmentEventArgs, WeakRef,
};
use ferroui_base::cell::RefCell;
use std::cell::Cell;
use std::rc::Rc;

/// The value of the `CustomPopupPlacementCallback` property: a callback,
/// compared by identity.
#[derive(Clone)]
pub struct CustomPopupPlacementCallbackValue(pub CustomPopupPlacementCallback);

ferroui_base::styled_value!(shared CustomPopupPlacementCallbackValue);

impl PartialEq for CustomPopupPlacementCallbackValue {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// Displays a popup window.
#[repr(C)]
pub struct Popup {
    base: Control,
    dependency_resolver: RefCell<Option<Rc<dyn IFerroDependencyResolver>>>,
    is_open_requested: Cell<bool>,
    lifecycle_generation: Cell<u64>,
    parent_assignment_generation: Cell<u64>,
    closing_request: Cell<Option<u64>>,
    ignore_is_open_changed: Cell<Option<bool>>,
    is_using_overlay_layer: Cell<bool>,
    use_winui_light_dismiss_overlay: Cell<bool>,
    /// Whether gamepad and remote navigation stays inside the popup while it is open, besides a
    /// light-dismiss popup: the submenu of a menu item (#2037).
    keeps_directional_focus: Cell<bool>,
    open_state: RefCell<Option<Rc<PopupOpenState>>>,
    /// Where the pointer was in the top level when the popup got a place there first.
    pointer_position: Cell<Option<Point>>,
    popup_host_changed_handler: HandlerList<dyn Fn(Option<&Rc<dyn IPopupHost>>)>,
    opened_popups: RefCell<Vec<Ref<Popup>>>,
    closed: HandlerList<dyn Fn()>,
    opened: HandlerList<dyn Fn()>,
    closing: HandlerList<dyn Fn(&CancelEventArgs)>,
    /// The exit transitions of the close being requested, and the host they keep shown
    /// ([`Popup::defer_close`]).
    close_deferral: RefCell<Option<Rc<PopupCloseDeferralState>>>,
    /// Deviation (DEVIATIONS.md, Popup): the subscriptions to the render
    /// transforms of the placement target and of its ancestors while the
    /// popup is open (`subscribe_placement_target_transforms`).
    placement_target_transform_subscriptions: RefCell<(HeardProperties, Vec<Subscription>)>,
    queued_for_placement_target_move: Cell<bool>,
    /// Whether a change of the layout bounds of the placement target's
    /// ancestors positions the open popup again
    /// ([`set_follows_placement_target_layout`](Self::set_follows_placement_target_layout)).
    follows_placement_target_layout: Cell<bool>,
    /// The rectangle of the placement target in its root when the popup
    /// was last positioned for a change of a render transform.
    last_placement_target_rect: Cell<Option<Rect>>,
}

ferroui_base::ferro_cells!(Popup { is_using_overlay_layer });

ferro_class!(Popup: Control);
ferroui_base::ferro_class_info!(Popup { new: Popup::new });
ferro_impl_classes!(Popup: InteractiveImpl, InputElementImpl);

impl ControlImpl for Popup {
    fn on_create_automation_peer(this: &Self) -> Ref<crate::automation::peers::AutomationPeer> {
        crate::automation::peers::PopupAutomationPeer::new(this).upcast()
    }
}

impl FerroObjectImpl for Popup {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let generation = this.lifecycle_generation.get();
        let Some(open_state) = this.open_state() else { return };

        let property = change.property();
        if property == Layoutable::width_property().as_property()
            || property == Layoutable::min_width_property().as_property()
            || property == Layoutable::max_width_property().as_property()
            || property == Layoutable::height_property().as_property()
            || property == Layoutable::min_height_property().as_property()
            || property == Layoutable::max_height_property().as_property()
        {
            this.update_host_sizing(&open_state.popup_host, open_state.top_level(), &open_state.placement_target());
        } else if property == Self::placement_target_property().as_property()
            || property == Self::placement_property().as_property()
            || property == Self::horizontal_offset_property().as_property()
            || property == Self::vertical_offset_property().as_property()
            || property == Self::placement_anchor_property().as_property()
            || property == Self::placement_constraint_adjustment_property().as_property()
            || property == Self::placement_rect_property().as_property()
        {
            if property == Self::placement_target_property().as_property() {
                let new_target = ElementRef::resolve(&change.get_new_value::<Option<ElementRef<Control>>>())
                    .or_else(|| this.find_logical_ancestor_of_type::<Control>(false));

                let Some(new_target) = new_target else {
                    this.close();
                    return;
                };
                if TopLevel::get_top_level(Some(&new_target)) != open_state.top_level() {
                    this.close();
                    return;
                }

                open_state.set_placement_target(new_target);
                if this.placement() != PlacementMode::Pointer {
                    this.subscribe_placement_target_transforms();
                }
            }

            if !this.owns_open_state(generation, &open_state) {
                return;
            }
            this.update_host_position(&open_state.popup_host, &open_state.placement_target());
        } else if property == Self::topmost_property().as_property() {
            open_state.popup_host.set_topmost(change.get_new_value::<bool>());
        } else if property == InputElement::is_hit_test_visible_property().as_property() {
            open_state.popup_host.set_is_hit_test_visible(change.get_new_value::<bool>());
        }
    }
}

ferroui_base::ferro_overrides! { impl StyledElementImpl for Popup {
    fn on_detached_from_logical_tree(this: &Self, e: &LogicalTreeAttachmentEventArgs) {
        Self::parent_on_detached_from_logical_tree(this, e);
        this.close();
    }
} }

impl VisualImpl for Popup {
    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        if this.is_open_requested.get() {
            this.open();
        }
    }
}

impl LayoutableImpl for Popup {
    /// Measures the control: a size of 0,0 as the popup itself takes up no
    /// space.
    fn measure_core(_this: &Self, _available_size: Size) -> Size {
        Size::default()
    }
}

/// Resets the flag that makes the popup ignore changes of `IsOpen`.
struct IgnoreIsOpenScope<'a> {
    owner: &'a Popup,
    previous: Option<bool>,
}

impl Drop for IgnoreIsOpenScope<'_> {
    fn drop(&mut self) {
        self.owner.ignore_is_open_changed.set(self.previous);
    }
}

/// Host setup invokes layout and platform callbacks before the new state can
/// be published. Abandon only this host if one of them replaces the request.
struct PendingPopupHost {
    cleanup: Rc<dyn IDisposable>,
    committed: bool,
}

struct PopupClosingRequest<'a> {
    owner: &'a Popup,
    generation: u64,
}

impl Drop for PopupClosingRequest<'_> {
    fn drop(&mut self) {
        if self.owner.closing_request.get() == Some(self.generation) {
            self.owner.closing_request.set(None);
        }
    }
}

impl Drop for PendingPopupHost {
    fn drop(&mut self) {
        if !self.committed {
            self.cleanup.dispose();
        }
    }
}

ferroui_base::ferro_properties! { impl Popup {
    ferro_property!(
        /// Defines the `WindowManagerAddShadowHint` property.
        pub fn window_manager_add_shadow_hint_property() -> StyledProperty<bool> {
            FerroProperty::register::<Popup, _>("WindowManagerAddShadowHint", false)
        }
    );

    ferro_property!(
        /// Defines the `Child` property.
        pub fn child_property() -> StyledProperty<Option<Ref<Control>>> {
            FerroProperty::register::<Popup, _>("Child", None)
        }
    );

    ferro_property!(
        /// Defines the `InheritsTransform` property.
        pub fn inherits_transform_property() -> StyledProperty<bool> {
            FerroProperty::register::<Popup, _>("InheritsTransform", false)
        }
    );

    ferro_property!(
        /// Defines the `IsOpen` property.
        pub fn is_open_property() -> StyledProperty<bool> {
            FerroProperty::register::<Popup, _>("IsOpen", false)
        }
    );

    ferro_property!(
        /// Defines the `PlacementAnchor` property.
        pub fn placement_anchor_property() -> StyledProperty<PopupAnchor> {
            FerroProperty::register::<Popup, _>("PlacementAnchor", PopupAnchor::NONE)
        }
    );

    ferro_property!(
        /// Defines the `PlacementConstraintAdjustment` property.
        pub fn placement_constraint_adjustment_property() -> StyledProperty<PopupPositionerConstraintAdjustment> {
            FerroProperty::register::<Popup, _>(
                "PlacementConstraintAdjustment",
                PopupPositionerConstraintAdjustment::FLIP_X
                    | PopupPositionerConstraintAdjustment::FLIP_Y
                    | PopupPositionerConstraintAdjustment::SLIDE_X
                    | PopupPositionerConstraintAdjustment::SLIDE_Y
                    | PopupPositionerConstraintAdjustment::RESIZE_X
                    | PopupPositionerConstraintAdjustment::RESIZE_Y,
            )
        }
    );

    ferro_property!(
        /// Defines the `PlacementGravity` property.
        pub fn placement_gravity_property() -> StyledProperty<PopupGravity> {
            FerroProperty::register::<Popup, _>("PlacementGravity", PopupGravity::NONE)
        }
    );

    ferro_property!(
        /// Defines the `Placement` property.
        pub fn placement_property() -> StyledProperty<PlacementMode> {
            FerroProperty::register::<Popup, _>("Placement", PlacementMode::Bottom)
        }
    );

    ferro_property!(
        /// Defines the `PlacementRect` property.
        pub fn placement_rect_property() -> StyledProperty<Option<Rect>> {
            FerroProperty::register::<Popup, _>("PlacementRect", None)
        }
    );

    ferro_property!(
        /// Defines the `PlacementTarget` property.
        ///
        /// The popup does not own its placement target (it is usually an
        /// ancestor of the popup), so the value is an element reference.
        pub fn placement_target_property() -> StyledProperty<Option<ElementRef<Control>>> {
            ValueTypes::register_element_ref::<Control>();
            FerroProperty::register::<Popup, _>("PlacementTarget", None)
        }
    );

    ferro_property!(
        /// Defines the `CustomPopupPlacementCallback` property.
        pub fn custom_popup_placement_callback_property() -> StyledProperty<Option<CustomPopupPlacementCallbackValue>> {
            FerroProperty::register::<Popup, _>("CustomPopupPlacementCallback", None)
        }
    );

    ferro_property!(
        /// Defines the `OverlayDismissEventPassThrough` property.
        pub fn overlay_dismiss_event_pass_through_property() -> StyledProperty<bool> {
            FerroProperty::register::<Popup, _>("OverlayDismissEventPassThrough", false)
        }
    );

    ferro_property!(
        /// Defines the `OverlayInputPassThroughElement` property.
        pub fn overlay_input_pass_through_element_property() -> StyledProperty<Option<ElementRef<InputElement>>> {
            ValueTypes::register_element_ref::<InputElement>();
            FerroProperty::register::<Popup, _>("OverlayInputPassThroughElement", None)
        }
    );

    ferro_property!(
        /// Defines the `HorizontalOffset` property.
        pub fn horizontal_offset_property() -> StyledProperty<f64> {
            FerroProperty::register::<Popup, _>("HorizontalOffset", 0.0)
        }
    );

    ferro_property!(
        /// Defines the `IsLightDismissEnabled` property.
        pub fn is_light_dismiss_enabled_property() -> StyledProperty<bool> {
            FerroProperty::register::<Popup, _>("IsLightDismissEnabled", false)
        }
    );

    ferro_property!(
        /// Defines the `VerticalOffset` property.
        pub fn vertical_offset_property() -> StyledProperty<f64> {
            FerroProperty::register::<Popup, _>("VerticalOffset", 0.0)
        }
    );

    ferro_property!(
        /// Defines the `Topmost` property.
        pub fn topmost_property() -> StyledProperty<bool> {
            FerroProperty::register::<Popup, _>("Topmost", false)
        }
    );

    ferro_property!(
        /// Defines the `TakesFocusFromNativeControl` property.
        pub fn takes_focus_from_native_control_property() -> AttachedProperty<bool> {
            FerroProperty::register_attached::<Popup, Control, _>("TakesFocusFromNativeControl", true)
        }
    );

    ferro_property!(
        /// Defines the `ShouldUseOverlayLayer` property.
        pub fn should_use_overlay_layer_property() -> StyledProperty<bool> {
            FerroProperty::register::<Popup, _>("ShouldUseOverlayLayer", false)
        }
    );

    ferro_property!(
        /// Defines the `IsUsingOverlayLayer` property.
        pub fn is_using_overlay_layer_property() -> DirectProperty<Popup, bool> {
            FerroProperty::register_direct::<Popup, _>("IsUsingOverlayLayer", |o| o.is_using_overlay_layer(), None, false)
        }
    );
} }

impl Popup {
    fn static_constructor() {
        Self::child_property().changed().add_class_handler::<Popup>(|x, e| x.child_changed(e)).detach();
        Self::is_open_property().changed().add_class_handler::<Popup>(|x, e| x.is_open_changed(e)).detach();
        // WinUI: the `Shadow` of a popup is cast by its child (`NeedsDropShadowVisual`).
        Visual::shadow_property().changed().add_class_handler::<Popup>(|x, _| x.update_child_theme_shadow()).detach();
    }

    /// Hands the `Shadow` of the popup to its child, which casts it (with the elevation of the
    /// popup, WinUI's `UpdateDropShadowVisual`); the popup itself casts none.
    fn update_child_theme_shadow(&self) {
        let has_shadow = self.shadow().is_some();
        if has_shadow {
            self.set_theme_shadow_delegated_to_child(true);
        }
        if let Some(child) = self.child() {
            if has_shadow || child.theme_shadow_caster().is_some() {
                let popup: &Visual = self;
                child.set_theme_shadow_popup(has_shadow.then_some(popup));
            }
        }
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self::construct_following(false)
    }

    /// Creates the class data of a popup that follows its placement target when layout moves it, or not
    /// ([`follows_placement_target_layout`](Self::follows_placement_target_layout)).
    #[doc(hidden)]
    #[ferroui_base::constructor]
    pub fn construct_following(follows_placement_target_layout: bool) -> Self {
        Self {
            base: Control::construct(),
            dependency_resolver: RefCell::new(None),
            is_open_requested: Cell::new(false),
            lifecycle_generation: Cell::new(0),
            parent_assignment_generation: Cell::new(0),
            closing_request: Cell::new(None),
            ignore_is_open_changed: Cell::new(None),
            is_using_overlay_layer: Cell::new(false),
            use_winui_light_dismiss_overlay: Cell::new(false),
            keeps_directional_focus: Cell::new(false),
            open_state: RefCell::new(None),
            pointer_position: Cell::new(None),
            popup_host_changed_handler: HandlerList::new(),
            opened_popups: RefCell::new(Vec::new()),
            closed: HandlerList::new(),
            opened: HandlerList::new(),
            closing: HandlerList::new(),
            close_deferral: RefCell::new(None),
            placement_target_transform_subscriptions: RefCell::default(),
            queued_for_placement_target_move: Cell::new(false),
            follows_placement_target_layout: Cell::new(follows_placement_target_layout),
            last_placement_target_rect: Cell::new(None),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    fn subscribe<F: ?Sized + 'static>(&self, select: fn(&Popup) -> &HandlerList<F>, handler: Rc<F>) -> Subscription {
        let token = select(self).add(handler);
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                select(&this).remove(token);
            }
        }))
    }

    /// Raised when the popup closes.
    ///
    /// Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the popup.
    pub fn closed(&self, handler: impl Fn() + 'static) -> Subscription {
        self.subscribe::<dyn Fn()>(|popup| &popup.closed, Rc::new(handler))
    }

    /// Raised when the popup opens.
    ///
    /// Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the popup.
    pub fn opened(&self, handler: impl Fn() + 'static) -> Subscription {
        self.subscribe::<dyn Fn()>(|popup| &popup.opened, Rc::new(handler))
    }

    /// Raised before the popup closes; the close can be cancelled (internal
    /// upstream).
    ///
    /// Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the popup.
    pub fn closing(&self, handler: impl Fn(&CancelEventArgs) + 'static) -> Subscription {
        self.subscribe::<dyn Fn(&CancelEventArgs)>(|popup| &popup.closing, Rc::new(handler))
    }

    /// A FerroUI addition for exit transitions such as `PopupThemeTransition`: called from a
    /// [`closing`](Self::closing) handler, registers `transition` to run when the popup
    /// actually closes. The host of the popup then stays shown, with its child, until every
    /// [`PopupCloseDeferral`] given to a transition completes or is dropped. `IsOpen`, the host
    /// change and `Closed` happen at once, as without a transition. A cancelled close runs no
    /// transition, and opening the popup again releases a host still shown at once.
    ///
    /// Returns `false`, and drops `transition`, outside a `Closing` handler.
    pub fn defer_close(&self, transition: impl FnOnce(PopupCloseDeferral) + 'static) -> bool {
        let Some(generation) = self.closing_request.get() else { return false };
        if !self.is_current_lifecycle_request(generation) {
            return false;
        }
        let (state, earlier) = {
            let mut slot = self.close_deferral.borrow_mut();
            match &*slot {
                Some(state) if state.generation == generation => (state.clone(), None),
                _ => {
                    let state = Rc::new(PopupCloseDeferralState::new(generation));
                    let earlier = slot.replace(state.clone());
                    (state, earlier)
                }
            }
        };
        if let Some(earlier) = earlier {
            earlier.release();
        }
        state.transitions.borrow_mut().push(Box::new(transition));
        true
    }

    /// Releases the host that the exit transitions of an earlier close keep shown.
    fn release_closing_host(&self) {
        let state = self.close_deferral.borrow_mut().take();
        if let Some(state) = state {
            state.release();
        }
    }

    /// Runs the exit transitions registered for the close `generation`; `true` when they took
    /// over the release of `open_state`.
    fn start_close_transitions(&self, generation: u64, open_state: &Rc<PopupOpenState>) -> bool {
        let state = match &*self.close_deferral.borrow() {
            Some(state) if state.generation == generation => state.clone(),
            _ => return false,
        };
        let transitions = std::mem::take(&mut *state.transitions.borrow_mut());
        if transitions.is_empty() {
            return false;
        }
        *state.open_state.borrow_mut() = Some(open_state.clone());
        state.pending.set(transitions.len());
        for transition in transitions {
            transition(PopupCloseDeferral { state: state.clone(), done: false });
        }
        true
    }

    /// Raised when the popup host changes (the popup host provider contract).
    ///
    /// Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the popup.
    pub fn popup_host_changed(
        &self,
        handler: impl Fn(Option<&Rc<dyn IPopupHost>>) + 'static,
    ) -> Subscription {
        self.subscribe::<dyn Fn(Option<&Rc<dyn IPopupHost>>)>(|popup| &popup.popup_host_changed_handler, Rc::new(handler))
    }

    fn open_state(&self) -> Option<Rc<PopupOpenState>> {
        self.open_state.borrow().clone()
    }

    /// The host of the open popup (internal upstream).
    pub fn host(&self) -> Option<Rc<dyn IPopupHost>> {
        self.open_state().map(|open_state| open_state.popup_host.clone())
    }

    /// The popups that are currently open directly inside this popup, in
    /// the order they were opened.
    pub fn opened_popups(&self) -> Vec<Ref<Popup>> {
        self.opened_popups.borrow().clone()
    }

    /// The order of this opening among successfully hosted popup openings.
    ///
    /// Stable until the popup closes, including during `Opened` callbacks. A
    /// reopened popup receives a new sequence. Closed or merely requested
    /// openings return `None`. Consumers can sort popups collected from multiple
    /// hosts without changing the per-parent `opened_popups` collection contract.
    pub fn opening_sequence(&self) -> Option<u64> {
        self.open_state().map(|state| state.opening_sequence)
    }

    /// A hint to the window manager that a shadow should be added to the
    /// popup.
    pub fn window_manager_add_shadow_hint(&self) -> bool {
        self.get_value(Self::window_manager_add_shadow_hint_property())
    }

    pub fn set_window_manager_add_shadow_hint(&self, value: bool) {
        self.set_value(Self::window_manager_add_shadow_hint_property(), value)
    }

    /// The control to display in the popup.
    pub fn child(&self) -> Option<Ref<Control>> {
        self.get_value(Self::child_property())
    }

    pub fn set_child(&self, value: impl Into<Nullable<Control>>) {
        self.set_value(Self::child_property(), value.into().0)
    }

    /// A dependency resolver for the [`PopupRoot`].
    ///
    /// This property allows a client to customize the behaviour of the
    /// popup by injecting a specialized dependency resolver into the
    /// [`PopupRoot`]'s constructor.
    pub fn dependency_resolver(&self) -> Option<Rc<dyn IFerroDependencyResolver>> {
        self.dependency_resolver.borrow().clone()
    }

    pub fn set_dependency_resolver(&self, value: Option<Rc<dyn IFerroDependencyResolver>>) {
        *self.dependency_resolver.borrow_mut() = value;
    }

    /// Determines whether the popup inherits the render transform from its
    /// placement target. Defaults to false.
    pub fn inherits_transform(&self) -> bool {
        self.get_value(Self::inherits_transform_property())
    }

    pub fn set_inherits_transform(&self, value: bool) {
        self.set_value(Self::inherits_transform_property(), value)
    }

    /// Determines how the popup can be dismissed.
    ///
    /// Light dismiss is when the user taps on any area other than the
    /// popup.
    pub fn is_light_dismiss_enabled(&self) -> bool {
        self.get_value(Self::is_light_dismiss_enabled_property())
    }

    pub fn set_is_light_dismiss_enabled(&self, value: bool) {
        self.set_value(Self::is_light_dismiss_enabled_property(), value)
    }

    /// Makes the pointer light-dismiss overlay use the value of
    /// `IsLightDismissEnabled` at opening, as in WinUI.
    ///
    /// Set this before opening. Other dismissal triggers use the current value.
    pub fn set_use_winui_light_dismiss_overlay(&self, value: bool) {
        self.use_winui_light_dismiss_overlay.set(value);
    }

    /// Keeps gamepad and remote navigation inside the popup while it is open, as a light-dismiss
    /// popup does (#2037). Set before opening.
    pub(crate) fn set_keeps_directional_focus(&self, value: bool) {
        self.keeps_directional_focus.set(value);
    }

    /// Whether the popup is currently open.
    pub fn is_open(&self) -> bool {
        self.get_value(Self::is_open_property())
    }

    pub fn set_is_open(&self, value: bool) {
        self.set_value(Self::is_open_property(), value)
    }

    /// The anchor point on the placement rect when the placement is
    /// [`PlacementMode::AnchorAndGravity`].
    pub fn placement_anchor(&self) -> PopupAnchor {
        self.get_value(Self::placement_anchor_property())
    }

    pub fn set_placement_anchor(&self, value: PopupAnchor) {
        self.set_value(Self::placement_anchor_property(), value)
    }

    /// Describes how the popup position will be adjusted if the unadjusted
    /// position would result in the popup being partly constrained.
    pub fn placement_constraint_adjustment(&self) -> PopupPositionerConstraintAdjustment {
        self.get_value(Self::placement_constraint_adjustment_property())
    }

    pub fn set_placement_constraint_adjustment(&self, value: PopupPositionerConstraintAdjustment) {
        self.set_value(Self::placement_constraint_adjustment_property(), value)
    }

    /// Defines in what direction the popup should open when the placement
    /// is [`PlacementMode::AnchorAndGravity`].
    pub fn placement_gravity(&self) -> PopupGravity {
        self.get_value(Self::placement_gravity_property())
    }

    pub fn set_placement_gravity(&self, value: PopupGravity) {
        self.set_value(Self::placement_gravity_property(), value)
    }

    /// The desired placement of the popup in relation to the placement
    /// target.
    pub fn placement(&self) -> PlacementMode {
        self.get_value(Self::placement_property())
    }

    pub fn set_placement(&self, value: PlacementMode) {
        self.set_value(Self::placement_property(), value)
    }

    /// The anchor rectangle within the parent that the popup will be placed
    /// relative to when the placement is
    /// [`PlacementMode::AnchorAndGravity`].
    ///
    /// The placement rect defines a rectangle relative to the placement
    /// target around which the popup will be opened, with the placement
    /// anchor determining which edge of the placement target is used.
    ///
    /// If unset, the anchor rectangle will be the bounds of the placement
    /// target.
    pub fn placement_rect(&self) -> Option<Rect> {
        self.get_value(Self::placement_rect_property())
    }

    pub fn set_placement_rect(&self, value: Option<Rect>) {
        self.set_value(Self::placement_rect_property(), value)
    }

    /// The control that is used to determine the popup's position.
    pub fn placement_target(&self) -> Option<Ref<Control>> {
        ElementRef::resolve(&self.get_value(Self::placement_target_property()))
    }

    pub fn set_placement_target(&self, value: impl Into<Nullable<Control>>) {
        self.set_value(Self::placement_target_property(), ElementRef::from_nullable(value.into().0))
    }

    /// The callback that positions the popup when the placement is
    /// [`PlacementMode::Custom`].
    pub fn custom_popup_placement_callback(&self) -> Option<CustomPopupPlacementCallback> {
        self.get_value(Self::custom_popup_placement_callback_property()).map(|value| value.0)
    }

    pub fn set_custom_popup_placement_callback(&self, value: Option<CustomPopupPlacementCallback>) {
        self.set_value(
            Self::custom_popup_placement_callback_property(),
            value.map(CustomPopupPlacementCallbackValue),
        )
    }

    /// Whether the event that closes the popup is passed through to the
    /// parent window.
    ///
    /// When light dismiss is enabled, clicks outside the popup cause the
    /// popup to close. When this is false, these clicks will be handled by
    /// the popup and not be registered by the parent window. When true, the
    /// events will be passed through to the parent window.
    pub fn overlay_dismiss_event_pass_through(&self) -> bool {
        self.get_value(Self::overlay_dismiss_event_pass_through_property())
    }

    pub fn set_overlay_dismiss_event_pass_through(&self, value: bool) {
        self.set_value(Self::overlay_dismiss_event_pass_through_property(), value)
    }

    /// An element that should receive pointer input events even when
    /// underneath the popup's overlay.
    pub fn overlay_input_pass_through_element(&self) -> Option<Ref<InputElement>> {
        ElementRef::resolve(&self.get_value(Self::overlay_input_pass_through_element_property()))
    }

    pub fn set_overlay_input_pass_through_element(&self, value: impl Into<Nullable<InputElement>>) {
        self.set_value(Self::overlay_input_pass_through_element_property(), ElementRef::from_nullable(value.into().0))
    }

    /// The horizontal offset of the popup in relation to the placement
    /// target.
    /// Whether the open popup is positioned again when a layout pass moves
    /// an ancestor of its placement target (its bounds change), once per
    /// frame and only when the place of the target in the root changed.
    /// Off by default: as upstream, a popup then follows the layout bounds
    /// of its target only (`DEVIATIONS.md`, Popup). The code editor's
    /// popups (completion list, insight, search panel) turn it on, since a
    /// scroll or a reflow of the editor moves the caret they are anchored to.
    pub fn follows_placement_target_layout(&self) -> bool {
        self.follows_placement_target_layout.get()
    }

    /// Sets [`follows_placement_target_layout`](Self::follows_placement_target_layout).
    /// It takes effect at the next opening.
    pub fn set_follows_placement_target_layout(&self, value: bool) {
        self.follows_placement_target_layout.set(value);
    }

    pub fn horizontal_offset(&self) -> f64 {
        self.get_value(Self::horizontal_offset_property())
    }

    pub fn set_horizontal_offset(&self, value: f64) {
        self.set_value(Self::horizontal_offset_property(), value)
    }

    /// The vertical offset of the popup in relation to the placement
    /// target.
    pub fn vertical_offset(&self) -> f64 {
        self.get_value(Self::vertical_offset_property())
    }

    pub fn set_vertical_offset(&self, value: f64) {
        self.set_value(Self::vertical_offset_property(), value)
    }

    /// Whether this popup appears on top of all other windows.
    pub fn topmost(&self) -> bool {
        self.get_value(Self::topmost_property())
    }

    pub fn set_topmost(&self, value: bool) {
        self.set_value(Self::topmost_property(), value)
    }

    /// Whether the popup, on show, transfers focus from any focused native
    /// control to the toolkit. The default is `true`.
    ///
    /// This property only applies to advanced native control embedding
    /// scenarios. By default, if a popup is shown when a native control is
    /// focused, focus is transferred back to the toolkit in order for the
    /// popup to receive input. If this property is set to `false`, then the
    /// shown popup will not receive input until it receives an interaction
    /// which explicitly focuses the popup, such as a mouse click.
    pub fn takes_focus_from_native_control(&self) -> bool {
        self.get_value(Self::takes_focus_from_native_control_property())
    }

    pub fn set_takes_focus_from_native_control(&self, value: bool) {
        self.set_value(Self::takes_focus_from_native_control_property(), value)
    }

    /// Whether the popup should be shown in the overlay layer of the parent
    /// window.
    ///
    /// When this is false the implementation depends on the platform. Use
    /// [`is_using_overlay_layer`](Self::is_using_overlay_layer) to get the
    /// actual popup behavior. This is an equivalent of the overlay popups
    /// platform option, but settable independently per each popup.
    pub fn should_use_overlay_layer(&self) -> bool {
        self.get_value(Self::should_use_overlay_layer_property())
    }

    pub fn set_should_use_overlay_layer(&self, value: bool) {
        self.set_value(Self::should_use_overlay_layer_property(), value)
    }

    /// Whether the popup is shown in the overlay layer of the parent
    /// window.
    pub fn is_using_overlay_layer(&self) -> bool {
        self.is_using_overlay_layer.get()
    }

    fn set_is_using_overlay_layer(&self, value: bool) {
        self.set_and_raise_cell(Self::is_using_overlay_layer_property(), &self.is_using_overlay_layer, value);
    }

    /// Opens the popup.
    pub fn open(&self) {
        // Popup is currently open
        if self.open_state.borrow().is_some() {
            // Open during Closing cancels the older close. An ordinary no-op
            // Open during initial host publication must let that publication
            // finish its Opened and host notifications.
            if self.closing_request.get() == Some(self.lifecycle_generation.get()) {
                self.next_lifecycle_request();
            }
            let _ignore = self.begin_ignoring_is_open(true);
            self.set_current_value(Self::is_open_property(), true);
            return;
        }
        let generation = self.next_lifecycle_request();
        // The child leaves a host that an exit transition still shows before it joins the new one.
        self.release_closing_host();

        let Some(placement_target) =
            self.placement_target().or_else(|| self.find_logical_ancestor_of_type::<Control>(false))
        else {
            self.is_open_requested.set(true);
            return;
        };

        let Some(top_level) = TopLevel::get_top_level(Some(&placement_target)) else {
            self.is_open_requested.set(true);
            return;
        };

        self.is_open_requested.set(false);

        let this = self.to_ref();
        let weak = this.downgrade();
        let Some(popup_host) = OverlayPopupHost::create_popup_host(
            &placement_target,
            self.dependency_resolver(),
            self.should_use_overlay_layer(),
        ) else {
            return;
        };
        let handler_cleanup = Rc::new(CompositeDisposable::with_capacity(7));

        let cleanup_popup = Disposable::create({
            let popup_host = popup_host.clone();
            let handler_cleanup = handler_cleanup.clone();
            move || {
                handler_cleanup.dispose();
                popup_host.set_child(None);
                popup_host.hide();
                popup_host.as_control().set_parent(None);
                popup_host.dispose();
            }
        });
        let mut pending_host = PendingPopupHost { cleanup: cleanup_popup.clone(), committed: false };
        if !self.is_current_lifecycle_request(generation) {
            return;
        }

        self.update_host_sizing(&popup_host, Some(top_level.clone()), &placement_target);
        if !self.is_current_lifecycle_request(generation) {
            return;
        }
        popup_host.set_topmost(self.topmost());
        if !self.is_current_lifecycle_request(generation) {
            return;
        }
        popup_host.set_is_hit_test_visible(self.is_hit_test_visible());
        if !self.is_current_lifecycle_request(generation) {
            return;
        }
        popup_host.set_child(self.child());
        if !self.is_current_lifecycle_request(generation) {
            return;
        }
        popup_host.as_control().set_parent(this.clone());
        if !self.is_current_lifecycle_request(generation) {
            return;
        }

        if self.inherits_transform() {
            let weak = weak.clone();
            handler_cleanup.add(
                TransformTrackingHelper::track(&placement_target.clone().upcast(), true, move |v, m| {
                    if let Some(this) = weak.upgrade() {
                        this.placement_target_transform_changed(v, m);
                    }
                })
                .detach(),
            );
        } else {
            popup_host.set_transform(None);
        }
        if !self.is_current_lifecycle_request(generation) {
            return;
        }

        if let Some(top_level_popup) = popup_host.as_popup_root() {
            handler_cleanup.add(top_level_popup.bind_typed_value(
                ThemeVariant::actual_theme_variant_property(),
                self.get_binding_observable(ThemeVariant::actual_theme_variant_property()),
                BindingPriority::LocalValue,
            ));
        }
        if !self.is_current_lifecycle_request(generation) {
            return;
        }

        self.update_host_position(&popup_host, &placement_target);
        if !self.is_current_lifecycle_request(generation) {
            return;
        }

        let template_applied_subscription = popup_host.template_applied(Rc::new({
            let weak = weak.clone();
            move |e| {
                if let Some(this) = weak.upgrade() {
                    this.root_template_applied(e);
                }
            }
        }));
        handler_cleanup.add(template_applied_subscription.clone());
        if !self.is_current_lifecycle_request(generation) {
            return;
        }

        handler_cleanup.add(placement_target.detached_from_visual_tree({
            let weak = weak.clone();
            move |e| {
                if let Some(this) = weak.upgrade() {
                    this.target_detached(e);
                }
            }
        }).detach());

        self.subscribe_to_top_level(&top_level, &placement_target, &handler_cleanup);
        if !self.is_current_lifecycle_request(generation) {
            return;
        }

        // Deviation (DEVIATIONS.md, Popup): see
        // `subscribe_placement_target_transforms`.
        if self.placement() != PlacementMode::Pointer {
            let weak = weak.clone();
            handler_cleanup.add(Disposable::create(move || {
                if let Some(this) = weak.upgrade() {
                    // Close retires its state before disposal. A callback can
                    // already have installed a different host and transform
                    // subscriptions, which this cleanup does not own.
                    if this.open_state().is_none() {
                        this.unsubscribe_placement_target_transforms();
                    }
                }
            }));
        }

        if let Some(input_manager) = InputManager::instance() {
            let weak = weak.clone();
            handler_cleanup.add(input_manager.process().subscribe(Rc::new(AnonymousObserver::new(
                move |e: Rc<dyn IRawInputEventArgs>| {
                    if let Some(this) = weak.upgrade() {
                        this.listen_for_non_client_click(&*e);
                    }
                },
            ))));
        }

        // Gamepad and remote navigation stays inside a light-dismiss or menu popup while it is
        // open (#2037).
        if self.is_light_dismiss_enabled() || self.keeps_directional_focus.get() {
            let surface = popup_host.as_control().upcast::<InputElement>();
            crate::modal_surfaces::open(&surface);
            handler_cleanup.add(Disposable::create(move || crate::modal_surfaces::close(&surface)));
        }

        if self.is_light_dismiss_enabled() {
            let dismiss_layer = LightDismissOverlayLayer::get_light_dismiss_overlay_layer(&placement_target);

            if let Some(dismiss_layer) = dismiss_layer {
                handler_cleanup.add(dismiss_layer.register(self.overlay_input_pass_through_element().as_ref()));

                let use_opening_value = self.use_winui_light_dismiss_overlay.get();
                let token = dismiss_layer.add_handler(InputElement::pointer_pressed_event(), {
                    let weak = weak.clone();
                    move |_, e: &PointerPressedEventArgs| {
                        if let Some(this) = weak.upgrade() {
                            this.pointer_pressed_dismiss_overlay(e, generation, use_opening_value);
                        }
                    }
                });
                let weak_layer = dismiss_layer.downgrade();
                handler_cleanup.add(Disposable::create(move || {
                    if let Some(dismiss_layer) = weak_layer.upgrade() {
                        dismiss_layer.remove_handler(InputElement::pointer_pressed_event(), token);
                    }
                }));
            }
        }
        if !self.is_current_lifecycle_request(generation) {
            return;
        }

        let parent_popup = find_parent_popup(&placement_target);
        let open_state = Rc::new(PopupOpenState::new(
            placement_target,
            &top_level,
            popup_host.clone(),
            cleanup_popup,
            parent_popup.as_ref(),
            template_applied_subscription,
        ));
        *self.open_state.borrow_mut() = Some(open_state.clone());
        pending_host.committed = true;

        if self.placement() != PlacementMode::Pointer {
            self.subscribe_placement_target_transforms();
        }
        if !self.owns_open_state(generation, &open_state) {
            return;
        }

        if let Some(parent_popup) = parent_popup {
            parent_popup.add_opened_popup(&this);
        } else {
            top_level.add_opened_popup(&this);
        }

        window_manager_add_shadow_hint_changed(&popup_host, self.window_manager_add_shadow_hint());
        if !self.owns_open_state(generation, &open_state) {
            return;
        }

        popup_host.show();
        if !self.owns_open_state(generation, &open_state) {
            return;
        }
        self.set_is_using_overlay_layer(popup_host.as_overlay_popup_host().is_some());
        if !self.owns_open_state(generation, &open_state) {
            return;
        }

        if self.takes_focus_from_native_control() {
            popup_host.take_focus();
        }
        if !self.owns_open_state(generation, &open_state) {
            return;
        }

        {
            let _ignore = self.begin_ignoring_is_open(true);
            self.set_current_value(Self::is_open_property(), true);
        }
        if !self.owns_open_state(generation, &open_state) {
            return;
        }

        for (_, handler) in self.opened.snapshot().iter() {
            handler();
            if !self.owns_open_state(generation, &open_state) {
                return;
            }
        }

        let host = self.host();
        for (_, handler) in self.popup_host_changed_handler.snapshot().iter() {
            handler(host.as_ref());
            if !self.owns_open_state(generation, &open_state) {
                return;
            }
        }
    }

    /// Subscribes to the notifications of the top-level of the placement
    /// target that close or reposition the popup.
    fn subscribe_to_top_level(
        &self,
        top_level: &Ref<TopLevel>,
        placement_target: &Ref<Control>,
        handler_cleanup: &CompositeDisposable,
    ) {
        let weak = self.to_ref().downgrade();

        if let Some(window) = top_level.cast::<Window>() {
            let window: &WindowBase = &window;
            if window.platform_impl().is_some() {
                handler_cleanup.add(window.deactivated({
                    let weak = weak.clone();
                    move || {
                        if let Some(this) = weak.upgrade() {
                            this.window_deactivated();
                        }
                    }
                }).detach());

                handler_cleanup.add(top_level.platform_lost_focus({
                    let weak = weak.clone();
                    move || {
                        if let Some(this) = weak.upgrade() {
                            this.window_lost_focus();
                        }
                    }
                }).detach());

                // Recalculate popup position on parent moved/resized, but not if placement was on pointer
                if self.placement() != PlacementMode::Pointer {
                    handler_cleanup.add(top_level.platform_position_changed({
                        let weak = weak.clone();
                        move |pp| {
                            if let Some(this) = weak.upgrade() {
                                this.window_position_changed(pp);
                            }
                        }
                    }).detach());

                    // If the placement target is moved, update the popup position
                    handler_cleanup.add(placement_target.layout_updated({
                        let weak = weak.clone();
                        move || {
                            if let Some(this) = weak.upgrade() {
                                this.placement_target_layout_updated();
                            }
                        }
                    }).detach());
                }

                return;
            }
        }

        if let Some(parent_popup_root) = top_level.cast::<PopupRoot>() {
            handler_cleanup.add(parent_popup_root.position_changed({
                let weak = weak.clone();
                move |e| {
                    if let Some(this) = weak.upgrade() {
                        this.parent_popup_position_changed(e);
                    }
                }
            }).detach());

            if let Some(popup) = parent_popup_root.parent().and_then(|parent| parent.cast::<Popup>()) {
                handler_cleanup.add(popup.closed({
                    let weak = weak.clone();
                    move || {
                        if let Some(this) = weak.upgrade() {
                            this.parent_closed();
                        }
                    }
                }).detach());
            }
        } else if let Some(platform_impl) = top_level.platform_impl() {
            if platform_impl.as_window_base_impl().is_some() {
                handler_cleanup.add(top_level.platform_lost_focus({
                    let weak = weak.clone();
                    move || {
                        if let Some(this) = weak.upgrade() {
                            this.top_level_lost_platform_focus();
                        }
                    }
                }).detach());

                handler_cleanup.add(top_level.platform_deactivated({
                    let weak = weak.clone();
                    move || {
                        if let Some(this) = weak.upgrade() {
                            this.window_base_deactivated();
                        }
                    }
                }).detach());
            } else {
                handler_cleanup.add(top_level.platform_lost_focus({
                    let weak = weak.clone();
                    move || {
                        if let Some(this) = weak.upgrade() {
                            this.top_level_lost_platform_focus();
                        }
                    }
                }).detach());
            }
        }
    }

    /// Closes the popup.
    pub fn close(&self) {
        self.close_core()
    }

    /// Gets the value of the `TakesFocusFromNativeControl` attached
    /// property on the specified control.
    pub fn get_takes_focus_from_native_control(control: &Control) -> bool {
        control.get_value(Self::takes_focus_from_native_control_property())
    }

    /// Sets the value of the `TakesFocusFromNativeControl` attached
    /// property on the specified control.
    pub fn set_takes_focus_from_native_control_on(control: &Control, value: bool) {
        control.set_value(Self::takes_focus_from_native_control_property(), value)
    }

    /// Helper method to set popup's styling and templated parent (internal
    /// upstream).
    pub fn set_popup_parent(&self, new_parent: Option<&Ref<Control>>) {
        // Logical detachment can close this popup without replacing this parent
        // assignment. Track assignments separately from open/close requests.
        let generation = self.parent_assignment_generation.get().wrapping_add(1);
        self.parent_assignment_generation.set(generation);
        let placement_target = self.placement_target();
        let new_parent_element: Option<Ref<StyledElement>> = new_parent.map(|parent| parent.clone().upcast());
        if self.parent().is_some() && self.parent() != new_parent_element {
            self.set_parent(None);
            // Parent notification and logical detachment can synchronously
            // open a new session. Do not clear its parent a second time.
            if self.parent_assignment_generation.get() != generation
                || self.parent().is_some()
                || self.placement_target() != placement_target
            {
                return;
            }
        }

        if self.parent().is_none() || self.placement_target().as_ref() != new_parent {
            self.set_parent(Nullable(new_parent_element.clone()));
        }
        if self.parent_assignment_generation.get() != generation
            || self.parent() != new_parent_element
            || self.placement_target() != placement_target
        {
            return;
        }
        // A nested assignment to the same parent still owns completion of
        // its templated parent, even when its parent write was a no-op.
        self.set_templated_parent(Nullable(new_parent.and_then(|parent| parent.templated_parent())));
    }

    fn update_host_position(&self, popup_host: &Rc<dyn IPopupHost>, placement_target: &Ref<Control>) {
        // A popup placed at the pointer stays where that was when it was placed first (#22359).
        if self.placement() != PlacementMode::Pointer {
            self.pointer_position.set(None);
        } else if self.pointer_position.get().is_none() {
            let top_level = TopLevel::get_top_level(Some(placement_target));
            self.pointer_position.set(top_level.map(|top_level| top_level.pointer_in_client()));
        }
        let request = PopupPositionRequest::new_with(
            placement_target.clone().upcast(),
            self.placement(),
            Point::new(self.horizontal_offset(), self.vertical_offset()),
            self.placement_anchor(),
            self.placement_gravity(),
            self.placement_constraint_adjustment(),
            Some(self.placement_rect().unwrap_or_else(|| Rect::from_size(placement_target.bounds().size()))),
            self.custom_popup_placement_callback(),
        );
        popup_host.configure_position(request.with_pointer_position(self.pointer_position.get()));
    }

    fn update_host_sizing(
        &self,
        popup_host: &Rc<dyn IPopupHost>,
        top_level: Option<Ref<TopLevel>>,
        placement_target: &Ref<Control>,
    ) {
        let mut scale_x = 1.0;
        let mut scale_y = 1.0;

        let matrix = if self.inherits_transform() {
            top_level.and_then(|top_level| placement_target.transform_to_visual(&top_level))
        } else {
            None
        };

        if let Some(m) = matrix {
            scale_x = (m.m11 * m.m11 + m.m12 * m.m12).sqrt();
            scale_y = (m.m21 * m.m21 + m.m22 * m.m22).sqrt();

            // Ideally we'd only assign a ScaleTransform here when the scale != 1, but there's
            // an issue with LayoutTransformControl in that it sets its LayoutTransform property
            // with LocalValue priority in ArrangeOverride in certain cases when LayoutTransform
            // is null, which breaks TemplateBindings to this property.
            let transform: Ref<Transform> = ScaleTransform::with_scale(scale_x, scale_y).upcast();
            popup_host.set_transform(Some(transform));
        } else {
            popup_host.set_transform(None);
        }

        popup_host.set_width(self.width() * scale_x);
        popup_host.set_min_width(self.min_width() * scale_x);
        popup_host.set_max_width(self.max_width() * scale_x);
        popup_host.set_height(self.height() * scale_y);
        popup_host.set_min_height(self.min_height() * scale_y);
        popup_host.set_max_height(self.max_height() * scale_y);
    }

    /// Subscribes to the changes of the render transforms of the placement
    /// target and of its visual ancestors, in place of the previous
    /// subscriptions, and remembers where the target is in its root.
    ///
    /// Deviation (DEVIATIONS.md, Popup): upstream positions an open popup
    /// again only when its window or parent popup moves and when the
    /// bounds of the placement target change (`Popup.HandlePositionChange`,
    /// `PlacementTargetLayoutUpdated`). The anchor rectangle is the place of
    /// the target in the root, which the render transforms are part of, so
    /// a popup opened while its target was moved by an animated render
    /// transform (a page that slides in) stayed where the target was when
    /// it opened. The popup is positioned again, once per frame, when a
    /// render transform of the chain is set, replaced or removed, or a
    /// mutable one changes in place, or (for a popup that opts in with
    /// [`set_follows_placement_target_layout`](Self::set_follows_placement_target_layout))
    /// the layout bounds of an element of the chain change, and the place of
    /// the target in the root differs from the last one (`docs/porting/decisions/
    /// popup-opened-while-its-target-moves.md`).
    fn subscribe_placement_target_transforms(&self) {
        let generation = self.lifecycle_generation.get();
        let Some(open_state) = self.open_state() else { return };
        let placement_target = open_state.placement_target();
        let is_current = || {
            self.owns_open_state(generation, &open_state)
                && open_state.placement_target() == placement_target
        };
        let rect = placement_target_rect_in_root(&placement_target);
        if !is_current() {
            return;
        }

        let (mut heard, mut subscriptions) = (HeardProperties::default(), Vec::new());
        let properties = [
            Visual::render_transform_property().as_property(),
            Visual::render_transform_origin_property().as_property(),
            Visual::bounds_property().as_property(),
        ];
        let properties = if self.follows_placement_target_layout.get() { &properties[..] } else { &properties[..2] };
        let weak = self.to_ref().downgrade();
        let handler: Rc<dyn Fn(&FerroPropertyChangedEventArgs<'_>)> = Rc::new(move |e| {
            if let Some(this) = weak.upgrade() {
                this.placement_target_ancestor_property_changed(e);
            }
        });
        let mut visual = Some(placement_target.clone().upcast::<Visual>());
        while let Some(current) = visual {
            heard.hear(&current, properties, &handler);
            if let Some(mutable_transform) =
                current.render_transform().as_ref().and_then(|render_transform| render_transform.as_mutable_transform())
            {
                let weak = self.to_ref().downgrade();
                subscriptions.push(Subscription::new(mutable_transform.changed(Rc::new(move || {
                    if let Some(this) = weak.upgrade() {
                        this.enqueue_for_placement_target_move();
                    }
                }))));
            }

            visual = current.get_visual_parent();
            if !is_current() {
                return;
            }
        }
        // Publish only after all virtual transform reads. A nested request may
        // already have subscribed its own target while this one was suspended.
        let previous = self.placement_target_transform_subscriptions.replace((heard, subscriptions));
        self.last_placement_target_rect.set(rect);
        drop(previous);
    }

    fn unsubscribe_placement_target_transforms(&self) {
        drop(self.placement_target_transform_subscriptions.take());
    }

    fn placement_target_ancestor_property_changed(&self, e: &FerroPropertyChangedEventArgs<'_>) {
        if !e.is_effective_value_change() {
            return;
        }
        if e.property() == Visual::render_transform_property().as_property() {
            // A mutable transform of the chain may have been replaced.
            let generation = self.lifecycle_generation.get();
            let Some(open_state) = self.open_state() else { return };
            let target = open_state.placement_target();
            let last = self.last_placement_target_rect.get();
            self.subscribe_placement_target_transforms();
            if !self.owns_open_state(generation, &open_state) || open_state.placement_target() != target {
                return;
            }
            self.last_placement_target_rect.set(last);
            self.enqueue_for_placement_target_move();
        } else if e.property() == Visual::render_transform_origin_property().as_property()
            || (self.follows_placement_target_layout.get() && e.property() == Visual::bounds_property().as_property())
        {
            self.enqueue_for_placement_target_move();
        }
    }

    fn enqueue_for_placement_target_move(&self) {
        if self.queued_for_placement_target_move.get() {
            return;
        }
        self.queued_for_placement_target_move.set(true);
        let this = self.to_ref();
        Dispatcher::ui_thread().post_local(move || this.placement_target_moved(), DispatcherPriority::AFTER_RENDER);
    }

    fn placement_target_moved(&self) {
        self.queued_for_placement_target_move.set(false);
        let generation = self.lifecycle_generation.get();
        let Some(open_state) = self.open_state() else { return };
        let placement_target = open_state.placement_target();
        let rect = placement_target_rect_in_root(&placement_target);
        if !self.owns_open_state(generation, &open_state) || open_state.placement_target() != placement_target {
            return;
        }
        if rect == self.last_placement_target_rect.get() {
            return;
        }
        self.last_placement_target_rect.set(rect);
        self.update_host_position(&open_state.popup_host, &placement_target);
    }

    fn handle_position_change(&self) {
        if let Some(open_state) = self.open_state() {
            self.update_host_position(&open_state.popup_host, &open_state.placement_target());
        }
    }

    /// Called when the `IsOpen` property changes.
    fn is_open_changed(&self, e: &FerroPropertyChangedEventArgs<'_>) {
        let value = e.get_new_value::<bool>();
        if self.ignore_is_open_changed.get() == Some(value) {
            self.ignore_is_open_changed.set(None);
            return;
        }
        if value {
            self.open();
        } else {
            self.close();
        }
    }

    /// Called when the `Child` property changes.
    fn child_changed(&self, e: &FerroPropertyChangedEventArgs<'_>) {
        let (old_value, new_value) = e.get_old_and_new_value::<Option<Ref<Control>>>();

        self.logical_children().clear();

        if let Some(old_value) = old_value {
            old_value.set_parent(None);
            if self.shadow().is_some() {
                old_value.set_theme_shadow_popup(None);
            }
        }

        if let Some(new_value) = new_value {
            new_value.set_parent(self.to_ref());
            self.logical_children().add(new_value.upcast());
        }

        if self.shadow().is_some() {
            self.update_child_theme_shadow();
        }
    }

    fn close_core(&self) {
        // Deviation (DEVIATIONS.md, Popup): open and close requests have generations,
        // so a request replaced by one of its own callbacks stops.
        let generation = self.next_lifecycle_request();
        self.closing_request.set(Some(generation));
        let _closing = PopupClosingRequest { owner: self, generation };
        let closing_args = CancelEventArgs::new();
        for (_, handler) in self.closing.snapshot().iter() {
            handler(&closing_args);
            if !self.is_current_lifecycle_request(generation) {
                return;
            }
        }
        if closing_args.cancel() {
            // The exit transitions of a cancelled close do not run.
            self.close_deferral.borrow_mut().take();
            // Deviation (DEVIATIONS.md, Popup): upstream leaves IsOpen false on the
            // open popup; it is set back to the state of the popup.
            let value = self.open_state().is_some() || self.is_open_requested.get();
            let _ignore = self.begin_ignoring_is_open(value);
            self.set_current_value(Self::is_open_property(), value);
            return;
        }

        self.is_open_requested.set(false);
        // Retire exactly this state before disposal invokes application code.
        // A nested Open owns a new state, which the old close cannot clear.
        let Some(open_state) = self.open_state.take() else {
            let _ignore = self.begin_ignoring_is_open(false);
            self.set_current_value(Self::is_open_property(), false);
            return;
        };
        self.pointer_position.set(None);

        let this = self.to_ref();
        if let Some(parent_popup) = open_state.parent_popup() {
            parent_popup.remove_opened_popup(&this);
        } else if let Some(top_level) = open_state.top_level() {
            top_level.remove_opened_popup(&this);
        }

        return_focus_to_parent_popup(&open_state);
        if !self.start_close_transitions(generation, &open_state) {
            open_state.dispose();
        }
        if !self.is_current_lifecycle_request(generation) {
            return;
        }

        for (_, handler) in self.popup_host_changed_handler.snapshot().iter() {
            handler(None);
            if !self.is_current_lifecycle_request(generation) {
                return;
            }
        }

        {
            let _ignore = self.begin_ignoring_is_open(false);
            self.set_current_value(Self::is_open_property(), false);
        }
        if !self.is_current_lifecycle_request(generation) {
            return;
        }

        for (_, handler) in self.closed.snapshot().iter() {
            handler();
            if !self.is_current_lifecycle_request(generation) {
                return;
            }
        }
    }

    fn listen_for_non_client_click(&self, e: &dyn IRawInputEventArgs) {
        let mouse = e.downcast_ref::<RawPointerEventArgs>();

        if self.is_light_dismiss_enabled()
            && mouse.is_some_and(|mouse| mouse.type_() == RawPointerEventType::NonClientLeftButtonDown)
        {
            self.close_core();
        }
    }

    fn pointer_pressed_dismiss_overlay(&self, e: &PointerPressedEventArgs, generation: u64, use_opening_value: bool) {
        if !self.is_current_lifecycle_request(generation)
            || (!use_opening_value && !self.is_light_dismiss_enabled())
        {
            return;
        }
        let Some(v) = e.source().and_then(|source| source.cast::<Visual>()) else { return };

        if !self.is_child_or_this(&v) {
            if self.overlay_dismiss_event_pass_through() {
                pass_through_event(e);
            }

            // Ensure the popup is closed if it was not closed by a pass-through event handler
            if self.is_open() && self.is_current_lifecycle_request(generation) {
                self.close_core();
            }
        }
    }

    fn target_detached(&self, _e: &VisualTreeAttachmentEventArgs) {
        self.close();
    }

    fn root_template_applied(&self, _e: &TemplateAppliedEventArgs) {
        let Some(open_state) = self.open_state() else { return };

        let popup_host = open_state.popup_host.clone();

        open_state.unsubscribe_template_applied();

        open_state.set_presenter_subscription(None);

        // If the Popup appears in a control template, then the child controls
        // that appear in the popup host need to have their TemplatedParent
        // properties set.
        if self.templated_parent().is_some() {
            if let Some(presenter) = popup_host.presenter() {
                presenter.apply_template();

                let weak = self.to_ref().downgrade();
                let presenter_object: &FerroObject = &presenter;
                let presenter_subscription = FerroObjectExtensions::get_observable(
                    presenter_object,
                    ContentPresenter::child_property(),
                )
                .subscribe_fn(
                    move |control: Option<Ref<Control>>| {
                        if let Some(this) = weak.upgrade() {
                            this.set_templated_parent_and_apply_child_templates(control.as_ref());
                        }
                    },
                );

                open_state.set_presenter_subscription(Some(presenter_subscription));
            }
        }
    }

    fn set_templated_parent_and_apply_child_templates(&self, control: Option<&Ref<Control>>) {
        if let Some(control) = control {
            TemplatedControl::apply_templated_parent(control, self.templated_parent().as_ref());
        }
    }

    fn is_child_or_this(&self, child: &Visual) -> bool {
        let Some(open_state) = self.open_state() else { return false };

        let popup_host: Ref<Visual> = open_state.popup_host.as_control().upcast();

        let mut root = child.visual_root();

        while let Some(current) = root {
            let Some(element) = current.downcast_ref::<InputElement>() else { break };
            let Some(hosted_root) = element.as_hosted_visual_tree_root() else { break };

            if current == popup_host {
                return true;
            }

            root = hosted_root.host().and_then(|host| host.visual_root());
        }

        false
    }

    /// Whether `visual` is inside the open popup.
    pub fn is_inside_popup(&self, visual: &Visual) -> bool {
        let Some(open_state) = self.open_state() else { return false };

        let popup_host = open_state.popup_host.as_control();

        popup_host.is_visual_ancestor_of(visual)
    }

    /// Whether the pointer is over the open popup.
    pub fn is_pointer_over_popup(&self) -> bool {
        self.open_state().is_some_and(|open_state| open_state.popup_host.as_control().is_pointer_over())
    }

    fn window_deactivated(&self) {
        if self.is_light_dismiss_enabled() {
            self.close();
        }
    }

    fn window_base_deactivated(&self) {
        if self.is_light_dismiss_enabled() {
            self.close();
        }
    }

    fn parent_closed(&self) {
        if self.is_light_dismiss_enabled() {
            self.close();
        }
    }

    fn top_level_lost_platform_focus(&self) {
        if self.is_light_dismiss_enabled() {
            self.close();
        }
    }

    fn placement_target_transform_changed(&self, _v: &Ref<Visual>, _matrix: Option<Matrix>) {
        if let Some(open_state) = self.open_state() {
            self.update_host_sizing(&open_state.popup_host, open_state.top_level(), &open_state.placement_target());
        }
    }

    fn window_lost_focus(&self) {
        if self.is_light_dismiss_enabled() {
            self.close();
        }
    }

    fn window_position_changed(&self, _pp: PixelPoint) {
        self.handle_position_change();
    }

    fn placement_target_layout_updated(&self) {
        let Some(open_state) = self.open_state() else { return };

        // A LayoutUpdated event is raised for the whole visual tree:
        // the bounds of the PlacementTarget might not have effectively changed.
        let new_bounds = open_state.placement_target().bounds();
        if new_bounds == open_state.last_placement_target_bounds.get() {
            return;
        }

        open_state.last_placement_target_bounds.set(new_bounds);
        self.update_host_position(&open_state.popup_host, &open_state.placement_target());
    }

    fn parent_popup_position_changed(&self, _e: &PixelPointEventArgs) {
        self.handle_position_change();
    }

    fn next_lifecycle_request(&self) -> u64 {
        let generation = self.lifecycle_generation.get().wrapping_add(1);
        self.lifecycle_generation.set(generation);
        generation
    }

    fn is_current_lifecycle_request(&self, generation: u64) -> bool {
        self.lifecycle_generation.get() == generation
    }

    fn owns_open_state(&self, generation: u64, state: &Rc<PopupOpenState>) -> bool {
        self.is_current_lifecycle_request(generation)
            && self.open_state.borrow().as_ref().is_some_and(|current| Rc::ptr_eq(current, state))
    }

    fn begin_ignoring_is_open(&self, value: bool) -> IgnoreIsOpenScope<'_> {
        let previous = self.ignore_is_open_changed.replace(Some(value));
        IgnoreIsOpenScope { owner: self, previous }
    }

    /// The popup as a popup host provider (the diagnostics contract it
    /// implements upstream).
    pub fn to_popup_host_provider(&self) -> Rc<dyn IPopupHostProvider> {
        Rc::new(PopupHostProvider(self.to_ref()))
    }

    /// Records a popup opened directly inside this popup (internal
    /// upstream).
    pub fn add_opened_popup(&self, popup: &Ref<Popup>) {
        self.opened_popups.borrow_mut().push(popup.clone());
    }

    /// Forgets a popup opened directly inside this popup (internal
    /// upstream).
    pub fn remove_opened_popup(&self, popup: &Ref<Popup>) {
        let mut opened_popups = self.opened_popups.borrow_mut();
        if let Some(index) = opened_popups.iter().position(|p| p == popup) {
            opened_popups.remove(index);
        }
    }
}

fn window_manager_add_shadow_hint_changed(host: &Rc<dyn IPopupHost>, hint: bool) {
    if let Some(pr) = host.as_popup_root() {
        pr.set_window_manager_add_shadow_hint(hint);
    }
}

fn pass_through_event(e: &PointerPressedEventArgs) {
    let Some(layer) = e.source().and_then(|source| source.cast::<LightDismissOverlayLayer>()) else { return };
    let Some(root) = layer.visual_root().and_then(|root| root.cast::<InputElement>()) else { return };

    let p = e.get_current_point(Some(&root));
    let layer_visual: Ref<Visual> = layer.upcast();
    let hit = root.input_hit_test_filtered(p.position, &|x: &Visual| !x.to_ref().ptr_eq(&layer_visual), true);

    if let Some(hit) = hit {
        e.pointer().capture(Some(&hit));
        hit.raise_event(e);
        e.set_handled(true);
    }
}

fn find_parent_popup(placement_target: &Visual) -> Option<Ref<Popup>> {
    for visual in placement_target.get_self_and_visual_ancestors() {
        if visual.is::<PopupRoot>() || visual.is::<OverlayPopupHost>() {
            return visual
                .cast::<StyledElement>()
                .and_then(|element| element.parent())
                .and_then(|parent| parent.cast::<Popup>());
        }
    }

    None
}

/// The focus in a popup that closes goes back to what had it in the popup it opened from. Deviation (DEVIATIONS.md, Popup): the
/// element that leaves with the popup would give it to what had it in the window, behind both.
fn return_focus_to_parent_popup(open_state: &PopupOpenState) {
    if !open_state.popup_host.as_control().is_keyboard_focus_within() {
        return;
    }
    let Some(parent) = open_state.parent_popup().and_then(|popup| popup.host()) else { return };
    let parent = parent.as_control();
    let had_it = FocusManager::get_focus_manager(&parent).and_then(|manager| manager.get_focused_element_in_scope(&parent));
    if let Some(element) = had_it {
        element.focus();
    }
}

/// The rectangle of `placement_target` in its visual root, render
/// transforms included; `None` when it is not in a tree.
fn placement_target_rect_in_root(placement_target: &Ref<Control>) -> Option<Rect> {
    let visual: Ref<Visual> = placement_target.clone().upcast();
    let root = visual.visual_root()?;
    let matrix = visual.transform_to_visual(&root)?;
    Some(Rect::from_position_size(Point::default(), visual.bounds().size()).transform_to_aabb(matrix))
}

/// The state of an open popup.
struct PopupOpenState {
    opening_sequence: u64,
    cleanup: Rc<dyn IDisposable>,
    presenter_cleanup: RefCell<Option<Rc<dyn IDisposable>>>,
    template_applied_subscription: Rc<dyn IDisposable>,
    placement_target: RefCell<Ref<Control>>,
    last_placement_target_bounds: Cell<Rect>,
    top_level: WeakRef<TopLevel>,
    parent_popup: Option<WeakRef<Popup>>,
    popup_host: Rc<dyn IPopupHost>,
}

impl PopupOpenState {
    fn new(
        placement_target: Ref<Control>,
        top_level: &Ref<TopLevel>,
        popup_host: Rc<dyn IPopupHost>,
        cleanup: Rc<dyn IDisposable>,
        parent_popup: Option<&Ref<Popup>>,
        template_applied_subscription: Rc<dyn IDisposable>,
    ) -> Self {
        static NEXT_OPENING: AtomicU64 = AtomicU64::new(1);
        // `fetch_update` is the name on the workspace Rust 1.89 baseline (`try_update` is newer).
        #[allow(deprecated)]
        let opening_sequence = NEXT_OPENING
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| value.checked_add(1))
            .expect("popup opening sequence exhausted");
        Self {
            opening_sequence,
            cleanup,
            presenter_cleanup: RefCell::new(None),
            template_applied_subscription,
            last_placement_target_bounds: Cell::new(placement_target.bounds()),
            placement_target: RefCell::new(placement_target),
            top_level: top_level.downgrade(),
            parent_popup: parent_popup.map(Ref::downgrade),
            popup_host,
        }
    }

    /// The top-level of the placement target; `None` once it is gone.
    fn top_level(&self) -> Option<Ref<TopLevel>> {
        self.top_level.upgrade()
    }

    fn parent_popup(&self) -> Option<Ref<Popup>> {
        self.parent_popup.as_ref().and_then(WeakRef::upgrade)
    }

    fn placement_target(&self) -> Ref<Control> {
        self.placement_target.borrow().clone()
    }

    fn set_placement_target(&self, value: Ref<Control>) {
        self.last_placement_target_bounds.set(value.bounds());
        *self.placement_target.borrow_mut() = value;
    }

    /// Stops listening for the template of the host being applied.
    fn unsubscribe_template_applied(&self) {
        self.template_applied_subscription.dispose();
    }

    fn set_presenter_subscription(&self, presenter_cleanup: Option<Rc<dyn IDisposable>>) {
        let old = self.presenter_cleanup.replace(presenter_cleanup);
        if let Some(old) = old {
            old.dispose();
        }
    }
}

impl IDisposable for PopupOpenState {
    fn dispose(&self) {
        let presenter_cleanup = self.presenter_cleanup.borrow().clone();
        if let Some(presenter_cleanup) = presenter_cleanup {
            presenter_cleanup.dispose();
        }

        self.cleanup.dispose();
    }
}

/// The exit transitions of one close of a popup ([`Popup::defer_close`]) and the host they keep
/// shown.
struct PopupCloseDeferralState {
    generation: u64,
    transitions: RefCell<Vec<Box<dyn FnOnce(PopupCloseDeferral)>>>,
    pending: Cell<usize>,
    open_state: RefCell<Option<Rc<PopupOpenState>>>,
}

impl PopupCloseDeferralState {
    fn new(generation: u64) -> Self {
        Self { generation, transitions: RefCell::new(Vec::new()), pending: Cell::new(0), open_state: RefCell::new(None) }
    }

    /// Hides and disposes the host, once.
    fn release(&self) {
        self.transitions.borrow_mut().clear();
        let open_state = self.open_state.borrow_mut().take();
        if let Some(open_state) = open_state {
            open_state.dispose();
        }
    }
}

/// A FerroUI addition: what an exit transition of a popup holds while it plays
/// ([`Popup::defer_close`]). The host of the closed popup is released when every deferral of
/// the close has completed or been dropped.
pub struct PopupCloseDeferral {
    state: Rc<PopupCloseDeferralState>,
    done: bool,
}

impl PopupCloseDeferral {
    /// The transition is over.
    pub fn complete(mut self) {
        self.finish();
    }

    fn finish(&mut self) {
        if std::mem::replace(&mut self.done, true) {
            return;
        }
        let pending = self.state.pending.get().saturating_sub(1);
        self.state.pending.set(pending);
        if pending == 0 {
            self.state.release();
        }
    }
}

impl Drop for PopupCloseDeferral {
    fn drop(&mut self) {
        self.finish();
    }
}

impl std::fmt::Debug for PopupCloseDeferral {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PopupCloseDeferral").field("done", &self.done).finish()
    }
}

/// The popup host provider contract of a popup.
struct PopupHostProvider(Ref<Popup>);

impl IPopupHostProvider for PopupHostProvider {
    fn popup_host(&self) -> Option<Rc<dyn IPopupHost>> {
        self.0.host()
    }

    fn popup_host_changed(&self, handler: Rc<dyn Fn(Option<&Rc<dyn IPopupHost>>)>) -> Rc<dyn IDisposable> {
        self.0.popup_host_changed(move |host| handler(host)).detach()
    }
}
