//! Control-related base types that live in the base library: style classes,
//! name scopes and resources.

mod child_name_scope;
mod classes;
mod i_deferred_content;
mod i_name_scope;
mod i_resource_dictionary;
mod i_resource_host;
mod i_resource_node;
mod i_resource_provider;
mod i_theme_variant_provider;
mod name_scope;
mod name_scope_extensions;
mod name_scope_locator;
mod pseudo_classes_extensions;
mod resource_dictionary;
mod resource_key;
mod resource_node_extensions;
mod resource_provider;
pub(crate) mod shared_lookups;
#[doc(hidden)]
pub mod resource_preview;
mod resources_changed_event_args;
mod theme_resource_key;

pub use child_name_scope::ChildNameScope;
pub(crate) use classes::{ClassChange, IClassesChangedListener};
pub use classes::{Classes, IPseudoClasses};
pub use i_deferred_content::{DeferredContentFailed, DeferredResourceGroup, IDeferredContent, IDeferredResourceGroup};
pub use i_name_scope::{INameScope, NameScopeError, NameScopeRef, NameScopeValueError};
pub use i_resource_dictionary::IResourceDictionary;
pub use i_resource_host::{IResourceHost, ResourceHostRef, WeakResourceHost};
pub use i_resource_node::{IResourceNode, ResourceValue};
pub use i_resource_provider::{resource_provider_ptr_eq, IResourceProvider};
pub use i_theme_variant_provider::IThemeVariantProvider;
pub use name_scope::NameScope;
pub use name_scope_extensions::NameScopeExtensions;
pub use name_scope_locator::NameScopeLocator;
pub use resource_dictionary::ResourceDictionary;
#[cfg(all(debug_assertions, feature = "hot-reload"))]
pub use resource_dictionary::{ResourceDictionaryChange, ResourceDictionaryOwnership};
pub use resource_key::{ResourceKey, ResourceKeyObject};
#[doc(hidden)]
pub use theme_resource_key::{check_theme_keys, ThemeKeyEntry, ThemeKeyReport};
pub use theme_resource_key::ThemeResourceKey;
pub use resource_node_extensions::{get_floating_resource_observable, ResourceConverter};
#[doc(hidden)]
pub use shared_lookups::{convert_for_target, resource_answers_version};
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub use shared_lookups::{element_answers_changed, element_answers_version, note_shared_answer, resource_answers_changed};
pub use resource_provider::{ResourceProvider, ResourceProviderImpl, ResourceProviderImplExt, ResourceProviderVTable};
pub use resources_changed_event_args::ResourcesChangedEventArgs;

#[cfg(test)]
mod resource_tests;

#[cfg(all(debug_assertions, feature = "hot-reload"))]
#[doc(hidden)]
pub mod resource_provenance;
