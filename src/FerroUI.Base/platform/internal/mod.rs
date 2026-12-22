//! Implementation details of the standard asset loader.

mod assembly_descriptor;
mod assembly_descriptor_resolver;
mod asset_descriptor;
mod asset_registry;
mod unmanaged_blob;

#[cfg(any(test, feature = "language-binding"))]
pub use assembly_descriptor::AssetMap;
pub use assembly_descriptor::{AssemblyDescriptor, IAssemblyDescriptor};
pub(crate) use assembly_descriptor_resolver::AssemblyDescriptorResolver;
pub use assembly_descriptor_resolver::IAssemblyDescriptorResolver;
pub use asset_descriptor::EmbeddedAssetDescriptor;
pub use asset_registry::{register_assets, register_manifest_resources};
pub(crate) use asset_registry::{registered_assembly, registered_assembly_names, RegisteredAssembly};
pub(crate) use unmanaged_blob::UnmanagedBlob;
