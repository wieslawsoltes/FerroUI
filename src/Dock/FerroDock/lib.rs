#![recursion_limit = "512"]
//! FerroDock: the docking controls of FerroUI, over the model of `ferrodock-model`.
//!
//! | Module | What it has |
//! | --- | --- |
//! | [`controls`] | The docking controls (`DockControl`, `RootDockControl`, the tab strips, the host windows, the overlays), with the proportional stack panel, deferred content and control recycling |
//! | [`model`] | The markup metadata of the model of `ferrodock-model` (its interfaces, enumerations and factories) |
//! | [`settings`] | `DockSettings` and the attached docking properties (`DockProperties`) |
//! | [`themes`] | The theme managers, and the themes of the features `fluent`, `simple` and `browser` |
//! | [`diagnostics`] | The events of the dock controller, and the inspector views of the feature `diagnostics` |
//! | `reactiveui` | The markup metadata of the ReactiveUI models of `ferrodock-model-reactiveui` and their controls (feature `reactiveui`) |
//!
//! [`register_types()`] registers the types of the crate and its compiled markup; the markup assembly
//! is `FerroDock` ([`ASSEMBLY`]), and every type is in the default XML namespace.
//!
//! # Features
//!
//! | Feature | What it adds |
//! | --- | --- |
//! | `fluent` (default) | The Fluent docking theme (`themes::fluent::DockFluentTheme`) |
//! | `simple` | The Simple docking theme (`themes::simple::DockSimpleTheme`) |
//! | `browser` | The browser tab theme (`themes::browser::BrowserTabTheme`), over the Fluent theme |
//! | `diagnostics` | The inspector views and the debug overlays (`diagnostics::controls`) |
//! | `reactiveui` | The module `reactiveui`, for the models of `ferrodock-model-reactiveui` |
//!
//! A theme that is not enabled leaves its markup out of the build.

// The documents the build compiles name the types of the crate by their paths from the root of
// the crate, `ferrodock::..`.
extern crate self as ferrodock;

pub mod controls;
mod register_types;
pub use register_types::ASSEMBLY;

/// Registers the types of the crate with the type system of the framework, for markup and for
/// lookups by name, with its compiled markup and its markup assembly: the docking controls, the
/// model metadata, the settings, the proportional stack panel, deferred content and recycling, and
/// what the enabled features add (the ReactiveUI metadata, the themes, the inspector views). Each
/// module registers what it is built on first, as the crates the crate was made of did.
pub fn register_types() {
    register_types::register_controls();
    controls::proportional_stack_panel::register_types();
    #[cfg(feature = "reactiveui")]
    {
        reactiveui::register_types();
        reactiveui::services::register_types();
    }
    #[cfg(feature = "fluent")]
    themes::fluent::register_types();
    #[cfg(feature = "simple")]
    themes::simple::register_types();
    #[cfg(feature = "browser")]
    themes::browser::register_types();
    #[cfg(feature = "diagnostics")]
    diagnostics::register_types();
}

/// The markup metadata of the framework-independent model of `ferrodock-model`: its interfaces,
/// enumerations, factories and events, in the namespaces `FerroDock.Model.*`.
pub mod model;
/// The settings of docking and the attached docking properties.
pub mod settings;
/// The markup metadata of the ReactiveUI docking models of `ferrodock-model-reactiveui`, and the
/// reactive user control of their services.
#[cfg(feature = "reactiveui")]
pub mod reactiveui;

// The compiled markup of the crate: one module per group of documents (build.rs), and
// `compiled_markup` with the asset table and the loader of the crate. The emitter clones Copy
// literals, repeats nullable command setter branches and borrows the context it passes to the
// service provider; the allowances are confined to the generated markup, and handwritten code
// stays checked with -D warnings.
#[allow(clippy::clone_on_copy, clippy::if_same_then_else, clippy::needless_borrow)]
mod generated {
    ferroui_markup_xaml::include_compiled_xaml!();
}
#[doc(hidden)]
pub use generated::*;

mod contract_metadata;
#[doc(hidden)]
pub use contract_metadata::{
    ConfirmationRequestCollectionMetadata, DialogRequestCollectionMetadata, ICommandMetadata,
    IDockBusyServiceMetadata, IDockConfirmationServiceMetadata, IDockDialogServiceMetadata,
    IDockGlobalBusyServiceMetadata, IDockGlobalConfirmationServiceMetadata,
    IDockGlobalDialogServiceMetadata, IVisualTreeLifecycleMetadata,
};

mod request_items;

mod request_metadata;
#[doc(hidden)]
pub use request_metadata::{ConfirmationRequestMetadata, DialogRequestMetadata};

#[doc(hidden)]
pub use contract_metadata::IHostOverlayServicesMetadata;

#[doc(hidden)]
pub use crate::settings::DockOperationMetadata;

#[cfg(test)]
mod enum_metadata_tests;

pub mod behaviors;

mod automation;
pub mod model_projection;

mod internal;
pub mod mutable_items_list;
#[cfg(test)]
mod root_control_tests;

pub mod contract;

#[cfg(test)]
mod dock_target_tests;

pub mod mdi;

/// Reexports needed by original managed model composition macros.
#[doc(hidden)]
pub mod __private {
    pub use crate::controls::recycling::IControlRecyclingIdProvider;
    pub use ferrodock_model::{core::*, BoxedValue};
    pub use ferroui_system::{component_model::INotifyPropertyChanged, events::Event};
}

#[doc(hidden)]
pub use crate::model::IDockItemContainerMetadataDescriptor;

#[cfg(test)]
mod drag_preview_tests;

#[doc(hidden)]
pub use crate::model::IDockableMetadata;

/// Original docking value converters.
pub mod converters;

#[cfg(test)]
mod converter_tests;

#[cfg(test)]
mod selector_tests;
pub mod selectors;

pub mod command_bars;
mod read_only_items;

mod model_items;

#[doc(hidden)]
pub use crate::model::IDockMetadata;

#[doc(hidden)]
pub use crate::model::IDocumentDockMetadata;

#[doc(hidden)]
pub use crate::model::IToolDockMetadata;

#[doc(hidden)]
pub use crate::model::IDockCapabilityPolicyMetadata;

#[doc(hidden)]
pub use crate::model::DockCapabilityPolicyMetadata;

#[doc(hidden)]
pub use crate::model::DockCapabilityOverridesMetadata;

#[doc(hidden)]
pub use crate::model::DockableListMetadata;

mod dock_model_registration;

#[cfg(test)]
mod dock_model_metadata_tests;

#[cfg(test)]
mod capability_converter_tests;

#[doc(hidden)]
pub use crate::model::IRootDockMetadata;

#[doc(hidden)]
pub use crate::model::{FactoryExtensionsMetadata, IFactoryMetadata};

/// The diagnostic events of the dock controller, and the inspector views and debug overlays
/// (feature `diagnostics`).
pub mod diagnostics;

mod services;

#[cfg(test)]
mod host_control_integration_tests;

/// Original native UI commands.
pub mod commands;

// The tests convert the ReactiveUI models.
#[cfg(all(test, feature = "reactiveui"))]
mod theme_converter_tests;

mod dock_dock_metadata;
#[doc(hidden)]
pub use crate::model::IDockDockMetadata;

mod proportional_dock_metadata;
#[doc(hidden)]
pub use crate::model::IProportionalDockMetadata;

mod grid_dock_metadata;
#[doc(hidden)]
pub use crate::model::IGridDockMetadata;

mod stack_dock_metadata;
#[doc(hidden)]
pub use crate::model::IStackDockMetadata;

mod wrap_dock_metadata;
#[doc(hidden)]
pub use crate::model::IWrapDockMetadata;

mod uniform_grid_dock_metadata;
#[doc(hidden)]
pub use crate::model::IUniformGridDockMetadata;

mod split_view_dock_metadata;
#[doc(hidden)]
pub use crate::model::ISplitViewDockMetadata;

mod document_content_metadata;
#[doc(hidden)]
pub use crate::model::IDocumentContentMetadata;

mod tool_content_metadata;
#[doc(hidden)]
pub use crate::model::IToolContentMetadata;

mod global_target_metadata;
#[doc(hidden)]
pub use crate::model::IGlobalTargetMetadata;

#[cfg(test)]
mod layout_converter_tests;

#[cfg(test)]
mod content_contract_metadata_tests;

/// The theme managers and density styles of the docking controls, and the themes (features
/// `fluent`, `simple`, `browser`).
pub mod themes;

#[doc(hidden)]
pub use crate::model::IDockWindowMetadata;

mod splitter_metadata;
#[doc(hidden)]
pub use crate::model::ISplitterMetadata;

mod proportional_dock_splitter_metadata;
#[doc(hidden)]
pub use crate::model::IProportionalDockSplitterMetadata;

mod grid_dock_splitter_metadata;
#[doc(hidden)]
pub use crate::model::IGridDockSplitterMetadata;

#[doc(hidden)]
pub use crate::model::IDocumentTemplateMetadata;

mod document_dock_content_metadata;
#[doc(hidden)]
pub use crate::model::IDocumentDockContentMetadata;

mod tool_metadata;
#[doc(hidden)]
pub use crate::model::IToolMetadata;

mod document_metadata;
#[doc(hidden)]
pub use crate::model::IDocumentMetadata;

mod local_target_metadata;
#[doc(hidden)]
pub use crate::model::ILocalTargetMetadata;
