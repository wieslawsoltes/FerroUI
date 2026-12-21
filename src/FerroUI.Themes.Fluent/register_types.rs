//! The type table of this crate: its namespaces, its classes, what it
//! states about itself for markup, its embedded documents and the loader
//! of the documents with a class.

use crate::accents::SystemAccentColors;
use crate::fluent_theme::{DensityStyle, FluentTheme};
use crate::{ColorPaletteResources, ColorPaletteResourcesCollection};
use ferroui_base::metadata::{MarkupAssembly, XmlnsDefinition, FERRO_XML_NAMESPACE};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::TypeInfo;
use ferroui_markup_xaml::FerroXamlLoader;

/// The dotted namespaces of the modules of this crate.
const NAMESPACES: &[(&str, &str)] = &[
    ("ferroui_themes_fluent", "FerroUI.Themes.Fluent"),
    ("ferroui_themes_fluent::accents", "FerroUI.Themes.Fluent.Internal.Accents"),
];

/// What this crate states about itself for markup: its assembly name and
/// the namespace the XML namespace of the framework maps to.
pub static ASSEMBLY: MarkupAssembly = MarkupAssembly {
    name: "FerroUI.Themes.Fluent",
    crate_name: "ferroui_themes_fluent",
    xmlns_definitions: &[XmlnsDefinition { xml_namespace: FERRO_XML_NAMESPACE, namespace: "FerroUI.Themes.Fluent" }],
    xmlns_prefixes: &[],
    metadata: &[],
};

const TYPES: &[&TypeInfo] = &[
    FluentTheme::TYPE,
    ColorPaletteResources::TYPE,
    ColorPaletteResourcesCollection::TYPE,
    SystemAccentColors::TYPE,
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
        TypeInfo::register_namespaces(NAMESPACES);
        TypeInfo::register_table(TYPES);
        crate::rust_paths::register_rust_paths();
        // `DensityStyle` is declared in ferroui-controls; the theme, whose property it is, registers
        // its nullable form with the tables of the enumeration (docs/binary-size.md, section 10, rule 6;
        // section 4.36).
        ValueTypes::register_global(|| ValueTypes::register_nullable_enum::<DensityStyle>());
        MarkupAssembly::register_table(&ASSEMBLY);
        crate::assets::register();
        FerroXamlLoader::register_compiled_xaml(ASSEMBLY.name, crate::compiled_xaml::try_load);
    });
}
