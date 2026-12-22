//! The classes of FerroUI that its model of the API has not: those of the control crates this library has as features. .NET has numbers below
//! 0 for them, and the objects of them the next ones after those of the model. What such a crate has values of, the functions at the end
//! find: without its feature they find nothing.

use crate::managed_object::ManagedObject;
use crate::managed_resources::ValueForm;
use ferroui_base::data::core::ValueTypes;
use ferroui_base::data::BindingError;
use ferroui_base::styling::IStyle;
use ferroui_base::utilities::UriRef;
use ferroui_base::{BoxedValue, TypeInfo};
use ferroui_capi::{ferro_type_id, shim, FerroHandle, FerroStatus, FERRO_TYPE_MISMATCH};
use ferroui_markup_xaml::FerroXamlLoader;
use std::any::{Any, TypeId};
use std::ffi::c_char;
use std::rc::Rc;

/// The class with one of the numbers below 0 `FerroIds` has for them ([`crate::added_types::added_type`]), with its properties.
pub(crate) fn added_type(id: i64) -> Option<&'static TypeInfo> {
    let class = crate::added_types::added_type(id)?;
    is_known(class.name());
    Some(class)
}

/// Has FerroUI find a class by its name, with its properties, when it is one of these: whether it is. Without the feature of its crate a
/// class of the controls stands for it, which is none of them.
pub(crate) fn is_known(name: &str) -> bool {
    let is_one = (1..).map_while(|at| crate::added_types::added_type(-at)).any(|class| class.name() == name && !class.module_path().starts_with("ferroui_controls::"));
    #[cfg(feature = "color-picker")]
    if is_one {
        ferroui_controls_color_picker::register_classes();
    }
    is_one
}

/// The number the objects of a class have that the model has not, by its name; 0 for a name that is none. UI thread only.
///
/// # Safety
/// `name` has `length` bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_type_beside(name: *const c_char, length: i64) -> i64 {
    // SAFETY: the caller's.
    let known = std::str::from_utf8(unsafe { std::slice::from_raw_parts(name.cast(), length as usize) }).is_ok_and(is_known);
    // SAFETY: as above.
    if known { unsafe { ferro_type_id(name, length) } } else { 0 }
}

// ---- documents ---------------------------------------------------------------------------------------------------------

/// The document FerroUI has for one an official package has compiled: that of `avares://Avalonia.<package>/<path>` is
/// `ferres://FerroUI.<package>/<path>`. None for any other address, and for one no crate here has compiled for others.
pub(crate) fn document_of(uri: &str) -> Option<UriRef> {
    const PACKAGES: &str = "avares://Avalonia.";
    let (start, path) = uri.split_at_checked(PACKAGES.len())?;
    if !start.eq_ignore_ascii_case(PACKAGES) {
        return None;
    }
    #[cfg(feature = "color-picker")]
    register_picker_styles();
    let document = UriRef::parse(&format!("ferres://FerroUI.{path}")).ok()?;
    FerroXamlLoader::has_public_compiled_document(&document, None).then_some(document)
}

/// Has the loader know the styles of the color picker. Its table of them has those for the Simple theme too, which a library without
/// that theme does not have.
#[cfg(feature = "color-picker")]
fn register_picker_styles() {
    #[cfg(feature = "themes-simple")]
    ferroui_controls_color_picker::register_types();
    #[cfg(not(feature = "themes-simple"))]
    {
        use ferroui_controls_color_picker::{ColorPickerFluentTheme, ASSEMBLY};
        use ferroui_markup_xaml::xaml_il::runtime::compiled::uri_equals_escaped;
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            ferroui_base::platform::register_assets(ASSEMBLY.name, &[]);
            FerroXamlLoader::register_compiled_xaml_with_documents(
                ASSEMBLY.name,
                |_, uri| Ok(uri_equals_escaped(uri, ColorPickerFluentTheme::DOCUMENT_URI, "").then(|| Rc::new(ColorPickerFluentTheme::new()) as BoxedValue)),
                &[ColorPickerFluentTheme::DOCUMENT_URI],
            );
        });
    }
}

/// Loads the document FerroUI has for one of an official package, which an application includes by its address there: `out` gets the
/// object it has, or 0 for an address without one. UI thread only.
///
/// # Safety
/// `uri` has `length` bytes of UTF-8, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_document(uri: *const c_char, length: i64, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (uri, out) = unsafe { (shim::text(uri, length)?, shim::out(out)?) };
        let Some(document) = document_of(uri) else {
            out.set(0);
            return Ok(());
        };
        let loaded = FerroXamlLoader::try_load_with_service_provider(None, &document, None).map_err(|error| shim::failed_display(&error))?;
        let root = ValueTypes::as_object(&*loaded).ok_or_else(|| shim::fault(FERRO_TYPE_MISMATCH, "the root of the document is a value, not an object"))?;
        out.set(shim::handle(&root)?);
        Ok(())
    })
}

/// The styles the Fluent theme has for the controls of these crates: they come after it.
#[cfg(feature = "color-picker")]
pub(crate) fn fluent_styles() -> Option<Rc<dyn IStyle>> {
    Some(ferroui_controls_color_picker::ColorPickerFluentTheme::new().as_style())
}

/// The styles the Fluent theme has for the controls of these crates: none.
#[cfg(not(feature = "color-picker"))]
pub(crate) fn fluent_styles() -> Option<Rc<dyn IStyle>> {
    None
}

// ---- values -----------------------------------------------------------------------------------------------------------

/// What a property with values of a type takes of .NET, as `slots::kind_beside` says it: 10 for an object FerroUI asks,
/// 11 for a list of colors, 0 for a type no crate here has.
pub(crate) fn kind_of_property(_of: TypeId) -> i32 {
    #[cfg(feature = "color-picker")]
    return crate::managed_palette::kind_of_property(_of);
    #[cfg(not(feature = "color-picker"))]
    0
}

/// The value of an opaque handle for such a property.
pub(crate) fn of_handle(_of: TypeId, _handle: FerroHandle) -> Option<BoxedValue> {
    #[cfg(feature = "color-picker")]
    return crate::managed_palette::of_handle(_of, _handle);
    #[cfg(not(feature = "color-picker"))]
    None
}

/// An object of .NET as a value of such a property.
pub(crate) fn of_object(_of: TypeId, _object: ManagedObject) -> Option<BoxedValue> {
    #[cfg(feature = "color-picker")]
    return crate::managed_palette::of_object(_of, _object);
    #[cfg(not(feature = "color-picker"))]
    None
}

/// Numbers as a value of such a property.
pub(crate) fn of_numbers(_of: TypeId, _numbers: &[f64]) -> Option<BoxedValue> {
    #[cfg(feature = "color-picker")]
    return crate::managed_palette::of_numbers(_of, _numbers);
    #[cfg(not(feature = "color-picker"))]
    None
}

/// Writes the value of such a property for .NET: whether it is one.
pub(crate) fn write(_value: &dyn Any, _form: &mut ValueForm) -> bool {
    #[cfg(feature = "color-picker")]
    return crate::managed_palette::write(_value, _form);
    #[cfg(not(feature = "color-picker"))]
    false
}

/// Converts a value with a converter of these crates, or back: its number comes after those of the controls
/// ([`crate::managed_convert::ferro_avalonia_convert`]), and `_setting` gives what is set of it, by its place.
pub(crate) fn convert(_converter: i32, _is_back: bool, _setting: &dyn Fn(usize) -> f64, _value: Option<&BoxedValue>, _parameter: Option<&BoxedValue>) -> Result<Option<BoxedValue>, BindingError> {
    #[cfg(feature = "color-picker")]
    return crate::managed_palette::convert(_converter, _is_back, _setting, _value, _parameter);
    #[cfg(not(feature = "color-picker"))]
    Err(BindingError::message("The library was built without this converter."))
}
