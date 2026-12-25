//! Port of `XamlIl/Runtime/XamlIlRuntimeHelpers.cs`: the helpers compiled
//! (and interpreted) markup calls at run time.

use super::compiled::HeldResource;
use super::{
    FerroXamlIlXmlNamespaceInfo, IFerroXamlIlControlTemplateProvider, IFerroXamlIlEagerParentStackProvider,
    IFerroXamlIlParentStackProvider, IFerroXamlIlXmlNamespaceInfoProvider, XamlIlParentStackProviderWrapper,
};
use crate::object_casts::{as_object, dictionary_variant_of, rc_of};
use crate::{
    EagerParentStackEnumerator, IRootObjectProvider, IXamlTypeResolver, ServiceProviderExtensions, XamlLoadError,
    XamlResourceNode,
};
use crate::FromXamlObject;
use ferroui_base::controls::{
    ChildNameScope, DeferredContentFailed, IDeferredContent, INameScope, NameScope, NameScopeRef, ResourceKey, ResourceValue,
};
use ferroui_base::data::core::expression_nodes::CastTarget;
use ferroui_base::data::core::{ValueType, ValueTypes, WeakValue};
use ferroui_base::data::{BindingBase, BindingPriority};
use ferroui_base::metadata::{service, IServiceProvider, MarkupAssembly, MarkupType};
use ferroui_base::{
    ferro_markup_type, BoxedValue, FerroProperty, TypeInfo, UnsetValueType, WeakRef,
};
use ferroui_base::platform::IRuntimePlatform;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{FerroLocator, LocatorExtensions};
use ferroui_controls::Application;
use ferroui_base::{FerroObject, Ref};
use smallvec::SmallVec;
use std::any::{Any, TypeId};
use std::cell::{OnceCell, RefCell};
use std::rc::{Rc, Weak};

#[cfg(all(feature = "hot-reload", debug_assertions))]
#[path = "deferred_reload.rs"]
mod reload;
#[cfg(all(feature = "hot-reload", debug_assertions))]
pub use reload::{DeferredContentRebase, DeferredContentReloadScope};

/// The function that builds deferred content: the compiled (or interpreted)
/// body of a template or of a deferred resource. It receives the service
/// provider of the instantiation and returns the object it built.
///
/// (The function pointer and delegate forms of the managed original.) A
/// builder can fail: its error is the exception the managed builder would
/// throw, and is the error of the instantiation.
#[derive(Clone)]
pub struct DeferredContentBuilder(
    Rc<dyn Fn(&Rc<dyn IServiceProvider>) -> Result<Option<BoxedValue>, XamlLoadError>>,
);

impl DeferredContentBuilder {
    /// A builder that cannot fail.
    pub fn new(builder: impl Fn(&Rc<dyn IServiceProvider>) -> Option<BoxedValue> + 'static) -> Self {
        Self(Rc::new(move |service_provider| Ok(builder(service_provider))))
    }

    /// A builder that can fail.
    pub fn try_new(
        builder: impl Fn(&Rc<dyn IServiceProvider>) -> Result<Option<BoxedValue>, XamlLoadError> + 'static,
    ) -> Self {
        Self(Rc::new(builder))
    }

    /// Wraps a shared builder function.
    pub fn from_rc(
        builder: Rc<dyn Fn(&Rc<dyn IServiceProvider>) -> Result<Option<BoxedValue>, XamlLoadError>>,
    ) -> Self {
        Self(builder)
    }

    /// Calls the builder.
    pub fn invoke(&self, service_provider: &Rc<dyn IServiceProvider>) -> Result<Option<BoxedValue>, XamlLoadError> {
        (self.0)(service_provider)
    }
}

/// Builders compare by identity, so that they can be held in untyped values.
impl PartialEq for DeferredContentBuilder {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// What one instantiation of deferred content produced: the object and the
/// name scope its named elements were registered in (the template result of
/// the managed original, before the object is cast to the result type).
#[derive(Clone)]
pub struct DeferredResult {
    pub result: Option<BoxedValue>,
    pub name_scope: NameScopeRef,
}

/// Deferred content: the body of a template (or of a deferred resource)
/// together with what it captured where it was declared: the resource nodes
/// above it, the root object and the name scope.
///
/// Every instantiation ([`build_with`](Self::build_with)) runs the builder
/// with a fresh name scope (a child of the captured one) and a service
/// provider that answers for the captured context.
///
/// As [`IDeferredContent`] it builds the object alone; this is what a
/// resource dictionary stores for a deferred resource. That contract has no
/// error channel: a failing builder surfaces there as a panic carrying the
/// message, at the place the resource is first asked for (where the managed
/// exception would propagate from).
/// [`TemplateContent::load`](crate::templates::TemplateContent::load)
/// consumes it through `build_with` to also obtain the name scope.
///
/// What it captured is held weakly (DEVIATIONS.md, Markup): the content
/// belongs to a template or a resource declared under those very objects
/// (the root of the document, the elements and dictionaries above the
/// declaration, the elements the name scope names), which own it. Held
/// strongly, as the managed original holds them, the content and they keep
/// each other alive, which the collector resolves there and nothing resolves
/// here. An instantiation sees the ones that are still alive.
pub struct DeferredContent {
    this: Weak<DeferredContent>,
    parent_name_scope: Option<Weak<dyn INameScope>>,
    root_object: Option<WeakValue>,
    parent_resource_nodes: Rc<CapturedResourceNodes>,
    builder: DeferredContentBuilder,
    result_type: ValueType,
    #[cfg(feature = "source-overlays")]
    source_snapshot: Option<crate::source_overlay::SourceSnapshot>,
    #[cfg(all(feature = "hot-reload", debug_assertions))]
    reload_context: RefCell<Option<Rc<reload::Context>>>,
    #[cfg(all(feature = "hot-reload", debug_assertions))]
    event_context: crate::reload_events::DeferredEventContext,
    #[cfg(all(feature = "hot-reload", debug_assertions))]
    declaration: RefCell<Option<crate::reload_templates::Declaration>>,
}

/// What deferred content captures where it is declared: the name scope, the root object and
/// the resource nodes above the declaration, all held weakly (see [`DeferredContent`]).
///
/// The declarations of one context share one capture while nothing it is made of changes
/// (#1519): [`XamlIlContext::deferred_capture`](super::XamlIlContext::deferred_capture) takes
/// it again only after a parent was pushed or popped, or the root object or the services of the
/// context changed. The rows of a packed table share it the same way.
#[derive(Clone)]
pub(crate) struct DeferredCapture {
    parent_name_scope: Option<Weak<dyn INameScope>>,
    root_object: Option<WeakValue>,
    parent_resource_nodes: Rc<CapturedResourceNodes>,
}

impl DeferredCapture {
    /// The capture at `provider`: its parent stack, root object and name scope. A provider
    /// without a parent stack or root object service is an error (#567).
    pub(crate) fn capture(provider: &Rc<dyn IServiceProvider>) -> Result<Self, XamlLoadError> {
        let missing = |service: &str| XamlLoadError::with_message(format!("Service {service} hasn't been registered"));
        let parent_stack = provider.get_service_of::<Rc<dyn IFerroXamlIlParentStackProvider>>()
            .ok_or_else(|| missing("IFerroXamlIlParentStackProvider"))?;
        let parent_resource_nodes = XamlIlRuntimeHelpers::as_resource_nodes_stack(&parent_stack);
        let root_object = provider.get_service_of::<Rc<dyn IRootObjectProvider>>()
            .ok_or_else(|| missing("IRootObjectProvider"))?.root_object();
        Ok(Self::new(parent_resource_nodes, root_object, provider.get_name_scope()))
    }

    pub(super) fn new(
        parent_resource_nodes: Rc<CapturedResourceNodes>,
        root_object: Option<BoxedValue>,
        parent_scope: Option<Rc<dyn INameScope>>,
    ) -> Self {
        Self {
            parent_name_scope: parent_scope.map(|scope| Rc::downgrade(&scope)),
            root_object: root_object.as_ref().map(WeakValue::new),
            parent_resource_nodes,
        }
    }

    /// Whether the capture owns a value (a plain value as the root object or as a resource
    /// node): content with such a capture is not built from a shared row group.
    #[cfg(not(any(feature = "source-overlays", all(feature = "hot-reload", debug_assertions))))]
    pub(crate) fn has_owned_values(&self) -> bool {
        matches!(self.root_object, Some(WeakValue::Value(_)))
            || self.parent_resource_nodes.nodes.iter().any(|node| matches!(node, WeakValue::Value(_)))
    }

    /// Owning plain-value captures must retain their original per-resource
    /// release point, rather than living until the last row in a group is used.
    #[cfg(not(any(feature = "source-overlays", all(feature = "hot-reload", debug_assertions))))]
    pub(crate) fn into_deferred(self, builder: DeferredContentBuilder) -> Rc<DeferredContent> {
        DeferredContent::new(self, builder, ValueType::object())
    }

    /// The resource `key` as content declared here gets it with `{StaticResource key}` and nothing around it: from the
    /// nearest of the captured nodes that has it, for the theme variant of the nearest dictionary among them that has one.
    pub(crate) fn find_resource(&self, key: &ResourceKey) -> Option<ResourceValue> {
        let held = self.parent_resource_nodes.hold();
        find_in(&held, key, variant_of(&held).as_ref())
    }

    /// [`find_resource`](Self::find_resource) for each of the `keys`, `None` if one of them is not there; and the theme variant
    /// they are looked up for.
    pub(super) fn find_resources(&self, keys: &[&'static str]) -> (Option<Vec<HeldResource>>, Option<ThemeVariant>) {
        let held = self.parent_resource_nodes.hold();
        let variant = variant_of(&held);
        let find = |key: &&'static str| Some(HeldResource::new(key, find_in(&held, &ResourceKey::from(*key), variant.as_ref())?));
        (keys.iter().map(find).collect(), variant)
    }

    /// Builds content of a compiled resource row with this capture: what
    /// [`DeferredContent::try_build_with`] does without other services, without the content object.
    #[cfg(not(any(feature = "source-overlays", all(feature = "hot-reload", debug_assertions))))]
    pub(crate) fn try_build(
        &self,
        builder: impl FnOnce(&Rc<dyn IServiceProvider>) -> Result<Option<BoxedValue>, XamlLoadError>,
    ) -> Result<Option<BoxedValue>, XamlLoadError> {
        let scope = match self.parent_name_scope.as_ref().and_then(Weak::upgrade) {
            None => NameScopeRef::new(NameScope::new()),
            Some(parent) => NameScopeRef::new(ChildNameScope::new(NameScopeRef(parent))),
        };
        let provider: Rc<dyn IServiceProvider> = DeferredParentServiceProvider::new(
            None, self.parent_resource_nodes.clone(),
            self.root_object.as_ref().and_then(WeakValue::upgrade), scope.clone(),
        );
        let result = builder(&provider)?;
        scope.complete();
        Ok(result)
    }
}

/// The resource nodes above a declaration, held weakly, shared by the
/// deferred content declared under the same parents.
pub(super) struct CapturedResourceNodes {
    nodes: Vec<WeakValue>,
    /// The stack of the nodes that are alive, while an instantiation (or
    /// whoever asked one for it) holds it: instantiations that overlap share
    /// one stack, as all of them do in the managed original.
    alive: RefCell<Weak<Vec<BoxedValue>>>,
}

/// A node held for the time of an instantiation, as the object or as the value it is.
type HeldNode = (Option<Ref<FerroObject>>, Option<BoxedValue>);

/// The theme variant of the nearest dictionary among `nodes` that has one.
fn variant_of(nodes: &[HeldNode]) -> Option<ThemeVariant> {
    nodes.iter().rev().find_map(|(object, value)| dictionary_variant_of(object.as_ref(), value.as_ref()))
}

fn resource_node_of((object, value): &HeldNode) -> Option<XamlResourceNode> {
    match object {
        Some(object) => XamlResourceNode::of_object(object),
        None => XamlResourceNode::from_xaml_object(value.as_ref()?),
    }
}

/// The resource `key` of the nearest of the `nodes` that has it.
fn find_in(nodes: &[HeldNode], key: &ResourceKey, variant: Option<&ThemeVariant>) -> Option<ResourceValue> {
    nodes.iter().rev().find_map(|node| resource_node_of(node)?.try_get_resource(key, variant))
}

impl CapturedResourceNodes {
    fn new(nodes: Vec<WeakValue>) -> Rc<Self> {
        Rc::new(Self { nodes, alive: RefCell::new(Weak::new()) })
    }

    /// Those of the content that is built (`outer`), and below them the `own` parents of its context.
    pub(super) fn below(outer: Option<&DeferredParentServiceProvider>, own: impl Iterator<Item = WeakValue>) -> Rc<Self> {
        let outer = outer.map_or(&[][..], |outer| &outer.parent_resource_nodes.nodes);
        Self::new(outer.iter().cloned().chain(own).collect())
    }

    /// The nodes that are alive, held without the boxes of their stack, which few instantiations ask for.
    fn hold(&self) -> SmallVec<[HeldNode; 4]> {
        let hold = |node: &WeakValue| match node {
            WeakValue::Object(object, _) => object.upgrade().map(|object| (Some(object), None)),
            node => node.upgrade().map(|value| (None, Some(value))),
        };
        self.nodes.iter().filter_map(hold).collect()
    }

    fn alive(&self) -> Rc<Vec<BoxedValue>> {
        if let Some(alive) = self.alive.borrow().upgrade() {
            return alive;
        }
        let alive: Rc<Vec<BoxedValue>> = Rc::new(self.nodes.iter().filter_map(WeakValue::upgrade).collect());
        *self.alive.borrow_mut() = Rc::downgrade(&alive);
        alive
    }
}

impl DeferredContent {
    fn new(
        capture: DeferredCapture,
        builder: DeferredContentBuilder,
        result_type: ValueType,
        #[cfg(all(feature = "hot-reload", debug_assertions))]
        event_context: crate::reload_events::DeferredEventContext,
    ) -> Rc<Self> {
        let DeferredCapture { parent_name_scope, root_object, parent_resource_nodes } = capture;
        let content = Rc::new_cyclic(|this| Self {
            this: this.clone(),
            parent_name_scope,
            root_object,
            parent_resource_nodes,
            builder,
            result_type,
            #[cfg(feature = "source-overlays")]
            source_snapshot: crate::source_overlay::capture_snapshot(),
            #[cfg(all(feature = "hot-reload", debug_assertions))]
            reload_context: RefCell::new(None),
            #[cfg(all(feature = "hot-reload", debug_assertions))]
            event_context,
            #[cfg(all(feature = "hot-reload", debug_assertions))]
            declaration: RefCell::new(None),
        });
        #[cfg(all(feature = "hot-reload", debug_assertions))]
        reload::record(&content);
        content
    }

    #[cfg(all(feature = "hot-reload", debug_assertions))]
    pub(crate) fn record_template(&self, value: &BoxedValue) {
        if let Some(declaration) = self.declaration.borrow().as_ref() {
            crate::reload_templates::record(value, declaration);
        }
    }

    #[cfg(all(feature = "hot-reload", debug_assertions))]
    pub fn set_declaration(&self, declaration: crate::reload_templates::Declaration) {
        *self.declaration.borrow_mut() = Some(declaration);
    }

    /// The type the built object is expected to be (the type argument of the
    /// factory that created the content).
    pub fn result_type(&self) -> ValueType {
        self.result_type
    }

    /// Builds the content: `Build(IServiceProvider?)`.
    ///
    /// Inside an error scope of a load
    /// ([`with_xaml_errors`](crate::xaml_error_scope::with_xaml_errors)), a
    /// failure is the error of the scope and the result is empty.
    ///
    /// # Panics
    /// Outside an error scope, panics if the builder fails, or if the built
    /// object is not of the result type (the invalid cast of the managed
    /// original). Use [`try_build_with`](Self::try_build_with) to handle both.
    pub fn build_with(&self, service_provider: Option<&Rc<dyn IServiceProvider>>) -> DeferredResult {
        crate::throw_or(self.try_build_with(service_provider), || DeferredResult {
            result: None,
            name_scope: NameScopeRef::new(NameScope::new()),
        })
    }

    /// [`build_with`](Self::build_with) without the panic: the error of the
    /// builder, and a built object that is not of the result type, are
    /// errors. (The name scope of a failed instantiation is not completed,
    /// as in the original.)
    pub fn try_build_with(
        &self,
        service_provider: Option<&Rc<dyn IServiceProvider>>,
    ) -> Result<DeferredResult, XamlLoadError> {
        let scope = match self.parent_name_scope.as_ref().and_then(Weak::upgrade) {
            None => NameScopeRef::new(NameScope::new()),
            Some(parent) => NameScopeRef::new(ChildNameScope::new(NameScopeRef(parent))),
        };
        // The captured objects that are still alive, for the time of the
        // instantiation.
        let nodes = self.parent_resource_nodes.clone();
        let root = self.root_object.clone();
        #[cfg(all(feature = "hot-reload", debug_assertions))]
        let (nodes, root) = self.reload_context.borrow().as_ref()
            .map(|context| (context.nodes.clone(), context.root.clone()))
            .unwrap_or((nodes, root));
        let provider: Rc<dyn IServiceProvider> = DeferredParentServiceProvider::new(
            service_provider.cloned(),
            nodes,
            root.as_ref().and_then(WeakValue::upgrade),
            scope.clone(),
            #[cfg(all(feature = "hot-reload", debug_assertions))]
            self.event_context.clone(),
        );
        let invoke = || self.builder.invoke(&provider);
        #[cfg(feature = "source-overlays")]
        let obj = if let Some(snapshot) = &self.source_snapshot { snapshot.run(invoke) } else { invoke() }?;
        #[cfg(not(feature = "source-overlays"))]
        let obj = invoke()?;
        scope.complete();

        if let Some(obj) = &obj {
            if !self.result_type.is_object() && !ValueTypes::is_assignable(ValueType::of_value(&**obj), self.result_type) {
                return Err(XamlLoadError::with_message(format!(
                    "Unable to cast object of type '{}' to type '{}'.",
                    (**obj).type_name(),
                    self.result_type
                )));
            }
        }

        Ok(DeferredResult { result: obj, name_scope: scope })
    }

    /// The number of resource nodes the content captured.
    #[cfg(test)]
    pub(crate) fn captured_resource_node_count(&self) -> usize {
        self.parent_resource_nodes.nodes.len()
    }

    /// Whether the nodes the content captured are those of `other`, not a copy of them.
    #[cfg(test)]
    pub(crate) fn shares_its_nodes_with(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.parent_resource_nodes, &other.parent_resource_nodes)
    }

    /// The content as the deferred content contract.
    pub fn as_deferred_content(&self) -> Rc<dyn IDeferredContent> {
        self.this.upgrade().expect("the deferred content is alive")
    }
}

impl IDeferredContent for DeferredContent {
    fn build(&self, service_provider: Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue> {
        self.build_with(service_provider).result
    }

    /// A failure goes to the error scope of the load, and the content is
    /// then not there (a deferred resource that fails stays deferred); outside
    /// a scope it panics, as [`build`](IDeferredContent::build) does.
    fn try_build(
        &self,
        service_provider: Option<&Rc<dyn IServiceProvider>>,
    ) -> Result<Option<BoxedValue>, DeferredContentFailed> {
        match self.try_build_with(service_provider) {
            Ok(built) => Ok(built.result),
            Err(error) => {
                crate::xaml_error_scope::report_or_raise(error);
                Err(DeferredContentFailed)
            }
        }
    }
}

/// Deferred content compares by identity.
impl PartialEq for DeferredContent {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

/// The service provider of one instantiation of deferred content.
pub(super) struct DeferredParentServiceProvider {
    this: Weak<DeferredParentServiceProvider>,
    parent_provider: Option<Rc<dyn IServiceProvider>>,
    parent_resource_nodes: Rc<CapturedResourceNodes>,
    /// The nodes that were alive when the instantiation began stay so while it uses this.
    held: SmallVec<[HeldNode; 4]>,
    /// The same as the resource nodes they are, once a resource is looked up in them.
    resource_nodes: OnceCell<SmallVec<[XamlResourceNode; 2]>>,
    /// Their stack, once it is asked for.
    stack: OnceCell<Rc<Vec<BoxedValue>>>,
    /// For content that waited for a reader: the theme variant of the nearest dictionary when it was declared.
    declared_variant: OnceCell<Option<ThemeVariant>>,
    name_scope: NameScopeRef,
    root_object: Option<BoxedValue>,
    runtime_platform: RefCell<Option<Rc<dyn IRuntimePlatform>>>,
    parent_stack_provider: RefCell<Option<Option<Rc<dyn IFerroXamlIlEagerParentStackProvider>>>>,
    #[cfg(all(feature = "hot-reload", debug_assertions))]
    event_context: crate::reload_events::DeferredEventContext,
}

impl DeferredParentServiceProvider {
    fn new(
        parent_provider: Option<Rc<dyn IServiceProvider>>,
        parent_resource_nodes: Rc<CapturedResourceNodes>,
        root_object: Option<BoxedValue>,
        name_scope: NameScopeRef,
        #[cfg(all(feature = "hot-reload", debug_assertions))]
        event_context: crate::reload_events::DeferredEventContext,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            parent_provider,
            held: parent_resource_nodes.hold(),
            resource_nodes: OnceCell::new(),
            parent_resource_nodes,
            stack: OnceCell::new(),
            declared_variant: OnceCell::new(),
            name_scope,
            root_object,
            runtime_platform: RefCell::new(None),
            parent_stack_provider: RefCell::new(None),
            #[cfg(all(feature = "hot-reload", debug_assertions))]
            event_context,
        })
    }

    fn this(&self) -> Rc<Self> {
        self.this.upgrade().expect("the service provider is alive while it is used")
    }

    fn stack(&self) -> &Rc<Vec<BoxedValue>> {
        self.stack.get_or_init(|| self.parent_resource_nodes.alive())
    }

    /// The one `service_provider` is, if the nodes that were captured are all the parents it knows of.
    pub(super) fn of(service_provider: &Rc<dyn IServiceProvider>) -> Option<Rc<Self>> {
        let this = service_provider.get_service_of::<Rc<Self>>()?;
        let is_it = std::ptr::addr_eq(Rc::as_ptr(&this), Rc::as_ptr(service_provider));
        (is_it && IFerroXamlIlEagerParentStackProvider::parent_provider(&*this).is_none()).then_some(this)
    }

    pub(super) fn resource_nodes(&self) -> Rc<CapturedResourceNodes> {
        self.parent_resource_nodes.clone()
    }

    /// The resource `key` of the nearest of the captured nodes that has it.
    pub(super) fn find_resource(&self, key: &ResourceKey, variant: Option<&ThemeVariant>) -> Option<ResourceValue> {
        let nodes = self.resource_nodes.get_or_init(|| self.held.iter().rev().filter_map(resource_node_of).collect());
        nodes.iter().find_map(|node| node.try_get_resource(key, variant))
    }

    /// The theme variant of the nearest dictionary among the captured nodes that has one.
    pub(super) fn dictionary_variant(&self) -> Option<ThemeVariant> {
        self.declared_variant().cloned().unwrap_or_else(|| variant_of(&self.held))
    }

    pub(super) fn declared_variant(&self) -> Option<&Option<ThemeVariant>> {
        self.declared_variant.get()
    }

    /// The content that is built with `service_provider` was declared when the nearest dictionary had this `variant`: it gets the
    /// resources it would have got then, whatever key the dictionary has by now.
    pub(super) fn set_declared_variant(service_provider: &Rc<dyn IServiceProvider>, variant: Option<ThemeVariant>) {
        if let Some(this) = Self::of(service_provider) {
            let _ = this.declared_variant.set(variant);
        }
    }

    fn get_parent_stack_provider_from_services(&self) -> Option<Rc<dyn IFerroXamlIlEagerParentStackProvider>> {
        self.parent_provider
            .as_ref()?
            .get_service_of::<Rc<dyn IFerroXamlIlParentStackProvider>>()?
            .as_eager_parent_stack_provider()
    }
}

impl IRootObjectProvider for DeferredParentServiceProvider {
    fn root_object(&self) -> Option<BoxedValue> {
        self.root_object.clone()
    }

    fn intermediate_root_object(&self) -> Option<BoxedValue> {
        self.root_object.clone()
    }
}

impl IFerroXamlIlControlTemplateProvider for DeferredParentServiceProvider {}

impl IFerroXamlIlParentStackProvider for DeferredParentServiceProvider {
    fn parents(&self) -> Vec<BoxedValue> {
        self.stack().iter().rev().cloned().collect()
    }

    fn as_eager_parent_stack_provider(self: Rc<Self>) -> Option<Rc<dyn IFerroXamlIlEagerParentStackProvider>> {
        Some(self)
    }
}

impl IFerroXamlIlEagerParentStackProvider for DeferredParentServiceProvider {
    fn direct_parents_stack(&self) -> Rc<Vec<BoxedValue>> {
        self.stack().clone()
    }

    fn parent_provider(&self) -> Option<Rc<dyn IFerroXamlIlEagerParentStackProvider>> {
        if let Some(provider) = &*self.parent_stack_provider.borrow() {
            return provider.clone();
        }
        let provider = self.get_parent_stack_provider_from_services();
        *self.parent_stack_provider.borrow_mut() = Some(provider.clone());
        provider
    }
}

impl IServiceProvider for DeferredParentServiceProvider {
    fn get_service(&self, service_type: TypeId) -> Option<Rc<dyn Any>> {
        #[cfg(all(feature = "hot-reload", debug_assertions))]
        if let Some(value) = self.event_context.get_service(service_type) { return Some(value); }
        if let Some(scope) = name_scope_service(service_type, &self.name_scope) {
            return Some(scope);
        }
        if let Some(this) = service(service_type, || -> Rc<dyn IFerroXamlIlParentStackProvider> { self.this() }) {
            return Some(this);
        }
        if let Some(this) = service(service_type, || -> Rc<dyn IRootObjectProvider> { self.this() }) {
            return Some(this);
        }
        if let Some(this) = service(service_type, || -> Rc<dyn IFerroXamlIlControlTemplateProvider> { self.this() }) {
            return Some(this);
        }
        if service_type == TypeId::of::<Rc<dyn IRuntimePlatform>>() {
            if self.runtime_platform.borrow().is_none() {
                *self.runtime_platform.borrow_mut() = FerroLocator::current().get_service::<dyn IRuntimePlatform>();
            }
            let platform = self.runtime_platform.borrow().clone()?;
            return Some(Rc::new(platform));
        }
        // The provider itself ([`of`](Self::of)).
        if let Some(this) = service(service_type, || self.this()) {
            return Some(this);
        }
        self.parent_provider.as_ref()?.get_service(service_type)
    }
}

/// The name scope service: asked for as the contract handle or as the
/// property-value handle.
fn name_scope_service(service_type: TypeId, scope: &NameScopeRef) -> Option<Rc<dyn Any>> {
    service(service_type, || -> Rc<dyn INameScope> { scope.0.clone() }).or_else(|| service(service_type, || scope.clone()))
}

/// Parent resource nodes are often the same (e.g. most values in a
/// resource dictionary), cache the last ones.
struct LastParentStack {
    parent_stack_provider: Weak<dyn IFerroXamlIlParentStackProvider>,
    resource_nodes: Weak<CapturedResourceNodes>,
}

impl LastParentStack {
    fn is_equivalent_to(
        &self,
        parent_stack_provider: &Rc<dyn IFerroXamlIlParentStackProvider>,
        resource_nodes: &[BoxedValue],
    ) -> Option<Rc<CapturedResourceNodes>> {
        let last_parent_stack_provider = self.parent_stack_provider.upgrade()?;
        let last_resource_nodes = self.resource_nodes.upgrade()?;
        if !std::ptr::addr_eq(Rc::as_ptr(parent_stack_provider), Rc::as_ptr(&last_parent_stack_provider))
            || resource_nodes.len() != last_resource_nodes.nodes.len()
        {
            return None;
        }

        let same = resource_nodes
            .iter()
            .zip(last_resource_nodes.nodes.iter())
            .all(|(a, b)| b.upgrade().is_some_and(|b| ValueTypes::identity_equals(Some(a), Some(&b))));
        same.then_some(last_resource_nodes)
    }
}

ferroui_base::ferro_thread_local! {
    static RESOURCE_NODE_BUFFER: RefCell<Vec<BoxedValue>> = RefCell::new(Vec::with_capacity(8));
    static LAST_PARENT_STACK: RefCell<Option<LastParentStack>> = const { RefCell::new(None) };
    static LAST_APPLICATION_PROVIDER: RefCell<Option<Rc<ApplicationParentStackProvider>>> = const { RefCell::new(None) };
    static EMPTY_PARENT_STACK_PROVIDER: Rc<EmptyParentStackProvider> =
        Rc::new(EmptyParentStackProvider { stack: Rc::new(Vec::new()) });
}

/// The marker a root service provider answers with when it is asked for
/// the runtime platform and none was registered when it was created: the
/// state in which the managed provider throws "IRuntimePlatform was not
/// registered".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuntimePlatformNotRegistered;

/// The helpers compiled markup calls at run time. The names carry the
/// version of the contract between the compiler and the runtime.
pub struct XamlIlRuntimeHelpers;

impl XamlIlRuntimeHelpers {
    /// `serviceProvider.GetService<IRuntimePlatform>()` with the behaviour
    /// of the service providers of this type: the platform, `None` from a
    /// provider that does not know the service, and the error of the root
    /// service provider when no platform was registered.
    pub fn get_runtime_platform(
        service_provider: &Rc<dyn IServiceProvider>,
    ) -> Result<Option<Rc<dyn IRuntimePlatform>>, XamlLoadError> {
        if let Some(platform) = service_provider.get_service_of::<Rc<dyn IRuntimePlatform>>() {
            return Ok(Some(platform));
        }
        if service_provider.get_service_of::<RuntimePlatformNotRegistered>().is_some() {
            return Err(XamlLoadError::with_message("IRuntimePlatform was not registered"));
        }
        Ok(None)
    }

    /// Creates the deferred content of a template whose result is a control.
    ///
    /// A provider without a parent stack or root object service is an error (#567).
    pub fn deferred_transformation_factory_v1(
        builder: DeferredContentBuilder,
        provider: &Rc<dyn IServiceProvider>,
    ) -> Result<Rc<DeferredContent>, XamlLoadError> {
        Self::deferred_transformation_factory_v2::<ferroui_base::Ref<ferroui_controls::Control>>(builder, provider)
    }

    /// Creates deferred content whose result is a `T`.
    ///
    /// The managed original returns the build function as a delegate; a
    /// function cannot be an untyped value here, so the deferred content
    /// object stands for it. A provider without a parent stack or root object
    /// service is an error (#567).
    pub fn deferred_transformation_factory_v2<T: 'static>(
        builder: DeferredContentBuilder,
        provider: &Rc<dyn IServiceProvider>,
    ) -> Result<Rc<DeferredContent>, XamlLoadError> {
        Self::try_deferred_transformation_factory_for(ValueType::of::<T>(), builder, provider)
    }

    /// Creates deferred content whose result is a `T`: captures the
    /// resource nodes above the declaration, the root object and the name
    /// scope from `provider`. A provider without a parent stack or root object
    /// service is an error (#567).
    pub fn deferred_transformation_factory_v3<T: 'static>(
        builder: DeferredContentBuilder,
        provider: &Rc<dyn IServiceProvider>,
    ) -> Result<Rc<DeferredContent>, XamlLoadError> {
        Self::try_deferred_transformation_factory_for(ValueType::of::<T>(), builder, provider)
    }

    /// The factory with the result type given as a value: what untyped
    /// callers (the loader, metadata) use in place of the type argument. The
    /// "any value" type ([`ValueType::object`]) accepts every result. A
    /// provider without a parent stack or root object service is an error.
    pub fn try_deferred_transformation_factory_for(
        result_type: ValueType,
        builder: DeferredContentBuilder,
        provider: &Rc<dyn IServiceProvider>,
    ) -> Result<Rc<DeferredContent>, XamlLoadError> {
        Ok(DeferredContent::new(DeferredCapture::capture(provider)?, builder, result_type,
            #[cfg(all(feature = "hot-reload", debug_assertions))]
            crate::reload_events::DeferredEventContext::capture(&**provider),
        ))
    }

    /// [`try_deferred_transformation_factory_for`](Self::try_deferred_transformation_factory_for)
    /// with the context of compiled markup as the provider: the same capture, taken from the
    /// context, which shares it among the declarations made while its parent stack, root
    /// object and services stay the same (#1519).
    pub(crate) fn deferred_content_in(
        result_type: ValueType,
        builder: DeferredContentBuilder,
        context: &Rc<super::XamlIlContext>,
    ) -> Result<Rc<DeferredContent>, XamlLoadError> {
        Ok(Self::deferred_content_of(result_type, builder, context.deferred_capture()?, context))
    }

    /// Deferred content declared in `context` that sees the resources of `capture`.
    pub(crate) fn deferred_content_of(
        result_type: ValueType,
        builder: DeferredContentBuilder,
        capture: DeferredCapture,
        #[cfg_attr(not(all(feature = "hot-reload", debug_assertions)), allow(unused_variables))]
        context: &Rc<super::XamlIlContext>,
    ) -> Rc<DeferredContent> {
        DeferredContent::new(capture, builder, result_type,
            #[cfg(all(feature = "hot-reload", debug_assertions))]
            crate::reload_events::DeferredEventContext::capture(&**context),
        )
    }

    fn as_resource_nodes_stack(provider: &Rc<dyn IFerroXamlIlParentStackProvider>) -> Rc<CapturedResourceNodes> {
        let mut buffer = RESOURCE_NODE_BUFFER.with(|buffer| std::mem::take(&mut *buffer.borrow_mut()));
        buffer.clear();

        match provider.clone().as_eager_parent_stack_provider() {
            Some(eager_provider) => {
                let mut enumerator = EagerParentStackEnumerator::new(Some(eager_provider));

                while let Some(parent) = enumerator.try_get_next() {
                    if is_resource_node(&parent) {
                        buffer.push(parent);
                    }
                }
            }
            None => {
                for item in provider.parents() {
                    if is_resource_node(&item) {
                        buffer.push(item);
                    }
                }
            }
        }

        // The immediate parent should be last in the stack.
        buffer.reverse();

        let cached = LAST_PARENT_STACK
            .with(|last| last.borrow().as_ref().and_then(|last| last.is_equivalent_to(provider, &buffer)));
        let resource_nodes = match cached {
            Some(resource_nodes) => resource_nodes,
            None => {
                let resource_nodes = CapturedResourceNodes::new(buffer.iter().map(WeakValue::new).collect());
                LAST_PARENT_STACK.with(|last| {
                    *last.borrow_mut() = Some(LastParentStack {
                        parent_stack_provider: Rc::downgrade(provider),
                        resource_nodes: Rc::downgrade(&resource_nodes),
                    })
                });
                resource_nodes
            }
        };

        buffer.clear();
        RESOURCE_NODE_BUFFER.with(|slot| *slot.borrow_mut() = buffer);
        resource_nodes
    }

    /// The provider as an eager provider: itself if it is one, a wrapper
    /// that snapshots its parents otherwise.
    pub fn as_eager_parent_stack_provider(
        provider: Rc<dyn IFerroXamlIlParentStackProvider>,
    ) -> Rc<dyn IFerroXamlIlEagerParentStackProvider> {
        match provider.clone().as_eager_parent_stack_provider() {
            Some(eager) => eager,
            None => XamlIlParentStackProviderWrapper::new(provider),
        }
    }

    /// Applies the value of a markup extension that is not assignable to
    /// the property it was provided for: a binding is bound to the property,
    /// the unset value marker is set on it.
    ///
    /// `property` is the registered property (`&'static FerroProperty`) or
    /// whatever else identifies the target member.
    pub fn apply_non_matching_markup_extension_v1(
        target: Option<&BoxedValue>,
        property: Option<&BoxedValue>,
        _prov: &Rc<dyn IServiceProvider>,
        value: Option<&BoxedValue>,
    ) -> Result<(), XamlLoadError> {
        let ferro_property = property.and_then(|p| p.downcast_ref::<&'static FerroProperty>().copied());
        let describe = |value: Option<&BoxedValue>| match value {
            Some(value) => ValueTypes::try_to_string(&**value).unwrap_or_else(|| (**value).type_name().to_string()),
            None => "(null)".to_string(),
        };
        let target_object = || {
            target.and_then(as_object).ok_or_else(|| {
                XamlLoadError::with_message(format!(
                    "Unable to cast object of type '{}' to type 'FerroObject'.",
                    target.map_or("(null)", |t| (**t).type_name())
                ))
            })
        };

        if let Some(binding) = value.and_then(binding_of) {
            match ferro_property {
                Some(p) => {
                    target_object()?.bind_binding(p, &*binding);
                    Ok(())
                }
                None => Err(XamlLoadError::with_message(format!(
                    "Attempt to apply binding to non-ferro property {}",
                    describe(property)
                ))),
            }
        } else if let Some(unset) = value.and_then(|v| v.downcast_ref::<UnsetValueType>()) {
            if let Some(p) = ferro_property {
                target_object()?.set_value_untyped(p, unset, BindingPriority::LocalValue);
            }
            Ok(())
        } else {
            Err(XamlLoadError::with_message(format!(
                "Don't know what to do with {}",
                value.map_or("(null)", |v| (**v).type_name())
            )))
        }
    }

    /// Creates the service provider that offers the services built on a
    /// compiled context (`compiled`): the type resolver.
    pub fn create_inner_service_provider_v1(compiled: Rc<dyn IServiceProvider>) -> Rc<dyn IServiceProvider> {
        Rc::new(InnerServiceProvider { compiled_provider: compiled, resolver: RefCell::new(None) })
    }

    /// Creates the service provider a document is built with when it is
    /// not loaded into another one.
    pub fn create_root_service_provider_v2() -> Rc<dyn IServiceProvider> {
        RootServiceProvider::new(NameScopeRef::new(NameScope::new()), None)
    }

    /// Creates the service provider a document is built with:
    /// `parent_service_provider` is the one of the place the document is
    /// loaded into (an include, a template being instantiated).
    pub fn create_root_service_provider_v3(
        parent_service_provider: Option<Rc<dyn IServiceProvider>>,
    ) -> Rc<dyn IServiceProvider> {
        RootServiceProvider::new(NameScopeRef::new(NameScope::new()), parent_service_provider)
    }
}

pub(super) fn is_resource_node(value: &BoxedValue) -> bool {
    <XamlResourceNode as crate::FromXamlObject>::from_xaml_object(value).is_some()
}

/// `value is BindingBase`: the binding an untyped value holds, if it holds
/// one. A binding is boxed as its concrete reference object; the binding
/// classes of the framework are recognised directly, any other one through
/// the registered cast to the binding contract.
pub(crate) fn binding_of(value: &BoxedValue) -> Option<Rc<dyn BindingBase>> {
    use crate::markup_extensions::{CompiledBindingExtension, DynamicResourceExtension, ReflectionBindingExtension};
    use ferroui_base::data::{CompiledBinding, MultiBinding, ReflectionBinding, TemplateBinding};
    use ferroui_markup::data::Binding;

    macro_rules! concrete {
        ($($type_:ty),*) => {$(
            if let Some(binding) = rc_of::<$type_>(value) {
                return Some(binding);
            }
        )*};
    }
    concrete!(
        CompiledBinding,
        ReflectionBinding,
        Binding,
        TemplateBinding,
        MultiBinding,
        DynamicResourceExtension,
        CompiledBindingExtension,
        ReflectionBindingExtension
    );
    ferroui_base::metadata::from_markup_value::<Rc<dyn BindingBase>>(&Some(value.clone()))
}

struct InnerServiceProvider {
    compiled_provider: Rc<dyn IServiceProvider>,
    resolver: RefCell<Option<Rc<dyn IXamlTypeResolver>>>,
}

impl IServiceProvider for InnerServiceProvider {
    fn get_service(&self, service_type: TypeId) -> Option<Rc<dyn Any>> {
        if service_type != TypeId::of::<Rc<dyn IXamlTypeResolver>>() {
            return None;
        }
        if self.resolver.borrow().is_none() {
            // Without the namespaces of the document there is no resolver
            // (the managed original fails here; a missing service lets the
            // caller report it).
            let ns_info = self.compiled_provider.get_service_of::<Rc<dyn IFerroXamlIlXmlNamespaceInfoProvider>>()?;
            let resolver: Rc<dyn IXamlTypeResolver> = Rc::new(XamlTypeResolver { ns_info });
            *self.resolver.borrow_mut() = Some(resolver);
        }
        let resolver = self.resolver.borrow().clone()?;
        Some(Rc::new(resolver))
    }
}

struct XamlTypeResolver {
    ns_info: Rc<dyn IFerroXamlIlXmlNamespaceInfoProvider>,
}

impl XamlTypeResolver {
    /// `Assembly.Load(name).GetType(namespace + "." + name)`: the type
    /// named `name` in `namespace` that the assembly declares.
    ///
    /// The types the compiler resolved for the entry come first: a compiled
    /// document names the types of its reflection-binding paths, which are found
    /// without the process-wide tables of types (which a build may leave empty).
    fn find(entry: &FerroXamlIlXmlNamespaceInfo, name: &str) -> Option<CastTarget> {
        if let Some(resolved) = entry.find_type(name) {
            return Some(resolved);
        }
        let assembly = MarkupAssembly::find(&entry.clr_assembly_name())?;
        let namespace = entry.clr_namespace();
        let in_assembly =
            |module_path: &str| MarkupAssembly::of_module(module_path).is_some_and(|a| std::ptr::eq(a, assembly));

        if let Some(class) = TypeInfo::find(&namespace, name).filter(|t| in_assembly(t.module_path())) {
            return Some(CastTarget::Class(class));
        }
        let markup = MarkupType::find(&namespace, name).filter(|t| in_assembly(t.module_path))?;
        match markup.type_info {
            Some(class) => Some(CastTarget::Class(class())),
            None => markup.handle().map(CastTarget::Value),
        }
    }
}

impl IXamlTypeResolver for XamlTypeResolver {
    fn resolve(&self, qualified_type_name: &str) -> Result<CastTarget, XamlLoadError> {
        let (ns, name) = match qualified_type_name.split_once(':') {
            Some((ns, name)) => (ns, name),
            None => ("", qualified_type_name),
        };
        let namespaces = self.ns_info.xml_namespaces();
        let Some(lst) = namespaces.get(ns) else {
            return Err(XamlLoadError::with_message(format!(
                "Unable to resolve namespace for type {qualified_type_name}"
            )));
        };
        let resolvable = lst.iter().filter(|e| !e.clr_assembly_name().is_empty());
        for entry in resolvable.clone() {
            if let Some(resolved) = Self::find(entry, name) {
                return Ok(resolved);
            }
        }

        let locations: Vec<String> = resolvable
            .map(|e| format!("`clr-namespace:{};assembly={}`", e.clr_namespace(), e.clr_assembly_name()))
            .collect();
        Err(XamlLoadError::with_message(format!(
            "Unable to resolve type {qualified_type_name} from any of the following locations: {}",
            locations.join(",")
        )))
    }
}

struct RootServiceProvider {
    name_scope: NameScopeRef,
    parent_service_provider: Option<Rc<dyn IServiceProvider>>,
    runtime_platform: Option<Rc<dyn IRuntimePlatform>>,
    parent_stack_provider: RefCell<Option<Rc<dyn IFerroXamlIlParentStackProvider>>>,
}

impl RootServiceProvider {
    fn new(name_scope: NameScopeRef, parent_service_provider: Option<Rc<dyn IServiceProvider>>) -> Rc<dyn IServiceProvider> {
        Rc::new(Self {
            name_scope,
            parent_service_provider,
            runtime_platform: FerroLocator::current().get_service::<dyn IRuntimePlatform>(),
            parent_stack_provider: RefCell::new(None),
        })
    }

    fn create_parent_stack_provider(&self) -> Rc<dyn IFerroXamlIlParentStackProvider> {
        self.parent_service_provider
            .as_ref()
            .and_then(|parent| parent.get_service_of::<Rc<dyn IFerroXamlIlParentStackProvider>>())
            .unwrap_or_else(|| Self::get_parent_stack_provider_for_application(Application::current()))
    }

    fn get_parent_stack_provider_for_application(
        application: Option<ferroui_base::Ref<Application>>,
    ) -> Rc<dyn IFerroXamlIlParentStackProvider> {
        match application {
            None => EMPTY_PARENT_STACK_PROVIDER.with(|empty| empty.clone()),
            Some(application) => ApplicationParentStackProvider::get_for_application(&application),
        }
    }
}

impl IServiceProvider for RootServiceProvider {
    fn get_service(&self, service_type: TypeId) -> Option<Rc<dyn Any>> {
        // A document has its own namescope and root provider, but its explicit
        // development ownership services must survive this loading boundary.
        #[cfg(all(feature = "hot-reload", debug_assertions))]
        if service_type == TypeId::of::<Rc<crate::reload_events::EventGeneration>>()
            || service_type == TypeId::of::<Rc<crate::reload_events::ReloadCodeBehind>>()
        {
            return self.parent_service_provider.as_ref()?.get_service(service_type);
        }
        if let Some(scope) = name_scope_service(service_type, &self.name_scope) {
            return Some(scope);
        }
        if service_type == TypeId::of::<Rc<dyn IRuntimePlatform>>() {
            // The managed original throws here when the platform was not
            // registered. A service lookup has no error channel, so the
            // service is absent and the provider answers for the marker
            // below instead: callers that need the platform turn it into
            // the error (see `XamlIlRuntimeHelpers::get_runtime_platform`).
            let platform = self.runtime_platform.clone()?;
            return Some(Rc::new(platform));
        }
        if service_type == TypeId::of::<RuntimePlatformNotRegistered>() && self.runtime_platform.is_none() {
            return Some(Rc::new(RuntimePlatformNotRegistered));
        }
        service(service_type, || -> Rc<dyn IFerroXamlIlParentStackProvider> {
            if let Some(provider) = &*self.parent_stack_provider.borrow() {
                return provider.clone();
            }
            let provider = self.create_parent_stack_provider();
            *self.parent_stack_provider.borrow_mut() = Some(provider.clone());
            provider
        })
    }
}

/// The parent stack of a document that is loaded on its own: the
/// application object, whose resources and styles apply to everything.
struct ApplicationParentStackProvider {
    application: WeakRef<Application>,
}

impl ApplicationParentStackProvider {
    fn get_for_application(application: &ferroui_base::Ref<Application>) -> Rc<ApplicationParentStackProvider> {
        LAST_APPLICATION_PROVIDER.with(|last| {
            let mut last = last.borrow_mut();
            match &*last {
                Some(provider) if provider.application.points_to(application) => provider.clone(),
                _ => {
                    let provider = Rc::new(ApplicationParentStackProvider { application: application.downgrade() });
                    *last = Some(provider.clone());
                    provider
                }
            }
        })
    }
}

impl IFerroXamlIlParentStackProvider for ApplicationParentStackProvider {
    fn parents(&self) -> Vec<BoxedValue> {
        match self.application.upgrade() {
            Some(application) => vec![Rc::new(application) as BoxedValue],
            None => Vec::new(),
        }
    }

    fn as_eager_parent_stack_provider(self: Rc<Self>) -> Option<Rc<dyn IFerroXamlIlEagerParentStackProvider>> {
        Some(self)
    }
}

impl IFerroXamlIlEagerParentStackProvider for ApplicationParentStackProvider {
    fn direct_parents_stack(&self) -> Rc<Vec<BoxedValue>> {
        Rc::new(self.parents())
    }

    fn parent_provider(&self) -> Option<Rc<dyn IFerroXamlIlEagerParentStackProvider>> {
        None
    }
}

struct EmptyParentStackProvider {
    stack: Rc<Vec<BoxedValue>>,
}

impl IFerroXamlIlParentStackProvider for EmptyParentStackProvider {
    fn parents(&self) -> Vec<BoxedValue> {
        Vec::new()
    }

    fn as_eager_parent_stack_provider(self: Rc<Self>) -> Option<Rc<dyn IFerroXamlIlEagerParentStackProvider>> {
        Some(self)
    }
}

impl IFerroXamlIlEagerParentStackProvider for EmptyParentStackProvider {
    fn direct_parents_stack(&self) -> Rc<Vec<BoxedValue>> {
        self.stack.clone()
    }

    fn parent_provider(&self) -> Option<Rc<dyn IFerroXamlIlEagerParentStackProvider>> {
        None
    }
}

ferro_markup_type!(class DeferredContentBuilder {
    handles: [DeferredContentBuilder],
});

ferro_markup_type!(class DeferredContent {
    this: Rc<DeferredContent>,
    handles: [DeferredContent, Rc<DeferredContent>, Option<Rc<DeferredContent>>],
    interfaces: [Rc<dyn IDeferredContent>],
    methods: [
        try fn Build(Option<Rc<dyn IServiceProvider>>) -> Option<BoxedValue> =>
            |this: &Rc<DeferredContent>, service_provider: Option<Rc<dyn IServiceProvider>>| {
                this.try_build_with(service_provider.as_ref()).map(|built| built.result)
            },
    ],
});

ferro_markup_type!(static XamlIlRuntimeHelpers {
    methods: [
        static try fn DeferredTransformationFactoryV1(DeferredContentBuilder, Rc<dyn IServiceProvider>) -> Rc<DeferredContent> =>
            |builder: DeferredContentBuilder, provider: Rc<dyn IServiceProvider>| {
                XamlIlRuntimeHelpers::try_deferred_transformation_factory_for(
                    ValueType::of::<ferroui_base::Ref<ferroui_controls::Control>>(),
                    builder,
                    &provider,
                )
            },
        static try fn DeferredTransformationFactoryV2(DeferredContentBuilder, Rc<dyn IServiceProvider>) -> Rc<DeferredContent> =>
            |builder: DeferredContentBuilder, provider: Rc<dyn IServiceProvider>| {
                XamlIlRuntimeHelpers::try_deferred_transformation_factory_for(ValueType::object(), builder, &provider)
            },
        static try fn DeferredTransformationFactoryV3(DeferredContentBuilder, Rc<dyn IServiceProvider>) -> Rc<DeferredContent> =>
            |builder: DeferredContentBuilder, provider: Rc<dyn IServiceProvider>| {
                XamlIlRuntimeHelpers::try_deferred_transformation_factory_for(ValueType::object(), builder, &provider)
            },
        static fn AsEagerParentStackProvider(Rc<dyn IFerroXamlIlParentStackProvider>) -> Rc<dyn IFerroXamlIlEagerParentStackProvider> =>
            XamlIlRuntimeHelpers::as_eager_parent_stack_provider,
        static try fn ApplyNonMatchingMarkupExtensionV1(Option<BoxedValue>, Option<BoxedValue>, Rc<dyn IServiceProvider>, Option<BoxedValue>) =>
            |target: Option<BoxedValue>, property: Option<BoxedValue>, prov: Rc<dyn IServiceProvider>, value: Option<BoxedValue>| {
                XamlIlRuntimeHelpers::apply_non_matching_markup_extension_v1(
                    target.as_ref(),
                    property.as_ref(),
                    &prov,
                    value.as_ref(),
                )
            },
        static fn CreateInnerServiceProviderV1(Rc<dyn IServiceProvider>) -> Rc<dyn IServiceProvider> =>
            XamlIlRuntimeHelpers::create_inner_service_provider_v1,
        static fn CreateRootServiceProviderV2() -> Rc<dyn IServiceProvider> =>
            XamlIlRuntimeHelpers::create_root_service_provider_v2,
        static fn CreateRootServiceProviderV3(Option<Rc<dyn IServiceProvider>>) -> Rc<dyn IServiceProvider> =>
            XamlIlRuntimeHelpers::create_root_service_provider_v3,
    ],
});
