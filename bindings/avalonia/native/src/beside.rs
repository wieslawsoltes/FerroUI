//! The classes of FerroUI that its model of the API has not: those of the control crates this library has as features. .NET has numbers below
//! 0 for them, and the objects of them the next ones after those of the model. What such a crate has besides, for the styles and for the values of
//! its properties, is asked here of those that were offered ([`Controls`]).

use crate::managed_object::ManagedObject;
use crate::managed_resources::ValueForm;
use crate::offered::CONTROLS;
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

/// What a crate of controls that is a feature of this library gives the binding. The shared library offers all it has; a program the library is
/// linked into offers it when it has the assembly with the classes (`ferro_avalonia_offer_controls_<feature>`), and has nothing of the crate else.
pub(crate) struct Controls {
    /// Its class with one of the numbers below 0.
    pub class: fn(i64) -> Option<&'static TypeInfo>,
    /// Has FerroUI know its classes, with their properties.
    pub entered: fn(),
    /// Has the loader know its styles.
    pub styles_entered: fn(),
    /// The styles the Fluent theme has for its controls: they come after it.
    pub fluent_styles: fn() -> Rc<dyn IStyle>,
    /// What a property with values of a type takes of .NET, as `slots::kind_beside` says it: 10 for an object FerroUI asks, 11 for a list of
    /// colors, 0 for a type the crate has not.
    pub kind_of_property: fn(TypeId) -> i32,
    /// The value of an opaque handle for such a property.
    pub of_handle: fn(TypeId, FerroHandle) -> Option<BoxedValue>,
    /// An object of .NET as a value of such a property.
    pub of_object: fn(TypeId, ManagedObject) -> Option<BoxedValue>,
    /// Numbers as a value of such a property.
    pub of_numbers: fn(TypeId, &[f64]) -> Option<BoxedValue>,
    /// Writes the value of such a property for .NET: whether it is one.
    pub write: fn(&dyn Any, &mut ValueForm) -> bool,
    /// Converts a value with a converter of the crate, or back; none where the number is not of the crate.
    pub convert: Convert,
}

/// A converter by its number, whether it converts back, what is set of it by its place, the value and the parameter.
pub(crate) type Convert = fn(i32, bool, &dyn Fn(usize) -> f64, Option<&BoxedValue>, Option<&BoxedValue>) -> Result<Option<BoxedValue>, BindingError>;

/// The class with one of the numbers below 0 `FerroIds` has for them, with its properties: the class above it where it is not there.
pub(crate) fn added_type(id: i64) -> Option<&'static TypeInfo> {
    if let Some(class) = CONTROLS.iter().find_map(|crate_of| (crate_of.class)(id).inspect(|_| (crate_of.entered)())) {
        return Some(class);
    }
    always(id).or_else(|| crate::added_types::above(id))
}

/// The classes that are there without an offer, as they are few.
fn always(_id: i64) -> Option<&'static TypeInfo> {
    #[cfg(feature = "opengl")]
    return crate::added_types::opengl(_id);
    #[cfg(not(feature = "opengl"))]
    None
}

/// Has FerroUI find a class by its name, with its properties, when it is one of these: whether it is.
pub(crate) fn is_known(name: &str) -> bool {
    let has = |class: fn(i64) -> Option<&'static TypeInfo>| (1..=crate::added_types::COUNT).filter_map(|at| class(-at)).any(|class| class.name() == name);
    let offered = CONTROLS.iter().find(|crate_of| has(crate_of.class));
    offered.into_iter().for_each(|crate_of| (crate_of.entered)());
    offered.is_some() || has(always)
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
    CONTROLS.iter().for_each(|crate_of| (crate_of.styles_entered)());
    let document = UriRef::parse(&format!("ferres://FerroUI.{path}")).ok()?;
    FerroXamlLoader::has_public_compiled_document(&document, None).then_some(document)
}

/// Loads the document FerroUI has for one of an official package, which an application includes by its address there: `out` gets the
/// object it has, or 0 for an address without one. UI thread only.
///
/// # Safety
/// `uri` has `length` bytes of UTF-8, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_document(uri: *const c_char, length: i64, out: *mut FerroHandle) -> FerroStatus {
    crate::changes::take_first!();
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
pub(crate) fn fluent_styles() -> impl Iterator<Item = Rc<dyn IStyle>> {
    CONTROLS.iter().map(|crate_of| (crate_of.fluent_styles)())
}

// ---- values -----------------------------------------------------------------------------------------------------------

/// What a property with values of a type takes of .NET ([`Controls::kind_of_property`]), 0 for a type no crate here has.
pub(crate) fn kind_of_property(of: TypeId) -> i32 {
    CONTROLS.iter().map(|crate_of| (crate_of.kind_of_property)(of)).find(|&kind| kind != 0).unwrap_or(0)
}

/// The value of an opaque handle for such a property.
pub(crate) fn of_handle(of: TypeId, handle: FerroHandle) -> Option<BoxedValue> {
    CONTROLS.iter().find_map(|crate_of| (crate_of.of_handle)(of, handle))
}

/// An object of .NET as a value of such a property.
pub(crate) fn of_object(of: TypeId, object: ManagedObject) -> Option<BoxedValue> {
    let crate_of = CONTROLS.iter().find(|crate_of| (crate_of.kind_of_property)(of) != 0)?;
    (crate_of.of_object)(of, object)
}

/// Numbers as a value of such a property.
pub(crate) fn of_numbers(of: TypeId, numbers: &[f64]) -> Option<BoxedValue> {
    CONTROLS.iter().find_map(|crate_of| (crate_of.of_numbers)(of, numbers))
}

/// Writes the value of such a property for .NET: whether it is one.
pub(crate) fn write(value: &dyn Any, form: &mut ValueForm) -> bool {
    CONTROLS.iter().any(|crate_of| (crate_of.write)(value, form))
}

/// Converts a value with a converter of these crates, or back: its number comes after those of the controls
/// ([`crate::managed_convert::ferro_avalonia_convert`]), and `setting` gives what is set of it, by its place.
pub(crate) fn convert(converter: i32, is_back: bool, setting: &dyn Fn(usize) -> f64, value: Option<&BoxedValue>, parameter: Option<&BoxedValue>) -> Result<Option<BoxedValue>, BindingError> {
    let crate_of = CONTROLS.iter().next().ok_or_else(|| BindingError::message("The library was built without this converter."))?;
    (crate_of.convert)(converter, is_back, setting, value, parameter)
}
