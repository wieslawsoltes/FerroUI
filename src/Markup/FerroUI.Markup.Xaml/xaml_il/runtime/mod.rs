//! The runtime helpers compiled (and interpreted) markup calls, and the
//! contracts of the runtime context of a document.

mod binding_program;
pub mod compiled;
mod construction;
mod setter_choice;
mod i_ferro_xaml_il_control_template_provider;
mod i_ferro_xaml_il_parent_stack_provider;
mod i_ferro_xaml_il_xml_namespace_info_provider_v1;
mod runtime_list;
mod theme_resources;
mod theme_styles;
mod theme_units;
mod theme_run_program;
mod xaml_il_context;
mod xaml_il_parent_stack_provider_wrapper;
mod xaml_il_runtime_helpers;

pub use i_ferro_xaml_il_control_template_provider::IFerroXamlIlControlTemplateProvider;
pub use i_ferro_xaml_il_parent_stack_provider::{
    IFerroXamlIlEagerParentStackProvider, IFerroXamlIlParentStackProvider,
};
pub use i_ferro_xaml_il_xml_namespace_info_provider_v1::{
    FerroXamlIlXmlNamespaceInfo, IFerroXamlIlXmlNamespaceInfoProvider, XmlNamespaceTypes, XmlNamespaces,
};
pub use runtime_list::{RuntimeList, RuntimeListElement};
pub(crate) use xaml_il_parent_stack_provider_wrapper::XamlIlParentStackProviderWrapper;
pub use xaml_il_runtime_helpers::{
    DeferredContent, DeferredContentBuilder, DeferredResult, RuntimePlatformNotRegistered,
    XamlIlRuntimeHelpers,
};
#[cfg(all(feature = "hot-reload", debug_assertions))]
pub use xaml_il_runtime_helpers::{DeferredContentRebase, DeferredContentReloadScope};

pub(crate) use xaml_il_context::ResourcePlace;
pub use xaml_il_context::{
    FerroXamlIlContextNameScopeField, FrameworkContextServices, IStaticServiceProvider,
    IXamlIlContextServices, XamlIlContext, XamlIlContextDefinition, XamlIlContextService,
    XamlStaticProviderScope,
};

#[cfg(test)]
mod compiled_tests;
#[cfg(test)]
mod xaml_il_runtime_helpers_tests;
