use super::{EmbeddedAssetDescriptor, RegisteredAssembly};
use crate::platform::AssetAssembly;
use std::collections::HashMap;

/// A dictionary of asset descriptors that enumerates in insertion order.
#[derive(Default)]
pub struct AssetMap {
    order: Vec<String>,
    map: HashMap<String, EmbeddedAssetDescriptor>,
}

impl AssetMap {
    pub fn insert(&mut self, key: String, value: EmbeddedAssetDescriptor) {
        if self.map.insert(key.clone(), value).is_none() {
            self.order.push(key);
        }
    }

    pub fn get(&self, key: &str) -> Option<EmbeddedAssetDescriptor> {
        self.map.get(key).cloned()
    }

    /// The keys, in insertion order.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.order.iter().map(String::as_str)
    }
}

/// Describes the assets of one assembly.
pub trait IAssemblyDescriptor {
    /// The described assembly.
    fn assembly(&self) -> &AssetAssembly;

    /// The embedded resources, by name.
    fn resources(&self) -> Option<&AssetMap>;

    /// The assets addressed through the asset scheme, by rooted path.
    fn ferro_resources(&self) -> Option<&AssetMap>;

    /// The name of the assembly.
    fn name(&self) -> Option<&str>;

    /// What the binding of another language knows its assembly by, null for one of FerroUI.
    #[cfg(feature = "language-binding")]
    fn object(&self) -> *mut std::ffi::c_void {
        std::ptr::null_mut()
    }
}

/// The tables of an assembly, made once of what it has.
pub struct AssemblyDescriptor {
    assembly: AssetAssembly,
    resources: Option<AssetMap>,
    ferro_resources: Option<AssetMap>,
    name: Option<String>,
}

impl AssemblyDescriptor {
    /// Describes what the assembly has registered so far.
    pub fn new(assembly: &AssetAssembly) -> Self {
        let registered = super::registered_assembly(assembly.name())
            .unwrap_or_else(|| RegisteredAssembly { name: assembly.name().to_owned(), ..Default::default() });

        Self::of(assembly, registered.manifest_resources, registered.assets)
    }

    /// Describes an assembly that has these resources by name and these assets by path, which has a `/` before it here.
    pub fn of(assembly: &AssetAssembly, resources: Vec<(String, &'static [u8])>, assets: Option<Vec<(String, &'static [u8])>>) -> Self {
        let map = |entries: Vec<(String, &'static [u8])>| {
            let mut map = AssetMap::default();
            for (key, bytes) in entries {
                map.insert(key, EmbeddedAssetDescriptor::new(assembly.clone(), bytes));
            }
            map
        };
        Self {
            assembly: assembly.clone(),
            resources: Some(map(resources)),
            ferro_resources: assets.map(|assets| map(assets.into_iter().map(|(path, bytes)| (Self::get_path_rooted(path), bytes)).collect())),
            name: Some(assembly.name().to_owned()),
        }
    }

    fn get_path_rooted(path: String) -> String {
        if path.starts_with('/') {
            path
        } else {
            format!("/{path}")
        }
    }
}

impl IAssemblyDescriptor for AssemblyDescriptor {
    fn assembly(&self) -> &AssetAssembly {
        &self.assembly
    }

    fn resources(&self) -> Option<&AssetMap> {
        self.resources.as_ref()
    }

    fn ferro_resources(&self) -> Option<&AssetMap> {
        self.ferro_resources.as_ref()
    }

    fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
}
