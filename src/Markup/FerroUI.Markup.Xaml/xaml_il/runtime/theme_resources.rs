//! The row tables of theme resources (#568, step 1 of docs/porting/theme-trimming.md): the
//! builders that generated code calls, through `rt`, for a run of resources of one shape added
//! to one dictionary.
//!
//! Not a port of an upstream file. A theme dictionary holds thousands of resources of a few
//! shapes. Written one by one, every deferred resource is a build function of its own and every
//! plain value a statement of its own. Written as rows, a run of additions is a static table and
//! one call of the builder of its shape: one non-generic function per shape serves every row of
//! every theme, and the build of a row makes the calls the build function of the resource made,
//! in the same order, with the same errors at the same positions.
//!
//! The deferred shapes (section 5.1 of the design note):
//!
//! | Shape | Row | Builder |
//! |---|---|---|
//! | `{StaticResource Key}` alone | [`ResourceAliasRow`] | [`add_resource_aliases`] |
//! | a `SolidColorBrush` with a literal colour | [`LiteralBrushRow`] | [`add_literal_brushes`] |
//! | a `SolidColorBrush` whose colour is `{DynamicResource Key}` | [`DynamicBrushRow`] | [`add_dynamic_brushes`] |
//! | a `SolidColorBrush` whose colour is `{StaticResource Key}` | [`StaticBrushRow`] | [`add_static_brushes`] |
//!
//! Deferred rows use a shared indexed source with inline weak declaration captures,
//! built on first lookup; a row that looks up `{StaticResource Key}` needs no service provider and
//! no context for that, as the captures say where to look. Development hot reload and source
//! overlays retain the ordinary `DeferredContent` capture path. The plain values are [`ValueRow`]s: [`add_double_resources`],
//! [`add_thickness_resources`], [`add_corner_radius_resources`], [`add_color_resources`] and
//! [`add_string_resources`]. Every builder adds its rows in order and stops at the first error,
//! as the sequence of statements it replaces does.

use std::rc::Rc;

use ferroui_base::controls::{IResourceDictionary, ResourceDictionary, ResourceKey};
#[cfg(any(test, feature = "source-overlays", all(feature = "hot-reload", debug_assertions)))]
use ferroui_base::data::core::ValueType;
use ferroui_base::data::BindingBase;
use ferroui_base::media::{Color, SolidColorBrush};
use ferroui_base::metadata::{IServiceProvider, MarkupTyped, MarkupValue};
use ferroui_base::{CornerRadius, FerroObject, Ref, Thickness, UnsetValueType};

use super::compiled::{
    bind, bind_dynamic_resource, cast, deferred_context, exact, invoked, is_instance, markup_handle,
    no_setter, string_object, to_object, to_value,
    unset_value, DocumentInfo, XmlNamespaceTable,
};
#[cfg(not(any(feature = "source-overlays", all(feature = "hot-reload", debug_assertions))))]
use super::xaml_il_runtime_helpers::DeferredCapture;
use super::{IFerroXamlIlParentStackProvider, XamlIlContext};
#[cfg(any(feature = "source-overlays", all(feature = "hot-reload", debug_assertions)))]
use {ferroui_base::controls::IDeferredContent, super::compiled::deferred_content, super::DeferredContentBuilder};
use crate::markup_extensions::StaticResourceExtension;
use crate::XamlLoadError;

#[path = "compact_resource_rows.rs"]
mod compact;
#[path = "packed_resource_rows.rs"]
mod packed;
pub use packed::{PackedRows, PackedValueRows};

#[path = "theme_resource_program.rs"]
mod program;
pub use program::TypedResourceProgram;

/// A resource that is `{StaticResource target}` alone (a resource that names another one),
/// added under `key`.
///
/// `line`, `position` are the position of the addition (where the deferred content is created
/// and added); `value_line`, `value_position` the position at which a failed lookup of the
/// target is reported. `namespaces` are the XML namespaces of the declaration when they are
/// not those of the document.
#[derive(Clone, Copy)]
pub struct ResourceAliasRow {
    pub key: &'static str,
    pub target: &'static str,
    pub namespaces: Option<XmlNamespaceTable>,
    pub line: i32,
    pub position: i32,
    pub value_line: i32,
    pub value_position: i32,
}

/// A `SolidColorBrush` whose colour is the literal `color` (`Color.FromUInt32`), added under
/// `key` at `line`, `position`.
#[derive(Clone, Copy)]
pub struct LiteralBrushRow {
    pub key: &'static str,
    pub color: u32,
    pub namespaces: Option<XmlNamespaceTable>,
    pub line: i32,
    pub position: i32,
}

/// A `SolidColorBrush` whose colour is `{DynamicResource color_key}`, added under `key` at
/// `line`, `position`; `value_line`, `value_position` are the position of the colour.
#[derive(Clone, Copy)]
pub struct DynamicBrushRow {
    pub key: &'static str,
    pub color_key: &'static str,
    pub namespaces: Option<XmlNamespaceTable>,
    pub line: i32,
    pub position: i32,
    pub value_line: i32,
    pub value_position: i32,
}

/// A `SolidColorBrush` whose colour is `{StaticResource color_key}`, added under `key` at
/// `line`, `position`; `value_line`, `value_position` are the position of the colour, where the
/// setter of the provided value is chosen at run time.
#[derive(Clone, Copy)]
pub struct StaticBrushRow {
    pub key: &'static str,
    pub color_key: &'static str,
    pub namespaces: Option<XmlNamespaceTable>,
    pub line: i32,
    pub position: i32,
    pub value_line: i32,
    pub value_position: i32,
}

/// A plain value added to a dictionary under `key` at `line`, `position`: a number (`f64`), the
/// four components of a `Thickness` or a `CornerRadius` (`[f64; 4]`), the ARGB value of a
/// `Color` (`u32`) or a text (`&'static str`).
#[derive(Clone, Copy)]
pub struct ValueRow<T: 'static> {
    pub key: &'static str,
    pub value: T,
    pub line: i32,
    pub position: i32,
}

/// The document a deferred row is built in: the base URI of `document` with the namespaces of
/// the declaration of the row, or those of the document when the row states none (the two
/// forms of `rt::DocumentInfo` a build function of generated code creates its context with).
fn row_document(document: &DocumentInfo, namespaces: Option<XmlNamespaceTable>) -> DocumentInfo {
    DocumentInfo { base_uri: document.base_uri, namespaces: namespaces.unwrap_or(document.namespaces) }
}

/// `rt::add_deferred_resource` of a row: the deferred content of `builder`, with the result
/// type `object` and the context of the declaration, then `ResourceDictionary.AddDeferred(key,
/// content)`; a failure of either is the load error at `line`, `position`.
#[inline(never)]
#[cfg(any(feature = "source-overlays", all(feature = "hot-reload", debug_assertions)))]
fn add_deferred_row(
    dictionary: &Ref<ResourceDictionary>,
    key: &str,
    context: &Rc<XamlIlContext>,
    builder: DeferredContentBuilder,
    line: i32,
    position: i32,
) -> Result<(), XamlLoadError> {
    let deferred = deferred_content(ValueType::object(), context, builder, line, position)?;
    invoked(
        ResourceDictionary::__markup_AddDeferred_1(dictionary, string_object(key), deferred as Rc<dyn IDeferredContent>),
        line,
        position,
    )
}

/// Adds the resource aliases `rows` to `dictionary`, in order, each as deferred content
/// created with `context` that builds `build_resource_alias`; the first failure is the
/// error.
#[inline(never)]
pub fn add_resource_aliases(
    dictionary: &Ref<ResourceDictionary>,
    context: &Rc<XamlIlContext>,
    document: &'static DocumentInfo,
    rows: &'static [ResourceAliasRow],
) -> Result<(), XamlLoadError> {
    compact::add_rows(dictionary, context, document, rows)
}

/// Where a row is built.
pub(super) enum Place<'a> {
    /// At its declaration, which has all that a row looks up: the parents of the dictionary.
    #[cfg(not(any(feature = "source-overlays", all(feature = "hot-reload", debug_assertions))))]
    Declaration(&'a DeferredCapture),
    /// What a service provider says of it.
    Provider(&'a Rc<dyn IServiceProvider>),
}

impl Place<'_> {
    /// `{StaticResource key}` with nothing around it that would change what is found: the value, or the error of the
    /// extension at `line`, `position`.
    pub fn resource(&self, key: &str, line: i32, position: i32) -> Result<MarkupValue, XamlLoadError> {
        let key = ResourceKey::from(key);
        let found = match self {
            #[cfg(not(any(feature = "source-overlays", all(feature = "hot-reload", debug_assertions))))]
            Place::Declaration(capture) => capture.find_resource(&key),
            Place::Provider(provider) => {
                let stack = provider.get_service_of::<Rc<dyn IFerroXamlIlParentStackProvider>>();
                let variant = StaticResourceExtension::get_dictionary_variant(stack.as_ref());
                StaticResourceExtension::find_above(stack.as_ref(), &key, variant.as_ref())
            }
        };
        Ok(to_value(invoked(found.ok_or_else(|| StaticResourceExtension::not_found(&key)), line, position)?))
    }

    /// Builds with the services of the place.
    fn build_with(
        &self,
        build: impl FnOnce(&Rc<dyn IServiceProvider>) -> Result<MarkupValue, XamlLoadError>,
    ) -> Result<MarkupValue, XamlLoadError> {
        match self {
            #[cfg(not(any(feature = "source-overlays", all(feature = "hot-reload", debug_assertions))))]
            Place::Declaration(capture) => capture.try_build(build),
            Place::Provider(provider) => build(provider),
        }
    }
}

/// The build of a resource alias: the resource it names, the error of a failed lookup at the value position of the row.
fn build_resource_alias(place: &Place, _document: &DocumentInfo, row: &ResourceAliasRow) -> Result<MarkupValue, XamlLoadError> {
    place.resource(row.target, row.value_line, row.value_position)
}

/// Adds the brushes with a literal colour `rows` to `dictionary`, in order, each as deferred
/// content created with `context` that builds `build_literal_brush`; the first failure is the
/// error.
#[inline(never)]
pub fn add_literal_brushes(
    dictionary: &Ref<ResourceDictionary>,
    context: &Rc<XamlIlContext>,
    document: &'static DocumentInfo,
    rows: &'static [LiteralBrushRow],
) -> Result<(), XamlLoadError> {
    compact::add_rows(dictionary, context, document, rows)
}

/// The build of a brush with a literal colour: the brush, the colour (`Color.FromUInt32`) and its
/// assignment.
fn build_literal_brush(_place: &Place, _document: &DocumentInfo, row: &LiteralBrushRow) -> Result<MarkupValue, XamlLoadError> {
    let brush = SolidColorBrush::new();
    let color = Color::__markup_FromUInt32_2(row.color);
    brush.set_value(SolidColorBrush::color_property(), color);
    Ok(to_value(brush.clone()))
}

/// Adds the brushes bound to a dynamic resource `rows` to `dictionary`, in order, each as
/// deferred content created with `context` that builds `build_dynamic_brush`; the first
/// failure is the error.
#[inline(never)]
pub fn add_dynamic_brushes(
    dictionary: &Ref<ResourceDictionary>,
    context: &Rc<XamlIlContext>,
    document: &'static DocumentInfo,
    rows: &'static [DynamicBrushRow],
) -> Result<(), XamlLoadError> {
    compact::add_rows(dictionary, context, document, rows)
}

/// The build of a brush whose colour is `{DynamicResource key}`: the context of the build, the
/// brush on the parent stack while its colour is bound ([`bind_dynamic_resource`] at the value
/// position of the row), as the build function of generated code makes them. A failed binding
/// returns with the brush still on the stack of that context, as there.
fn build_dynamic_brush(place: &Place, document: &DocumentInfo, row: &DynamicBrushRow) -> Result<MarkupValue, XamlLoadError> {
    place.build_with(|service_provider| {
        let context = deferred_context(service_provider, &row_document(document, row.namespaces));
        let brush = SolidColorBrush::new();
        context.push_parent(to_value(brush.clone()));
        bind_dynamic_resource(
            &context,
            brush.upcast_ref::<FerroObject>(),
            SolidColorBrush::color_property(),
            row.color_key,
            row.value_line,
            row.value_position,
        )?;
        context.pop_parent();
        Ok(to_value(brush.clone()))
    })
}

/// Adds the brushes whose colour is a static resource `rows` to `dictionary`, in order, each as
/// deferred content created with `context` that builds `build_static_brush`; the first
/// failure is the error.
#[inline(never)]
pub fn add_static_brushes(
    dictionary: &Ref<ResourceDictionary>,
    context: &Rc<XamlIlContext>,
    document: &'static DocumentInfo,
    rows: &'static [StaticBrushRow],
) -> Result<(), XamlLoadError> {
    compact::add_rows(dictionary, context, document, rows)
}

/// The build of a brush whose colour is `{StaticResource key}`: the brush and the resource (a
/// brush is neither a place resources are looked up in nor one that is waited for, so it is the
/// resource of the place), then the setter chosen at run time from the value (the unset marker
/// clears the colour, a binding is bound, a colour is set, anything else is the error of no
/// setter), all at the value position of the row: the errors of the build function of generated
/// code, in the same order.
fn build_static_brush(place: &Place, _document: &DocumentInfo, row: &StaticBrushRow) -> Result<MarkupValue, XamlLoadError> {
    let (line, position) = (row.value_line, row.value_position);
    let brush = SolidColorBrush::new();
    let value = place.resource(row.color_key, line, position)?;
    if is_instance(&value, markup_handle(<UnsetValueType as MarkupTyped>::MARKUP)) {
        unset_value(brush.upcast_ref::<FerroObject>(), SolidColorBrush::color_property());
    } else if is_instance(&value, markup_handle(<dyn BindingBase as MarkupTyped>::MARKUP)) {
        bind(brush.upcast_ref::<FerroObject>(), SolidColorBrush::color_property(), value.clone(), line, position)?;
    } else if is_instance(&value, markup_handle(<Color as MarkupTyped>::MARKUP)) {
        brush.set_value(
            SolidColorBrush::color_property(),
            exact(value.clone(), "FerroUI.Media.SolidColorBrush.set_Color", 0, line, position)?,
        );
    } else {
        return Err(no_setter("Color", &value, line, position));
    }
    Ok(to_value(brush.clone()))
}

/// [`add_resource_aliases`] of the rows of a packed table (#855): the same additions and builds,
/// in the same order, with the same errors at the same positions.
#[inline(never)]
pub fn add_packed_resource_aliases(
    dictionary: &Ref<ResourceDictionary>,
    context: &Rc<XamlIlContext>,
    document: &'static DocumentInfo,
    rows: &'static PackedRows,
) -> Result<(), XamlLoadError> {
    compact::add_rows(dictionary, context, document, packed::PackedSource::<ResourceAliasRow>::new(rows))
}

/// [`add_literal_brushes`] of the rows of a packed table (#855).
#[inline(never)]
pub fn add_packed_literal_brushes(
    dictionary: &Ref<ResourceDictionary>,
    context: &Rc<XamlIlContext>,
    document: &'static DocumentInfo,
    rows: &'static PackedRows,
) -> Result<(), XamlLoadError> {
    compact::add_rows(dictionary, context, document, packed::PackedSource::<LiteralBrushRow>::new(rows))
}

/// [`add_dynamic_brushes`] of the rows of a packed table (#855).
#[inline(never)]
pub fn add_packed_dynamic_brushes(
    dictionary: &Ref<ResourceDictionary>,
    context: &Rc<XamlIlContext>,
    document: &'static DocumentInfo,
    rows: &'static PackedRows,
) -> Result<(), XamlLoadError> {
    compact::add_rows(dictionary, context, document, packed::PackedSource::<DynamicBrushRow>::new(rows))
}

/// [`add_static_brushes`] of the rows of a packed table (#855).
#[inline(never)]
pub fn add_packed_static_brushes(
    dictionary: &Ref<ResourceDictionary>,
    context: &Rc<XamlIlContext>,
    document: &'static DocumentInfo,
    rows: &'static PackedRows,
) -> Result<(), XamlLoadError> {
    compact::add_rows(dictionary, context, document, packed::PackedSource::<StaticBrushRow>::new(rows))
}

/// `IDictionary.Add(key, value)` of a plain value, as the statement of generated code makes it:
/// the dictionary as its contract (`rt::cast`), the key, the value, then the call; a failure of
/// the cast or of the call is the load error at `line`, `position`. `value` is made after the
/// cast and the key, as the arguments of the statement are evaluated.
#[inline(never)]
fn add_value_row(
    dictionary: &Ref<ResourceDictionary>,
    key: &str,
    value: &dyn Fn() -> MarkupValue,
    line: i32,
    position: i32,
) -> Result<(), XamlLoadError> {
    let target: Rc<dyn IResourceDictionary> = cast(dictionary.clone(), line, position)?;
    let key = string_object(key);
    invoked(<dyn IResourceDictionary>::__markup_Add_0(&target, key, value()), line, position)
}

/// Adds the numbers `rows` to `dictionary`, in order; the first failure is the error.
#[inline(never)]
pub fn add_double_resources(dictionary: &Ref<ResourceDictionary>, rows: &[ValueRow<f64>]) -> Result<(), XamlLoadError> {
    for row in rows {
        add_value_row(dictionary, row.key, &|| to_object(row.value), row.line, row.position)?;
    }
    Ok(())
}

/// Adds the thicknesses `rows` (`Thickness(left, top, right, bottom)`) to `dictionary`, in
/// order; the first failure is the error.
#[inline(never)]
pub fn add_thickness_resources(
    dictionary: &Ref<ResourceDictionary>,
    rows: &[ValueRow<[f64; 4]>],
) -> Result<(), XamlLoadError> {
    for row in rows {
        let [left, top, right, bottom] = row.value;
        add_value_row(dictionary, row.key, &|| to_object(Thickness::__markup_new_3(left, top, right, bottom)), row.line, row.position)?;
    }
    Ok(())
}

/// Adds the corner radii `rows` (`CornerRadius(top_left, top_right, bottom_right,
/// bottom_left)`) to `dictionary`, in order; the first failure is the error.
#[inline(never)]
pub fn add_corner_radius_resources(
    dictionary: &Ref<ResourceDictionary>,
    rows: &[ValueRow<[f64; 4]>],
) -> Result<(), XamlLoadError> {
    for row in rows {
        let [top_left, top_right, bottom_right, bottom_left] = row.value;
        add_value_row(
            dictionary,
            row.key,
            &|| to_object(CornerRadius::__markup_new_3(top_left, top_right, bottom_right, bottom_left)),
            row.line,
            row.position,
        )?;
    }
    Ok(())
}

/// Adds the colours `rows` (`Color.FromUInt32(argb)`) to `dictionary`, in order; the first
/// failure is the error. The colour is made before the dictionary is cast, as generated code
/// holds it in a local before the statement of the addition.
#[inline(never)]
pub fn add_color_resources(dictionary: &Ref<ResourceDictionary>, rows: &[ValueRow<u32>]) -> Result<(), XamlLoadError> {
    for row in rows {
        let color = Color::__markup_FromUInt32_2(row.value);
        add_value_row(dictionary, row.key, &|| to_object(color), row.line, row.position)?;
    }
    Ok(())
}

/// Adds the texts `rows` to `dictionary`, in order; the first failure is the error.
#[inline(never)]
pub fn add_string_resources(
    dictionary: &Ref<ResourceDictionary>,
    rows: &[ValueRow<&'static str>],
) -> Result<(), XamlLoadError> {
    for row in rows {
        add_value_row(dictionary, row.key, &|| string_object(row.value), row.line, row.position)?;
    }
    Ok(())
}

/// [`add_double_resources`] of the rows of a packed table (#855): the same additions, in the same
/// order, with the same errors at the same positions.
#[inline(never)]
pub fn add_packed_double_resources(dictionary: &Ref<ResourceDictionary>, rows: &'static PackedValueRows) -> Result<(), XamlLoadError> {
    rows.each(5, &mut |index, key, line, position, value| {
        let value = rows.number(index, value[0])?;
        add_value_row(dictionary, key, &|| to_object(value), line, position)
    })
}

/// The four numbers of a record of a packed table of thicknesses or corner radii.
fn packed_components(rows: &PackedValueRows, index: usize, value: &[u16]) -> Result<[f64; 4], XamlLoadError> {
    Ok([rows.number(index, value[0])?, rows.number(index, value[1])?, rows.number(index, value[2])?, rows.number(index, value[3])?])
}

/// [`add_thickness_resources`] of the rows of a packed table (#855).
#[inline(never)]
pub fn add_packed_thickness_resources(dictionary: &Ref<ResourceDictionary>, rows: &'static PackedValueRows) -> Result<(), XamlLoadError> {
    rows.each(8, &mut |index, key, line, position, value| {
        let [left, top, right, bottom] = packed_components(rows, index, value)?;
        add_value_row(dictionary, key, &|| to_object(Thickness::__markup_new_3(left, top, right, bottom)), line, position)
    })
}

/// [`add_corner_radius_resources`] of the rows of a packed table (#855).
#[inline(never)]
pub fn add_packed_corner_radius_resources(dictionary: &Ref<ResourceDictionary>, rows: &'static PackedValueRows) -> Result<(), XamlLoadError> {
    rows.each(8, &mut |index, key, line, position, value| {
        let [top_left, top_right, bottom_right, bottom_left] = packed_components(rows, index, value)?;
        add_value_row(dictionary, key, &|| to_object(CornerRadius::__markup_new_3(top_left, top_right, bottom_right, bottom_left)), line, position)
    })
}

/// [`add_color_resources`] of the rows of a packed table (#855). The colour is made before the
/// dictionary is cast, as there.
#[inline(never)]
pub fn add_packed_color_resources(dictionary: &Ref<ResourceDictionary>, rows: &'static PackedValueRows) -> Result<(), XamlLoadError> {
    rows.each(6, &mut |_, key, line, position, value| {
        let color = Color::__markup_FromUInt32_2(u32::from(value[0]) | (u32::from(value[1]) << 16));
        add_value_row(dictionary, key, &|| to_object(color), line, position)
    })
}

/// [`add_string_resources`] of the rows of a packed table (#855).
#[inline(never)]
pub fn add_packed_string_resources(dictionary: &Ref<ResourceDictionary>, rows: &'static PackedValueRows) -> Result<(), XamlLoadError> {
    rows.each(6, &mut |index, key, line, position, value| {
        let text = rows.text(index, value[0], value[1])?;
        add_value_row(dictionary, key, &|| string_object(text), line, position)
    })
}

#[cfg(test)]
#[path = "theme_resources_tests.rs"]
mod tests;
