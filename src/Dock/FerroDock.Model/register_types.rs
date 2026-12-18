use crate::markup_extension::{LoadExtension, ReferenceExtension};
use ferroui_base::metadata::{
    MarkupAssembly, MarkupType, MarkupTyped, XmlnsDefinition, FERRO_XML_NAMESPACE,
};
/// The markup assembly of the crate: the `Load` and `Reference` markup extensions, in the default
/// XML namespace (CLR namespace `FerroUI.MarkupExtension`, as the original). The docking model has
/// no markup of its own; its metadata is in `ferrodock` (module `model`).
pub static ASSEMBLY: MarkupAssembly = MarkupAssembly {
    name: "FerroDock.Model",
    crate_name: "ferrodock_model",
    xmlns_definitions: &[XmlnsDefinition {
        xml_namespace: FERRO_XML_NAMESPACE,
        namespace: "FerroUI.MarkupExtension",
    }],
    xmlns_prefixes: &[],
    metadata: &[],
};
ferroui_base::ferro_rust_paths! {classes:[],types:[crate::markup_extension::LoadExtension,crate::markup_extension::ReferenceExtension],contracts:[],generics:[],generic_contracts:[]}
/// Registers the markup types of the crate (the `Load` and `Reference` markup extensions) and its
/// assembly.
pub fn register_types() {
    ferroui_markup_xaml::register_types();
    register_rust_paths();
    MarkupType::register_table(&[LoadExtension::MARKUP, ReferenceExtension::MARKUP]);
    MarkupAssembly::register_table(&ASSEMBLY);
}
