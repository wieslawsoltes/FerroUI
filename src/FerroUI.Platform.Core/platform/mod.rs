//! Core OS handles, threading interface, runtime platform, dynamic library loader,
//! and optional feature provider contracts.

/// The default FerroUI asset URI scheme (`"ferres"`).
pub const ASSET_SCHEME: &str = "ferres";
/// The built-in font collection URI scheme (`"fonts"`).
pub const FONT_COLLECTION_SCHEME: &str = "fonts";

mod application_info;
mod i_asset_loader;
mod i_optional_feature_provider;
mod i_platform_handle;
mod i_platform_threading_interface;
mod i_runtime_platform;
mod i_scoped_resource;
#[doc(hidden)]
pub mod internal;
#[cfg(not(target_family = "wasm"))]
mod managed_dispatcher_impl;
#[cfg(all(unix, not(target_os = "emscripten")))]
pub mod native_library;
mod platform_handle;
mod standard_asset_loader;
mod standard_runtime_platform;
mod standard_runtime_platform_services;
mod thermal_state;
pub mod unmanaged_blob;

pub use application_info::{
    application_name, is_design_mode, register_application_name_provider, set_application_name, set_is_design_mode,
};
pub use i_asset_loader::{AssetAssembly, AssetStream, IAssetLoader};
pub use i_optional_feature_provider::IOptionalFeatureProvider;
pub use i_platform_handle::{
    default_raw_display_handle, default_raw_window_handle, INativeControlHostDestroyableControlHandle,
    IPlatformHandle, PlatformRawHandle,
};
pub use i_platform_threading_interface::{IPlatformThreadingInterface, PlatformTimerHandle};
pub use i_runtime_platform::{FormFactorType, IRuntimePlatform, RuntimePlatformInfo};
pub use i_scoped_resource::{IScopedResource, ScopedResource};
pub use internal::{register_assets, register_manifest_resources};
#[cfg(not(target_family = "wasm"))]
pub use managed_dispatcher_impl::{IManagedDispatcherInputProvider, ManagedDispatcherImpl};
pub use platform_handle::PlatformHandle;
pub use raw_window_handle;
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub use standard_asset_loader::register_foreign_asset_lookup;
pub use standard_asset_loader::StandardAssetLoader;
pub use standard_runtime_platform::StandardRuntimePlatform;
pub use standard_runtime_platform_services::StandardRuntimePlatformServices;
pub use thermal_state::ThermalState;
pub use unmanaged_blob::UnmanagedBlob;
