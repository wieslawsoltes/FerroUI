use crate::automation::peers::{AutomationPeer, NoneAutomationPeer};
use crate::primitives::{AdornerLayer, FlyoutBase};
use crate::templates::{DataTemplates, IDataTemplateHost, ITemplateOf};
use crate::Panel;
use crate::ContextMenu;
use ferroui_base::data::core::ValueTypes;
use ferroui_base::reactive::IDisposable;
use crate::{RequestBringIntoViewEventArgs, SizeChangedEventArgs};
use ferroui_base::input::{
    ContextRequestedEventArgs, FocusChangedEventArgs, InputElement, InputElementImpl, InputElementImplExt, KeyEventArgs,
    MouseButton, NavigationMethod,
    PointerReleasedEventArgs,
};
use ferroui_base::interactivity::{
    Interactive, InteractiveImpl, RoutedEvent, RoutedEventArgs, RoutedEventHandlerToken, RoutingStrategies,
};
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::styling::{ISetterValue, Setter};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::utilities::RareCell;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_property, ferro_routed_event, instantiate, AnyValue, BoxedValue,
    FerroObject, FerroObjectImpl, FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, IntoRef, Nullable,
    ObjectType, PropertyChangeHandler, Rect,
    Ref, Size, StyledElement, StyledElementImpl, StyledProperty, Visual, VisualImpl, VisualImplExt, VisualTreeAttachmentEventArgs,
};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoadState {
    Unloaded,
    Loaded,
    LoadPending,
}

// Note the following:
// `queue`:
//   Is the queue where any control will be added to indicate that its loaded
//   event should be scheduled and called later.
// `processing_queue`:
//   Contains a copied snapshot of `queue` at the time when processing starts
//   and individual events are being fired. This is needed because new
//   controls can be added in the Loaded event itself.
const NOT_QUEUED: u32 = u32::MAX;

#[derive(Default)]
struct LoadedQueues {
    is_loaded_processing: bool,
    /// Queued controls waiting for `Loaded` in insertion order. Membership and slot index are
    /// tracked intrusively on `Control::loaded_queue_slot` (in padding bytes after `load_state`),
    /// avoiding a parallel `HashMap` while preserving O(1) add/remove and immediate release.
    queue: Vec<Option<Ref<Control>>>,
    live: usize,
    processing_queue: VecDeque<Ref<Control>>,
    /// Whether the queue is registered to be released once a burst is over (#836).
    resting: bool,
}

impl LoadedQueues {
    fn add(&mut self, control: Ref<Control>) -> bool {
        if control.loaded_queue_slot.get() != NOT_QUEUED {
            return false;
        }
        let slot = self.queue.len() as u32;
        control.loaded_queue_slot.set(slot);
        self.queue.push(Some(control));
        self.live += 1;
        true
    }

    fn remove(&mut self, control: &Ref<Control>) {
        let slot = control.loaded_queue_slot.replace(NOT_QUEUED);
        if slot == NOT_QUEUED {
            return;
        }
        if let Some(entry) = self.queue.get_mut(slot as usize) {
            if entry.take().is_some() {
                self.live = self.live.saturating_sub(1);
            }
        }
        if self.queue.len() > 64 && self.live * 2 < self.queue.len() {
            let mut write = 0usize;
            for read in 0..self.queue.len() {
                if let Some(item) = self.queue[read].take() {
                    item.loaded_queue_slot.set(write as u32);
                    self.queue[write] = Some(item);
                    write += 1;
                }
            }
            self.queue.truncate(write);
            self.live = write;
        }
    }

    fn is_empty(&self) -> bool {
        self.live == 0
    }

    /// The queued controls in their order, the queue left empty.
    fn take(&mut self) -> Vec<Ref<Control>> {
        let mut taken = Vec::with_capacity(self.live);
        for item in self.queue.drain(..) {
            if let Some(control) = item {
                control.loaded_queue_slot.set(NOT_QUEUED);
                taken.push(control);
            }
        }
        self.live = 0;
        if self.queue.capacity() > 4096 || self.processing_queue.capacity() > 4096 {
            ferroui_base::utilities::rest_after_burst(std::cell::Cell::from_mut(&mut self.resting), || {
                || {
                    let _ = LOADED.try_with(|loaded| {
                        if let Ok(mut loaded) = loaded.try_borrow_mut() {
                            if loaded.queue.is_empty() {
                                loaded.queue.shrink_to_fit();
                            }
                            if loaded.processing_queue.is_empty() {
                                loaded.processing_queue.shrink_to_fit();
                            }
                        }
                    });
                    true
                }
            });
        }
        taken
    }
}

ferroui_base::ferro_thread_local! {
    static LOADED: RefCell<LoadedQueues> = RefCell::new(LoadedQueues::default());
    /// How the context menu of a control is opened at the control: what the context menu class
    /// states when it is initialised ([`Control::set_context_menu_opener`]).
    static CONTEXT_MENU_OPENER: Cell<Option<fn(&Ref<Control>)>> = const { Cell::new(None) };
}

/// Base class for controls.
///
/// The control class extends [`InputElement`] and adds the following
/// features:
///
/// - A `Tag` property to allow user-defined data to be attached to the
///   control.
#[repr(C)]
pub struct Control {
    base: InputElement,
    load_state: Cell<LoadState>,
    /// Intrusive index into `LOADED.queue` (`NOT_QUEUED` when not queued). Fits in the
    /// alignment padding between `load_state` and `rare` (0 net bytes added to `Control`).
    loaded_queue_slot: Cell<u32>,
    /// What few controls have (`RareState`), made with the first of it.
    // Not upstream (docs/porting/desktop-performance.md, section 9.68): the four fields were 120
    // bytes of every control, and an element is kept in the block its size falls into.
    rare: RareCell<RareState>,
}

/// The state of a control that few controls have: the focus adorner of one that has the keyboard
/// focus, the handlers of one with a context menu or a context flyout, the automation peer of
/// one that was asked for it, and the data templates of one that has its own (section 9.107).
#[derive(Default)]
struct RareState {
    focus_adorner: RefCell<Option<Ref<Control>>>,
    context_flyout_handlers: Cell<Option<(RoutedEventHandlerToken, RoutedEventHandlerToken)>>,
    context_menu_handlers: Cell<Option<ContextMenuHandlers>>,
    automation_peer: RefCell<Option<Ref<AutomationPeer>>>,
    data_templates: OnceCell<DataTemplates>,
}

/// The handlers the context menu support attaches to a control: the context
/// requested and context canceled handlers and the subscriptions to the
/// attachment to and the detachment from the visual tree.
pub(crate) type ContextMenuHandlers =
    (RoutedEventHandlerToken, RoutedEventHandlerToken, Rc<dyn IDisposable>, Rc<dyn IDisposable>);

impl Control {
    #[doc(hidden)]
    pub const __KIND: u16 = ferroui_base::type_kinds::CONTROL;
}

ferro_class! {
    Control: InputElement, virtuals ControlImpl: InputElementImpl {
        /// Returns a new, type-specific automation peer implementation for
        /// the control.
        fn on_create_automation_peer(this) -> Ref<AutomationPeer>;
        cold {
            /// Gets the element that receives the focus adorner.
            fn get_template_focus_target(this) -> Option<Ref<Control>>;
            /// Raises the `Loaded` event.
            fn on_loaded(this, e: &RoutedEventArgs);
            /// Raises the `Unloaded` event.
            fn on_unloaded(this, e: &RoutedEventArgs);
            /// Raises the `SizeChanged` event.
            fn on_size_changed(this, e: &SizeChangedEventArgs);
            /// The flyout a context request on the control shows (`for_request`), or
            /// that its keys and cancellation dismiss: `ContextFlyout` by default. A
            /// control whose context flyout belongs to another element (a linked text
            /// container) resolves it here, and may show none for a request. An
            /// addition (`docs/porting/DEVIATIONS.md`, Popup).
            fn effective_context_flyout(this, for_request: bool) -> Option<Ref<FlyoutBase>>;
            /// A counter the control advances when it raises a newer context request
            /// of its own while an older one is being handled; `None` by default. The
            /// context menu and flyout drop the older request when it changed. An
            /// addition (`docs/porting/DEVIATIONS.md`, Popup).
            fn context_request_generation(this) -> Option<u64>;
        }
    }
}
ferroui_base::ferro_class_info!(Control { new: Control::new });

ferro_impl_classes!(Control: StyledElementImpl, LayoutableImpl, InteractiveImpl);

ferroui_base::ferro_overrides! { impl FerroObjectImpl for Control {
    // The handler leaves where the property is not one it named (`reacts_to`).
    inherited_reactions: ferroui_base::InheritedReactions::to(|property| {
        let reacts = property.has_change_handler(PropertyChangeHandler::Control);
        // The one it named is that of the bounds, which concern a control only where its size is heard.
        #[cfg(feature = "language-binding")]
        if reacts {
            return ferroui_base::InheritedReaction::While(|object, _| {
                // SAFETY: the question of the class is only asked for its objects
                // (`InheritedReaction::While`), which have a `Control` at offset zero.
                unsafe { ferroui_base::cast_this::<FerroObject, Control>(object) }.hears_new_size()
            });
        }
        reacts.into()
    })
    .for_every_property();

    #[optimize(speed)]
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        const HANDLER: PropertyChangeHandler = PropertyChangeHandler::Control;
        // Most changes are for none of the handlers from `StyledElement` to this one.
        if !change.reaches_up_to(HANDLER) {
            return;
        }
        Self::parent_on_property_changed(this, change);

        if change.reaches(HANDLER) && change.is_for(HANDLER, Visual::bounds_property().as_property()) {
            let (old_value, new_value) = change.get_old_and_new_value::<Rect>();

            // Bounds is a rect with a position as well as a height and width.
            // This means it is possible for the rect to change position but
            // not size. Therefore, we want to explicitly check only the size
            // and raise an event only when that size has changed.
            if new_value.size() != old_value.size() {
                if this.hears_new_size() {
                    this.raise_size_changed(old_value.size(), new_value.size());
                }
            }
        }
    }

    fn update_data_validation(
        this: &Self,
        property: &'static ferroui_base::FerroProperty,
        state: ferroui_base::data::BindingValueType,
        error: Option<&ferroui_base::data::BindingError>,
    ) {
        crate::DataValidationErrors::set_error(this, error);
        Self::parent_update_data_validation(this, property, state, error);
    }
} }

#[ferroui_base::ferro_override]
impl VisualImpl for Control {
    /// `render` is the one of the base class, and so is what a new size does to it: a class
    /// that draws nothing is not drawn again when it is resized (section 9.89).
    fn resize_changes_drawing(this: &Self, old: ferroui_base::Size, new: ferroui_base::Size) -> bool {
        Self::parent_resize_changes_drawing(this, old, new)
    }

    #[optimize(speed)]
    fn on_attached_to_visual_tree_core(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree_core(this, e);

        this.initialize_if_needed();

        this.schedule_on_loaded_core();
    }

    #[optimize(speed)]
    fn on_detached_from_visual_tree_core(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_detached_from_visual_tree_core(this, e);

        this.on_unloaded_core();
    }

    fn ensure_initialized_for_visual_brush(this: &Self) {
        this.ensure_initialized();
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for Control {
    fn on_got_focus(this: &Self, e: &FocusChangedEventArgs) {
        Self::parent_on_got_focus(this, e);

        if this.is_focused()
            && (e.navigation_method == NavigationMethod::Tab || e.navigation_method == NavigationMethod::Directional)
        {
            if let Some(adorner_layer) = AdornerLayer::get_adorner_layer(this) {
                if this.focus_adorner_element().is_none() {
                    let template = if this.is_set(Self::focus_adorner_property().as_property()) {
                        this.get_value(Self::focus_adorner_property())
                    } else {
                        adorner_layer.default_focus_adorner()
                    };

                    if let Some(focus_adorner) = template.and_then(|template| template.build_typed()) {
                        *this.rare().focus_adorner.borrow_mut() = Some(focus_adorner);
                    }
                }

                let focus_adorner = this.focus_adorner_element();
                if let (Some(focus_adorner), Some(target)) = (focus_adorner, this.get_template_focus_target()) {
                    AdornerLayer::set_adorned_element(&focus_adorner, target);
                    adorner_layer.children().add(focus_adorner);
                }
            }
        }

        // Reveal focus (winui-materials.md): a glow around the focus visual.
        if this.is_focused() {
            let target = if this.focus_adorner_element().is_some() { this.get_template_focus_target() } else { None };
            crate::media::on_control_got_focus(
                target.as_ref().map(|target| {
                    let visual: &ferroui_base::Visual = target;
                    visual
                }),
                e,
            );
        }
    }

    fn on_lost_focus(this: &Self, e: &FocusChangedEventArgs) {
        Self::parent_on_lost_focus(this, e);

        crate::media::on_control_lost_focus(this);

        if let Some(focus_adorner) = this.focus_adorner_element() {
            if let Some(adorner_layer) = focus_adorner.parent().and_then(|parent| parent.cast::<Panel>()) {
                adorner_layer.children().remove(focus_adorner);
                if let Some(rare) = this.rare.get() {
                    *rare.focus_adorner.borrow_mut() = None;
                }
            }
        }
    }

    fn on_pointer_pressed(this: &Self, e: &ferroui_base::input::PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);

        if this.is_focused() && !this.classes().contains(":focus-visible") {
            if let Some(focus_adorner) = this.focus_adorner_element() {
                if let Some(adorner_layer) = focus_adorner.parent().and_then(|parent| parent.cast::<Panel>()) {
                    adorner_layer.children().remove(focus_adorner);
                    if let Some(rare) = this.rare.get() {
                        *rare.focus_adorner.borrow_mut() = None;
                    }
                }
            }
        }
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        Self::parent_on_pointer_released(this, e);

        if e.is_source(this) && !e.handled() && e.initial_press_mouse_button() == MouseButton::Right {
            let args = ContextRequestedEventArgs::from_pointer_event_args(e);
            this.raise_event(&args);
            e.set_handled(args.handled());
        }
    }

    fn on_key_up(this: &Self, e: &KeyEventArgs) {
        Self::parent_on_key_up(this, e);

        if e.is_source(this) && !e.handled() {
            let Some(settings) = this.get_platform_settings() else { return };
            let configuration = settings.hotkey_configuration();
            let keymap = &configuration.open_context_menu;

            let matches = keymap.iter().any(|key| key.matches(Some(e)));

            if matches {
                let args = ContextRequestedEventArgs::new();
                this.raise_event(&args);
                e.set_handled(args.handled());
            }
        }
    }
}

#[ferroui_base::ferro_override]
impl ControlImpl for Control {
    fn get_template_focus_target(this: &Self) -> Option<Ref<Control>> {
        Some(this.to_ref())
    }

    fn on_loaded(this: &Self, e: &RoutedEventArgs) {
        this.raise_event(e);
    }

    fn on_unloaded(this: &Self, e: &RoutedEventArgs) {
        this.raise_event(e);
    }

    fn on_create_automation_peer(this: &Self) -> Ref<AutomationPeer> {
        NoneAutomationPeer::new(this).upcast()
    }

    fn on_size_changed(this: &Self, e: &SizeChangedEventArgs) {
        this.raise_event(e);
    }

    fn effective_context_flyout(this: &Self, _for_request: bool) -> Option<Ref<FlyoutBase>> {
        this.context_flyout()
    }

    fn context_request_generation(_this: &Self) -> Option<u64> {
        None
    }
}

ferroui_base::ferro_properties! { impl Control {
    ferro_property!(
        /// Defines the `FocusAdorner` property.
        pub fn focus_adorner_property() -> StyledProperty<Option<Rc<dyn ITemplateOf<Option<Ref<Control>>>>>> {
            FerroProperty::register::<Control, _>("FocusAdorner", None)
        }
    );

    ferro_property!(
        /// Defines the `Tag` property.
        pub fn tag_property() -> StyledProperty<Option<BoxedValue>> {
            FerroProperty::register::<Control, _>("Tag", None)
        }
    );

    ferro_property!(
        /// Defines the `ContextMenu` property.
        pub fn context_menu_property() -> StyledProperty<Option<Ref<ContextMenu>>> {
            FerroProperty::register::<Control, _>("ContextMenu", None)
        }
    );

    ferro_property!(
        /// Defines the `ContextFlyout` property.
        pub fn context_flyout_property() -> StyledProperty<Option<Ref<FlyoutBase>>> {
            FerroProperty::register::<Control, _>("ContextFlyout", None)
        }
    );
} }

impl Control {
    fn static_constructor() {
        PropertyChangeHandler::Control.reacts_to(&[Visual::bounds_property().as_property()]);
    }

    /// Raises `SizeChanged` where somebody hears it ([`hears_new_size`](Self::hears_new_size)).
    #[inline(never)]
    fn raise_size_changed(&self, previous: Size, new: Size) {
        let size_changed_event_args = SizeChangedEventArgs::new(Self::size_changed_event(), self.to_ref(), previous, new);
        self.on_size_changed(&size_changed_event_args);
    }

    /// Whether anybody is told of a new size of the control: its class, or a listener of the event.
    fn hears_new_size(&self) -> bool {
        let event = Self::size_changed_event();
        let overridden = (FerroObject::vtable_of::<Control>(self).cold.on_size_changed as usize) != (Control::vtable().cold.on_size_changed as usize);
        // No other object hears an event of the direct strategy.
        overridden || event.has_raised_subscriptions() || self.has_handler_for(event)
    }

    ferro_routed_event!(
        /// Event raised when an element wishes to be scrolled into view.
        pub fn request_bring_into_view_event() -> RoutedEvent<RequestBringIntoViewEventArgs> {
            RoutedEvent::register::<Control, _>("RequestBringIntoView", RoutingStrategies::BUBBLE)
        }
    );

    ferro_routed_event!(
        /// Defines the `Loaded` event.
        pub fn loaded_event() -> RoutedEvent<RoutedEventArgs> {
            RoutedEvent::register::<Control, _>("Loaded", RoutingStrategies::DIRECT)
        }
    );

    ferro_routed_event!(
        /// Defines the `Unloaded` event.
        pub fn unloaded_event() -> RoutedEvent<RoutedEventArgs> {
            RoutedEvent::register::<Control, _>("Unloaded", RoutingStrategies::DIRECT)
        }
    );

    ferro_routed_event!(
        /// Defines the `SizeChanged` event.
        pub fn size_changed_event() -> RoutedEvent<SizeChangedEventArgs> {
            RoutedEvent::register::<Control, _>("SizeChanged", RoutingStrategies::DIRECT)
        }
    );

    ferroui_base::ferro_construct!(Control {
        base: InputElement::construct(),
        load_state: Cell::new(LoadState::Unloaded),
        loaded_queue_slot: Cell::new(NOT_QUEUED),
        rare: RareCell::new(),
    });

    #[optimize(speed)]
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The state few controls have, made when the first of it is set.
    fn rare(&self) -> &RareState {
        self.rare.get_or_init(Default::default)
    }

    /// Whether the control keeps the state few controls have.
    #[cfg(test)]
    pub(crate) fn has_rare_state(&self) -> bool {
        self.rare.get().is_some()
    }

    /// The focus adorner the control built for itself when it got the keyboard focus.
    fn focus_adorner_element(&self) -> Option<Ref<Control>> {
        self.rare.get().and_then(|rare| rare.focus_adorner.borrow().clone())
    }

    /// Gets the automation peer of the control, if it has been created.
    pub(crate) fn get_automation_peer(&self) -> Option<Ref<AutomationPeer>> {
        self.verify_access();
        self.rare.get().and_then(|rare| rare.automation_peer.borrow().clone())
    }

    /// Gets the automation peer of the control, creating it with
    /// `on_create_automation_peer` if it does not exist yet.
    pub(crate) fn get_or_create_automation_peer(&self) -> Ref<AutomationPeer> {
        self.verify_access();

        if let Some(peer) = self.rare.get().and_then(|rare| rare.automation_peer.borrow().clone()) {
            return peer;
        }

        let peer = self.on_create_automation_peer();
        *self.rare().automation_peer.borrow_mut() = Some(peer.clone());
        peer
    }

    /// The control's focus adorner.
    pub fn focus_adorner(&self) -> Option<Rc<dyn ITemplateOf<Option<Ref<Control>>>>> {
        self.get_value(Self::focus_adorner_property())
    }

    pub fn set_focus_adorner(&self, value: Option<Rc<dyn ITemplateOf<Option<Ref<Control>>>>>) {
        self.set_value(Self::focus_adorner_property(), value)
    }

    /// The data templates for the control.
    ///
    /// Each control may define data templates which are applied to the
    /// control itself and its children.
    pub fn data_templates(&self) -> DataTemplates {
        self.rare().data_templates.get_or_init(DataTemplates::new).clone()
    }

    /// Whether the data templates collection has been created.
    pub fn is_data_templates_initialized(&self) -> bool {
        self.rare.get().is_some_and(|rare| rare.data_templates.get().is_some())
    }

    /// A context menu to the control.
    pub fn context_menu(&self) -> Option<Ref<ContextMenu>> {
        self.get_value(Self::context_menu_property())
    }

    pub fn set_context_menu(&self, value: impl Into<Nullable<ContextMenu>>) {
        self.set_value(Self::context_menu_property(), value.into().0)
    }

    /// States how the context menu of a control is opened at the control. The context menu
    /// class does when it is initialised, which is before a control can have a context menu.
    pub(crate) fn set_context_menu_opener(open: fn(&Ref<Control>)) {
        CONTEXT_MENU_OPENER.set(Some(open));
    }

    /// Opens the context menu of the control at the control and returns whether the control
    /// has one. The call goes through what the context menu class stated
    /// ([`set_context_menu_opener`](Self::set_context_menu_opener)) and names nothing of the
    /// class, so that what asks for a context menu on behalf of every control (the automation
    /// peer of a control) does not keep the menu classes in an application without a menu.
    pub(crate) fn open_context_menu(&self) -> bool {
        if self.context_menu().is_none() {
            return false;
        }
        match CONTEXT_MENU_OPENER.get() {
            Some(open) => {
                open(&self.to_ref());
                true
            }
            None => false,
        }
    }

    /// Takes the handlers the context menu support attached to this control.
    pub(crate) fn take_context_menu_handlers(&self) -> Option<ContextMenuHandlers> {
        self.rare.get().and_then(|rare| rare.context_menu_handlers.take())
    }

    /// Keeps the handlers the context menu support attached to this control.
    pub(crate) fn set_context_menu_handlers(&self, handlers: ContextMenuHandlers) {
        self.rare().context_menu_handlers.set(Some(handlers));
    }

    /// A context flyout to the control.
    pub fn context_flyout(&self) -> Option<Ref<FlyoutBase>> {
        self.get_value(Self::context_flyout_property())
    }

    pub fn set_context_flyout(&self, value: impl Into<Nullable<FlyoutBase>>) {
        self.set_value(Self::context_flyout_property(), value.into().0)
    }

    /// Takes the handlers the context flyout support attached to this control
    /// for its context requested and context canceled events.
    pub(crate) fn take_context_flyout_handlers(&self) -> Option<(RoutedEventHandlerToken, RoutedEventHandlerToken)> {
        self.rare.get().and_then(|rare| rare.context_flyout_handlers.take())
    }

    /// Keeps the handlers the context flyout support attached to this control.
    pub(crate) fn set_context_flyout_handlers(&self, handlers: (RoutedEventHandlerToken, RoutedEventHandlerToken)) {
        self.rare().context_flyout_handlers.set(Some(handlers));
    }

    /// Whether the control is fully constructed in the visual tree and both
    /// layout and render are complete.
    ///
    /// This is set to true while raising the `Loaded` event.
    pub fn is_loaded(&self) -> bool {
        self.load_state.get() == LoadState::Loaded
    }

    /// A user-defined object attached to the control.
    pub fn tag(&self) -> Option<BoxedValue> {
        self.get_value(Self::tag_property())
    }

    pub fn set_tag(&self, value: Option<BoxedValue>) {
        self.set_value(Self::tag_property(), value)
    }

    /// Occurs when the control has been fully constructed in the visual tree
    /// and both layout and render are complete.
    ///
    /// This event is guaranteed to occur after the control template is
    /// applied and references to objects created after the template is
    /// applied are available. This makes it different from
    /// `on_attached_to_visual_tree` which doesn't have these references. This
    /// event occurs at the latest possible time in the control creation
    /// life-cycle.
    pub fn loaded(&self, handler: impl Fn(&Interactive, &RoutedEventArgs) + 'static) -> RoutedEventHandlerToken {
        self.add_handler(Self::loaded_event(), handler)
    }

    /// Occurs when the control is removed from the visual tree.
    ///
    /// This is API symmetrical with `loaded` and exists for compatibility
    /// with other XAML frameworks; however, it behaves the same as
    /// `on_detached_from_visual_tree`.
    pub fn unloaded(&self, handler: impl Fn(&Interactive, &RoutedEventArgs) + 'static) -> RoutedEventHandlerToken {
        self.add_handler(Self::unloaded_event(), handler)
    }

    /// Occurs when the bounds (actual size) of the control have changed.
    pub fn size_changed(
        &self,
        handler: impl Fn(&Interactive, &SizeChangedEventArgs) + 'static,
    ) -> RoutedEventHandlerToken {
        self.add_handler(Self::size_changed_event(), handler)
    }

    /// The boxing convention for a control held in an untyped value (a
    /// `Content`, a `Tag`, an item): the value holds a `Ref<Control>`.
    pub fn boxed(control: impl IntoRef<Control>) -> BoxedValue {
        Rc::new(control.into_ref())
    }

    /// The control held by an untyped value, if it holds one (`value as
    /// Control` upstream). See [`boxed`](Self::boxed).
    ///
    /// The value is a control whatever handle it holds it by: the
    /// `Ref<Control>` of the boxing convention, the handle of another class
    /// of the object model (a `Ref<Border>`, a `Ref<FerroObject>`), or an
    /// interface handle that holds an object
    /// ([`ValueTypes::register_interface_object`]); a value that a binding
    /// passes on keeps the static type of its source.
    pub fn from_boxed(value: &BoxedValue) -> Option<Ref<Control>> {
        let value: &dyn AnyValue = &**value;
        if let Some(control) = value.downcast_ref::<Ref<Control>>() {
            return Some(control.clone());
        }
        ValueTypes::as_object(value)?.cast::<Control>()
    }

    /// The logical element held by an untyped value, if it holds one
    /// (`value as ILogical` upstream): an element held by any handle, as
    /// [`from_boxed`](Self::from_boxed) takes it.
    pub fn logical_from_boxed(value: &BoxedValue) -> Option<Ref<StyledElement>> {
        let value: &dyn AnyValue = &**value;
        if let Some(control) = value.downcast_ref::<Ref<Control>>() {
            return Some(control.clone().upcast());
        }
        if let Some(element) = value.downcast_ref::<Ref<StyledElement>>() {
            return Some(element.clone());
        }
        ValueTypes::as_object(value)?.cast::<StyledElement>()
    }

    /// Ensures that the control is initialized and laid out when it is used
    /// as the source of a visual brush while not attached to a visual root.
    pub fn ensure_initialized(&self) {
        if self.visual_root().is_none() {
            if !self.is_initialized() {
                for i in self.get_self_and_visual_descendants() {
                    if let Some(c) = i.downcast_ref::<Control>() {
                        if !c.is_initialized() {
                            c.begin_init();
                            c.end_init();
                        }
                    }
                }
            }

            if !self.is_arrange_valid() {
                self.measure(Size::INFINITY);
                self.arrange(Rect::from_size(self.desired_size()));
            }
        }
    }

    fn loaded_processing_action() {
        // Copy the loaded queue for processing. Two collections are used so
        // that while one is being processed the other accepts adding new
        // controls to process next: new controls can be added within the
        // Loaded callback/event itself.
        LOADED.with(|loaded| {
            let mut loaded = loaded.borrow_mut();
            let queue = loaded.take();
            loaded.processing_queue.extend(queue);
        });

        // A panic from `on_loaded_core` (a Loaded handler or override)
        // propagates to the dispatcher as usual, but the processing machinery
        // must recover: controls left unprocessed are requeued and a new
        // dispatcher job is posted for them, so a single faulty handler
        // cannot stop Loaded from ever being raised again.
        struct Finally;

        impl Drop for Finally {
            fn drop(&mut self) {
                let restart = LOADED.with(|loaded| {
                    let mut loaded = loaded.borrow_mut();
                    let remaining = std::mem::take(&mut loaded.processing_queue);
                    for control in remaining {
                        loaded.add(control);
                    }
                    loaded.is_loaded_processing = false;

                    // Restart if any controls were added to the queue while
                    // processing.
                    if !loaded.is_empty() {
                        loaded.is_loaded_processing = true;
                        true
                    } else {
                        false
                    }
                });

                if restart {
                    Dispatcher::ui_thread().post_local(Control::loaded_processing_action, DispatcherPriority::LOADED);
                }
            }
        }

        let _finally = Finally;

        loop {
            let next = LOADED.with(|loaded| loaded.borrow_mut().processing_queue.pop_front());
            match next {
                Some(control) => control.on_loaded_core(),
                None => break,
            }
        }
    }

    /// Schedules `on_loaded_core` to be called for this control. For
    /// performance, it will be queued with other controls.
    pub(crate) fn schedule_on_loaded_core(&self) {
        if self.load_state.get() == LoadState::Unloaded {
            let post = LOADED.with(|loaded| {
                let mut loaded = loaded.borrow_mut();
                let is_added = loaded.add(self.to_ref());
                if is_added && !loaded.is_loaded_processing {
                    loaded.is_loaded_processing = true;
                    true
                } else {
                    false
                }
            });
            self.load_state.set(LoadState::LoadPending);

            if post {
                Dispatcher::ui_thread().post_local(Self::loaded_processing_action, DispatcherPriority::LOADED);
            }
        }
    }

    /// Invoked as the first step of marking the control as loaded and
    /// raising the `Loaded` event.
    pub(crate) fn on_loaded_core(&self) {
        if self.load_state.get() == LoadState::LoadPending && self.is_attached_to_logical_tree() {
            self.load_state.set(LoadState::Loaded);

            let event = Self::loaded_event();
            let overridden = (FerroObject::vtable_of::<Control>(self).cold.on_loaded as usize)
                != (Control::vtable().cold.on_loaded as usize);
            if overridden || event.has_raised_subscriptions() || self.has_handler_for(event) {
                self.on_loaded(&RoutedEventArgs::with_event_and_source(event, self.to_ref()));
            }
        } else if self.load_state.get() == LoadState::LoadPending {
            // We somehow got here while being detached?
            self.load_state.set(LoadState::Unloaded);
        }
    }

    /// Invoked as the first step of marking the control as unloaded and
    /// raising the `Unloaded` event.
    pub(crate) fn on_unloaded_core(&self) {
        match self.load_state.get() {
            LoadState::Loaded => {
                self.load_state.set(LoadState::Unloaded);

                let event = Self::unloaded_event();
                let overridden = (FerroObject::vtable_of::<Control>(self).cold.on_unloaded as usize)
                    != (Control::vtable().cold.on_unloaded as usize);
                if overridden || event.has_raised_subscriptions() || self.has_handler_for(event) {
                    self.on_unloaded(&RoutedEventArgs::with_event_and_source(event, self.to_ref()));
                }
            }
            LoadState::LoadPending => {
                self.load_state.set(LoadState::Unloaded);
                if self.loaded_queue_slot.get() != NOT_QUEUED {
                    LOADED.with(|loaded| loaded.borrow_mut().remove(&self.to_ref()));
                }
            }
            LoadState::Unloaded => {}
        }
    }

    /// Clears the queue of controls waiting for their `Loaded` event. Since
    /// tests reset the dispatcher instance, the callback might never arrive.
    #[doc(hidden)]
    pub fn reset_loaded_queue_for_unit_tests() {
        LOADED.with(|loaded| {
            let mut loaded = loaded.borrow_mut();
            for item in loaded.queue.drain(..) {
                if let Some(control) = item {
                    control.loaded_queue_slot.set(NOT_QUEUED);
                }
            }
            loaded.live = 0;
            loaded.processing_queue.clear();
            loaded.is_loaded_processing = false;
        });
    }
}

impl IDataTemplateHost for Control {
    fn data_templates(&self) -> DataTemplates {
        Control::data_templates(self)
    }

    fn is_data_templates_initialized(&self) -> bool {
        Control::is_data_templates_initialized(self)
    }
}

impl ISetterValue for Control {
    fn initialize(&self, setter: &Setter) {
        // A context menu implements the contract itself.
        if let Some(context_menu) = self.downcast_ref::<ContextMenu>() {
            return context_menu.initialize(setter);
        }

        if setter.property() == Some(Self::context_flyout_property().as_property()) {
            return; // Allow ContextFlyout to not need wrapping in a template
        }

        ferroui_base::refuse!(State, return, "Cannot use a control as a Setter value. Wrap the control in a <Template>.");
    }
}

#[cfg(test)]
mod loaded_queue_tests {
    use super::{Control, LoadedQueues};
    use ferroui_base::Ref;

    /// Desktop-performance.md section 9.18: removing keeps the order of the other controls,
    /// releases the removed one at once and, past many removals, compacts the queue.
    #[test]
    fn removing_keeps_the_order_and_releases_the_control() {
        let _scope = crate::test_support::test_scope();
        let controls: Vec<Ref<Control>> = (0..200).map(|_| Control::new()).collect();
        let mut queue = LoadedQueues::default();
        for control in &controls {
            assert!(queue.add(control.clone()));
        }
        assert!(!queue.add(controls[0].clone()), "a queued control is not queued twice");

        queue.remove(&controls[5]);
        // A removed control is released at once: nothing else holds this one.
        let released = Control::new();
        queue.add(released.clone());
        let weak = released.downgrade();
        queue.remove(&released);
        drop(released);
        assert!(weak.upgrade().is_none(), "the queue keeps no reference to a removed control");

        // Remove most of them: the queue compacts, and the order of the rest stays.
        for control in controls.iter().skip(10).take(150) {
            queue.remove(control);
        }
        assert!(queue.queue.len() < 200);
        queue.add(controls[5].clone());
        let taken = queue.take();
        let expected: Vec<Ref<Control>> = controls
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != 5 && !(10..160).contains(index))
            .map(|(_, control)| control.clone())
            .chain(std::iter::once(controls[5].clone()))
            .collect();
        assert_eq!(expected, taken);
        assert!(queue.is_empty());
    }
}
