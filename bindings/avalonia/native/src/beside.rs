//! The classes of FerroUI that its model of the API has not: those of the control crates this library has as features. .NET knows them by
//! their names, and their numbers are the next ones after those of the model.

use ferroui_base::TypeInfo;
use ferroui_capi::ferro_type_id;

#[cfg(feature = "color-picker")]
macro_rules! classes {
    ($($class:path,)*) => {
        &[$((<$class as ferroui_base::StaticType>::TYPE, std::mem::size_of::<<$class as ferroui_base::ObjectType>::VTable>()),)*]
    };
}

/// The classes and the sizes of their virtual tables, as [`crate::table_sizes::SIZES`] has them for the model.
#[cfg(feature = "color-picker")]
pub(crate) static SIZES: &[(&TypeInfo, usize)] = classes!(
    ferroui_controls_color_picker::ColorPicker,
    ferroui_controls_color_picker::ColorView,
    ferroui_controls_color_picker::primitives::ColorPreviewer,
    ferroui_controls_color_picker::primitives::ColorSlider,
    ferroui_controls_color_picker::primitives::ColorSpectrum,
);

#[cfg(not(feature = "color-picker"))]
pub(crate) static SIZES: &[(&TypeInfo, usize)] = &[];

/// Has FerroUI find a class by its name, with its properties, when it is one of these: whether it is.
pub(crate) fn is_known(name: &str) -> bool {
    let is_one = SIZES.iter().any(|(class, _)| class.name() == name);
    #[cfg(feature = "color-picker")]
    if is_one {
        ferroui_controls_color_picker::register_classes();
    }
    is_one
}

/// The number of a class the model has not, by its name; 0 for a name that is none. UI thread only.
///
/// # Safety
/// `name` has `length` bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_type_beside(name: *const u8, length: i32) -> i64 {
    // SAFETY: the caller's.
    let known = std::str::from_utf8(unsafe { std::slice::from_raw_parts(name, length as usize) }).is_ok_and(is_known);
    // SAFETY: as above.
    if known { unsafe { ferro_type_id(name.cast(), length.into()) } } else { 0 }
}
