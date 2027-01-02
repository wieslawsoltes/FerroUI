//! The type table of this crate: its namespace, its classes, and what it states about itself for
//! markup.

use ferroui_base::metadata::{MarkupAssembly, XmlnsDefinition, FERRO_XML_NAMESPACE};
use ferroui_base::{StaticType, TypeInfo};

const NAMESPACES: &[(&str, &str)] = &[("ferroui_controls_office", "FerroUI.Controls")];

/// What this crate states about itself for markup: its types are in the default XML namespace.
pub static ASSEMBLY: MarkupAssembly = MarkupAssembly {
    name: "FerroUI.Controls.Office",
    crate_name: "ferroui_controls_office",
    xmlns_definitions: &[XmlnsDefinition { xml_namespace: FERRO_XML_NAMESPACE, namespace: "FerroUI.Controls" }],
    xmlns_prefixes: &[],
    metadata: &[],
};

const TYPES: &[&TypeInfo] = &[
    <crate::ColorButton as StaticType>::TYPE,
    <crate::ColorPalette as StaticType>::TYPE,
    <crate::DiagramOutline as StaticType>::TYPE,
    <crate::FontBox as StaticType>::TYPE,
    <crate::FontSizeBox as StaticType>::TYPE,
    <crate::GradientBar as StaticType>::TYPE,
    <crate::OfficeIcon as StaticType>::TYPE,
    <crate::ShapeGallery as StaticType>::TYPE,
    <crate::TableSizePicker as StaticType>::TYPE,
    <crate::TileGallery as StaticType>::TYPE,
    <crate::TileView as StaticType>::TYPE,
];

/// Registers the types of this crate for markup. Cheap and idempotent.
pub fn register_types() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        ferroui_controls_color_picker::register_types();
        ferroui_controls::register_types();
        TypeInfo::register_namespaces(NAMESPACES);
        TypeInfo::register_table(TYPES);
        crate::rust_paths::register_rust_paths();
        MarkupAssembly::register_table(&ASSEMBLY);
    });
}
