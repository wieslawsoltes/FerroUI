//! Markup type table registration for `ferroui-spatial-canvas`.

use ferroui_base::metadata::{
    MarkupAssembly, MarkupType, MarkupTyped, XmlnsDefinition, FERRO_XML_NAMESPACE,
};
use ferroui_base::{StaticType, TypeInfo};

const NAMESPACES: &[(&str, &str)] = &[
    ("ferroui_spatial_canvas", "FerroUI.Controls"),
    ("ferroui_spatial_canvas::automation", "FerroUI.Automation.Peers"),
];

/// Markup assembly metadata for `FerroUI.SpatialCanvas`.
pub static ASSEMBLY: MarkupAssembly = MarkupAssembly {
    name: "FerroUI.SpatialCanvas",
    crate_name: "ferroui_spatial_canvas",
    xmlns_definitions: &[XmlnsDefinition {
        xml_namespace: FERRO_XML_NAMESPACE,
        namespace: "FerroUI.Controls",
    }],
    xmlns_prefixes: &[],
    metadata: &[],
};

const TYPES: &[&TypeInfo] = &[
    <crate::SpatialCanvas as StaticType>::TYPE,
    <crate::SpatialMinimap as StaticType>::TYPE,
    <crate::SpatialCanvasAutomationPeer as StaticType>::TYPE,
];

const MARKUP_TYPES: &[&MarkupType] = &[
    <crate::GridStyle as MarkupTyped>::MARKUP,
    <crate::GridRenderMode as MarkupTyped>::MARKUP,
    <crate::MarqueeMode as MarkupTyped>::MARKUP,
    <crate::WheelNavigationMode as MarkupTyped>::MARKUP,
];

/// Registers [`crate::SpatialCanvas`], [`crate::SpatialMinimap`],
/// [`crate::SpatialCanvasAutomationPeer`], and their markup enums for XAML and runtime effects.
pub fn register_types() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        ferroui_controls::register_types();
        TypeInfo::register_namespaces(NAMESPACES);
        TypeInfo::register_table(TYPES);
        MarkupType::register_table(MARKUP_TYPES);
        crate::rust_paths::register_rust_paths();
        MarkupAssembly::register_table(&ASSEMBLY);
        let _ = ferroui_base::media::effects::CustomEffectRegistry::register::<
            crate::SpatialGridShaderEffect,
        >();
    });
}
