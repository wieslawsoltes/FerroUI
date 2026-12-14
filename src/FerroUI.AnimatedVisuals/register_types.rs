//! The type table of this crate: its namespace, its classes and what it states about itself for
//! markup.

use ferroui_base::data::core::ValueTypes;
use ferroui_base::metadata::{
    MarkupAssembly, MarkupType, MarkupTyped, XmlnsDefinition, FERRO_XML_NAMESPACE,
};
use ferroui_base::{StaticType, TypeInfo};

const NAMESPACES: &[(&str, &str)] = &[("ferroui_animated_visuals", "FerroUI.Controls")];

/// What this crate states about itself for markup.
pub static ASSEMBLY: MarkupAssembly = MarkupAssembly {
    name: "FerroUI.AnimatedVisuals",
    crate_name: "ferroui_animated_visuals",
    xmlns_definitions: &[XmlnsDefinition {
        xml_namespace: FERRO_XML_NAMESPACE,
        namespace: "FerroUI.Controls",
    }],
    xmlns_prefixes: &[],
    metadata: &[],
};

const TYPES: &[&TypeInfo] = &[
    <crate::AnimatedVisualPlayer as StaticType>::TYPE,
    <crate::AnimatedIcon as StaticType>::TYPE,
    <crate::AnimatedIconSource as StaticType>::TYPE,
];

const MARKUP_TYPES: &[&MarkupType] = &[
    <dyn crate::IAnimatedVisualSource as MarkupTyped>::MARKUP,
    <crate::LottieVisualSource as MarkupTyped>::MARKUP,
    <crate::AnimatedAcceptVisualSource as MarkupTyped>::MARKUP,
    <crate::AnimatedBackVisualSource as MarkupTyped>::MARKUP,
    <crate::AnimatedChevronDownSmallVisualSource as MarkupTyped>::MARKUP,
    <crate::AnimatedChevronRightDownSmallVisualSource as MarkupTyped>::MARKUP,
    <crate::AnimatedChevronUpDownSmallVisualSource as MarkupTyped>::MARKUP,
    <crate::AnimatedFindVisualSource as MarkupTyped>::MARKUP,
    <crate::AnimatedGlobalNavigationButtonVisualSource as MarkupTyped>::MARKUP,
    <crate::AnimatedSettingsVisualSource as MarkupTyped>::MARKUP,
];

/// Registers the types of this crate for markup, and installs the host that shows WinUI's animated
/// visuals in the `ProgressRing`s of the application.
pub fn register_types() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        ferroui_controls::register_types();
        ferroui_controls::ProgressRing::set_visual_host(&crate::progress_ring_host::HOST);
        TypeInfo::register_namespaces(NAMESPACES);
        TypeInfo::register_table(TYPES);
        MarkupType::register_table(MARKUP_TYPES);
        crate::rust_paths::register_rust_paths();
        MarkupAssembly::register_table(&ASSEMBLY);
        ValueTypes::register_global(crate::markup::register_value_types);
    });
}
