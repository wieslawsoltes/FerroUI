//! Type registration table for `ferroui-controls-virtual-image`.

use ferroui_base::metadata::{MarkupAssembly, MarkupType, MarkupTyped, XmlnsDefinition, FERRO_XML_NAMESPACE};
use ferroui_base::{StaticType, TypeInfo};

const NAMESPACES: &[(&str, &str)] = &[("ferroui_controls_virtual_image", "FerroUI.Controls")];

/// Markup assembly metadata for `FerroUI.Controls.VirtualImage`.
pub static ASSEMBLY: MarkupAssembly = MarkupAssembly {
    name: "FerroUI.Controls.VirtualImage",
    crate_name: "ferroui_controls_virtual_image",
    xmlns_definitions: &[XmlnsDefinition {
        xml_namespace: FERRO_XML_NAMESPACE,
        namespace: "FerroUI.Controls",
    }],
    xmlns_prefixes: &[],
    metadata: &[],
};

const TYPES: &[&TypeInfo] = &[
    <crate::VirtualImage as StaticType>::TYPE,
    <crate::VirtualImageLoader as StaticType>::TYPE,
    <crate::VirtualImageBrushLoader as StaticType>::TYPE,
];

const MARKUP_TYPES: &[&MarkupType] = &[
    <crate::ImageLoadPriority as MarkupTyped>::MARKUP,
    <crate::ImageLoadState as MarkupTyped>::MARKUP,
];

/// Registers [`crate::VirtualImage`], [`crate::VirtualImageLoader`],
/// [`crate::VirtualImageBrushLoader`], and their enums for XAML and attaches property handlers.
pub fn register_types() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        ferroui_controls::register_types();
        TypeInfo::register_namespaces(NAMESPACES);
        TypeInfo::register_table(TYPES);
        MarkupType::register_table(MARKUP_TYPES);
        crate::rust_paths::register_rust_paths();
        MarkupAssembly::register_table(&ASSEMBLY);
        crate::VirtualImageLoader::ensure_handlers_registered();
        crate::VirtualImageBrushLoader::ensure_handlers_registered();
    });
}
