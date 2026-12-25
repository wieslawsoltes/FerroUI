//! The run-time context of a document being built: the equivalent of the
//! context class the IL back end of the managed original generates for a
//! document (`IL/RuntimeContext.cs` of the compiler library, with the
//! members the framework language adds: `FerroXamlIlContextNameScopeField`,
//! `FerroXamlIlContextEagerParentStackProvider`).
//!
//! One implementation serves both back ends (docs/porting/xaml.md, 9.12
//! ruling 7): the interpreter of the run-time loader creates one per
//! `Build`, `Populate` and deferred content build, and Rust source generated
//! by the ahead-of-time compiler creates the same.
//!
//! The context is the service provider markup extensions, type converters
//! and constructors receive. It resolves its services in the order of the
//! generated `GetService`: the inner service provider, its own services
//! (root object, parent stack, type descriptor context, provide-value
//! target, URI context), the static providers of the document, and last the
//! parent service provider.

use std::any::{Any, TypeId};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

use smallvec::SmallVec;

use ferroui_base::controls::{INameScope, IThemeVariantProvider, ResourceKey, ResourceValue};
use ferroui_base::data::core::WeakValue;
use ferroui_base::metadata::{service, IServiceProvider, MarkupValue};
use ferroui_base::styling::{Setter, ThemeVariant};
use ferroui_base::{BoxedValue, FerroObject, FerroProperty, Ref, StyledElement};
use ferroui_controls::Control;

use crate::converters::ITypeDescriptorContext;
use crate::markup_extensions::StaticResourceExtension;
use crate::object_casts::{actual_theme_variant_of, actual_theme_variant_of_object, dictionary_variant_of, rc_of};
use crate::{FromXamlObject, IProvideValueTarget, IRootObjectProvider, IUriContext, ServiceProviderExtensions, XamlResourceNode};

use super::xaml_il_runtime_helpers::{is_resource_node, CapturedResourceNodes, DeferredCapture, DeferredParentServiceProvider};
use super::{
    IFerroXamlIlEagerParentStackProvider, IFerroXamlIlParentStackProvider, XamlIlRuntimeHelpers,
};

/// The services a context provides itself, in the order they are checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XamlIlContextService {
    RootObjectProvider,
    ParentStackProvider,
    TypeDescriptorContext,
    ProvideValueTarget,
    UriContext,
}

/// What the language configured the context to be: which services it
/// implements (the type mappings of the language that are set).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XamlIlContextDefinition {
    /// `RootObjectProvider` is mapped.
    pub root_object_provider: bool,
    /// `ParentStackProvider` is mapped: the context keeps the parent stack.
    pub parent_stack_provider: bool,
    /// `TypeDescriptorContext` is mapped.
    pub type_descriptor_context: bool,
    /// `ProvideValueTarget` is mapped: the context records the target object
    /// and target property.
    pub provide_value_target: bool,
    /// `UriContextProvider` is mapped.
    pub uri_context_provider: bool,
    /// `XmlNamespaceInfoProvider` is mapped: a document has a namespace
    /// information provider among its static providers.
    pub xml_namespace_info_provider: bool,
}

impl XamlIlContextDefinition {
    /// The own services of a context of this definition, in the order they
    /// are checked.
    pub fn own_services(&self) -> impl Iterator<Item = XamlIlContextService> {
        [
            (
                self.root_object_provider,
                XamlIlContextService::RootObjectProvider,
            ),
            (
                self.parent_stack_provider,
                XamlIlContextService::ParentStackProvider,
            ),
            (
                self.type_descriptor_context,
                XamlIlContextService::TypeDescriptorContext,
            ),
            (
                self.provide_value_target,
                XamlIlContextService::ProvideValueTarget,
            ),
            (self.uri_context_provider, XamlIlContextService::UriContext),
        ]
        .into_iter()
        .filter_map(|(enabled, service)| enabled.then_some(service))
    }
}

/// Maps the context onto service contracts: which handle type identifies
/// each service, and how the services of a parent service provider are
/// read. [`FrameworkContextServices`] maps onto the contracts of this
/// library; the interpreter's tests supply self-contained ones.
pub trait IXamlIlContextServices: 'static {
    /// The context as the service `service`, boxed for
    /// [`IServiceProvider::get_service`], if `service_type` is the handle
    /// type of that service.
    fn get_own_service(
        &self,
        context: &Rc<XamlIlContext>,
        service: XamlIlContextService,
        service_type: TypeId,
    ) -> Option<Rc<dyn Any>>;

    /// The root object of the root object provider of a parent service
    /// provider. `None` if the parent has no root object provider.
    fn get_parent_root_object(&self, parent: &Rc<dyn IServiceProvider>) -> Option<MarkupValue>;

    /// The parents of the parent stack provider of a parent service
    /// provider, nearest first. `None` if the parent has no parent stack
    /// provider.
    fn get_parent_stack(&self, parent: &Rc<dyn IServiceProvider>) -> Option<Vec<MarkupValue>>;
}

/// A provider that belongs to a document rather than to a context: the
/// namespace information provider, and whatever a language adds.
pub trait IStaticServiceProvider: 'static {
    /// The provider as the service `service_type`, if it is one (the
    /// requested type is assignable from the provider).
    fn get_static_service(&self, service_type: TypeId) -> Option<Rc<dyn Any>>;
}

struct ScopedStaticProvider {
    token: Rc<()>,
    provider: Rc<dyn IStaticServiceProvider>,
}

/// Restores the previous lexical service scope on normal return, errors and unwinding.
#[must_use = "Keep this guard alive for the lexical service scope"]
pub struct XamlStaticProviderScope {
    context: Weak<XamlIlContext>,
    token: Rc<()>,
}

impl Drop for XamlStaticProviderScope {
    fn drop(&mut self) {
        if let Some(context) = self.context.upgrade() {
            context.services_changed();
            let mut providers = context.scoped_static_providers.borrow_mut();
            if let Some(index) = providers
                .iter()
                .rposition(|entry| Rc::ptr_eq(&entry.token, &self.token))
            {
                providers.remove(index);
            }
        }
    }
}

/// One object of the parent stack.
struct Parent {
    /// Given when it is pushed: an id names the stack up to and including its entry, which cannot
    /// change while the entry is on the stack.
    id: u64,
    /// For each kind of [`XamlIlContext::for_stack`] whether the entry is one that kind looks at,
    /// found the first time it is asked.
    kinds: [Cell<Option<bool>>; STACK_KINDS],
    /// An object that is not in a box until somebody asks for the entry: nobody does for most
    /// elements of a template.
    element: Option<Ref<FerroObject>>,
    value: OnceCell<MarkupValue>,
}

impl Parent {
    fn value(&self) -> &MarkupValue {
        self.value.get_or_init(|| self.element.clone().map(super::compiled::boxed_element))
    }

    fn is_null(&self) -> bool {
        self.element.is_none() && self.value().is_none()
    }

    /// Whether resources are looked up in the entry, or in what is above it.
    fn is_resource_node(&self) -> bool {
        let known = self.kinds[RESOURCE_NODE].get();
        known.unwrap_or_else(|| {
            let is_element = self.element.as_ref().is_some_and(|object| object.is::<StyledElement>());
            let answer = is_element || self.value().as_ref().is_some_and(is_resource_node);
            self.kinds[RESOURCE_NODE].set(Some(answer));
            answer
        })
    }

    fn control(&self) -> Option<Ref<FerroObject>> {
        match &self.element {
            Some(object) => object.is::<Control>().then(|| object.clone()),
            None => <Ref<Control>>::from_xaml_object(self.value().as_ref()?).map(Ref::upcast),
        }
    }

    /// The entry, a resource node, as deferred content captures it.
    fn captured(&self) -> Option<WeakValue> {
        let handle = self.element.as_ref().and_then(|object| Some((object, object.get_type().handle()?)));
        match handle {
            Some((object, handle)) => Some(WeakValue::Object(object.downgrade(), handle)),
            None => self.value().as_ref().map(WeakValue::new),
        }
    }

    /// The entry as a resource node, if a resource can be found in it: not in an element that has got neither a dictionary nor
    /// styles. An element whose styles have a dictionary that only merges others says that it has no resources, and finds them.
    fn resource_node(&self) -> Option<XamlResourceNode> {
        if !self.is_resource_node() {
            return None;
        }
        let node = match &self.element {
            Some(object) if object.downcast_ref::<StyledElement>().is_some_and(|element| !may_answer(element)) => return None,
            Some(object) => XamlResourceNode::of_object(object),
            None => self.value().as_ref().and_then(XamlResourceNode::from_xaml_object),
        }?;
        match &node {
            XamlResourceNode::Element(element) if !may_answer(element) => None,
            _ => Some(node),
        }
    }
}

fn may_answer(element: &StyledElement) -> bool {
    element.may_have_resources() || ferroui_base::controls::resource_preview::is_active()
}

/// Where `{StaticResource}` looks for a resource in a context ([`XamlIlContext::resource_place`]).
pub(crate) struct ResourcePlace<'a> {
    /// The parents of the context in which a resource can be found, the nearest first.
    own: SmallVec<[XamlResourceNode; 2]>,
    /// Those around the context.
    outer: Option<&'a DeferredParentServiceProvider>,
    /// The theme variant resources are looked up for: the one of the target object, or else of the nearest dictionary.
    pub theme_variant: Option<ThemeVariant>,
    /// The property of the setter that is the target object.
    pub setter_property: Option<&'static FerroProperty>,
}

impl ResourcePlace<'_> {
    pub fn find(&self, key: &ResourceKey) -> Option<ResourceValue> {
        let variant = self.theme_variant.as_ref();
        let own = self.own.iter().find_map(|node| node.try_get_resource(key, variant));
        own.or_else(|| self.outer?.find_resource(key, variant))
    }
}

/// The objects of the parent stack that are not null, in its order, as the eager parent stack
/// provider hands them out: those of the first `covered` entries, the rest is added when somebody
/// asks. Handing it out shares it; a change copies it only while an enumeration still holds it.
#[derive(Default)]
struct DirectParents {
    covered: usize,
    list: Rc<Vec<BoxedValue>>,
}

/// The inner service provider of a context.
#[derive(Default)]
enum Inner {
    #[default]
    None,
    /// The one of the framework (`XamlIlRuntimeHelpers::create_inner_service_provider_v1`), made
    /// when somebody asks for the one service it offers.
    Framework,
    Given(Rc<dyn IServiceProvider>),
}

/// The run-time context: the state of one `Build`, `Populate` or deferred
/// content build, and the service provider handed to user code during it.
pub struct XamlIlContext {
    this: Weak<XamlIlContext>,
    definition: XamlIlContextDefinition,
    services: Rc<dyn IXamlIlContextServices>,
    root_object: RefCell<MarkupValue>,
    intermediate_root: RefCell<MarkupValue>,
    /// The intermediate root while nobody asked for it.
    intermediate_element: RefCell<Option<Ref<FerroObject>>>,
    parents: RefCell<SmallVec<[Parent; 6]>>,
    direct_parents: RefCell<DirectParents>,
    parent_service_provider: Option<Rc<dyn IServiceProvider>>,
    inner_service_provider: RefCell<Inner>,
    static_providers: Rc<[Rc<dyn IStaticServiceProvider>]>,
    scoped_static_providers: RefCell<Vec<ScopedStaticProvider>>,
    /// The provide-value target object that was set; without one it is the last object of the
    /// parent stack.
    target_object: RefCell<Option<MarkupValue>>,
    target_property: RefCell<MarkupValue>,
    base_uri: RefCell<Option<Rc<url::Url>>>,
    /// A context has one or two.
    extensions: RefCell<SmallVec<[(TypeId, Rc<dyn Any>); 2]>>,
    /// The last id given to a pushed entry.
    last_parent_id: Cell<u64>,
    /// The pops of the parent stack so far.
    pops: Cell<u64>,
    /// Counts the changes of the context that are not on its parent stack: a scoped static
    /// provider added or removed, the inner service provider, the root object, an extension. With
    /// the ids of the stack and its pops it is the one record of what changed: the place of a
    /// dynamic resource (`for_stack`) and the capture of deferred content
    /// (`capture_generation`) are both keyed on them.
    services_generation: Cell<u64>,
    /// The nearest context above this one through the parent service provider, found once
    /// (the parent service provider does not change): its stack is part of the parents of this
    /// one.
    outer_context: OnceCell<Option<Weak<XamlIlContext>>>,
    /// The parent service provider, if it is one of deferred content whose parents are all that is around this context.
    outer_nodes: OnceCell<Option<Rc<DeferredParentServiceProvider>>>,
    /// What deferred content captured last of the parents, with the entry of the nearest that is a resource node.
    captured_nodes: RefCell<Option<(u64, Rc<CapturedResourceNodes>)>>,
    /// What [`for_stack`](Self::for_stack) computed last for each kind, with the stack it was
    /// computed at.
    stack_values: RefCell<[Option<(StackKey, Rc<dyn Any>)>; STACK_KINDS]>,
    /// Whether the content of a control template is built, and the state of the services it was asked at.
    in_control_template: Cell<Option<((u64, u64), bool)>>,
    /// The last capture of deferred content declared in the context, with the
    /// [`capture_generation`](Self::capture_generation) it was taken at: what the next
    /// declaration takes while the generation is the same (#1519).
    deferred_capture: RefCell<Option<(u64, DeferredCapture)>>,
}

/// The kinds of values [`XamlIlContext::for_stack`] keeps, each with the parents it looks at.
pub(crate) const STACK_KINDS: usize = 3;
/// The kind of the parents that are resource nodes. The others are those of a dynamic resource
/// (`markup_extensions::dynamic_resource_extension`).
const RESOURCE_NODE: usize = 2;

/// The stack a value of [`XamlIlContext::for_stack`] was computed at.
#[derive(Clone, Copy, PartialEq, Eq)]
struct StackKey {
    /// The id of the entry the stack ends at (0 for none).
    entry: u64,
    services: u64,
    /// The [`change_count`](XamlIlContext::change_count) of the nearest context above.
    outer: u64,
}

impl XamlIlContext {
    /// The constructor of the context class: stores the parent service
    /// provider, the static providers and the base URI.
    pub fn new(
        definition: XamlIlContextDefinition,
        services: Rc<dyn IXamlIlContextServices>,
        parent_service_provider: Option<Rc<dyn IServiceProvider>>,
        static_providers: Rc<[Rc<dyn IStaticServiceProvider>]>,
        base_uri: Option<url::Url>,
    ) -> Rc<Self> {
        Self::with_shared_base_uri(definition, services, parent_service_provider, static_providers, base_uri.map(Rc::new))
    }

    /// [`new`](Self::new) with a base URI that other contexts have too.
    pub(crate) fn with_shared_base_uri(
        definition: XamlIlContextDefinition,
        services: Rc<dyn IXamlIlContextServices>,
        parent_service_provider: Option<Rc<dyn IServiceProvider>>,
        static_providers: Rc<[Rc<dyn IStaticServiceProvider>]>,
        base_uri: Option<Rc<url::Url>>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            definition,
            services,
            root_object: RefCell::new(None),
            intermediate_root: RefCell::new(None),
            intermediate_element: RefCell::new(None),
            parents: RefCell::default(),
            direct_parents: RefCell::default(),
            parent_service_provider,
            inner_service_provider: RefCell::default(),
            static_providers,
            scoped_static_providers: RefCell::new(Vec::new()),
            target_object: RefCell::new(None),
            target_property: RefCell::new(None),
            base_uri: RefCell::new(if definition.uri_context_provider {
                base_uri
            } else {
                None
            }),
            extensions: RefCell::default(),
            last_parent_id: Cell::new(0),
            pops: Cell::new(0),
            services_generation: Cell::new(0),
            outer_context: OnceCell::new(),
            outer_nodes: OnceCell::new(),
            captured_nodes: RefCell::new(None),
            stack_values: RefCell::default(),
            in_control_template: Cell::new(None),
            deferred_capture: RefCell::new(None),
        })
    }

    /// The context a service provider is, if it is one: the context answers the service of its
    /// own type with itself, and a provider that is not a context but forwards to one is not
    /// taken for it.
    pub(crate) fn of(service_provider: &Rc<dyn IServiceProvider>) -> Option<Rc<XamlIlContext>> {
        let context = Self::answered_by(&**service_provider)?;
        std::ptr::addr_eq(Rc::as_ptr(&context), Rc::as_ptr(service_provider)).then_some(context)
    }

    /// The context a service provider answers the service of the context type with: the
    /// provider itself when it is a context, or the context it forwards to. One function for
    /// [`of`](Self::of) and the context above this one.
    #[inline(never)]
    fn answered_by(service_provider: &dyn IServiceProvider) -> Option<Rc<XamlIlContext>> {
        service_provider.get_service_of::<Rc<XamlIlContext>>()
    }

    fn services_changed(&self) {
        self.services_generation.set(self.services_generation.get() + 1);
    }

    /// A count that grows with every change of the parent stack or the services of this context
    /// ([`capture_generation`](Self::capture_generation)) or of a context above it.
    fn change_count(&self) -> u64 {
        self.capture_generation() + self.outer_change_count()
    }

    fn outer_change_count(&self) -> u64 {
        self.outer_context
            .get_or_init(|| {
                let parent = self.parent_service_provider.as_ref()?;
                Some(Rc::downgrade(&Self::answered_by(&**parent)?))
            })
            .as_ref()
            .and_then(Weak::upgrade)
            .map_or(0, |outer| outer.change_count())
    }

    /// What `compute` makes of the parents and services of this context, made once for each state
    /// of them that it can see: the members of one control theme or template share it.
    ///
    /// `looks_at` tells the parents `compute` can take something from. The value is kept for the
    /// stack up to the nearest such parent of this context: the entries above it (the setters,
    /// the elements of a template) are pushed and popped without changing it. Whether a parent
    /// is one is asked once per entry and `kind` (a parent does not change its type). The value
    /// of each kind is kept for one stack at a time.
    pub(crate) fn for_stack<T: 'static>(
        &self,
        kind: usize,
        looks_at: fn(&BoxedValue) -> bool,
        compute: impl FnOnce() -> T,
    ) -> Rc<T> {
        let mut compute = Some(compute);
        let value = self.kept_for_stack(kind, looks_at, TypeId::of::<T>(), &mut || {
            Rc::new(compute.take().expect("a value is computed once")()) as Rc<dyn Any>
        });
        value.downcast::<T>().ok().expect("the value of a kind has the type it was asked with")
    }

    /// The value of `kind` for the current stack ([`stack_key`](Self::stack_key)) when it was
    /// kept with the type `type_id`, or else the one `compute` makes, then kept. Not generic:
    /// one function for every kind.
    #[inline(never)]
    fn kept_for_stack(
        &self,
        kind: usize,
        looks_at: fn(&BoxedValue) -> bool,
        type_id: TypeId,
        compute: &mut dyn FnMut() -> Rc<dyn Any>,
    ) -> Rc<dyn Any> {
        let key = self.stack_key(kind, looks_at);
        let kept = self.stack_values.borrow()[kind]
            .as_ref()
            .filter(|(at, value)| *at == key && (**value).type_id() == type_id)
            .map(|(_, value)| value.clone());
        if let Some(value) = kept {
            return value;
        }
        let value = compute();
        self.stack_values.borrow_mut()[kind] = Some((key, value.clone()));
        value
    }

    /// The stack a value of `kind` of [`for_stack`](Self::for_stack) is kept for: the nearest
    /// entry `looks_at` takes, the services and the changes of the context above. Not generic,
    /// so that the walk is one function for every kind.
    fn stack_key(&self, kind: usize, looks_at: fn(&BoxedValue) -> bool) -> StackKey {
        let entry = {
            let parents = self.parents.borrow();
            parents
                .iter()
                .rev()
                .find(|parent| {
                    let known = parent.kinds[kind].get();
                    known.unwrap_or_else(|| {
                        let answer = parent.value().as_ref().is_some_and(looks_at);
                        parent.kinds[kind].set(Some(answer));
                        answer
                    })
                })
                .map_or(0, |parent| parent.id)
        };
        StackKey { entry, services: self.services_generation.get(), outer: self.outer_change_count() }
    }

    pub fn definition(&self) -> XamlIlContextDefinition {
        self.definition
    }

    /// Override document services within a lexical scope, such as a nested XML namespace
    /// declaration. Own context services retain precedence and sibling scopes are isolated.
    pub fn push_static_provider(
        self: &Rc<Self>,
        provider: Rc<dyn IStaticServiceProvider>,
    ) -> XamlStaticProviderScope {
        let token = Rc::new(());
        self.services_changed();
        self.scoped_static_providers
            .borrow_mut()
            .push(ScopedStaticProvider {
                token: token.clone(),
                provider,
            });
        XamlStaticProviderScope {
            context: Rc::downgrade(self),
            token,
        }
    }

    /// The `RootObject` field.
    pub fn root_object_field(&self) -> MarkupValue {
        self.root_object.borrow().clone()
    }

    pub fn set_root_object(&self, value: MarkupValue) {
        #[cfg(all(feature = "hot-reload", debug_assertions))]
        crate::reload_events::initialize(self, &value);
        self.services_changed();
        *self.root_object.borrow_mut() = value;
    }

    /// The root object, as the root object provider reports it: the root
    /// object of this context, or else the one of the root object provider
    /// of the parent service provider.
    pub fn root_object(&self) -> MarkupValue {
        if let Some(root) = self.root_object.borrow().as_ref() {
            return Some(root.clone());
        }
        let parent = self.parent_service_provider.as_ref()?;
        self.services.get_parent_root_object(parent).flatten()
    }

    /// The `IntermediateRoot` field: the root of the deferred content being
    /// built (the root object, outside deferred content).
    pub fn intermediate_root_object(&self) -> MarkupValue {
        let element = self.intermediate_element.borrow_mut().take();
        if let Some(element) = element {
            *self.intermediate_root.borrow_mut() = Some(super::compiled::boxed_element(element));
        }
        self.intermediate_root.borrow().clone()
    }

    pub fn set_intermediate_root_object(&self, value: MarkupValue) {
        *self.intermediate_element.borrow_mut() = None;
        *self.intermediate_root.borrow_mut() = value;
    }

    /// [`set_intermediate_root_object`](Self::set_intermediate_root_object) of an object, in the
    /// handle of its class for who asks.
    pub(crate) fn set_intermediate_element(&self, element: Ref<FerroObject>) {
        *self.intermediate_element.borrow_mut() = Some(element);
    }

    /// `PushParent`: adds an object to the parent stack and makes it the
    /// provide-value target object.
    pub fn push_parent(&self, value: MarkupValue) {
        self.push(None, OnceCell::from(value));
    }

    /// [`push_parent`](Self::push_parent) of an object, in the handle of its class for who asks.
    pub(crate) fn push_element(&self, element: Ref<FerroObject>) {
        self.push(Some(element), OnceCell::new());
    }

    fn push(&self, element: Option<Ref<FerroObject>>, value: OnceCell<MarkupValue>) {
        let id = self.last_parent_id.get() + 1;
        self.last_parent_id.set(id);
        self.parents.borrow_mut().push(Parent { id, kinds: Default::default(), element, value });
        self.follow_parents();
    }

    /// The provide-value target object is the last one of the parent stack.
    fn follow_parents(&self) {
        let before = self.target_object.borrow_mut().take();
        drop(before);
    }

    /// `PopParent`: removes the last object from the parent stack; the
    /// provide-value target object becomes the new last object (or null).
    pub fn pop_parent(&self) {
        self.pops.set(self.pops.get() + 1);
        let popped = {
            let mut parents = self.parents.borrow_mut();
            let popped = parents.pop();
            let mut direct = self.direct_parents.borrow_mut();
            if direct.covered > parents.len() {
                direct.covered = parents.len();
                if popped.as_ref().is_some_and(|parent| !parent.is_null()) {
                    Rc::make_mut(&mut direct.list).pop();
                }
            }
            popped
        };
        drop(popped);
        self.follow_parents();
    }

    /// The parent stack of this context only, outermost first (the
    /// `ParentsStack` field).
    pub fn parents_stack(&self) -> Vec<MarkupValue> {
        self.parents.borrow().iter().map(|parent| parent.value().clone()).collect()
    }

    /// The resource `key` that `{StaticResource}` finds among the parents of this context alone, without those of the parent
    /// service provider: the objects of the content that is built around the place.
    pub(crate) fn resource_of_own_parents(self: &Rc<Self>, key: &str) -> Option<ResourceValue> {
        let nodes: SmallVec<[XamlResourceNode; 2]> =
            self.parents.borrow().iter().rev().filter_map(Parent::resource_node).collect();
        if nodes.is_empty() {
            return None;
        }
        let variant = match self.resource_place() {
            Some(place) => place.theme_variant,
            None => {
                let provider: Rc<dyn IServiceProvider> = self.clone();
                StaticResourceExtension::theme_variant(&provider)
            }
        };
        let key = ResourceKey::from(key);
        nodes.iter().find_map(|node| node.try_get_resource(&key, variant.as_ref()))
    }

    /// The number of parents that somebody asked for, so that they are in a box.
    #[cfg(test)]
    pub(crate) fn parents_in_boxes(&self) -> usize {
        self.parents.borrow().iter().filter(|parent| parent.value.get().is_some()).count()
    }

    /// Whether somebody who asks for the parents gets those of this context.
    fn answers_for_parents(&self) -> bool {
        self.definition.parent_stack_provider && !matches!(*self.inner_service_provider.borrow(), Inner::Given(_))
    }

    /// The anchor of a binding that is declared now, as [`ServiceProviderExtensions::get_default_anchor`] finds it: the
    /// nearest control among the parents, without a box for each. The services are asked where there is none.
    pub(crate) fn default_anchor(self: &Rc<Self>) -> Option<Ref<FerroObject>> {
        let nearest = || self.parents.borrow().iter().rev().find_map(Parent::control);
        self.answers_for_parents().then(nearest).flatten().or_else(|| (&**self as &dyn IServiceProvider).get_default_anchor())
    }

    /// What has the parents around those of this context (`None` for no others), where the parents are the ones the context and
    /// the deferred content it builds know of. `None` where somebody else answers for them.
    fn parents_around(&self) -> Option<Option<&DeferredParentServiceProvider>> {
        if !self.answers_for_parents() {
            return None;
        }
        let Some(parent) = &self.parent_service_provider else { return Some(None) };
        self.outer_nodes.get_or_init(|| DeferredParentServiceProvider::of(parent)).as_deref().map(Some)
    }

    /// The resource nodes that content declared now captures, without a box for each: the nodes around the content that is
    /// built, and the parents of this context that are nodes. `None` where the services are asked.
    fn resource_nodes_now(&self) -> Option<Rc<CapturedResourceNodes>> {
        let outer = self.parents_around()?;
        let parents = self.parents.borrow();
        let nearest = parents.iter().rev().find(|parent| parent.is_resource_node()).map_or(0, |parent| parent.id);
        if let (Some(outer), 0) = (outer, nearest) {
            return Some(outer.resource_nodes());
        }
        if let Some((_, known)) = self.captured_nodes.borrow().as_ref().filter(|(at, _)| *at == nearest) {
            return Some(known.clone());
        }
        let nodes = CapturedResourceNodes::below(outer, parents.iter().filter(|parent| parent.is_resource_node()).filter_map(Parent::captured));
        *self.captured_nodes.borrow_mut() = Some((nearest, nodes.clone()));
        Some(nodes)
    }

    /// Where `{StaticResource}` looks for a resource now, without the services of the context and without a box for each parent.
    /// `None` where somebody else answers for the target object or the parents: then the services are asked.
    pub(crate) fn resource_place(&self) -> Option<ResourcePlace<'_>> {
        let outer = self.parents_around().filter(|_| self.definition.provide_value_target)?;
        let parents = self.parents.borrow();
        let of_value = |target: &MarkupValue| {
            let setter = target.as_ref().and_then(rc_of::<Setter>);
            (target.as_ref().and_then(actual_theme_variant_of), setter.and_then(|setter| setter.property()))
        };
        let (variant, setter_property) = match (&*self.target_object.borrow(), parents.last()) {
            (Some(target), _) => of_value(target),
            (None, Some(Parent { element: Some(target), .. })) => (actual_theme_variant_of_object(target), None),
            (None, Some(target)) => of_value(target.value()),
            (None, None) => (None, None),
        };
        let of_dictionary = || {
            let own = parents.iter().rev().find_map(|parent| match &parent.element {
                Some(object) => dictionary_variant_of(Some(object), None),
                None => dictionary_variant_of(None, parent.value().as_ref()),
            });
            own.or_else(|| outer?.dictionary_variant())
        };
        let theme_variant = variant.or_else(of_dictionary);
        let own = parents.iter().rev().filter_map(Parent::resource_node).collect();
        Some(ResourcePlace { own, outer, theme_variant, setter_property })
    }

    /// For content that waited for a reader: the dictionaries among the parents of this context, the nearest first, and the theme
    /// variant that those around it gave when it was declared.
    pub(crate) fn declared_variant(&self) -> Option<(Vec<Rc<dyn IThemeVariantProvider>>, Option<ThemeVariant>)> {
        let declared = self.parents_around()??.declared_variant()?.clone();
        let provider = |parent: &Parent| <Rc<dyn IThemeVariantProvider>>::from_xaml_object(parent.value().as_ref()?);
        Some((self.parents.borrow().iter().rev().filter_map(provider).collect(), declared))
    }

    fn shared_direct_parents(&self) -> Rc<Vec<BoxedValue>> {
        let parents = self.parents.borrow();
        let mut direct = self.direct_parents.borrow_mut();
        let covered = direct.covered;
        if covered < parents.len() {
            Rc::make_mut(&mut direct.list).extend(parents[covered..].iter().filter_map(|parent| parent.value().clone()));
            direct.covered = parents.len();
        }
        direct.list.clone()
    }

    /// The parents as the parent stack provider enumerates them: the stack
    /// of this context from the nearest parent outwards, followed by the
    /// parents of the parent stack provider of the parent service provider.
    pub fn parents(&self) -> Vec<MarkupValue> {
        let mut parents: Vec<MarkupValue> = self.parents.borrow().iter().rev().map(|parent| parent.value().clone()).collect();
        if let Some(parent) = &self.parent_service_provider {
            if let Some(outer) = self.services.get_parent_stack(parent) {
                parents.extend(outer);
            }
        }
        parents
    }

    /// The parent service provider (the `_sp` field).
    pub fn parent_service_provider(&self) -> Option<Rc<dyn IServiceProvider>> {
        self.parent_service_provider.clone()
    }

    /// The inner service provider (the `_innerSp` field): the provider the
    /// language's factory method created for this context; asked first.
    pub fn inner_service_provider(&self) -> Option<Rc<dyn IServiceProvider>> {
        if matches!(*self.inner_service_provider.borrow(), Inner::Framework) {
            let inner = XamlIlRuntimeHelpers::create_inner_service_provider_v1(self.service_provider_below_inner());
            *self.inner_service_provider.borrow_mut() = Inner::Given(inner);
        }
        match &*self.inner_service_provider.borrow() {
            Inner::Given(inner) => Some(inner.clone()),
            Inner::None | Inner::Framework => None,
        }
    }

    pub fn set_inner_service_provider(&self, value: Option<Rc<dyn IServiceProvider>>) {
        self.services_changed();
        *self.inner_service_provider.borrow_mut() = value.map_or(Inner::None, Inner::Given);
    }

    /// [`set_inner_service_provider`](Self::set_inner_service_provider) with the one of the
    /// framework (`XamlIlRuntimeHelpers::create_inner_service_provider_v1`).
    pub(crate) fn set_framework_service_provider(&self) {
        self.services_changed();
        *self.inner_service_provider.borrow_mut() = Inner::Framework;
    }

    /// The context as the service provider its inner service provider is
    /// built on (the argument of the language's factory method), without
    /// keeping the context alive: it provides the services below the inner
    /// provider, and nothing once the context is gone.
    pub fn service_provider_below_inner(&self) -> Rc<dyn IServiceProvider> {
        Rc::new(WeakContextServiceProvider(self.this.clone()))
    }

    /// The `ProvideTargetObject` field.
    pub fn target_object(&self) -> MarkupValue {
        if let Some(target) = &*self.target_object.borrow() {
            return target.clone();
        }
        if !self.definition.provide_value_target {
            return None;
        }
        self.parents.borrow().last().and_then(|parent| parent.value().clone())
    }

    /// Whether the target object of [`IProvideValueTarget`] is an element, where the context itself is asked for that
    /// service: without a box for it.
    pub(crate) fn target_is_element(&self) -> Option<bool> {
        if !self.definition.provide_value_target || matches!(*self.inner_service_provider.borrow(), Inner::Given(_)) {
            return None;
        }
        let is_element = |value: &MarkupValue| {
            value.as_ref().and_then(crate::object_casts::as_object).is_some_and(|object| object.is::<StyledElement>())
        };
        if let Some(target) = &*self.target_object.borrow() {
            return Some(is_element(target));
        }
        Some(self.parents.borrow().last().is_some_and(|parent| match &parent.element {
            Some(element) => element.is::<StyledElement>(),
            None => is_element(parent.value()),
        }))
    }

    /// Whether the content of a control template is built: asked once for each state of the services of the context.
    pub(crate) fn is_in_control_template(&self) -> bool {
        let services = (self.services_generation.get(), self.outer_change_count());
        if let Some((at, is_in)) = self.in_control_template.get() {
            if at == services {
                return is_in;
            }
        }
        let is_in = (self as &dyn IServiceProvider).is_in_control_template();
        self.in_control_template.set(Some((services, is_in)));
        is_in
    }

    pub fn set_target_object(&self, value: MarkupValue) {
        *self.target_object.borrow_mut() = Some(value);
    }

    /// The `ProvideTargetProperty` field.
    pub fn target_property(&self) -> MarkupValue {
        self.target_property.borrow().clone()
    }

    pub fn set_target_property(&self, value: MarkupValue) {
        *self.target_property.borrow_mut() = value;
    }

    pub fn base_uri(&self) -> Option<url::Url> {
        self.base_uri.borrow().as_deref().cloned()
    }

    pub fn set_base_uri(&self, value: Option<url::Url>) {
        *self.base_uri.borrow_mut() = value.map(Rc::new);
    }

    /// State a language attaches to the context (the fields its context
    /// type builder callback adds to the generated class).
    pub fn extension<T: 'static>(&self) -> Option<Rc<T>> {
        self.extension_of(TypeId::of::<T>()).and_then(|extension| extension.downcast::<T>().ok())
    }

    fn extension_of(&self, id: TypeId) -> Option<Rc<dyn Any>> {
        self.extensions.borrow().iter().find(|(of, _)| *of == id).map(|(_, extension)| extension.clone())
    }

    pub fn set_extension<T: 'static>(&self, extension: Rc<T>) {
        self.put_extension(TypeId::of::<T>(), extension);
    }

    fn put_extension(&self, id: TypeId, extension: Rc<dyn Any>) {
        self.services_changed();
        let mut extensions = self.extensions.borrow_mut();
        let before = match extensions.iter_mut().find(|(of, _)| *of == id) {
            Some((_, known)) => Some(std::mem::replace(known, extension)),
            None => {
                extensions.push((id, extension));
                None
            }
        };
        drop(extensions);
        drop(before);
    }

    /// The generation of what deferred content declared in the context captures (#1519): its
    /// parent stack, its root object and the services that are not on the stack. It changes with
    /// every push or pop of a parent and every change of the root object, the inner service
    /// provider, a scoped static provider or an extension: the ids of the stack, its pops and
    /// [`services_generation`](Self::services_changed) only grow, so equal generations mean an
    /// equal capture.
    ///
    /// Unlike the place of a dynamic resource ([`for_stack`](Self::for_stack)), the capture does
    /// not count the changes of a context above this one. The capture keeps the parent service
    /// provider itself, which is fixed when the context is created, and reads through it when the
    /// deferred content is built: what that provider answers then is not part of the capture.
    #[inline]
    pub(crate) fn capture_generation(&self) -> u64 {
        self.last_parent_id.get() + self.pops.get() + self.services_generation.get()
    }

    /// The capture of deferred content declared in the context now: its parent stack, root
    /// object and name scope, as
    /// [`XamlIlRuntimeHelpers::try_deferred_transformation_factory_for`] takes them with the
    /// context as the provider. Declarations made while the generation stays the same share one
    /// capture (#1519); the first one after a change takes it again. The parent service provider
    /// is fixed when the context is created; what it answers belongs to a build that is
    /// suspended while this one runs.
    pub(crate) fn deferred_capture(self: &Rc<Self>) -> Result<DeferredCapture, crate::XamlLoadError> {
        let generation = self.capture_generation();
        if let Some((taken_at, capture)) = &*self.deferred_capture.borrow() {
            if *taken_at == generation {
                return Ok(capture.clone());
            }
        }
        let provider: Rc<dyn IServiceProvider> = self.clone();
        let nodes = self.resource_nodes_now().filter(|_| self.definition.root_object_provider);
        let capture = match nodes {
            Some(nodes) => DeferredCapture::new(nodes, self.root_object(), provider.get_name_scope()),
            None => DeferredCapture::capture(&provider)?,
        };
        *self.deferred_capture.borrow_mut() = Some((generation, capture.clone()));
        Ok(capture)
    }

    /// This context as a service provider handle.
    pub fn as_service_provider(&self) -> Option<Rc<dyn IServiceProvider>> {
        self.this
            .upgrade()
            .map(|this| this as Rc<dyn IServiceProvider>)
    }

    /// The services of the context without the ones of its inner service
    /// provider: what the inner service provider itself is built on.
    pub fn get_service_below_inner(&self, service_type: TypeId) -> Option<Rc<dyn Any>> {
        // The context itself ([`XamlIlContext::of`]).
        if service_type == TypeId::of::<Rc<XamlIlContext>>() {
            return self.this.upgrade().map(|this| Rc::new(this) as Rc<dyn Any>);
        }
        #[cfg(all(feature = "hot-reload", debug_assertions))]
        if let Some(generation) = self.extension::<crate::reload_events::EventGeneration>() {
            if let Some(value) = service(service_type, || generation) {
                return Some(value);
            }
        }
        if let Some(this) = self.this.upgrade() {
            for own in self.definition.own_services() {
                if let Some(service) = self.services.get_own_service(&this, own, service_type) {
                    return Some(service);
                }
            }
        }
        // Release the collection borrow before calling host code, which may create nested
        // markup scopes or resolve other services reentrantly.
        let scoped = self
            .scoped_static_providers
            .borrow()
            .iter()
            .rev()
            .map(|entry| entry.provider.clone())
            .collect::<Vec<_>>();
        for provider in scoped {
            if let Some(service) = provider.get_static_service(service_type) {
                return Some(service);
            }
        }
        for provider in self.static_providers.iter() {
            if let Some(service) = provider.get_static_service(service_type) {
                return Some(service);
            }
        }
        self.parent_service_provider
            .as_ref()?
            .get_service(service_type)
    }
}

impl IServiceProvider for XamlIlContext {
    fn get_service(&self, service_type: TypeId) -> Option<Rc<dyn Any>> {
        let is_asked = match &*self.inner_service_provider.borrow() {
            Inner::None => false,
            // It offers nothing else, and is made for that.
            Inner::Framework => service_type == TypeId::of::<Rc<dyn crate::IXamlTypeResolver>>(),
            Inner::Given(_) => true,
        };
        if let Some(inner) = is_asked.then(|| self.inner_service_provider()).flatten() {
            if let Some(service) = inner.get_service(service_type) {
                return Some(service);
            }
        }
        self.get_service_below_inner(service_type)
    }
}

/// The context as the service provider its inner service provider is built
/// on, without keeping the context alive. A context that is gone provides
/// nothing.
struct WeakContextServiceProvider(Weak<XamlIlContext>);

impl IServiceProvider for WeakContextServiceProvider {
    fn get_service(&self, service_type: TypeId) -> Option<Rc<dyn Any>> {
        // Only the services below the inner provider: asking the context itself
        // would ask the inner provider again.
        self.0.upgrade()?.get_service_below_inner(service_type)
    }
}

// The context implements the service contracts of this library.

impl IRootObjectProvider for XamlIlContext {
    fn root_object(&self) -> Option<BoxedValue> {
        XamlIlContext::root_object(self)
    }

    fn intermediate_root_object(&self) -> Option<BoxedValue> {
        XamlIlContext::intermediate_root_object(self)
    }
}

impl IProvideValueTarget for XamlIlContext {
    fn target_object(&self) -> Option<BoxedValue> {
        XamlIlContext::target_object(self)
    }

    fn target_property(&self) -> Option<BoxedValue> {
        XamlIlContext::target_property(self)
    }
}

impl IUriContext for XamlIlContext {
    fn base_uri(&self) -> Option<url::Url> {
        XamlIlContext::base_uri(self)
    }

    fn set_base_uri(&self, value: Option<url::Url>) {
        XamlIlContext::set_base_uri(self, value)
    }
}

impl ITypeDescriptorContext for XamlIlContext {}

/// The parent stack provider of the context: the lazily enumerated form.
impl IFerroXamlIlParentStackProvider for XamlIlContext {
    fn parents(&self) -> Vec<BoxedValue> {
        XamlIlContext::parents(self).into_iter().flatten().collect()
    }

    fn as_eager_parent_stack_provider(
        self: Rc<Self>,
    ) -> Option<Rc<dyn IFerroXamlIlEagerParentStackProvider>> {
        Some(self)
    }
}

/// The eager parent stack provider of the context
/// (`FerroXamlIlContextEagerParentStackProvider`).
impl IFerroXamlIlEagerParentStackProvider for XamlIlContext {
    /// `DirectParentsStack => (IReadOnlyList<object>) ParentsStack`.
    fn direct_parents_stack(&self) -> Rc<Vec<BoxedValue>> {
        self.shared_direct_parents()
    }

    /// `ParentProvider => XamlIlRuntimeHelpers.AsEagerParentStackProvider(
    /// _serviceProvider.GetService(typeof(IFerroXamlIlParentStackProvider)))`.
    fn parent_provider(&self) -> Option<Rc<dyn IFerroXamlIlEagerParentStackProvider>> {
        let parent = self.parent_service_provider()?;
        let provider = parent.get_service_of::<Rc<dyn IFerroXamlIlParentStackProvider>>()?;
        Some(XamlIlRuntimeHelpers::as_eager_parent_stack_provider(
            provider,
        ))
    }
}

/// Maps the context onto the service contracts of this library. Services
/// are identified by their handle types: `Rc<dyn IRootObjectProvider>`,
/// `Rc<dyn IFerroXamlIlParentStackProvider>`, `Rc<dyn ITypeDescriptorContext>`,
/// `Rc<dyn IProvideValueTarget>` and `Rc<dyn IUriContext>`.
pub struct FrameworkContextServices;

impl IXamlIlContextServices for FrameworkContextServices {
    fn get_own_service(
        &self,
        context: &Rc<XamlIlContext>,
        own: XamlIlContextService,
        service_type: TypeId,
    ) -> Option<Rc<dyn Any>> {
        match own {
            XamlIlContextService::RootObjectProvider => service(service_type, || {
                context.clone() as Rc<dyn IRootObjectProvider>
            }),
            XamlIlContextService::ParentStackProvider => service(service_type, || {
                context.clone() as Rc<dyn IFerroXamlIlParentStackProvider>
            }),
            XamlIlContextService::TypeDescriptorContext => service(service_type, || {
                context.clone() as Rc<dyn ITypeDescriptorContext>
            }),
            XamlIlContextService::ProvideValueTarget => service(service_type, || {
                context.clone() as Rc<dyn IProvideValueTarget>
            }),
            XamlIlContextService::UriContext => {
                service(service_type, || context.clone() as Rc<dyn IUriContext>)
            }
        }
    }

    fn get_parent_root_object(&self, parent: &Rc<dyn IServiceProvider>) -> Option<MarkupValue> {
        parent
            .get_service_of::<Rc<dyn IRootObjectProvider>>()
            .map(|provider| provider.root_object())
    }

    fn get_parent_stack(&self, parent: &Rc<dyn IServiceProvider>) -> Option<Vec<MarkupValue>> {
        parent
            .get_service_of::<Rc<dyn IFerroXamlIlParentStackProvider>>()
            .map(|provider| provider.parents().into_iter().map(Some).collect())
    }
}

/// The name scope field the framework language adds to the context
/// (`FerroXamlIlContextNameScopeField`): filled in the constructor of the
/// context from the parent service provider; null when the parent has no
/// name scope.
pub struct FerroXamlIlContextNameScopeField(pub Option<Rc<dyn INameScope>>);

impl XamlIlContext {
    /// Fills the name scope field from the parent service provider: what the
    /// constructor of the context class of the framework language does.
    pub fn initialize_name_scope_field(&self) {
        let scope = self
            .parent_service_provider()
            .and_then(|parent| parent.get_name_scope());
        self.set_extension(Rc::new(FerroXamlIlContextNameScopeField(scope)));
    }

    /// The value of the name scope field; `None` before it is filled.
    pub fn name_scope_field(&self) -> Option<Rc<dyn INameScope>> {
        self.extension::<FerroXamlIlContextNameScopeField>()
            .and_then(|field| field.0.clone())
    }
}
