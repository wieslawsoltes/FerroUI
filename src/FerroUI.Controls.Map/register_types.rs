//! The type table of this crate: its namespace, its classes and what it states about itself for
//! markup.

use ferroui_base::metadata::{
    MarkupAssembly, MarkupType, MarkupTyped, XmlnsDefinition, FERRO_XML_NAMESPACE,
};
use ferroui_base::{StaticType, TypeInfo};

const NAMESPACES: &[(&str, &str)] = &[
    ("ferroui_controls_map", "FerroUI.Controls"),
    ("ferroui_controls_map::automation", "FerroUI.Automation.Peers"),
];

/// What this crate states about itself for markup.
pub static ASSEMBLY: MarkupAssembly = MarkupAssembly {
    name: "FerroUI.Controls.Map",
    crate_name: "ferroui_controls_map",
    xmlns_definitions: &[XmlnsDefinition {
        xml_namespace: FERRO_XML_NAMESPACE,
        namespace: "FerroUI.Controls",
    }],
    xmlns_prefixes: &[],
    metadata: &[],
};

const TYPES: &[&TypeInfo] = &[
    <crate::MapControl as StaticType>::TYPE,
    <crate::MapControlAutomationPeer as StaticType>::TYPE,
];

/// The markup types of this crate besides its classes.
const MARKUP_TYPES: &[&MarkupType] = &[<crate::MapInteractionMode as MarkupTyped>::MARKUP];

/// Registers the types of this crate for markup.
pub fn register_types() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        ferroui_controls::register_types();
        TypeInfo::register_namespaces(NAMESPACES);
        TypeInfo::register_table(TYPES);
        MarkupType::register_table(MARKUP_TYPES);
        crate::rust_paths::register_rust_paths();
        MarkupAssembly::register_table(&ASSEMBLY);
    });
}
