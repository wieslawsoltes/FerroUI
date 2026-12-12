//! Original model assembly identity and UI-only metadata composition.
use ferroui_base::metadata::MarkupAssembly;
ferroui_base::ferro_rust_paths! {
    classes: [],
    types: [crate::reactiveui::reactive_metadata::ReactiveObjectReference,crate::reactiveui::reactive_metadata::ReactiveBaseReference,crate::reactiveui::reactive_metadata::DockableBaseReference,crate::reactiveui::reactive_metadata::DockBaseReference,crate::reactiveui::reactive_metadata::DocumentReference,crate::reactiveui::reactive_metadata::ToolReference,crate::reactiveui::reactive_metadata::DocumentDockReference,crate::reactiveui::reactive_metadata::RootDockReference,crate::reactiveui::reactive_metadata::ToolDockReference,crate::reactiveui::reactive_metadata::ProportionalDockReference,crate::reactiveui::reactive_metadata::StackDockReference,crate::reactiveui::reactive_metadata::GridDockReference,crate::reactiveui::reactive_metadata::DockDockReference,crate::reactiveui::reactive_metadata::WrapDockReference,crate::reactiveui::reactive_metadata::UniformGridDockReference,crate::reactiveui::reactive_metadata::SplitViewDockReference,crate::reactiveui::reactive_metadata::ProportionalDockSplitterReference,crate::reactiveui::reactive_metadata::GridDockSplitterReference,crate::reactiveui::reactive_metadata::DockWindowReference,crate::reactiveui::reactive_metadata::FactoryReference],
    contracts: [], generics: [], generic_contracts: [],
}
/// Registers original model class metadata; applications register controls separately.
pub fn register_types() {
    crate::model::register_types();
    register_rust_paths();
    crate::reactiveui::reactive_metadata::register_reactive_model_classes();
    MarkupAssembly::register_table(&crate::ASSEMBLY);
}
