//! How much space the controls of a theme take: one type for every theme, so that the name is one
//! type in the default XML namespace, and the code that is generic over the type compiled in this
//! crate only.

use ferroui_base::{ferro_markup_enum, DirectAccessors, DirectPropertyBase, FerroObject, FerroProperty};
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

/// Registers and sets the `DensityStyle` property of the themes (`FluentTheme`, `MacOSTheme`,
/// `MaterialTheme`, `WinUITheme`).
///
/// Each theme declares the property as a direct property of its own class
/// (`<WinUITheme DensityStyle="Compact"/>`), with the value in a field of the theme, and registers
/// and sets it through these functions. They are not generic: the code that is generic over
/// [`DensityStyle`] (the routes of the property, its metadata, the boxing of its values and the
/// raising of its changes) is compiled once, in this crate, which also compiles the markup of the
/// type. A theme that registered the property itself compiled that code again in the theme crate,
/// since a build without shared generics compiles a generic instance once per crate that uses it
/// (docs/binary-size.md, section 10, rule 6).
pub struct ThemeDensity;

impl ThemeDensity {
    /// Registers the `DensityStyle` property (`Normal` by default) on the theme class of
    /// `accessors`, whose getter and setter read and write the field of the theme. Called by the
    /// accessor of the property of the theme (`WinUITheme::density_style_property`).
    #[inline(never)]
    pub fn register_property(accessors: DirectAccessors<DensityStyle>) -> &'static DirectPropertyBase<DensityStyle> {
        FerroProperty::register_direct_erased("DensityStyle", accessors, DensityStyle::Normal)
    }

    /// Sets `field`, the density style of `theme`, to `value`, and raises the change of `property`
    /// (the `DensityStyle` property of the theme) when the value changes. Called by the setter of
    /// the theme (`WinUITheme::set_density_style`).
    #[inline(never)]
    pub fn set_density_style(
        theme: &FerroObject,
        property: &'static DirectPropertyBase<DensityStyle>,
        field: &Cell<DensityStyle>,
        value: DensityStyle,
    ) {
        theme.set_and_raise_cell(property, field, value);
    }
}
