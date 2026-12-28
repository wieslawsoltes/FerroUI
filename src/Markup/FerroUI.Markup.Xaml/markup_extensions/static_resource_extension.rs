//! Port of `MarkupExtensions/StaticResourceExtension.cs`.

use crate::converters::ColorToBrushConverter;
use crate::object_casts::{resource_key_of, Around, Look, TargetProperty};
use crate::xaml_il::runtime::{Surroundings, XamlIlContext};
use crate::{IProvideValueTarget, XamlLoadError};
use ferroui_base::controls::{ResourceKey, ResourceValue};
use ferroui_base::data::core::ValueType;
use ferroui_base::metadata::IServiceProvider;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{ferro_markup_type, BoxedValue, FerroProperty};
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
        let context = XamlIlContext::of(service_provider);
        let (place, property) = match &context {
            Some(context) => (Surroundings::Context(context), context.target_property()),
            None => {
                let target = service_provider.get_service_of::<Rc<dyn IProvideValueTarget>>();
                (Surroundings::Services(&**service_provider), target.and_then(|target| target.target_property()))
            }
        };
        Self::provide_at(place, resource_key_of(resource_key), TargetProperty::of(property.as_ref()))
    }

    /// What `{StaticResource key}` gives for `target_property` at a `place`: every look-up of a static resource is this one.
    /// Content that is `{StaticResource key}` alone has no target property and, at its declaration, no target.
    #[inline(never)]
    pub(crate) fn provide_at(
        place: Surroundings<'_>,
        key: ResourceKey,
        target_property: Option<TargetProperty>,
    ) -> Result<Option<BoxedValue>, XamlLoadError> {
        let target = place.target();
        let (target_type, theme_variant) = Self::look_at_target(target.as_ref(), target_property.as_ref());
        let theme_variant = theme_variant.or_else(|| Self::dictionary_variant(place));
        if let Some(value) = Self::find(place, &key, theme_variant.as_ref()) {
            return Ok(ColorToBrushConverter::convert_to(value, target_type));
        }

        let control = target.as_ref().and_then(Around::object).and_then(|target| target.cast::<Control>());
        if let (Some(target), Some(property)) = (control, target_property) {
            #[cfg(all(feature = "hot-reload", debug_assertions))]
            crate::reload_validation::record(&target, key.clone(), theme_variant);
            DelayedBinding::add_resource(&target, property.into_property_info(), key, target_type, ColorToBrushConverter::convert_to)
                .map_err(|e| XamlLoadError::with_message(e.to_string()))?;
            return Ok(Some(FerroProperty::unset_value()));
        }

        Err(XamlLoadError::with_message(format!("Static resource '{key}' not found.")))
    }

    /// The type a resource is given for where `target` gets it: of the property that a setter sets, or else of the target
    /// property. And the theme variant of the target, if it has one, for which resources are looked up.
    pub(crate) fn look_at_target(
        target: Option<&Around>,
        target_property: Option<&TargetProperty>,
    ) -> (Option<ValueType>, Option<ThemeVariant>) {
        let target_type = match target.and_then(Around::setter_property) {
            Some(property) => Some(ferroui_base::type_names::value_type_of(property)),
            None => target_property.map(TargetProperty::property_type),
        };
        (target_type, target.and_then(Around::actual_theme_variant))
    }

    /// The theme variant of the nearest theme dictionary the place is
    /// declared in: the key of the nearest parent that is a theme variant
    /// provider with a key.
    pub(crate) fn dictionary_variant(place: Surroundings<'_>) -> Option<ThemeVariant> {
        for parent in place.parents(Look::Variants) {
            if let Around::DeclaredVariant(declared) = parent {
                return declared;
            }
            let variant = parent.dictionary_variant();
            if variant.is_some() {
                return variant;
            }
        }
        None
    }

    /// The resource `key` of the nearest object around the place that has it.
    pub(crate) fn find(place: Surroundings<'_>, key: &ResourceKey, theme_variant: Option<&ThemeVariant>) -> Option<ResourceValue> {
        place.parents(Look::Resources).find_map(|parent| parent.try_get_resource(key, theme_variant))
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
