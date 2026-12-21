use crate::controls::recycling::{ControlRecycling, ControlRecyclingDataTemplate};
use ferroui_base::metadata::MarkupAssembly;
use ferroui_base::{StaticType, TypeInfo};
const NAMESPACES: &[(&str, &str)] =
    &[("ferrodock::controls::recycling", "FerroUI.Controls.Recycling")];
ferroui_base::ferro_rust_paths! {classes:[crate::controls::recycling::ControlRecycling,crate::controls::recycling::ControlRecyclingDataTemplate],types:[],contracts:[],generics:[],generic_contracts:[]}
/// Registers native recycling classes and their metadata with the shared framework.
pub fn register_types() {
    ferroui_controls::register_types();
    crate::model::recycling::register_types();
    ferrodock_model::runtime::register_value_type::<ferroui_base::Ref<ferroui_controls::Control>>();
    TypeInfo::register_namespaces(NAMESPACES);
    TypeInfo::register_table(&[
        <ControlRecycling as StaticType>::TYPE,
        <ControlRecyclingDataTemplate as StaticType>::TYPE,
    ]);
    register_rust_paths();
    MarkupAssembly::register_table(&crate::ASSEMBLY);
}
