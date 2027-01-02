use crate::animation::Animatable;
use crate::collections::{FerroList, NotifyCollectionChangedAction, NotifyCollectionChangedEventArgs, ResetBehavior};
use crate::controls::{
    shared_lookups,
    Classes, IPseudoClasses, IResourceHost, IResourceNode, ResourceDictionary, ResourceHostRef, ResourceKey,
    ResourceValue, ResourcesChangedEventArgs,
};
use crate::data::BindingPriority;
use crate::layout::Layoutable;
use crate::logical_tree::{IChildIndexProvider, LogicalTreeAttachmentEventArgs};
use crate::property_store::FrameType;
use crate::reactive::{Disposable, IDisposable, Subscription};
use crate::rendering::IPresentationSource;
#[cfg(feature = "language-binding")]
use crate::styling::surroundings;
use crate::styling::{
    engine,
    DuplicateSetterError, ContainerQuery, ControlTheme, IStyle, IStyleHost, IThemeVariantHost, Style, StyleBase, StyleHostRef,
    StyleInstance, Styles, ThemeVariant,
};
use crate::utilities::{HandlerList, OptionCell, RareCell};
use crate::InitializationError;
use crate::{
    ferro_class, ferro_property, instantiate, AnyValue, BoxedValue, DirectProperty, FerroObject, FerroObjectImpl,
    FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Nullable, PropertyChangeHandler, Ref,
    StyledProperty, StyledPropertyOptions, TypeInfo, WeakRef,
};
use std::cell::{Cell, OnceCell};
#[cfg(not(feature = "language-binding"))]
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

/// Extends an [`Animatable`] with the following features:
///
/// - An inherited `DataContext`.
/// - Implements the logical tree.
/// - A collection of class strings for custom styling.
/// - Implements styling: tracks the frames applied by styles and themes.
#[repr(C)]
pub struct StyledElement {
    base: Animatable,
    /// The name, in a box of one word (section 9.107): a boxed `str` was two words of every
    /// element, and most elements have no name.
    name: OptionCell<Box<String>>,
    classes: OnceCell<Classes>,
    // Not upstream (docs/porting/desktop-performance.md, section 9.67): the root, the parent and
    // the templated parent are read by upgrading and written whole, so they are cells without
    // a borrow flag.
    logical_root: OptionCell<WeakRef<StyledElement>>,
    logical_children: OnceCell<FerroList<Ref<StyledElement>>>,
    parent: OptionCell<WeakRef<StyledElement>>,
    templated_parent: OptionCell<WeakRef<FerroObject>>,
    /// The control theme found for the element whose `Theme` property is not set, once
    /// `implicit_theme_known` says it was looked up (`None` then: the lookup found none). Not
    /// upstream (section 9.107): a cell without a borrow flag and a flag beside the other small
    /// fields, where a `RefCell` of a three-state enum was 32 bytes.
    implicit_theme: OptionCell<Ref<ControlTheme>>,
    // Not upstream (docs/porting/desktop-performance.md, sections 9.67 and 9.107): what few
    // elements have (the events few have a handler for, a resource dictionary, styles), made
    // with the first of it. The two lists below it are subscribed to by every dynamic resource
    // and stay in the element.
    rare: RareCell<RareState>,
    resources_changed: HandlerList<dyn Fn(&ResourcesChangedEventArgs)>,
    actual_theme_variant_changed: HandlerList<dyn Fn()>,
    /// What is above the element that decides how it looks, which all elements with the same hosts above them share, and whether somebody at the element
    /// or below it may hear that resources changed ([`StyledElement::hear_resources`]).
    #[cfg(feature = "language-binding")]
    pub(crate) place: surroundings::Place,
    // The small fields, together (section 9.107): between the words they took 32 bytes.
    init_count: Cell<u32>,
    /// The hosts of styles at the element and above it, while it is in a tree (`engine::scope_of`); 0 where not known.
    #[cfg(not(feature = "language-binding"))]
    style_scope: Cell<u32>,
    last_resources_changed_event_args: Cell<ResourcesChangedEventArgs>,
    /// The number of the property whose update of the data context is running, and 1; 0 for none. A
    /// binding has the data context in a property of its own, beside the one of the framework.
    data_context_updating: Cell<u16>,
    styles_applied: Cell<bool>,
    theme_applied: Cell<bool>,
    templated_parent_theme_applied: Cell<bool>,
    implicit_theme_known: Cell<bool>,
    is_initialized: Cell<bool>,
    /// The element has the class [`EMPTY`], but no list of classes. With a binding it is in the word of the place.
    #[cfg(not(feature = "language-binding"))]
    is_empty_unlisted: Cell<bool>,
    /// The collections of logical children the element is in. Avoids a costly quadratic
    /// `contains` check when attaching to the logical tree and when a child is added.
    logical_collections: LogicalCollections,
    /// Somebody at the element or below it may hear that resources changed ([`StyledElement::hear_resources`]).
    #[cfg(not(feature = "language-binding"))]
    hears_resources: Cell<bool>,
    /// An element that is not detached together with this one, or not as one of its logical children, inherits from it or did: one that a presenter shows, or
    /// what a template made ([`Leaving`]).
    #[cfg(not(feature = "language-binding"))]
    others_inherit: Cell<bool>,
    _answers: crate::controls::shared_lookups::AnswersOfElement,
}

/// In how many collections of logical children an element is, and in the highest bit whether it has
/// been removed from one and not added to one since. A collection that went with its owner is
/// counted still, so what has no count is in none.
struct LogicalCollections(Cell<u8>);

impl LogicalCollections {
    const REMOVED: u8 = 1 << 7;
    /// As many or more: the count stays there for good.
    const MANY: u8 = Self::REMOVED - 1;

    fn count(&self) -> u8 {
        self.0.get() & Self::MANY
    }

    fn count_added(&self) {
        if self.count() < Self::MANY {
            self.0.set(self.0.get() + 1);
        }
    }

    fn set_added(&self) {
        self.0.set(self.count());
    }

    fn set_removed(&self) {
        let count = self.count();
        self.0.set(Self::REMOVED | if count < Self::MANY { count.saturating_sub(1) } else { count });
    }

    fn is_removed(&self) -> bool {
        self.0.get() & Self::REMOVED != 0
    }
}

/// What few styled elements have (`StyledElement::rare`): the events few elements have a
/// handler for, the resource dictionary and the styles of the element.
#[derive(Default)]
struct RareState {
    attached_to_logical_tree: HandlerList<dyn Fn(&LogicalTreeAttachmentEventArgs)>,
    detached_from_logical_tree: HandlerList<dyn Fn(&LogicalTreeAttachmentEventArgs)>,
    data_context_changed: HandlerList<dyn Fn()>,
    initialized: HandlerList<dyn Fn()>,
    resources: OptionCell<Ref<ResourceDictionary>>,
    styles: OnceCell<Ref<Styles>>,
    answers: shared_lookups::AnswersOfHost,
}

/// The class of an element without content or items. A control is empty when it is made, and most have their content before a style asks for a class, which is
/// when a list of them is made: until then it is only noted (docs/porting/desktop-performance.md, section 9.266).
const EMPTY: &str = ":empty";

impl StyledElement {
    #[doc(hidden)]
    pub const __KIND: u16 = crate::type_kinds::STYLED_ELEMENT;
}

ferro_class! {
    StyledElement: Animatable, virtuals StyledElementImpl: FerroObjectImpl {
        /// Called when the styled element is added to a rooted logical tree.
        fn on_attached_to_logical_tree(this, e: &LogicalTreeAttachmentEventArgs);
        /// Called when the styled element is removed from a rooted logical tree.
        fn on_detached_from_logical_tree(this, e: &LogicalTreeAttachmentEventArgs);
        /// The type by which the element is styled. Defaults to the element's
        /// own type; override to be styled as a base class.
        fn style_key_override(this) -> &'static TypeInfo;
        cold {
            /// Signals the beginning of a batch of initialization: styling is
            /// deferred until the matching `end_init`.
            fn begin_init(this);
            /// Signals the end of a batch of initialization: the element is
            /// styled (if it is attached to a rooted logical tree) and
            /// initialized. A style or control theme that cannot be applied (two
            /// setters for the same property) is an error, the counterpart of
            /// the invalid operation `EndInit` raises in the managed original;
            /// what follows the failure is skipped. This is the overridable
            /// member; [`end_init`](StyledElement::end_init) is the form that
            /// panics on the error.
            fn try_end_init(this) -> Result<(), InitializationError>;
            /// Called when the logical children collection changes.
            fn logical_children_collection_changed(this, e: &NotifyCollectionChangedEventArgs<'_, Ref<StyledElement>>);
            /// Called when the data context changes.
            fn on_data_context_changed(this);
            /// Whether [`on_data_context_changed`](Self::on_data_context_changed) has anything to do: an element inherits another data context without being told
            /// where it has not. A class that overrides that member is always told, unless it says so here as well.
            fn hears_data_context(this) -> bool,
                follows on_data_context_changed else StyledElement::may_hear_data_context;
            /// Called when the data context begins updating.
            fn on_data_context_begin_update(this);
            /// Called when the data context finishes updating.
            fn on_data_context_end_update(this);
            /// Called when the control finishes initialization.
            fn on_initialized(this);
            /// Called when the control theme changes.
            fn on_control_theme_changed(this);
            /// Called when the templated parent's control theme changes.
            fn on_templated_parent_control_theme_changed(this);
            /// Detaches all styles from the element (and optionally from its
            /// inheritance children) so that they are re-applied.
            fn invalidate_styles(this, recurse: bool);
            /// Whether the element is the root of a logical tree.
            fn is_logical_root(this) -> bool;
            /// The parent style host of the element: by default the inheritance
            /// parent, when it is a styled element. The root of a tree overrides
            /// this to return the host of the global styles.
            fn styling_parent(this) -> Option<StyleHostRef>;
            /// Notifies the children of the element that the resources visible to
            /// them have changed. The base method notifies the logical children.
            fn notify_child_resources_changed(this, e: ResourcesChangedEventArgs);
            /// Whether [`notify_child_resources_changed`](Self::notify_child_resources_changed) tells
            /// nobody but logical and visual children of the element, and does nothing else. Such an
            /// element is not told where nobody below it hears of it. A class that overrides that
            /// member is always told, unless it says so here as well.
            fn tells_only_children_of_resources(this) -> bool,
                follows notify_child_resources_changed else StyledElement::may_tell_others_of_resources;
            /// The child index provider implemented by the element, if any. Used
            /// to match the children of the element by their position.
            fn child_index_provider(this) -> Option<Rc<dyn IChildIndexProvider>>;
            /// Whether the element is a root of theme variant resolution: at a
            /// root the default theme variant resolves to the variant of the
            /// platform instead of being inherited.
            fn is_theme_variant_root(this) -> bool;
        }
    }
}
crate::ferro_class_info!(StyledElement {
    new: StyledElement::new,
    interfaces: [
        Rc<dyn crate::ISupportInitialize>,
        Rc<dyn crate::INamed>,
        crate::controls::ResourceHostRef,
        crate::styling::StyleHostRef,
    ],
});

crate::ferro_thread_local! {
    /// The place of the styles of an element among those who listen to it ([`StyledElement::place_styles_before`]).
    static STYLES_HEAR_RESOURCES: Rc<dyn Fn(&ResourcesChangedEventArgs)> = Rc::new(|_| {});
    static STYLES_HEAR_THEME: Rc<dyn Fn()> = Rc::new(|| {});
}

fn styles_hear_resources() -> Rc<dyn Fn(&ResourcesChangedEventArgs)> {
    STYLES_HEAR_RESOURCES.with(Rc::clone)
}

fn styles_hear_theme() -> Rc<dyn Fn()> {
    STYLES_HEAR_THEME.with(Rc::clone)
}

/// The token of the place that the styles have in a list.
fn place_in<F: ?Sized>(handlers: &HandlerList<F>, place: &Rc<F>) -> Option<u64> {
    handlers.snapshot().iter().find(|(_, handler)| Rc::ptr_eq(handler, place)).map(|(token, _)| *token)
}

/// Tells who listens to an element, and its styles at their place: behind all, where nobody began to listen after them.
#[inline(always)]
fn tell_with_styles<F: ?Sized>(handlers: &HandlerList<F>, place: fn() -> Rc<F>, tell_styles: impl Fn(), tell: impl Fn(&F)) {
    if handlers.is_empty() {
        return tell_styles();
    }
    tell_among(handlers, &place(), &tell_styles, &tell);
}

#[inline(never)]
fn tell_among<F: ?Sized>(handlers: &HandlerList<F>, place: &Rc<F>, tell_styles: &dyn Fn(), tell: &dyn Fn(&F)) {
    let mut are_told = false;
    // Who begins to listen while the others are told is not told of this change.
    for (_, handler) in handlers.snapshot().iter() {
        if Rc::ptr_eq(handler, place) {
            are_told = true;
            tell_styles();
        } else {
            tell(handler);
        }
    }
    if !are_told {
        tell_styles();
    }
}

crate::ferro_overrides! { impl FerroObjectImpl for StyledElement {
    // The handler leaves where the property is not one it named (`reacts_to`); the theme
    // variant it only passes on to the listeners of the element, and to the store where a
    // style gives it a resource.
    inherited_reactions: crate::InheritedReactions::to(|property| {
        if property == ThemeVariant::actual_theme_variant_property().as_property() {
            crate::InheritedReaction::While(|object, _| {
                // SAFETY: the question of the class is only asked for its objects
                // (`InheritedReaction::While`), which have a `StyledElement` at offset zero.
                let element = unsafe { crate::cast_this::<FerroObject, StyledElement>(object) };
                // One whose styles hear is marked ([`StyledElement::hear_resources`]).
                !element.actual_theme_variant_changed.is_empty() || element.hears_resources() && element.values().style_hears_resources()
            })
        } else {
            property.has_change_handler(PropertyChangeHandler::StyledElement).into()
        }
    })
    .for_every_property();

    fn constructed(this: &Self) {
        Self::parent_constructed(this);
        if this.is_logical_root() {
            this.logical_root.set(Some(this.to_ref().downgrade()));
            #[cfg(feature = "language-binding")]
            this.place.mark_root();
        }
    }

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        const HANDLER: PropertyChangeHandler = PropertyChangeHandler::StyledElement;
        // Before anybody hears of it.
        #[cfg(feature = "language-binding")]
        if change.reaches(HANDLER) && change.property() == ThemeVariant::actual_theme_variant_property().as_property() {
            crate::controls::element_answers_changed();
        }
        Self::parent_on_property_changed(this, change);

        if change.reaches(HANDLER) {
            this.styled_property_changed(change);
        }
    }
} }

#[crate::ferro_override]
impl StyledElementImpl for StyledElement {
    fn begin_init(this: &Self) {
        this.init_count.set(this.init_count.get() + 1);
    }

    fn try_end_init(this: &Self) -> Result<(), InitializationError> {
        let count = this.init_count.get();
        if count == 0 {
            crate::refuse!(State, return Ok(()), "BeginInit was not called.");
        }
        this.init_count.set(count - 1);
        if count == 1 && this.logical_root.is_some() {
            this.try_apply_styling()?;
            this.initialize_if_needed();
        }
        Ok(())
    }

    fn logical_children_collection_changed(this: &Self, e: &NotifyCollectionChangedEventArgs<'_, Ref<StyledElement>>) {
        match e.action {
            NotifyCollectionChangedAction::Add => this.set_logical_parent_of(e.new_items),
            NotifyCollectionChangedAction::Remove => this.clear_logical_parent_of(e.old_items),
            NotifyCollectionChangedAction::Replace => {
                this.clear_logical_parent_of(e.old_items);
                this.set_logical_parent_of(e.new_items);
            }
            NotifyCollectionChangedAction::Reset => {
                crate::refuse!(NotSupported, return, "Reset should not be signaled on LogicalChildren collection")
            }
            NotifyCollectionChangedAction::Move => {}
        }
    }

    fn on_attached_to_logical_tree(_this: &Self, _e: &LogicalTreeAttachmentEventArgs) {}

    fn on_detached_from_logical_tree(_this: &Self, _e: &LogicalTreeAttachmentEventArgs) {}

    fn on_data_context_changed(this: &Self) {
        if let Some(events) = this.rare.get().filter(|events| !events.data_context_changed.is_empty()) {
            for (_, handler) in events.data_context_changed.snapshot().iter() {
                handler();
            }
        }
    }

    fn hears_data_context(this: &Self) -> bool {
        this.rare.get().is_some_and(|events| !events.data_context_changed.is_empty())
    }

    fn on_data_context_begin_update(_this: &Self) {}

    fn on_data_context_end_update(_this: &Self) {}

    fn on_initialized(_this: &Self) {}

    fn style_key_override(this: &Self) -> &'static TypeInfo {
        this.get_type()
    }

    fn on_control_theme_changed(this: &Self) {
        this.take_styles_off(FrameType::Theme);
        this.theme_applied.set(false);
    }

    fn on_templated_parent_control_theme_changed(this: &Self) {
        this.take_styles_off(FrameType::TemplatedParentTheme);
        this.templated_parent_theme_applied.set(false);
    }

    fn invalidate_styles(this: &Self, recurse: bool) {
        this.take_styles_off(FrameType::Style);
        this.styles_applied.set(false);

        if recurse {
            for child in this.inheritance_children() {
                if let Some(child) = child.downcast_ref::<StyledElement>() {
                    child.invalidate_styles(recurse);
                }
            }
        }
    }

    fn is_logical_root(_this: &Self) -> bool {
        false
    }

    fn styling_parent(this: &Self) -> Option<StyleHostRef> {
        // The handle of the inheritance parent becomes the handle of the
        // host: the walks up the tree (styles, resources, the logical root)
        // ask for it at every step, and a second handle made and dropped
        // there is a count up and down per step.
        this.inheritance_parent().and_then(|p| p.downcast::<StyledElement>().ok()).map(StyleHostRef::Element)
    }

    fn is_theme_variant_root(_this: &Self) -> bool {
        false
    }

    fn notify_child_resources_changed(this: &Self, e: ResourcesChangedEventArgs) {
        if let Some(children) = this.logical_children.get() {
            if !children.is_empty() {
                for child in children.snapshot().iter() {
                    child.notify_resources_changed(e, true);
                }
            }
        }
    }

    fn tells_only_children_of_resources(_this: &Self) -> bool {
        true
    }

    fn child_index_provider(_this: &Self) -> Option<Rc<dyn IChildIndexProvider>> {
        None
    }
}

// The theme variant properties are declared with the theme variant type and
// owned by this class.
crate::ferro_properties! { impl StyledElement, also [
    crate::styling::ThemeVariant::actual_theme_variant_property,
    crate::styling::ThemeVariant::requested_theme_variant_property,
] {
    ferro_property!(
        /// Defines the `DataContext` property.
        pub fn data_context_property() -> StyledProperty<Option<BoxedValue>> {
            let property = FerroProperty::register_with::<StyledElement, _>(
                "DataContext",
                StyledPropertyOptions::new(None).inherits(true).notifying(Self::data_context_notifying),
            );
            let hears = |object: &FerroObject, _: &'static FerroProperty| {
                // SAFETY: the condition is only asked for objects of the class the handler is for
                // (`add_class_handler_where`), which have a `StyledElement` at offset zero.
                unsafe { crate::cast_this::<FerroObject, StyledElement>(object) }.hears_data_context()
            };
            property.changed().add_class_handler_where::<StyledElement>(hears, |x, _| x.on_data_context_changed()).detach();
            property
        }
    );

    ferro_property!(
        /// Defines the `Name` property.
        pub fn name_property() -> DirectProperty<StyledElement, Option<String>> {
            FerroProperty::register_direct::<StyledElement, _>("Name", |o| o.name(), Some(|o, v| o.set_name(v)), None)
        }
    );

    ferro_property!(
        /// Defines the `Parent` property.
        pub fn parent_property() -> DirectProperty<StyledElement, Option<Ref<StyledElement>>> {
            FerroProperty::register_direct::<StyledElement, _>("Parent", |o| o.parent(), None, None)
        }
    );

    ferro_property!(
        /// Defines the `TemplatedParent` property.
        pub fn templated_parent_property() -> DirectProperty<StyledElement, Option<Ref<FerroObject>>> {
            FerroProperty::register_direct::<StyledElement, _>(
                "TemplatedParent",
                |o| o.templated_parent(),
                None,
                None,
            )
        }
    );

    ferro_property!(
        /// Defines the `Theme` property.
        pub fn theme_property() -> StyledProperty<Option<Ref<ControlTheme>>> {
            FerroProperty::register::<StyledElement, _>("Theme", None)
        }
    );
} }

impl StyledElement {
    /// Where an element counts the beginnings of its initialization (`StoreLayout`).
    pub(crate) const INIT_COUNT: usize = std::mem::offset_of!(StyledElement, init_count);

    /// What the class does when one of the properties it named has changed ([`on_property_changed`](crate::FerroObjectImpl::on_property_changed)).
    #[inline(never)]
    fn styled_property_changed(&self, change: &FerroPropertyChangedEventArgs<'_>) {
        const HANDLER: PropertyChangeHandler = PropertyChangeHandler::StyledElement;
        if change.is_for(HANDLER, Self::theme_property().as_property()) {
            self.on_control_theme_changed();
        } else if change.is_for(HANDLER, ThemeVariant::actual_theme_variant_property().as_property()) {
            let of_styles = || self.values().style_resources_changed(self, None);
            tell_with_styles(&self.actual_theme_variant_changed, styles_hear_theme, of_styles, |handler| handler());
        }
    }

    fn static_constructor() {
        PropertyChangeHandler::StyledElement.reacts_to(&[
            Self::theme_property().as_property(),
            ThemeVariant::actual_theme_variant_property().as_property(),
        ]);
    }

    crate::ferro_construct!(StyledElement {
        base: Animatable::construct(),
        name: OptionCell::new(),
        classes: OnceCell::new(),
        logical_root: OptionCell::new(),
        logical_children: OnceCell::new(),
        parent: OptionCell::new(),
        templated_parent: OptionCell::new(),
        implicit_theme: OptionCell::new(),
        rare: RareCell::new(),
        resources_changed: HandlerList::new(),
        actual_theme_variant_changed: HandlerList::new(),
        init_count: Cell::new(0),
        #[cfg(feature = "language-binding")]
        place: surroundings::Place::new(),
        #[cfg(not(feature = "language-binding"))]
        style_scope: Cell::new(0),
        #[cfg(not(feature = "language-binding"))]
        others_inherit: Cell::new(false),
        last_resources_changed_event_args: Cell::new(ResourcesChangedEventArgs::default()),
        styles_applied: Cell::new(false),
        theme_applied: Cell::new(false),
        templated_parent_theme_applied: Cell::new(false),
        data_context_updating: Cell::new(0),
        implicit_theme_known: Cell::new(false),
        is_initialized: Cell::new(false),
        #[cfg(not(feature = "language-binding"))]
        is_empty_unlisted: Cell::new(false),
        logical_collections: LogicalCollections(Cell::new(0)),
        #[cfg(not(feature = "language-binding"))]
        hears_resources: Cell::new(false),
        _answers: crate::controls::shared_lookups::AnswersOfElement,
    });

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    // --- events -----------------------------------------------------------

    /// What few elements have, made with the first of it.
    fn rare(&self) -> &RareState {
        self.rare.get_or_init(Default::default)
    }

    /// Whether the element keeps what few elements have (an event handler of those events, a
    /// resource dictionary, styles).
    #[cfg(test)]
    pub(crate) fn has_rare_events(&self) -> bool {
        self.rare.get().is_some()
    }

    /// Raised when the styled element is attached to a rooted logical tree.
    pub fn attached_to_logical_tree(
        &self,
        handler: impl Fn(&LogicalTreeAttachmentEventArgs) + 'static,
    ) -> Subscription {
        let token = self.rare().attached_to_logical_tree.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.rare().attached_to_logical_tree.remove(token);
            }
        }))
    }

    /// Raised when the styled element is detached from a rooted logical tree.
    pub fn detached_from_logical_tree(
        &self,
        handler: impl Fn(&LogicalTreeAttachmentEventArgs) + 'static,
    ) -> Subscription {
        let token = self.rare().detached_from_logical_tree.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.rare().detached_from_logical_tree.remove(token);
            }
        }))
    }

    /// Occurs when the data context property changes.
    pub fn data_context_changed(&self, handler: impl Fn() + 'static) -> Subscription {
        let token = self.rare().data_context_changed.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.rare().data_context_changed.remove(token);
            }
        }))
    }

    /// Occurs when the styled element has finished initialization.
    pub fn initialized(&self, handler: impl Fn() + 'static) -> Subscription {
        let token = self.rare().initialized.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.rare().initialized.remove(token);
            }
        }))
    }

    /// Raised when the resources change on the element or an ancestor of the
    /// element.
    pub fn resources_changed(
        &self,
        handler: impl Fn(&ResourcesChangedEventArgs) + 'static,
    ) -> Subscription {
        Subscription::new(self.subscribe_resources_changed(Rc::new(handler)))
    }

    fn subscribe_resources_changed(&self, handler: Rc<dyn Fn(&ResourcesChangedEventArgs)>) -> Rc<dyn IDisposable> {
        let token = self.add_resources_changed_handler(handler);
        let weak = self.to_ref().downgrade();
        Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.resources_changed.remove(token);
            }
        })
    }

    /// Raised when the theme variant in effect for the element changes.
    pub fn actual_theme_variant_changed(&self, handler: impl Fn() + 'static) -> Subscription {
        Subscription::new(self.subscribe_actual_theme_variant_changed(Rc::new(handler)))
    }

    fn subscribe_actual_theme_variant_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        let token = self.add_actual_theme_variant_changed_handler(handler);
        let weak = self.to_ref().downgrade();
        Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.actual_theme_variant_changed.remove(token);
            }
        })
    }

    /// [`resources_changed`](Self::resources_changed) for a subscriber that keeps the element and removes its
    /// handler itself: the handler is added for a token, and no subscription is made for it. A dynamic resource
    /// follows its element this way; every started one would otherwise make a subscription, and a control has
    /// tens of them.
    #[doc(hidden)]
    pub fn add_resources_changed_handler(&self, handler: Rc<dyn Fn(&ResourcesChangedEventArgs)>) -> u64 {
        self.hear_resources();
        self.place_styles_before(&self.resources_changed, styles_hear_resources);
        self.resources_changed.add(handler)
    }

    /// Removes a handler added with [`add_resources_changed_handler`](Self::add_resources_changed_handler).
    #[doc(hidden)]
    pub fn remove_resources_changed_handler(&self, token: u64) -> bool {
        self.resources_changed.remove(token)
    }

    /// [`actual_theme_variant_changed`](Self::actual_theme_variant_changed) by token, as
    /// [`add_resources_changed_handler`](Self::add_resources_changed_handler).
    #[doc(hidden)]
    pub fn add_actual_theme_variant_changed_handler(&self, handler: Rc<dyn Fn()>) -> u64 {
        self.place_styles_before(&self.actual_theme_variant_changed, styles_hear_theme);
        self.actual_theme_variant_changed.add(handler)
    }

    /// Removes a handler added with
    /// [`add_actual_theme_variant_changed_handler`](Self::add_actual_theme_variant_changed_handler).
    #[doc(hidden)]
    pub fn remove_actual_theme_variant_changed_handler(&self, token: u64) -> bool {
        self.actual_theme_variant_changed.remove(token)
    }

    /// Somebody begins to listen to the element. Its styles look up their resources without a handler, and hear of a change behind all who listened before
    /// them, as the expressions of setters would. Where they look some up already, a handler that does nothing keeps their place before the new one.
    fn place_styles_before<F: ?Sized>(&self, handlers: &HandlerList<F>, place: fn() -> Rc<F>) {
        if self.values().naming_rules() != 0 && place_in(handlers, &place()).is_none() {
            handlers.add(place());
        }
    }

    /// The styles of the element look up their resources anew, behind all who listen by now.
    pub(crate) fn styles_begin_anew(&self) {
        if let Some(place) = place_in(&self.resources_changed, &styles_hear_resources()) {
            self.resources_changed.remove(place);
        }
        if let Some(place) = place_in(&self.actual_theme_variant_changed, &styles_hear_theme()) {
            self.actual_theme_variant_changed.remove(place);
        }
    }

    /// How many handlers follow the resources and the theme variant of the element, for the tests of what
    /// subscribes to them.
    #[doc(hidden)]
    pub fn resource_handler_counts(&self) -> (usize, usize) {
        let of_resources = usize::from(place_in(&self.resources_changed, &styles_hear_resources()).is_some());
        let of_theme = usize::from(place_in(&self.actual_theme_variant_changed, &styles_hear_theme()).is_some());
        (self.resources_changed.len() - of_resources, self.actual_theme_variant_changed.len() - of_theme)
    }

    // --- properties -------------------------------------------------------

    /// The name of the styled element.
    ///
    /// An element's name is used to uniquely identify it within its name
    /// scope. Once the element has been styled its name may not be changed.
    pub fn name(&self) -> Option<String> {
        self.name.with(|name| name.map(|name| String::clone(name)))
    }

    /// Whether the name of the styled element is `name`, without a copy of the name (the name
    /// selectors of styles test it for every element they are evaluated on).
    #[inline]
    pub fn has_name(&self, name: &str) -> bool {
        self.name.with(|own| own.is_some_and(|own| own.as_str() == name))
    }

    /// Calls `read` with the name, without a copy of it.
    #[inline]
    pub(crate) fn with_name<R>(&self, read: impl FnOnce(Option<&str>) -> R) -> R {
        self.name.with(|name| read(name.map(|name| name.as_str())))
    }

    pub fn set_name(&self, value: Option<String>) {
        if self.styles_applied.get() {
            crate::refuse!(State, return, "Cannot set Name : styled element already styled.");
        }
        self.name.set(value.map(Box::new));
    }

    /// The styled element's classes.
    ///
    /// The collection is returned by handle: clones refer to the same
    /// collection.
    pub fn classes(&self) -> Classes {
        self.classes_ref().clone()
    }

    /// The classes, if the element ever had one. One that is noted to be empty has none here: who asks for its classes, as rules do that name one, makes the list.
    #[inline]
    pub(crate) fn classes_if_created(&self) -> Option<&Classes> {
        self.classes.get()
    }

    /// Whether the element has a class that a list would have: it is noted to be empty.
    pub(crate) fn has_unlisted_class(&self) -> bool {
        #[cfg(feature = "language-binding")]
        return self.place.is_empty_unlisted();
        #[cfg(not(feature = "language-binding"))]
        self.is_empty_unlisted.get()
    }

    #[inline]
    fn note_empty(&self, is_empty: bool) {
        #[cfg(feature = "language-binding")]
        self.place.set_empty_unlisted(is_empty);
        #[cfg(not(feature = "language-binding"))]
        self.is_empty_unlisted.set(is_empty);
    }

    /// Makes the list of the classes, with the one that was noted.
    #[inline(never)]
    fn list_classes(&self) -> &Classes {
        let classes = self.classes.get_or_init(Classes::new);
        if self.has_unlisted_class() {
            self.note_empty(false);
            self.set_pseudo_class(EMPTY, true);
        }
        classes
    }

    #[inline]
    pub(crate) fn classes_ref(&self) -> &Classes {
        self.classes.get().unwrap_or_else(|| self.list_classes())
    }

    /// The pseudoclasses of the element, settable by the control itself.
    pub fn pseudo_classes(&self) -> &dyn IPseudoClasses {
        self.classes_ref()
    }

    /// Adds or removes a pseudoclass. Removing one from an element whose classes were never made
    /// makes nothing: an element without classes holds none to remove. An addition (FerroUI
    /// deviation, desktop-performance.md section 9.21): every input element removed its focus,
    /// pointer-over and disabled pseudoclasses when constructed, which made its collection of
    /// classes (three allocations) whether it would ever have a class or not. An element that is
    /// empty, as each control with content is when it is made, needs none for that either.
    #[inline(never)]
    pub fn set_pseudo_class(&self, name: &str, value: bool) {
        if self.classes.get().is_none() {
            if name == EMPTY {
                return self.note_empty(value);
            }
            if !value {
                return;
            }
        }
        self.pseudo_classes().set(name, value);
    }

    /// The control's data context.
    ///
    /// The data context is an inherited property that specifies the default
    /// object that will be used for data binding.
    pub fn data_context(&self) -> Option<BoxedValue> {
        self.get_value(Self::data_context_property())
    }

    pub fn set_data_context(&self, value: Option<BoxedValue>) {
        self.set_value(Self::data_context_property(), value)
    }

    /// Whether the element has finished initialization.
    ///
    /// For more information about when this happens, see the `initialized`
    /// event.
    pub fn is_initialized(&self) -> bool {
        self.is_initialized.get()
    }

    /// The styles for the styled element.
    ///
    /// Styles for the entire application are added to the application's
    /// styles collection.
    pub fn styles(&self) -> Ref<Styles> {
        let make = || {
            self.begins_to_answer();
            self.styling_parent_changed();
            Styles::with_owner(self.to_ref())
        };
        self.rare().styles.get_or_init(make).clone()
    }

    /// Whether the styles collection of the element has been created.
    pub fn is_styles_initialized(&self) -> bool {
        self.rare.get().is_some_and(|rare| rare.styles.get().is_some())
    }

    /// The type by which the element is styled.
    pub fn style_key(&self) -> &'static TypeInfo {
        self.style_key_override()
    }

    /// The styled element's resource dictionary.
    pub fn resources(&self) -> Ref<ResourceDictionary> {
        if let Some(resources) = self.resources_if_created() {
            return resources;
        }
        let resources = ResourceDictionary::with_owner(self.to_ref());
        self.begins_to_answer();
        self.styling_parent_changed();
        self.rare().resources.set(Some(resources.clone()));
        resources
    }

    /// The resource dictionary of the element if it has been created; unlike `resources`, this
    /// does not create one.
    pub fn resources_if_created(&self) -> Option<Ref<ResourceDictionary>> {
        self.rare.get().and_then(|rare| rare.resources.get())
    }

    pub fn set_resources(&self, value: Ref<ResourceDictionary>) {
        let this = ResourceHostRef::Element(self.to_ref());
        self.begins_to_answer();
        let old = self.rare().resources.take();
        self.styling_parent_changed();
        if let Some(old) = old {
            old.remove_owner(&this);
        }
        self.rare().resources.set(Some(value.clone()));
        self.styling_parent_changed();
        value.add_owner(&this);
    }

    /// The theme to be applied to the element.
    ///
    /// By default the theme is looked up as a resource keyed by the element's
    /// style key; setting this property takes precedence over that lookup.
    pub fn theme(&self) -> Option<Ref<ControlTheme>> {
        self.get_value(Self::theme_property())
    }

    pub fn set_theme(&self, value: impl Into<Nullable<ControlTheme>>) {
        self.set_value(Self::theme_property(), value.into().0)
    }

    /// The UI theme variant that is currently used by the element, which
    /// might be different than the requested theme variant. `None` until a
    /// theme variant has been established for the element or an ancestor.
    pub fn actual_theme_variant(&self) -> Option<ThemeVariant> {
        self.get_value(ThemeVariant::actual_theme_variant_property())
    }

    /// Whether the element or its styles have resources.
    pub fn has_resources(&self) -> bool {
        let Some(rare) = self.rare.get() else { return false };
        rare.resources.with(|r| r.is_some_and(|r| r.has_resources()))
            || rare.styles.get().is_some_and(|s| s.has_resources())
    }

    /// Returns `(contains_key, may_vary_by_theme)` for `key` in the element's local resources or styles.
    #[inline]
    pub(crate) fn resource_key_variance(&self, key: &ResourceKey) -> (bool, bool) {
        let Some(rare) = self.rare.get() else { return (false, false) };
        if let Some(resources) = rare.resources.get() {
            let (contains, varies) = resources.resource_key_variance(key);
            if varies {
                return (true, true);
            }
            if contains {
                return (true, false);
            }
        }
        rare.styles.get().map_or((false, false), |s| s.resource_key_variance(key))
    }

    pub(crate) fn try_get_resource_with_variance(
        &self,
        key: &ResourceKey,
        theme: Option<&ThemeVariant>,
    ) -> Option<(ResourceValue, bool)> {
        if !self.may_have_resources() {
            return None;
        }
        shared_lookups::find(self.address(), key, theme, || self.look_up_with_variance(key, theme))
    }

    fn address(&self) -> usize {
        std::ptr::from_ref(self) as usize
    }

    /// The element may have resources from now on: what one at its address answered before is no answer of it, and its own end with it.
    fn begins_to_answer(&self) {
        shared_lookups::begins(self.address());
        self.rare().answers.begin(self.address());
    }

    /// Whether the element has a dictionary or styles at all.
    #[doc(hidden)]
    #[inline]
    pub fn may_have_resources(&self) -> bool {
        self.rare.get().is_some_and(|rare| rare.resources.is_some() || rare.styles.get().is_some())
    }

    fn look_up_with_variance(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<(ResourceValue, bool)> {
        let rare = self.rare.get()?;
        let mut saw_theme_dicts = false;
        if let Some(resources) = rare.resources.get() {
            if let Some((value, inv)) = resources.try_get_resource_with_variance(key, theme) {
                return Some((value, inv));
            }
            saw_theme_dicts = resources.resource_key_variance(key).1;
        }
        match rare.styles.get() {
            Some(styles) => styles
                .try_get_resource_with_variance(key, theme)
                .map(|(value, inv)| (value, inv && !saw_theme_dicts)),
            None => None,
        }
    }

    /// Tries to find a resource within the element: in its resource
    /// dictionary, then in its styles.
    pub fn try_get_resource(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        self.try_get_resource_with_variance(key, theme).map(|(value, _)| value)
    }

    /// Tries to find a resource by searching up the logical tree and then
    /// the global styles.
    pub fn try_find_resource(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        let host: &dyn IResourceHost = self;
        host.try_find_resource(key, theme)
    }

    /// Finds a resource by searching up the logical tree and then the global
    /// styles. Returns the unset value marker if it is not found.
    pub fn find_resource(&self, key: &ResourceKey) -> ResourceValue {
        let host: &dyn IResourceHost = self;
        host.find_resource(key)
    }

    /// The styled element whose lookless template this element is part of.
    pub fn templated_parent(&self) -> Option<Ref<FerroObject>> {
        self.templated_parent.upgrade()
    }

    /// Sets the templated parent. Called by the template that creates the
    /// element.
    pub fn set_templated_parent(&self, value: impl Into<Nullable<FerroObject>>) {
        let value = value.into().0;
        let old = self.templated_parent();
        if old != value {
            self.templated_parent.set(value.as_ref().map(Ref::downgrade));
            self.values().templated_parent_changed(self);
            self.raise_direct_property_changed(Self::templated_parent_property(), &old, &value);
        }
    }

    /// The styled element's logical children.
    pub fn logical_children(&self) -> &FerroList<Ref<StyledElement>> {
        self.logical_children.get_or_init(|| {
            let list = FerroList::new();
            list.set_reset_behavior(ResetBehavior::Remove);
            let weak = self.to_ref().downgrade();
            list.add_collection_changed(Rc::new(move |e: &NotifyCollectionChangedEventArgs<'_, Ref<StyledElement>>| {
                if let Some(this) = weak.upgrade() {
                    this.logical_children_collection_changed(e);
                }
            }));
            list
        })
    }

    /// The number of logical children, without creating the collection.
    #[inline]
    pub fn logical_children_count(&self) -> usize {
        self.logical_children.get().map_or(0, FerroList::count)
    }

    /// Whether the element may be among the logical children of another. `false` is certain: it
    /// was never added to any, or was removed from all. `true` is not: a parent that is gone did
    /// not remove its children, so one that may be a child is searched among them.
    #[doc(hidden)]
    pub fn may_be_logical_child(&self) -> bool {
        self.logical_collections.count() > 0
    }

    /// A snapshot of the logical children, without creating the collection: `None` for an element
    /// that never had one.
    ///
    /// [`StyledElement::logical_children`] makes the collection of an element that has none, with
    /// the handler that keeps the logical tree, which is for the code that adds a child. Code that
    /// reads the children of every element it walks asks here: most elements of a tree are leaves,
    /// and a leaf that was only read keeps no collection (desktop-performance.md, section 9.63).
    #[inline]
    pub fn logical_children_snapshot(&self) -> Option<Rc<Vec<Ref<StyledElement>>>> {
        self.logical_children.get().map(FerroList::snapshot)
    }

    /// Whether the element is attached to a rooted logical tree.
    pub fn is_attached_to_logical_tree(&self) -> bool {
        self.logical_root.is_some()
    }

    /// Where an element has what is above and below it in the logical tree.
    #[cfg(feature = "language-binding")]
    pub(crate) const TREE_PLACES: crate::language_binding::TreePlaces = crate::language_binding::TreePlaces {
        parent: std::mem::offset_of!(StyledElement, parent) as u32,
        templated_parent: std::mem::offset_of!(StyledElement, templated_parent) as u32,
        logical_root: std::mem::offset_of!(StyledElement, logical_root) as u32,
        logical_children: std::mem::offset_of!(StyledElement, logical_children) as u32,
        is_initialized: std::mem::offset_of!(StyledElement, is_initialized) as u32,
        tree_marks: (std::mem::offset_of!(StyledElement, place) + surroundings::Place::MARKS) as u32,
        ..crate::language_binding::TreePlaces::OF_OBJECT
    };

    /// The styled element's logical parent.
    pub fn parent(&self) -> Option<Ref<StyledElement>> {
        self.parent.upgrade()
    }

    /// Whether another object is the logical parent of the element.
    #[cfg(feature = "language-binding")]
    #[inline]
    pub(crate) fn is_logical_parent(&self, parent: &FerroObject) -> bool {
        self.parent.with(|weak| weak.is_some_and(|weak| weak.points_at_base(parent)))
    }

    // --- initialization and styling ---------------------------------------

    /// Updates native style frames in one reevaluation scope.
    ///
    /// Reusable controls can replace a contributing theme without exposing an
    /// intermediate fallback value. Scopes nest, return the closure's result,
    /// and end during unwinding. Explicit local writes and coercion retain
    /// their usual immediate behavior; this is not a notification suspension.
    pub fn with_styling_update<T>(&self, update: impl FnOnce() -> T) -> T {
        self.values().begin_styling();
        let _end_styling = EndStyling(self);
        update()
    }

    /// Applies styling to the control if the control is initialized and
    /// styling is not already applied.
    ///
    /// The styling system will automatically apply styling when required, so
    /// this method need only be called by tests or in rare special cases.
    ///
    /// Returns true if styling is applied to the control, false if the
    /// control is still initializing.
    pub fn apply_styling(&self) -> bool {
        match self.try_apply_styling() {
            Ok(applied) => applied,
            Err(error) => crate::refuse!(State, return false, "{error}"),
        }
    }

    /// Whether nothing is left to apply: what a pass gives the element may be another theme, which the next pass applies.
    #[cfg(feature = "language-binding")]
    pub(crate) fn is_styling_applied(&self) -> bool {
        self.styles_applied.get() && self.theme_applied.get() && self.templated_parent_theme_applied.get()
    }

    /// As [`apply_styling`](Self::apply_styling), reporting a style or
    /// control theme that cannot be applied (two setters for the same
    /// property: the invalid operation of the managed original) instead of
    /// panicking. After an error the styling pass is ended and the element
    /// is not marked as styled, as when the managed original throws.
    pub fn try_apply_styling(&self) -> Result<bool, DuplicateSetterError> {
        if self.init_count.get() == 0
            && (!self.styles_applied.get()
                || !self.theme_applied.get()
                || !self.templated_parent_theme_applied.get())
        {
            if self.apply_known_styles(None) {
                return Ok(true);
            }
            let values = self.values();
            values.begin_styling();
            let _end_styling = EndStyling(self);
            self.apply_shared_styles(None);
            if !self.theme_applied.get() {
                self.apply_control_theme()?;
                self.theme_applied.set(true);
            }
            if !self.templated_parent_theme_applied.get() {
                self.apply_templated_parent_control_theme()?;
                self.templated_parent_theme_applied.set(true);
            }
            if !self.styles_applied.get() {
                self.apply_styles(&StyleHostRef::Element(self.to_ref()))?;
                self.styles_applied.set(true);
            }
        }
        Ok(self.styles_applied.get())
    }

    /// Signals the end of a batch of initialization
    /// ([`try_end_init`](Self::try_end_init)). A style or control theme that
    /// cannot be applied panics with the message of the error.
    pub fn end_init(&self) {
        if let Err(error) = self.try_end_init() {
            crate::refuse!(State, return, "{error}");
        }
    }

    /// Marks the element as initialized and raises the initialization
    /// notifications, if initialization is complete.
    pub fn initialize_if_needed(&self) {
        if self.init_count.get() == 0 && !self.is_initialized.get() {
            self.is_initialized.set(true);
            self.on_initialized();
            if let Some(events) = self.rare.get().filter(|events| !events.initialized.is_empty()) {
                for (_, handler) in events.initialized.snapshot().iter() {
                    handler();
                }
            }
        }
    }

    // --- logical tree -----------------------------------------------------

    /// Sets the element's logical parent.
    ///
    /// You should not usually need to call this method: it is called when an
    /// element is added to or removed from a logical children collection.
    #[inline]
    pub fn set_parent(&self, parent: impl Into<Nullable<StyledElement>>) {
        self.set_parent_core(parent.into().0, false);
    }

    // One body for every argument type of `set_parent`, compiled in this crate. A copy per argument
    // type, made in the crate that calls it, can lose the inlined thread-local access of
    // `ResourcesChangedEventArgs::create`, which this path runs for every child added to a parent.
    fn set_parent_core(&self, parent: Option<Ref<StyledElement>>, _is_logical_child: bool) {
        let old = self.parent();
        if parent == old {
            return;
        }
        if old.is_some() && parent.is_some() {
            crate::refuse!(State, return, "The Control already has a parent.");
        }

        // The resources visible to the element change with its styling parent
        // (its inheritance parent), and a resource looked up from here on sees
        // them: the inherited theme variant the new parent gives, the styles
        // applied when the element is attached. The notification is numbered
        // now, so that a dynamic resource looked up since does not look up
        // again when it receives it (`ResourcesChangedEventArgs::is_newer_than`).
        let resources_changed = ResourcesChangedEventArgs::create();
        #[cfg(not(feature = "language-binding"))]
        let keeps_scopes = parent.is_none() && self.style_scope.replace(0) != 0;
        #[cfg(feature = "language-binding")]
        let keeps_scopes = false;
        let leaving;
        let left = if parent.is_none() && self.has_inheritance_children() {
            leaving = Leaving::new();
            Some(leaving.begin(self, keeps_scopes))
        } else {
            None
        };
        if self.inheritance_parent().is_none() || parent.is_none() {
            self.inherit_from(parent.clone().map(Ref::upcast::<FerroObject>));
        }
        #[cfg(not(feature = "language-binding"))]
        if let Some(parent) = parent.as_ref().filter(|_| !_is_logical_child) {
            parent.others_inherit.set(true);
        }

        self.parent.set(parent.as_ref().map(Ref::downgrade));
        #[cfg(feature = "language-binding")]
        crate::language_binding::moved(self);
        // Some look for their styles and resources at the logical parent.
        self.styling_parent_changed();
        match (&old, &parent) {
            (_, Some(parent)) if self.may_hear_resources() => parent.hear_resources(),
            // It may be in the list of that one still.
            (Some(old), None) if !self.logical_collections.is_removed() => old.hear_resources(),
            _ => {}
        }

        let this = self.to_ref();
        let old_root = self.logical_root();
        if let Some(root) = old_root {
            #[cfg_attr(feature = "language-binding", expect(unused_mut, reason = "nobody keeps a scope there"))]
            let mut e = LogicalTreeAttachmentEventArgs::new(root, this.clone(), old.clone());
            #[cfg(not(feature = "language-binding"))]
            e.set_scopes_left(engine::are_scopes_left());
            self.on_detached_from_logical_tree_core(&e);
        }
        drop(left);

        if let Some(new_root) = self.find_logical_root() {
            let e =
                LogicalTreeAttachmentEventArgs::with_resources_changed(new_root, this, parent.clone(), resources_changed);
            self.on_attached_to_logical_tree_core(&e);
        } else if parent.is_none() {
            // If we were attached to the logical tree, we piggyback on the
            // tree traversal there to raise resources changed notifications.
            // If we're being removed from the logical tree, then traverse the
            // tree raising notifications now.
            //
            // We don't raise resources changed notifications if we're being
            // attached to a non-rooted control because it's unlikely that
            // dynamic resources need to be correct until the control is added
            // to the tree, and it causes a *lot* of notifications.
            self.notify_resources_changed(resources_changed, true);
        }

        self.raise_direct_property_changed(Self::parent_property(), &old, &parent);
    }

    /// Notifies the element that it has been attached to a rooted logical
    /// tree. Called by a parent for children that are part of its logical
    /// tree without being in its logical children collection (the template
    /// child of a templated control).
    pub fn notify_attached_to_logical_tree(&self, e: &LogicalTreeAttachmentEventArgs) {
        self.on_attached_to_logical_tree_core(e);
    }

    /// Notifies the element that it has been detached from a rooted logical
    /// tree. See [`notify_attached_to_logical_tree`](Self::notify_attached_to_logical_tree).
    pub fn notify_detached_from_logical_tree(&self, e: &LogicalTreeAttachmentEventArgs) {
        self.on_detached_from_logical_tree_core(e);
    }

    fn logical_root(&self) -> Option<Ref<StyledElement>> {
        self.logical_root.upgrade()
    }

    /// Makes the element the root of a tree of its own: a class of a binding may be one where the class of FerroUI it derives from is
    /// none. Its table says so from here on.
    #[doc(hidden)]
    #[cfg(feature = "language-binding")]
    pub fn become_logical_root(&self) {
        self.styling_parent_changed();
        self.logical_root.set(Some(self.to_ref().downgrade()));
        self.place.mark_root();
    }

    #[cfg(feature = "language-binding")]
    #[inline]
    pub(crate) fn mark_shared_answer(&self) {
        self.place.mark_shared_answer();
    }

    /// The root of the logical tree the element is attached to.
    #[doc(hidden)]
    #[cfg(feature = "language-binding")]
    pub fn attached_logical_root(&self) -> Option<Ref<StyledElement>> {
        self.logical_root()
    }

    /// The element has another styling parent, or those below it have something else above them: a class that answers for its styling parent itself says
    /// so after the first time somebody may have asked.
    #[doc(hidden)]
    #[inline]
    pub fn styling_parent_changed(&self) {
        #[cfg(feature = "language-binding")]
        {
            let is_done = match self.place.forget() {
                surroundings::Asked::Nobody => true,
                surroundings::Asked::Below => self.forget_below(&mut 0),
                surroundings::Asked::Apart => false,
            };
            if !is_done {
                surroundings::all_moved();
            }
        }
        // One that is in no tree has nobody below it who knows what is above.
        #[cfg(not(feature = "language-binding"))]
        if self.logical_root.is_some() {
            engine::moved();
            // Most often the new parent has the same scope, as the presenter of a control has that of the control: nobody below is asked then. While a
            // subtree leaves, no number says so ([`Leaving`]).
            let known = self.style_scope.replace(0);
            if known != 0 && (engine::are_scopes_left() || engine::is_scope(known) && self.style_scope() != Some(known)) {
                self.forget_scopes_below();
            }
        }
    }

    /// The styles above the element are others: no scope that is kept below it holds. One that keeps a scope has a styling parent that is in a tree and
    /// keeps one, so nobody is below one that keeps none ([`style_scope`](Self::style_scope)).
    #[cfg(not(feature = "language-binding"))]
    fn forget_scopes_below(&self) {
        #[cfg(test)]
        SCOPE_WALKS.with(|walks| walks.set(walks.get() + 1));
        self.for_each_inheritance_child(|child| {
            if let Some(child) = child.downcast_ref::<StyledElement>() {
                if child.style_scope.replace(0) != 0 {
                    child.forget_scopes_below();
                }
            }
        });
    }

    /// The number of the record of what is above the element ([`surroundings`]).
    #[cfg(feature = "language-binding")]
    fn number_above(&self) -> surroundings::Number {
        if let Some(number) = self.place.number() {
            return number;
        }
        surroundings::tidy();
        let number = match self.styling_parent() {
            Some(StyleHostRef::Element(parent)) => parent.number_below(self.is_inheritance_parent(crate::Upcast::upcast(&*parent))),
            Some(StyleHostRef::Other(host)) => Self::number_below_other(&host),
            None => surroundings::of_nobody(),
        };
        self.place.keep(number);
        number
    }

    /// Forgets the records of those that inherit from the element, and have one through it. False: they are too many, or not all of them do inherit.
    #[cfg(feature = "language-binding")]
    fn forget_below(&self, count: &mut u32) -> bool {
        const MOST: u32 = 32;
        self.all_inheritance_children(|child| {
            *count += 1;
            let Some(child) = child.downcast_ref::<StyledElement>() else { return true };
            match child.place.forget() {
                _ if *count > MOST => false,
                surroundings::Asked::Nobody => true,
                surroundings::Asked::Below => child.forget_below(count),
                surroundings::Asked::Apart => false,
            }
        })
    }

    /// The number of the record of what is above the elements that have this one as their styling parent: that of the element, unless it is a host itself.
    #[cfg(feature = "language-binding")]
    fn number_below(&self, inherits: bool) -> surroundings::Number {
        let above = self.number_above();
        self.place.asked(inherits);
        let rare = self.rare.get();
        let kind = surroundings::Kind {
            is_root: self.is_logical_root(),
            has_styles: rare.is_some_and(|rare| rare.styles.get().is_some()),
            has_resources: rare.is_some_and(|rare| rare.resources.is_some()),
        };
        if kind.is_host() { surroundings::below_element(self, kind, above) } else { above }
    }

    #[cfg(feature = "language-binding")]
    fn number_below_other(host: &Rc<dyn IStyleHost>) -> surroundings::Number {
        let above = match host.styling_parent() {
            Some(StyleHostRef::Element(parent)) => parent.number_below(false),
            Some(StyleHostRef::Other(host)) => Self::number_below_other(&host),
            None => surroundings::of_nobody(),
        };
        surroundings::below_other(host, above)
    }

    /// The number the element kept, if it is one still.
    #[cfg(all(feature = "language-binding", test))]
    pub(crate) fn place_number(&self) -> Option<surroundings::Number> {
        self.place.number()
    }

    /// What is above the element that decides how it looks, shared by all elements with the same hosts above them.
    #[cfg(feature = "language-binding")]
    pub(crate) fn surroundings(&self) -> Rc<surroundings::Surroundings> {
        surroundings::get(self.number_above())
    }

    /// Whether `record` is that of the element ([`surroundings`](Self::surroundings)).
    #[cfg(feature = "language-binding")]
    #[inline]
    pub(crate) fn is_in(&self, record: &std::rc::Weak<surroundings::Surroundings>) -> bool {
        surroundings::is(self.number_above(), record)
    }

    #[cfg(feature = "language-binding")]
    fn find_logical_root(&self) -> Option<Ref<StyledElement>> {
        if self.is_logical_root() {
            return Some(self.to_ref());
        }
        let root = self.surroundings().root();
        #[cfg(debug_assertions)]
        assert!(root == self.walk_to_logical_root(), "the root above {}", self.get_type().name());
        root
    }

    #[cfg(not(feature = "language-binding"))]
    fn find_logical_root(&self) -> Option<Ref<StyledElement>> {
        self.walk_to_logical_root()
    }

    #[cfg(any(not(feature = "language-binding"), debug_assertions))]
    fn walk_to_logical_root(&self) -> Option<Ref<StyledElement>> {
        if self.is_logical_root() {
            return Some(self.to_ref());
        }
        let mut current = self.styling_parent();
        while let Some(host) = current {
            if let StyleHostRef::Element(e) = &host {
                if e.is_logical_root() {
                    return Some(e.clone());
                }
            }
            current = host.styling_parent();
        }
        None
    }

    fn on_attached_to_logical_tree_core(&self, e: &LogicalTreeAttachmentEventArgs) {
        let mut ctx = AttachStylingContext::for_parent_of(self);
        self.on_attached_to_logical_tree_with_ctx(e, &mut ctx);
    }

    fn on_attached_to_logical_tree_with_ctx(
        &self,
        e: &LogicalTreeAttachmentEventArgs,
        ctx: &mut AttachStylingContext,
    ) {
        if self.parent().is_none() && !self.is_logical_root() {
            crate::refuse!(State, return,
                "AttachedToLogicalTreeCore called for '{}' but control has no logical parent.",
                self.get_type().name()
            );
        }

        // This method can be called when a control is already attached to the
        // logical tree in the following scenario:
        // - ListBox gets assigned Items containing ListBoxItem
        // - ListBox makes ListBoxItem a logical child
        // - ListBox template gets applied; making its Panel get attached to
        //   the logical tree
        // - That AttachedToLogicalTree signal travels down to the ListBoxItem
        let mut own_resources = self.has_resources();
        #[cfg(feature = "language-binding")]
        ctx.come_to(self);
        let mut is_plain = false;
        if !self.logical_root.is_some() {
            crate::perf_count!(LogicalTreeAttachments);
            self.logical_root.set(Some(e.root().downgrade()));
            is_plain = self.is_plain_below(ctx);
            if !is_plain {
                #[cfg(not(feature = "language-binding"))]
                ctx.come_to(self);
                self.reevaluate_implicit_theme_with_ctx(ctx, own_resources);
                if let Err(error) = self.try_apply_styling_with_ctx(ctx) {
                    crate::refuse!(State, return, "{error}");
                }
            }
            // One notification for the subtree, numbered when it was attached.
            self.notify_resources_changed(e.resources_changed(), false);
            self.on_attached_to_logical_tree(e);
            if let Some(events) = self.rare.get().filter(|events| !events.attached_to_logical_tree.is_empty()) {
                for (_, handler) in events.attached_to_logical_tree.snapshot().iter() {
                    handler(e);
                }
            }
            own_resources = own_resources || self.has_resources();
        }

        if let Some(children) = self.logical_children.get() {
            let above = ctx.go_below(self, own_resources, is_plain);
            // An event handler may have modified the children while we're
            // enumerating a snapshot of the collection.
            for child in children.snapshot().iter() {
                let attached_to_root = child.logical_root().is_some_and(|r| r == *e.root());
                if !attached_to_root && (child.parent().is_some() || !child.logical_collections.is_removed()) {
                    child.on_attached_to_logical_tree_with_ctx(e, ctx);
                }
            }
            ctx.come_back(above);
        }
    }

    /// Whether the element is of a kind that has neither a theme nor a rule at its place, as the walk found with the last one like it; it is marked as
    /// styled then.
    #[cfg(not(feature = "language-binding"))]
    #[inline]
    fn is_plain_below(&self, attached: &mut AttachStylingContext) -> bool {
        let may_be = self.init_count.get() == 0 && !self.templated_parent.is_some() && !self.may_have_resources() && !self.implicit_theme.is_some();
        if !may_be || !attached.is_plain(self) {
            return false;
        }
        // The kind has no theme by default (`keep_plain`), so only an element with a value has one.
        if self.values().may_have_value(Self::theme_property().as_property()) && self.theme().is_some() {
            return false;
        }
        self.implicit_theme_known.set(true);
        self.set_applied();
        true
    }

    /// Each element has the record of what is above it, which says so in one step (`apply_known_styles`).
    #[cfg(feature = "language-binding")]
    #[inline(always)]
    fn is_plain_below(&self, _attached: &mut AttachStylingContext) -> bool {
        false
    }

    fn try_apply_styling_with_ctx(&self, ctx: &mut AttachStylingContext) -> Result<bool, DuplicateSetterError> {
        if self.init_count.get() != 0 {
            return Ok(self.styles_applied.get());
        }
        if self.styles_applied.get() && self.theme_applied.get() && self.templated_parent_theme_applied.get() {
            return Ok(true);
        }
        #[cfg(feature = "language-binding")]
        if self.apply_known_styles(None) {
            return Ok(true);
        }
        let has_own_styles = self.has_styles_for_itself() && self.styles().has_any_rules();
        if !has_own_styles
            && !self.templated_parent.is_some()
            && self.implicit_theme_known.get()
            && !self.implicit_theme.is_some()
            && self.theme().is_none()
            && !ctx.has_hosts(self)
        {
            self.set_applied();
            return Ok(true);
        }
        #[cfg(not(feature = "language-binding"))]
        if self.apply_known_styles(Some(&mut *ctx)) {
            return Ok(true);
        }

        let values = self.values();
        values.begin_styling();
        let _end_styling = EndStyling(self);
        self.apply_shared_styles(Some((ctx.hosts(self), has_own_styles)));
        if !self.theme_applied.get() {
            self.apply_control_theme()?;
            self.theme_applied.set(true);
        }
        if !self.templated_parent_theme_applied.get() {
            self.apply_templated_parent_control_theme()?;
            self.templated_parent_theme_applied.set(true);
        }
        if !self.styles_applied.get() {
            for host in ctx.hosts(self) {
                crate::perf_count!(StyleHostsWalked);
                self.apply_style_candidates(host.styles().candidates(self), Some(host), FrameType::Style)?;
            }
            if has_own_styles {
                crate::perf_count!(StyleHostsWalked);
                let host = StyleHostRef::Element(self.to_ref());
                self.apply_style_candidates(self.styles().candidates(self), Some(&host), FrameType::Style)?;
            }
            self.styles_applied.set(true);
        }
        Ok(self.styles_applied.get())
    }

    fn reevaluate_implicit_theme_with_ctx(&self, ctx: &mut AttachStylingContext, has_own_resources: bool) {
        if self.theme().is_some() {
            return;
        }
        if has_own_resources {
            self.reevaluate_implicit_theme();
            return;
        }
        let old_implicit_theme = self.implicit_theme.take();
        let new_implicit_theme = ctx.theme(self);
        self.implicit_theme.set(new_implicit_theme.clone());
        self.implicit_theme_known.set(true);
        if new_implicit_theme != old_implicit_theme {
            self.on_control_theme_changed();
            self.theme_applied.set(false);
        }
    }

    fn on_detached_from_logical_tree_core(&self, e: &LogicalTreeAttachmentEventArgs) {
        if self.logical_root.is_some() {
            crate::perf_count!(LogicalTreeDetachments);
            self.logical_root.set(None);
            // It does not say any more when it has other styles. Those that inherit from it are told at the end where the subtree leaves as a whole.
            #[cfg(not(feature = "language-binding"))]
            if self.style_scope.replace(0) != 0 && !e.are_scopes_left() {
                self.forget_scopes_below();
            }
            self.invalidate_styles(false);
            self.on_detached_from_logical_tree(e);
            if let Some(events) = self.rare.get().filter(|events| !events.detached_from_logical_tree.is_empty())
            {
                for (_, handler) in events.detached_from_logical_tree.snapshot().iter() {
                    handler(e);
                }
            }

            if let Some(children) = self.logical_children.get() {
                for child in children.snapshot().iter() {
                    child.on_detached_from_logical_tree_core(e);
                }
            }
            #[cfg(not(feature = "language-binding"))]
            if self.others_inherit.get() && e.are_scopes_left() {
                Leaving::note_who_stays(self);
            }
        }
    }

    fn set_logical_parent_of(&self, children: &[Ref<StyledElement>]) {
        // A handler that hears of the first of them may remove another one.
        for child in children {
            child.logical_collections.count_added();
        }
        for child in children {
            child.logical_collections.set_added();
            if child.parent().is_none() {
                child.set_parent_core(Some(self.to_ref()), true);
            } else {
                // One of another parent does not tell this one who hears below it.
                self.hear_resources();
            }
        }
    }

    /// Somebody at the element or below it hears from now on that resources changed: the elements above it, which are told first, pass it on.
    /// The others keep it for themselves, as nobody below them would hear it: most of a tree. The mark stays where the last one goes.
    /// Not upstream: there each element is told.
    pub(crate) fn hear_resources(&self) {
        #[cfg(feature = "language-binding")]
        let was_known = self.place.hear_resources();
        #[cfg(not(feature = "language-binding"))]
        let was_known = self.hears_resources.replace(true);
        if was_known {
            return;
        }
        if let Some(parent) = self.parent() {
            parent.hear_resources();
        }
        // A templated control passes it to what its template made, and a visual to its layers.
        if let Some(parent) = self.downcast_ref::<crate::Visual>().and_then(crate::Visual::visual_parent) {
            parent.hear_resources();
        }
    }

    /// Whether [`StyledElement::hear_resources`] was called for the element.
    #[inline]
    fn hears_resources(&self) -> bool {
        #[cfg(feature = "language-binding")]
        return self.place.hears_resources();
        #[cfg(not(feature = "language-binding"))]
        self.hears_resources.get()
    }

    /// Whether the elements above have to pass it on to this one.
    #[inline]
    pub(crate) fn may_hear_resources(&self) -> bool {
        self.hears_resources() || !self.tells_only_children_of_resources()
    }

    /// The answer of a class with an [`on_data_context_changed`](Self::on_data_context_changed) of its own, unless it has another one.
    fn may_hear_data_context(_this: &StyledElement) -> bool {
        true
    }

    /// The answer of a class with a [`notify_child_resources_changed`](Self::notify_child_resources_changed) of its own, unless it has another one.
    fn may_tell_others_of_resources(_this: &StyledElement) -> bool {
        false
    }

    fn clear_logical_parent_of(&self, children: &[Ref<StyledElement>]) {
        let this = self.to_ref();
        for child in children {
            child.logical_collections.set_removed();
            if child.parent().is_some_and(|p| p == this) {
                child.set_parent(None);
            }
        }
    }

    // --- styling ----------------------------------------------------------

    /// The theme in effect for the element: the `Theme` property if set,
    /// otherwise the control theme resource keyed by the element's style key
    /// that is visible to the element (a resource holding a
    /// `Ref<ControlTheme>`).
    pub fn get_effective_theme(&self) -> Option<Ref<ControlTheme>> {
        // Explicitly set Theme property takes precedence.
        if let Some(theme) = self.theme() {
            return Some(theme);
        }

        // If the Theme property is not set, try to find a ControlTheme
        // resource with our StyleKey.
        if !self.implicit_theme_known.get() {
            #[cfg(feature = "language-binding")]
            let found = if self.may_have_resources() { self.find_implicit_theme() } else { self.surrounding_theme(&self.surroundings()) };
            #[cfg(not(feature = "language-binding"))]
            let found = self.find_implicit_theme();
            self.implicit_theme.set(found);
            self.implicit_theme_known.set(true);
        }

        self.implicit_theme.get()
    }

    /// The control theme that is a resource for the style key of the element.
    fn find_implicit_theme(&self) -> Option<Ref<ControlTheme>> {
        crate::perf_count!(ImplicitThemeLookups);
        let key = ResourceKey::Type(self.style_key());
        self.try_find_resource(&key, None).flatten().and_then(|value| {
            let value: &dyn AnyValue = &*value;
            value.downcast_ref::<Ref<ControlTheme>>().cloned()
        })
    }

    /// [`find_implicit_theme`](Self::find_implicit_theme) for an element without resources, with what is above it.
    #[cfg(feature = "language-binding")]
    fn surrounding_theme(&self, above: &surroundings::Surroundings) -> Option<Ref<ControlTheme>> {
        above.theme(std::ptr::from_ref(self.style_key()) as usize, || self.find_implicit_theme())
    }

    /// Takes the styles of a kind off the element.
    fn take_styles_off(&self, type_: FrameType) {
        let values = self.values();
        if !values.end_with(self, type_) {
            values.begin_styling();
            values.remove_frames(self, type_);
            values.end_styling(self);
        }
    }

    /// The rules of the element are applied, as far as it has any.
    fn set_applied(&self) {
        self.theme_applied.set(true);
        self.templated_parent_theme_applied.set(true);
        self.styles_applied.set(true);
    }

    /// Whether the element has styles of its own that can be for the element itself. Those that a panel or a control has are for what is below it, most of
    /// the time: it is styled as one like it without them then, and nothing is made of its list for it.
    #[inline]
    fn has_styles_for_itself(&self) -> bool {
        self.rare.get().and_then(|rare| rare.styles.get()).is_some_and(|styles| styles.count() > 0 && styles.speaks_to(self.style_key()))
    }

    /// Applies what is not applied yet in one step, where an element like this one was given its rules before and has no styles of its own: it is given
    /// the same, and nothing above it is asked again. Whether that was so; [`apply_shared_styles`](Self::apply_shared_styles) finds the same for all
    /// others, one after the other. `attached`: the subtree it is attached with, which knows what is above it.
    fn apply_known_styles(&self, #[cfg_attr(feature = "language-binding", allow(unused_mut))] mut attached: Option<&mut AttachStylingContext>) -> bool {
        if !engine::is_enabled() || self.rare.get().and_then(|rare| rare.styles.get()).is_some_and(|styles| styles.count() > 0) {
            return false;
        }
        #[cfg(test)]
        if engine::ONE_BY_ONE.with(Cell::get) {
            return false;
        }
        let theme = if self.theme_applied.get() { None } else { self.get_effective_theme() };
        let parent_theme = if self.templated_parent_theme_applied.get() || !self.templated_parent.is_some() {
            None
        } else {
            self.templated_parent().and_then(|parent| parent.downcast_ref::<StyledElement>().and_then(StyledElement::get_effective_theme))
        };
        #[cfg(feature = "language-binding")]
        let list = {
            let lists = if self.styles_applied.get() { smallvec::SmallVec::new() } else { self.surroundings().lists_for(self.style_key()) };
            engine::known(self, theme.as_ref(), parent_theme.as_ref(), &lists)
        };
        #[cfg(not(feature = "language-binding"))]
        let list = {
            let scope = match &attached {
                _ if self.styles_applied.get() => Some(0),
                Some(attached) => attached.scope,
                None => self.scope_above(),
            };
            let hosts = || match &mut attached {
                _ if self.styles_applied.get() => smallvec::SmallVec::new(),
                Some(attached) => attached.hosts(self).iter().cloned().collect(),
                None => self.hosts_above(),
            };
            scope.and_then(|scope| engine::known(self, theme.as_ref(), parent_theme.as_ref(), scope, hosts))
        };
        let (set, mut activated) = match list.and_then(|list| list.give(self)) {
            None => return false,
            Some(engine::Given::Rules(set, activated)) => (set, activated),
            Some(nothing) => {
                #[cfg(feature = "language-binding")]
                let _ = (nothing, attached);
                // One that comes back into a tree has the theme applied that it had, and nobody asked for it above.
                #[cfg(not(feature = "language-binding"))]
                if let Some(attached) = attached.filter(|attached| attached.is_below() && matches!(nothing, engine::Given::NothingForItsKind)) {
                    if !self.templated_parent.is_some() && self.get_effective_theme().is_none() {
                        attached.keep_plain(self);
                    }
                }
                self.set_applied();
                return true;
            }
        };
        let values = self.values();
        if !values.begin_with(self, &set, &mut activated, || self.set_applied()) {
            values.begin_styling();
            let _end_styling = EndStyling(self);
            values.set_style_set(engine::union(values.style_set(), Some(set)), activated);
            self.set_applied();
        }
        true
    }

    /// The hosts above the element that have styles, the outermost first.
    #[cfg(not(feature = "language-binding"))]
    fn hosts_above(&self) -> smallvec::SmallVec<[StyleHostRef; 4]> {
        let mut all = smallvec::SmallVec::new();
        let mut host = StyleHostRef::Element(self.to_ref()).styling_parent();
        while let Some(current) = host {
            host = current.styling_parent();
            if current.is_styles_initialized() && current.styles().count() > 0 {
                all.push(current);
            }
        }
        all.reverse();
        all
    }

    /// The scope of the styles above the element, which are those at its styling parent: for the content of a control that is the presenter, and not
    /// the control, its logical parent. `None` where it is not known.
    #[cfg(not(feature = "language-binding"))]
    fn scope_above(&self) -> Option<u32> {
        match self.styling_parent() {
            Some(StyleHostRef::Element(parent)) => parent.style_scope(),
            _ => None,
        }
    }

    /// The scope of the styles at an element without styles of its own is that above it: kept for those below it, if there are any.
    #[cfg(not(feature = "language-binding"))]
    #[inline]
    fn keep_scope(&self, above: u32, are_left: bool) {
        if self.logical_children.get().is_some() && !are_left {
            self.style_scope.set(above);
        }
    }

    /// An element that may not be among the logical children inherits from this one.
    #[cfg(not(feature = "language-binding"))]
    pub(crate) fn passes_values_to_others(&self) {
        self.others_inherit.set(true);
    }

    /// Whether anybody below the element may keep a scope that says whether the element has styles: nobody does where it is in no tree, and none was asked
    /// for at the element itself, as one that keeps a scope has a styling parent that keeps one. A root keeps none, whoever asked.
    #[cfg(not(feature = "language-binding"))]
    pub(crate) fn may_have_scopes_below(&self) -> bool {
        self.logical_root.is_some() && (self.style_scope.get() != 0 || self.is_logical_root())
    }

    /// The scope of the styles at the element, while it is in a tree.
    #[cfg(not(feature = "language-binding"))]
    fn style_scope(&self) -> Option<u32> {
        let known = self.style_scope.get();
        if engine::is_scope(known) {
            return Some(known);
        }
        if !self.logical_root.is_some() {
            return None;
        }
        let is_root = self.is_logical_root();
        let above = match self.styling_parent() {
            // The place of the root of a tree in another one keeps it as well: who is below the root is told through it when it is another.
            Some(StyleHostRef::Element(parent)) => parent.style_scope()?,
            _ if !is_root => return None,
            mut host => {
                let mut lists: smallvec::SmallVec<[u32; 6]> = smallvec::SmallVec::new();
                while let Some(current) = host {
                    // A host that is in no tree itself does not say when it begins to have styles.
                    if current.as_element().is_some_and(|element| !element.logical_root.is_some()) {
                        return None;
                    }
                    host = current.styling_parent();
                    if current.is_styles_initialized() && current.styles().count() > 0 {
                        lists.push(engine::list_number(&current.styles()));
                    }
                }
                lists.reverse();
                engine::scope_of(&lists)?
            }
        };
        let own = self.rare.get().and_then(|rare| rare.styles.get()).filter(|styles| styles.count() > 0);
        let scope = match own {
            Some(own) => engine::scope_with(above, engine::list_number(own))?,
            None => above,
        };
        // The root of a tree hears that it has another place where others inherit from it (`FerroObject::set_inheritance_parent`).
        if (!is_root || self.had_inheritance_children()) && !engine::are_scopes_left() {
            self.style_scope.set(scope);
        }
        Some(scope)
    }

    /// Whether `scope` is made of those hosts above the element, and the element itself, that have styles now.
    #[cfg(all(test, not(feature = "language-binding")))]
    fn is_scope_of_place(&self, scope: u32) -> bool {
        let own = (self.is_styles_initialized() && self.styles().count() > 0).then(|| StyleHostRef::Element(self.to_ref()));
        let lists: Vec<_> = self.hosts_above().iter().chain(&own).map(|host| engine::list_number(&host.styles())).collect();
        engine::scope_lists(scope).as_slice() == lists
    }

    /// The number of hosts of the styles at the element where its scope answers for them; an error where they are not those there are.
    #[cfg(all(test, not(feature = "language-binding")))]
    pub(crate) fn hosts_of_scope(&self) -> Result<Option<usize>, String> {
        let Some(scope) = self.style_scope() else { return Ok(None) };
        let hosts = engine::scope_lists(scope).len();
        if self.is_scope_of_place(scope) { Ok(Some(hosts)) } else { Err(format!("{hosts} hosts of another place")) }
    }

    /// Whether the element keeps no scope that it could answer with, or one that is right and stays so: each of those above it is in a tree and keeps one,
    /// so that it says when it is another.
    #[cfg(all(test, not(feature = "language-binding")))]
    pub(crate) fn keeps_no_wrong_scope(&self) -> bool {
        let kept = self.style_scope.get();
        if !engine::is_scope(kept) {
            return true;
        }
        let mut above = self.styling_parent();
        while let Some(StyleHostRef::Element(element)) = above {
            if !engine::is_scope(element.style_scope.get()) || !element.logical_root.is_some() {
                return false;
            }
            above = element.styling_parent();
        }
        self.logical_root.is_some() && self.is_scope_of_place(kept)
    }

    /// Gives the element the rules of what is not applied yet (its theme, the theme of its templated parent, the styles
    /// in scope) as a set that all elements like it share, and marks it as applied. What the engine can not share stays
    /// as it is, to be applied style by style. `hosts`: the hosts above the element that have styles, the outermost
    /// first, and whether the element has some for itself.
    fn apply_shared_styles(&self, hosts: Option<(&[StyleHostRef], bool)>) {
        if !engine::is_enabled() {
            return;
        }
        let asked = engine::Asked {
            theme: !self.theme_applied.get(),
            parent_theme: !self.templated_parent_theme_applied.get(),
            styles: !self.styles_applied.get(),
        };
        let theme = if asked.theme { self.get_effective_theme() } else { None };
        let parent_theme = if asked.parent_theme && self.templated_parent.is_some() {
            self.templated_parent().and_then(|p| p.downcast_ref::<StyledElement>().and_then(StyledElement::get_effective_theme))
        } else {
            None
        };
        // A list with nothing for elements of this kind is none of those that say what the element is like: the few styles
        // that each instance of a template has for one of its parts leave what all other parts share as it is.
        let key = self.style_key();
        let speaks = |host: &StyleHostRef| host.styles().speaks_to(key);
        let mut all: smallvec::SmallVec<[StyleHostRef; 4]> = smallvec::SmallVec::new();
        let (above, has_own) = match hosts {
            Some((above, has_own)) if !asked.styles || above.iter().all(speaks) => (above, has_own),
            Some((above, has_own)) => {
                all.extend(above.iter().filter(|host| speaks(host)).cloned());
                (&*all, has_own)
            }
            None => {
                #[cfg(feature = "language-binding")]
                if asked.styles {
                    all = self.surroundings().hosts();
                    all.retain(|host| speaks(host));
                }
                #[cfg(not(feature = "language-binding"))]
                if asked.styles {
                    all = self.hosts_above();
                    all.retain(|host| speaks(host));
                }
                (&*all, self.has_styles_for_itself())
            }
        };
        let give = |asked: engine::Asked| {
            let theme = theme.as_ref().filter(|_| asked.theme);
            let parent_theme = parent_theme.as_ref().filter(|_| asked.parent_theme);
            let above = if asked.styles { above } else { &[] };
            let Ok((found, activated)) = engine::find(self, theme, parent_theme, above, has_own && asked.styles) else { return false };
            if found.is_some() {
                let values = self.values();
                values.set_style_set(engine::union(values.style_set(), found), activated);
            }
            self.theme_applied.set(self.theme_applied.get() || asked.theme);
            self.templated_parent_theme_applied.set(self.templated_parent_theme_applied.get() || asked.parent_theme);
            self.styles_applied.set(self.styles_applied.get() || asked.styles);
            true
        };
        if !give(asked) {
            let none = engine::Asked { theme: false, parent_theme: false, styles: false };
            let parts = [
                engine::Asked { theme: asked.theme, ..none },
                engine::Asked { parent_theme: asked.parent_theme, ..none },
                engine::Asked { styles: asked.styles, ..none },
            ];
            for part in parts.into_iter().filter(|part| part.theme || part.parent_theme || part.styles) {
                give(part);
            }
        }
    }

    fn apply_control_theme(&self) -> Result<(), DuplicateSetterError> {
        if let Some(theme) = self.get_effective_theme() {
            self.apply_control_theme_core(&theme, FrameType::Theme)?;
        }
        Ok(())
    }

    fn apply_templated_parent_control_theme(&self) -> Result<(), DuplicateSetterError> {
        // Most elements have no templated parent: avoid upgrading the weak
        // reference for them.
        if !self.templated_parent.is_some() {
            return Ok(());
        }
        let parent_theme = self
            .templated_parent()
            .and_then(|p| p.downcast_ref::<StyledElement>().and_then(StyledElement::get_effective_theme));
        if let Some(parent_theme) = parent_theme {
            self.apply_control_theme_core(&parent_theme, FrameType::TemplatedParentTheme)?;
        }
        Ok(())
    }

    fn apply_control_theme_core(&self, theme: &ControlTheme, type_: FrameType) -> Result<(), DuplicateSetterError> {
        let mut visited = Vec::new();
        self.apply_control_theme_visited(theme, type_, &mut visited)
    }

    fn apply_control_theme_visited(
        &self,
        theme: &ControlTheme,
        type_: FrameType,
        visited: &mut Vec<usize>,
    ) -> Result<(), DuplicateSetterError> {
        debug_assert!(matches!(type_, FrameType::Theme | FrameType::TemplatedParentTheme));
        let ptr = theme as *const ControlTheme as usize;
        if visited.contains(&ptr) {
            return Ok(());
        }
        visited.push(ptr);

        if let Some(based_on) = theme.based_on() {
            self.apply_control_theme_visited(&based_on, type_, visited)?;
        }

        // The setters of a theme are for the control it is applied to. An element of its template
        // takes the nested styles only: when the target type is a base class of that element,
        // the setters (a `Template` above all) would replace the element's own theme.
        if type_ == FrameType::Theme {
            theme.try_attach_checked(self, type_)?;
        }

        if theme.has_children() {
            match theme.candidates(self) {
                Some(candidates) => self.apply_theme_candidates(&candidates, type_)?,
                None => self.apply_style_candidates(theme.children().candidates(self), None, type_)?,
            }
        }
        Ok(())
    }

    /// Applies the nested styles of a control theme that can apply to the element, in the
    /// order the traversal of all of them visits them in.
    ///
    /// Attaching a style can run code that changes the nested styles of the theme or the style
    /// key of the element. The list says nothing of the styles then, and the traversal goes on
    /// from the entry it is at as `apply_style` does: with the nested styles that entry has
    /// now, and then with every style that follows it in its collection and in the collections
    /// of the styles that hold it.
    /// Applies `candidates` within a styling pass of their own.
    #[cfg(test)]
    pub(crate) fn apply_theme_candidates_in_pass(&self, candidates: &crate::styling::ThemeCandidates<'_>) {
        self.values().begin_styling();
        let _end_styling = EndStyling(self);
        self.apply_theme_candidates(candidates, FrameType::Theme).expect("the styles apply");
    }

    fn apply_theme_candidates(
        &self,
        candidates: &crate::styling::ThemeCandidates<'_>,
        type_: FrameType,
    ) -> Result<(), DuplicateSetterError> {
        use crate::styling::ThemeStep;

        for position in 0..candidates.len() {
            let (style, step) = candidates.get(position);
            match step {
                ThemeStep::Descend => continue,
                ThemeStep::Attach => match style.indexed_style() {
                    Some(nested) => {
                        nested.try_attach_checked(self, None, type_)?;
                    }
                    None => unreachable!("only a style has an entry of its own in a theme plan"),
                },
                ThemeStep::Whole => self.apply_style(style, None, type_)?,
            }
            if candidates.is_current() {
                continue;
            }

            if step == ThemeStep::Attach {
                self.apply_style_candidates(style.children_for_target(self), None, type_)?;
            }
            let mut entry = Some(position);
            while let Some(position) = entry {
                for style in candidates.after(position) {
                    self.apply_style(&**style, None, type_)?;
                }
                entry = candidates.parent(position);
            }
            break;
        }
        Ok(())
    }

    fn apply_styles(&self, host: &StyleHostRef) -> Result<(), DuplicateSetterError> {
        if let Some(parent) = host.styling_parent() {
            self.apply_styles(&parent)?;
        }
        crate::perf_count!(StyleHostsWalked);

        if host.is_styles_initialized() {
            self.apply_style_candidates(host.styles().candidates(self), Some(host), FrameType::Style)?;
        }
        Ok(())
    }

    fn apply_style(
        &self,
        style: &dyn IStyle,
        host: Option<&StyleHostRef>,
        type_: FrameType,
    ) -> Result<(), DuplicateSetterError> {
        if let Some(base) = style.as_object().and_then(|o| o.downcast_ref::<StyleBase>()) {
            if let Some(s) = base.downcast_ref::<Style>() {
                s.try_attach_checked(self, host, type_)?;
            } else if let Some(m) = base.downcast_ref::<ContainerQuery>() {
                m.try_attach_checked(self, host, type_)?;
            }

            // The common case of a style without nested styles.
            if base.has_children() {
                self.apply_style_candidates(style.children_for_target(self), host, type_)?;
            }
            return Ok(());
        }
        self.apply_style_candidates(style.children_for_target(self), host, type_)
    }

    #[inline]
    fn apply_style_candidates(
        &self,
        mut styles: crate::styling::StyleCandidates<'_>,
        host: Option<&StyleHostRef>,
        type_: FrameType,
    ) -> Result<(), DuplicateSetterError> {
        if let Some(all) = styles.unfiltered() {
            for style in all {
                self.apply_style(&**style, host, type_)?;
            }
        } else {
            while let Some(style) = styles.next_style() {
                self.apply_style(style, host, type_)?;
            }
        }
        Ok(())
    }

    fn reevaluate_implicit_theme(&self) {
        // We only need to check if the theme has changed when Theme isn't set
        // (i.e. when we have an implicit theme).
        if self.theme().is_some() {
            return;
        }

        // Refetch the implicit theme.
        let old_implicit_theme = self.implicit_theme.take();
        self.implicit_theme_known.set(false);
        let new_implicit_theme = self.get_effective_theme();

        // If the implicit theme has changed, detach the existing theme.
        if new_implicit_theme != old_implicit_theme {
            self.on_control_theme_changed();
            self.theme_applied.set(false);
        }
    }

    /// Called when styles are added to the styles collection of the element
    /// or a nested styles collection.
    pub fn styles_added(&self, styles: &[Rc<dyn IStyle>]) {
        if Self::has_setters_or_animations(styles) {
            self.invalidate_styles(true);
        }
    }

    /// Called when styles are removed from the styles collection of the
    /// element or a nested styles collection.
    pub fn styles_removed(&self, styles: &[Rc<dyn IStyle>]) {
        let mut all_styles = Vec::new();
        Self::flatten_styles(styles, &mut all_styles);
        if !all_styles.is_empty() {
            self.detach_styles(&all_styles);
        }
    }

    fn detach_styles(&self, styles: &[Ref<StyleBase>]) {
        let values = self.values();
        values.begin_styling();
        values.remove_styles(styles);
        values.remove_frames_where(self, |frame| {
            frame
                .as_any()
                .downcast_ref::<StyleInstance>()
                .is_some_and(|instance| styles.iter().any(|style| instance.is_source(style)))
        });
        values.end_styling(self);

        if let Some(children) = self.logical_children.get() {
            if !children.is_empty() {
                for child in children.snapshot().iter() {
                    child.detach_styles(styles);
                }
            }
        }
    }

    /// Notifies the element, and with `propagate` its children, that the
    /// resources visible to it have changed.
    pub fn notify_resources_changed(&self, e: ResourcesChangedEventArgs, propagate: bool) {
        let reevaluate_themes = e.includes_implicit_themes();
        if !reevaluate_themes && !self.may_hear_resources() {
            #[cfg(debug_assertions)]
            self.assert_nobody_hears();
            return;
        }
        // We already got a notification for this element, ignore.
        if e == self.last_resources_changed_event_args.get() {
            return;
        }

        self.last_resources_changed_event_args.set(e);

        if reevaluate_themes {
            self.reevaluate_implicit_theme();
            if !self.theme_applied.get() && (self.is_attached_to_logical_tree() || self.styles_applied.get()) {
                let _ = self.try_apply_styling();
            }
        }

        let of_styles = || self.values().style_resources_changed(self, Some(&e));
        tell_with_styles(&self.resources_changed, styles_hear_resources, of_styles, |handler| handler(&e));

        if propagate {
            self.notify_child_resources_changed(e);
        }
    }

    /// Nobody at the element or below it hears that resources changed.
    #[cfg(debug_assertions)]
    fn assert_nobody_hears(&self) {
        let hears = self.may_hear_resources() || !self.resources_changed.is_empty() || self.values().style_hears_resources();
        assert!(!hears, "{} hears changed resources, and those above it do not know", self.get_type().name());
        for child in self.logical_children_snapshot().iter().flat_map(|children| children.iter()) {
            child.assert_nobody_hears();
        }
        let visual = self.downcast_ref::<crate::Visual>().and_then(crate::Visual::visual_children_snapshot);
        for child in visual.iter().flat_map(|children| children.iter()) {
            child.assert_nobody_hears();
        }
    }

    fn flatten_styles(styles: &[Rc<dyn IStyle>], result: &mut Vec<Ref<StyleBase>>) {
        for style in styles {
            if let Some(s) = style.as_object().and_then(|o| o.downcast_ref::<Style>()) {
                result.push(s.to_ref().upcast());
            }
            let children = style.children();
            if !children.is_empty() {
                Self::flatten_styles(&children, result);
            }
        }
    }

    fn has_setters_or_animations(styles: &[Rc<dyn IStyle>]) -> bool {
        styles.iter().any(|style| {
            if style
                .as_object()
                .and_then(|o| o.downcast_ref::<StyleBase>())
                .is_some_and(StyleBase::has_any)
            {
                return true;
            }
            let children = style.children();
            !children.is_empty() && Self::has_setters_or_animations(&children)
        })
    }

    // --- data context -----------------------------------------------------

    fn data_context_notifying(o: &FerroObject, update_started: bool) {
        if let Some(element) = o.downcast_ref::<StyledElement>() {
            element.data_context_notifying_core(Self::data_context_property(), update_started);
        }
    }

    /// Begins or ends the update of the data context, which `property` has, for the element and
    /// those that inherit it from the element.
    pub(crate) fn data_context_notifying_core(&self, property: &'static FerroProperty, update_started: bool) {
        let number = (property.id() as u16).wrapping_add(1);
        if update_started {
            if self.data_context_updating.get() == 0 {
                self.data_context_updating.set(number);
                self.on_data_context_begin_update();

                if let Some(children) = self.logical_children.get() {
                    let this: &FerroObject = self;
                    // One with a data context of its own is in no update of those above, also where that is in the other property than `property`, which a language
                    // binding has for it.
                    let own = Self::data_context_property().as_property();
                    for child in children.snapshot().iter() {
                        if child.is_inheritance_parent(this) && child.values().has_neither(property, own) {
                            child.data_context_notifying_core(property, update_started);
                        }
                    }
                }
            }
        } else if self.data_context_updating.get() == number {
            self.on_data_context_end_update();
            self.data_context_updating.set(0);
        }
    }

    /// Whether the update of the data context that is running is the one of `property`.
    #[cfg(feature = "language-binding")]
    pub(crate) fn is_updating_data_context(&self, property: &'static FerroProperty) -> bool {
        self.data_context_updating.get() == (property.id() as u16).wrapping_add(1)
    }

    /// Notes that the update of `property` has begun for the element, or is over, where neither its class nor those below it do anything then. False: another one was running, or none.
    #[cfg(feature = "language-binding")]
    #[inline]
    pub(crate) fn note_updating(&self, property: &'static FerroProperty, is_updating: bool) -> bool {
        let number = (property.id() as u16).wrapping_add(1);
        let (from, to) = if is_updating { (0, number) } else { (number, 0) };
        let is_from = self.data_context_updating.get() == from;
        if is_from {
            self.data_context_updating.set(to);
        }
        is_from
    }

    /// The priority-aware setter used by templates.
    pub fn set_data_context_with_priority(
        &self,
        value: Option<BoxedValue>,
        priority: BindingPriority,
    ) -> Option<Rc<dyn IDisposable>> {
        self.set_value_with_priority(Self::data_context_property(), value, priority)
    }
}

/// Ends a styling pass when dropped, so that the pass also ends when applying
/// a style panics.
struct EndStyling<'a>(&'a StyledElement);

impl Drop for EndStyling<'_> {
    fn drop(&mut self) {
        self.0.values().end_styling(self.0);
    }
}

impl IResourceNode for StyledElement {
    fn has_resources(&self) -> bool {
        StyledElement::has_resources(self)
    }

    fn try_get_resource(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        StyledElement::try_get_resource(self, key, theme)
    }

    fn resource_key_variance(&self, key: (&ResourceKey,)) -> (bool, bool) {
        StyledElement::resource_key_variance(self, key.0)
    }

    fn try_get_resource_with_variance(
        &self,
        key: &ResourceKey,
        theme: Option<&ThemeVariant>,
    ) -> Option<(ResourceValue, bool)> {
        StyledElement::try_get_resource_with_variance(self, key, theme)
    }

    fn try_get_cached_resource_for_target(
        &self,
        key: &ResourceKey,
        theme: Option<&ThemeVariant>,
        target_type: crate::data::core::ValueType,
        convert_color_to_brush: fn(Option<BoxedValue>) -> Option<BoxedValue>,
    ) -> Option<(Option<BoxedValue>, bool)> {
        if !self.may_have_resources() || crate::controls::resource_preview::is_active() {
            return None;
        }
        shared_lookups::find_for_target(self.address(), key, theme, target_type, convert_color_to_brush, || self.look_up_with_variance(key, theme))
    }
}

impl IResourceHost for StyledElement {
    fn resources_changed(&self, handler: Rc<dyn Fn(&ResourcesChangedEventArgs)>) -> Rc<dyn IDisposable> {
        self.subscribe_resources_changed(handler)
    }

    fn notify_hosted_resources_changed(&self, e: ResourcesChangedEventArgs) {
        shared_lookups::changed();
        self.notify_resources_changed(e, true)
    }

    fn as_style_host(&self) -> Option<&dyn IStyleHost> {
        Some(self)
    }

    fn as_theme_variant_host(&self) -> Option<&dyn IThemeVariantHost> {
        Some(self)
    }
}

impl IStyleHost for StyledElement {
    fn is_styles_initialized(&self) -> bool {
        StyledElement::is_styles_initialized(self)
    }

    fn styles(&self) -> Ref<Styles> {
        StyledElement::styles(self)
    }

    fn styling_parent(&self) -> Option<StyleHostRef> {
        StyledElement::styling_parent(self)
    }

    fn styles_added(&self, styles: &[Rc<dyn IStyle>]) {
        StyledElement::styles_added(self, styles)
    }

    fn styles_removed(&self, styles: &[Rc<dyn IStyle>]) {
        StyledElement::styles_removed(self, styles)
    }
}

impl IThemeVariantHost for StyledElement {
    fn actual_theme_variant(&self) -> Option<ThemeVariant> {
        StyledElement::actual_theme_variant(self)
    }

    fn actual_theme_variant_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.subscribe_actual_theme_variant_changed(handler)
    }
}

/// What is above the elements of a subtree that is attached, carried top-down across `StyledElement::on_attached_to_logical_tree_core`: the record
/// each has ([`surroundings`]), and the hosts of the last one, which most of the subtree have.
#[cfg(feature = "language-binding")]
#[derive(Default)]
struct AttachStylingContext {
    above: Option<Rc<surroundings::Surroundings>>,
    hosts: OnceCell<smallvec::SmallVec<[StyleHostRef; 4]>>,
}

#[cfg(feature = "language-binding")]
impl AttachStylingContext {
    fn for_parent_of(_element: &StyledElement) -> Self {
        Self::default()
    }

    fn come_to(&mut self, element: &StyledElement) {
        let above = element.surroundings();
        if self.above.as_ref().is_none_or(|known| !Rc::ptr_eq(known, &above)) {
            *self = Self { above: Some(above), hosts: OnceCell::new() };
        }
    }

    fn has_hosts(&self, _element: &StyledElement) -> bool {
        self.above.as_ref().is_some_and(|above| above.has_hosts())
    }

    /// The hosts above the element that have rules, the outermost first.
    fn hosts(&self, _element: &StyledElement) -> &[StyleHostRef] {
        self.hosts.get_or_init(|| self.above.as_ref().map(|above| above.hosts()).unwrap_or_default())
    }

    fn theme(&self, element: &StyledElement) -> Option<Ref<ControlTheme>> {
        self.above.as_ref().and_then(|above| element.surrounding_theme(above))
    }

    /// Each element has its own record: nothing is put aside.
    fn go_below(&mut self, _element: &StyledElement, _has_own_resources: bool, _is_plain: bool) -> [(); 0] {
        []
    }

    fn come_back(&mut self, _above: [(); 0]) {}
}

crate::ferro_thread_local! {
    /// The last of the subtrees that leave their tree now, one inside the notifications of another.
    static LEAVING: Cell<*const Leaving> = const { Cell::new(std::ptr::null()) };
}

/// How many subtrees leave their trees now, on all threads, and may ask for their layout together: nobody looks for one of the thread where there is none.
static SUBTREES_LEAVING: AtomicU32 = AtomicU32::new(0);

#[cfg(all(test, not(feature = "language-binding")))]
crate::ferro_thread_local! {
    /// The elements whose children were walked over to have them forget their scopes.
    pub(crate) static SCOPE_WALKS: Cell<u32> = const { Cell::new(0) };
    /// A subtree that leaves forgets its scopes before anything else happens, as one does that stays in a tree and has another parent.
    pub(crate) static FORGETS_AT_ONCE: Cell<bool> = const { Cell::new(false) };
    /// How many elements at a time might stay when their subtree leaves, at most.
    pub(crate) static MOST_STAYING: Cell<usize> = const { Cell::new(0) };
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// Each element of a subtree that leaves goes to the layout manager itself.
    pub(crate) static QUEUED_APART: Cell<bool> = const { Cell::new(false) };
}

/// A subtree that leaves its tree, and what all its elements would do each for itself.
///
/// They keep the scope of the styles there ([`StyledElement::style_scope`]) until each is detached and forgets it, so nobody walks over them before
/// that only to have it forgotten. No element answers with the scope that it keeps meanwhile, or keeps another one: who asks has the hosts looked for.
/// What inherits from the subtree and stays in a tree, as the content of a presenter that leaves alone, forgets its scope at the end.
///
/// Each is to be measured where it goes, and asks the layout manager of the tree it is in still ([`queue`](Self::queue)).
pub(crate) struct Leaving {
    before: Cell<*const Leaving>,
    /// The elements may keep the scope still.
    #[cfg(not(feature = "language-binding"))]
    keeps_scopes: Cell<bool>,
    #[cfg(not(feature = "language-binding"))]
    staying: RefCell<smallvec::SmallVec<[Ref<StyledElement>; 2]>>,
    /// The tree of the first element that asked to be measured, where the renderer can wait for the next layout pass (`IRenderer::waits_for_layout`).
    layout: OnceCell<Option<Rc<dyn IPresentationSource>>>,
    /// It is among `SUBTREES_LEAVING`: not any more where each element goes to the layout manager itself.
    is_counted: Cell<bool>,
}

/// The end of a [`Leaving`].
struct Left<'a>(&'a Leaving);

impl Leaving {
    #[inline]
    fn new() -> Self {
        Self {
            before: Cell::new(std::ptr::null()),
            #[cfg(not(feature = "language-binding"))]
            keeps_scopes: Cell::new(false),
            #[cfg(not(feature = "language-binding"))]
            staying: RefCell::default(),
            layout: OnceCell::new(),
            is_counted: Cell::new(true),
        }
    }

    /// `_top` has no parent from here on, and is detached before the answer goes, with what is below it. `_keeps_scopes`: it had a scope. Where it had none
    /// what is below it and has one from elsewhere forgets it where it is detached, and so it does where nobody inherits from the element, which leaves alone.
    #[inline]
    fn begin(&self, _top: &StyledElement, _keeps_scopes: bool) -> Left<'_> {
        #[cfg(all(test, not(feature = "language-binding")))]
        let _keeps_scopes = _keeps_scopes && !(FORGETS_AT_ONCE.get() && { _top.forget_scopes_below(); true });
        #[cfg(not(feature = "language-binding"))]
        if _keeps_scopes {
            self.keeps_scopes.set(true);
            engine::scopes_are_left(true);
        }
        self.before.set(LEAVING.with(|last| last.replace(self)));
        SUBTREES_LEAVING.fetch_add(1, Ordering::Relaxed);
        Left(self)
    }

    /// Has the element measured where it goes, as the layout manager of the tree it leaves does that is asked for it. The first of a subtree that asks goes
    /// the whole way: to that manager, which checks it, and to the renderer. The others in the same tree take their places in the queue of the manager.
    /// Returns false where the element is to go the whole way: each does in a window with a layout manager or a renderer of a program.
    #[inline]
    pub(crate) fn queue(element: &Layoutable) -> bool {
        SUBTREES_LEAVING.load(Ordering::Relaxed) != 0 && Self::queue_with_others(element)
    }

    fn queue_with_others(element: &Layoutable) -> bool {
        #[cfg(test)]
        if QUEUED_APART.get() {
            return false;
        }
        // SAFETY: a subtree that leaves is in the list from `begin` until the end of `Left`, which borrows it.
        let Some(last) = (unsafe { LEAVING.with(Cell::get).as_ref() }) else { return false };
        // SAFETY: nothing runs before it is compared, or a handle to it is made.
        let Some(source) = (unsafe { element.presentation_source_unheld() }) else { return true };
        match last.layout.get() {
            Some(Some(known)) if Rc::ptr_eq(known, source) => {
                known.layout_and_renderer().is_some_and(|(manager, _)| manager.queue_left(element))
            }
            Some(_) => false,
            None => {
                let source = source.clone();
                let waits = source.layout_and_renderer().is_some_and(|(_, renderer)| renderer.waits_for_layout());
                if last.layout.set(waits.then_some(source)).is_ok() && !waits {
                    last.is_not_counted();
                }
                false
            }
        }
    }

    fn is_not_counted(&self) {
        if self.is_counted.replace(false) {
            SUBTREES_LEAVING.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

#[cfg(not(feature = "language-binding"))]
impl Leaving {
    /// The element was detached, and those of its subtree with it: another one that inherits from it may stay ([`may_stay`](Self::may_stay)).
    fn note_who_stays(element: &StyledElement) {
        // SAFETY: as in `queue_with_others`.
        let last = unsafe { LEAVING.with(Cell::get).as_ref() }.filter(|last| last.keeps_scopes.get());
        element.for_each_inheritance_child(|child| {
            if let Some(child) = child.downcast_ref::<StyledElement>().filter(|child| child.style_scope.get() != 0) {
                match last {
                    Some(last) => last.may_stay(child),
                    // A program told the elements itself, with what it was told before.
                    None => element.forget_scopes_below(),
                }
            }
        });
    }

    /// Most that may stay are detached a little later, as what is in a control after its presenter. These have no scope any more and go from the list when
    /// the next one comes: a page keeps no more at a time than its controls are deep in each other.
    fn may_stay(&self, element: &StyledElement) {
        loop {
            let mut staying = self.staying.borrow_mut();
            if staying.last().is_none_or(|last| last.style_scope.get() != 0) {
                staying.push(element.to_ref());
                #[cfg(test)]
                MOST_STAYING.set(MOST_STAYING.get().max(staying.len()));
                return;
            }
            let detached = staying.pop();
            drop(staying);
            // The last reference to an element runs what a program does at its end.
            drop(detached);
        }
    }

    /// Those that kept a scope are detached and have forgotten it, but for `staying`; a subtree in whose notifications this one left may keep some still.
    fn end(&self, mut before: *const Leaving) {
        // SAFETY: as in `queue_with_others`.
        while let Some(one) = unsafe { before.as_ref() }.filter(|one| !one.keeps_scopes.get()) {
            before = one.before.get();
        }
        engine::scopes_are_left(!before.is_null());
        for element in self.staying.take() {
            if element.style_scope.replace(0) != 0 {
                element.forget_scopes_below();
            }
        }
    }
}

impl Drop for Left<'_> {
    fn drop(&mut self) {
        let before = self.0.before.get();
        LEAVING.with(|last| last.set(before));
        self.0.is_not_counted();
        #[cfg(not(feature = "language-binding"))]
        if self.0.keeps_scopes.get() {
            self.0.end(before);
        }
    }
}

/// What is above the elements of a subtree that is attached, carried top-down across `StyledElement::on_attached_to_logical_tree_core`: what one finds
/// there, the next one at the same place has. It holds as long as nothing above changes ([`engine::Stamp`]), which a handler that runs meanwhile may do,
/// and is looked at anew then. An element that has another styling parent than the one the walk comes from looks for itself.
#[cfg(not(feature = "language-binding"))]
struct AttachStylingContext {
    /// When the walk last asked whether something changed, which it does below its first element, and how many changes it saw, from 1 on: what was found
    /// at another number may be another.
    at: Option<engine::Stamp>,
    seen: u32,
    place: Option<Place>,
    themes: Themes,
    /// The numbers given to [`Themes`].
    numbers: u32,
    /// The scope of the element that is attached now, and the hosts above it that have styles, the outermost first, with the scope they are of. Most
    /// elements are given what others of their scope were, and nobody asks for the hosts.
    scope: Option<u32>,
    hosts: Vec<StyleHostRef>,
    hosts_of: Option<u32>,
    has_found_hosts: bool,
    plain: engine::Plain,
}

/// The element whose children are attached now, by its address, and the scope of the styles at it.
#[cfg(not(feature = "language-binding"))]
struct Place {
    parent: *const StyledElement,
    scope: Option<u32>,
    seen: u32,
    /// The walk is in a notification of a subtree that leaves, which ends after it: nobody keeps a scope ([`Leaving`]).
    are_scopes_left: bool,
}

#[cfg(not(feature = "language-binding"))]
impl Place {
    fn of(parent: &StyledElement, seen: u32) -> Self {
        let scope = if engine::is_enabled() { parent.style_scope() } else { None };
        Self { parent, scope, seen, are_scopes_left: engine::are_scopes_left() }
    }

    #[inline]
    fn is_above(&self, element: &StyledElement) -> bool {
        // SAFETY: the walk is in the call of that element for its children (`go_below`, `come_back`), so it is alive.
        element.is_inheritance_parent(crate::Upcast::upcast(unsafe { &*self.parent }))
    }
}

/// The themes of the kinds of elements below the last element with resources. The number is that of no other, and 0 for none.
#[cfg(not(feature = "language-binding"))]
#[derive(Default)]
struct Themes {
    number: u32,
    seen: u32,
    found: rustc_hash::FxHashMap<usize, Option<Ref<ControlTheme>>>,
}

/// What a level of a subtree puts aside, to be put back after it, and how many changes there were before it.
#[cfg(not(feature = "language-binding"))]
struct Level {
    seen: u32,
    above: Above,
}

#[cfg(not(feature = "language-binding"))]
enum Above {
    /// The level has all that is above it: only the element is another.
    Same(*const StyledElement),
    Other(Option<Place>, Option<Themes>),
}

#[cfg(not(feature = "language-binding"))]
impl AttachStylingContext {
    fn for_parent_of(_element: &StyledElement) -> Self {
        Self {
            at: None,
            seen: 1,
            place: None,
            themes: Themes::default(),
            numbers: 0,
            scope: None,
            hosts: Vec::new(),
            hosts_of: None,
            has_found_hosts: false,
            plain: engine::Plain::default(),
        }
    }

    /// Asks whether something above changed since the last time.
    #[inline]
    fn look(&mut self) {
        let now = engine::Stamp::now();
        if self.at.replace(now).is_some_and(|before| before != now) {
            self.seen += 1;
            self.plain = engine::Plain::default();
        }
    }

    /// Whether the walk is below its first element, so that others come after the one that is attached now.
    #[inline]
    fn is_below(&self) -> bool {
        self.place.is_some()
    }

    /// Whether the last element like this one had neither a theme nor a rule here. The element has the scope of its place then, for what is below it.
    #[inline]
    fn is_plain(&mut self, element: &StyledElement) -> bool {
        if !self.is_below() {
            return false;
        }
        self.look();
        let Some(place) = self.place.as_ref().filter(|place| place.seen == self.seen) else { return false };
        let Some(scope) = place.scope else { return false };
        if !place.is_above(element) || !self.plain.has(element, scope, self.themes.number) {
            return false;
        }
        element.keep_scope(scope, place.are_scopes_left);
        true
    }

    /// The element has no theme, and there is no rule for its kind here.
    fn keep_plain(&mut self, element: &StyledElement) {
        self.look();
        let is_here = self.themes.seen == self.seen && self.place.as_ref().is_some_and(|place| place.seen == self.seen && place.is_above(element));
        // What is found for it, the next one like it has: a root does not ask at its place, and a theme may be the one its class has by default.
        let is_like_others = || {
            !element.may_have_resources() && !element.is_logical_root() && StyledElement::theme_property().get_default_value_for(element).is_none()
        };
        if let Some(scope) = self.scope.filter(|_| is_here && is_like_others()) {
            self.find_hosts(element);
            self.plain.add(element, scope, self.themes.number, &self.hosts);
        }
    }

    /// Finds the scope of the styles above the element.
    fn come_to(&mut self, element: &StyledElement) {
        if self.is_below() {
            self.look();
        }
        let seen = self.seen;
        self.scope = match self.place.as_mut().filter(|place| place.is_above(element)) {
            Some(place) => {
                if place.seen != seen {
                    // SAFETY: as in `Place::is_above`.
                    *place = Place::of(unsafe { &*place.parent }, seen);
                }
                place.scope
            }
            None => element.scope_above(),
        };
        self.has_found_hosts = self.scope.is_some() && self.scope == self.hosts_of;
    }

    #[inline]
    fn has_hosts(&mut self, element: &StyledElement) -> bool {
        match self.scope {
            Some(scope) => !engine::is_empty_scope(scope),
            None => !self.hosts(element).is_empty(),
        }
    }

    #[inline]
    fn hosts(&mut self, element: &StyledElement) -> &[StyleHostRef] {
        self.find_hosts(element);
        &self.hosts
    }

    /// Finds the hosts above the element that is attached now, those of the last one where they are the same.
    fn find_hosts(&mut self, element: &StyledElement) {
        if self.has_found_hosts {
            return;
        }
        self.hosts.clear();
        let mut host = element.styling_parent();
        while let Some(current) = host {
            host = current.styling_parent();
            if current.is_styles_initialized() && current.styles().count() > 0 {
                self.hosts.push(current);
            }
        }
        self.hosts.reverse();
        self.hosts_of = self.scope;
        self.has_found_hosts = true;
    }

    fn new_themes(&mut self) -> Themes {
        self.numbers += 1;
        Themes { number: self.numbers, seen: self.seen, found: Default::default() }
    }

    fn theme(&mut self, element: &StyledElement) -> Option<Ref<ControlTheme>> {
        if !self.place.as_ref().is_some_and(|place| place.is_above(element)) {
            return element.find_implicit_theme();
        }
        self.look();
        if self.themes.seen != self.seen {
            self.themes = self.new_themes();
        }
        let key = element.style_key() as *const TypeInfo as usize;
        if let Some(known) = self.themes.found.get(&key) {
            return known.clone();
        }
        // The theme may be made by the lookup, and what makes it may change a resource: it is that of the element then, and of nobody else.
        let found = element.find_implicit_theme();
        self.look();
        if self.themes.seen == self.seen {
            self.themes.found.insert(key, found.clone());
        }
        found
    }

    /// `is_plain`: the element was just found to be so. What changed since then is seen where the next element is looked at.
    fn go_below(&mut self, element: &StyledElement, has_own_resources: bool, is_plain: bool) -> Level {
        if !is_plain {
            self.look();
        }
        let seen = self.seen;
        let here = self.place.as_mut().filter(|place| place.seen == seen && (is_plain || place.is_above(element)));
        let is_here = here.is_some();
        if let Some(place) = here {
            // Without styles and resources of its own, what is below it has what is above it.
            if let Some(scope) = place.scope.filter(|_| !element.may_have_resources() && !element.is_logical_root()) {
                if !is_plain {
                    element.keep_scope(scope, place.are_scopes_left);
                }
                return Level { seen, above: Above::Same(std::mem::replace(&mut place.parent, std::ptr::from_ref(element))) };
            }
        }
        // What is below an element without resources has the themes that are above the element, where those are known.
        let themes = (has_own_resources || !is_here).then(|| {
            let below = self.new_themes();
            std::mem::replace(&mut self.themes, below)
        });
        Level { seen, above: Above::Other(self.place.replace(Place::of(element, seen)), themes) }
    }

    fn come_back(&mut self, level: Level) {
        // Looked at anew below an element that may be somewhere else since.
        let is_other = self.seen != level.seen;
        match level.above {
            Above::Same(parent) => {
                if let Some(place) = &mut self.place {
                    place.parent = parent;
                    if is_other {
                        place.seen = 0;
                    }
                }
            }
            Above::Other(place, themes) => {
                self.place = place;
                if let Some(themes) = themes {
                    self.themes = themes;
                    return;
                }
            }
        }
        if is_other {
            self.themes = Themes::default();
        }
    }
}
