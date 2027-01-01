//! The type table of this crate: its namespace, its classes, what it states about itself for
//! markup, its embedded assets and its compiled markup.

use ferroui_base::metadata::{MarkupAssembly, XmlnsDefinition, FERRO_XML_NAMESPACE};
use ferroui_base::{StaticType, TypeInfo};

const NAMESPACES: &[(&str, &str)] = &[("ferroui_controls_presentation", "FerroUI.Controls")];

/// What this crate states about itself for markup: its types are in the default XML namespace.
pub static ASSEMBLY: MarkupAssembly = MarkupAssembly {
    name: "FerroUI.Controls.Presentation",
    crate_name: "ferroui_controls_presentation",
    xmlns_definitions: &[XmlnsDefinition { xml_namespace: FERRO_XML_NAMESPACE, namespace: "FerroUI.Controls" }],
    xmlns_prefixes: &[],
    metadata: &[],
};

const TYPES: &[&TypeInfo] = &[
    <crate::GradientBar as StaticType>::TYPE,
    <crate::OutlineView as StaticType>::TYPE,
    <crate::PresentationEditor as StaticType>::TYPE,
    <crate::PresentationSearchBar as StaticType>::TYPE,
    <crate::PresenterView as StaticType>::TYPE,
    <crate::ShowInkLayer as StaticType>::TYPE,
    <crate::ShowSurface as StaticType>::TYPE,
    <crate::SlideCanvas as StaticType>::TYPE,
    <crate::SlideEditor as StaticType>::TYPE,
    <crate::SlideList as StaticType>::TYPE,
    <crate::SlideListItem as StaticType>::TYPE,
    <crate::SlideListPanel as StaticType>::TYPE,
    <crate::SlideOverlay as StaticType>::TYPE,
    <crate::SlideRuler as StaticType>::TYPE,
    <crate::SlideSectionHeader as StaticType>::TYPE,
    <crate::SlideShowView as StaticType>::TYPE,
    <crate::SlideSurface as StaticType>::TYPE,
    <crate::SlideView as StaticType>::TYPE,
];

/// Registers the types of this crate for markup, the theme documents as assets (with the feature
/// `document-assets`) and the loader table of its compiled markup. Cheap and idempotent.
///
/// The loader table answers a load of a theme document of the crate by its URI, and so links the
/// build function of every theme document. An application that constructs its styles in code
/// uses the theme classes (`PresentationFluentTheme` and the others), which need no table.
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
/// markup: what building a compiled document of the crate needs, and what markup the run-time
/// loader parses needs to construct the controls. Cheap and idempotent.
pub fn register_classes() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        ferroui_markup_xaml::register_types();
        ferroui_controls::register_types();
        ferroui_controls_office::register_types();
        ferroui_controls_spreadsheet::register_classes();
        TypeInfo::register_namespaces(NAMESPACES);
        TypeInfo::register_table(TYPES);
        crate::rust_paths::register_rust_paths();
        MarkupAssembly::register_table(&ASSEMBLY);
    });
}
