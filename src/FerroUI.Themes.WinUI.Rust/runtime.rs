//! Themes written in Rust: the small API that the Rust form of a theme is written against
//! (#988, a prototype; docs/xaml-themes.md, section 10).
//!
//! `scripts/themes/xaml_to_rust.py` converts the documents of a theme (`Resources/*.xaml`,
//! `Controls/*.xaml`) into Rust modules, one per document, that call this API. The API is a
//! thin layer over the object model of the framework (`ResourceDictionary`, `ControlTheme`,
//! `Style`, `Setter`, the controls themselves) that does what the compiled markup of the same
//! document does, in the same order and with the same lookups:
//!
//! - [`Resources`] adds the entries of a resource dictionary: values at once (individually or as
//!   compact static slices), brushes, aliases and objects when they are first looked up
//!   (deferred, grouped via [`DeferredResourceGroup`] for static slices), and control themes when
//!   their control is first styled.
//! - [`StyleBuilder`] adds the setters and the nested styles of a control theme or a style.
//! - [`Element`] builds an element of a template: its properties (with the template priority in
//!   a template), its template bindings, dynamic and static resources, bindings, name and
//!   children.
//! - [`Scope`] is where `{StaticResource}` looks resources up from: the dictionaries and styles
//!   the place is declared in, innermost first, and the theme variant of the theme dictionary it
//!   is in, as the parent stack of compiled markup gives them.
//!
//! The API is the same for every theme; what is particular to a theme (its class, its units,
//! the variants of its theme dictionaries) is in the generated `mod.rs` of the theme.

use ferroui_markup_xaml::converters::ColorToBrushConverter;
use ferroui_markup_xaml::markup_extensions::{DynamicResourceExtension, OnPlatformExtension};
use ferroui_markup_xaml::xaml_il::runtime::compiled as rt;
use ferroui_markup_xaml::xaml_il::runtime::{IFerroXamlIlControlTemplateProvider, XamlIlContext};
use ferroui_markup_xaml::XamlLoadError;
use ferroui_base::controls::{
    DeferredContentFailed, DeferredResourceGroup, IDeferredContent, IDeferredResourceGroup,
    IResourceProvider, NameScope, NameScopeRef, ResourceDictionary, ResourceKey,
};
use ferroui_base::data::converters::IValueConverter;
use ferroui_base::data::core::ValueType;
use ferroui_base::data::{
    BindingBase, BindingMode, BindingPriority, CompiledBinding, CompiledBindingPathBuilder,
    TemplateBinding,
};
use ferroui_base::media::{Color, SolidColorBrush};
use ferroui_base::metadata::{IServiceProvider, MarkupType, MarkupTyped, MarkupValue};
use ferroui_base::styling::{ControlTheme, Selector, Setter, Style, StyleBase, Styles, ThemeVariant};
use ferroui_base::{
    AttachedProperty, BoxedValue, CornerRadius, DirectProperty, FerroObject, FerroProperty, LocatorExtensions,
    ObjectType, PropertyValue, Ref, StyledElement, StyledProperty, Thickness, TypeInfo, Upcast, WeakRef,
};
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::templates::{FuncControlTemplate, FuncDataTemplate, FuncTemplate, IControlTemplate, IDataTemplate};
use ferroui_controls::{Control, Panel};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The result of a step of a theme: the error of compiled markup when a step fails.
pub type Result<T = ()> = std::result::Result<T, XamlLoadError>;

/// What the Rust form of a theme imports: this API and the types its values are made of.
pub mod prelude {
    pub use super::{
        literal, nesting, of, path, template_binding, value, AnyProperty, Element, PathExt, Resources, Result, Scope,
        SelectorExt, StyleBuilder, Template, ThemeProperty,
    };
    pub use ferroui_base::controls::ResourceKey;
    pub use ferroui_base::styling::{Selector, ThemeVariant};
    pub use ferroui_base::{ObjectType, Ref, StaticType, Upcast};
}

// --- properties ------------------------------------------------------------------------------

/// A registered property of a typed value: a styled, attached or direct property.
pub trait ThemeProperty: 'static {
    /// The type of the value of the property.
    type Value: PropertyValue;
    /// The property, untyped.
    fn untyped(&'static self) -> &'static FerroProperty;
    /// Sets the property of `object` to `value` with `priority` (a direct property has none).
    fn set_on(&'static self, object: &FerroObject, value: Self::Value, priority: BindingPriority);
}

#[inline(never)]
fn set_styled_value<T: PropertyValue + ferroui_base::StyledValue>(
    property: &'static StyledProperty<T>,
    object: &FerroObject,
    value: T,
    priority: BindingPriority,
) {
    match priority {
        BindingPriority::LocalValue => object.set_value(property, value),
        priority => {
            let _ = object.set_value_with_priority(property, value, priority);
        }
    }
}

#[inline(never)]
fn set_direct_value<O: ObjectType, T: PropertyValue>(
    property: &'static DirectProperty<O, T>,
    object: &FerroObject,
    value: T,
) {
    object.set_direct_value(property, value);
}

impl<T: PropertyValue + ferroui_base::StyledValue> ThemeProperty for StyledProperty<T> {
    type Value = T;
    #[inline(always)]
    fn untyped(&'static self) -> &'static FerroProperty {
        self.as_property()
    }
    #[inline(always)]
    fn set_on(&'static self, object: &FerroObject, value: T, priority: BindingPriority) {
        set_styled_value(self, object, value, priority);
    }
}

impl<T: PropertyValue + ferroui_base::StyledValue> ThemeProperty for AttachedProperty<T> {
    type Value = T;
    #[inline(always)]
    fn untyped(&'static self) -> &'static FerroProperty {
        let styled: &'static StyledProperty<T> = self;
        styled.as_property()
    }
    #[inline(always)]
    fn set_on(&'static self, object: &FerroObject, value: T, priority: BindingPriority) {
        let styled: &'static StyledProperty<T> = self;
        set_styled_value(styled, object, value, priority);
    }
}

impl<O: ObjectType, T: PropertyValue> ThemeProperty for DirectProperty<O, T> {
    type Value = T;
    #[inline(always)]
    fn untyped(&'static self) -> &'static FerroProperty {
        let base: &'static ferroui_base::DirectPropertyBase<T> = self;
        base.as_property()
    }
    #[inline(always)]
    fn set_on(&'static self, object: &FerroObject, value: T, _priority: BindingPriority) {
        set_direct_value(self, object, value);
    }
}

/// A registered property of any kind, as the property itself: what the steps of a theme that
/// take any property accept (a typed accessor or a `FerroProperty`).
pub trait AnyProperty: 'static {
    /// The property, untyped.
    fn property(&'static self) -> &'static FerroProperty;
}

impl AnyProperty for FerroProperty {
    #[inline(always)]
    fn property(&'static self) -> &'static FerroProperty {
        self
    }
}

impl<T: PropertyValue + ferroui_base::StyledValue> AnyProperty for StyledProperty<T> {
    #[inline(always)]
    fn property(&'static self) -> &'static FerroProperty {
        self.as_property()
    }
}

impl<T: PropertyValue + ferroui_base::StyledValue> AnyProperty for AttachedProperty<T> {
    #[inline(always)]
    fn property(&'static self) -> &'static FerroProperty {
        let styled: &'static StyledProperty<T> = self;
        styled.as_property()
    }
}

impl<O: ObjectType, T: PropertyValue> AnyProperty for DirectProperty<O, T> {
    #[inline(always)]
    fn property(&'static self) -> &'static FerroProperty {
        let base: &'static ferroui_base::DirectPropertyBase<T> = self;
        base.as_property()
    }
}

#[cold]
#[inline(never)]
fn literal_error(error: &dyn std::fmt::Display) -> XamlLoadError {
    XamlLoadError::with_message(error.to_string())
}

/// The value of a literal of a theme that is parsed (a geometry, a transform, an easing): the
/// error of the parser as the error of the step.
#[inline]
pub fn literal<T, E: std::fmt::Display>(parsed: std::result::Result<T, E>) -> Result<T> {
    match parsed {
        Ok(value) => Ok(value),
        Err(error) => Err(literal_error(&error)),
    }
}

/// Selects a value for the current operating system (`{OnPlatform default, Android=..., iOS=...}`).
pub fn on_platform<T: Clone>(default: T, options: &[(&str, T)]) -> T {
    for (platform, value) in options {
        if OnPlatformExtension::should_provide_option(platform) {
            return value.clone();
        }
    }
    default
}

/// Selects a value for the current device form factor (`{OnFormFactor Default=..., Mobile=...}`).
pub fn on_form_factor<T: Clone>(default: T, options: &[(ferroui_base::platform::FormFactorType, T)]) -> T {
    let current = ferroui_base::FerroLocator::current()
        .get_service::<dyn ferroui_base::platform::IRuntimePlatform>()
        .map(|platform| platform.get_runtime_info().form_factor());
    if let Some(current) = current {
        for (factor, value) in options {
            if *factor == current {
                return value.clone();
            }
        }
    }
    default
}

#[inline(never)]
fn template_binding_untyped(property: &'static FerroProperty) -> Rc<dyn BindingBase> {
    TemplateBinding::new(property)
}

/// `{TemplateBinding property}` as a binding (the value of a setter).
#[inline(always)]
pub fn template_binding(property: &'static impl AnyProperty) -> Rc<dyn BindingBase> {
    template_binding_untyped(property.property())
}

/// The start of a compiled binding path.
#[inline(always)]
pub fn path() -> CompiledBindingPathBuilder {
    CompiledBindingPathBuilder::new()
}

#[inline(never)]
fn path_member_untyped(
    builder: &CompiledBindingPathBuilder,
    markup: &'static MarkupType,
    name: &'static str,
) -> CompiledBindingPathBuilder {
    let property_type = rt::declared_property_type(markup, name, false);
    rt::path_property(builder, markup, name, false, property_type, false, false, true)
}

#[inline(never)]
fn path_class_member_untyped(
    builder: &CompiledBindingPathBuilder,
    class: &'static TypeInfo,
    name: &'static str,
) -> CompiledBindingPathBuilder {
    let markup = rt::class_markup(class);
    path_member_untyped(builder, markup, name)
}

#[inline(never)]
fn path_named_untyped(
    builder: &CompiledBindingPathBuilder,
    names: Option<&NameScopeRef>,
    name: &str,
) -> CompiledBindingPathBuilder {
    match names {
        Some(names) => builder.element_name(names.clone(), name),
        None => builder.clone(),
    }
}

/// The steps of a compiled binding path, in the form of a theme.
pub trait PathExt {
    /// `$parent[T, level]`: the ancestor of class `T` in the logical tree.
    fn ancestor_of<T: ObjectType>(&self, level: usize) -> CompiledBindingPathBuilder;
    /// A registered property.
    fn prop(&self, property: &'static impl AnyProperty) -> CompiledBindingPathBuilder;
    /// `#name`: the element named `name` in the name scope of the template.
    fn named(&self, names: Option<&NameScopeRef>, name: &str) -> CompiledBindingPathBuilder;
    /// A registered property that may be null on the way (`Property?`).
    fn prop_or_null(&self, property: &'static impl AnyProperty) -> CompiledBindingPathBuilder;
    /// A declared property of the type `T` (a view model, a settings object).
    fn member<T: MarkupTyped + ?Sized>(&self, name: &'static str) -> CompiledBindingPathBuilder;
    /// A declared property of the class `T` that is no registered property (`TemplateSettings`).
    fn class_member<T: ObjectType>(&self, name: &'static str) -> CompiledBindingPathBuilder;
    /// A method used as a command.
    fn method<O: 'static>(&self, name: &str, execute: fn(&O)) -> CompiledBindingPathBuilder;
    /// The binding of the path.
    fn binding(&self) -> Rc<CompiledBinding>;
}

impl PathExt for CompiledBindingPathBuilder {
    #[inline(always)]
    fn ancestor_of<T: ObjectType>(&self, level: usize) -> CompiledBindingPathBuilder {
        self.ancestor(Some(T::TYPE), level)
    }
    #[inline(always)]
    fn prop(&self, property: &'static impl AnyProperty) -> CompiledBindingPathBuilder {
        self.ferro_property(property.property())
    }
    #[inline(always)]
    fn prop_or_null(&self, property: &'static impl AnyProperty) -> CompiledBindingPathBuilder {
        self.ferro_property_with(property.property(), true)
    }
    #[inline(always)]
    fn named(&self, names: Option<&NameScopeRef>, name: &str) -> CompiledBindingPathBuilder {
        path_named_untyped(self, names, name)
    }
    #[inline(always)]
    fn member<T: MarkupTyped + ?Sized>(&self, name: &'static str) -> CompiledBindingPathBuilder {
        path_member_untyped(self, T::MARKUP, name)
    }
    #[inline(always)]
    fn class_member<T: ObjectType>(&self, name: &'static str) -> CompiledBindingPathBuilder {
        path_class_member_untyped(self, T::TYPE, name)
    }
    fn method<O: 'static>(&self, name: &str, execute: fn(&O)) -> CompiledBindingPathBuilder {
        self.command::<O>(name, move |owner, _| execute(owner), None, &[])
    }
    #[inline(always)]
    fn binding(&self) -> Rc<CompiledBinding> {
        CompiledBinding::new(self.build())
    }
}

/// `value` as a value of markup (the untyped form a resource dictionary and a setter hold).
#[inline(always)]
pub fn value<T: PartialEq + 'static>(value: T) -> MarkupValue {
    rt::to_value(value)
}

// --- selectors -------------------------------------------------------------------------------

/// The selector `^`, which nested styles start with.
#[inline(always)]
pub fn nesting() -> Selector {
    ferroui_base::styling::Selectors::nesting(None)
}

/// The selector of the class `T` (`Button`): by the identity of the class, which keeps the class
/// out of an application that never creates one (docs/xaml-themes.md, section 2.4).
#[inline(always)]
pub fn of<T: ObjectType>() -> Selector {
    ferroui_base::styling::Selectors::of_type_identity(None, T::IDENTITY)
}

/// The selector `:is(T)` (`T` or a class derived from it), by identity, as [`of`].
#[inline(always)]
pub fn is<T: ObjectType>() -> Selector {
    ferroui_base::styling::Selectors::is_type_identity(None, T::IDENTITY)
}

/// The selector of the style class `name` (`.accent`, `:pointerover`).
#[inline(always)]
pub fn class(name: &str) -> Selector {
    ferroui_base::styling::Selectors::class(None, name)
}

/// The selector of the element named `name` (`#PART_Border`).
#[inline(always)]
pub fn named(name: &str) -> Selector {
    ferroui_base::styling::Selectors::name(None, name)
}

#[inline(never)]
fn selector_property_is<V: PartialEq + 'static>(
    selector: Selector,
    property: &'static FerroProperty,
    value: V,
) -> Selector {
    selector.property_equals_untyped(property, Rc::new(value))
}

/// The selectors of the classes a selector names, by identity, as [`of`].
pub trait SelectorExt {
    /// `.. T`: the class `T`.
    fn of<T: ObjectType>(self) -> Selector;
    /// `:is(T)`: the class `T` or a class derived from it.
    fn is<T: ObjectType>(self) -> Selector;
    /// `[property=value]`: the value of a property.
    fn property_is<P: ThemeProperty>(self, property: &'static P, value: P::Value) -> Selector;
}

impl SelectorExt for Selector {
    #[inline(always)]
    fn of<T: ObjectType>(self) -> Selector {
        ferroui_base::styling::Selectors::of_type_identity(Some(self), T::IDENTITY)
    }
    #[inline(always)]
    fn is<T: ObjectType>(self) -> Selector {
        ferroui_base::styling::Selectors::is_type_identity(Some(self), T::IDENTITY)
    }
    #[inline(always)]
    fn property_is<P: ThemeProperty>(self, property: &'static P, value: P::Value) -> Selector {
        selector_property_is(self, property.untyped(), value)
    }
}

// --- the scope of a lookup -------------------------------------------------------------------

/// A node of a [`Scope`]: held weakly, as compiled markup holds what a deferred resource
/// captures.
enum ScopeNode {
    Dictionary(WeakRef<ResourceDictionary>),
    Style(WeakRef<StyleBase>),
    Styles(WeakRef<Styles>),
}

struct ScopeLink {
    node: ScopeNode,
    /// The theme variant of the theme dictionary this node is, if it is one.
    variant: Option<ThemeVariant>,
    parent: Option<Scope>,
}

/// Where `{StaticResource}` looks resources up from: the dictionaries and styles a place is
/// declared in, innermost first.
#[derive(Clone)]
pub struct Scope(Option<Rc<ScopeLink>>);

impl Scope {
    /// The empty scope.
    pub fn empty() -> Self {
        Scope(None)
    }

    fn push(&self, node: ScopeNode, variant: Option<ThemeVariant>) -> Self {
        Scope(Some(Rc::new(ScopeLink { node, variant, parent: Some(self.clone()) })))
    }

    /// This scope with `dictionary` innermost.
    #[inline(never)]
    pub fn with_dictionary(&self, dictionary: &Ref<ResourceDictionary>) -> Self {
        self.push(ScopeNode::Dictionary(dictionary.downgrade()), None)
    }

    /// This scope with the theme dictionary `dictionary` of `variant` innermost.
    #[inline(never)]
    pub fn with_theme_dictionary(&self, dictionary: &Ref<ResourceDictionary>, variant: ThemeVariant) -> Self {
        self.push(ScopeNode::Dictionary(dictionary.downgrade()), Some(variant))
    }

    /// This scope with the style (or control theme) `style` innermost.
    #[inline(never)]
    pub fn with_style(&self, style: &Ref<StyleBase>) -> Self {
        self.push(ScopeNode::Style(style.downgrade()), None)
    }

    /// This scope with the styles `styles` innermost.
    #[inline(never)]
    pub fn with_styles(&self, styles: &Ref<Styles>) -> Self {
        self.push(ScopeNode::Styles(styles.downgrade()), None)
    }

    fn links(&self) -> impl Iterator<Item = &ScopeLink> {
        let mut next = self.0.as_deref();
        std::iter::from_fn(move || {
            let link = next?;
            next = link.parent.as_ref().and_then(|parent| parent.0.as_deref());
            Some(link)
        })
    }

    /// The theme variant of the nearest theme dictionary of the scope.
    pub fn variant(&self) -> Option<ThemeVariant> {
        self.links().find_map(|link| link.variant.clone())
    }

    /// The resource `key` for `variant`, from the innermost node that has it.
    pub fn find(&self, key: &ResourceKey, variant: Option<&ThemeVariant>) -> Option<MarkupValue> {
        for link in self.links() {
            let found = match &link.node {
                ScopeNode::Dictionary(dictionary) => {
                    dictionary.upgrade().and_then(|dictionary| dictionary.try_get_resource(key, variant))
                }
                ScopeNode::Style(style) => style.upgrade().and_then(|style| style.try_get_resource(key, variant)),
                ScopeNode::Styles(styles) => styles.upgrade().and_then(|styles| styles.try_get_resource(key, variant)),
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }

    /// `{StaticResource key}` for a value of `target_type`: the resource for the variant of the
    /// scope, a colour converted to a brush for a brush; the error of compiled markup when no
    /// node has it.
    #[inline(never)]
    pub fn static_resource(&self, key: &str, target_type: Option<ValueType>) -> Result<MarkupValue> {
        self.static_resource_for(key, target_type, self.variant().as_ref())
    }

    fn static_resource_for(&self, key: &str, target_type: Option<ValueType>, variant: Option<&ThemeVariant>) -> Result<MarkupValue> {
        let resource_key = ResourceKey::from(key);
        match self.find(&resource_key, variant) {
            Some(found) => Ok(ColorToBrushConverter::convert_to(found, target_type)),
            None => Err(XamlLoadError::with_message(format!("Static resource '{key}' not found."))),
        }
    }

    /// The value converter that is the static resource `key`.
    #[inline(never)]
    pub fn converter(&self, key: &str) -> Result<Rc<dyn IValueConverter>> {
        let found = self.static_resource(key, None)?;
        ferroui_base::metadata::from_markup_value::<Rc<dyn IValueConverter>>(&found)
            .ok_or_else(|| XamlLoadError::with_message(format!("The resource '{key}' is not a value converter.")))
    }

    /// The multi value converter that is the static resource `key`.
    #[inline(never)]
    pub fn multi_converter(&self, key: &str) -> Result<Rc<dyn ferroui_base::data::converters::IMultiValueConverter>> {
        let found = self.static_resource(key, None)?;
        ferroui_base::metadata::from_markup_value::<Rc<dyn ferroui_base::data::converters::IMultiValueConverter>>(&found)
            .ok_or_else(|| XamlLoadError::with_message(format!("The resource '{key}' is not a multi value converter.")))
    }

    /// The static resource `key` as a value of type `T`.
    #[inline(never)]
    pub fn resource<T: Clone + 'static>(&self, key: &str) -> Result<T> {
        let found = self.static_resource(key, Some(ValueType::of::<T>()))?;
        ferroui_base::metadata::from_markup_value::<T>(&found)
            .ok_or_else(|| XamlLoadError::with_message(format!("The resource '{key}' is not of the type of its place.")))
    }

    /// Starts the element `object`, made outside a template in this scope (the value of a setter
    /// or a resource).
    #[inline(always)]
    pub fn make<E: ObjectType + Upcast<FerroObject>>(&self, object: Ref<E>) -> Element<'_, E> {
        Element::local(object, self)
    }

    /// The anchor of a dynamic resource declared at this place on an object that is not an
    /// element: the innermost resource provider of the scope, as a boxed markup value suitable for
    /// `XamlIlContext::push_parent`.
    fn anchor_value(&self) -> Option<MarkupValue> {
        self.links().find_map(|link| match &link.node {
            ScopeNode::Dictionary(dictionary) => dictionary.upgrade().map(rt::to_value),
            ScopeNode::Style(style) => style.upgrade().map(rt::to_value),
            ScopeNode::Styles(styles) => styles.upgrade().map(rt::to_value),
        })
    }
}

/// The theme being populated: its scope, the units it applies and the context the units are
/// called with.
struct Populating {
    scope: Scope,
    units: rt::ThemeParts,
    context: Rc<XamlIlContext>,
}

struct ControlTemplateMarker;
impl IFerroXamlIlControlTemplateProvider for ControlTemplateMarker {}

struct ControlTemplateServiceProvider {
    marker: Rc<dyn std::any::Any>,
}

impl ControlTemplateServiceProvider {
    fn new() -> Rc<dyn IServiceProvider> {
        let marker: Rc<dyn IFerroXamlIlControlTemplateProvider> = Rc::new(ControlTemplateMarker);
        Rc::new(Self { marker: Rc::new(marker) })
    }
}

impl IServiceProvider for ControlTemplateServiceProvider {
    fn get_service(&self, service_type: std::any::TypeId) -> Option<Rc<dyn std::any::Any>> {
        if service_type == std::any::TypeId::of::<Rc<dyn IFerroXamlIlControlTemplateProvider>>() {
            return Some(self.marker.clone());
        }
        None
    }
}

struct PooledDynamicContext {
    in_use: Cell<bool>,
    context: Rc<XamlIlContext>,
}

ferroui_base::ferro_thread_local! {
    /// The themes being populated: the units of a theme, which compiled markup calls with a
    /// dictionary alone, add their entries in the scope of the innermost.
    static POPULATING: RefCell<Vec<Populating>> = const { RefCell::new(Vec::new()) };
    /// Reusable `XamlIlContext` for local-priority dynamic resources (re-entrancy safe via `in_use`).
    static LOCAL_DYNAMIC_CTX: PooledDynamicContext = PooledDynamicContext {
        in_use: Cell::new(false),
        context: rt::create_context(None, None, &[]),
    };
    /// Reusable `XamlIlContext` for template-priority dynamic resources.
    static TEMPLATE_DYNAMIC_CTX: PooledDynamicContext = PooledDynamicContext {
        in_use: Cell::new(false),
        context: rt::create_context(Some(ControlTemplateServiceProvider::new()), None, &[]),
    };
    /// Cached empty dictionaries keyed by `ThemeVariant` used as `IThemeVariantProvider` markers
    /// on the parent stack when binding `{DynamicResource}` inside a theme dictionary.
    static VARIANT_MARKERS: RefCell<Vec<(ThemeVariant, MarkupValue)>> = const { RefCell::new(Vec::new()) };
}

/// Guard that pops [`POPULATING`] on drop even if `populate` unwinds.
struct PopulatingGuard;

impl Drop for PopulatingGuard {
    fn drop(&mut self) {
        POPULATING.with(|stack| {
            stack.borrow_mut().pop();
        });
    }
}

/// Runs `populate` as the population of a theme in `scope` that applies the units `units`
/// ([`Resources::of`], [`Resources::include`]).
pub fn populating<R>(scope: Scope, units: rt::ThemeParts, context: Rc<XamlIlContext>, populate: impl FnOnce() -> R) -> R {
    POPULATING.with(|stack| stack.borrow_mut().push(Populating { scope, units, context }));
    let _guard = PopulatingGuard;
    populate()
}

fn variant_marker(variant: &ThemeVariant) -> MarkupValue {
    VARIANT_MARKERS.with(|markers| {
        let mut markers = markers.borrow_mut();
        if let Some((_, existing)) = markers.iter().find(|(v, _)| v == variant) {
            return existing.clone();
        }
        let dict = ResourceDictionary::new();
        dict.set_key(Some(variant.clone()));
        let boxed = rt::to_value(dict);
        markers.push((variant.clone(), boxed.clone()));
        boxed
    })
}

struct DynamicContextGuard<'a> {
    context: &'a Rc<XamlIlContext>,
    pushed: usize,
    pooled: Option<&'a Cell<bool>>,
}

impl Drop for DynamicContextGuard<'_> {
    fn drop(&mut self) {
        self.context.set_target_object(None);
        for _ in 0..self.pushed {
            self.context.pop_parent();
        }
        if let Some(in_use) = self.pooled {
            in_use.set(false);
        }
    }
}

fn with_dynamic_context<R>(
    in_template: bool,
    variant: Option<&ThemeVariant>,
    anchor: Option<MarkupValue>,
    target_object: MarkupValue,
    run: impl FnOnce(&Rc<XamlIlContext>) -> R,
) -> R {
    let run_on = |context: &Rc<XamlIlContext>, pooled: Option<&Cell<bool>>| {
        let mut pushed = 0usize;
        if let Some(variant) = variant {
            context.push_parent(variant_marker(variant));
            pushed += 1;
        }
        if let Some(anchor) = anchor {
            context.push_parent(anchor);
            pushed += 1;
        }
        context.set_target_object(target_object);
        let _guard = DynamicContextGuard { context, pushed, pooled };
        run(context)
    };
    let tls = if in_template { &TEMPLATE_DYNAMIC_CTX } else { &LOCAL_DYNAMIC_CTX };
    tls.with(|slot| {
        if !slot.in_use.replace(true) {
            run_on(&slot.context, Some(&slot.in_use))
        } else {
            let fresh = if in_template {
                rt::create_context(Some(ControlTemplateServiceProvider::new()), None, &[])
            } else {
                rt::create_context(None, None, &[])
            };
            run_on(&fresh, None)
        }
    })
}

// --- deferred resource builders & indexed groups ---------------------------------------------

fn build_color_brush(argb: u32) -> MarkupValue {
    let brush = SolidColorBrush::new();
    brush.set_value(SolidColorBrush::color_property(), Color::from_uint32(argb));
    value(brush)
}

fn build_static_color_brush(scope: &Scope, color_key: &str) -> Result<MarkupValue> {
    let brush = SolidColorBrush::new();
    let color = scope.static_resource(color_key, Some(ValueType::of::<Color>()))?;
    assign(brush.upcast_ref::<FerroObject>(), SolidColorBrush::color_property().as_property(), color, BindingPriority::LocalValue)?;
    Ok(value(brush))
}

fn build_dynamic_color_brush(scope: &Scope, color_key: &str) -> MarkupValue {
    let brush = SolidColorBrush::new();
    let variant = scope.variant();
    let target = brush.clone().upcast::<FerroObject>();
    with_dynamic_context(false, variant.as_ref(), scope.anchor_value(), None, |ctx| {
        let _ = rt::bind_dynamic_resource(ctx, &target, SolidColorBrush::color_property().as_property(), color_key, 0, 0);
    });
    value(brush)
}

fn finish_deferred(key: &ResourceKey, built: Result<MarkupValue>) -> std::result::Result<MarkupValue, DeferredContentFailed> {
    match built {
        Ok(value) => Ok(value),
        Err(error) => {
            report(key, &error);
            Err(DeferredContentFailed)
        }
    }
}

struct FnDeferred {
    key: ResourceKey,
    scope: Scope,
    build: fn(&Scope) -> Result<MarkupValue>,
}

impl IDeferredContent for FnDeferred {
    fn build(&self, _: Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue> {
        self.try_build(None).ok().flatten()
    }
    fn try_build(&self, _: Option<&Rc<dyn IServiceProvider>>) -> std::result::Result<Option<BoxedValue>, DeferredContentFailed> {
        finish_deferred(&self.key, (self.build)(&self.scope))
    }
}

struct ControlThemeDeferred {
    key: ResourceKey,
    scope: Scope,
    build: fn(&StyleBuilder) -> Result,
}

impl IDeferredContent for ControlThemeDeferred {
    fn build(&self, _: Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue> {
        self.try_build(None).ok().flatten()
    }
    fn try_build(&self, _: Option<&Rc<dyn IServiceProvider>>) -> std::result::Result<Option<BoxedValue>, DeferredContentFailed> {
        let theme = ControlTheme::new();
        let builder = StyleBuilder::control_theme(&theme, &self.scope);
        finish_deferred(&self.key, (self.build)(&builder).map(|()| value(theme)))
    }
}

struct ColorBrushDeferred(u32);

impl IDeferredContent for ColorBrushDeferred {
    fn build(&self, _: Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue> {
        build_color_brush(self.0)
    }
}

struct StaticColorBrushDeferred {
    key: ResourceKey,
    scope: Scope,
    color_key: &'static str,
}

impl IDeferredContent for StaticColorBrushDeferred {
    fn build(&self, _: Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue> {
        self.try_build(None).ok().flatten()
    }
    fn try_build(&self, _: Option<&Rc<dyn IServiceProvider>>) -> std::result::Result<Option<BoxedValue>, DeferredContentFailed> {
        finish_deferred(&self.key, build_static_color_brush(&self.scope, self.color_key))
    }
}

struct DynamicColorBrushDeferred {
    scope: Scope,
    color_key: &'static str,
}

impl IDeferredContent for DynamicColorBrushDeferred {
    fn build(&self, _: Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue> {
        build_dynamic_color_brush(&self.scope, self.color_key)
    }
}

struct AliasDeferred {
    key: ResourceKey,
    scope: Scope,
    target: &'static str,
}

impl IDeferredContent for AliasDeferred {
    fn build(&self, _: Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue> {
        self.try_build(None).ok().flatten()
    }
    fn try_build(&self, _: Option<&Rc<dyn IServiceProvider>>) -> std::result::Result<Option<BoxedValue>, DeferredContentFailed> {
        finish_deferred(&self.key, self.scope.static_resource(self.target, None))
    }
}

struct AliasGroup {
    rows: &'static [(&'static str, &'static str)],
    scope: Scope,
}

impl IDeferredResourceGroup for AliasGroup {
    fn try_build(&self, index: usize, _: Option<&Rc<dyn IServiceProvider>>) -> std::result::Result<Option<BoxedValue>, DeferredContentFailed> {
        let (key, target) = self.rows[index];
        finish_deferred(&ResourceKey::from(key), self.scope.static_resource(target, None))
    }
}

struct ColorBrushGroup {
    rows: &'static [(&'static str, u32)],
}

impl IDeferredResourceGroup for ColorBrushGroup {
    fn try_build(&self, index: usize, _: Option<&Rc<dyn IServiceProvider>>) -> std::result::Result<Option<BoxedValue>, DeferredContentFailed> {
        Ok(build_color_brush(self.rows[index].1))
    }
}

struct StaticColorBrushGroup {
    rows: &'static [(&'static str, &'static str)],
    scope: Scope,
}

impl IDeferredResourceGroup for StaticColorBrushGroup {
    fn try_build(&self, index: usize, _: Option<&Rc<dyn IServiceProvider>>) -> std::result::Result<Option<BoxedValue>, DeferredContentFailed> {
        let (key, color_key) = self.rows[index];
        finish_deferred(&ResourceKey::from(key), build_static_color_brush(&self.scope, color_key))
    }
}

struct DynamicColorBrushGroup {
    rows: &'static [(&'static str, &'static str)],
    scope: Scope,
}

impl IDeferredResourceGroup for DynamicColorBrushGroup {
    fn try_build(&self, index: usize, _: Option<&Rc<dyn IServiceProvider>>) -> std::result::Result<Option<BoxedValue>, DeferredContentFailed> {
        Ok(build_dynamic_color_brush(&self.scope, self.rows[index].1))
    }
}

// --- resources -------------------------------------------------------------------------------

/// The entries of a resource dictionary being populated, with the scope its entries look
/// static resources up from.
pub struct Resources {
    dictionary: Ref<ResourceDictionary>,
    scope: Scope,
}

impl Resources {
    /// The entries of `dictionary`, declared in `scope` (which does not have `dictionary`).
    #[inline(never)]
    pub fn new(dictionary: &Ref<ResourceDictionary>, scope: &Scope) -> Self {
        Self { dictionary: dictionary.clone(), scope: scope.with_dictionary(dictionary) }
    }

    /// The entries of `dictionary`, in the scope of the theme being populated: what a unit of
    /// a theme adds its entries with.
    #[inline(never)]
    pub fn of(dictionary: &Ref<ResourceDictionary>) -> Self {
        let scope = POPULATING
            .with(|stack| stack.borrow().last().map(|populating| populating.scope.clone()))
            .unwrap_or_else(Scope::empty);
        Self::new(dictionary, &scope)
    }

    /// The dictionary.
    pub fn dictionary(&self) -> &Ref<ResourceDictionary> {
        &self.dictionary
    }

    /// The scope of the entries.
    pub fn scope(&self) -> &Scope {
        &self.scope
    }

    #[inline(never)]
    fn add_boxed(&self, key: &str, value: MarkupValue) {
        self.dictionary.add(key, value);
    }

    /// Adds `value` under `key`.
    #[inline]
    pub fn add<T: PartialEq + 'static>(&self, key: &str, value: T) {
        self.add_boxed(key, rt::to_object(value));
    }

    /// Adds the text `text` under `key`.
    #[inline(never)]
    pub fn text(&self, key: &str, text: &str) {
        self.dictionary.add(key, rt::string_object(text));
    }

    /// Adds a slice of colours (`Color::from_uint32(argb)`) at once.
    #[inline(never)]
    pub fn colors(&self, rows: &[(&str, u32)]) {
        self.dictionary.ensure_capacity(self.dictionary.count() + rows.len());
        for &(key, argb) in rows {
            self.dictionary.add(key, rt::to_object(Color::from_uint32(argb)));
        }
    }

    /// Adds a slice of numbers (`f64`) at once.
    #[inline(never)]
    pub fn doubles(&self, rows: &[(&str, f64)]) {
        self.dictionary.ensure_capacity(self.dictionary.count() + rows.len());
        for &(key, value) in rows {
            self.dictionary.add(key, rt::to_object(value));
        }
    }

    /// Adds a slice of thicknesses at once.
    #[inline(never)]
    pub fn thicknesses(&self, rows: &[(&str, Thickness)]) {
        self.dictionary.ensure_capacity(self.dictionary.count() + rows.len());
        for &(key, value) in rows {
            self.dictionary.add(key, rt::to_object(value));
        }
    }

    /// Adds a slice of corner radii at once.
    #[inline(never)]
    pub fn corner_radii(&self, rows: &[(&str, CornerRadius)]) {
        self.dictionary.ensure_capacity(self.dictionary.count() + rows.len());
        for &(key, value) in rows {
            self.dictionary.add(key, rt::to_object(value));
        }
    }

    /// Adds a slice of strings at once.
    #[inline(never)]
    pub fn texts(&self, rows: &[(&str, &str)]) {
        self.dictionary.ensure_capacity(self.dictionary.count() + rows.len());
        for &(key, text) in rows {
            self.dictionary.add(key, rt::string_object(text));
        }
    }

    /// Adds what `build` makes under `key`, made when the resource is first looked up, with the
    /// scope of the entry. `build` is a function, not a closure, and the step is not inlined, so
    /// that a resource of a theme costs a call with a key and a function at its call site.
    #[inline(never)]
    pub fn deferred(&self, key: &str, build: fn(&Scope) -> Result<MarkupValue>) {
        let key = ResourceKey::from(key);
        let content: Rc<dyn IDeferredContent> = Rc::new(FnDeferred { key: key.clone(), scope: self.scope.clone(), build });
        self.dictionary.add_deferred(key, content);
    }

    /// Adds a solid colour brush of the colour `argb` under `key`.
    #[inline(never)]
    pub fn color_brush(&self, key: &str, argb: u32) {
        self.dictionary.add_deferred(key, Rc::new(ColorBrushDeferred(argb)));
    }

    /// Adds a static slice of solid colour brushes backed by a single shared deferred group.
    #[inline(never)]
    pub fn color_brushes(&self, rows: &'static [(&'static str, u32)]) {
        if rows.is_empty() {
            return;
        }
        self.dictionary.ensure_capacity(self.dictionary.count() + rows.len());
        let group = DeferredResourceGroup::new(Rc::new(ColorBrushGroup { rows }));
        for (index, &(key, _)) in rows.iter().enumerate() {
            self.dictionary.add_indexed_deferred(ResourceKey::from(key), group.clone(), index);
        }
    }

    /// Adds a solid colour brush whose colour is the static resource `color_key` under `key`.
    #[inline(never)]
    pub fn static_color_brush(&self, key: &str, color_key: &'static str) {
        let key = ResourceKey::from(key);
        let content: Rc<dyn IDeferredContent> =
            Rc::new(StaticColorBrushDeferred { key: key.clone(), scope: self.scope.clone(), color_key });
        self.dictionary.add_deferred(key, content);
    }

    /// Adds a static slice of static-colour brushes backed by a single shared deferred group.
    #[inline(never)]
    pub fn static_color_brushes(&self, rows: &'static [(&'static str, &'static str)]) {
        if rows.is_empty() {
            return;
        }
        self.dictionary.ensure_capacity(self.dictionary.count() + rows.len());
        let group = DeferredResourceGroup::new(Rc::new(StaticColorBrushGroup { rows, scope: self.scope.clone() }));
        for (index, &(key, _)) in rows.iter().enumerate() {
            self.dictionary.add_indexed_deferred(ResourceKey::from(key), group.clone(), index);
        }
    }

    /// Adds a solid colour brush whose colour is the dynamic resource `color_key` under `key`.
    #[inline(never)]
    pub fn dynamic_color_brush(&self, key: &str, color_key: &'static str) {
        let content: Rc<dyn IDeferredContent> = Rc::new(DynamicColorBrushDeferred { scope: self.scope.clone(), color_key });
        self.dictionary.add_deferred(key, content);
    }

    /// Adds a static slice of dynamic-colour brushes backed by a single shared deferred group.
    #[inline(never)]
    pub fn dynamic_color_brushes(&self, rows: &'static [(&'static str, &'static str)]) {
        if rows.is_empty() {
            return;
        }
        self.dictionary.ensure_capacity(self.dictionary.count() + rows.len());
        let group = DeferredResourceGroup::new(Rc::new(DynamicColorBrushGroup { rows, scope: self.scope.clone() }));
        for (index, &(key, _)) in rows.iter().enumerate() {
            self.dictionary.add_indexed_deferred(ResourceKey::from(key), group.clone(), index);
        }
    }

    /// Adds the resource `target` under `key` (`<StaticResource x:Key="key" ResourceKey="target" />`).
    #[inline(never)]
    pub fn alias(&self, key: &str, target: &'static str) {
        let key = ResourceKey::from(key);
        let content: Rc<dyn IDeferredContent> =
            Rc::new(AliasDeferred { key: key.clone(), scope: self.scope.clone(), target });
        self.dictionary.add_deferred(key, content);
    }

    /// Adds a static slice of resource aliases backed by a single shared deferred group.
    #[inline(never)]
    pub fn aliases(&self, rows: &'static [(&'static str, &'static str)]) {
        if rows.is_empty() {
            return;
        }
        self.dictionary.ensure_capacity(self.dictionary.count() + rows.len());
        let group = DeferredResourceGroup::new(Rc::new(AliasGroup { rows, scope: self.scope.clone() }));
        for (index, &(key, _)) in rows.iter().enumerate() {
            self.dictionary.add_indexed_deferred(ResourceKey::from(key), group.clone(), index);
        }
    }

    #[inline(never)]
    fn control_theme_key(&self, key: ResourceKey, build: fn(&StyleBuilder) -> Result) {
        let content: Rc<dyn IDeferredContent> =
            Rc::new(ControlThemeDeferred { key: key.clone(), scope: self.scope.clone(), build });
        self.dictionary.add_deferred(key, content);
    }

    /// Adds the control theme `build` makes under `key`, made when it is first looked up.
    #[inline(always)]
    pub fn control_theme(&self, key: impl Into<ResourceKey>, build: fn(&StyleBuilder) -> Result) {
        self.control_theme_key(key.into(), build);
    }

    /// Adds the entries `populate` adds to the theme dictionary of `variant`, which is created
    /// when the dictionary has none.
    #[inline(never)]
    pub fn theme(&self, variant: ThemeVariant, populate: fn(&Resources) -> Result) -> Result {
        let dictionary = match self.dictionary.theme_dictionary(&variant) {
            Some(existing) => existing
                .as_object()
                .and_then(|object| object.to_ref().cast::<ResourceDictionary>())
                .ok_or_else(|| XamlLoadError::with_message("The theme dictionary is not a resource dictionary."))?,
            None => {
                let dictionary = ResourceDictionary::new();
                dictionary.set_key(Some(variant.clone()));
                self.dictionary.add_theme_dictionary(variant.clone(), dictionary.clone());
                dictionary
            }
        };
        let resources = Resources { scope: self.scope.with_theme_dictionary(&dictionary, variant), dictionary };
        populate(&resources)
    }

    /// Merges the unit `index` of the theme being populated (`<MergeResourceInclude>` of one of
    /// its documents), when the units it applies have it: an application that trims the theme
    /// leaves the unit out.
    #[inline(never)]
    pub fn include(&self, index: u32) -> Result {
        let frame = POPULATING.with(|stack| stack.borrow().last().map(|populating| (populating.units, populating.context.clone())));
        match frame {
            Some((units, context)) => rt::apply_theme_unit(units, index, 0, &context, &self.dictionary),
            None => Ok(()),
        }
    }

    /// Merges a contiguous run of unit indices of the theme being populated with one lookup of
    /// the active population frame.
    #[inline(never)]
    pub fn includes(&self, indices: &[u32]) -> Result {
        let frame = POPULATING.with(|stack| stack.borrow().last().map(|populating| (populating.units, populating.context.clone())));
        if let Some((units, context)) = frame {
            for &index in indices {
                rt::apply_theme_unit(units, index, 0, &context, &self.dictionary)?;
            }
        }
        Ok(())
    }

    /// Adds `provider` to the merged dictionaries.
    pub fn merge(&self, provider: impl Into<Rc<dyn IResourceProvider>>) {
        self.dictionary.add_merged_dictionary(provider);
    }
}

/// Reports the failure of a deferred resource, as compiled markup reports it to the error scope
/// of the load.
#[cold]
#[inline(never)]
fn report(key: &ResourceKey, error: &XamlLoadError) {
    ferroui_base::logging::Logger::try_get(ferroui_base::logging::LogEventLevel::Error, ferroui_base::logging::LogArea::PROPERTY)
        .map(|log| log.log(None, &format!("The resource {key} failed: {error}")));
}

/// Assigns the markup value `value` (a static resource) to `property` of `target`: a binding is
/// bound, the unset marker clears the property, anything else is set with `priority`.
#[inline(never)]
fn assign(target: &FerroObject, property: &'static FerroProperty, value: MarkupValue, priority: BindingPriority) -> Result {
    if value.is_some() {
        if let Some(binding) = ferroui_base::metadata::from_markup_value::<Rc<dyn BindingBase>>(&value) {
            let _ = target.bind_binding(property, &*binding);
            return Ok(());
        }
    }
    let target_type = ValueType::new(property.property_type(), property.property_type_name());
    let whole: BoxedValue = Rc::new(value.clone());
    let converted = ferroui_base::data::core::ValueTypes::try_cast(&whole, target_type)
        .or_else(|| value.as_ref().and_then(|boxed| ferroui_base::data::core::ValueTypes::try_cast(boxed, target_type)))
        .ok_or_else(|| {
            XamlLoadError::with_message(format!(
                "The value of the property '{}' is not of its type ({}).",
                property.name(),
                property.property_type_name()
            ))
        })?;
    let _ = target.set_value_untyped(property, &*converted, priority);
    Ok(())
}

// --- styles and control themes ---------------------------------------------------------------

/// The setters and nested styles of a control theme or a style being built.
pub struct StyleBuilder {
    style: Ref<StyleBase>,
    theme: Option<Ref<ControlTheme>>,
    scope: Scope,
    variant: Option<ThemeVariant>,
}

impl StyleBuilder {
    #[inline(never)]
    fn control_theme(theme: &Ref<ControlTheme>, scope: &Scope) -> Self {
        let style = theme.clone().upcast::<StyleBase>();
        let variant = scope.variant();
        Self { scope: scope.with_style(&style), style, theme: Some(theme.clone()), variant }
    }

    #[inline(never)]
    fn child_builder(style: Ref<StyleBase>, scope: &Scope, variant: Option<ThemeVariant>) -> Self {
        Self { scope: scope.with_style(&style), style, theme: None, variant }
    }

    /// The scope of the setters.
    #[inline(always)]
    pub fn scope(&self) -> &Scope {
        &self.scope
    }

    #[inline(never)]
    fn target_type(&self, ty: &'static TypeInfo) -> &Self {
        if let Some(theme) = &self.theme {
            theme.set_target_type(Some(ty));
        }
        self
    }

    /// `TargetType`: the class the control theme is for.
    #[inline(always)]
    pub fn target<T: ObjectType>(&self) -> &Self {
        self.target_type(T::TYPE)
    }

    #[inline(never)]
    fn based_on_key(&self, key: ResourceKey) -> Result<&Self> {
        let found = self.scope.find(&key, self.variant.as_ref()).flatten();
        let based_on = found
            .as_ref()
            .and_then(|boxed| boxed.downcast_ref::<Ref<ControlTheme>>().cloned())
            .ok_or_else(|| XamlLoadError::with_message(format!("Static resource '{key}' not found.")))?;
        if let Some(theme) = &self.theme {
            theme.set_based_on(Some(based_on));
        }
        Ok(self)
    }

    /// `BasedOn="{StaticResource key}"`.
    #[inline(always)]
    pub fn based_on(&self, key: impl Into<ResourceKey>) -> Result<&Self> {
        self.based_on_key(key.into())
    }

    #[inline(never)]
    fn set_typed<V: PartialEq + 'static>(&self, property: &'static FerroProperty, value: V) -> &Self {
        rt::add_setter(&self.style, property, rt::to_object(value));
        self
    }

    /// A setter of `property` to `value`.
    #[inline(always)]
    pub fn set<P: ThemeProperty>(&self, property: &'static P, value: P::Value) -> &Self {
        self.set_typed(property.untyped(), value)
    }

    #[inline(never)]
    fn set_value_untyped(&self, property: &'static FerroProperty, value: MarkupValue) -> &Self {
        rt::add_setter(&self.style, property, value);
        self
    }

    /// A setter of `property` to the markup value `value` (made by a converter or a markup
    /// extension).
    #[inline(always)]
    pub fn set_value(&self, property: &'static impl AnyProperty, value: MarkupValue) -> &Self {
        self.set_value_untyped(property.property(), value)
    }

    #[inline(never)]
    fn set_null_untyped(&self, property: &'static FerroProperty) -> &Self {
        rt::add_setter(&self.style, property, None);
        self
    }

    /// A setter of `property` to null (`{x:Null}`).
    #[inline(always)]
    pub fn set_null(&self, property: &'static impl AnyProperty) -> &Self {
        self.set_null_untyped(property.property())
    }

    #[inline(never)]
    fn dynamic_untyped(&self, property: &'static FerroProperty, key: &str) -> &Self {
        add_dynamic_setters(&self.style, self.variant.as_ref(), &[(property, key)]);
        self
    }

    /// A setter of `property` to `{DynamicResource key}`.
    #[inline(always)]
    pub fn dynamic(&self, property: &'static impl AnyProperty, key: &str) -> &Self {
        self.dynamic_untyped(property.property(), key)
    }

    /// Adds multiple `{DynamicResource key}` setters sharing one anchor lookup.
    #[inline(never)]
    pub fn dynamics(&self, entries: &[(&'static FerroProperty, &str)]) -> &Self {
        if !entries.is_empty() {
            add_dynamic_setters(&self.style, self.variant.as_ref(), entries);
        }
        self
    }

    #[inline(never)]
    fn static_resource_untyped(&self, property: &'static FerroProperty, key: &str) -> Result<&Self> {
        let target = ValueType::new(property.property_type(), property.property_type_name());
        let value = self.scope.static_resource_for(key, Some(target), self.variant.as_ref())?;
        rt::add_setter(&self.style, property, value);
        Ok(self)
    }

    /// A setter of `property` to `{StaticResource key}`.
    #[inline(always)]
    pub fn static_resource(&self, property: &'static impl AnyProperty, key: &str) -> Result<&Self> {
        self.static_resource_untyped(property.property(), key)
    }

    #[inline(never)]
    fn bind_untyped(&self, property: &'static FerroProperty, binding: Rc<dyn BindingBase>) -> &Self {
        rt::add_setter(&self.style, property, rt::to_value(binding));
        self
    }

    /// A setter of `property` to a binding.
    #[inline(always)]
    pub fn bind(&self, property: &'static impl AnyProperty, binding: Rc<dyn BindingBase>) -> &Self {
        self.bind_untyped(property.property(), binding)
    }

    #[inline(never)]
    fn template_bind_untyped(&self, property: &'static FerroProperty, source: &'static FerroProperty) -> &Self {
        rt::add_setter(&self.style, property, rt::to_value(TemplateBinding::new(source)));
        self
    }

    /// A setter of `property` to `{TemplateBinding source}`.
    #[inline(always)]
    pub fn template_bind(&self, property: &'static impl AnyProperty, source: &'static impl AnyProperty) -> &Self {
        self.template_bind_untyped(property.property(), source.property())
    }

    #[inline(never)]
    fn add_template_setter(&self, property: &'static FerroProperty, template: Rc<dyn ferroui_base::styling::ITemplate>) -> &Self {
        self.style.add_setter(Setter::new_template(property, template));
        self
    }

    /// A setter of `property` to a value that `build` makes for each control the setter applies
    /// to (`<Template>` as the value of a setter).
    pub fn set_template<P: ThemeProperty>(&self, property: &'static P, build: fn(&Template<Control>) -> Result<P::Value>) -> &Self {
        let scope = self.scope.clone();
        let template: Rc<dyn ferroui_base::styling::ITemplate> = FuncTemplate::new(move || {
            let template = Template::new(None, Some(NameScopeRef::new(NameScope::new())), &scope);
            template.finish(build(&template))
        });
        self.add_template_setter(property.untyped(), template)
    }

    #[inline(never)]
    fn set_control_template(&self, template: Rc<dyn IControlTemplate>) -> &Self {
        rt::add_setter(&self.style, TemplatedControl::template_property().as_property(), rt::to_value(template));
        self
    }

    /// A setter of `Template` to the control template `build` makes for a control of class `T`.
    #[inline(always)]
    pub fn template<T: ObjectType + Upcast<TemplatedControl>>(&self, build: fn(&Template<T>) -> Result<Ref<Control>>) -> &Self {
        self.set_control_template(control_template(&self.scope, build))
    }

    /// Adds a nested style of `selector` to this style and returns a builder for its setters and
    /// child styles (without requiring a closure).
    #[inline(never)]
    pub fn nested(&self, selector: Selector) -> StyleBuilder {
        let nested = Style::new();
        nested.set_selector(Some(selector));
        nested.enable_selector_index();
        let style = nested.clone().upcast::<StyleBase>();
        self.style.add_style(nested);
        StyleBuilder::child_builder(style, &self.scope, self.variant.clone())
    }

    /// Adds a nested style of `selector` whose setters are all `{DynamicResource key}` entries,
    /// avoiding both a closure and a nested [`Scope`] allocation.
    #[inline(never)]
    pub fn style_dynamics(&self, selector: Selector, entries: &[(&'static FerroProperty, &str)]) -> &Self {
        let nested = Style::new();
        nested.set_selector(Some(selector));
        nested.enable_selector_index();
        let style = nested.clone().upcast::<StyleBase>();
        if !entries.is_empty() {
            add_dynamic_setters(&style, self.variant.as_ref(), entries);
        }
        self.style.add_style(nested);
        self
    }

    /// A nested style of `selector`, with the setters and styles `populate` adds. `populate` is a
    /// function (a closure that captures nothing), so that the step is compiled once and a nested
    /// style costs a call at its call site.
    #[inline(never)]
    pub fn style(&self, selector: Selector, populate: fn(&StyleBuilder) -> Result) -> Result<&Self> {
        let nested = Style::new();
        nested.set_selector(Some(selector));
        nested.enable_selector_index();
        let style = nested.clone().upcast::<StyleBase>();
        let builder = StyleBuilder::child_builder(style, &self.scope, self.variant.clone());
        populate(&builder)?;
        self.style.add_style(nested);
        Ok(self)
    }

    /// An animation of the style.
    #[inline(never)]
    pub fn animation(&self, animation: Ref<ferroui_base::animation::Animation>) -> &Self {
        self.style.add_animation(animation);
        self
    }

    /// The style being built.
    pub fn style_base(&self) -> &Ref<StyleBase> {
        &self.style
    }
}

/// A control template for a control of class `T` whose content `build` makes, with `scope` as
/// the scope of its static resources.
pub fn control_template<T: ObjectType + Upcast<TemplatedControl>>(
    scope: &Scope,
    build: fn(&Template<T>) -> Result<Ref<Control>>,
) -> Rc<dyn IControlTemplate> {
    let scope = scope.clone();
    FuncControlTemplate::new(move |parent, names| {
        let template = Template::<T>::new(Some(parent), Some(names.clone()), &scope);
        template.finish(build(&template))
    })
}

/// A template of a panel (`ItemsPanelTemplate`) whose panel `build` makes.
#[inline(never)]
pub fn items_panel(scope: &Scope, build: fn(&Template<Control>) -> Result<Ref<Panel>>) -> Rc<FuncTemplate<Option<Ref<Panel>>>> {
    let scope = scope.clone();
    FuncTemplate::new(move || {
        let template = Template::new(None, None, &scope);
        Some(template.finish(build(&template)))
    })
}

/// A focus adorner template (`FocusAdornerTemplate`) whose adorner `build` makes.
#[inline(always)]
pub fn focus_adorner(scope: &Scope, build: fn(&Template<Control>) -> Result<Ref<Control>>) -> Rc<FuncTemplate<Option<Ref<Control>>>> {
    template_of_option(scope, build)
}

/// A template of an optional control (`<Template>` for a property of `ITemplateOf<Option<Ref<Control>>>`).
#[inline(never)]
pub fn template_of_option(scope: &Scope, build: fn(&Template<Control>) -> Result<Ref<Control>>) -> Rc<FuncTemplate<Option<Ref<Control>>>> {
    let scope = scope.clone();
    FuncTemplate::new(move || {
        let names = NameScopeRef::new(NameScope::new());
        let template = Template::new(None, Some(names), &scope);
        Some(template.finish(build(&template)))
    })
}

/// A template of a control (`<Template>` as the value of a property of a template type): the
/// control `build` makes, each time the template is built.
#[inline(never)]
pub fn template_of(scope: &Scope, build: fn(&Template<Control>) -> Result<Ref<Control>>) -> Rc<FuncTemplate<Ref<Control>>> {
    let scope = scope.clone();
    FuncTemplate::new(move || {
        let names = NameScopeRef::new(NameScope::new());
        let template = Template::new(None, Some(names), &scope);
        template.finish(build(&template))
    })
}

/// The template of the decorations of a window (`WindowDrawnDecorationsTemplate`) whose
/// content `build` makes.
pub fn decorations_template<T: ObjectType>(
    scope: &Scope,
    build: fn(&Template<T>) -> Result<Ref<ferroui_controls::chrome::WindowDrawnDecorationsContent>>,
) -> Rc<dyn ferroui_controls::chrome::IWindowDrawnDecorationsTemplate> {
    Rc::new(DecorationsTemplate { scope: scope.clone(), build })
}

struct DecorationsTemplate<T: ObjectType> {
    scope: Scope,
    build: fn(&Template<T>) -> Result<Ref<ferroui_controls::chrome::WindowDrawnDecorationsContent>>,
}

impl<T: ObjectType> DecorationsTemplate<T> {
    fn build_content(&self) -> ferroui_controls::templates::TemplateResult<Ref<ferroui_controls::chrome::WindowDrawnDecorationsContent>> {
        let names = NameScopeRef::new(NameScope::new());
        let template = Template::new(None, Some(names.clone()), &self.scope);
        let content = template.finish((self.build)(&template));
        ferroui_controls::templates::TemplateResult::new(content, names)
    }
}

impl<T: ObjectType> ferroui_base::styling::ITemplate for DecorationsTemplate<T> {
    fn build(&self) -> BoxedValue {
        Rc::new(self.build_content().result().clone())
    }
}

impl<T: ObjectType> ferroui_controls::chrome::IWindowDrawnDecorationsTemplate for DecorationsTemplate<T> {
    fn build_typed(&self) -> ferroui_controls::templates::TemplateResult<Ref<ferroui_controls::chrome::WindowDrawnDecorationsContent>> {
        self.build_content()
    }
}

/// A data template (`DataTemplate`) whose content `build` makes for any data.
#[inline(never)]
pub fn data_template(scope: &Scope, build: fn(&Template<Control>) -> Result<Ref<Control>>) -> Rc<dyn IDataTemplate> {
    let scope = scope.clone();
    FuncDataTemplate::new(
        |_| true,
        move |_, names| {
            let template = Template::new(None, Some(names.clone()), &scope);
            Some(template.finish(build(&template)))
        },
        true,
    )
}

/// A data template (`DataTemplate DataType="T"`) for data of the type `T`, whose content
/// `build` makes.
pub fn data_template_of<T: MarkupTyped + ?Sized>(scope: &Scope, build: fn(&Template<Control>) -> Result<Ref<Control>>) -> Rc<dyn IDataTemplate> {
    let scope = scope.clone();
    FuncDataTemplate::new(
        |data| rt::is_instance(&data.cloned(), rt::markup_handle(T::MARKUP)),
        move |_, names| {
            let template = Template::new(None, Some(names.clone()), &scope);
            Some(template.finish(build(&template)))
        },
        true,
    )
}

/// A data template for data of the Rust type `T` (`DataType="x:String"` is `String`), whose
/// content `build` makes.
pub fn data_template_for<T: 'static>(scope: &Scope, build: fn(&Template<Control>) -> Result<Ref<Control>>) -> Rc<dyn IDataTemplate> {
    let scope = scope.clone();
    FuncDataTemplate::new(
        |data| data.is_some_and(|data| data.downcast_ref::<T>().is_some()),
        move |_, names| {
            let template = Template::new(None, Some(names.clone()), &scope);
            Some(template.finish(build(&template)))
        },
        true,
    )
}

#[inline(never)]
fn setter_typed<V: PartialEq + 'static>(property: &'static FerroProperty, value: V) -> Rc<Setter> {
    let setter = rt::new_setter(property);
    Setter::__markup_set_Value(&setter, rt::setter_value(&setter, rt::to_object(value)));
    setter
}

/// A setter of an animation (`<Setter>` of a `KeyFrame`): `property` to `value`.
#[inline(always)]
pub fn setter<P: ThemeProperty>(property: &'static P, value: P::Value) -> Rc<Setter> {
    setter_typed(property.untyped(), value)
}

#[inline(never)]
fn bound_setter_untyped(property: &'static FerroProperty, binding: Rc<dyn BindingBase>) -> Rc<Setter> {
    let setter = rt::new_setter(property);
    Setter::__markup_set_Value(&setter, rt::to_value(binding));
    setter
}

/// A setter of an animation whose value is a binding.
#[inline(always)]
pub fn bound_setter(property: &'static impl AnyProperty, binding: Rc<dyn BindingBase>) -> Rc<Setter> {
    bound_setter_untyped(property.property(), binding)
}

/// `{DynamicResource key}` as a binding of its own (an item of a multi binding).
#[inline(never)]
pub fn dynamic_resource_binding(key: &str) -> Rc<dyn BindingBase> {
    DynamicResourceExtension::with_resource_key(rt::string_object(key)).as_binding()
}

#[inline(never)]
fn add_dynamic_setters(style: &Ref<StyleBase>, variant: Option<&ThemeVariant>, entries: &[(&'static FerroProperty, &str)]) {
    with_dynamic_context(false, variant, Some(rt::to_value(style.clone())), None, |ctx| {
        let sp = rt::service_provider(ctx);
        for &(property, key) in entries {
            let extension = DynamicResourceExtension::with_resource_key(rt::string_object(key)).provide_value(&sp);
            let setter = rt::new_setter(property);
            rt::add_setter_value(style, &setter, rt::to_object(extension));
        }
    });
}

/// A style of `selector` declared in `scope`, with the setters and styles `populate` adds (a
/// style of a styles document).
#[inline(never)]
pub fn style(scope: &Scope, selector: Selector, populate: fn(&StyleBuilder) -> Result) -> Result<Ref<Style>> {
    let nested = Style::new();
    nested.set_selector(Some(selector));
    let style = nested.clone().upcast::<StyleBase>();
    let builder = StyleBuilder::child_builder(style, scope, scope.variant());
    populate(&builder)?;
    Ok(nested)
}

// --- templates and elements ------------------------------------------------------------------

/// Shared non-generic template state borrowed by every [`Element`] built inside a [`Template`].
struct TemplateContext<'a> {
    scope: &'a Scope,
    names: Option<NameScopeRef>,
    variant: Option<ThemeVariant>,
    /// The elements being built, innermost last: the anchor of the bindings of an object of
    /// the template that is not an element (a transform, a key binding).
    elements: RefCell<Vec<Ref<FerroObject>>>,
    /// The first error recorded by an infallible element step (`name`, `static_resource`,
    /// `set_value`), checked when the template finishes.
    error: RefCell<Option<XamlLoadError>>,
}

#[cold]
#[inline(never)]
fn template_failed(error: XamlLoadError) -> ! {
    panic!("{error}")
}

impl<'a> TemplateContext<'a> {
    #[inline(never)]
    fn new(names: Option<NameScopeRef>, scope: &'a Scope) -> Self {
        TemplateContext {
            scope,
            names,
            variant: scope.variant(),
            elements: RefCell::new(Vec::new()),
            error: RefCell::new(None),
        }
    }

    #[cold]
    #[inline(never)]
    fn record_error(&self, error: XamlLoadError) {
        let mut slot = self.error.borrow_mut();
        if slot.is_none() {
            *slot = Some(error);
        }
    }

    #[inline(never)]
    fn take_error(&self) -> Option<XamlLoadError> {
        self.error.borrow_mut().take()
    }
}

/// The content of a template being built for the control `parent`.
pub struct Template<'a, T: ObjectType> {
    parent: Option<&'a Ref<TemplatedControl>>,
    ctx: TemplateContext<'a>,
    _marker: std::marker::PhantomData<&'a T>,
}

impl<'a, T: ObjectType> Template<'a, T> {
    #[inline(always)]
    fn new(parent: Option<&'a Ref<TemplatedControl>>, names: Option<NameScopeRef>, scope: &'a Scope) -> Self {
        Template {
            parent,
            ctx: TemplateContext::new(names, scope),
            _marker: std::marker::PhantomData,
        }
    }

    #[inline(always)]
    fn finish<R>(&self, built: Result<R>) -> R {
        if let Some(error) = self.ctx.take_error() {
            template_failed(error);
        }
        match built {
            Ok(value) => value,
            Err(error) => template_failed(error),
        }
    }

    /// The control the template is applied to (none for a template of a panel, an adorner or
    /// data, or when applied to a control of another class).
    pub fn parent(&self) -> Option<Ref<T>> {
        self.parent.and_then(|parent| parent.cast::<T>())
    }

    /// The scope of the static resources of the template.
    pub fn scope(&self) -> &Scope {
        self.ctx.scope
    }

    /// The name scope of the template.
    pub fn names(&self) -> Option<&NameScopeRef> {
        self.ctx.names.as_ref()
    }

    /// A reference to the element named `name` in the name scope of the template (a value of
    /// an `ElementRef` property: `PlacementTarget="Background"`).
    pub fn element_ref(&self, name: &str) -> Result<Option<ferroui_base::ElementRef<Control>>> {
        element_ref_in(self.ctx.names.as_ref(), name)
    }

    /// Starts the element `object` of the template.
    #[inline(always)]
    pub fn make<E: ObjectType + Upcast<FerroObject>>(&self, object: Ref<E>) -> Element<'_, E> {
        let ctx = ElementCtx::Template(&self.ctx);
        ctx.start(object.upcast_ref::<FerroObject>());
        Element { object, ctx }
    }
}

#[inline(never)]
fn element_ref_in(names: Option<&NameScopeRef>, name: &str) -> Result<Option<ferroui_base::ElementRef<Control>>> {
    let control = names.and_then(|names| names.find(name)).and_then(|object| object.cast::<Control>());
    match control {
        Some(control) => Ok(Some(ferroui_base::ElementRef::of(&control))),
        None => Err(XamlLoadError::with_message(format!("The element '{name}' is not in the name scope of the template."))),
    }
}

/// Borrowed context carried by [`Element`]: `Copy`, no `Rc`, and no `Drop` impl, keeping
/// template builder chains small and avoiding unwind landing pads on every `?`.
#[derive(Clone, Copy)]
enum ElementCtx<'a> {
    Template(&'a TemplateContext<'a>),
    Local(&'a Scope),
}

impl<'a> ElementCtx<'a> {
    #[inline(always)]
    fn scope(self) -> &'a Scope {
        match self {
            ElementCtx::Template(ctx) => ctx.scope,
            ElementCtx::Local(scope) => scope,
        }
    }

    #[inline(always)]
    fn names(self) -> Option<&'a NameScopeRef> {
        match self {
            ElementCtx::Template(ctx) => ctx.names.as_ref(),
            ElementCtx::Local(_) => None,
        }
    }

    #[inline(always)]
    fn priority(self) -> BindingPriority {
        match self {
            ElementCtx::Template(_) => BindingPriority::Template,
            ElementCtx::Local(_) => BindingPriority::LocalValue,
        }
    }

    #[inline(always)]
    fn variant(self) -> Option<ThemeVariant> {
        match self {
            ElementCtx::Template(ctx) => ctx.variant.clone(),
            ElementCtx::Local(scope) => scope.variant(),
        }
    }

    #[cold]
    #[inline(never)]
    fn record_error(self, key: &str, error: XamlLoadError) {
        match self {
            ElementCtx::Template(ctx) => ctx.record_error(error),
            ElementCtx::Local(_) => report(&ResourceKey::from(key), &error),
        }
    }

    #[inline(never)]
    fn start(self, object: &FerroObject) {
        if let Some(styled) = object.downcast_ref::<StyledElement>() {
            styled.begin_init();
            if let ElementCtx::Template(ctx) = self {
                ctx.elements.borrow_mut().push(object.to_ref());
            }
        }
    }

    #[inline(never)]
    fn set_value(self, object: &FerroObject, property: &'static FerroProperty, value: MarkupValue) {
        if let Err(error) = assign(object, property, value, self.priority()) {
            self.record_error(property.name(), error);
        }
    }

    #[inline(never)]
    fn template_bind(object: &FerroObject, property: &'static FerroProperty, source: &'static FerroProperty) {
        let binding = TemplateBinding::default();
        binding.set_property(Some(source));
        let _ = object.bind_binding(property, &binding);
    }

    #[inline(never)]
    fn dynamic(self, object: &FerroObject, property: &'static FerroProperty, key: &str) {
        let in_template = matches!(self, ElementCtx::Template(_));
        let variant = self.variant();
        let target = object.to_ref();
        if object.is::<StyledElement>() {
            with_dynamic_context(in_template, variant.as_ref(), None, rt::to_value(target.clone()), |ctx| {
                let _ = rt::bind_dynamic_resource(ctx, &target, property, key, 0, 0);
            });
        } else {
            let anchor = self.scope().anchor_value();
            with_dynamic_context(in_template, variant.as_ref(), anchor, None, |ctx| {
                let _ = rt::bind_dynamic_resource(ctx, &target, property, key, 0, 0);
            });
        }
    }

    #[inline(never)]
    fn static_resource(self, object: &FerroObject, property: &'static FerroProperty, key: &str) {
        let scope = self.scope();
        let target = ValueType::new(property.property_type(), property.property_type_name());
        let variant = object
            .downcast_ref::<StyledElement>()
            .and_then(|element| element.actual_theme_variant())
            .or_else(|| self.variant());
        match scope.static_resource_for(key, Some(target), variant.as_ref()) {
            Ok(value) => {
                if let Err(error) = assign(object, property, value, self.priority()) {
                    self.record_error(key, error);
                }
            }
            Err(error) => self.record_error(key, error),
        }
    }

    #[inline(never)]
    fn bind(self, object: &FerroObject, property: &'static FerroProperty, binding: Rc<dyn BindingBase>) {
        let anchor = if object.is::<StyledElement>() {
            None
        } else if let ElementCtx::Template(ctx) = self {
            ctx.elements.borrow().last().cloned()
        } else {
            None
        };
        let _ = object.bind_binding_with_anchor(property, &*binding, anchor.as_ref());
    }

    #[inline(never)]
    fn name(self, object: &FerroObject, name: &str) {
        if let Some(styled) = object.downcast_ref::<StyledElement>() {
            styled.set_direct_value(StyledElement::name_property(), Some(String::from(name)));
        }
        if let Some(names) = self.names() {
            if let Err(error) = names.try_register(name, object.to_ref()) {
                self.record_error(name, XamlLoadError::with_message(error.to_string()));
            }
        }
    }

    #[inline(never)]
    fn template_bind_with(
        object: &FerroObject,
        property: &'static FerroProperty,
        source: Option<&'static FerroProperty>,
        converter: Option<Rc<dyn IValueConverter>>,
        mode: Option<BindingMode>,
        parameter: Option<BoxedValue>,
    ) {
        let binding = TemplateBinding::default();
        binding.set_property(source);
        binding.set_converter(converter);
        if let Some(mode) = mode {
            binding.set_mode(mode);
        }
        binding.set_converter_parameter(parameter);
        let _ = object.bind_binding(property, &binding);
    }

    #[inline(never)]
    fn style(self, object: &FerroObject, selector: Selector, populate: &mut dyn FnMut(&StyleBuilder) -> Result) -> Result {
        let scope = self.scope();
        let nested = Style::new();
        nested.set_selector(Some(selector));
        let style = nested.clone().upcast::<StyleBase>();
        let builder = StyleBuilder::child_builder(style, scope, self.variant());
        populate(&builder)?;
        if let Some(styled) = object.downcast_ref::<StyledElement>() {
            styled.styles().add(nested);
        }
        Ok(())
    }

    #[inline(never)]
    fn class(object: &FerroObject, name: &str) {
        if let Some(styled) = object.downcast_ref::<StyledElement>() {
            styled.classes().add(name);
        }
    }

    #[inline(never)]
    fn end(self, object: &FerroObject) {
        if let Some(styled) = object.downcast_ref::<StyledElement>() {
            if let ElementCtx::Template(ctx) = self {
                ctx.elements.borrow_mut().pop();
            }
            styled.end_init();
        }
    }
}

#[inline(never)]
fn add_children_owned<const N: usize>(object: &FerroObject, children: [Ref<Control>; N]) {
    if let Some(panel) = object.downcast_ref::<Panel>() {
        let collection = panel.children();
        for child in children {
            collection.add(child);
        }
    }
}

/// An element being built: its properties, bindings, name and children. A styled element is
/// initialised between [`make`](Template::make) and [`end`](Self::end), as compiled markup
/// initialises it.
///
/// Every step forwards to a non-generic `#[inline(never)]` function on [`ElementCtx`], so the
/// typed methods stay thin and a step is compiled once, not once per class of element.
pub struct Element<'a, E: ObjectType> {
    object: Ref<E>,
    ctx: ElementCtx<'a>,
}

impl<'a, E: ObjectType + Upcast<FerroObject>> Element<'a, E> {
    /// Starts `object`, of an element made outside a template (a value of a setter or a
    /// resource): its values are local values.
    #[inline(always)]
    pub fn local(object: Ref<E>, scope: &'a Scope) -> Self {
        let ctx = ElementCtx::Local(scope);
        ctx.start(object.upcast_ref::<FerroObject>());
        Self { object, ctx }
    }

    #[inline(always)]
    fn as_object(&self) -> &FerroObject {
        self.object.upcast_ref::<FerroObject>()
    }

    /// Starts the element `object` as a child of this one (with its scope, names and priority).
    #[inline(always)]
    pub fn make<C: ObjectType + Upcast<FerroObject>>(&self, object: Ref<C>) -> Element<'a, C> {
        self.ctx.start(object.upcast_ref::<FerroObject>());
        Element { object, ctx: self.ctx }
    }

    /// Sets `property` to `value`.
    #[inline(always)]
    pub fn set<P: ThemeProperty>(self, property: &'static P, value: P::Value) -> Self {
        property.set_on(self.as_object(), value, self.ctx.priority());
        self
    }

    /// Sets `property` to the markup value `value`.
    #[inline(always)]
    pub fn set_value(self, property: &'static impl AnyProperty, value: MarkupValue) -> Self {
        self.ctx.set_value(self.as_object(), property.property(), value);
        self
    }

    /// Binds `property` to the property `source` of the templated parent (`{TemplateBinding}`).
    #[inline(always)]
    pub fn template_bind(self, property: &'static impl AnyProperty, source: &'static impl AnyProperty) -> Self {
        ElementCtx::template_bind(self.as_object(), property.property(), source.property());
        self
    }

    /// Binds `property` to the dynamic resource `key` (`{DynamicResource key}`).
    #[inline(always)]
    pub fn dynamic(self, property: &'static impl AnyProperty, key: &str) -> Self {
        self.ctx.dynamic(self.as_object(), property.property(), key);
        self
    }

    /// Sets `property` to the static resource `key` (`{StaticResource key}`), looked up for the
    /// theme variant of the element.
    #[inline(always)]
    pub fn static_resource(self, property: &'static impl AnyProperty, key: &str) -> Self {
        self.ctx.static_resource(self.as_object(), property.property(), key);
        self
    }

    /// Binds `property` to `binding`.
    #[inline(always)]
    pub fn bind(self, property: &'static impl AnyProperty, binding: Rc<dyn BindingBase>) -> Self {
        self.ctx.bind(self.as_object(), property.property(), binding);
        self
    }

    /// Names the element (`x:Name`) and registers it in the name scope of the template.
    #[inline(always)]
    pub fn name(self, name: &str) -> Self {
        self.ctx.name(self.as_object(), name);
        self
    }

    /// Binds `property` to a property of the templated parent with a converter, a mode or a
    /// converter parameter (`{TemplateBinding source, Converter=..}`); `source` `None` binds to
    /// the templated parent itself (`{TemplateBinding}`).
    #[inline(always)]
    pub fn template_bind_with(
        self,
        property: &'static impl AnyProperty,
        source: Option<&'static FerroProperty>,
        converter: Option<Rc<dyn IValueConverter>>,
        mode: Option<BindingMode>,
        parameter: Option<BoxedValue>,
    ) -> Self {
        ElementCtx::template_bind_with(self.as_object(), property.property(), source, converter, mode, parameter);
        self
    }

    /// Sets `property` to `child`, an element (`Border.Child`, `Popup.Child`).
    #[inline(always)]
    pub fn child<P, U, C>(self, property: &'static P, child: Element<'_, C>) -> Self
    where
        P: ThemeProperty<Value = Option<Ref<U>>>,
        U: ObjectType,
        C: ObjectType + Upcast<FerroObject> + Upcast<U>,
    {
        let child = child.end().upcast::<U>();
        self.set(property, Some(child))
    }

    /// Sets `property`, of any value, to `child`, an element (`ContentControl.Content`).
    #[inline(always)]
    pub fn content<C: ObjectType + Upcast<FerroObject>>(self, property: &'static impl AnyProperty, child: Element<'_, C>) -> Self {
        let child = child.end();
        self.set_value(property, value(child))
    }

    /// A style of the element (`<Border.Styles>`), of `selector`, with the setters and styles
    /// `populate` adds.
    #[inline(always)]
    pub fn style(self, selector: Selector, populate: impl FnOnce(&StyleBuilder) -> Result) -> Result<Self>
    where
        E: Upcast<StyledElement>,
    {
        let mut populate = Some(populate);
        self.ctx.style(self.as_object(), selector, &mut |builder| (populate.take().expect("populated once"))(builder))?;
        Ok(self)
    }

    /// Runs `f` with the element (an addition to a collection of it, a call of a method).
    #[inline(always)]
    pub fn with(self, f: impl FnOnce(&Ref<E>) -> Result) -> Result<Self> {
        f(&self.object)?;
        Ok(self)
    }

    /// Adds the style class `name`.
    #[inline(always)]
    pub fn class(self, name: &str) -> Self
    where
        E: Upcast<StyledElement>,
    {
        ElementCtx::class(self.as_object(), name);
        self
    }

    /// Adds `children` to the children of the panel.
    #[inline(always)]
    pub fn children<const N: usize>(self, children: [Ref<Control>; N]) -> Self
    where
        E: Upcast<Panel>,
    {
        add_children_owned(self.as_object(), children);
        self
    }

    /// Ends the initialisation of the element and returns it.
    #[inline(always)]
    pub fn end(self) -> Ref<E> {
        self.ctx.end(self.as_object());
        self.object
    }

    /// [`end`](Self::end) as a control.
    #[inline(always)]
    pub fn control(self) -> Ref<Control>
    where
        E: Upcast<Control>,
    {
        self.end().upcast()
    }
}

/// Starts `object` as an element made outside a template, in `scope` (the value of a setter or
/// a resource).
#[inline(always)]
pub fn element<E: ObjectType + Upcast<FerroObject>>(object: Ref<E>, scope: &Scope) -> Element<'_, E> {
    Element::local(object, scope)
}

/// The type key of the class `T` (`x:Key="{x:Type T}"`).
#[inline(always)]
pub fn type_key<T: ObjectType>() -> ResourceKey {
    ResourceKey::Type(T::TYPE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::input::InputElement;
    use ferroui_controls::{Border, ITemplateOf};

    #[test]
    fn bulk_resource_tables_resolve_eager_and_deferred_entries() {
        let dict = ResourceDictionary::new();
        let scope = Scope::empty();
        let res = Resources::new(&dict, &scope);
        res.colors(&[("C1", 0xFF11_2233), ("C2", 0x8044_5566)]);
        res.doubles(&[("D1", 12.5)]);
        res.thicknesses(&[("T1", Thickness::uniform(4.0))]);
        res.corner_radii(&[("R1", CornerRadius::uniform(6.0))]);
        res.texts(&[("S1", "hello")]);
        res.color_brushes(&[("B1", 0xFFAA_BBCC)]);
        res.static_color_brushes(&[("B2", "C1")]);
        res.dynamic_color_brushes(&[("B3", "C2")]);
        res.aliases(&[("A1", "B1")]);

        let c1 = dict.try_get_resource(&ResourceKey::from("C1"), None).unwrap().unwrap();
        assert_eq!(c1.downcast_ref::<Color>(), Some(&Color::from_uint32(0xFF11_2233)));
        let d1 = dict.try_get_resource(&ResourceKey::from("D1"), None).unwrap().unwrap();
        assert_eq!(d1.downcast_ref::<f64>(), Some(&12.5));
        let t1 = dict.try_get_resource(&ResourceKey::from("T1"), None).unwrap().unwrap();
        assert_eq!(t1.downcast_ref::<Thickness>(), Some(&Thickness::uniform(4.0)));
        let r1 = dict.try_get_resource(&ResourceKey::from("R1"), None).unwrap().unwrap();
        assert_eq!(r1.downcast_ref::<CornerRadius>(), Some(&CornerRadius::uniform(6.0)));
        let s1 = dict.try_get_resource(&ResourceKey::from("S1"), None).unwrap().unwrap();
        assert_eq!(s1.downcast_ref::<String>().map(String::as_str), Some("hello"));

        let b1 = dict.try_get_resource(&ResourceKey::from("B1"), None).unwrap().unwrap();
        let b1_ref = b1.downcast_ref::<Ref<SolidColorBrush>>().unwrap();
        assert_eq!(b1_ref.color(), Color::from_uint32(0xFFAA_BBCC));

        let b2 = dict.try_get_resource(&ResourceKey::from("B2"), None).unwrap().unwrap();
        let b2_ref = b2.downcast_ref::<Ref<SolidColorBrush>>().unwrap();
        assert_eq!(b2_ref.color(), Color::from_uint32(0xFF11_2233));

        let host = Border::new();
        host.resources().merged_dictionaries().add(Rc::<dyn IResourceProvider>::from(dict.clone()));
        let b3 = dict.try_get_resource(&ResourceKey::from("B3"), None).unwrap().unwrap();
        let b3_ref = b3.downcast_ref::<Ref<SolidColorBrush>>().unwrap();
        assert_eq!(b3_ref.color(), Color::from_uint32(0x8044_5566));

        let a1 = dict.try_get_resource(&ResourceKey::from("A1"), None).unwrap().unwrap();
        let a1_ref = a1.downcast_ref::<Ref<SolidColorBrush>>().unwrap();
        assert_eq!(a1_ref.color(), Color::from_uint32(0xFFAA_BBCC));
    }

    #[test]
    fn style_dynamics_and_nested_populate_child_styles() {
        let dict = ResourceDictionary::new();
        let scope = Scope::empty();
        let res = Resources::new(&dict, &scope);
        res.control_theme("TestTheme", |theme| {
            theme.target::<Control>();
            theme.dynamics(&[
                (Control::tag_property().property(), "TagKey"),
                (InputElement::is_enabled_property().property(), "EnabledKey"),
            ]);
            theme.style_dynamics(
                nesting().class(":pointerover"),
                &[(Control::tag_property().property(), "HoverTagKey")],
            );
            theme.nested(nesting().class(":disabled")).set(InputElement::is_enabled_property(), false);
            Ok(())
        });

        let found = dict.try_get_resource(&ResourceKey::from("TestTheme"), None).unwrap().unwrap();
        let theme = found.downcast_ref::<Ref<ControlTheme>>().unwrap();
        assert_eq!(theme.setters().count(), 2);
        assert_eq!(theme.children().count(), 2);
    }

    #[test]
    #[should_panic(expected = "already registered")]
    fn duplicate_template_name_reports_load_error() {
        let scope = Scope::empty();
        let tmpl = template_of(&scope, |t| {
            let first = t.make(Border::new()).name("PART_Dup");
            let second = t.make(Border::new()).name("PART_Dup");
            Ok(first.child(ferroui_controls::Decorator::child_property(), second).control())
        });
        let _ = tmpl.build_typed();
    }

    #[test]
    #[should_panic(expected = "Static resource 'MissingResourceKey' not found.")]
    fn missing_template_static_resource_reports_load_error() {
        let scope = Scope::empty();
        let tmpl = template_of(&scope, |t| {
            Ok(t.make(Border::new())
                .static_resource(Border::background_property(), "MissingResourceKey")
                .control())
        });
        let _ = tmpl.build_typed();
    }

    #[test]
    fn on_platform_and_on_form_factor_return_default_when_unmatched() {
        assert_eq!(on_platform(42, &[("UnknownPlatform", 99)]), 42);
        assert_eq!(
            on_form_factor("desktop", &[(ferroui_base::platform::FormFactorType::Mobile, "mobile")]),
            "desktop"
        );
    }
}
