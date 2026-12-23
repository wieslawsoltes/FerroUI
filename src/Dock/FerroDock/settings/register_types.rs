//! Original settings assembly identity and shared native metadata registration.
use crate::settings::*;
use ferroui_base::metadata::{
    MarkupAssembly, MarkupType, MarkupTyped,
};
use ferroui_base::{StaticType, TypeInfo};
const NAMESPACES: &[(&str, &str)] = &[("ferrodock::settings", "FerroDock.Settings")];
ferroui_base::ferro_rust_paths! {classes:[crate::settings::DockProperties],types:[crate::settings::DockSettings,crate::settings::DockSettingsOptions,crate::settings::DockFloatingWindowOwnerPolicy,crate::settings::DockGlobalDockingPreset,crate::settings::DockCommandBarMergingScope,crate::settings::WindowDragDockScope],contracts:[],generics:[],generic_contracts:[]}
/// Registers original settings/property metadata without initializing an application.
pub fn register_types() {
    crate::model::register_types();
    ferroui_controls::register_types();
    TypeInfo::register_namespaces(NAMESPACES);
    TypeInfo::register_table(&[<DockProperties as StaticType>::TYPE]);
    register_rust_paths();
    MarkupType::register_table(&[
        DockSettings::MARKUP,
        DockSettingsOptions::MARKUP,
        DockFloatingWindowOwnerPolicy::MARKUP,
        DockGlobalDockingPreset::MARKUP,
        DockCommandBarMergingScope::MARKUP,
        WindowDragDockScope::MARKUP,
    ]);
    MarkupAssembly::register_table(&crate::ASSEMBLY);
}
