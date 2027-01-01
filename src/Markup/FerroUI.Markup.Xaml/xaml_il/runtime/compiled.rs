//! The helpers that Rust source generated from markup calls (the emitter of
//! the ahead-of-time compiler, docs/porting/xaml.md, section 9.9 item R3).
//!
//! Not a port of an upstream file: upstream's compiler emits IL that calls
//! the members of the framework and the runtime helpers directly and lets
//! their exceptions propagate. Generated Rust has an error channel instead
//! ([`XamlLoadError`]); these helpers perform the steps of the run-time
//! loader whose failure is a load error, with the same messages, so that a
//! document built by generated code fails exactly where and as the run-time
//! loader fails.

use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Display;
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::Rc;

use ferroui_base::controls::{
    IDeferredContent, INameScope, NameScope, NameScopeRef, NameScopeValueError, ResourceDictionary, ResourceKey, ResourceValue,
};
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::metadata::{
    from_markup_value, into_markup_value, service, IServiceProvider, MarkupAssembly, MarkupInvokeError, MarkupValue,
};
use ferroui_base::utilities::{UriExtensions, UriRef};
use ferroui_base::data::core::{
    BoxedPropertyGetter, BoxedPropertySetter, ClrPropertyInfo, FalliblePropertyGetter, IPropertyInfo, PropertySetter,
};
use ferroui_base::data::core::plugins::PropertyAccessorFactory;
use ferroui_base::data::{
    BindingBase, BindingError, BindingPriority, CompiledBinding, CompiledBindingPath, CompiledBindingPathBuilder,
    CompiledBindingPathElementKind, PathBindBackInvoke,
    PathEventHandlerInvoke, PathFunctionArgument, PathFunctionInvoke,
};
use ferroui_base::metadata::{MarkupInvoke, MarkupProperty, MarkupType};
use ferroui_base::metadata::typed_path::{TypedPathGetter, TypedPathProbe, TypedPathSetter};
use ferroui_base::AnyValue;
use ferroui_base::styling::{Setter, SetterBase, StyleBase};
use ferroui_base::{BoxedValue, FerroObject, FerroProperty, ObjectType, Ref, StyledElement, TypeInfo, UnsetValueType, Visual};
use ferroui_controls::templates::{ContentOnDemand, ContentOwner, IContentOnDemand};

use super::{
    DeferredContent, DeferredContentBuilder, FerroXamlIlXmlNamespaceInfo, FrameworkContextServices,
    IFerroXamlIlXmlNamespaceInfoProvider, IStaticServiceProvider, IXamlIlContextServices, Surroundings, XamlIlContext,
    XamlIlContextDefinition, XamlIlRuntimeHelpers, XmlNamespaceTypes, XmlNamespaces,
};
use super::xaml_il_runtime_helpers::DeferredParentServiceProvider;
use crate::converters::{ColorToBrushConverter, ITypeDescriptorContext};
use crate::markup_extensions::compiled_bindings::PropertyInfoAccessorFactory;
use crate::markup_extensions::StaticResourceExtension;
use crate::object_casts::{resource_key_of, TargetProperty};
use crate::{ServiceProviderExtensions, XamlLoadError};

// The row tables of theme resources (#568, `theme_resources.rs`): the rows and the builders of
// the shapes generated code writes as rows.
pub use super::binding_program::{BindingPathImport, BindingPathProgram};
pub use super::setter_choice::{choice_receiver, TypedSetterChoice};
pub use super::construction::{compiled_path_geometry, construction_object, construction_result, ConstructionImports, ConstructionImport, ConstructionInput, ConstructionProgram, ConstructionRegister, ObjectDocumentProgram};
pub use super::theme_resources::{
    add_color_resources, add_corner_radius_resources, add_double_resources, add_dynamic_brushes, add_literal_brushes,
    add_resource_aliases, add_static_brushes, add_string_resources, add_thickness_resources, DynamicBrushRow,
    LiteralBrushRow, ResourceAliasRow, StaticBrushRow, TypedResourceProgram, ValueRow,
};
// Packed row tables (#855, `packed_resource_rows.rs`).
pub use super::theme_resources::{
    add_packed_color_resources, add_packed_corner_radius_resources, add_packed_double_resources,
    add_packed_dynamic_brushes, add_packed_literal_brushes, add_packed_resource_aliases, add_packed_static_brushes,
    add_packed_string_resources, add_packed_thickness_resources, PackedRows, PackedValueRows,
};
// The tables of control themes (#568, `theme_styles.rs`): a control theme, a selector chain, the
// run-time choice of the setter of a resource value and a run of template bindings as data.
pub use super::theme_styles::{
    assign_resource_value, bind_template_bindings, build_control_theme, build_selector, selector_operand, ControlThemeTable, PropertyFn,
    ResourceChoice, SelectorImports, SelectorProperty, SelectorStep, SetterForm, StyleMember, TemplateBindingRow, ThemeKey,
    ThemeSetter, ThemeTemplate, ThemeValue, ThemeValueFn, TypedSelectorProgram, TypedStyleImports, TypedStyleProgram, ValueHandle,
};
// The units of a compiled theme (#568, `theme_units.rs`): a unit, its runs and the function the
// builds of the dictionaries apply them with.
pub use super::theme_run_program::{apply_theme_run, ThemeRunImport};
pub use super::theme_units::{
    active_theme_units, apply_theme_region, apply_theme_unit, find_theme_unit, register_theme_parts,
    register_theme_parts_if_absent, register_wider_theme_parts, registered_theme_parts, report_trimmed_theme,
    set_active_theme_units, trimmed_type_keys, wider_theme_parts, ThemeParts, ThemeUnit, ThemeUnitRun,
};

/// Materialize an independently linkable constant from the build-time image.
/// A live program can retain its own instructions without retaining the entire theme image.
pub const fn program_bytes<const N: usize>(image: &[u8], offset: usize) -> [u8; N] {
    let mut bytes = [0; N];
    let mut i = 0;
    while i < N {
        bytes[i] = image[offset + i];
        i += 1;
    }
    bytes
}

/// The exception a step of generated code failed with: the type name of the
/// exception the managed original throws there (the name the run-time
/// loader gives its error as well, `XamlError::type_name` of the loader
/// crate), its message and the position of the node being built. It is the
/// inner error of the [`XamlLoadError`] the step returns
/// ([`at`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompiledLoadError {
    type_name: &'static str,
    message: String,
    line_number: i32,
    line_position: i32,
}

impl CompiledLoadError {
    /// The name of the exception type (`ArgumentException`,
    /// `TargetInvocationException`, ...).
    pub fn type_name(&self) -> &'static str {
        self.type_name
    }

    /// The message, without the position.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The line of the node that was being built.
    pub fn line_number(&self) -> i32 {
        self.line_number
    }

    /// The position of the node that was being built.
    pub fn line_position(&self) -> i32 {
        self.line_position
    }
}

impl Display for CompiledLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.type_name, self.message)
    }
}

impl std::error::Error for CompiledLoadError {}

/// The load error of a failure, an exception of the type `type_name`, at
/// the position `line`, `position` of the document, with the message the
/// run-time loader gives a failure of the node it was evaluating: the
/// message of the load exception of the compiler (the message followed by
/// `Line <line>, position <position>.` unless both are 0), then the
/// position in parentheses. The inner error is a [`CompiledLoadError`]
/// that carries the type name.
pub fn at(type_name: &'static str, message: impl Display, line: i32, position: i32) -> XamlLoadError {
    let message = message.to_string();
    let positioned = match (line, position) {
        (0, 0) => message.clone(),
        _ => format!("{message} Line {line}, position {position}."),
    };
    XamlLoadError::with_inner(
        format!("{positioned} (line {line} position {position})"),
        CompiledLoadError { type_name, message, line_number: line, line_position: position },
    )
}

fn fold_case(character: char) -> char {
    let mut upper = character.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(single), None) => single,
        // A mapping to several characters (`ß` -> `SS`) is not a simple mapping.
        _ => character,
    }
}

fn equals_ignore_case(mut actual: impl Iterator<Item = char>, mut expected: impl Iterator<Item = char>) -> bool {
    loop {
        match (actual.next(), expected.next()) {
            (None, None) => return true,
            (Some(a), Some(b)) if a == b || fold_case(a) == fold_case(b) => {}
            _ => return false,
        }
    }
}

/// Whether `uri` is the URI `root` followed by `name`, compared as upstream's
/// generated loader compares a requested URI with the URI of a document:
/// `string.Equals(uri, documentUri, StringComparison.OrdinalIgnoreCase)`, an
/// ordinal comparison of the characters after their simple (one character to
/// one character) upper-case mapping, for every script, not only ASCII.
/// The comparison of the documents whose URIs a request may spell escaped is
/// [`uri_equals_escaped`], which the generated loader names for them.
pub fn uri_equals(uri: &str, root: &str, name: &str) -> bool {
    equals_ignore_case(uri.chars(), root.chars().chain(name.chars()))
}

/// Whether the URI of a document, `root` followed by `name`, may be requested escaped: it has a
/// character that a URI escapes, or an escape. The generated loader compares a request with such a
/// document by [`uri_equals_escaped`], and with any other by [`uri_equals`].
pub fn uri_needs_unescaping(uri: &str) -> bool {
    uri.chars().any(|c| !c.is_ascii() || c.is_ascii_control() || " %\"<>`{}#?^|\\".contains(c))
}

/// [`uri_equals`] for a document whose URI may be requested escaped (`uri_needs_unescaping`):
/// asset paths use the same unescaping as the asset loader before the ordinal, case-insensitive
/// comparison.
pub fn uri_equals_escaped(uri: &str, root: &str, name: &str) -> bool {
    use url::Position::{AfterPath, BeforePath};

    if !(uri.contains('%') || root.contains('%') || name.contains('%')) {
        return uri_equals(uri, root, name);
    }
    match (url::Url::parse(uri), url::Url::parse(&format!("{root}{name}"))) {
        (Ok(actual), Ok(expected)) if UriExtensions::is_asset(&actual) && UriExtensions::is_asset(&expected) => {
            let actual_path = UriExtensions::get_unescape_absolute_path(&actual);
            let expected_path = UriExtensions::get_unescape_absolute_path(&expected);
            equals_ignore_case(actual[..BeforePath].chars(), expected[..BeforePath].chars())
                && equals_ignore_case(actual_path.chars(), expected_path.chars())
                && equals_ignore_case(actual[AfterPath..].chars(), expected[AfterPath..].chars())
        }
        _ => uri_equals(uri, root, name),
    }
}

/// `target.Bind(property, binding)`: what the binding setter of a registered
/// property does. `value` is viewed through the binding contract as the
/// run-time loader views it (in its untyped form, [`to_value`]); a value that
/// is no binding is the loader's error at `line`, `position` (the position of
/// the value).
pub fn bind<V: PartialEq + 'static>(
    target: &Ref<FerroObject>,
    property: &'static FerroProperty,
    value: V,
    line: i32,
    position: i32,
) -> Result<(), XamlLoadError> {
    let value = to_value(value);
    let binding = from_markup_value::<Rc<dyn BindingBase>>(&value).ok_or_else(|| match &value {
        None => at("NullReferenceException", "The binding is null", line, position),
        Some(value) => at(
            "InvalidCastException",
            format!("Unable to cast object of type '{}' to type 'FerroUI.Data.BindingBase'.", value.type_name()),
            line,
            position,
        ),
    })?;
    let _ = target.bind_binding(property, &*binding);
    Ok(())
}

/// `value` boxed as it is (the boxing of a value the run-time loader makes
/// without a conversion).
pub fn boxed<T: PartialEq + 'static>(value: T) -> MarkupValue {
    Some(Rc::new(value))
}

/// The canonical handle of a class of the object model (`Ref<T>`): the type
/// a run-time type check of generated code names a class by.
pub fn class_handle(class: &'static TypeInfo) -> ValueType {
    let handle = class.handle().unwrap_or_else(|| panic!("{} has no handle", class.full_name()));
    ValueType::new(handle, class.name())
}

/// The canonical handle of a markup type (its first handle): the type a
/// run-time type check of generated code names a markup type by.
pub fn markup_handle(markup: &'static MarkupType) -> ValueType {
    let handle = markup.handles.first().unwrap_or_else(|| panic!("{} has no handle", markup.full_name()));
    handle()
}

/// `value is T` for the type with the handle `target` (the `isinst` check
/// the run-time choice of a property setter makes): `value` is not null and
/// its run-time type (the class of an object, else the type of the value) is
/// assignable to `target`.
///
/// The run-time loader asks its type system, which projects the same
/// metadata ([`TypeInfo`] for classes, the contracts and bases a markup type
/// declares); generated code asks the assignability of the untyped value
/// conversions ([`ValueTypes::is_assignable`]), which the declarations of
/// that metadata register.
///
/// A value held in another handle of the markup type of `target` (the nullable form
/// `Option<Rc<dyn Contract>>`, which `ResolveByName` provides for a property of that type:
/// it brings the element to the type the property stores) is an instance of it, as the
/// run-time loader takes the type of a value from the metadata that declares its handle.
pub fn is_instance(value: &MarkupValue, target: ValueType) -> bool {
    let Some(value) = value else { return false };
    if let Some(object) = ValueTypes::as_object(&**value) {
        let class = object.get_type();
        if let Some((target_class, false)) = TypeInfo::find_by_handle(target.id()) {
            return target_class.is_assignable_from(class);
        }
        return match class.handle() {
            Some(handle) => ValueTypes::is_assignable(ValueType::new(handle, class.name()), target),
            None => false,
        };
    }
    if ValueTypes::is_assignable(ValueType::of_value(&**value), target) {
        return true;
    }
    // Check nullable wrapper forms via ValueTypes before falling back to MarkupType reflection:
    // null of a nullable form is never an instance (`isinst`), while a non-null inner value
    // assignable to `target` matches without requiring runtime MarkupType tables.
    if ValueTypes::nullable_inner(ValueType::of_value(&**value)).is_some() {
        let Some(inner) = ValueTypes::normalize(value.clone()) else {
            return false;
        };
        if ValueTypes::is_assignable(ValueType::of_value(&*inner), target) {
            return true;
        }
        if let Some(object) = ValueTypes::as_object(&*inner) {
            let class = object.get_type();
            if let Some((target_class, false)) = TypeInfo::find_by_handle(target.id()) {
                return target_class.is_assignable_from(class);
            }
            if let Some(handle) = class.handle() {
                return ValueTypes::is_assignable(ValueType::new(handle, class.name()), target);
            }
        }
    }
    // Fallback for multi-handle markup types when full MarkupType metadata is registered.
    MarkupType::find_by_handle(value.value_type_id())
        .filter(|markup| markup.handles.iter().any(|handle| handle().id() == target.id()))
        .is_some_and(|_| ValueTypes::normalize(value.clone()).is_some())
}

/// The value `value` as the Rust type `T` a member declares, with the
/// conversion of the run-time loader (`to_exact`: the value as it is, the
/// assignability casts of the untyped value conversions, null converted to
/// the null of `T`). A value that does not convert is the loader's error for
/// the argument `index` of `member` at `line`, `position`.
pub fn exact<T: Clone + 'static>(
    value: MarkupValue,
    member: &str,
    index: usize,
    line: i32,
    position: i32,
) -> Result<T, XamlLoadError> {
    // The conversion and its error do not depend on `T` beyond its value type (#1000): one
    // function for every type, and only the typed read of the result in each instance.
    let target = ValueType::of::<T>();
    let (value, converted) = exact_conversion(value, target);
    match converted.as_ref().and_then(|converted| converted.downcast_ref::<T>()) {
        Some(converted) => Ok(converted.clone()),
        None => Err(exact_error(&value, target, member, index, line, position)),
    }
}

/// The conversion of [`exact`] to the value type `target`: the value as the conversion read
/// it, and the converted value, if any.
#[inline(never)]
fn exact_conversion(value: MarkupValue, target: ValueType) -> (MarkupValue, Option<BoxedValue>) {
    let value = match (&value, target.is_object()) {
        (Some(boxed), true) => untyped_object_form(boxed).map(Some).unwrap_or(value),
        _ => value,
    };
    let converted = match &value {
        Some(boxed) if boxed.value_type_id() == target.id() => Some(boxed.clone()),
        Some(boxed) => ValueTypes::try_cast(boxed, target),
        None => ValueTypes::try_convert(None, target).flatten(),
    };
    (value, converted)
}

/// The error of [`exact`] for a value that does not convert to `target`.
#[inline(never)]
fn exact_error(value: &MarkupValue, target: ValueType, member: &str, index: usize, line: i32, position: i32) -> XamlLoadError {
    // A value whose cast refuses it (a negative time span for a `Duration`): the error of the
    // cast, as the run-time loader reports it (`to_exact`).
    if let Some(error) = value.as_ref().and_then(|boxed| ValueTypes::cast_error(boxed, target)) {
        return at(TARGET_INVOCATION_EXCEPTION, error, line, position);
    }
    let error = MarkupInvokeError::Argument {
        index,
        expected: target.name(),
        actual: match value {
            Some(value) => value.type_name().to_string(),
            None => "null".to_string(),
        },
    };
    at("InvalidCastException", format!("{member}: {error}"), line, position)
}

/// The type name of the exception a member call of generated code that
/// fails with an error of its own is reported as: the run-time loader
/// reports the failure of a member it invokes (`EndInit`, a setter) as the
/// exception that wraps the exception of the member.
pub const TARGET_INVOCATION_EXCEPTION: &str = "TargetInvocationException";

/// The result of a member generated code invoked, with its error as the
/// load error the run-time loader reports for the failure of a member it
/// invokes: the exception that wraps the exception of the member
/// ([`TARGET_INVOCATION_EXCEPTION`]) at `line`, `position` ([`at`]). The
/// error path is one function for every member, outside the generated
/// code.
#[inline]
pub fn invoked<T, E: Display>(result: Result<T, E>, line: i32, position: i32) -> Result<T, XamlLoadError> {
    match result {
        Ok(value) => Ok(value),
        Err(error) => Err(invocation_error(&error, line, position)),
    }
}

#[cold]
#[optimize(size)]
#[inline(never)]
fn invocation_error(error: &dyn Display, line: i32, position: i32) -> XamlLoadError {
    at(TARGET_INVOCATION_EXCEPTION, error, line, position)
}

/// The name scope field of the context of a document
/// (`FerroXamlIlContextNameScopeField`): the name scope of the parent
/// service provider, `None` when it has none.
pub fn name_scope_of(parent: Option<&Rc<dyn IServiceProvider>>) -> Option<Rc<dyn INameScope>> {
    parent.and_then(|parent| parent.get_name_scope())
}

/// The value of `Setter.Value` as the run-time loader passes it to the
/// setter: converted to the exact type of the property the setter already
/// names (managed code assigns an instance of that type already; here the
/// untyped value is brought to the property's Rust type with the
/// assignability casts of the untyped value conversions). A value that is
/// not of the type of the property (a binding, the unset marker, a template
/// the setter instantiates), and any value of a setter without its property,
/// is passed as it is.
pub fn setter_value(setter: &ferroui_base::styling::Setter, value: MarkupValue) -> MarkupValue {
    let (Some(boxed), Some(property)) = (&value, setter.property()) else { return value };
    let target = ferroui_base::type_names::value_type_of(property);
    let boxed = match target.is_object() {
        true => untyped_object_form(boxed).unwrap_or_else(|| boxed.clone()),
        false => boxed.clone(),
    };
    let converted = match boxed.value_type_id() == target.id() {
        true => Some(boxed),
        false => ValueTypes::try_cast(&boxed, target),
    };
    match converted {
        Some(converted) => Some(converted),
        None => value,
    }
}

/// A setter added to a style (`<Setter Property=".." Value=".."/>` in a style
/// or a control theme): `new Setter()`, `Property` set to `property`,
/// `Value` set to `value` ([`setter_value`]), then `style.Add(setter)`, the
/// calls the statements of generated code make, through the same typed
/// functions. `value` has no statements of its own; it is evaluated before
/// the call (it reads nothing of the setter).
#[inline(never)]
pub fn add_setter(style: &Ref<StyleBase>, property: &'static FerroProperty, value: MarkupValue) {
    let setter = new_setter(property);
    add_setter_value(style, &setter, value);
}

/// The first half of [`add_setter`] for a value with statements of its own:
/// `new Setter()` with `Property` set to `property`.
#[inline(never)]
pub fn new_setter(property: &'static FerroProperty) -> Rc<Setter> {
    let setter = Setter::__markup_new_0();
    Setter::__markup_set_Property(&setter, Some(property));
    setter
}

/// The second half of [`add_setter`]: `Value` of `setter` set to `value`
/// ([`setter_value`]), then `style.Add(setter)`.
#[inline(never)]
pub fn add_setter_value(style: &Ref<StyleBase>, setter: &Rc<Setter>, value: MarkupValue) {
    Setter::__markup_set_Value(setter, setter_value(setter, value));
    StyleBase::__markup_Add_0(style, setter.clone() as Rc<dyn SetterBase>);
}

/// [`new_setter`] of a setter that is on the parent stack of `context`
/// while its members are set: pushed after it is created, before `Property`
/// is set.
#[inline(never)]
pub fn new_setter_with_parent(context: &Rc<XamlIlContext>, property: &'static FerroProperty) -> Rc<Setter> {
    let setter = Setter::__markup_new_0();
    context.push_parent(to_value(setter.clone()));
    Setter::__markup_set_Property(&setter, Some(property));
    setter
}

/// [`add_setter_value`] of a setter on the parent stack of `context`:
/// popped after `Value` is set, before it is added to `style`.
#[inline(never)]
pub fn add_setter_value_with_parent(context: &Rc<XamlIlContext>, style: &Ref<StyleBase>, setter: &Rc<Setter>, value: MarkupValue) {
    Setter::__markup_set_Value(setter, setter_value(setter, value));
    context.pop_parent();
    StyleBase::__markup_Add_0(style, setter.clone() as Rc<dyn SetterBase>);
}

/// A setter on the parent stack of `context` whose value is `{DynamicResource key}`
/// (`<Setter Property=".." Value="{DynamicResource key}"/>` in a style or a control theme):
/// [`new_setter_with_parent`], the extension created with the key
/// (`DynamicResourceExtension::__markup_new_1`), `ProvideValue` with `Setter.Value` as the
/// provide-value target property ([`provide_value`], [`setter_value_property`]), then
/// [`add_setter_value_with_parent`] with the provided value as an object: the calls the
/// statements of generated code make, in the same order.
#[inline(never)]
pub fn add_dynamic_resource_setter_with_parent(
    context: &Rc<XamlIlContext>,
    style: &Ref<StyleBase>,
    property: &'static FerroProperty,
    key: &str,
) {
    let setter = new_setter_with_parent(context, property);
    add_setter_value_with_parent(context, style, &setter, to_object(dynamic_resource(context, key)));
}

/// `{DynamicResource key}` as the value of a setter, which is on the parent stack of `context`.
pub(super) fn dynamic_resource(context: &Rc<XamlIlContext>, key: &str) -> Rc<crate::markup_extensions::DynamicResourceExtension> {
    use crate::markup_extensions::DynamicResourceExtension;
    let extension = DynamicResourceExtension::__markup_new_1(string_object(key));
    // A setter gives its value to an element, where the expression looks the resource up from the element for its theme
    // variant: what `ProvideValue` takes from the place (an anchor, a theme variant) is for other targets, so it is not
    // asked for. A development build with hot reload records the extension there, and asks.
    #[cfg(all(feature = "hot-reload", debug_assertions))]
    let extension = provide_value(context, setter_value_property(), &extension, DynamicResourceExtension::__markup_ProvideValue_0);
    #[cfg(not(all(feature = "hot-reload", debug_assertions)))]
    let _ = context;
    extension
}

/// `{DynamicResource key}` as the value of the registered property `property` of `target`:
/// what the statements of generated code do, which create the extension with the key
/// (`DynamicResourceExtension::__markup_new_1`), call `ProvideValue` with the property as the
/// provide-value target property ([`provide_value`], [`property_value`]), and pass the provided
/// binding to the binding setter of the property ([`bind`]) at `line`, `position`. The
/// expression those statements end with is made here without the extension (section 9.38 of
/// `docs/porting/desktop-performance.md`); a development build with hot reload makes the calls
/// of the statements, in the same order.
#[inline(never)]
pub fn bind_dynamic_resource(
    context: &Rc<XamlIlContext>,
    target: &Ref<FerroObject>,
    property: &'static FerroProperty,
    key: &str,
    line: i32,
    position: i32,
) -> Result<(), XamlLoadError> {
    // The extension the statements create provides itself, a binding by its type: the cast of
    // the binding setter cannot fail, and nothing keeps the extension after its expression is
    // made. The expression is made from the place the extension would have read
    // (`bind_dynamic_resource_at`), which is not the target property.
    #[cfg(not(all(feature = "hot-reload", debug_assertions)))]
    {
        let _ = (line, position);
        crate::markup_extensions::bind_dynamic_resource_at(context, target, property, key);
        Ok(())
    }
    #[cfg(all(feature = "hot-reload", debug_assertions))]
    {
        use crate::markup_extensions::DynamicResourceExtension;
        let extension = DynamicResourceExtension::__markup_new_1(string_object(key));
        let provided =
            provide_value(context, property_value(property), &extension, DynamicResourceExtension::__markup_ProvideValue_0);
        bind(target, property, provided, line, position)
    }
}

/// `{DynamicResource key}` as the value of the registered property `property` of an object, at
/// `line`, `position` ([`bind_dynamic_resource`]): a row of a run that
/// [`bind_dynamic_resources`] binds.
#[derive(Clone, Copy)]
pub struct DynamicResourceRow {
    pub property: PropertyFn,
    pub key: &'static str,
    pub line: i32,
    pub position: i32,
}

/// Binds the dynamic resources `rows` on `target`, in order ([`bind_dynamic_resource`] of each,
/// its property read before it is bound); the first failure is the error. A run of
/// `{DynamicResource}` values on one object, which generated code wrote as one call of
/// [`bind_dynamic_resource`] each.
#[inline(never)]
pub fn bind_dynamic_resources(
    context: &Rc<XamlIlContext>,
    target: &Ref<FerroObject>,
    rows: &[DynamicResourceRow],
) -> Result<(), XamlLoadError> {
    for row in rows {
        bind_dynamic_resource(context, target, (row.property)(), row.key, row.line, row.position)?;
    }
    Ok(())
}

/// `{TemplateBinding source}` as the value of the registered property `property` of `target`
/// (in a control template): what the statements of generated code do, which create the binding
/// for the property `source` of the templated parent (`TemplateBinding::__markup_new_1`), call
/// `ProvideValue`, and pass the binding to the binding setter of the property ([`bind`]) at
/// `line`, `position`. The expression those statements end with is made here from a binding
/// that is not shared (section 9.38 of `docs/porting/desktop-performance.md`).
#[inline(never)]
pub fn bind_template_binding(
    target: &Ref<FerroObject>,
    property: &'static FerroProperty,
    source: &'static FerroProperty,
    line: i32,
    position: i32,
) -> Result<(), XamlLoadError> {
    // The binding the statements create provides itself, a binding by its type: the cast of the
    // binding setter cannot fail (so `line`, `position` name no error), and nothing keeps the
    // binding after its expression is made, which copies what it reads from the binding. It is
    // made in place, not shared.
    let _ = (line, position);
    // Nothing asks for the expression: an element of a template that has none follows the templated parent all the same.
    target.bind_to_templated_parent(property, source);
    Ok(())
}

/// Evaluate the source property before the target, as in explicit fresh TemplateBinding construction.
#[inline]
pub fn bind_template_binding_from(
    target: &Ref<FerroObject>, source: &'static FerroProperty, property: &'static FerroProperty, line: i32, position: i32,
) -> Result<(), XamlLoadError> {
    bind_template_binding(target, property, source, line, position)
}

/// The build of deferred content that is `{StaticResource key}` alone (a resource of a
/// dictionary that names another resource): what `ProvideValue` of the extension gives with
/// `service_provider`, which is all its place says, as the build adds no parent and no target; a
/// failure is the error of an invoked member at `line`, `position` ([`invoked`]).
#[inline(never)]
pub fn static_resource_content(
    service_provider: &Rc<dyn IServiceProvider>,
    _document: &DocumentInfo,
    key: &str,
    line: i32,
    position: i32,
) -> Result<MarkupValue, XamlLoadError> {
    super::theme_resources::Place::Provider(service_provider).resource(key, line, position)
}

/// The value of `{StaticResource key}` for the registered property `property` (#568): what the
/// statements of generated code do, which create the extension with the key
/// (`StaticResourceExtension::__markup_new_1`), call `ProvideValue` with the property as the
/// provide-value target property ([`provide_value_invoked`], a failure the error of an invoked
/// member at `line`, `position`) and hold the provided value as the value of a node
/// ([`to_value`]). The caller assigns the value with the setter it chooses.
///
/// The parents are asked as they are, without a box for each ([`StaticResourceExtension::provide_at`]).
#[inline(never)]
pub fn static_resource_value(
    context: &Rc<XamlIlContext>,
    property: &'static FerroProperty,
    key: &str,
    line: i32,
    position: i32,
) -> Result<MarkupValue, XamlLoadError> {
    static_resource(context, TargetProperty::Ferro(property), key, line, position)
}

/// [`static_resource_value`] for a target property of any kind.
#[inline(never)]
pub(super) fn static_resource(
    context: &Rc<XamlIlContext>,
    property: TargetProperty,
    key: &str,
    line: i32,
    position: i32,
) -> Result<MarkupValue, XamlLoadError> {
    let provided = StaticResourceExtension::provide_at(Surroundings::Context(context), ResourceKey::from(key), Some(property));
    Ok(to_value(invoked(provided, line, position)?))
}

/// A deferred resource added to a resource dictionary under a text key: the deferred content
/// of `build` ([`defer`]), then `ResourceDictionary.AddDeferred(key, content)`; a failure of
/// either is the load error at `line`, `position`.
#[inline(never)]
pub fn add_deferred_resource(
    dictionary: &Ref<ResourceDictionary>,
    key: &str,
    result_type: ValueType,
    context: &Rc<XamlIlContext>,
    build: DeferredBuild,
    line: i32,
    position: i32,
) -> Result<(), XamlLoadError> {
    let deferred = defer(result_type, context, build, line, position)?;
    dictionary.add_deferred(new_key(dictionary, key, line, position)?, deferred);
    Ok(())
}

/// The key `key` of a resource that is added to `dictionary` next. A dictionary that has it already is the error of the
/// `Add` of a resource dictionary, which is invoked at `line`, `position`.
pub(super) fn new_key(
    dictionary: &Ref<ResourceDictionary>,
    key: &str,
    line: i32,
    position: i32,
) -> Result<ResourceKey, XamlLoadError> {
    let key = ResourceKey::from(key);
    match dictionary.contains_key(&key) {
        true => Err(invocation_error(&format_args!("An item with the same key has already been added. Key: {key}"), line, position)),
        false => Ok(key),
    }
}

/// `target.SetValue(property, FerroProperty.UnsetValue, BindingPriority.LocalValue)`:
/// what the unset-value setter of a registered property does.
pub fn unset_value(target: &Ref<FerroObject>, property: &'static FerroProperty) {
    let _ = target.set_value_untyped(property, &UnsetValueType, BindingPriority::LocalValue);
}

/// The full name of the run-time type of a value, as the error of a property
/// assignment names it: the class of an object, else the markup type of the
/// value, else the Rust type.
fn runtime_type_name(value: &BoxedValue) -> String {
    if let Some(object) = ValueTypes::as_object(&**value) {
        return object.get_type().full_name();
    }
    // `ValueTypes::type_full_name` resolves primitives (`System.Int32`), object classes,
    // registered `MarkupType` handles (when reflection is linked), and Rust type names.
    ValueTypes::type_full_name(ValueType::of_value(&**value))
}

/// `castclass` of a value of type `object` to the reference type with the
/// handle `target` (named `target_name`): the conversion the run-time loader
/// applies where a value of type `object` is expected as another reference
/// type. Null passes; an instance of the type is held in the handle of its
/// run-time class; anything else is the loader's error.
pub fn cast_checked(
    value: MarkupValue,
    target: ValueType,
    target_name: &str,
    line: i32,
    position: i32,
) -> Result<MarkupValue, XamlLoadError> {
    let Some(boxed) = &value else { return Ok(None) };
    if is_instance(&value, target) {
        return Ok(Some(normalize_object(boxed.clone())));
    }
    Err(at(
        "InvalidCastException",
        format!("Unable to cast object of type '{}' to type '{target_name}'.", runtime_type_name(boxed)),
        line,
        position,
    ))
}

/// The error of a property assignment whose setter is chosen at run time
/// when no setter takes the value: `value` null (no setter allows null) or
/// of a type none of them takes.
pub fn no_setter(property: &str, value: &MarkupValue, line: i32, position: i32) -> XamlLoadError {
    match value {
        None => at("NullReferenceException", format!("No setter of property {property} accepts null"), line, position),
        Some(value) => at(
            "InvalidCastException",
            format!("No setter of property {property} accepts a value of type '{}'", runtime_type_name(value)),
            line,
            position,
        ),
    }
}

/// The definition of a registered property as the property itself (the
/// value of the static field that holds it).
pub fn property(property: &'static FerroProperty) -> &'static FerroProperty {
    property
}

/// The property that stands for the style class `class_name` (`Classes.name`
/// in a setter): `StyledElementExtensions.GetClassProperty(className)`.
pub fn class_property(class_name: &str) -> &'static FerroProperty {
    StyledElement::get_class_property(class_name)
}

/// A registered property as a value (the descriptor of the provide-value
/// target property): its definition, as the run-time loader boxes it.
pub fn property_value(property: &'static FerroProperty) -> MarkupValue {
    boxed(property)
}

/// The metadata of a class of the object model.
///
/// # Panics
/// Panics if the class has none: the emitter names only classes whose
/// metadata it found.
pub fn class_markup(class: &'static TypeInfo) -> &'static MarkupType {
    MarkupType::find_by_type_info(class).unwrap_or_else(|| panic!("{} has no metadata", class.full_name()))
}

/// The description of the plain (declared) property `name` of the markup
/// type `markup` (`XamlIlClrPropertyInfoEmitter`): what the provide-value
/// target property of a markup extension is for a property that is not a
/// registered one. Its accessors invoke the accessors of the declaration as
/// the run-time loader invokes them (an object passed untyped in the
/// framework's untyped form, an object returned in the handle of its
/// run-time class, a failure named by the accessor); `property_type` is the
/// handle of the type of the property; a getter of a `System.Boolean`
/// property (`cached_boxed_boolean`) returns the shared boxes.
///
/// There is one description per declared property and thread, created
/// when it is first asked for, as upstream's compiler keeps one per property
/// in a static field of the generated helper type of the assembly
/// (`XamlIlClrPropertyInfoEmitter`, `<Type>.<Name>!Field`); `property_type`
/// and `cached_boxed_boolean` follow from the declaration.
///
/// # Panics
/// Panics if `markup` declares no such property: the emitter writes the
/// call only for a declared property.
pub fn clr_property_info(
    markup: &'static MarkupType,
    name: &'static str,
    is_static: bool,
    property_type: ValueType,
    cached_boxed_boolean: bool,
) -> Rc<dyn IPropertyInfo> {
    cached_clr_property_info(markup, None, name, is_static, property_type, cached_boxed_boolean)
}

/// The description of `Setter.Value` ([`clr_property_info`]) as a value:
/// the provide-value target property of a markup extension that gives a
/// setter its value.
///
/// It is made from the declared member alone (`Setter::__value_markup_property`), with the
/// accessors and the name of the owner [`clr_property_info`] gives it: naming the whole
/// declaration of the setter here kept every member of it, and what they reach, in every
/// application with a theme (#612).
#[inline(never)]
pub fn setter_value_property() -> MarkupValue {
    Some(setter_value_target().into_value())
}

/// [`setter_value_property`] as the target property.
#[inline(never)]
pub(super) fn setter_value_target() -> TargetProperty {
    ferroui_base::ferro_thread_local! {
        static INFO: Rc<dyn IPropertyInfo> = new_clr_property_info(
            "FerroUI.Styling.Setter".to_string(),
            Setter::__value_markup_property(),
            "Value",
            false,
            ValueType::object(),
            false,
        );
    }
    TargetProperty::Info(INFO.with(Rc::clone))
}

/// The target property of a markup extension nested in a binding, made from the declared member
/// alone as [`setter_value_property`] is: the themes name these members only for this, and
/// naming the whole declaration kept every member of the binding in every application with a
/// theme (#603). The type is the first handle of the type of the property, what
/// [`markup_handle`] gives, without naming the declaration of that type either.
macro_rules! binding_target_properties {
    ($($function:ident => $owner:literal, $member:expr, $name:literal, $handle:ty;)*) => {$(
        #[inline(never)]
        pub fn $function() -> MarkupValue {
            ferroui_base::ferro_thread_local! {
                static INFO: Rc<dyn IPropertyInfo> = new_clr_property_info(
                    $owner.to_string(),
                    $member,
                    $name,
                    false,
                    ValueType::of::<$handle>(),
                    false,
                );
            }
            boxed(INFO.with(Rc::clone))
        }
    )*};
}

binding_target_properties! {
    template_binding_converter_property => "FerroUI.Data.TemplateBinding",
        ferroui_base::data::TemplateBinding::__converter_markup_property(), "Converter",
        Rc<dyn ferroui_base::data::converters::IValueConverter>;
    compiled_binding_converter_property => "FerroUI.Data.CompiledBinding",
        ferroui_base::data::CompiledBinding::__converter_markup_property(), "Converter",
        Rc<dyn ferroui_base::data::converters::IValueConverter>;
    multi_binding_bindings_property => "FerroUI.Data.MultiBinding",
        ferroui_base::data::MultiBinding::__bindings_markup_property(), "Bindings",
        ferroui_base::collections::FerroList<Rc<dyn ferroui_base::data::BindingBase>>;
    multi_binding_converter_property => "FerroUI.Data.MultiBinding",
        ferroui_base::data::MultiBinding::__converter_markup_property(), "Converter",
        Rc<dyn ferroui_base::data::converters::IMultiValueConverter>;
    reflection_binding_relative_source_property => "FerroUI.Data.ReflectionBinding",
        ferroui_base::data::ReflectionBinding::__relative_source_markup_property(), "RelativeSource",
        Rc<ferroui_base::data::RelativeSource>;
}

/// The Rust type the declaration of the plain property `name` of `markup` states for its
/// value: the handle of the type of the property, for a type generated code cannot name
/// (a Rust type no metadata declares, a nullable form or a stream of the runtime library).
/// The emitter writes the call only where the run-time loader passes this type as the type
/// of the property.
///
/// # Panics
/// Panics if `markup` declares no such property: the emitter writes the call only for a
/// declared property.
pub fn declared_property_type(markup: &'static MarkupType, name: &str, is_static: bool) -> ValueType {
    let declared = match is_static {
        true => markup.static_properties.iter().find(|property| property.name == name),
        false => markup.find_property(name),
    };
    let declared = declared.unwrap_or_else(|| panic!("{} declares no property {name}", markup.full_name()));
    (declared.type_)()
}

/// The declared property `name` of `markup` at `index` of its list (the static properties when
/// `is_static`), which the emitter resolved at compile time (#603); found by its name when the
/// list at run time has another property there, so a declaration that changed since the
/// compilation is still found.
///
/// # Panics
/// Panics if `markup` declares no such property.
fn declared_property(
    markup: &'static MarkupType,
    index: Option<usize>,
    name: &str,
    is_static: bool,
) -> &'static MarkupProperty {
    let list = match is_static {
        true => markup.static_properties,
        false => markup.properties,
    };
    let at_index = index.and_then(|index| list.get(index)).filter(|property| property.name == name);
    at_index
        .or_else(|| list.iter().find(|property| property.name == name))
        .unwrap_or_else(|| panic!("{} declares no property {name}", markup.full_name()))
}

/// [`clr_property_info`] of the declared property at `index` of the declaration of `markup`,
/// which the emitter resolved at compile time (#603, the option
/// `rust_emitter::set_compile_time_declared_properties`): no search of the declaration by name at
/// run time. The description is the one [`clr_property_info`] gives for `name`.
pub fn declared_clr_property_info(
    markup: &'static MarkupType,
    index: usize,
    name: &'static str,
    is_static: bool,
    property_type: ValueType,
    cached_boxed_boolean: bool,
) -> Rc<dyn IPropertyInfo> {
    cached_clr_property_info(markup, Some(index), name, is_static, property_type, cached_boxed_boolean)
}

/// The description of a declared property, one per property and thread ([`clr_property_info`]).
fn cached_clr_property_info(
    markup: &'static MarkupType,
    index: Option<usize>,
    name: &'static str,
    is_static: bool,
    property_type: ValueType,
    cached_boxed_boolean: bool,
) -> Rc<dyn IPropertyInfo> {
    ferroui_base::ferro_thread_local! {
        static INFOS: RefCell<HashMap<(usize, &'static str, bool), Rc<dyn IPropertyInfo>>> = RefCell::new(HashMap::new());
    }
    let key = (markup as *const MarkupType as usize, name, is_static);
    if let Some(info) = INFOS.with(|infos| infos.borrow().get(&key).cloned()) {
        return info;
    }
    let declared = declared_property(markup, index, name, is_static);
    let info = new_clr_property_info(markup.full_name(), declared, name, is_static, property_type, cached_boxed_boolean);
    INFOS.with(|infos| infos.borrow_mut().insert(key, info.clone()));
    info
}

fn new_clr_property_info(
    owner: String,
    declared: &'static MarkupProperty,
    name: &str,
    is_static: bool,
    property_type: ValueType,
    cached_boxed_boolean: bool,
) -> Rc<dyn IPropertyInfo> {
    let accessors = Rc::new(DeclaredAccessors {
        owner,
        property: declared,
        is_static,
        cached_boxed_boolean,
    });
    let getter: Option<FalliblePropertyGetter> = declared.get.is_some().then(|| {
        let accessors = accessors.clone();
        Rc::new(move |target: &dyn AnyValue| accessors.get(|| owner_handle(target))) as FalliblePropertyGetter
    });
    let setter: Option<PropertySetter> = declared.set.is_some().then(|| {
        let accessors = accessors.clone();
        Rc::new(move |target: &dyn AnyValue, value: Option<&BoxedValue>| accessors.set(|| owner_handle(target), value))
            as PropertySetter
    });
    let boxed_getter: Option<BoxedPropertyGetter> = declared.get.is_some().then(|| {
        let accessors = accessors.clone();
        Rc::new(move |target: &BoxedValue| accessors.get(|| Ok(Some(target.clone())))) as BoxedPropertyGetter
    });
    let boxed_setter: Option<BoxedPropertySetter> = declared.set.is_some().then(|| {
        let accessors = accessors.clone();
        Rc::new(move |target: &BoxedValue, value: Option<&BoxedValue>| accessors.set(|| Ok(Some(target.clone())), value))
            as BoxedPropertySetter
    });
    Rc::new(
        ClrPropertyInfo::new_fallible(name, getter, setter, property_type).with_boxed_accessors(boxed_getter, boxed_setter),
    )
}

/// The element of a compiled binding path for the plain (declared) property
/// `name` of `markup` (`builder.Property(info, accessorFactory[, acceptsNull])`):
/// when the path is typed (`typed`, a path that is this single property), the
/// typed element the declaration of the property generates, if it has one;
/// otherwise the element over [`clr_property_info`] with the accessor
/// factory that follows property change notifications.
#[allow(clippy::too_many_arguments)]
pub fn path_property(
    builder: &CompiledBindingPathBuilder,
    markup: &'static MarkupType,
    name: &'static str,
    is_static: bool,
    property_type: ValueType,
    cached_boxed_boolean: bool,
    accepts_null: bool,
    typed: bool,
) -> CompiledBindingPathBuilder {
    path_property_of(builder, markup, None, name, is_static, property_type, cached_boxed_boolean, accepts_null, typed)
}

/// [`path_property`] of the declared property at `index` of the declaration of `markup`, which the
/// emitter resolved at compile time (#603, the option
/// `rust_emitter::set_compile_time_declared_properties`): no search of the declaration by name at
/// run time. The element is the one [`path_property`] gives for `name`.
#[allow(clippy::too_many_arguments)]
pub fn declared_path_property(
    builder: &CompiledBindingPathBuilder,
    markup: &'static MarkupType,
    index: usize,
    name: &'static str,
    is_static: bool,
    property_type: ValueType,
    cached_boxed_boolean: bool,
    accepts_null: bool,
    typed: bool,
) -> CompiledBindingPathBuilder {
    let cached = cached_boxed_boolean;
    path_property_of(builder, markup, Some(index), name, is_static, property_type, cached, accepts_null, typed)
}

#[allow(clippy::too_many_arguments)]
fn path_property_of(
    builder: &CompiledBindingPathBuilder,
    markup: &'static MarkupType,
    index: Option<usize>,
    name: &'static str,
    is_static: bool,
    property_type: ValueType,
    cached_boxed_boolean: bool,
    accepts_null: bool,
    typed: bool,
) -> CompiledBindingPathBuilder {
    if typed && !is_static {
        if let Some(typed) = declared_property(markup, index, name, is_static).typed_path_element {
            if let Some(builder) = typed(builder, accepts_null) {
                return builder;
            }
        }
    }
    let info = cached_clr_property_info(markup, index, name, is_static, property_type, cached_boxed_boolean);
    let factory: PropertyAccessorFactory = Rc::new(PropertyInfoAccessorFactory::create_inpc_property_accessor);
    match accepts_null {
        true => builder.property_with(info, factory, true),
        false => builder.property(info, factory),
    }
}

/// Raw function-pointer getter shim for [`FnPtrPropertyInfo`].
type RawGetShim = fn(*const (), &MarkupValue, &'static str) -> Result<MarkupValue, BindingError>;
/// Raw function-pointer setter shim for [`FnPtrPropertyInfo`].
type RawSetShim = fn(*const (), &MarkupValue, MarkupValue, &'static str) -> Result<(), BindingError>;

#[cold]
#[optimize(size)]
#[inline(never)]
fn typed_owner_error(name: &str, expected: &str, owner: &MarkupValue) -> BindingError {
    BindingError::message(format!(
        "{name}: the owner is not a {expected} ({})",
        owner.as_ref().map_or("null", |owner| owner.type_name())
    ))
}

#[cold]
#[optimize(size)]
#[inline(never)]
fn typed_value_error(name: &str, expected: &str) -> BindingError {
    BindingError::message(format!("{name}: the value is not a {expected}"))
}

#[cold]
#[optimize(size)]
#[inline(never)]
fn fn_ptr_no_setter(name: &str) -> BindingError {
    BindingError::message(format!("Property {name} doesn't have a setter"))
}

/// Non-generic [`IPropertyInfo`] backed directly by raw function pointers instead of
/// per-`(This, V)` boxed `Rc<dyn Fn>` closures.
struct FnPtrPropertyInfo {
    name: &'static str,
    property_type: ValueType,
    cached_boxed_boolean: bool,
    raw_get: *const (),
    get_shim: RawGetShim,
    raw_set: Option<(*const (), RawSetShim)>,
}

impl FnPtrPropertyInfo {
    fn read_owner(&self, owner: MarkupValue) -> Result<Option<BoxedValue>, BindingError> {
        let value = (self.get_shim)(self.raw_get, &owner, self.name)?.map(normalize_object);
        if self.cached_boxed_boolean {
            if let Some(value) = value.as_ref().and_then(|value| value.downcast_ref::<bool>()) {
                return Ok(Some(ferroui_base::utilities::BooleanBoxes::box_(*value)));
            }
        }
        Ok(value)
    }

    fn write_owner(&self, owner: MarkupValue, value: Option<&BoxedValue>) -> Result<(), BindingError> {
        let Some((raw_set, set_shim)) = self.raw_set else {
            return Err(fn_ptr_no_setter(self.name));
        };
        let value = match value {
            Some(value) if self.property_type.is_object() => object_assignment_value(Some(value.clone())),
            other => other.cloned(),
        };
        set_shim(raw_set, &owner, value, self.name)
    }
}

impl IPropertyInfo for FnPtrPropertyInfo {
    fn name(&self) -> &str {
        self.name
    }

    fn get(&self, target: &dyn AnyValue) -> Option<BoxedValue> {
        self.try_get(target).ok().flatten()
    }

    fn try_get(&self, target: &dyn AnyValue) -> Result<Option<BoxedValue>, BindingError> {
        self.read_owner(owner_handle(target)?)
    }

    fn set(&self, target: &dyn AnyValue, value: Option<&BoxedValue>) -> Result<(), BindingError> {
        self.write_owner(owner_handle(target)?, value)
    }

    fn get_boxed(&self, target: &BoxedValue) -> Option<BoxedValue> {
        self.try_get_boxed(target).ok().flatten()
    }

    fn try_get_boxed(&self, target: &BoxedValue) -> Result<Option<BoxedValue>, BindingError> {
        self.read_owner(Some(target.clone()))
    }

    fn set_boxed(&self, target: &BoxedValue, value: Option<&BoxedValue>) -> Result<(), BindingError> {
        self.write_owner(Some(target.clone()), value)
    }

    fn can_set(&self) -> bool {
        self.raw_set.is_some()
    }

    fn can_get(&self) -> bool {
        true
    }

    fn property_type(&self) -> ValueType {
        self.property_type
    }
}

#[inline(never)]
fn raw_get_shim<This: Clone + 'static, V: Clone + PartialEq + 'static>(
    raw_fn: *const (),
    owner: &MarkupValue,
    name: &'static str,
) -> Result<MarkupValue, BindingError> {
    // SAFETY: `raw_fn` was cast from `fn(&This) -> V` in `typed_path_property::<This, V>`.
    let get: fn(&This) -> V = unsafe { std::mem::transmute(raw_fn) };
    if let Some(this) = owner.as_ref().and_then(|owner| owner.downcast_ref::<This>()) {
        return Ok(into_markup_value(get(this)));
    }
    let this = typed_owner::<This>(owner, name)?;
    Ok(into_markup_value(get(&this)))
}

#[inline(never)]
fn raw_set_shim<This: Clone + 'static, V: Clone + PartialEq + 'static>(
    raw_fn: *const (),
    owner: &MarkupValue,
    value: MarkupValue,
    name: &'static str,
) -> Result<(), BindingError> {
    // SAFETY: `raw_fn` was cast from `fn(&This, V)` in `typed_path_property::<This, V>`.
    let set: fn(&This, V) = unsafe { std::mem::transmute(raw_fn) };
    let this = typed_owner::<This>(owner, name)?;
    let value = from_markup_value::<V>(&value).ok_or_else(|| typed_value_error(name, ferroui_base::type_names::type_name::<V>()))?;
    set(&this, value);
    Ok(())
}

/// The element of a compiled binding path for the plain (declared) instance property `name`
/// through the typed functions its declaration generated (#1492): `get` is
/// `__markup_get_<Name>`, `set` is `__markup_set_<Name>` when the property has an infallible
/// setter. The element is the untyped one [`path_property`] gives, but generated code names
/// neither the metadata of the declaring type nor the property by name, so nothing searches
/// the declaration at run time and the untyped accessors of the declaration are not needed.
/// `property_type` is the type [`path_property`] is given (`None`: the Rust type of the
/// property, `V`). The description is made once per getter and thread.
#[allow(clippy::too_many_arguments)]
pub fn typed_path_property<This: Clone + 'static, V: Clone + PartialEq + 'static>(
    builder: &CompiledBindingPathBuilder,
    name: &'static str,
    property_type: Option<ValueType>,
    cached_boxed_boolean: bool,
    accepts_null: bool,
    get: fn(&This) -> V,
    set: Option<fn(&This, V)>,
) -> CompiledBindingPathBuilder {
    let property_type = property_type.unwrap_or_else(ValueType::of::<V>);
    let raw_get = get as *const ();
    let raw_set = set.map(|s| (s as *const (), raw_set_shim::<This, V> as RawSetShim));
    // The type of the owner is part of the key: two getters of the same code can share an address.
    let key = (raw_get as usize, TypeId::of::<This>(), name);
    typed_path_property_of(
        builder,
        key,
        name,
        property_type,
        cached_boxed_boolean,
        accepts_null,
        raw_get,
        raw_get_shim::<This, V>,
        raw_set,
    )
}

/// The parts of the typed element of a plain property whose path is this single property
/// (`typed` of [`path_property`]), from the typed functions of its declaration (#1492): the
/// probe that selects the typed form as the declaration's own hook does
/// ([`typed_path`](ferroui_base::metadata::typed_path)), and the accessors it takes. Generated
/// code calls the hook on the probe and uses [`typed_path_property`] when it gives nothing.
#[allow(clippy::type_complexity)]
pub fn typed_path_parts<This: 'static, V: 'static>(
    get: fn(&This) -> V,
    set: Option<fn(&This, V)>,
) -> (
    TypedPathProbe<This, V>,
    Option<TypedPathGetter<This, V>>,
    Option<TypedPathSetter<This, V>>,
) {
    let getter: TypedPathGetter<This, V> = Rc::new(move |this: &This| Ok(get(this)));
    let setter = set.map(|set| Rc::new(move |this: &This, value: V| set(this, value)) as TypedPathSetter<This, V>);
    (TypedPathProbe::new(), Some(getter), setter)
}

/// The owner of a typed accessor as the type its function takes, with the conversions an
/// invoker of the declaration applies to it.
#[inline(never)]
fn typed_owner<This: Clone + 'static>(owner: &MarkupValue, name: &str) -> Result<This, BindingError> {
    from_markup_value::<This>(owner).ok_or_else(|| typed_owner_error(name, ferroui_base::type_names::type_name::<This>(), owner))
}

/// The part of [`typed_path_property`] that does not depend on the types: the description,
/// cached per getter (`key`: its address, the type of the owner and the name) and thread, and the
/// element over it.
#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn typed_path_property_of(
    builder: &CompiledBindingPathBuilder,
    key: (usize, TypeId, &'static str),
    name: &'static str,
    property_type: ValueType,
    cached_boxed_boolean: bool,
    accepts_null: bool,
    raw_get: *const (),
    get_shim: RawGetShim,
    raw_set: Option<(*const (), RawSetShim)>,
) -> CompiledBindingPathBuilder {
    ferroui_base::ferro_thread_local! {
        static INFOS: RefCell<HashMap<(usize, TypeId, &'static str), Rc<dyn IPropertyInfo>>> = RefCell::new(HashMap::new());
    }
    let info = match INFOS.with(|infos| infos.borrow().get(&key).cloned()) {
        Some(info) => info,
        None => {
            let info: Rc<dyn IPropertyInfo> = Rc::new(FnPtrPropertyInfo {
                name,
                property_type,
                cached_boxed_boolean,
                raw_get,
                get_shim,
                raw_set,
            });
            INFOS.with(|infos| infos.borrow_mut().insert(key, info.clone()));
            info
        }
    };
    let factory: PropertyAccessorFactory = Rc::new(PropertyInfoAccessorFactory::create_inpc_property_accessor);
    match accepts_null {
        true => builder.property_with(info, factory, true),
        false => builder.property(info, factory),
    }
}

/// The element of a compiled binding path for the indexer with one 32-bit integer
/// argument that `markup` declares, at `index`
/// (`builder.Property(indexer info, accessorFactory)`): the description of the indexer over
/// its declared accessors, named as the indexer of a type is, and the accessor factory
/// the run-time loader takes, which detects collection notifications on the actual
/// owner even when its declared type is a read-only interface.
///
/// # Panics
/// Panics if `markup` declares no such indexer: the emitter writes the call only for a
/// declared indexer.
pub fn path_indexer(
    builder: &CompiledBindingPathBuilder,
    markup: &'static MarkupType,
    index: i32,
    _notifying: bool,
) -> CompiledBindingPathBuilder {
    let declared = markup
        .indexers
        .iter()
        .find(|indexer| matches!(indexer.parameters, [parameter] if parameter().is::<i32>()))
        .unwrap_or_else(|| panic!("{} declares no indexer with one 32-bit integer argument", markup.full_name()));
    let info = declared_indexer_info(markup, declared, Rc::new(move || into_markup_value(index)));
    let factory: PropertyAccessorFactory = Rc::new(move |target, property| {
        PropertyInfoAccessorFactory::create_indexer_property_accessor(target, property, index)
    });
    builder.property(info, factory)
}

/// The element of a compiled binding path for the indexer with one text argument that
/// `markup` declares, at `key` (`Map['key']` of `{x:Bind}`): as [`path_indexer`], with the
/// accessor factory that follows the property change notifications of the owner, as the
/// run-time loader takes it for an indexer whose argument is not an integer.
///
/// # Panics
/// Panics if `markup` declares no such indexer: the emitter writes the call only for a
/// declared indexer.
pub fn path_key_indexer(
    builder: &CompiledBindingPathBuilder,
    markup: &'static MarkupType,
    key: &'static str,
) -> CompiledBindingPathBuilder {
    let declared = markup
        .indexers
        .iter()
        .find(|indexer| {
            matches!(indexer.parameters, [parameter] if parameter().is::<String>() || parameter().is::<Option<String>>())
        })
        .unwrap_or_else(|| panic!("{} declares no indexer with one text argument", markup.full_name()));
    let info = declared_indexer_info(markup, declared, Rc::new(move || into_markup_value(key.to_string())));
    builder.property(info, Rc::new(PropertyInfoAccessorFactory::create_inpc_property_accessor))
}

/// The description of a declared indexer applied to the argument `argument` gives: its
/// accessors invoked with the owner, the argument and, for the setter, the value, with a
/// failure named by the accessor.
fn declared_indexer_info(
    markup: &'static MarkupType,
    declared: &'static ferroui_base::metadata::MarkupIndexer,
    argument: Rc<dyn Fn() -> MarkupValue>,
) -> Rc<dyn IPropertyInfo> {
    let owner = markup.full_name();
    let invoke = move |accessor: &str, invoke: MarkupInvoke, arguments: &[MarkupValue]| -> Result<MarkupValue, BindingError> {
        let result = invoke(arguments).map_err(|error| {
            let error = match error {
                MarkupInvokeError::Failed(message) => MarkupInvokeError::Failed(format!("{owner}.{accessor}_Item: {message}")),
                other => other,
            };
            BindingError::message(error.to_string())
        })?;
        Ok(result.map(normalize_object))
    };
    let invoke = Rc::new(invoke);
    let getter: Option<FalliblePropertyGetter> = declared.get.map(|get| {
        let (invoke, argument) = (invoke.clone(), argument.clone());
        Rc::new(move |target: &dyn AnyValue| invoke("get", get, &[owner_handle(target)?, argument()])) as FalliblePropertyGetter
    });
    let setter: Option<PropertySetter> = declared.set.map(|set| {
        let (invoke, argument) = (invoke.clone(), argument.clone());
        Rc::new(move |target: &dyn AnyValue, value: Option<&BoxedValue>| {
            invoke("set", set, &[owner_handle(target)?, argument(), value.cloned()]).map(|_| ())
        }) as PropertySetter
    });
    let boxed_getter: Option<BoxedPropertyGetter> = declared.get.map(|get| {
        let (invoke, argument) = (invoke.clone(), argument.clone());
        Rc::new(move |target: &BoxedValue| invoke("get", get, &[Some(target.clone()), argument()])) as BoxedPropertyGetter
    });
    let boxed_setter: Option<BoxedPropertySetter> = declared.set.map(|set| {
        let (invoke, argument) = (invoke.clone(), argument.clone());
        Rc::new(move |target: &BoxedValue, value: Option<&BoxedValue>| {
            invoke("set", set, &[Some(target.clone()), argument(), value.cloned()]).map(|_| ())
        }) as BoxedPropertySetter
    });
    Rc::new(
        ClrPropertyInfo::new_fallible(ferroui_base::data::core::INDEXER_NAME, getter, setter, (declared.type_)())
            .with_boxed_accessors(boxed_getter, boxed_setter),
    )
}

/// The name scope of an element name in a binding path: the name scope field
/// of the context; none is the loader's error.
pub fn path_name_scope(scope: Option<&Rc<dyn INameScope>>, line: i32, position: i32) -> Result<NameScopeRef, XamlLoadError> {
    scope
        .cloned()
        .map(NameScopeRef)
        .ok_or_else(|| at("ArgumentNullException", "Value cannot be null. (Parameter 'nameScope')", line, position))
}

/// The accessors of a declared property, invoked as the run-time loader
/// invokes the accessor methods it projects from the declaration.
struct DeclaredAccessors {
    owner: String,
    property: &'static MarkupProperty,
    is_static: bool,
    cached_boxed_boolean: bool,
}

impl DeclaredAccessors {
    fn invoke(
        &self,
        accessor: &str,
        invoke: MarkupInvoke,
        owner: impl FnOnce() -> Result<MarkupValue, BindingError>,
        value: Option<Option<&BoxedValue>>,
    ) -> Result<MarkupValue, BindingError> {
        let mut arguments = Vec::with_capacity(2);
        if !self.is_static {
            arguments.push(owner()?);
        }
        if let Some(value) = value {
            // An object passed to a property of type `object` is handed over in the untyped form.
            let value = match value {
                Some(value) if (self.property.type_)().is_object() => object_assignment_value(Some(value.clone())),
                other => other.cloned(),
            };
            arguments.push(value);
        }
        let result = invoke(&arguments).map_err(|error| {
            let error = match error {
                MarkupInvokeError::Failed(message) => {
                    MarkupInvokeError::Failed(format!("{}.{accessor}_{}: {message}", self.owner, self.property.name))
                }
                other => other,
            };
            BindingError::message(error.to_string())
        })?;
        Ok(result.map(normalize_object))
    }

    fn get(&self, owner: impl FnOnce() -> Result<MarkupValue, BindingError>) -> Result<Option<BoxedValue>, BindingError> {
        let get = self
            .property
            .get
            .ok_or_else(|| BindingError::message(format!("Property {} doesn't have a getter", self.property.name)))?;
        let value = self.invoke("get", get, owner, None)?;
        if self.cached_boxed_boolean {
            if let Some(value) = value.as_ref().and_then(|value| value.downcast_ref::<bool>()) {
                return Ok(Some(ferroui_base::utilities::BooleanBoxes::box_(*value)));
            }
        }
        Ok(value)
    }

    fn set(&self, owner: impl FnOnce() -> Result<MarkupValue, BindingError>, value: Option<&BoxedValue>) -> Result<(), BindingError> {
        let set = self
            .property
            .set
            .ok_or_else(|| BindingError::message(format!("Property {} doesn't have a setter", self.property.name)))?;
        self.invoke("set", set, owner, Some(value)).map(|_| ())
    }
}

/// The owner of a property in the form invokers take it: an object of the
/// object model in the handle of its run-time class.
fn owner_handle(target: &dyn AnyValue) -> Result<MarkupValue, BindingError> {
    match ValueTypes::as_object(target).and_then(box_object) {
        Some(handle) => Ok(Some(handle)),
        None => Err(BindingError::message(format!(
            "A property of '{}' cannot be read through metadata: the value is not an object of the object model",
            target.type_name()
        ))),
    }
}

/// The context as the service provider handed to user code (markup
/// extensions, constructors that take a service provider).
pub fn service_provider(context: &Rc<XamlIlContext>) -> Rc<dyn IServiceProvider> {
    context.clone()
}

/// The context as the type descriptor context a type converter converts in
/// (`converter.ConvertFrom(context, CultureInfo.InvariantCulture, text)`): the
/// context itself, which states the base URI of the document and the parents
/// of the value, as the context of the run-time loader does.
pub fn type_descriptor_context(context: &Rc<XamlIlContext>) -> Rc<dyn ITypeDescriptorContext> {
    context.clone()
}

/// `ProvideValue` of a markup extension with the context as its service
/// provider, as the run-time loader calls it: the provide-value target
/// property of the context set to `target` (the property the value is
/// provided for), `provide` called with `extension` and the context, then
/// the target property cleared.
///
/// Generic only over the extension and the result; it is instantiated once
/// per `ProvideValue` function, not per call site, and setting and clearing
/// the target property are functions of their own.
#[inline(never)]
pub fn provide_value<E: ?Sized, R>(
    context: &Rc<XamlIlContext>,
    target: MarkupValue,
    extension: &E,
    provide: impl FnOnce(&E, Rc<dyn IServiceProvider>) -> R,
) -> R {
    let provided = provide(extension, target_service_provider(context, target));
    clear_target_property(context);
    provided
}

/// [`provide_value`] of a `ProvideValue` that fails with an error of its
/// own: the error is the load error of a member the run-time loader invokes
/// ([`invoked`]) at `line`, `position`, and the target property stays set,
/// as it does when the run-time loader's call fails.
#[inline(never)]
pub fn provide_value_invoked<E: ?Sized, T, F: Display>(
    context: &Rc<XamlIlContext>,
    target: MarkupValue,
    extension: &E,
    provide: impl FnOnce(&E, Rc<dyn IServiceProvider>) -> Result<T, F>,
    line: i32,
    position: i32,
) -> Result<T, XamlLoadError> {
    let provided = invoked(provide(extension, target_service_provider(context, target)), line, position)?;
    clear_target_property(context);
    Ok(provided)
}

/// Sets the provide-value target property of `context` to `target` and
/// returns the context as the service provider ([`provide_value`]).
#[inline(never)]
fn target_service_provider(context: &Rc<XamlIlContext>, target: MarkupValue) -> Rc<dyn IServiceProvider> {
    context.set_target_property(target);
    service_provider(context)
}

#[inline(never)]
fn clear_target_property(context: &Rc<XamlIlContext>) {
    context.set_target_property(None);
}

/// The XML namespaces of a document as the compiler resolved them: for each
/// prefix (empty for the default namespace) the dotted namespaces and
/// assemblies it maps to (the namespace information the run-time loader
/// computes from the parsed document), each with the types of the namespace
/// that the reflection-binding paths of the document name, as the compiler
/// resolved them ([`XmlNamespaceTypes`]).
pub type XmlNamespaceTable = &'static [(&'static str, &'static [(&'static str, &'static str, XmlNamespaceTypes)])];

/// The definition of the context of the framework language: every service
/// of the context is mapped (the transformer configuration of the language
/// sets every mapping; the emitter checks that the configuration it compiles
/// with describes this definition).
pub const FRAMEWORK_CONTEXT: XamlIlContextDefinition = XamlIlContextDefinition {
    root_object_provider: true,
    parent_stack_provider: true,
    type_descriptor_context: true,
    provide_value_target: true,
    uri_context_provider: true,
    xml_namespace_info_provider: true,
};

/// The namespace information of a compiled document, as a static provider
/// of its contexts.
struct CompiledXmlNamespaceInfo {
    table: XmlNamespaceTable,
}

/// Install the lexical XML namespace table of an emitted node for the duration of its
/// evaluation. The guard restores the previous provider on normal return and early errors.
// Deviation (DEVIATIONS.md, XAML namespace declarations): upstream's runtime table holds the
// declarations of the root element only.
pub fn push_namespace_scope(context: &Rc<XamlIlContext>, namespaces: XmlNamespaceTable) -> super::XamlStaticProviderScope {
    context.push_static_provider(Rc::new(CompiledXmlNamespaceInfo { table: namespaces }))
}

impl IFerroXamlIlXmlNamespaceInfoProvider for CompiledXmlNamespaceInfo {
    fn xml_namespaces(&self) -> XmlNamespaces {
        let mut namespaces = HashMap::with_capacity(self.table.len());
        for (prefix, infos) in self.table {
            namespaces.insert(prefix.to_string(), expand_xml_namespace_entries(infos));
        }
        Rc::new(namespaces)
    }
}

/// The dotted namespaces a registered assembly maps an XML namespace to, in its order. `None`
/// when the assembly is not registered, and then no name can be resolved through it either.
fn registered_namespaces(assembly: &str, xml_namespace: &str) -> Option<Vec<&'static str>> {
    let assembly = MarkupAssembly::find(assembly)?;
    let definitions = assembly.xmlns_definitions.iter();
    Some(definitions.filter(|d| d.xml_namespace == xml_namespace).map(|d| d.namespace).collect())
}

/// The entries of a prefix of a table, as the run-time loader has them for the same document.
///
/// An entry whose first field is an XML namespace (it has a `:`, which a dotted namespace
/// cannot) stands for every namespace its assembly maps that XML namespace to. The entries
/// right after it, of the same assembly, are those with types the compiler resolved. The list
/// is built only when something asks for the namespaces of a document, which a type name
/// resolved at run time does, so building a document pays nothing for it.
#[doc(hidden)]
pub fn expand_xml_namespace_entries(
    entries: &[(&'static str, &'static str, XmlNamespaceTypes)],
) -> Vec<Rc<FerroXamlIlXmlNamespaceInfo>> {
    let is_reference = |clr_namespace: &str| clr_namespace.contains(':');
    let mut expanded = Vec::with_capacity(entries.len());
    let mut index = 0;
    while let Some(&(clr_namespace, assembly, types)) = entries.get(index) {
        index += 1;
        if !is_reference(clr_namespace) {
            expanded.push(FerroXamlIlXmlNamespaceInfo::with_types(clr_namespace, assembly, types));
            continue;
        }
        let first_typed = index;
        while entries.get(index).is_some_and(|entry| entry.1 == assembly && !is_reference(entry.0)) {
            index += 1;
        }
        let typed = &entries[first_typed..index];
        let namespaces = registered_namespaces(assembly, clr_namespace).unwrap_or_default();
        for namespace in &namespaces {
            let types = typed.iter().find(|entry| entry.0 == *namespace).map_or(&[][..], |entry| entry.2);
            expanded.push(FerroXamlIlXmlNamespaceInfo::with_types(namespace, assembly, types));
        }
        // What the compiler resolved is kept where the metadata of the assembly is not there.
        for entry in typed.iter().filter(|entry| !namespaces.contains(&entry.0)) {
            expanded.push(FerroXamlIlXmlNamespaceInfo::with_types(entry.0, assembly, entry.2));
        }
    }
    expanded
}

impl IStaticServiceProvider for CompiledXmlNamespaceInfo {
    fn get_static_service(&self, service_type: TypeId) -> Option<Rc<dyn Any>> {
        service(service_type, || {
            Rc::new(CompiledXmlNamespaceInfo { table: self.table }) as Rc<dyn IFerroXamlIlXmlNamespaceInfoProvider>
        })
    }
}

/// The context factory of a compiled document: the context of the framework
/// language with `parent` as its parent service provider, the document's
/// base URI and namespace information, the name scope field filled from
/// `parent`, and last the inner service provider
/// (`XamlIlRuntimeHelpers.CreateInnerServiceProviderV1`): what the run-time
/// loader's context factory does for a `Populate` or a deferred build.
pub fn create_context(
    parent: Option<Rc<dyn IServiceProvider>>,
    base_uri: Option<&str>,
    namespaces: XmlNamespaceTable,
) -> Rc<XamlIlContext> {
    create_context_at(parent, base_uri.and_then(parse_base_uri), namespaces)
}

/// The base URI of a document as its contexts hold it. The emitter writes
/// the URI of the document, which is absolute; its scheme and authority are
/// read in lower case, as the run-time loader reads the URI of a document.
fn parse_base_uri(uri: &str) -> Option<url::Url> {
    UriRef::parse_absolute(uri).ok()
}

/// The static providers of the contexts of a document: its namespaces. Those of the last document
/// are kept, as a document makes a context for each of its deferred values.
fn namespace_providers(namespaces: XmlNamespaceTable) -> Rc<[Rc<dyn IStaticServiceProvider>]> {
    type Known = Option<(XmlNamespaceTable, Rc<[Rc<dyn IStaticServiceProvider>]>)>;
    ferroui_base::ferro_thread_local! {
        static LAST: std::cell::RefCell<Known> = const { std::cell::RefCell::new(None) };
    }
    LAST.with(|last| {
        if let Some((_, providers)) = last.borrow().as_ref().filter(|(table, _)| std::ptr::eq(*table, namespaces)) {
            return providers.clone();
        }
        let info = Rc::new(CompiledXmlNamespaceInfo { table: namespaces }) as Rc<dyn IStaticServiceProvider>;
        let providers: Rc<[Rc<dyn IStaticServiceProvider>]> = Rc::new([info]);
        *last.borrow_mut() = Some((namespaces, providers.clone()));
        providers
    })
}

/// [`create_context`] with the base URI already parsed.
fn create_context_at(
    parent: Option<Rc<dyn IServiceProvider>>,
    base_uri: Option<url::Url>,
    namespaces: XmlNamespaceTable,
) -> Rc<XamlIlContext> {
    framework_context(parent, base_uri.map(Rc::new), Rc::new(FrameworkContextServices), namespace_providers(namespaces))
}

#[cfg(test)]
ferroui_base::ferro_thread_local! {
    /// How many contexts were created, for tests.
    pub(super) static CONTEXTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many texts were made objects, for tests.
    pub(super) static TEXTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn framework_context(
    parent: Option<Rc<dyn IServiceProvider>>,
    base_uri: Option<Rc<url::Url>>,
    services: Rc<dyn IXamlIlContextServices>,
    providers: Rc<[Rc<dyn IStaticServiceProvider>]>,
) -> Rc<XamlIlContext> {
    #[cfg(test)]
    CONTEXTS.with(|count| count.set(count.get() + 1));
    let context = XamlIlContext::with_shared_base_uri(FRAMEWORK_CONTEXT, services, parent, providers, base_uri);
    context.initialize_name_scope_field();
    context.set_framework_service_provider();
    context
}

/// What every context of a compiled document is created with: the base URI
/// of the document and its XML namespaces as the compiler resolved them.
/// Generated code has one per document.
pub struct DocumentInfo {
    pub base_uri: Option<&'static str>,
    pub namespaces: XmlNamespaceTable,
}

/// What all contexts of a document have.
#[derive(Clone)]
struct DocumentParts {
    base_uri: Option<Rc<url::Url>>,
    services: Rc<dyn IXamlIlContextServices>,
    providers: Rc<[Rc<dyn IStaticServiceProvider>]>,
}

/// Hashes the addresses of a document.
#[derive(Default)]
struct AddressHasher(u64);

impl Hasher for AddressHasher {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 32)
    }

    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|byte| self.write_usize(usize::from(*byte)));
    }

    fn write_usize(&mut self, value: usize) {
        self.0 = (self.0 ^ value as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

ferroui_base::ferro_thread_local! {
    /// The parts of each document a deferred build was made for: a template is built once for every
    /// control it is applied to, and each build has a context of its own. Keyed by where generated
    /// code holds the text of the base URI and the namespaces of the document, which live as long
    /// as the program: one entry for a document, never removed.
    static DOCUMENTS: RefCell<HashMap<(usize, usize), DocumentParts, BuildHasherDefault<AddressHasher>>> = RefCell::default();
}

fn document_parts(document: &DocumentInfo) -> DocumentParts {
    let key = (document.base_uri.map_or(0, |text| text.as_ptr() as usize), document.namespaces.as_ptr() as usize);
    let known = DOCUMENTS.with(|documents| documents.borrow().get(&key).cloned());
    known.unwrap_or_else(|| {
        let info = Rc::new(CompiledXmlNamespaceInfo { table: document.namespaces }) as Rc<dyn IStaticServiceProvider>;
        let parts = DocumentParts {
            base_uri: document.base_uri.and_then(parse_base_uri).map(Rc::new),
            services: Rc::new(FrameworkContextServices),
            providers: Rc::new([info]),
        };
        DOCUMENTS.with(|documents| documents.borrow_mut().insert(key, parts.clone()));
        parts
    })
}

/// The context of a build of deferred content (a template, a deferred
/// resource) of `document` called with `service_provider`:
/// [`create_context`] chained to it, with the root object of
/// `service_provider` as its root object, as the run-time loader's build of
/// deferred content creates it.
pub fn deferred_context(service_provider: &Rc<dyn IServiceProvider>, document: &DocumentInfo) -> Rc<XamlIlContext> {
    let DocumentParts { base_uri, services, providers } = document_parts(document);
    let context = framework_context(Some(service_provider.clone()), base_uri, services, providers);
    if let Some(root) = FrameworkContextServices.get_parent_root_object(service_provider) {
        context.set_root_object(root);
    }
    context
}

/// `XamlIlRuntimeHelpers.DeferredTransformationFactoryV3<T>(builder, context)`:
/// the deferred content of `builder` whose result is of the type with the
/// handle `result_type` (the "any value" type when the language gives no type
/// argument), capturing the resource nodes, the root object and the name
/// scope of `context`. Declarations made while the parent stack, the root object and the
/// services of `context` stay the same share one capture (#1519).
pub fn deferred_content(
    result_type: ValueType,
    context: &Rc<XamlIlContext>,
    builder: DeferredContentBuilder,
    line: i32,
    position: i32,
) -> Result<Rc<DeferredContent>, XamlLoadError> {
    let content = XamlIlRuntimeHelpers::deferred_content_in(result_type, builder, context)
        .map_err(|error| at("InvalidOperationException", error.message(), line, position))?;
    #[cfg(all(feature = "hot-reload", debug_assertions))]
    content.set_declaration(crate::reload_templates::Declaration {
        uri: context.base_uri().map(String::from),
        line, column: position, source: None,
    });
    Ok(content)
}

/// The build function of deferred content as generated code writes it: a
/// function of its own per template or deferred resource, which creates its
/// context ([`deferred_context`]) from the service provider it is called with
/// and builds the content anew on every call.
pub type DeferredBuild = fn(&Rc<dyn IServiceProvider>) -> Result<MarkupValue, XamlLoadError>;

/// [`deferred_content`] of the build function `build`: every piece of
/// deferred content of generated code goes through this one function (a
/// function pointer, not a closure, so nothing is instantiated per template).
pub fn defer(
    result_type: ValueType,
    context: &Rc<XamlIlContext>,
    build: DeferredBuild,
    line: i32,
    position: i32,
) -> Result<Rc<DeferredContent>, XamlLoadError> {
    deferred_content(result_type, context, DeferredContentBuilder::try_new(build), line, position)
}

/// Leaves the elements a document adds to a collection property of `owner` for the first reader of the property
/// ([`IContentOnDemand`], docs/xaml-themes.md 2.7): `build` adds them to the object that [`content_owner`] gives it.
///
/// `resources` are the keys the elements name with `{StaticResource}`, one for each place that names it. They are looked up
/// here, where the content is declared, and `build` gets the values, whatever became of the resources until then. If there is
/// none for one of them, the content is built here and now, so that its error is the error of the document that is loaded.
#[doc(hidden)]
pub fn content_on_demand<T: IContentOnDemand + ObjectType>(
    context: &Rc<XamlIlContext>,
    owner: &Ref<T>,
    resources: &[&'static str],
    build: ContentBuild,
    line: i32,
    position: i32,
) -> Result<(), XamlLoadError> {
    match content_with_resources(context, resources, build, line, position)? {
        (content, true) => ContentOnDemand::leave(&**owner, content as Rc<dyn IDeferredContent>),
        (content, false) => {
            let owner: Rc<dyn IServiceProvider> = Rc::new(ContentOwner(owner.clone().upcast::<FerroObject>()));
            content.try_build_with(Some(&owner))?;
        }
    }
    Ok(())
}

/// The content that `build` builds, and whether all the static resources it names are there.
fn content_with_resources(
    context: &Rc<XamlIlContext>,
    resources: &[&'static str],
    build: ContentBuild,
    line: i32,
    position: i32,
) -> Result<(Rc<DeferredContent>, bool), XamlLoadError> {
    let capture = context.deferred_capture().map_err(|error| at("InvalidOperationException", error.message(), line, position))?;
    let nodes = capture.place();
    let place = Surroundings::Nodes(&nodes);
    let variant = StaticResourceExtension::dictionary_variant(place);
    let find = |key: &&'static str| {
        let value = StaticResourceExtension::find(place, &ResourceKey::from(*key), variant.as_ref())?;
        Some(HeldResource { key, value, given: Cell::new(false) })
    };
    let found: Option<Vec<HeldResource>> = resources.iter().map(find).collect();
    let all = found.is_some();
    let held = HeldResources(found.unwrap_or_default());
    let builder = DeferredContentBuilder::try_new(move |services| {
        held.give_again();
        DeferredParentServiceProvider::set_declared_variant(services, variant.clone());
        build(services, &held)
    });
    Ok((XamlIlRuntimeHelpers::deferred_content_of(ValueType::object(), builder, capture, context), all))
}

/// The function that adds the content of an object, with the static resources the content names.
#[doc(hidden)]
pub type ContentBuild = fn(&Rc<dyn IServiceProvider>, &HeldResources) -> Result<MarkupValue, XamlLoadError>;

/// The static resources that the content of an object names, with the values they had where it is declared.
#[doc(hidden)]
#[derive(Default)]
pub struct HeldResources(Vec<HeldResource>);

/// The value for one of the places that name a resource. A resource that is not shared (`x:Shared="False"`) is made anew for
/// each of them, so each place gets a value of its own.
struct HeldResource {
    key: &'static str,
    value: ResourceValue,
    given: Cell<bool>,
}

impl HeldResources {
    /// The content is built from its beginning, perhaps after a build that failed and whose objects are gone.
    fn give_again(&self) {
        self.0.iter().for_each(|held| held.given.set(false));
    }

    /// What `{StaticResource key}` gives an object of the content that `context` builds: the resource of an object of the content
    /// around it, or else the one of the declaration. `None` if the declaration had none.
    fn get(&self, context: &Rc<XamlIlContext>, key: &str) -> Option<ResourceValue> {
        let held = self.0.iter().find(|held| held.key == key && !held.given.replace(true))?;
        Some(context.resource_of_own_parents(key).unwrap_or_else(|| held.value.clone()))
    }
}

/// [`static_resource_value`] in the content of an object ([`content_on_demand`]).
#[doc(hidden)]
#[inline(never)]
pub fn held_resource_value(
    context: &Rc<XamlIlContext>,
    resources: &HeldResources,
    property: &'static FerroProperty,
    key: &str,
    line: i32,
    position: i32,
) -> Result<MarkupValue, XamlLoadError> {
    match resources.get(context, key) {
        Some(value) => Ok(to_value(ColorToBrushConverter::convert_to(value, Some(ferroui_base::type_names::value_type_of(property))))),
        None => static_resource_value(context, property, key, line, position),
    }
}

/// `{StaticResource}` for the target property `target` in the content of an object ([`content_on_demand`]).
#[doc(hidden)]
pub fn held_resource(
    context: &Rc<XamlIlContext>,
    resources: &HeldResources,
    target: MarkupValue,
    extension: &Rc<StaticResourceExtension>,
    line: i32,
    position: i32,
) -> Result<Option<BoxedValue>, XamlLoadError> {
    let key = extension.resource_key().as_ref().map(resource_key_of);
    match key.as_ref().and_then(ResourceKey::as_str).and_then(|key| resources.get(context, key)) {
        Some(value) => {
            let property = TargetProperty::of(target.as_ref());
            let (target_type, _) = StaticResourceExtension::look_at_target(Surroundings::Context(context).target().as_ref(), property.as_ref());
            Ok(ColorToBrushConverter::convert_to(value, target_type))
        }
        None => provide_value_invoked(context, target, extension, StaticResourceExtension::__markup_ProvideValue_0, line, position),
    }
}

/// The object whose content is built with `service_provider` ([`content_on_demand`]).
#[doc(hidden)]
pub fn content_owner<T: ObjectType>(service_provider: &Rc<dyn IServiceProvider>) -> Ref<T> {
    service_provider
        .get_service_of::<ContentOwner>()
        .and_then(|owner| owner.0.cast::<T>())
        .expect("content that waits is built for the object it was left with")
}

/// The context of `Populate` of a root object of `document`:
/// [`create_context`], with the root object and the intermediate root object
/// set to `root`.
pub fn populate_context(parent: Option<Rc<dyn IServiceProvider>>, document: &DocumentInfo, root: MarkupValue) -> Rc<XamlIlContext> {
    let context = create_context(parent, document.base_uri, document.namespaces);
    context.set_root_object(root.clone());
    context.set_intermediate_root_object(root);
    context
}

// --- the parent stack of a styled element (#568) -------------------------------------------
//
// Generated code writes these for the objects of templates and documents that are styled
// elements: the statements they stand for are the same at every element, so they are one
// function for each class of element instead of a copy of the clone, the box and the call at
// each element.

/// `context.push_parent(rt::to_value(object.clone()))`: `object` on the parent stack of the
/// context, as the value of the node ([`to_value`]).
#[inline]
pub fn push_parent<T: ObjectType>(context: &Rc<XamlIlContext>, object: &Ref<T>) {
    push_object(context, object.upcast_ref::<FerroObject>());
}

/// The box is made when somebody asks for the parent (`XamlIlContext::push_element`).
#[inline(never)]
fn push_object(context: &Rc<XamlIlContext>, object: &Ref<FerroObject>) {
    context.push_element(object.clone());
}

/// `context.set_intermediate_root_object(rt::to_value(object.clone()))`: `object` as the
/// intermediate root of the context (the root of deferred content), as the value of the node
/// ([`to_value`]).
#[inline]
pub fn set_intermediate_root<T: ObjectType>(context: &Rc<XamlIlContext>, object: &Ref<T>) {
    context.set_intermediate_element(object.clone().upcast());
}

/// `rt::invoked(element.try_end_init(), line, position)?`: the end of the initialisation of a
/// styled element, its failure the error of the member at `line`, `position` ([`invoked`]).
#[inline(never)]
pub fn end_init(element: &StyledElement, line: i32, position: i32) -> Result<(), XamlLoadError> {
    invoked(element.try_end_init(), line, position)
}

/// `context.pop_parent(); rt::invoked(element.try_end_init(), line, position)?`: a styled
/// element taken off the parent stack of the context, then the end of its initialisation
/// ([`end_init`]).
#[inline(never)]
pub fn pop_parent_end_init(
    context: &Rc<XamlIlContext>,
    element: &StyledElement,
    line: i32,
    position: i32,
) -> Result<(), XamlLoadError> {
    context.pop_parent();
    invoked(element.try_end_init(), line, position)
}

/// The name of a styled element (`x:Name` or `Name`): `name` set as its `Name`, then `element`
/// registered under it in the name scope of the context ([`register_name_value`] of
/// `Rc::new(element.clone())`, the value in the handle the statements boxed), as the two
/// statements of generated code did. One function for each class of element; `styled` is the
/// element as a styled element.
#[inline(never)]
pub fn name_element<T: ObjectType>(
    scope: Option<&Rc<dyn INameScope>>,
    element: &Ref<T>,
    styled: &StyledElement,
    name: &str,
    line: i32,
    position: i32,
) -> Result<(), XamlLoadError> {
    let _ = element;
    set_element_name(styled, name);
    register_element(scope, name, styled.to_ref().upcast(), line, position)
}

/// [`register_name_value`] of an object, which needs no box.
fn register_element(
    scope: Option<&Rc<dyn INameScope>>,
    name: &str,
    element: Ref<FerroObject>,
    line: i32,
    position: i32,
) -> Result<(), XamlLoadError> {
    let scope = named_scope(scope, line, position)?;
    scope.try_register(name, element).map_err(|error| name_error(error.into(), line, position))
}

fn named_scope(scope: Option<&Rc<dyn INameScope>>, line: i32, position: i32) -> Result<&Rc<dyn INameScope>, XamlLoadError> {
    scope.ok_or_else(|| {
        at("NullReferenceException", "The runtime context has no name scope to register a name in", line, position)
    })
}

#[cold]
#[optimize(size)]
fn name_error(error: NameScopeValueError, line: i32, position: i32) -> XamlLoadError {
    let type_name = match error {
        NameScopeValueError::Completed => "InvalidOperationException",
        NameScopeValueError::DuplicateName(_) => "ArgumentException",
        NameScopeValueError::UnsupportedValue => "NotSupportedException",
        NameScopeValueError::NullValue => "ArgumentNullException",
    };
    at(type_name, error, line, position)
}

/// `{CompiledBinding path}` as the value of the registered property `property` of `target`:
/// binds it to what the extension of the path provides there (`CompiledBindingExtension::provide_value`), as the statements
/// of generated code do which create the extension, have it provide its value and pass that to the binding setter ([`bind`]).
#[inline(never)]
pub fn bind_compiled_binding(
    context: &Rc<XamlIlContext>,
    target: &Ref<FerroObject>,
    property: &'static FerroProperty,
    path: CompiledBindingPath,
    _line: i32,
    _position: i32,
) -> Result<(), XamlLoadError> {
    // The extension would give a binding with the path and the anchor of the place, everything else as it is in a new one.
    // The anchor is for targets that are no visual, and for paths that do not begin with a named element.
    let is_named = path.element(0).is_some_and(|first| first.kind() == CompiledBindingPathElementKind::ElementName);
    let binding = CompiledBinding::new(path);
    if !is_named && !target.is::<Visual>() {
        binding.set_default_anchor(context.default_anchor().map(|anchor| anchor.downgrade()));
    }
    let _ = target.bind_binding(property, &*binding);
    Ok(())
}

/// What a `{CompiledBinding}` provides in `context` that generated code described in `binding`: the extension class derives
/// from the class of the binding and provides a copy of itself with the anchor of the place. Nobody else has this one, so it
/// is not copied.
#[doc(hidden)]
#[inline(never)]
pub fn provided_binding(context: &Rc<XamlIlContext>, binding: &Rc<CompiledBinding>) -> Rc<CompiledBinding> {
    binding.set_default_anchor(context.default_anchor().map(|anchor| anchor.downgrade()));
    binding.clone()
}

/// `element.Name = name`, the setter of the direct property of a styled element.
#[inline(never)]
fn set_element_name(element: &StyledElement, name: &str) {
    element.set_direct_value(StyledElement::name_property(), Some(String::from(name)));
}

/// `context.FerroNameScope.Register(name, element)`: registers `element`
/// under `name` in the name scope of the context. A missing scope, a
/// completed scope and a duplicate name are load errors at the position of
/// the registration.
pub fn register_name(
    scope: Option<&Rc<dyn INameScope>>,
    name: &str,
    element: Ref<FerroObject>,
    line: i32,
    position: i32,
) -> Result<(), XamlLoadError> {
    register_name_value(scope, name, Rc::new(element), line, position)
}

/// Registers any non-null named object in the shared context scope, including
/// plain models which do not derive from FerroObject.
pub fn register_name_value(
    scope: Option<&Rc<dyn INameScope>>,
    name: &str,
    value: BoxedValue,
    line: i32,
    position: i32,
) -> Result<(), XamlLoadError> {
    named_scope(scope, line, position)?.try_register_value(name, value).map_err(|error| name_error(error, line, position))
}

/// The handling of the scope of the root object of a document: when the
/// root is a styled element its name scope becomes `scope`, then the scope
/// is completed. A context without a name scope is a load error at the
/// position of the root object, after the name scope of the root was
/// cleared.
pub fn complete_root_name_scope(
    root: Option<&StyledElement>,
    scope: Option<&Rc<dyn INameScope>>,
    line: i32,
    position: i32,
) -> Result<(), XamlLoadError> {
    if let Some(root) = root {
        NameScope::set_name_scope(root, scope.cloned().map(NameScopeRef));
    }
    let scope =
        scope.ok_or_else(|| at("NullReferenceException", "The runtime context has no name scope to complete", line, position))?;
    scope.complete();
    Ok(())
}

/// The form in which an object of the object model is handed to an UNTYPED
/// target (a property of type `object`: content, a tag, an item, a setter
/// value). The framework's convention for controls held in untyped values
/// is the handle of the control base class (`Ref<Control>`), whatever the
/// class of the control; other objects are held in the handle of their own
/// class. `None` if `value` already is in that form (or is no object).
///
/// The run-time loader converts the arguments of untyped members with it;
/// generated code reaches it through [`to_object`].
pub fn untyped_object_form(value: &BoxedValue) -> Option<BoxedValue> {
    ferroui_base::ferro_thread_local! {
        static CONTROL: std::cell::OnceCell<Option<(&'static TypeInfo, ValueType)>> =
            const { std::cell::OnceCell::new() };
    }
    let object = ValueTypes::as_object(&**value)?;
    let control = CONTROL.with(|control| {
        *control.get_or_init(|| {
            let type_info = TypeInfo::find("FerroUI.Controls", "Control")?;
            Some((type_info, ValueType::new(type_info.handle()?, type_info.name())))
        })
    });
    let (control_type, control_handle) = control?;
    if !control_type.is_assignable_from(object.get_type()) || value.value_type_id() == control_handle.id() {
        return None;
    }
    let root: BoxedValue = Rc::new(object);
    ValueTypes::try_convert_registered(&root, control_handle)
}

/// The value a member typed `object` receives: nullable and object-value
/// transport boxes are unwrapped, null remains null, and a native control
/// keeps its enclosing object identity in the canonical untyped handle.
pub fn object_assignment_value(value: MarkupValue) -> MarkupValue {
    ValueTypes::normalize(value?).map(|value| untyped_object_form(&value).unwrap_or(value))
}

/// `value` as the value of a member of type `object` (`System.Object`):
/// boxed, an object of the object model in its untyped form
/// ([`untyped_object_form`]), then cast to the untyped value, which is what
/// a member typed `object` receives from the run-time loader.
pub fn to_object<T: PartialEq + 'static>(value: T) -> MarkupValue {
    // Only the box depends on `T` (#1000).
    boxed_object(Rc::new(value))
}

/// [`to_object`] of a boxed value.
#[inline(never)]
fn boxed_object(boxed: BoxedValue) -> MarkupValue {
    let boxed = untyped_object_form(&boxed).unwrap_or(boxed);
    ValueTypes::untyped_contents(&boxed)
}

/// The text of markup `value` as the value of a member of type `object`: [`to_object`] of the
/// string, in one function for every text of generated code, so that the creation of the
/// string is not repeated at each call site.
#[inline(never)]
pub fn string_object(value: &str) -> MarkupValue {
    #[cfg(test)]
    TEXTS.with(|count| count.set(count.get() + 1));
    to_object(String::from(value))
}

/// Holds an object in the handle of its run-time class (`Ref<Button>` for a
/// button held as `Ref<Control>`), the form in which the assignability
/// casts of the untyped value conversions accept it for every base class
/// and interface. Other values are returned unchanged.
pub fn normalize_object(value: BoxedValue) -> BoxedValue {
    let Some(object) = ValueTypes::as_object(&*value).or_else(|| object_behind_contract(&value)) else {
        return value;
    };
    let type_info = object.get_type();
    match type_info.handle() {
        Some(handle) if handle != value.value_type_id() => box_object(object).unwrap_or(value),
        _ => value,
    }
}

/// Boxes an object in the handle of its run-time class.
pub fn box_object(object: Ref<FerroObject>) -> Option<BoxedValue> {
    let type_info = object.get_type();
    let handle = type_info.handle()?;
    let root: BoxedValue = Rc::new(object);
    if handle == root.value_type_id() {
        return Some(root);
    }
    ValueTypes::try_convert_registered(&root, ValueType::new(handle, type_info.name()))
}

/// An object in the handle of its class ([`to_value`] of it).
pub(super) fn boxed_element(object: Ref<FerroObject>) -> BoxedValue {
    box_object(object.clone()).unwrap_or_else(|| Rc::new(object))
}

/// `value` as the run-time loader holds the value of a node: boxed, in its
/// untyped form ([`to_untyped`]), an object in the handle of its run-time
/// class.
pub fn to_value<T: PartialEq + 'static>(value: T) -> MarkupValue {
    to_untyped(Rc::new(value))
}

/// The untyped (canonical) form of a value held in a typed box: null or the
/// contents of a nullable, the object itself for a reference type.
// One body: `to_value` of each type has the box alone.
#[inline(never)]
pub fn to_untyped(value: BoxedValue) -> MarkupValue {
    ValueTypes::untyped_contents(&value).map(normalize_object)
}

/// The object of the object model behind a contract handle, for the
/// contracts of the base library that can tell (a property typed with the
/// contract returns its object through the contract handle, and the members
/// of the class of the object must be callable on it, as on the reference
/// of the managed original).
fn object_behind_contract(value: &BoxedValue) -> Option<Ref<FerroObject>> {
    use ferroui_base::controls::{IResourceDictionary, IResourceProvider};
    if let Some(dictionary) = value.downcast_ref::<Rc<dyn IResourceDictionary>>() {
        return dictionary.as_object().map(|object| object.to_ref());
    }
    if let Some(provider) = value.downcast_ref::<Rc<dyn IResourceProvider>>() {
        return provider.as_object().map(|object| object.to_ref());
    }
    None
}

/// The argument `value` as the Rust type `T` a member declares for it, as
/// the run-time loader passes the value of a node to an instance member: the
/// value in its untyped form ([`to_untyped`]), then the conversion of the
/// member's arguments (`MarkupArguments::next`). A value that does not
/// convert (a null instance) is the load error the loader raises for the
/// argument `index` of `member` (`Type.Member`) at `line`, `position`: an
/// `InvalidCastException`.
pub fn argument<T: Clone + 'static, V: PartialEq + 'static>(
    value: V,
    member: &str,
    index: usize,
    line: i32,
    position: i32,
) -> Result<T, XamlLoadError> {
    let value = to_untyped(Rc::new(value));
    from_markup_value::<T>(&value).ok_or_else(|| {
        let error = MarkupInvokeError::Argument {
            index,
            expected: ferroui_base::type_names::type_name::<T>(),
            actual: match &value {
                Some(value) => value.type_name().to_string(),
                None => "null".to_string(),
            },
        };
        at("InvalidCastException", format!("{member}: {error}"), line, position)
    })
}

/// A nullable form (`Option<T>`, `Option<Rc<T>>`) the instance `T` of a member is borrowed
/// from by [`instance`].
pub trait NullableInstance<T> {
    /// The instance, `None` for null.
    fn instance(&self) -> Option<&T>;
}

impl<T> NullableInstance<T> for Option<T> {
    fn instance(&self) -> Option<&T> {
        self.as_ref()
    }
}

impl<T> NullableInstance<T> for Option<Rc<T>> {
    fn instance(&self) -> Option<&T> {
        self.as_deref()
    }
}

/// The instance of an instance member, borrowed from the nullable form `value` holds it in
/// (a nullable collection read from a property), as [`argument`] converts it without a
/// copy: a null instance is the load error the loader raises for the argument 0 of `member`
/// (`Type.Member`) at `line`, `position`, an `InvalidCastException`.
pub fn instance<'a, T: 'static>(
    value: &'a impl NullableInstance<T>,
    member: &str,
    line: i32,
    position: i32,
) -> Result<&'a T, XamlLoadError> {
    value.instance().ok_or_else(|| {
        let error = MarkupInvokeError::Argument { index: 0, expected: ferroui_base::type_names::type_name::<T>(), actual: "null".to_string() };
        at("InvalidCastException", format!("{member}: {error}"), line, position)
    })
}

/// `value` as the value of a member that declares the Rust type `T`, through
/// the assignability casts of the untyped value conversions (a registered
/// cast, a nullable form): the conversion the run-time loader applies to the
/// argument (`to_exact` of the value as the loader holds it,
/// [`into_markup_value`]). The emitter writes it only where no static
/// conversion states the cast and [`ValueTypes::is_assignable`] holds for the
/// two types, which is when the cast succeeds; a value it does not convert is
/// the `InvalidCastException` of the loader at `line`, `position`.
pub fn cast<T: Clone + 'static, V: PartialEq + 'static>(value: V, line: i32, position: i32) -> Result<T, XamlLoadError> {
    // The conversion and its error do not depend on the types beyond the value type of `T`
    // (#1000): one function for every pair, and in each instance the untyped form of the value
    // and the typed read of the result.
    let target = ValueType::of::<T>();
    let value = into_markup_value(value);
    let converted = cast_conversion(&value, target);
    match converted.as_ref().and_then(|converted| converted.downcast_ref::<T>()) {
        Some(value) => Ok(value.clone()),
        None => Err(cast_error(&value, target, line, position)),
    }
}

/// The conversion of [`cast`] and of [`cast_untyped`] to the value type `target`.
#[inline(never)]
fn cast_conversion(value: &MarkupValue, target: ValueType) -> Option<BoxedValue> {
    match value {
        Some(boxed) if boxed.value_type_id() == target.id() => Some(boxed.clone()),
        Some(boxed) => ValueTypes::try_cast(boxed, target),
        None => ValueTypes::try_convert(None, target).flatten(),
    }
}

/// The error of [`cast`] for a value that does not convert to `target`.
#[inline(never)]
fn cast_error(value: &MarkupValue, target: ValueType, line: i32, position: i32) -> XamlLoadError {
    match value.as_ref().and_then(|boxed| ValueTypes::cast_error(boxed, target)) {
        // A value whose cast refuses it (a negative time span for a `Duration`).
        Some(error) => at(TARGET_INVOCATION_EXCEPTION, error, line, position),
        None => at("InvalidCastException", format!("Unable to cast the value to {}.", target.name()), line, position),
    }
}

/// A time span literal of markup as the `Duration` a member declares. The emitter writes
/// it only for a literal it checked is not negative (a negative one is an error of the
/// document, decision O2 of docs/idiomatic-rust-signatures.md), so the conversion does not
/// fail.
pub fn duration(literal: ferroui_base::animation::SignedDuration) -> std::time::Duration {
    std::time::Duration::try_from(literal).unwrap_or_default()
}

/// `value` cast to the type with the handle `target`, then held untyped as the run-time
/// loader holds the value of a node ([`to_untyped`]): [`cast`] for a target that generated
/// code names by its handle, not by a Rust type (the element type of a list of the runtime
/// library, `List<T>`, which the adder of the list states). A value it does not convert is
/// the `InvalidCastException` of the loader at `line`, `position`.
pub fn cast_untyped<V: PartialEq + 'static>(
    value: V,
    target: ValueType,
    line: i32,
    position: i32,
) -> Result<MarkupValue, XamlLoadError> {
    let converted = cast_conversion(&into_markup_value(value), target);
    match converted {
        Some(converted) => Ok(to_untyped(converted)),
        None => Err(at("InvalidCastException", format!("Unable to cast the value to {}.", target.name()), line, position)),
    }
}

/// The list of the runtime library markup creates (`new List<T>()`, `new ArrayList()`), as
/// generated code names it.
pub use super::RuntimeList;

/// A list created in markup as the value of a member that declares the Rust type `T` for
/// a collection (the items source of an items control): the shared list of its items
/// through the cast the crate of `T` registers for it, as the run-time loader passes the
/// list (`RuntimeList::to_declared`). The emitter writes it only where
/// [`ValueTypes::is_assignable`] holds for the list of the items and `T`, which is when
/// the cast succeeds; a list it does not convert is the `InvalidCastException` of the
/// loader at `line`, `position`.
pub fn list_cast<T: Clone + 'static>(list: &RuntimeList, line: i32, position: i32) -> Result<T, XamlLoadError> {
    let target = ValueType::of::<T>();
    let converted = list.to_declared(target);
    match converted.as_ref().and_then(|converted| converted.downcast_ref::<T>()) {
        Some(value) => Ok(value.clone()),
        None => Err(at("InvalidCastException", format!("Unable to cast the value to {}.", target.name()), line, position)),
    }
}

/// The arguments a delegate of a method named in markup is called with, read in order as
/// the Rust types the method declares ([`method_delegate`]).
pub struct DelegateArguments<'a> {
    arguments: &'a [MarkupValue],
    next: usize,
}

impl DelegateArguments<'_> {
    /// The next argument as a `T`, as the run-time loader hands it to the method: an
    /// object passed to an untyped parameter in the untyped form of the framework
    /// ([`untyped_object_form`]), then the conversion of the untyped member call
    /// ([`from_markup_value`]). A value that is not a `T` is the argument error of the
    /// member.
    pub fn next<T: Clone + 'static>(&mut self) -> Result<T, MarkupInvokeError> {
        let index = self.next;
        self.next += 1;
        let given = self.arguments.get(index).unwrap_or(&None);
        let expected = ferroui_base::type_names::type_name::<T>;
        if !ValueType::of::<T>().is_object() {
            return declared_value::<T>(given).ok_or_else(|| Self::error(index, expected(), given));
        }
        let value = given.as_ref().map(|boxed| untyped_object_form(boxed).unwrap_or_else(|| boxed.clone()));
        from_markup_value::<T>(&value).ok_or_else(|| Self::error(index, expected(), &value))
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn error(index: usize, expected: &'static str, value: &MarkupValue) -> MarkupInvokeError {
        MarkupInvokeError::Argument {
            // The instance is the first argument of the member.
            index: index + 1,
            expected,
            actual: match value {
                Some(value) => value.type_name().to_string(),
                None => "null".to_string(),
            },
        }
    }
}

/// `value` as the type `T` that a method declares: read where it is when it is a `T`, as what a control or the framework
/// passes nearly always is, else as [`from_markup_value`] converts it.
#[inline]
fn declared_value<T: Clone + 'static>(value: &MarkupValue) -> Option<T> {
    match value.as_ref().and_then(|boxed| boxed.downcast_ref::<T>()) {
        Some(exact) => Some(exact.clone()),
        None => from_markup_value(value),
    }
}

/// The value a method named in markup returns to the caller of its delegate, as the
/// run-time loader returns the result of a member it invokes: in its untyped form, an
/// object in the handle of its run-time class.
pub fn delegate_result<T: PartialEq + 'static>(value: T) -> MarkupValue {
    into_markup_value(value).map(normalize_object)
}

/// The delegate of a method of the root object of `context` named in markup
/// (`XamlLoadMethodDelegateNode`: `new TDelegate(root, &Method)`), as the run-time loader
/// creates it: `method` calls the typed function of the declared method with the
/// instance and the arguments, which it reads from [`DelegateArguments`] in the types the
/// method declares; `parameters` is the number of them.
///
/// The delegate does not keep the root object alive: the root object owns the element the
/// delegate is attached to, and a strong reference would close a cycle. A delegate whose
/// root object is gone does nothing, as does one that is called with other arguments than
/// the method takes. A failure of the method reaches the dispatcher, as it does from the
/// delegate the run-time loader creates.
///
/// `method` is a plain function: the closure generated code writes captures nothing and coerces to
/// it, so there is one copy of this function and of its delegate per `This`, not one per handler
/// of a document (#998).
pub fn method_delegate<This: Clone + 'static>(
    context: &Rc<XamlIlContext>,
    parameters: usize,
    method: fn(&This, &mut DelegateArguments<'_>) -> Result<MarkupValue, MarkupInvokeError>,
) -> ferroui_base::metadata::MarkupDelegate {
    let instance = context.root_object_field().as_ref().map(ferroui_base::data::core::WeakValue::new);
    ferroui_base::metadata::MarkupDelegate::new(move |arguments| {
        let instance = match &instance {
            Some(instance) => Some(instance.upgrade()?),
            None => None,
        };
        if arguments.len() != parameters {
            return None;
        }
        let this = match instance.as_ref().and_then(|boxed| boxed.downcast_ref::<This>()) {
            Some(this) => this.clone(),
            None => from_markup_value::<This>(&instance.map(normalize_object))?,
        };
        handler_result(method(&this, &mut DelegateArguments { arguments, next: 0 }))
    })
}

/// What a named handler returns; a failure goes to the dispatcher.
fn handler_result(result: Result<MarkupValue, MarkupInvokeError>) -> MarkupValue {
    result.unwrap_or_else(|error| {
        ferroui_base::threading::Dispatcher::current_dispatcher().raise_unhandled_exception(error);
        None
    })
}

/// [`method_delegate`] of a static method: the delegate has no instance.
pub fn static_method_delegate(
    parameters: usize,
    method: impl Fn(&mut DelegateArguments<'_>) -> Result<MarkupValue, MarkupInvokeError> + 'static,
) -> ferroui_base::metadata::MarkupDelegate {
    ferroui_base::metadata::MarkupDelegate::new(move |arguments| {
        if arguments.len() != parameters {
            return None;
        }
        handler_result(method(&mut DelegateArguments { arguments, next: 0 }))
    })
}

/// A method of the owner of a command, as generated code writes it: the typed function of
/// the declared method called with the owner and the arguments it reads from
/// [`DelegateArguments`] in the types the method declares.
type CommandMethod<This> = dyn Fn(&This, &mut DelegateArguments<'_>) -> Result<MarkupValue, MarkupInvokeError>;

/// Calls a method of the owner of a command with the owner and `arguments`, as the
/// run-time loader invokes the method: the owner as the Rust type instance members take
/// (`This`), an owner that is not one is the argument error of the instance.
fn invoke_command_method<This: Clone + 'static>(
    method: &CommandMethod<This>,
    owner: &BoxedValue,
    arguments: &[MarkupValue],
) -> Result<MarkupValue, MarkupInvokeError> {
    let instance = Some(owner.clone());
    let this = from_markup_value::<This>(&instance).ok_or_else(|| MarkupInvokeError::Argument {
        index: 0,
        expected: ferroui_base::type_names::type_name::<This>(),
        actual: owner.type_name().to_string(),
    })?;
    method(&this, &mut DelegateArguments { arguments, next: 0 })
}

/// Raises the failure of the execute trampoline of a method used as a command. The
/// trampoline of the managed original unboxes (value types) or casts (reference types) the
/// command parameter to the parameter type and calls the method; the exception of a failed
/// cast, or the one the method throws, escapes `ICommand.Execute`. The counterpart of an
/// escaping exception is a panic that names it, the panic of the run-time loader.
fn raise_command_failure(
    declaring: &'static MarkupType,
    name: &str,
    parameter_is_value_type: bool,
    parameter: Option<&BoxedValue>,
    error: MarkupInvokeError,
) {
    match error {
        MarkupInvokeError::Argument { expected, actual, .. } => {
            if parameter.is_none() && parameter_is_value_type {
                // `unbox.any` of a null reference.
                ferroui_base::refuse!(State, return, "NullReferenceException: Object reference not set to an instance of an object.");
            }
            ferroui_base::refuse!(State, (), "InvalidCastException: Unable to cast object of type '{actual}' to type '{expected}'.");
        }
        MarkupInvokeError::ArgumentCount { .. } => {
            ferroui_base::refuse!(State, (), "TargetParameterCountException: {}.{name}: {error}", declaring.full_name())
        }
        MarkupInvokeError::Failed(message) => ferroui_base::refuse!(State, (), "{message}"),
    }
}

fn command_element<This: Clone + 'static>(
    builder: &CompiledBindingPathBuilder,
    declaring: &'static MarkupType,
    name: &'static str,
    takes_parameter: bool,
    parameter_is_value_type: bool,
    execute: Rc<CommandMethod<This>>,
    can_execute: Option<Rc<CommandMethod<This>>>,
    depends_on_properties: &[&str],
) -> CompiledBindingPathBuilder {
    use ferroui_base::data::core::plugins::{UntypedCanExecute, UntypedExecute};
    let execute: UntypedExecute = Rc::new(move |owner: &BoxedValue, parameter: Option<&BoxedValue>| {
        let mut arguments = Vec::with_capacity(1);
        if takes_parameter {
            arguments.push(parameter.cloned());
        }
        if let Err(error) = invoke_command_method(&*execute, owner, &arguments) {
            raise_command_failure(declaring, name, parameter_is_value_type, parameter, error);
        }
    });
    let can_execute: Option<UntypedCanExecute> = can_execute.map(|can_execute| {
        Rc::new(move |owner: &BoxedValue, parameter: Option<&BoxedValue>| {
            let result = invoke_command_method(&*can_execute, owner, &[parameter.cloned()]);
            result.ok().and_then(|result| from_markup_value::<bool>(&result)).unwrap_or(false)
        }) as UntypedCanExecute
    });
    builder.command_untyped(name, execute, can_execute, depends_on_properties, declaring.notify_property_changed)
}

/// The delegate of a named handler of an event with a remover: the descriptor of the
/// declared method, whose target and method the remover compares. The root object is held
/// weakly, as [`method_delegate`] holds it.
pub fn declared_method_handler(
    context: &Rc<XamlIlContext>, markup: &'static MarkupType,
    name: &str, overload: usize, location: (i32, i32),
) -> Result<ferroui_base::metadata::MarkupDelegate, XamlLoadError> {
    let method = markup.find_methods(name).nth(overload).ok_or_else(|| {
        at("MissingMethodException", format!("{}.{}: overload {overload} is absent from metadata", markup.full_name(), name), location.0, location.1)
    })?;
    if method.is_static { return Ok(ferroui_base::metadata::MarkupDelegate::for_method(None, markup, method)); }
    let owner = context.root_object_field().ok_or_else(|| at("InvalidOperationException", "A method handler needs a root object", location.0, location.1))?;
    Ok(ferroui_base::metadata::MarkupDelegate::for_method_of_source(&owner, markup, method))
}

/// A declared method as a binding value. The compiler records the overload's
/// ordinal among equally named methods; no arity-only overload guess is made.
/// Binding-source targets follow the native weak-owner convention.
pub fn path_method(
    builder: &CompiledBindingPathBuilder,
    markup: &'static MarkupType,
    name: &str,
    overload: usize,
    accepts_null: bool,
    location: (i32, i32),
) -> Result<CompiledBindingPathBuilder, XamlLoadError> {
    let method = markup.find_methods(name).nth(overload).ok_or_else(|| {
        at("MissingMethodException", format!("{}.{}: overload {overload} is absent from metadata", markup.full_name(), name), location.0, location.1)
    })?;
    Ok(builder.method_untyped(name, Rc::new(move |owner| {
        Rc::new(ferroui_base::metadata::MarkupDelegate::for_method_of_source(owner, markup, method)) as BoxedValue
    }), accepts_null))
}

/// The element of a compiled binding path for a method used as a command
/// (`builder.Command(methodName, execute, canExecute, dependsOnProperties)`, the last
/// element of a path bound to a command property), as the run-time loader builds it:
/// `execute` calls the typed function of the method `name` the metadata `declaring`
/// declares, with the owner and, when the method takes one (`takes_parameter`), the
/// command parameter, which it reads from [`DelegateArguments`] in the type the method
/// declares. A parameter that is not of that type, and a failure of the method, escape
/// `ICommand.Execute` as a panic that names the exception of the managed original
/// (`parameter_is_value_type`: the parameter type is a value type, whose null is another
/// exception). The command re-queries its state when the owner, viewed as a notifier by
/// the declaration of `declaring`, reports a change.
pub fn path_command<This: Clone + 'static>(
    builder: &CompiledBindingPathBuilder,
    declaring: &'static MarkupType,
    name: &'static str,
    takes_parameter: bool,
    parameter_is_value_type: bool,
    execute: impl Fn(&This, &mut DelegateArguments<'_>) -> Result<MarkupValue, MarkupInvokeError> + 'static,
) -> CompiledBindingPathBuilder {
    command_element(builder, declaring, name, takes_parameter, parameter_is_value_type, Rc::new(execute), None, &[])
}

/// [`path_command`] of a method with a can-execute method (`bool Can<Name>(object)` of the
/// declaring type): `can_execute` calls its typed function with the owner and the command
/// parameter; a call that fails, or yields no `bool`, is `false`. `depends_on_properties`
/// are the properties of the owner whose change re-queries the state of the command (the
/// `DependsOn` attributes of the can-execute method).
#[allow(clippy::too_many_arguments)]
pub fn path_command_with_can_execute<This: Clone + 'static>(
    builder: &CompiledBindingPathBuilder,
    declaring: &'static MarkupType,
    name: &'static str,
    takes_parameter: bool,
    parameter_is_value_type: bool,
    execute: impl Fn(&This, &mut DelegateArguments<'_>) -> Result<MarkupValue, MarkupInvokeError> + 'static,
    can_execute: impl Fn(&This, &mut DelegateArguments<'_>) -> Result<MarkupValue, MarkupInvokeError> + 'static,
    depends_on_properties: &[&str],
) -> CompiledBindingPathBuilder {
    command_element(
        builder,
        declaring,
        name,
        takes_parameter,
        parameter_is_value_type,
        Rc::new(execute),
        Some(Rc::new(can_execute)),
        depends_on_properties,
    )
}

/// The element of a compiled binding path for a function of `{x:Bind}` (docs/porting/x-bind.md,
/// step X2): the instance method `name` that the metadata `declaring` declares, called on the
/// owner the path before the element produces, as the run-time loader builds it. `method`
/// calls the typed function of the method with the owner, as the Rust type instance members
/// take (`This`), and the values of `arguments` (paths read from the root source, or
/// constants), which it reads from [`DelegateArguments`] in the types the method declares.
/// The function is called again when the owner, viewed as a notifier by the declaration of
/// `declaring`, reports a change of the property named as the function. An owner or an
/// argument that is not of the type the method declares, and a failure of the method, are
/// errors of the binding.
pub fn path_function<This: Clone + 'static>(
    builder: &CompiledBindingPathBuilder,
    declaring: &'static MarkupType,
    name: &'static str,
    arguments: Vec<PathFunctionArgument>,
    method: impl Fn(&This, &mut DelegateArguments<'_>) -> Result<MarkupValue, MarkupInvokeError> + 'static,
) -> CompiledBindingPathBuilder {
    let owner = declaring.full_name();
    let invoke: PathFunctionInvoke = Rc::new(move |this: &BoxedValue, arguments: &[MarkupValue]| {
        invoke_command_method::<This>(&method, this, arguments)
            .map_err(|error| BindingError::message(format!("{owner}.{name}: {error}")))
    });
    builder.function(name, arguments, invoke, declaring.notify_property_changed)
}

/// [`path_function`] of a static method (`local:Helpers.Format(Name)`): `method` reads the
/// arguments only; the function has no owner.
pub fn path_static_function(
    builder: &CompiledBindingPathBuilder,
    declaring: &'static MarkupType,
    name: &'static str,
    arguments: Vec<PathFunctionArgument>,
    method: impl Fn(&mut DelegateArguments<'_>) -> Result<MarkupValue, MarkupInvokeError> + 'static,
) -> CompiledBindingPathBuilder {
    let owner = declaring.full_name();
    let invoke: PathFunctionInvoke = Rc::new(move |_root: &BoxedValue, arguments: &[MarkupValue]| {
        method(&mut DelegateArguments { arguments, next: 0 })
            .map_err(|error| BindingError::message(format!("{owner}.{name}: {error}")))
    });
    builder.function(name, arguments, invoke, None)
}

/// The `BindBack` of the function a path ends with (`{x:Bind Format(Name), Mode=TwoWay,
/// BindBack=ParseName}`): the instance method `name` of `declaring`, called on the owner
/// `owner` reads from the root source (`None`: the root source itself) with the value of the
/// target, converted to `value_type`, the type of its one parameter. `method` calls its typed
/// function as [`path_function`] does.
pub fn path_bind_back<This: Clone + 'static>(
    builder: &CompiledBindingPathBuilder,
    declaring: &'static MarkupType,
    name: &'static str,
    owner: Option<CompiledBindingPath>,
    value_type: ValueType,
    method: impl Fn(&This, &mut DelegateArguments<'_>) -> Result<MarkupValue, MarkupInvokeError> + 'static,
) -> CompiledBindingPathBuilder {
    let declaring_name = declaring.full_name();
    let invoke: PathBindBackInvoke = Rc::new(move |this: &BoxedValue, value: Option<&BoxedValue>| {
        invoke_command_method::<This>(&method, this, &[value.cloned()])
            .map(|_| ())
            .map_err(|error| BindingError::message(format!("{declaring_name}.{name}: {error}")))
    });
    builder.bind_back(owner, value_type, invoke)
}

/// [`path_bind_back`] of a static method: `method` reads the value only.
pub fn path_static_bind_back(
    builder: &CompiledBindingPathBuilder,
    declaring: &'static MarkupType,
    name: &'static str,
    value_type: ValueType,
    method: impl Fn(&mut DelegateArguments<'_>) -> Result<MarkupValue, MarkupInvokeError> + 'static,
) -> CompiledBindingPathBuilder {
    let declaring_name = declaring.full_name();
    let invoke: PathBindBackInvoke = Rc::new(move |_root: &BoxedValue, value: Option<&BoxedValue>| {
        method(&mut DelegateArguments { arguments: &[value.cloned()], next: 0 })
            .map(|_| ())
            .map_err(|error| BindingError::message(format!("{declaring_name}.{name}: {error}")))
    });
    builder.bind_back(None, value_type, invoke)
}

/// The element of a compiled binding path for the method an event binding of `{x:Bind}` calls
/// (docs/porting/x-bind.md, step X4): the instance method `name` that the metadata `declaring`
/// declares, called on the owner the path before the element produces (read when the event is
/// raised) with the arguments of the event, as the run-time loader builds it. `method` calls the
/// typed function of the method with the owner, as the Rust type instance members take
/// (`This`), and reads the arguments it declares from [`DelegateArguments`] (a method without
/// parameters reads none). An owner or an argument that is not of the type the method declares,
/// and a failure of the method, are the failure of the call.
pub fn path_event_handler<This: Clone + 'static>(
    builder: &CompiledBindingPathBuilder,
    declaring: &'static MarkupType,
    name: &'static str,
    method: impl Fn(&This, &mut DelegateArguments<'_>) -> Result<MarkupValue, MarkupInvokeError> + 'static,
) -> CompiledBindingPathBuilder {
    let owner = declaring.full_name();
    let invoke: PathEventHandlerInvoke = Rc::new(move |this: &BoxedValue, arguments: &[MarkupValue]| {
        invoke_command_method::<This>(&method, this, arguments)
            .map(|_| ())
            .map_err(|error| BindingError::message(format!("{owner}.{name}: {error}")))
    });
    builder.event_handler(name, invoke)
}

/// [`path_event_handler`] of a static method (`Click="{x:Bind local:Handlers.OnClick}"`):
/// `method` reads the arguments only; the method has no owner.
pub fn path_static_event_handler(
    builder: &CompiledBindingPathBuilder,
    declaring: &'static MarkupType,
    name: &'static str,
    method: impl Fn(&mut DelegateArguments<'_>) -> Result<MarkupValue, MarkupInvokeError> + 'static,
) -> CompiledBindingPathBuilder {
    let owner = declaring.full_name();
    let invoke: PathEventHandlerInvoke = Rc::new(move |_root: &BoxedValue, arguments: &[MarkupValue]| {
        method(&mut DelegateArguments { arguments, next: 0 })
            .map(|_| ())
            .map_err(|error| BindingError::message(format!("{owner}.{name}: {error}")))
    });
    builder.event_handler(name, invoke)
}

/// The event binding of `{x:Bind}` on a routed event (`Click="{x:Bind OnClick}"`, step X4):
/// `binding` is the value the extension provided (`XBinding`), which subscribes its handler to
/// `event` of `target` while the bindings of its root are initialized. What the run-time loader
/// does for the setter of an x:Bind event; a failure is its load error at `line`, `position`.
pub fn x_bind_routed_event<Target, EventArgs: ?Sized, V: PartialEq + 'static>(
    target: &Ref<Target>,
    event: &ferroui_base::interactivity::RoutedEvent<EventArgs>,
    binding: V,
    line: i32,
    position: i32,
) -> Result<(), XamlLoadError>
where
    Target: ferroui_base::ObjectType + ferroui_base::Upcast<ferroui_base::interactivity::Interactive>,
{
    let binding = x_bind_binding(binding, line, position)?;
    let target = target.upcast_ref::<ferroui_base::interactivity::Interactive>();
    invoked(binding.bind_routed_event(target, &event.as_routed_event()), line, position)
}

/// The event binding of `{x:Bind}` on an event that is not a routed event, which metadata
/// declares with its subscription (`events:`): the event `event` the metadata `declaring`
/// declares, on `target` (step X4). As [`x_bind_routed_event`].
pub fn x_bind_event<V: PartialEq + 'static>(
    declaring: &'static MarkupType,
    event: &str,
    target: MarkupValue,
    binding: V,
    line: i32,
    position: i32,
) -> Result<(), XamlLoadError> {
    let binding = x_bind_binding(binding, line, position)?;
    let declared = declaring.find_event(event).ok_or_else(|| {
        at(
            TARGET_INVOCATION_EXCEPTION,
            format!("Method {}.add_{event} has no invoker", declaring.full_name()),
            line,
            position,
        )
    })?;
    invoked(binding.bind_markup_event(declared, target), line, position)
}

/// The `XBinding` an x:Bind extension provided, from the value generated code holds.
fn x_bind_binding<V: PartialEq + 'static>(
    binding: V,
    line: i32,
    position: i32,
) -> Result<Rc<crate::markup_extensions::XBinding>, XamlLoadError> {
    let value = to_value(binding);
    from_markup_value::<Rc<crate::markup_extensions::XBinding>>(&value).ok_or_else(|| {
        at(
            "InvalidCastException",
            "The value of an x:Bind event is not the binding of an x:Bind",
            line,
            position,
        )
    })
}

/// `target.AddHandler(event, handler, RoutingStrategies.Direct | RoutingStrategies.Bubble, false)`:
/// what the compiler writes for a routed event assigned in markup
/// (`XamlDirectCallAddHandler`). The handler is called with the element it is attached to
/// and a shared handle to the arguments of the event, both untyped.
pub fn add_handler<Target, EventArgs: ?Sized>(
    target: &Ref<Target>,
    event: &ferroui_base::interactivity::RoutedEvent<EventArgs>,
    handler: ferroui_base::metadata::MarkupDelegate,
) where
    Target: ferroui_base::ObjectType + ferroui_base::Upcast<ferroui_base::interactivity::Interactive>,
{
    use ferroui_base::interactivity::{Interactive, RoutingStrategies};
    let routes = RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE;
    let _ = target.upcast_ref::<Interactive>().add_handler_untyped(event, handler, routes, false);
}

/// Context-aware XAML routed event subscription, preserving development ownership.
pub fn add_handler_with_context<Target, EventArgs: ?Sized>(
    context: &Rc<XamlIlContext>, target: &Ref<Target>,
    event: &ferroui_base::interactivity::RoutedEvent<EventArgs>,
    handler: ferroui_base::metadata::MarkupDelegate,
) where Target: ferroui_base::ObjectType + ferroui_base::Upcast<ferroui_base::interactivity::Interactive> {
    #[cfg(all(feature = "hot-reload", debug_assertions))]
    {
        use ferroui_base::interactivity::{Interactive, RoutingStrategies};
        crate::reload_events::add_handler(context, &target.clone().upcast::<Interactive>(), &event.as_routed_event(), handler,
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE, false);
    }
    #[cfg(not(all(feature = "hot-reload", debug_assertions)))]
    { let _ = context; add_handler(target, event, handler); }
}

/// `target.Event += handler` for an event that is not a routed event, which metadata
/// declares with its subscription (`events:`): the subscription the run-time loader
/// invokes, of the event `event` the metadata `declaring` declares. No typed function
/// exists for a subscription (docs/porting/xaml.md, 9.5.3, form C). A failure is the load
/// error the run-time loader reports for the member `<Type>.add_<Event>` at `line`,
/// `position`.
pub fn add_event_handler(
    declaring: &'static MarkupType,
    event: &str,
    target: MarkupValue,
    handler: ferroui_base::metadata::MarkupDelegate,
    line: i32,
    position: i32,
) -> Result<(), XamlLoadError> {
    let member = format!("{}.add_{event}", declaring.full_name());
    let Some(declared) = declaring.find_event(event) else {
        return Err(at(TARGET_INVOCATION_EXCEPTION, format!("Method {member} has no invoker"), line, position));
    };
    let handler: BoxedValue = Rc::new(handler);
    let result = if declared.is_static { (declared.add)(&[Some(handler)]) } else { (declared.add)(&[target, Some(handler)]) };
    match result {
        Ok(_) => Ok(()),
        Err(error @ MarkupInvokeError::Argument { .. }) => Err(at("InvalidCastException", format!("{member}: {error}"), line, position)),
        Err(error @ MarkupInvokeError::ArgumentCount { .. }) => {
            Err(at("InvalidOperationException", format!("{member}: {error}"), line, position))
        }
        Err(MarkupInvokeError::Failed(message)) => Err(at(TARGET_INVOCATION_EXCEPTION, message, line, position)),
    }
}

#[cfg(test)]
mod tests {
    use super::{uri_equals, uri_equals_escaped, uri_needs_unescaping};

    /// Generated x:Static calls return typed BoxedValue handles. Conversion to
    /// an object property must keep the object, rather than box its handle.
    #[test]
    fn compiled_untyped_values_preserve_identity_null_and_lifetime() {
        use super::{exact, to_value};
        use ferroui_base::{metadata::into_markup_value, BoxedValue};
        use std::rc::Rc;

        #[derive(PartialEq)]
        struct Token(u8);
        let original: BoxedValue = Rc::new(Token(7));
        let weak = Rc::downgrade(&original);
        let runtime = into_markup_value(original.clone()).unwrap();
        let compiled = to_value(original.clone()).unwrap();
        assert!(Rc::ptr_eq(&compiled, &runtime));
        let assigned: Option<BoxedValue> =
            exact(Some(compiled.clone()), "Control.Tag", 0, 1, 1).unwrap();
        let assigned = assigned.unwrap();
        assert!(Rc::ptr_eq(&assigned, &original));
        assert_eq!(assigned.downcast_ref::<Token>().unwrap().0, 7);
        assert!(to_value(Option::<BoxedValue>::None).is_none());
        let null: BoxedValue = Rc::new(Option::<BoxedValue>::None);
        assert!(to_value(null).is_none());
        drop(original);
        drop(runtime);
        drop(compiled);
        assert!(weak.upgrade().is_some());
        drop(assigned);
        assert!(weak.upgrade().is_none());
    }

    /// Not from upstream (#603): the description of a declared property at its position is the one
    /// found by name (one per property and thread), and a position that names another property, or
    /// none, falls back to the name.
    #[test]
    fn a_declared_property_at_its_position_is_the_one_found_by_name() {
        use super::{clr_property_info, declared_clr_property_info};
        use ferroui_base::data::core::ValueType;
        use ferroui_base::metadata::MarkupTyped;
        use ferroui_base::styling::Setter;
        let markup = <Setter as MarkupTyped>::MARKUP;
        let index = markup.properties.iter().position(|property| property.name == "Value").expect("Setter.Value");
        let by_name = clr_property_info(markup, "Value", false, ValueType::object(), false);
        let at_index = declared_clr_property_info(markup, index, "Value", false, ValueType::object(), false);
        assert!(std::rc::Rc::ptr_eq(&by_name, &at_index));
        let elsewhere = declared_clr_property_info(markup, index + 1000, "Value", false, ValueType::object(), false);
        assert!(std::rc::Rc::ptr_eq(&by_name, &elsewhere));
        assert_eq!(at_index.name(), "Value");
    }

    /// Not from upstream (#612): the target property a setter's markup extension sees is made
    /// from the declared member alone and behaves as the description of `Setter.Value` found
    /// in the declaration: the same name, type and accessors, the value read back as written.
    #[test]
    fn the_setter_value_target_property_is_the_declared_member() {
        use super::{clr_property_info, setter_value_property};
        use ferroui_base::data::core::{IPropertyInfo, ValueType};
        use ferroui_base::metadata::MarkupTyped;
        use ferroui_base::styling::Setter;
        use std::rc::Rc;

        let declared = <Setter as MarkupTyped>::MARKUP.find_property("Value").expect("Setter.Value");
        let alone = Setter::__value_markup_property();
        assert_eq!(alone.name, declared.name);
        assert_eq!((alone.type_)(), (declared.type_)());
        assert_eq!(alone.get.is_some(), declared.get.is_some());
        assert_eq!(alone.set.is_some(), declared.set.is_some());
        assert_eq!(
            alone.attributes.iter().map(|attribute| attribute.name).collect::<Vec<_>>(),
            declared.attributes.iter().map(|attribute| attribute.name).collect::<Vec<_>>()
        );

        let value = setter_value_property().expect("a property description");
        let info = value.downcast_ref::<Rc<dyn IPropertyInfo>>().expect("an IPropertyInfo").clone();
        let by_name = clr_property_info(<Setter as MarkupTyped>::MARKUP, "Value", false, ValueType::object(), false);
        assert_eq!(info.name(), by_name.name());
        assert_eq!(info.property_type(), by_name.property_type());
        assert_eq!((info.can_get(), info.can_set()), (by_name.can_get(), by_name.can_set()));
        // One description per thread.
        let again = setter_value_property().expect("a property description");
        assert!(Rc::ptr_eq(&info, again.downcast_ref::<Rc<dyn IPropertyInfo>>().unwrap()));

        let setter: ferroui_base::BoxedValue = Rc::new(Setter::empty());
        let written: ferroui_base::BoxedValue = Rc::new(2.5f64);
        info.set_boxed(&setter, Some(&written)).unwrap();
        let read = info.get_boxed(&setter).expect("the value");
        assert_eq!(read.downcast_ref::<f64>(), Some(&2.5));
        let read = by_name.get_boxed(&setter).expect("the value");
        assert_eq!(read.downcast_ref::<f64>(), Some(&2.5));
    }

    /// Not from upstream (#603): the target property of a markup extension nested in a binding
    /// is made from the declared member alone and describes what the declaration declares: the
    /// same name, type, accessors and attributes, one description per thread.
    #[test]
    fn the_binding_target_properties_are_the_declared_members() {
        use super::{
            clr_property_info, compiled_binding_converter_property, markup_handle, multi_binding_bindings_property,
            multi_binding_converter_property, reflection_binding_relative_source_property,
            template_binding_converter_property,
        };
        use ferroui_base::collections::FerroList;
        use ferroui_base::data::converters::{IMultiValueConverter, IValueConverter};
        use ferroui_base::data::core::IPropertyInfo;
        use ferroui_base::data::{
            BindingBase, CompiledBinding, MultiBinding, ReflectionBinding, RelativeSource, TemplateBinding,
        };
        use ferroui_base::metadata::{MarkupProperty, MarkupType, MarkupTyped, MarkupValue};
        use std::rc::Rc;

        type Case = (&'static MarkupType, &'static MarkupType, &'static MarkupProperty, fn() -> MarkupValue);
        let cases: [Case; 5] = [
            (
                <TemplateBinding as MarkupTyped>::MARKUP,
                <dyn IValueConverter as MarkupTyped>::MARKUP,
                TemplateBinding::__converter_markup_property(),
                template_binding_converter_property,
            ),
            (
                <CompiledBinding as MarkupTyped>::MARKUP,
                <dyn IValueConverter as MarkupTyped>::MARKUP,
                CompiledBinding::__converter_markup_property(),
                compiled_binding_converter_property,
            ),
            (
                <MultiBinding as MarkupTyped>::MARKUP,
                <FerroList<Rc<dyn BindingBase>> as MarkupTyped>::MARKUP,
                MultiBinding::__bindings_markup_property(),
                multi_binding_bindings_property,
            ),
            (
                <MultiBinding as MarkupTyped>::MARKUP,
                <dyn IMultiValueConverter as MarkupTyped>::MARKUP,
                MultiBinding::__converter_markup_property(),
                multi_binding_converter_property,
            ),
            (
                <ReflectionBinding as MarkupTyped>::MARKUP,
                <RelativeSource as MarkupTyped>::MARKUP,
                ReflectionBinding::__relative_source_markup_property(),
                reflection_binding_relative_source_property,
            ),
        ];
        for (owner, value_type, alone, target) in cases {
            let declared = owner.find_property(alone.name).expect("a declared member");
            assert_eq!((alone.type_)(), (declared.type_)(), "{}", alone.name);
            assert_eq!((alone.get.is_some(), alone.set.is_some()), (declared.get.is_some(), declared.set.is_some()));
            assert_eq!(
                alone.attributes.iter().map(|attribute| attribute.name).collect::<Vec<_>>(),
                declared.attributes.iter().map(|attribute| attribute.name).collect::<Vec<_>>(),
                "{}",
                alone.name
            );

            let value = target().expect("a property description");
            let info = value.downcast_ref::<Rc<dyn IPropertyInfo>>().expect("an IPropertyInfo").clone();
            let by_name = clr_property_info(owner, declared.name, false, markup_handle(value_type), false);
            assert_eq!(info.name(), by_name.name());
            assert_eq!(info.property_type(), by_name.property_type(), "{}", alone.name);
            assert_eq!((info.can_get(), info.can_set()), (by_name.can_get(), by_name.can_set()));
            let again = target().expect("a property description");
            assert!(Rc::ptr_eq(&info, again.downcast_ref::<Rc<dyn IPropertyInfo>>().unwrap()));
        }
    }

    /// Not from upstream: the comparison of `string.Equals(.., StringComparison.OrdinalIgnoreCase)`.
    #[test]
    fn uris_are_compared_as_ordinal_ignore_case() {
        let root = "ferres://App/";
        assert!(uri_equals("ferres://App/Views/Main.xaml", root, "Views/Main.xaml"));
        assert!(uri_equals("FERRES://APP/VIEWS/MAIN.XAML", root, "Views/Main.xaml"));
        // Not only ASCII: every character by its simple upper-case mapping.
        assert!(uri_equals("ferres://App/Caf\u{c9}.xaml", root, "Caf\u{e9}.xaml"));
        assert!(uri_equals("ferres://App/\u{3a3}.xaml", root, "\u{3c3}.xaml"));
        // A mapping to several characters is not a simple mapping.
        assert!(!uri_equals("ferres://App/SS.xaml", root, "\u{df}.xaml"));
        assert!(!uri_equals("ferres://App/Views/Main.xaml", root, "Views/Main.xam"));
        assert!(!uri_equals("ferres://App/Views/Main.xam", root, "Views/Main.xaml"));
        assert!(!uri_equals("ferres://Other/Views/Main.xaml", root, "Views/Main.xaml"));
    }

    #[test]
    fn compiled_asset_paths_compare_decoded_spellings_once() {
        let root = "ferres://App/";
        assert!(uri_equals_escaped("ferres://app/Caf%C3%89%20menu.xaml", root, "Café menu.xaml"));
        assert!(uri_equals_escaped("ferres://app/Caf%C3%89.xaml", root, "Caf%C3%A9.xaml"));
        assert!(uri_equals_escaped("ferres://app/Name%2520.xaml", root, "Name%2520.xaml"));
        assert!(!uri_equals_escaped("ferres://app/Name%2520.xaml", root, "Name%20.xaml"));
        assert!(!uri_equals_escaped("ferres://app/Name%3Fpart.xaml", root, "Name?part.xaml"));
        // The documents whose URIs need it, and only they, take this comparison.
        assert!(uri_needs_unescaping("ferres://App/Café menu.xaml"));
        assert!(uri_needs_unescaping("ferres://App/Name%2520.xaml"));
        assert!(!uri_needs_unescaping("ferres://ferroui.themes.simple/SimpleTheme.xaml"));
    }
}

/// The answer of a custom condition of a conditional namespace, for generated code.
pub use crate::xaml_conditions::evaluate_xaml_condition as xaml_condition;

/// Generated code retains development keys only in an enabled debug runtime.
#[inline]
pub const fn development_keys_enabled() -> bool {
    cfg!(all(feature = "hot-reload", debug_assertions))
}
#[inline]
pub fn set_development_key(value: &MarkupValue, key: &str) {
    #[cfg(all(feature = "hot-reload", debug_assertions))]
    crate::reload_identity::record(value, key);
    #[cfg(not(all(feature = "hot-reload", debug_assertions)))]
    let _ = (value, key);
}
