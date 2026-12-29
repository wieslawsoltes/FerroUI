use super::internal::{
    AssemblyDescriptor, AssemblyDescriptorResolver, EmbeddedAssetDescriptor, IAssemblyDescriptor,
    IAssemblyDescriptorResolver,
};
use super::{AssetAssembly, AssetStream, IAssetLoader};
use crate::utilities::{UriExtensions, UriRef};
use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

#[cfg(feature = "language-binding")]
type ForeignAssetLookup = fn(&url::Url, bool) -> Option<Vec<u8>>;

#[cfg(feature = "language-binding")]
static FOREIGN_ASSET_LOOKUP: std::sync::OnceLock<ForeignAssetLookup> = std::sync::OnceLock::new();

/// Registers the foreign language-binding asset lookup callback used by
/// [`StandardAssetLoader`].
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub fn register_foreign_asset_lookup(lookup: ForeignAssetLookup) {
    let _ = FOREIGN_ASSET_LOOKUP.set(lookup);
}

/// Loads assets compiled into the application binary.
///
/// The type is considered unstable; use `AssetLoader` in `ferroui-base` instead.
pub struct StandardAssetLoader {
    assembly_descriptor_resolver: Box<dyn IAssemblyDescriptorResolver>,
    default_resm_assembly: RefCell<Option<Rc<dyn IAssemblyDescriptor>>>,
}

impl Default for StandardAssetLoader {
    fn default() -> Self {
        Self::new(None)
    }
}

impl StandardAssetLoader {
    #[doc(hidden)]
    pub fn with_resolver(
        resolver: Box<dyn IAssemblyDescriptorResolver>,
        assembly: Option<Rc<dyn IAssemblyDescriptor>>,
    ) -> Self {
        Self {
            assembly_descriptor_resolver: resolver,
            default_resm_assembly: RefCell::new(assembly),
        }
    }

    /// Creates an asset loader. `assembly` is the default assembly from
    /// which to load embedded-resource (`resm:`) assets for which no
    /// assembly is specified.
    pub fn new(assembly: Option<&AssetAssembly>) -> Self {
        Self::with_resolver(Box::new(AssemblyDescriptorResolver::new()), assembly.map(Self::describe))
    }

    fn describe(assembly: &AssetAssembly) -> Rc<dyn IAssemblyDescriptor> {
        Rc::new(AssemblyDescriptor::new(assembly))
    }

    fn not_found(uri: &UriRef) -> std::io::Error {
        std::io::Error::new(std::io::ErrorKind::NotFound, format!("The resource {uri} could not be found."))
    }

    /// The asset at an address, with the assembly that has it.
    #[doc(hidden)]
    pub fn try_get_asset(&self, uri: &UriRef, base_uri: Option<&url::Url>) -> Option<(Rc<dyn IAssemblyDescriptor>, EmbeddedAssetDescriptor)> {
        if let Some(resm) = uri.as_url().filter(|url| UriExtensions::is_resm(url)) {
            let assembly = self
                .try_get_assembly(Some(resm))
                .or_else(|| self.try_get_assembly(base_uri))
                .or_else(|| self.default_resm_assembly.borrow().clone());

            if let Some(assembly) = assembly {
                let resource_key = resm.path();

                if let Some(asset_descriptor) = assembly.resources().and_then(|resources| resources.get(resource_key)) {
                    return Some((assembly, asset_descriptor));
                }
            }
        }

        let uri = UriExtensions::ensure_absolute(uri, base_uri).ok()?;

        if UriExtensions::is_asset(&uri) {
            if let Some((assembly, path)) = self.try_get_res_asm_and_path(&uri) {
                let asset_descriptor = assembly.ferro_resources()?.get(&path);

                if let Some(asset_descriptor) = asset_descriptor {
                    return Some((assembly, asset_descriptor));
                }
            }
        }

        None
    }

    fn try_get_res_asm_and_path(&self, uri: &url::Url) -> Option<(Rc<dyn IAssemblyDescriptor>, String)> {
        let path = UriExtensions::get_unescape_absolute_path(uri);

        self.try_load_assembly(UriExtensions::authority(uri)).map(|assembly| (assembly, path))
    }

    fn try_get_assembly(&self, uri: Option<&url::Url>) -> Option<Rc<dyn IAssemblyDescriptor>> {
        let uri = uri?;

        if UriExtensions::is_asset(uri) {
            if let Some((assembly, _)) = self.try_get_res_asm_and_path(uri) {
                return Some(assembly);
            }
        }

        if UriExtensions::is_resm(uri) {
            let assembly_name = UriExtensions::get_assembly_name_from_query(uri);

            if !assembly_name.is_empty() {
                if let Some(assembly) = self.try_load_assembly(&assembly_name) {
                    return Some(assembly);
                }
            }
        }

        None
    }

    /// What the binding of another language has at an address.
    #[cfg(feature = "language-binding")]
    fn foreign(uri: &UriRef, base_uri: Option<&url::Url>, is_folder: bool) -> Option<(url::Url, Vec<u8>)> {
        let uri = UriExtensions::ensure_absolute(uri, base_uri).ok()?;
        let found = FOREIGN_ASSET_LOOKUP.get().and_then(|lookup| lookup(&uri, is_folder))?;
        Some((uri, found))
    }

    fn try_load_assembly(&self, assembly_name: &str) -> Option<Rc<dyn IAssemblyDescriptor>> {
        self.assembly_descriptor_resolver.get_assembly(assembly_name).ok()
    }
}

impl IAssetLoader for StandardAssetLoader {
    fn set_default_assembly(&self, assembly: &AssetAssembly) {
        *self.default_resm_assembly.borrow_mut() = Some(Self::describe(assembly));
    }

    fn exists(&self, uri: &UriRef, base_uri: Option<&url::Url>) -> bool {
        #[cfg(feature = "language-binding")]
        if Self::foreign(uri, base_uri, false).is_some() {
            return true;
        }
        self.try_get_asset(uri, base_uri).is_some()
    }

    fn open(&self, uri: &UriRef, base_uri: Option<&url::Url>) -> std::io::Result<Box<dyn AssetStream>> {
        Ok(self.open_and_get_assembly(uri, base_uri)?.0)
    }

    fn open_and_get_assembly(
        &self,
        uri: &UriRef,
        base_uri: Option<&url::Url>,
    ) -> std::io::Result<(Box<dyn AssetStream>, AssetAssembly)> {
        #[cfg(feature = "language-binding")]
        if let Some((uri, bytes)) = Self::foreign(uri, base_uri, false) {
            return Ok((Box::new(std::io::Cursor::new(bytes)), AssetAssembly::new(UriExtensions::authority(&uri))));
        }
        match self.try_get_asset(uri, base_uri) {
            Some((_, asset_descriptor)) => Ok((asset_descriptor.get_stream(), asset_descriptor.assembly().clone())),
            None => Err(Self::not_found(uri)),
        }
    }

    fn get_assembly(&self, uri: &UriRef, base_uri: Option<&url::Url>) -> Option<AssetAssembly> {
        self.assembly_at(uri, base_uri).map(|descriptor| descriptor.assembly().clone())
    }

    fn get_assets(&self, uri: &UriRef, base_uri: Option<&url::Url>) -> Vec<url::Url> {
        #[cfg(feature = "language-binding")]
        if let Some((_, assets)) = Self::foreign(uri, base_uri, true) {
            return String::from_utf8_lossy(&assets).lines().filter_map(|asset| UriRef::parse_absolute(asset).ok()).collect();
        }
        self.assets_at(uri, base_uri)
    }

    fn invalidate_assembly_cache(&self, name: &str) {
        self.assembly_descriptor_resolver.invalidate_assembly_cache(name);
    }

    fn invalidate_assembly_cache_all(&self) {
        self.assembly_descriptor_resolver.invalidate_assembly_cache_all();
    }
}

impl StandardAssetLoader {
    /// The assembly an address names.
    #[doc(hidden)]
    pub fn assembly_at(&self, uri: &UriRef, base_uri: Option<&url::Url>) -> Option<Rc<dyn IAssemblyDescriptor>> {
        let uri = match (uri, base_uri) {
            (UriRef::Absolute(url), _) => Cow::Borrowed(url),
            (UriRef::Relative(_), Some(base_uri)) => Cow::Owned(uri.resolve(base_uri).ok()?),
            (UriRef::Relative(_), None) => return None,
        };
        self.try_get_assembly(Some(&*uri))
    }

    /// The addresses of the assets in and below a folder, or of the resources with a text in their names.
    #[doc(hidden)]
    pub fn assets_at(&self, uri: &UriRef, base_uri: Option<&url::Url>) -> Vec<url::Url> {
        if let Some(resm) = uri.as_url().filter(|url| UriExtensions::is_resm(url)) {
            let assembly = self.try_get_assembly(Some(resm)).or_else(|| self.default_resm_assembly.borrow().clone());

            let Some(assembly) = assembly else { return Vec::new() };
            let Some(resources) = assembly.resources() else { return Vec::new() };
            let path = UriExtensions::get_unescape_absolute_path(resm);
            let name = assembly.name().unwrap_or_default();
            return resources
                .keys()
                .filter(|key| key.contains(&path))
                .filter_map(|key| UriRef::parse_absolute(&format!("resm:{key}?assembly={name}")).ok())
                .collect();
        }

        let Ok(uri) = UriExtensions::ensure_absolute(uri, base_uri) else { return Vec::new() };
        if UriExtensions::is_asset(&uri) {
            let Some((assembly, mut path)) = self.try_get_res_asm_and_path(&uri) else { return Vec::new() };
            let Some(resources) = assembly.ferro_resources() else { return Vec::new() };

            if !path.is_empty() && !path.ends_with('/') {
                path.push('/');
            }

            let name = assembly.name().unwrap_or_default().replace(' ', "%20");
            return resources
                .keys()
                .filter(|key| key.starts_with(&path))
                .filter_map(|key| UriRef::parse_absolute(&format!("{}://{name}{}", uri.scheme(), escape_path(key))).ok())
                .collect();
        }

        Vec::new()
    }
}

/// `path` with the characters that a URI path does not keep as they are escaped (`%`, `#` and `?`),
/// so that the URI of an asset names it whatever characters its name has; the parser of the URI
/// escapes the others (spaces, other characters than ASCII).
fn escape_path(path: &str) -> String {
    path.replace('%', "%25").replace('#', "%23").replace('?', "%3F")
}

#[cfg(test)]
mod tests {
    use super::super::internal::AssetMap;
    use super::*;
    use crate::platform::ASSET_SCHEME;
    use crate::platform::{register_assets, register_manifest_resources};
    use std::collections::HashMap;
    use std::io::Read;

    const ASSEMBLY_NAME_WITH_WHITESPACE: &str = "Awesome Library";
    const ASSEMBLY_NAME_WITH_NON_ASCII: &str = "Какое-то-название";

    struct MockAssemblyDescriptor(AssetAssembly);

    impl IAssemblyDescriptor for MockAssemblyDescriptor {
        fn assembly(&self) -> &AssetAssembly {
            &self.0
        }
        fn resources(&self) -> Option<&AssetMap> {
            None
        }
        fn ferro_resources(&self) -> Option<&AssetMap> {
            None
        }
        fn name(&self) -> Option<&str> {
            None
        }
    }

    struct MockResolver(HashMap<String, Rc<dyn IAssemblyDescriptor>>);

    impl IAssemblyDescriptorResolver for MockResolver {
        fn get_assembly(&self, name: &str) -> Result<Rc<dyn IAssemblyDescriptor>, String> {
            self.0.get(name).cloned().ok_or_else(|| format!("unknown assembly {name}"))
        }
        fn invalidate_assembly_cache(&self, _name: &str) {}
        fn invalidate_assembly_cache_all(&self) {}
    }

    fn resolver() -> Box<dyn IAssemblyDescriptorResolver> {
        let mut assemblies: HashMap<String, Rc<dyn IAssemblyDescriptor>> = HashMap::new();
        for name in [ASSEMBLY_NAME_WITH_WHITESPACE, ASSEMBLY_NAME_WITH_NON_ASCII] {
            assemblies.insert(name.to_owned(), Rc::new(MockAssemblyDescriptor(AssetAssembly::new(name))));
        }
        Box::new(MockResolver(assemblies))
    }

    #[test]
    fn assembly_name_with_whitespace_should_load_resm() {
        let uri =
            UriRef::parse(&format!("resm:Ferro.Base.UnitTests.Assets.something?assembly={ASSEMBLY_NAME_WITH_WHITESPACE}"))
                .unwrap();
        let loader = StandardAssetLoader::with_resolver(resolver(), None);

        let assembly_actual = loader.get_assembly(&uri, None);

        assert_eq!(Some(ASSEMBLY_NAME_WITH_WHITESPACE), assembly_actual.as_ref().map(AssetAssembly::name));
    }

    #[test]
    fn invalid_assembly_name_should_yield_empty_enumerable() {
        let uri = UriRef::parse(&format!("{ASSET_SCHEME}://InvalidAssembly")).unwrap();
        let loader = StandardAssetLoader::with_resolver(resolver(), None);

        let assembly_actual = loader.get_assets(&uri, None);

        assert!(assembly_actual.is_empty());
    }

    // --- not from upstream ---

    fn read(mut stream: Box<dyn AssetStream>) -> Vec<u8> {
        let mut content = Vec::new();
        stream.read_to_end(&mut content).unwrap();
        content
    }

    /// The URL of an asset, with the case of the crate name as written.
    fn asset_url(path: &str) -> url::Url {
        url::Url::parse(&format!("{ASSET_SCHEME}://{path}")).unwrap()
    }

    fn asset(path: &str) -> UriRef {
        UriRef::from(asset_url(path))
    }

    fn reference(text: &str) -> UriRef {
        UriRef::parse(text).unwrap()
    }

    #[test]
    fn registered_assets_are_found_by_uri() {
        register_assets(
            "asset-loader-test-app",
            &[("Assets/logo.png", b"logo"), ("/Assets/Icons/a b.svg", b"icon"), ("Styles/Main.xaml", b"xaml")],
        );
        let loader = StandardAssetLoader::new(None);

        let logo = asset("asset-loader-test-app/Assets/logo.png");
        assert!(loader.exists(&logo, None));
        assert_eq!(b"logo".to_vec(), read(loader.open(&logo, None).unwrap()));

        // Paths are unescaped, the crate name is matched ignoring case.
        let icon = asset("Asset-Loader-Test-App/Assets/Icons/a%20b.svg");
        let (stream, assembly) = loader.open_and_get_assembly(&icon, None).unwrap();
        assert_eq!(b"icon".to_vec(), read(stream));
        assert_eq!("asset-loader-test-app", assembly.name());
        assert_eq!(Some(assembly), loader.get_assembly(&icon, None));

        // Relative URIs resolve against the base URI.
        let base = asset_url("asset-loader-test-app/Styles/Main.xaml");
        let relative = reference("../Assets/logo.png");
        assert!(loader.exists(&relative, Some(&base)));
        assert!(!loader.exists(&relative, None));
        let rooted = reference("/Assets/logo.png");
        assert_eq!(b"logo".to_vec(), read(loader.open(&rooted, Some(&base)).unwrap()));
        assert_eq!("asset-loader-test-app", loader.get_assembly(&rooted, Some(&base)).unwrap().name());

        let missing = asset("asset-loader-test-app/Assets/missing.png");
        assert!(!loader.exists(&missing, None));
        assert_eq!(std::io::ErrorKind::NotFound, loader.open(&missing, None).err().unwrap().kind());
        assert!(!loader.exists(&asset("asset-loader-unknown-crate/Assets/logo.png"), None));
        assert!(loader.open(&relative, None).is_err());
    }

    #[test]
    fn get_assets_lists_a_folder() {
        register_assets(
            "asset-loader-folder-app",
            &[("Assets/a.png", b"a"), ("Assets/Sub/b.png", b"b"), ("AssetsOther/c.png", b"c"), ("d.png", b"d")],
        );
        let loader = StandardAssetLoader::new(None);

        let list = |uri: &str| -> Vec<String> {
            loader.get_assets(&asset(uri), None).iter().map(|uri| uri.as_str().to_owned()).collect()
        };

        assert_eq!(
            vec![
                format!("{ASSET_SCHEME}://asset-loader-folder-app/Assets/a.png"),
                format!("{ASSET_SCHEME}://asset-loader-folder-app/Assets/Sub/b.png"),
            ],
            list("asset-loader-folder-app/Assets")
        );
        assert_eq!(4, list("asset-loader-folder-app").len());
        assert_eq!(4, list("asset-loader-folder-app/").len());
        assert!(list("asset-loader-folder-app/Missing").is_empty());

        let relative = reference("Assets/Sub");
        let base = asset_url("asset-loader-folder-app/d.png");
        assert_eq!(1, loader.get_assets(&relative, Some(&base)).len());
        assert!(loader.get_assets(&relative, None).is_empty());
    }

    #[test]
    fn enumerated_assets_round_trip_reserved_path_characters() {
        register_assets("asset-loader-reserved", &[("Images/tone #?%25.png", b"image")]);
        let loader = StandardAssetLoader::new(None);
        let assets = loader.get_assets(&asset("asset-loader-reserved/Images"), None);
        assert_eq!(assets.len(), 1);
        assert_eq!(assets[0].path(), "/Images/tone%20%23%3F%2525.png");
        assert!(loader.exists(&UriRef::from(assets[0].clone()), None));
    }

    #[test]
    fn manifest_resources_are_found_by_name() {
        register_manifest_resources(
            "asset-loader-resm-lib",
            &[("Lib.Assets.one.txt", b"one"), ("Lib.Assets.two.txt", b"two"), ("Lib.Other.txt", b"other")],
        );
        let lib = AssetAssembly::new("asset-loader-resm-lib");
        let loader = StandardAssetLoader::new(None);

        let qualified_url = UriRef::parse_absolute("resm:Lib.Assets.one.txt?assembly=asset-loader-resm-lib").unwrap();
        let qualified = UriRef::from(qualified_url.clone());
        assert_eq!(b"one".to_vec(), read(loader.open(&qualified, None).unwrap()));
        assert_eq!(Some(lib.clone()), loader.get_assembly(&qualified, None));

        // Without an assembly in the query, the assembly of the base URI and
        // then the default assembly are used.
        let unqualified = reference("resm:Lib.Assets.two.txt");
        assert!(!loader.exists(&unqualified, None));
        assert!(loader.exists(&unqualified, Some(&qualified_url)));
        loader.set_default_assembly(&lib);
        assert_eq!(b"two".to_vec(), read(loader.open(&unqualified, None).unwrap()));

        let found: Vec<String> = loader
            .get_assets(&reference("resm:Lib.Assets"), None)
            .iter()
            .map(|uri| uri.as_str().to_owned())
            .collect();
        assert_eq!(
            vec![
                "resm:Lib.Assets.one.txt?assembly=asset-loader-resm-lib".to_owned(),
                "resm:Lib.Assets.two.txt?assembly=asset-loader-resm-lib".to_owned(),
            ],
            found
        );

        // A crate that registered only embedded resources has no assets of
        // the asset scheme.
        assert!(loader.get_assets(&asset("asset-loader-resm-lib/"), None).is_empty());
    }

    #[test]
    fn assembly_cache_is_invalidated_explicitly() {
        register_assets("asset-loader-cache-app", &[("a.txt", b"1")]);
        let loader = StandardAssetLoader::new(None);
        let a = asset("asset-loader-cache-app/a.txt");
        let b = asset("asset-loader-cache-app/b.txt");
        assert!(loader.exists(&a, None));
        assert!(!loader.exists(&b, None));

        register_assets("asset-loader-cache-app", &[("b.txt", b"2"), ("a.txt", b"3")]);
        assert!(!loader.exists(&b, None));
        loader.invalidate_assembly_cache("asset-loader-cache-app");
        assert!(loader.exists(&b, None));
        assert_eq!(b"3".to_vec(), read(loader.open(&a, None).unwrap()));

        register_assets("asset-loader-cache-app", &[("c.txt", b"4")]);
        loader.invalidate_assembly_cache_all();
        assert!(loader.exists(&asset("asset-loader-cache-app/c.txt"), None));
    }

    #[test]
    fn shortest_matching_crate_name_wins() {
        register_assets("asset-loader-prefix-long", &[("x", b"long")]);
        register_assets("asset-loader-prefix", &[("x", b"short")]);
        let loader = StandardAssetLoader::new(None);
        assert_eq!(b"short".to_vec(), read(loader.open(&asset("asset-loader-prefix/x"), None).unwrap()));
        assert_eq!(b"long".to_vec(), read(loader.open(&asset("asset-loader-prefix-long/x"), None).unwrap()));
    }
}
