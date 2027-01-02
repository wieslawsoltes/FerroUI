use super::activators::IStyleActivator;
use super::engine::compile::{Matched, Open};
use super::{
    empty_styles, ControlTheme, DuplicateSetterError, IStyle, Selector, Setter, SetterBase, Style, StyleChildren, StyleInstance,
    ThemeVariant,
};
use crate::metadata::{from_markup_value, IAddChild};
use crate::controls::{
    IResourceNode, IResourceProvider, ResourceDictionary, ResourceHostRef, ResourceKey, ResourceValue,
    ResourcesChangedEventArgs, WeakResourceHost,
};
use crate::property_store::{FrameType, IValueEntry, SharedEntries, ValueFrame};
use crate::reactive::{Disposable, IDisposable};
use crate::animation::IAnimation;
use crate::collections::FerroList;
use crate::utilities::{HandlerList, OptionCell};
use crate::{ferro_class, BoxedValue, FerroObject, FerroObjectImpl, ObjectType, Ref, StyledElement, Upcast, WeakRef};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

/// Base class for [`Style`](super::Style), [`ControlTheme`](super::ControlTheme)
/// and [`ContainerQuery`](super::ContainerQuery).
#[repr(C)]
pub struct StyleBase {
    base: FerroObject,
    owner: RefCell<Option<WeakResourceHost>>,
    children: OnceCell<StyleChildren>,
    resources: RefCell<Option<Ref<ResourceDictionary>>>,
    setters: OnceCell<FerroList<Rc<dyn SetterBase>>>,
    animations: OnceCell<FerroList<Rc<dyn IAnimation>>>,
    // Shared style instances are cached per frame type. Most styles only ever have a single shared instance,
    // so a plain field serves that case, upgraded lazily to an array indexed by frame type when a second type is shared.
    shared_instance: RefCell<Option<Rc<StyleInstance>>>,
    shared_instance_type: Cell<FrameType>,
    shared_instances: RefCell<Option<Box<[Option<Rc<StyleInstance>>; 3]>>>,
    parent: RefCell<Option<WeakRef<StyleBase>>>,
    owner_changed: HandlerList<dyn Fn()>,
    /// What the setters come to, made when the style is first instanced.
    plan: RefCell<Option<Rc<SetterPlan>>>,
    /// Gives the style its setters and animations when they are first needed.
    source: OptionCell<Rc<dyn StyleSource>>,
    /// Whether the engine made something of the style.
    known: super::engine::Known,
    rule: OptionCell<Weak<super::engine::Rule>>,
    has_rules: Cell<bool>,
}

/// The setters of a style: the entries all its instances share, and the setters that are instanced for each element.
struct SetterPlan {
    /// The list this was made from: a change makes another one.
    list: Rc<Vec<Rc<dyn SetterBase>>>,
    version: u32,
    entries: SharedEntries,
    others: Vec<Rc<dyn SetterBase>>,
}

/// Where a style has its setters and animations from while they are not needed: a function that adds them, or a table that
/// the nested styles and the selector are in too (`style_table`).
pub(super) trait StyleSource {
    /// Gives `style` its setters and animations.
    fn load(&self, style: &StyleBase);

    fn has_setters(&self) -> bool {
        true
    }

    /// What says whether a style has a setter or an animation without making them, where the source knows it.
    #[cfg(feature = "language-binding")]
    fn has_any(&self) -> Option<fn(&StyleBase) -> bool> {
        None
    }

    /// Whether the style asks the source again when it has its setters.
    fn stays(&self) -> bool {
        false
    }

    fn has_nested(&self) -> bool {
        false
    }

    /// The nested styles, as objects from now on.
    fn nested(&self, style: &StyleBase) -> Vec<Rc<dyn IStyle>> {
        let _ = style;
        Vec::new()
    }

    /// Visits the nested styles that are objects.
    fn made(&self, visit: &mut dyn FnMut(&Ref<Style>)) {
        let _ = visit;
    }

    fn selector(&self) -> Option<Selector> {
        None
    }

    /// The style was given another selector.
    fn selector_changed(&self) {}

    /// Gives `found` the styles nested in `theme`, at any depth, that match `element` or may, in the order they are applied
    /// in: the condition, and whether an instance may be given to other elements. `None` where the objects have to be asked.
    fn matching(&self, theme: &ControlTheme, element: &StyledElement, found: &mut Found<'_>) -> Option<Result<(), Open>> {
        let _ = (theme, element, found);
        None
    }
}

/// What is told of a nested style that matches ([`StyleSource::matching`]).
pub(super) type Found<'a> = dyn FnMut(&Style, Matched, bool) -> Result<(), Open> + 'a;

/// A function that adds the setters and animations of a style.
struct AddSetters {
    add: Rc<dyn Fn(&StyleBase)>,
    #[cfg(feature = "language-binding")]
    has_any: Option<fn(&StyleBase) -> bool>,
}

impl StyleSource for AddSetters {
    fn load(&self, style: &StyleBase) {
        (self.add)(style)
    }

    #[cfg(feature = "language-binding")]
    fn has_any(&self) -> Option<fn(&StyleBase) -> bool> {
        self.has_any
    }
}

impl SetterPlan {
    fn new(list: Rc<Vec<Rc<dyn SetterBase>>>) -> Self {
        let version = super::setter::setters_version();
        let mut entries: Vec<Rc<dyn IValueEntry>> = Vec::with_capacity(list.len());
        for setter in list.iter() {
            match setter.clone().shared_entry() {
                // A second setter for a property is the error that instancing it is.
                Some(entry) if !entries.iter().any(|known| known.property().id() == entry.property().id()) => entries.push(entry),
                // A frame has its entries in the order of the setters, which is the order their values are told in:
                // with a setter that is instanced for each element, all are.
                _ => {
                    let others = list.to_vec();
                    return Self { list, version, entries: Rc::new([]), others };
                }
            }
        }
        Self { list, version, entries: entries.into(), others: Vec::new() }
    }
}

ferro_class! {
    StyleBase: FerroObject, virtuals StyleBaseImpl: FerroObjectImpl {
        /// Sets the parent style. Called when the style is added to or
        /// removed from the children of another style; validates that the
        /// style can be nested in `parent`.
        fn set_parent(this, parent: Option<&Ref<StyleBase>>);
        /// A string describing the style: its selector, target type or
        /// query.
        fn to_display_string(this) -> String;
    }
}

crate::ferro_class_info!(StyleBase {
    interfaces: [Rc<dyn IStyle>, Rc<dyn IResourceProvider>, Rc<dyn IAddChild<BoxedValue>>],
});

/// Implements the child-adding contract (the untyped one: the child is any
/// object) for the style behind a class handle.
struct StyleBaseAddChild(Ref<StyleBase>);

impl IAddChild<BoxedValue> for StyleBaseAddChild {
    fn add_child(&self, child: BoxedValue) {
        self.0.add_child(&child)
    }

    fn reference_id(&self) -> usize {
        &*self.0 as *const StyleBase as usize
    }
}

impl From<Ref<StyleBase>> for Rc<dyn IAddChild<BoxedValue>> {
    fn from(value: Ref<StyleBase>) -> Self {
        Rc::new(StyleBaseAddChild(value))
    }
}

#[crate::ferro_override]
impl FerroObjectImpl for StyleBase {}

#[crate::ferro_override]
impl StyleBaseImpl for StyleBase {
    fn set_parent(this: &Self, parent: Option<&Ref<StyleBase>>) {
        // The style leaves the theme it was nested in; the collection it is added to reports
        // the change to the theme it joins.
        this.structure_changed();
        this.known.touched();
        *this.parent.borrow_mut() = parent.map(Ref::downgrade);
    }

    fn to_display_string(this: &Self) -> String {
        this.get_type().name().to_string()
    }
}

impl StyleBase {
    /// Creates the class data; see [`FerroObject::construct`].
    pub fn construct() -> Self {
        Self {
            base: FerroObject::construct(),
            owner: RefCell::new(None),
            children: OnceCell::new(),
            resources: RefCell::new(None),
            setters: OnceCell::new(),
            animations: OnceCell::new(),
            shared_instance: RefCell::new(None),
            shared_instance_type: Cell::new(FrameType::Style),
            shared_instances: RefCell::new(None),
            parent: RefCell::new(None),
            owner_changed: HandlerList::new(),
            plan: RefCell::new(None),
            source: OptionCell::new(),
            known: Default::default(),
            rule: OptionCell::new(),
            has_rules: Cell::new(false),
        }
    }

    #[inline]
    pub(super) fn known(&self) -> &super::engine::Known {
        &self.known
    }

    /// The rule the engine made of the style, the first of those that hold.
    #[inline]
    pub(super) fn rule(&self) -> &OptionCell<Weak<super::engine::Rule>> {
        &self.rule
    }

    /// Rules were made of the setters and animations, or none as there are none: a change of their lists is one of a setter from now on.
    pub(super) fn note_rules(&self) {
        if !self.has_rules.replace(true) {
            self.setters.get().into_iter().for_each(FerroList::note_rules);
            self.animations.get().into_iter().for_each(FerroList::note_rules);
        }
    }

    #[doc(hidden)]
    pub fn has_animations(&self) -> bool {
        self.animations.get().is_some_and(|animations| !animations.is_empty())
    }

    #[doc(hidden)]
    pub fn has_resources(&self) -> bool {
        self.resources.borrow().as_ref().is_some_and(|r| r.has_resources())
    }

    /// Has `source` add the setters and animations of the style when they are first needed: when the style matches an
    /// element, or when somebody asks for them. A style that never matches makes none.
    pub fn set_setters_source(&self, source: Rc<dyn Fn(&StyleBase)>) {
        self.set_added(AddSetters {
            add: source,
            #[cfg(feature = "language-binding")]
            has_any: None,
        });
    }

    /// As [`set_setters_source`](Self::set_setters_source), for a source that says with `has_any` whether the style has a
    /// setter or an animation, so that one without any changes nothing where it is added.
    #[cfg(feature = "language-binding")]
    pub fn set_known_setters_source(&self, source: Rc<dyn Fn(&StyleBase)>, has_any: fn(&StyleBase) -> bool) {
        self.set_added(AddSetters { add: source, has_any: Some(has_any) });
    }

    fn set_added(&self, source: AddSetters) {
        if self.source().is_some() {
            // A table has more than setters, and stays. The style has its setters from now on, and these as well.
            self.load_setters();
            return source.load(self);
        }
        self.source.set(Some(Rc::new(source)));
        // Setters made anew: the instance that elements share has those from before.
        *self.shared_instance.borrow_mut() = None;
        *self.shared_instances.borrow_mut() = None;
        self.known.touched();
    }

    /// Has the style its setters, and what else it gives, from `source`: a style that has nothing yet.
    pub(super) fn set_source(&self, source: Rc<dyn StyleSource>) {
        self.source.set(Some(source));
    }

    #[inline]
    pub(super) fn source(&self) -> Option<&dyn StyleSource> {
        // SAFETY: one that stays is never taken or replaced, and only what stays is asked twice.
        unsafe { self.source.peek() }.map(|source| &**source).filter(|source| source.stays())
    }

    /// The style is nested in `parent`, whose source gives it `source`.
    pub(super) fn nest_in(&self, parent: &StyleBase, source: Rc<dyn StyleSource>) {
        self.set_source(source);
        *self.parent.borrow_mut() = Some(parent.to_ref().downgrade());
        self.known.join(parent.known.list());
        self.has_rules.set(true);
    }

    /// Whether the style may have more than was made of it.
    #[inline]
    pub(super) fn has_source(&self) -> bool {
        self.source.is_some()
    }

    #[inline]
    pub(crate) fn load_setters(&self) {
        if self.source.is_some() {
            self.load_from_source();
        }
    }

    fn load_from_source(&self) {
        if let Some(source) = self.source() {
            if self.setters.get().is_none() {
                source.load(self);
            }
        } else if let Some(source) = self.source.take() {
            source.load(self);
        }
    }

    /// The setters of the style, for a source that knows all of them.
    pub(super) fn begin_setters(&self, setters: Vec<Rc<dyn SetterBase>>) {
        let list = FerroList::from_items(setters);
        if self.has_rules.get() {
            list.note_rules();
        }
        let _ = self.setters.set(list);
    }

    fn setter_plan(&self) -> Rc<SetterPlan> {
        let list = self.setters.get().map(FerroList::snapshot).unwrap_or_default();
        if let Some(known) = &*self.plan.borrow() {
            let is_same = Rc::ptr_eq(&known.list, &list) || list.is_empty() && known.list.is_empty();
            if is_same && known.version == super::setter::setters_version() {
                return known.clone();
            }
        }
        let plan = Rc::new(SetterPlan::new(list));
        *self.plan.borrow_mut() = Some(plan.clone());
        plan
    }

    /// The children of the style.
    pub fn children(&self) -> StyleChildren {
        let begin = || {
            let nested = self.source().filter(|source| source.has_nested()).map(|source| source.nested(self));
            StyleChildren::with(self.to_ref().downgrade(), nested.unwrap_or_default())
        };
        self.children.get_or_init(begin).clone()
    }

    /// Visits the nested styles that are objects.
    #[inline]
    pub(super) fn made_children(&self, visit: &mut dyn FnMut(&dyn IStyle)) {
        // Most styles have none, and every style of a list comes by here.
        if self.children.get().is_some() || self.source.is_some() {
            self.visit_made_children(visit);
        }
    }

    #[inline(never)]
    fn visit_made_children(&self, visit: &mut dyn FnMut(&dyn IStyle)) {
        match (self.children.get(), self.source()) {
            (Some(children), _) => children.snapshot().iter().for_each(|child| visit(&**child)),
            (None, Some(source)) => source.made(&mut |style| visit(&StyleBaseHandle(style.clone().upcast()))),
            _ => {}
        }
    }

    /// The owner of the style: the resource host whose styles collection the
    /// style, or an ancestor of it, was added to.
    pub fn owner(&self) -> Option<ResourceHostRef> {
        let owner = self.owner.borrow().clone();
        owner.and_then(|o| o.upgrade())
    }

    fn set_owner(&self, value: Option<&ResourceHostRef>) {
        let old = self.owner();
        if old.as_ref() != value {
            *self.owner.borrow_mut() = value.map(ResourceHostRef::downgrade);
            if !self.owner_changed.is_empty() {
                for (_, handler) in self.owner_changed.snapshot().iter() {
                    handler();
                }
            }
        }
    }

    /// Raised when the owner of the style changes.
    pub fn owner_changed(&self, handler: impl Fn() + 'static) -> Rc<dyn IDisposable> {
        self.subscribe_owner_changed(Rc::new(handler))
    }

    fn subscribe_owner_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        let token = self.owner_changed.add(handler);
        let weak = self.to_ref().downgrade();
        Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.owner_changed.remove(token);
            }
        })
    }

    /// The parent style, if the style is a nested style.
    pub fn parent(&self) -> Option<Ref<StyleBase>> {
        let parent = self.parent.borrow();
        parent.as_ref().and_then(WeakRef::upgrade)
    }

    /// The dictionary of style resources.
    pub fn resources(&self) -> Ref<ResourceDictionary> {
        if let Some(resources) = &*self.resources.borrow() {
            return resources.clone();
        }
        let resources = ResourceDictionary::new();
        self.set_resources(resources.clone());
        resources
    }

    pub fn set_resources(&self, value: Ref<ResourceDictionary>) {
        let had_resources = self.resources.borrow().as_ref().is_some_and(|r| r.has_resources());

        *self.resources.borrow_mut() = Some(value.clone());

        if let Some(owner) = self.owner() {
            value.add_owner(&owner);

            if had_resources || value.has_resources() {
                owner.notify_hosted_resources_changed(ResourcesChangedEventArgs::create());
            }
        }
    }

    /// The style's setters. The list is returned by handle: clones refer
    /// to the same list.
    pub fn setters(&self) -> FerroList<Rc<dyn SetterBase>> {
        self.load_setters();
        self.setters.get_or_init(|| self.new_list()).clone()
    }

    fn new_list<T: Clone + 'static>(&self) -> FerroList<T> {
        let list = FerroList::new();
        if self.has_rules.get() {
            list.note_rules();
        }
        list
    }

    /// Adds a setter to the style.
    pub fn add_setter(&self, setter: Rc<dyn SetterBase>) {
        self.setters().add(setter);
    }

    /// Removes all setters from the style.
    pub fn clear_setters(&self) {
        self.load_setters();
        if let Some(setters) = self.setters.get() {
            setters.clear();
        }
    }

    /// Adds a setter to the style.
    pub fn add(&self, setter: Rc<dyn SetterBase>) {
        self.add_setter(setter)
    }

    /// The style's animations. The list is returned by handle: clones
    /// refer to the same list.
    pub fn animations(&self) -> FerroList<Rc<dyn IAnimation>> {
        self.load_setters();
        self.animations.get_or_init(|| self.new_list()).clone()
    }

    /// Adds an animation to the style: it runs on every control the style
    /// applies to, while the style is active.
    pub fn add_animation(&self, animation: impl Into<Rc<dyn IAnimation>>) {
        self.animations().add(animation.into());
    }

    /// Removes all animations from the style.
    pub fn clear_animations(&self) {
        self.load_setters();
        if let Some(animations) = self.animations.get() {
            animations.clear();
        }
    }

    /// Adds an untyped child: a setter is added to the setters, a style to
    /// the child styles. Panics for anything else.
    pub fn add_child(&self, child: &BoxedValue) {
        if let Some(setter) = child.downcast_ref::<Rc<Setter>>() {
            let setter: Rc<dyn SetterBase> = setter.clone();
            self.setters().add(setter);
            return;
        }
        let untyped = Some(child.clone());
        if let Some(setter) = from_markup_value::<Rc<dyn SetterBase>>(&untyped) {
            self.setters().add(setter);
        } else if let Some(style) = from_markup_value::<Rc<dyn IStyle>>(&untyped) {
            self.children().add(style);
        } else {
            crate::refuse!(State, return, "Cannot add {} to a style.", child.type_name());
        }
    }

    /// Adds a child style.
    pub fn add_style(&self, style: impl Into<Rc<dyn IStyle>>) {
        self.children().add(style)
    }

    /// Whether `parent` is the parent style of the style.
    pub(super) fn is_child_of(&self, parent: &StyleBase) -> bool {
        self.parent.borrow().as_ref().is_some_and(|weak| weak.points_at(parent))
    }

    /// The nested styles of the control theme the style is part of changed in what a plan of
    /// the theme is made from (`theme_candidates`): a collection of nested styles, a selector,
    /// a parent. A style that is in no theme reports nothing.
    pub(super) fn structure_changed(&self) {
        /// More than the depth a plan follows, so every style of a plan reaches its theme.
        const MAX_ANCESTORS: usize = 64;
        if let Some(theme) = self.downcast_ref::<super::ControlTheme>() {
            return theme.plans_changed();
        }
        let Some(mut current) = self.parent() else { return };
        for _ in 0..MAX_ANCESTORS {
            if let Some(theme) = current.downcast_ref::<super::ControlTheme>() {
                return theme.plans_changed();
            }
            let Some(parent) = current.parent() else { return };
            current = parent;
        }
    }

    #[inline]
    #[doc(hidden)]
    pub fn has_children(&self) -> bool {
        match self.children.get() {
            Some(children) => !children.is_empty(),
            None => self.source.is_some() && self.source().is_some_and(StyleSource::has_nested),
        }
    }

    #[inline]
    pub(crate) fn has_setters_or_animations(&self) -> bool {
        self.setters.get().is_some_and(|s| !s.is_empty())
            || self.animations.get().is_some_and(|a| !a.is_empty())
            || self.source.is_some() && self.source_has_setters()
    }

    /// Whether elements get something from the style, for one that is added: where a source has the setters it is asked
    /// that alone, and they stay unmade. A style that may match an element has its setters made instead, and is told when they change.
    pub(crate) fn has_any(&self) -> bool {
        #[cfg(feature = "language-binding")]
        if let Some(has_any) = self.source.with(|source| source.and_then(|source| source.has_any())) {
            return has_any(self);
        }
        self.has_setters_or_animations()
    }

    fn source_has_setters(&self) -> bool {
        self.source().is_none_or(|source| self.setters.get().is_none() && source.has_setters())
    }

    #[doc(hidden)]
    pub fn resource_key_variance(&self, key: &ResourceKey) -> (bool, bool) {
        if let Some(resources) = self.resources.borrow().as_ref() {
            let (contains, varies) = resources.resource_key_variance(key);
            if varies {
                return (true, true);
            }
            if contains {
                return (true, false);
            }
        }
        if let Some(children) = self.children.get() {
            if !children.is_empty() {
                for child in children.snapshot().iter() {
                    let (contains, varies) = child.resource_key_variance((key,));
                    if varies {
                        return (true, true);
                    }
                    if contains {
                        return (true, false);
                    }
                }
            }
        }
        (false, false)
    }

    #[doc(hidden)]
    pub fn try_get_resource_with_variance(
        &self,
        key: &ResourceKey,
        theme_variant: Option<&ThemeVariant>,
    ) -> Option<(ResourceValue, bool)> {
        let mut saw_theme_dicts = false;
        let resources = self.resources.borrow().clone();
        if let Some(resources) = resources {
            if let Some((result, inv)) = resources.try_get_resource_with_variance(key, theme_variant) {
                return Some((result, inv));
            }
            saw_theme_dicts = resources.resource_key_variance(key).1;
        }

        if let Some(children) = self.children.get() {
            if !children.is_empty() {
                for child in children.snapshot().iter() {
                    if let Some((result, inv)) = child.try_get_resource_with_variance(key, theme_variant) {
                        return Some((result, inv && !saw_theme_dicts));
                    }
                    if !saw_theme_dicts && child.resource_key_variance((key,)).1 {
                        saw_theme_dicts = true;
                    }
                }
            }
        }

        None
    }

    /// Tries to find a resource in the style's resources and then in its
    /// child styles.
    pub fn try_get_resource(&self, key: &ResourceKey, theme_variant: Option<&ThemeVariant>) -> Option<ResourceValue> {
        let resources = self.resources.borrow().clone();
        if let Some(resources) = resources {
            if let Some(result) = resources.try_get_resource(key, theme_variant) {
                return Some(result);
            }
        }

        if let Some(children) = self.children.get() {
            if !children.is_empty() {
                for child in children.snapshot().iter() {
                    if let Some(result) = child.try_get_resource(key, theme_variant) {
                        return Some(result);
                    }
                }
            }
        }

        None
    }

    /// As [`try_attach_instance`](Self::try_attach_instance); a duplicate
    /// setter panics with the message of the error.
    #[allow(dead_code)]
    pub(crate) fn attach(
        &self,
        target: &StyledElement,
        activator: Option<Rc<dyn IStyleActivator>>,
        type_: FrameType,
        can_share_instance: bool,
    ) -> Rc<dyn ValueFrame> {
        match self.try_attach_instance(target, activator, type_, can_share_instance) {
            Ok(frame) => frame,
            Err(error) => panic!("{error}"),
        }
    }

    /// Instances the style on `target` and adds the instance to its value
    /// store. A style with two setters for the same property is an error:
    /// nothing is added to the value store then.
    pub(crate) fn try_attach_instance(
        &self,
        target: &StyledElement,
        activator: Option<Rc<dyn IStyleActivator>>,
        type_: FrameType,
        mut can_share_instance: bool,
    ) -> Result<Rc<dyn ValueFrame>, DuplicateSetterError> {
        self.load_setters();
        // Deviation (DEVIATIONS.md, Styling): an element that the style matches by its classes or its place never gets the
        // instance, always on, of another element that the style always matches.
        let shared = if can_share_instance && activator.is_none() { self.get_shared_instance(type_) } else { None };

        let instance = match shared {
            Some(instance) => instance,
            None => {
                crate::perf_count!(StyleInstancesCreated);
                can_share_instance &= activator.is_none();

                let plan = self.setter_plan();
                let instance = StyleInstance::new(self.to_ref().downgrade(), activator, type_, plan.entries.clone());

                instance.reserve(plan.others.len());
                for setter in plan.others.iter() {
                    let setter_instance = setter.clone().instance(&instance, target);
                    can_share_instance &= setter_instance.is_setter;
                    instance.try_add(setter_instance)?;
                }

                let animations = self.animations.get().map(FerroList::snapshot).unwrap_or_default();
                if !animations.is_empty() {
                    instance.add_animations(&animations);
                }

                if can_share_instance {
                    instance.make_shared();
                    self.set_shared_instance(type_, instance.clone());
                }

                instance
            }
        };

        crate::perf_count!(StyleInstancesAttached);
        target.values().add_frame(target, instance.clone());
        instance.apply_animations(target);
        Ok(instance)
    }

    fn get_shared_instance(&self, type_: FrameType) -> Option<Rc<StyleInstance>> {
        if let Some(instances) = &*self.shared_instances.borrow() {
            return instances[type_ as usize].clone();
        }

        if self.shared_instance_type.get() == type_ {
            self.shared_instance.borrow().clone()
        } else {
            None
        }
    }

    /// The entries of the instance that the style gives every element it always matches. The first of them has it made,
    /// and it stays: setters that come to the style later are not in it. `None` when some setter needs the element.
    pub(super) fn shared_entries(&self, type_: FrameType) -> Option<(SharedEntries, Rc<StyleInstance>)> {
        if let Some(instance) = self.get_shared_instance(type_) {
            let base = instance.base();
            let entries = (0..base.entry_count()).map(|at| base.get_entry(at)).collect();
            return Some((entries, instance));
        }
        let plan = self.setter_plan();
        if !plan.others.is_empty() {
            return None;
        }
        let instance = StyleInstance::new(self.to_ref().downgrade(), None, type_, plan.entries.clone());
        instance.make_shared();
        self.set_shared_instance(type_, instance.clone());
        Some((plan.entries.clone(), instance))
    }

    fn set_shared_instance(&self, type_: FrameType, instance: Rc<StyleInstance>) {
        if let Some(instances) = &mut *self.shared_instances.borrow_mut() {
            instances[type_ as usize] = Some(instance);
            return;
        }

        let mut shared = self.shared_instance.borrow_mut();
        match shared.take() {
            None => {
                *shared = Some(instance);
                self.shared_instance_type.set(type_);
            }
            Some(existing) => {
                let mut instances: Box<[Option<Rc<StyleInstance>>; 3]> = Box::new([None, None, None]);
                instances[self.shared_instance_type.get() as usize] = Some(existing);
                instances[type_ as usize] = Some(instance);
                *self.shared_instances.borrow_mut() = Some(instances);
            }
        }
    }

    /// Adds an owner to the style.
    pub fn add_owner(&self, owner: &ResourceHostRef) {
        if self.owner().is_some() {
            crate::refuse!(State, return, "The Style already has a parent.");
        }

        self.set_owner(Some(owner));
        let resources = self.resources.borrow().clone();
        if let Some(resources) = resources {
            resources.add_owner(owner);
        }
    }

    /// Removes the owner of the style.
    pub fn remove_owner(&self, owner: &ResourceHostRef) {
        if self.owner().as_ref() == Some(owner) {
            self.set_owner(None);
            let resources = self.resources.borrow().clone();
            if let Some(resources) = resources {
                resources.remove_owner(owner);
            }
        }
    }
}

/// The style and resource provider interfaces of a style object.
struct StyleBaseHandle(Ref<StyleBase>);

impl IResourceNode for StyleBaseHandle {
    fn reference_id(&self) -> *const () {
        let object: &FerroObject = (*self.0).upcast();
        object as *const FerroObject as *const ()
    }

    fn has_resources(&self) -> bool {
        self.0.has_resources()
    }

    fn try_get_resource(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        self.0.try_get_resource(key, theme)
    }

    fn resource_key_variance(&self, key: (&ResourceKey,)) -> (bool, bool) {
        self.0.resource_key_variance(key.0)
    }

    fn try_get_resource_with_variance(
        &self,
        key: &ResourceKey,
        theme: Option<&ThemeVariant>,
    ) -> Option<(ResourceValue, bool)> {
        self.0.try_get_resource_with_variance(key, theme)
    }
}

impl IResourceProvider for StyleBaseHandle {
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    fn owner(&self) -> Option<ResourceHostRef> {
        self.0.owner()
    }

    fn owner_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.0.subscribe_owner_changed(handler)
    }

    fn add_owner(&self, owner: &ResourceHostRef) {
        self.0.add_owner(owner)
    }

    fn remove_owner(&self, owner: &ResourceHostRef) {
        self.0.remove_owner(owner)
    }

    fn as_object(&self) -> Option<&FerroObject> {
        Some((*self.0).upcast())
    }
}

impl IStyle for StyleBaseHandle {
    fn indexed_style(&self) -> Option<&super::Style> {
        self.0.downcast_ref::<super::Style>()
    }

    fn children_for_target<'a>(&self, target: &'a crate::StyledElement) -> super::StyleCandidates<'a> {
        match self.0.has_children() {
            true => self.0.children().candidates(target),
            false => super::StyleCandidates::all(empty_styles()),
        }
    }

    fn children(&self) -> Rc<Vec<Rc<dyn IStyle>>> {
        match self.0.has_children() {
            true => self.0.children().snapshot(),
            false => empty_styles(),
        }
    }

    fn as_object(&self) -> Option<&FerroObject> {
        Some((*self.0).upcast())
    }

    fn as_resource_provider(&self) -> Option<&dyn IResourceProvider> {
        Some(self)
    }
}

impl From<Ref<StyleBase>> for Rc<dyn IResourceProvider> {
    fn from(value: Ref<StyleBase>) -> Self {
        Rc::new(StyleBaseHandle(value))
    }
}

impl From<&Ref<StyleBase>> for Rc<dyn IResourceProvider> {
    fn from(value: &Ref<StyleBase>) -> Self {
        Rc::new(StyleBaseHandle(value.clone()))
    }
}

impl<T: ObjectType + Upcast<StyleBase>> From<Ref<T>> for Rc<dyn IStyle> {
    fn from(value: Ref<T>) -> Self {
        Rc::new(StyleBaseHandle(value.upcast()))
    }
}

impl<T: ObjectType + Upcast<StyleBase>> From<&Ref<T>> for Rc<dyn IStyle> {
    fn from(value: &Ref<T>) -> Self {
        Rc::new(StyleBaseHandle(value.clone().upcast()))
    }
}
