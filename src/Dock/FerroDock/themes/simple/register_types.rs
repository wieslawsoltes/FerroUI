//! Theme assembly and compiled markup registration.
use crate::themes::simple::DockSimpleTheme;
use ferroui_base::metadata::MarkupAssembly;
use ferroui_base::TypeInfo;
const NAMESPACES: &[(&str, &str)] = &[(
    "ferrodock::themes::simple::dock_simple_theme",
    "FerroDock.Ferro.Themes.Simple",
)];
ferroui_base::ferro_rust_paths! {classes:[crate::themes::simple::DockSimpleTheme],types:[],contracts:[],generics:[],generic_contracts:[]}
/// Registers native docking types, this theme and its compiled resources.
pub fn register_types() {
    ferroui_markup_xaml::register_types();
    crate::register_types::register_controls();
    TypeInfo::register_namespaces(NAMESPACES);
    TypeInfo::register_table(&[DockSimpleTheme::TYPE]);
    register_rust_paths();
    MarkupAssembly::register_table(&crate::ASSEMBLY);
    crate::compiled_markup::register();
}
