//! The type table of this crate: its namespaces, its classes and what it
//! states about itself for markup.

use crate::controls::OpenGlControlBase;
use ferroui_base::metadata::{MarkupAssembly, XmlnsDefinition, FERRO_XML_NAMESPACE};
use ferroui_base::TypeInfo;

/// The dotted namespaces of the modules of this crate.
const NAMESPACES: &[(&str, &str)] = &[
    ("ferroui_controls_opengl", "FerroUI.OpenGL"),
    ("ferroui_controls_opengl::controls", "FerroUI.OpenGL.Controls"),
];

/// What this crate states about itself for markup: its assembly name and the
/// namespace the XML namespace of the framework maps to, so documents name the
/// control with no prefix (ground rule 7 of `docs/porting/PORTING-GUIDE.md`).
pub static ASSEMBLY: MarkupAssembly = MarkupAssembly {
    name: "FerroUI.OpenGL",
    crate_name: "ferroui_controls_opengl",
    xmlns_definitions: &[
        XmlnsDefinition { xml_namespace: FERRO_XML_NAMESPACE, namespace: "FerroUI.OpenGL.Controls" },
    ],
    xmlns_prefixes: &[],
    metadata: &[],
};

const TYPES: &[&TypeInfo] = &[
    // FerroUI.OpenGL.Controls
    OpenGlControlBase::TYPE,
];

/// Registers the namespaces, the types and the assembly of this crate (and
/// of the crates it is built on). Cheap and idempotent.
pub fn register_types() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        ferroui_controls::register_types();
        TypeInfo::register_namespaces(NAMESPACES);
        TypeInfo::register_table(TYPES);
        crate::rust_paths::register_rust_paths();
        MarkupAssembly::register_table(&ASSEMBLY);
    });
}
