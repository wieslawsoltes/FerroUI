//! How much space the controls of a theme take: one type for every theme, so that the name is one
//! type in the default XML namespace, with the code of its direct properties compiled in this crate
//! only.

use ferroui_base::{
    ferro_markup_enum, DirectAccessors, DirectPropertyBase, FerroObject, FerroProperty, SharedDirectValue,
};
use std::cell::Cell;

/// How much space the controls of a theme take.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum DensityStyle {
    /// The sizes of the theme.
    #[default]
    Normal,
    /// The compact sizes of the theme.
    Compact,
}

ferro_markup_enum!(DensityStyle { Normal, Compact }, { namespace: "FerroUI.Controls" });

// The `DensityStyle` property of each theme (`FluentTheme`, `MacOSTheme`, `MaterialTheme`,
// `WinUITheme`) is a direct property of the theme class, registered with
// `FerroProperty::register_direct_shared` and set with `set_and_raise_cell_shared`: the code generic
// over `DensityStyle` (the routes of the property, its metadata, the boxing of its values and the
// raising of its changes) is compiled here, once, beside the markup of the type, and not in each
// theme crate (docs/binary-size.md, section 10, rule 6).
impl SharedDirectValue for DensityStyle {
    #[inline(never)]
    fn register_direct_property(
        name: &str,
        accessors: DirectAccessors<Self>,
        unset_value: Self,
    ) -> &'static DirectPropertyBase<Self> {
        FerroProperty::register_direct_erased(name, accessors, unset_value)
    }

    #[inline(never)]
    fn set_direct_cell(
        object: &FerroObject,
        property: &'static DirectPropertyBase<Self>,
        field: &Cell<Self>,
        value: Self,
    ) -> bool {
        object.set_and_raise_cell(property, field, value)
    }
}
