//! How much space the controls of a theme take: one type for every theme, so that the name is one
//! type in the default XML namespace, and one property for every theme, so that all the code that
//! is generic over the type is in this crate.

use ferroui_base::styling::Styles;
use ferroui_base::{
    ferro_markup_enum, ferro_properties, ferro_property, ferro_static_type, AttachedProperty, FerroObject,
    FerroProperty, FerroPropertyRegistry, StyledProperty, StyledPropertyOptions, TypeInfo,
};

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

/// Holds the `DensityStyle` property of the themes (`FluentTheme`, `MacOSTheme`, `MaterialTheme`,
/// `WinUITheme`): one property, registered here, that each theme registers as its own
/// (`<WinUITheme DensityStyle="Compact"/>`) with [`add_owner`](Self::add_owner) and reads and
/// writes through [`get_density_style`](Self::get_density_style) and
/// [`set_density_style`](Self::set_density_style).
///
/// The functions are not generic: a theme names none of the code that is generic over
/// [`DensityStyle`] (the property, its value conversions and its boxing), which is compiled once,
/// in this crate. A property of each theme compiled that code again in each theme crate, since a
/// build without shared generics compiles a generic instance once per crate that uses it
/// (docs/binary-size.md, section 10, rule 6).
pub struct ThemeDensity;

ferro_static_type!(ThemeDensity);

ferro_properties! { impl ThemeDensity {
    ferro_property!(
        /// Defines the `DensityStyle` property: how much space the controls of a theme take,
        /// `Normal` by default. Registered on each theme class by [`ThemeDensity::add_owner`].
        pub fn density_style_property() -> AttachedProperty<DensityStyle> {
            FerroProperty::register_attached_with::<ThemeDensity, Styles, _>(
                "DensityStyle",
                StyledPropertyOptions::new(DensityStyle::Normal),
            )
        }
    );
} }

impl ThemeDensity {
    /// Registers the `DensityStyle` property on the theme class `owner`, so that markup sets it
    /// as a property of the theme (`<WinUITheme DensityStyle="Compact"/>`). Called by the class
    /// initialisation of the theme.
    #[inline(never)]
    pub fn add_owner(owner: &'static TypeInfo) {
        // As `StyledProperty::add_owner` registers a property on another class.
        let property: &'static StyledProperty<DensityStyle> = Self::density_style_property();
        FerroPropertyRegistry::instance().register(owner, property);
    }

    /// The `DensityStyle` property, out of line: the accessor of each theme returns it
    /// (`WinUITheme::density_style_property`), so that the theme crate does not compile the
    /// registration of the property, which the inlined accessor carries.
    #[inline(never)]
    pub fn theme_property() -> &'static AttachedProperty<DensityStyle> {
        Self::density_style_property()
    }

    /// The `DensityStyle` property, as the untyped property a change names.
    #[inline(never)]
    pub fn property() -> &'static FerroProperty {
        Self::density_style_property().as_property()
    }

    /// The density style of `theme`.
    #[inline(never)]
    pub fn get_density_style(theme: &FerroObject) -> DensityStyle {
        theme.get_value(Self::density_style_property())
    }

    /// Sets the density style of `theme`; a change raises the property changed handlers of the
    /// theme with [`property`](Self::property).
    #[inline(never)]
    pub fn set_density_style(theme: &FerroObject, value: DensityStyle) {
        theme.set_value(Self::density_style_property(), value);
    }
}
