//! Port of `MarkupExtensions/StaticResourceExtension.cs`.

use crate::converters::ColorToBrushConverter;
use crate::object_casts::{actual_theme_variant_of, rc_of, resource_key_of, TargetProperty};
use crate::xaml_il::runtime::{IFerroXamlIlParentStackProvider, ResourcePlace, XamlIlContext};
use crate::{
    EagerParentStackEnumerator, FromXamlObject, IProvideValueTarget, XamlLoadError, XamlResourceNode,
};
use ferroui_base::controls::{IThemeVariantProvider, ResourceKey, ResourceValue};
use ferroui_base::data::core::ValueType;
use ferroui_base::metadata::IServiceProvider;
use ferroui_base::styling::{Setter, ThemeVariant};
use ferroui_base::{ferro_markup_type, BoxedValue, FerroProperty, Ref};
use ferroui_controls::Control;
use ferroui_markup::markup::data::DelayedBinding;
use std::cell::RefCell;
use std::rc::Rc;

/// `{StaticResource Key}`: looks a resource up once, when the document is
/// loaded, in the resource nodes above the place it is used.
pub struct StaticResourceExtension {
    resource_key: RefCell<Option<BoxedValue>>,
}

impl StaticResourceExtension {
    pub fn new() -> Rc<Self> {
        Rc::new(Self { resource_key: RefCell::new(None) })
    }

    /// Creates the extension with a resource key.
    pub fn with_resource_key(resource_key: Option<BoxedValue>) -> Rc<Self> {
        let this = Self::new();
        this.set_resource_key(resource_key);
        this
    }

    /// The key of the resource: text, a type or any other value.
    pub fn resource_key(&self) -> Option<BoxedValue> {
        self.resource_key.borrow().clone()
    }

    pub fn set_resource_key(&self, value: Option<BoxedValue>) {
        *self.resource_key.borrow_mut() = value;
    }

    /// The resource. If it is not found and the target is a control that is
    /// still being initialised, the lookup is repeated when the control is
    /// initialised and the unset value marker is returned for now.
    pub fn provide_value(&self, service_provider: &Rc<dyn IServiceProvider>) -> Result<Option<BoxedValue>, XamlLoadError> {
        Self::provide_value_for(service_provider, self.resource_key().as_ref())
    }

    fn provide_value_for(
        service_provider: &Rc<dyn IServiceProvider>,
        resource_key: Option<&BoxedValue>,
    ) -> Result<Option<BoxedValue>, XamlLoadError> {
        let Some(resource_key) = resource_key else {
            return Err(XamlLoadError::with_message("StaticResourceExtension.ResourceKey must be set."));
        };
        let key = resource_key_of(resource_key);
        if let Some(context) = XamlIlContext::of(service_provider) {
            if let Some(place) = context.resource_place() {
                let property = TargetProperty::of(context.target_property().as_ref());
                return Self::provide_at(&context, place, key, property);
            }
        }

        let stack = service_provider.get_service_of::<Rc<dyn IFerroXamlIlParentStackProvider>>();
        let provide_target = service_provider.get_service_of::<Rc<dyn IProvideValueTarget>>();
        let target_object = provide_target.as_ref().and_then(|t| t.target_object());
        let target_property =
            TargetProperty::of(provide_target.as_ref().and_then(|t| t.target_property()).as_ref());

        let theme_variant = Self::theme_variant_at(target_object.as_ref(), stack.as_ref());
        let target_type = Self::target_type(target_object.as_ref(), target_property.as_ref());

        let found = Self::find_above(stack.as_ref(), &key, theme_variant.as_ref());
        Self::provide(found, key, || target_object, target_property, target_type, theme_variant)
    }

    /// What the extension gives for `target_property` at the `place` in `context`: what it finds with the services of the
    /// context, without asking for them.
    pub(crate) fn provide_at(
        context: &XamlIlContext,
        place: ResourcePlace<'_>,
        key: ResourceKey,
        target_property: Option<TargetProperty>,
    ) -> Result<Option<BoxedValue>, XamlLoadError> {
        let target_type = match place.setter_property {
            Some(property) => Some(ferroui_base::type_names::value_type_of(property)),
            None => target_property.as_ref().map(TargetProperty::property_type),
        };
        let found = place.find(&key);
        Self::provide(found, key, || context.target_object(), target_property, target_type, place.theme_variant)
    }

    /// What the extension gives for the resource `key` that it `found` or not.
    fn provide(
        found: Option<ResourceValue>,
        key: ResourceKey,
        target_object: impl FnOnce() -> Option<BoxedValue>,
        target_property: Option<TargetProperty>,
        target_type: Option<ValueType>,
        #[cfg_attr(not(all(feature = "hot-reload", debug_assertions)), allow(unused_variables))]
        theme_variant: Option<ThemeVariant>,
    ) -> Result<Option<BoxedValue>, XamlLoadError> {
        if let Some(value) = found {
            return Ok(ColorToBrushConverter::convert_to(value, target_type));
        }

        if let (Some(target), Some(property)) =
            (target_object().as_ref().and_then(<Ref<Control>>::from_xaml_object), target_property)
        {
            #[cfg(all(feature = "hot-reload", debug_assertions))]
            crate::reload_validation::record(&target, key.clone(), theme_variant);
            DelayedBinding::add_value(&target, property.into_property_info(), move |x| {
                ColorToBrushConverter::convert_to(x.find_resource(&key), target_type)
            })
            .map_err(|e| XamlLoadError::with_message(e.to_string()))?;
            return Ok(Some(FerroProperty::unset_value()));
        }

        Err(Self::not_found(&key))
    }

    /// The theme variant resources are looked up for at a place: the one of the target object, or else of the nearest dictionary.
    fn theme_variant_at(
        target_object: Option<&BoxedValue>,
        stack: Option<&Rc<dyn IFerroXamlIlParentStackProvider>>,
    ) -> Option<ThemeVariant> {
        target_object.and_then(actual_theme_variant_of).or_else(|| Self::get_dictionary_variant(stack))
    }

    /// The theme variant resources are looked up for with the services `service_provider`.
    pub(crate) fn theme_variant(service_provider: &Rc<dyn IServiceProvider>) -> Option<ThemeVariant> {
        let target = service_provider.get_service_of::<Rc<dyn IProvideValueTarget>>().and_then(|target| target.target_object());
        let stack = service_provider.get_service_of::<Rc<dyn IFerroXamlIlParentStackProvider>>();
        Self::theme_variant_at(target.as_ref(), stack.as_ref())
    }

    /// The type a resource is given for: of the property a setter sets, or else of the target property.
    pub(crate) fn target_type(target_object: Option<&BoxedValue>, target_property: Option<&TargetProperty>) -> Option<ValueType> {
        let setter_property = target_object.and_then(rc_of::<Setter>).and_then(|setter| setter.property());
        match setter_property {
            Some(property) => Some(ferroui_base::type_names::value_type_of(property)),
            None => target_property.map(TargetProperty::property_type),
        }
    }

    /// The error of a resource that is nowhere above the place.
    pub(crate) fn not_found(key: &ResourceKey) -> XamlLoadError {
        XamlLoadError::with_message(format!("Static resource '{key}' not found."))
    }

    /// Looks upwards through the parents of the place for a resource node that has the resource.
    pub(crate) fn find_above(
        stack: Option<&Rc<dyn IFerroXamlIlParentStackProvider>>,
        key: &ResourceKey,
        theme_variant: Option<&ThemeVariant>,
    ) -> Option<ResourceValue> {
        let mut found = None;
        Self::walk_parents(stack, &mut |parent| {
            found = XamlResourceNode::from_xaml_object(parent).and_then(|node| node.try_get_resource(key, theme_variant));
            found.is_some()
        });
        found
    }

    /// Each parent of the place, the nearest first, until `visit` returns `true`: the walk of
    /// [`get_first_parent`](crate::ServiceProviderExtensions::get_first_parent), once for every
    /// caller that looks at several kinds of parent or at several parents of one kind (one copy
    /// of the walk instead of one for each type and caller).
    #[inline(never)]
    pub(crate) fn walk_parents(
        stack: Option<&Rc<dyn IFerroXamlIlParentStackProvider>>,
        visit: &mut dyn FnMut(&BoxedValue) -> bool,
    ) {
        let Some(stack) = stack else { return };
        match stack.clone().as_eager_parent_stack_provider() {
            Some(eager) => {
                let mut enumerator = EagerParentStackEnumerator::new(Some(eager));
                while let Some(parent) = enumerator.try_get_next() {
                    if visit(&parent) {
                        return;
                    }
                }
            }
            None => {
                for parent in &stack.parents() {
                    if visit(parent) {
                        return;
                    }
                }
            }
        }
    }

    /// The parents that are theme variant providers, the nearest first: the
    /// ones [`get_dictionary_variant`](Self::get_dictionary_variant) looks at,
    /// for a caller that reads their keys later (a key is read when it is
    /// needed, as that function reads it).
    pub(crate) fn theme_variant_providers(
        stack: Option<&Rc<dyn IFerroXamlIlParentStackProvider>>,
    ) -> Vec<Rc<dyn IThemeVariantProvider>> {
        let mut providers = Vec::new();
        Self::walk_parents(stack, &mut |parent| {
            providers.extend(<Rc<dyn IThemeVariantProvider>>::from_xaml_object(parent));
            false
        });
        providers
    }

    /// The theme variant of the nearest theme dictionary the place is
    /// declared in: the key of the nearest parent that is a theme variant
    /// provider with a key.
    pub(crate) fn get_dictionary_variant(stack: Option<&Rc<dyn IFerroXamlIlParentStackProvider>>) -> Option<ThemeVariant> {
        let mut variant = None;
        Self::walk_parents(stack, &mut |parent| {
            variant = <Rc<dyn IThemeVariantProvider>>::from_xaml_object(parent).and_then(|provider| provider.key());
            variant.is_some()
        });
        variant
    }
}

crate::identity_eq!(StaticResourceExtension);

ferro_markup_type!(class StaticResourceExtension {
    this: Rc<StaticResourceExtension>,
    handles: [StaticResourceExtension, Rc<StaticResourceExtension>, Option<Rc<StaticResourceExtension>>],
    constructors: [
        () => StaticResourceExtension::new,
        (Option<BoxedValue>) => StaticResourceExtension::with_resource_key,
    ],
    properties: [
        ResourceKey: Option<BoxedValue> {
            get: StaticResourceExtension::resource_key,
            set: StaticResourceExtension::set_resource_key
        },
    ],
    methods: [
        try fn ProvideValue(Rc<dyn IServiceProvider>) -> Option<BoxedValue> =>
            |this: &Rc<StaticResourceExtension>, service_provider: Rc<dyn IServiceProvider>| {
                this.provide_value(&service_provider)
            },
    ],
});
