//! The type table of this crate: its namespace, its classes and what it
//! states about itself for markup, so that XAML names `ComponentHost` with
//! no prefix, at run time and to the markup compiler.

use crate::ComponentHost;
use ferroui_base::metadata::{MarkupAssembly, XmlnsDefinition, FERRO_XML_NAMESPACE};
use ferroui_base::TypeInfo;

/// The dotted namespace of the modules of this crate.
const NAMESPACES: &[(&str, &str)] = &[("ferroui_view", "FerroUI.View")];

/// What this crate states about itself for markup: its assembly name and the
/// namespace the XML namespace of the framework maps to.
pub static ASSEMBLY: MarkupAssembly = MarkupAssembly {
    name: "FerroUI.View",
    crate_name: "ferroui_view",
    xmlns_definitions: &[
        XmlnsDefinition { xml_namespace: FERRO_XML_NAMESPACE, namespace: "FerroUI.View" },
    ],
    xmlns_prefixes: &[],
    metadata: &[],
};

const TYPES: &[&TypeInfo] = &[ComponentHost::TYPE];

/// Registers the types of this crate for markup: XAML then names
/// `ComponentHost` with no prefix. Cheap and idempotent.
pub fn register_types() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        TypeInfo::register_namespaces(NAMESPACES);
        TypeInfo::register_table(TYPES);
        crate::rust_paths::register_rust_paths();
        MarkupAssembly::register_table(&ASSEMBLY);
    });
}
