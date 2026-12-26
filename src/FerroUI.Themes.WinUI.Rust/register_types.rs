//! The type table of this crate: its namespaces, its classes, what it
//! states about itself for markup, its embedded documents and the loader
//! of the documents with a class.

use crate::accents::{SystemAccentColors, SystemColors};
use crate::converters::{CornerRadiusToThicknessConverter, CornerRadiusToThicknessConverterKind};
use crate::primitives::{InfoBarPanel, TabViewEqualWidthPanel};
use crate::winui_theme::{DensityStyle, WinUITheme};
use ferroui_base::data::converters::IValueConverter;
use ferroui_base::data::core::ValueTypes;
use ferroui_base::metadata::{MarkupAssembly, MarkupType, MarkupTyped};
use ferroui_base::TypeInfo;
use ferroui_markup_xaml::FerroXamlLoader;
use std::rc::Rc;

/// The dotted namespaces of the modules of this crate.
const NAMESPACES: &[(&str, &str)] = &[
    ("ferroui_themes_winui_rust", "FerroUI.Themes.WinUI.Rust"),
    ("ferroui_themes_winui_rust::accents", "FerroUI.Themes.WinUI.Rust.Internal.Accents"),
    ("ferroui_themes_winui_rust::converters", "FerroUI.Themes.WinUI.Rust.Internal.Converters"),
    ("ferroui_themes_winui_rust::primitives", "FerroUI.Themes.WinUI.Rust.Internal.Primitives"),
];

/// What this crate states about itself for markup: its assembly name. The standalone Rust WinUI
/// theme stays out of the default XML namespace so `WinUITheme` remains unambiguous with
/// `FerroUI.Themes.WinUI`; markup references it explicitly via `using:FerroUI.Themes.WinUI.Rust`.
pub static ASSEMBLY: MarkupAssembly = MarkupAssembly {
    name: "FerroUI.Themes.WinUI.Rust",
    crate_name: "ferroui_themes_winui_rust",
    xmlns_definitions: &[],
    xmlns_prefixes: &[],
    metadata: &[],
};

const TYPES: &[&TypeInfo] =
    &[WinUITheme::TYPE, SystemAccentColors::TYPE, SystemColors::TYPE, InfoBarPanel::TYPE, TabViewEqualWidthPanel::TYPE];

const MARKUP_TYPES: &[&MarkupType] = &[
    <CornerRadiusToThicknessConverter as MarkupTyped>::MARKUP,
    <CornerRadiusToThicknessConverterKind as MarkupTyped>::MARKUP,
];

/// Registers the namespaces, the types, the assembly, the embedded
/// documents and the document loader of this crate (and of the crates it is
/// built on). Cheap and idempotent.
pub fn register_types() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        ferroui_markup_xaml::register_types();
        #[cfg(feature = "dialogs")]
        ferroui_dialogs::register_types();
        #[cfg(feature = "media-controls")]
        {
            ferroui_media_camera_controls::register_types();
            ferroui_media_video_controls::register_types();
        }
        TypeInfo::register_namespaces(NAMESPACES);
        TypeInfo::register_table(TYPES);
        crate::rust_paths::register_rust_paths();
        MarkupType::register_table(MARKUP_TYPES);
        ValueTypes::register_global(register_value_types);
        MarkupAssembly::register_table(&ASSEMBLY);
        crate::assets::register();
        FerroXamlLoader::register_compiled_xaml(ASSEMBLY.name, crate::compiled_xaml::try_load);
    });
}

/// What the untyped value conversions must know about the types of this crate: the nullable
/// forms of the enumerations and of the converter, and the converter as its contract.
fn register_value_types() {
    // `DensityStyle` is declared in ferroui-controls; the theme, whose property it is, registers
    // its nullable form with the tables of the enumeration (docs/binary-size.md, section 10, rule 6;
    // section 4.36).
    ValueTypes::register_nullable_enum::<DensityStyle>();
    ValueTypes::register_nullable_enum::<CornerRadiusToThicknessConverterKind>();
    ValueTypes::register_nullable::<Rc<CornerRadiusToThicknessConverter>>();
    ValueTypes::register_cast::<Rc<CornerRadiusToThicknessConverter>, Rc<dyn IValueConverter>>(|c| c.clone());
}
