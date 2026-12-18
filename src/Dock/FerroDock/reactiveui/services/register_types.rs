//! Native class and namespace discovery for derived markup views.
use crate::reactiveui::services::controls::DockReactiveUserControlBase;
use ferroui_base::metadata::MarkupAssembly;
use ferroui_base::{StaticType, TypeInfo};
const NAMESPACES: &[(&str, &str)] = &[(
    "ferrodock::reactiveui::services::controls",
    "FerroDock.Model.ReactiveUI.Services.Ferro.Controls",
)];
ferroui_base::ferro_rust_paths! {
    classes: [crate::reactiveui::services::controls::DockReactiveUserControlBase],
    types: [], contracts: [], generics: [], generic_contracts: [],
}

/// Registers the shared framework and this library's immutable type descriptor.
/// Class metadata intentionally exposes no default constructor for the abstract base.
pub fn register_types() {
    ferroui_reactiveui_controls::register_types();
    TypeInfo::register_namespaces(NAMESPACES);
    TypeInfo::register_table(&[<DockReactiveUserControlBase as StaticType>::TYPE]);
    register_rust_paths();
    MarkupAssembly::register_table(&crate::ASSEMBLY);
}
