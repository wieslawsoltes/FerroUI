//! Port of `MarkupExtensions/DynamicResourceExtension.cs`.

use super::StaticResourceExtension;
use crate::data::{DynamicResourceAnchor, DynamicResourceExpression, HeldAnchor, ResourceAdapter};
use crate::object_casts::resource_key_of;
use crate::xaml_il::runtime::{IFerroXamlIlParentStackProvider, XamlIlContext};
use crate::{FromXamlObject, IProvideValueTarget, ServiceProviderExtensions};
use ferroui_base::controls::{IResourceProvider, IThemeVariantProvider, ResourceHostRef, ResourceKey};
use ferroui_base::data::{BindingBase, BindingExpressionBase, BindingPriority};
use ferroui_base::metadata::IServiceProvider;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{ferro_markup_type, BoxedValue, FerroObject, FerroProperty, Ref, StyledElement};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// `{DynamicResource Key}`: a binding to a resource, which follows changes
/// of the resources and of the theme variant.
pub struct DynamicResourceExtension {
    this: Weak<DynamicResourceExtension>,
    // Deviation (DEVIATIONS.md, Markup metadata and markup events): held as
    // its expressions hold it, an element or a host weakly, where the managed
    // extension holds `_anchor`.
    anchor: RefCell<Option<HeldAnchor>>,
    priority: Cell<BindingPriority>,
    theme_variant: RefCell<Option<ThemeVariant>>,
    resource_key: RefCell<Option<BoxedValue>>,
    /// The key the expressions of the extension look up, made from
    /// `resource_key` by the first of them: a text key is one shared string
    /// for all of them, where each made a copy of its own.
    lookup_key: RefCell<Option<ResourceKey>>,
    /// What makes a resource a value of the property, for a property of a host language.
    adapter: Option<ResourceAdapter>,
}

impl DynamicResourceExtension {
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            anchor: RefCell::new(None),
            priority: Cell::new(BindingPriority::LocalValue),
            theme_variant: RefCell::new(None),
            resource_key: RefCell::new(None),
            lookup_key: RefCell::new(None),
            adapter: None,
        })
    }

    /// Creates an extension for a host language. `host` or `provider` is where an object that is no element looks, `priority`
    /// the one of a value that is bound, and `adapter` makes the resource a value of a property whose values only the host
    /// language knows.
    #[doc(hidden)]
    pub fn for_language(
        key: ResourceKey,
        host: Option<ResourceHostRef>,
        provider: Option<Rc<dyn IResourceProvider>>,
        theme_variant: Option<ThemeVariant>,
        priority: BindingPriority,
        adapter: Option<ResourceAdapter>,
    ) -> Rc<Self> {
        let anchor = match host {
            Some(ResourceHostRef::Element(element)) => Some(DynamicResourceAnchor::Element(element)),
            Some(host) => Some(DynamicResourceAnchor::Host(host)),
            None => provider.map(DynamicResourceAnchor::Provider),
        };
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            anchor: RefCell::new(anchor.map(HeldAnchor::from)),
            priority: Cell::new(priority),
            theme_variant: RefCell::new(theme_variant),
            resource_key: RefCell::new(None),
            lookup_key: RefCell::new(Some(key)),
            adapter,
        })
    }

    /// Creates the extension with a resource key.
    pub fn with_resource_key(resource_key: Option<BoxedValue>) -> Rc<Self> {
        let this = Self::new();
        this.set_resource_key(resource_key);
        this
    }

    /// The binding of a setter in a table of styles, whose key is known by its text alone.
    pub(crate) fn binding_of(key: &'static str) -> Rc<dyn BindingBase> {
        let this = Self::new();
        *this.lookup_key.borrow_mut() = Some(ResourceKey::from(key));
        this
    }

    /// The key of the resource: text, a type or any other value.
    pub fn resource_key(&self) -> Option<BoxedValue> {
        let key = self.resource_key.borrow().clone();
        // One that was made for a text to look up has no value of it yet.
        key.or_else(|| Some(Rc::new(self.lookup_key.borrow().as_ref()?.as_str()?.to_string())))
    }

    pub fn set_resource_key(&self, value: Option<BoxedValue>) {
        *self.resource_key.borrow_mut() = value;
        *self.lookup_key.borrow_mut() = None;
    }

    /// The key the expressions look up, `None` without a resource key.
    fn lookup_key(&self) -> Option<ResourceKey> {
        if let Some(key) = &*self.lookup_key.borrow() {
            return Some(key.clone());
        }
        let key = resource_key_of(self.resource_key.borrow().as_ref()?);
        *self.lookup_key.borrow_mut() = Some(key.clone());
        Some(key)
    }

    /// Captures the context of the place the extension is declared in (the
    /// anchor to find resources from, the theme variant of a theme
    /// dictionary, the priority inside a control template) and returns the
    /// extension itself: it is the binding.
    pub fn provide_value(&self, service_provider: &Rc<dyn IServiceProvider>) -> Rc<DynamicResourceExtension> {
        let place = Place::of(service_provider);
        if place.in_control_template {
            self.priority.set(BindingPriority::Template);
        }
        if let Some(anchor) = place.anchor {
            *self.anchor.borrow_mut() = anchor;
        }
        *self.theme_variant.borrow_mut() = place.theme_variant;

        let this = self.this.upgrade().expect("the extension is alive while it is used");
        #[cfg(all(feature = "hot-reload", debug_assertions))]
        crate::reload_resources::record(this.clone());
        this
    }

    /// The extension as the binding contract.
    pub fn as_binding(&self) -> Rc<dyn BindingBase> {
        self.this.upgrade().expect("the extension is alive while it is used")
    }
}

/// What a dynamic resource takes from the place it is declared in, read from
/// the service provider of that place.
struct Place {
    /// The content of a control template is being built: the resource is
    /// bound at the template priority.
    in_control_template: bool,
    /// The anchor to find resources from, when the provide-value target is
    /// not an element (an element finds them itself): the nearest parent
    /// that is an element, a resource provider or a resource host, if there
    /// is one. `None` for a target that is an element.
    anchor: Option<Option<HeldAnchor>>,
    /// The theme variant of the theme dictionary the place is in. `None` for a target that is an
    /// element, which has one of its own.
    theme_variant: Option<ThemeVariant>,
}

impl Place {
    fn of(service_provider: &Rc<dyn IServiceProvider>) -> Self {
        Self::read(service_provider, XamlIlContext::of(service_provider).as_ref())
    }

    /// The place `service_provider` describes, which is `context` where it is a compiled one.
    fn read(service_provider: &Rc<dyn IServiceProvider>, context: Option<&Rc<XamlIlContext>>) -> Self {
        let target_is_element = context.and_then(|context| context.target_is_element()).unwrap_or_else(|| {
            let provide_target = service_provider.get_service_of::<Rc<dyn IProvideValueTarget>>();
            let target_object = provide_target.and_then(|t| t.target_object());
            target_object.as_ref().is_some_and(|t| <Ref<StyledElement>>::from_xaml_object(t).is_some())
        });
        let in_control_template = match context {
            Some(context) => context.is_in_control_template(),
            None => service_provider.is_in_control_template(),
        };
        if target_is_element {
            return Self { in_control_template, anchor: None, theme_variant: None };
        }

        // The rest depends on the parents and services of the place, not on the target. A
        // compiled context keeps each part for the stack up to the nearest parent that part can
        // take something from: the setters of a control theme and the elements of a template are
        // pushed and popped above it without changing it. Any other service provider is asked
        // each time.
        let (variant, anchor) = match context {
            None => (Rc::new(VariantPlace::of(service_provider, None)), find_anchor(service_provider)),
            Some(context) => (
                context.for_stack(VARIANT, VariantPlace::looks_at, || VariantPlace::of(service_provider, Some(context))),
                context.for_stack(ANCHOR, AnchorPlace::looks_at, || AnchorPlace(find_anchor(service_provider))).0.clone(),
            ),
        };
        Self {
            in_control_template,
            anchor: Some(anchor),
            // The key of a provider is read for each resource, as the walk read it.
            theme_variant: variant.theme_variant_providers.iter().find_map(|provider| provider.key()).or_else(|| variant.declared.clone()),
        }
    }
}

/// The kinds of [`XamlIlContext::for_stack`] of a place.
const VARIANT: usize = 0;
const ANCHOR: usize = 1;

/// What a dynamic resource takes from the theme dictionaries of its place.
struct VariantPlace {
    /// The parents that are theme variant providers, the nearest first: the
    /// theme variant is the key of the first that has one.
    theme_variant_providers: Vec<Rc<dyn IThemeVariantProvider>>,
    /// What the dictionaries around content that waited for a reader gave when it was declared ([`XamlIlContext::declared_variant`]).
    declared: Option<ThemeVariant>,
}

impl VariantPlace {
    fn of(service_provider: &Rc<dyn IServiceProvider>, context: Option<&Rc<XamlIlContext>>) -> Self {
        let (theme_variant_providers, declared) = context.and_then(|context| context.declared_variant()).unwrap_or_else(|| {
            let stack = service_provider.get_service_of::<Rc<dyn IFerroXamlIlParentStackProvider>>();
            (StaticResourceExtension::theme_variant_providers(stack.as_ref()), None)
        });
        Self { theme_variant_providers, declared }
    }

    /// Whether a parent takes part in it: a theme variant provider.
    fn looks_at(parent: &BoxedValue) -> bool {
        <Rc<dyn IThemeVariantProvider>>::from_xaml_object(parent).is_some()
    }
}

/// The anchor of a dynamic resource whose target is not an element.
struct AnchorPlace(Option<HeldAnchor>);

impl AnchorPlace {
    /// Whether a parent can be the anchor: an element, a resource provider or a
    /// resource host.
    fn looks_at(parent: &BoxedValue) -> bool {
        <Ref<StyledElement>>::from_xaml_object(parent).is_some()
            || <Rc<dyn IResourceProvider>>::from_xaml_object(parent).is_some()
            || ResourceHostRef::from_xaml_object(parent).is_some()
    }
}

/// The nearest parent that is an element, a resource provider or a resource
/// host, in that order of preference: an element anywhere on the stack before
/// a nearer resource provider. One walk asks each parent for what can still
/// be the anchor: a resource provider until one is found, a host while there
/// is neither (a host is taken only where there is no provider).
fn find_anchor(service_provider: &Rc<dyn IServiceProvider>) -> Option<HeldAnchor> {
    let stack = service_provider.get_service_of::<Rc<dyn IFerroXamlIlParentStackProvider>>();
    let (mut element, mut provider, mut host) = (None, None, None);
    StaticResourceExtension::walk_parents(stack.as_ref(), &mut |parent| {
        element = <Ref<StyledElement>>::from_xaml_object(parent);
        if element.is_some() {
            return true;
        }
        if provider.is_none() {
            provider = <Rc<dyn IResourceProvider>>::from_xaml_object(parent);
            if provider.is_none() && host.is_none() {
                host = ResourceHostRef::from_xaml_object(parent);
            }
        }
        false
    });
    element
        .map(DynamicResourceAnchor::Element)
        .or_else(|| provider.map(DynamicResourceAnchor::Provider))
        .or_else(|| host.map(DynamicResourceAnchor::Host))
        .map(HeldAnchor::from)
}

/// `{DynamicResource key}` with a text key, bound to `property` of `target`
/// at the place `context` is at: what creating the extension
/// with the key, [`provide_value`](DynamicResourceExtension::provide_value)
/// and binding the provided extension do, without the extension. The
/// extension of that sequence is reachable from nothing once its one
/// expression is made (the expression keeps the key, the anchor, the theme
/// variant and the priority, not the extension), so the expression is made
/// from the place directly.
///
/// Not used by a development build with hot reload, which records the
/// extension to move its anchor when the document is loaded again.
#[cfg(not(all(feature = "hot-reload", debug_assertions)))]
pub(crate) fn bind_dynamic_resource_at(
    context: &Rc<XamlIlContext>,
    target: &Ref<FerroObject>,
    property: &'static FerroProperty,
    key: &str,
) {
    struct AtPlace<'a> {
        key: &'a str,
        place: Place,
    }

    impl BindingBase for AtPlace<'_> {
        fn create_instance(
            &self,
            _target: &FerroObject,
            _target_property: Option<&'static FerroProperty>,
            _anchor: Option<&Ref<FerroObject>>,
        ) -> Rc<dyn BindingExpressionBase> {
            DynamicResourceExpression::with_held_anchor(
                ResourceKey::from(self.key),
                self.place.anchor.clone().flatten(),
                self.place.theme_variant.clone(),
                if self.place.in_control_template { BindingPriority::Template } else { BindingPriority::LocalValue },
                None,
            )
        }
    }

    let service_provider: Rc<dyn IServiceProvider> = context.clone();
    let _ = target.bind_binding(property, &AtPlace { key, place: Place::read(&service_provider, Some(context)) });
}

#[cfg(all(feature = "hot-reload", debug_assertions))]
impl crate::reload_resources::AnchorOwner for DynamicResourceExtension {
    fn anchor(&self) -> Option<HeldAnchor> {
        self.anchor.borrow().clone()
    }
    fn replace_anchor(&self, anchor: Option<HeldAnchor>) {
        *self.anchor.borrow_mut() = anchor;
    }
}

impl BindingBase for DynamicResourceExtension {
    fn is_resource_reference(&self) -> bool {
        true
    }

    fn resolve_resource(
        &self,
        target: &StyledElement,
        property: &'static FerroProperty,
        found: &mut ferroui_base::data::ResourceFound,
    ) -> Option<Option<BoxedValue>> {
        // At an element the expression looks up from the element, for its theme variant: the anchor and the theme variant
        // of the place are for other targets.
        let key = self.lookup_key()?;
        Some(crate::data::resolve_for_element(&key, target, property, self.adapter.as_ref(), found))
    }

    /// # Panics
    /// Panics if the resource key is not set.
    fn create_instance(
        &self,
        target: &FerroObject,
        target_property: Option<&'static FerroProperty>,
        _anchor: Option<&Ref<FerroObject>>,
    ) -> Rc<dyn BindingExpressionBase> {
        let resource_key = self
            .lookup_key()
            .unwrap_or_else(|| ferroui_base::refuse!(State, ResourceKey::from(""), "DynamicResource must have a ResourceKey."));
        let _ = (target, target_property);
        DynamicResourceExpression::with_held_anchor(
            resource_key,
            self.anchor.borrow().clone(),
            self.theme_variant.borrow().clone(),
            self.priority.get(),
            self.adapter.clone(),
        )
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
}

crate::identity_eq!(DynamicResourceExtension);

ferro_markup_type!(class DynamicResourceExtension {
    this: Rc<DynamicResourceExtension>,
    handles: [Rc<DynamicResourceExtension>, Option<Rc<DynamicResourceExtension>>],
    base: Rc<dyn BindingBase>,
    constructors: [
        () => DynamicResourceExtension::new,
        (Option<BoxedValue>) => DynamicResourceExtension::with_resource_key,
    ],
    properties: [
        ResourceKey: Option<BoxedValue> {
            get: DynamicResourceExtension::resource_key,
            set: DynamicResourceExtension::set_resource_key
        } [ConstructorArgument("resourceKey")],
    ],
    methods: [
        fn ProvideValue(Rc<dyn IServiceProvider>) -> Rc<DynamicResourceExtension> =>
            |this: &Rc<DynamicResourceExtension>, service_provider: Rc<dyn IServiceProvider>| {
                this.provide_value(&service_provider)
            },
    ],
});
