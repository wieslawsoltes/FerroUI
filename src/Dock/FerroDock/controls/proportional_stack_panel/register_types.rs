//! Class, namespace and compiled resource registration for this library.
use crate::controls::proportional_stack_panel::{ProportionalStackPanel, ProportionalStackPanelSplitter};
use ferroui_base::metadata::MarkupAssembly;
use ferroui_base::{StaticType, TypeInfo};
const NAMESPACES: &[(&str, &str)] = &[(
    "ferrodock::controls::proportional_stack_panel",
    "FerroDock.Controls.ProportionalStackPanel",
)];
ferroui_base::ferro_rust_paths! {classes:[crate::controls::proportional_stack_panel::ProportionalStackPanel,crate::controls::proportional_stack_panel::ProportionalStackPanelSplitter],types:[],contracts:[],generics:[],generic_contracts:[]}
/// Registers the native classes and the library's compiled splitter resource.
pub fn register_types() {
    ferroui_controls::register_types();
    ferroui_markup_xaml::register_types();
    TypeInfo::register_namespaces(NAMESPACES);
    TypeInfo::register_table(&[
        <ProportionalStackPanel as StaticType>::TYPE,
        <ProportionalStackPanelSplitter as StaticType>::TYPE,
    ]);
    register_rust_paths();
    MarkupAssembly::register_table(&crate::ASSEMBLY);
    crate::compiled_markup::register();
}
