//! The type table of this crate: its namespaces, its classes, what it states about itself for
//! markup, its embedded assets and its compiled markup.

use ferroui_base::metadata::{MarkupAssembly, XmlnsDefinition, FERRO_XML_NAMESPACE};
use ferroui_base::{StaticType, TypeInfo};

const NAMESPACES: &[(&str, &str)] =
    &[("ferroui_controls_wizard", "FerroUI.Controls"), ("ferroui_controls_wizard::wizard_parts", "FerroUI.Controls.Primitives")];

/// What this crate states about itself for markup: its types, the parts among them, are in the
/// default XML namespace.
pub static ASSEMBLY: MarkupAssembly = MarkupAssembly {
    name: "FerroUI.Controls.Wizard",
    crate_name: "ferroui_controls_wizard",
    xmlns_definitions: &[
        XmlnsDefinition { xml_namespace: FERRO_XML_NAMESPACE, namespace: "FerroUI.Controls" },
        XmlnsDefinition { xml_namespace: FERRO_XML_NAMESPACE, namespace: "FerroUI.Controls.Primitives" },
    ],
    xmlns_prefixes: &[],
    metadata: &[],
};

const TYPES: &[&TypeInfo] = &[
    <crate::Wizard as StaticType>::TYPE,
    <crate::primitives::WizardHeader as StaticType>::TYPE,
    <crate::primitives::WizardStepView as StaticType>::TYPE,
    <crate::primitives::WizardFooter as StaticType>::TYPE,
];

/// Registers the types of this crate for markup, the theme documents as assets (with the feature
/// `document-assets`) and the loader table of the compiled markup, which answers a load of a theme
/// document by its URI and so links the styles of every theme. An application that constructs
/// its styles in code uses the theme classes of the crate instead, which link one document each.
pub fn register_types() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        register_classes();
        #[cfg(any(test, feature = "document-assets"))]
        crate::assets::register();
        crate::compiled_markup::register();
    });
}

/// What [`register_types`] registers except the assets and the loader table of the compiled
/// markup: what building a compiled document of the crate needs.
pub(crate) fn register_classes() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        ferroui_markup_xaml::register_types();
        ferroui_controls::register_types();
        TypeInfo::register_namespaces(NAMESPACES);
        TypeInfo::register_table(TYPES);
        crate::rust_paths::register_rust_paths();
        MarkupAssembly::register_table(&ASSEMBLY);
        crate::markup::register();
    });
}
