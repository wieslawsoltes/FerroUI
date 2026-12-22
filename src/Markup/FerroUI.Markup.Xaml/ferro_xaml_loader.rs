//! Port of `FerroXamlLoader.cs`: loads markup documents by URI.

use crate::{RuntimeXamlLoaderConfiguration, RuntimeXamlLoaderDocument, XamlLoadError};
use ferroui_base::metadata::{IServiceProvider, MarkupAssembly};
use ferroui_base::platform::IAssetLoader;
use ferroui_base::utilities::UriRef;
use ferroui_base::{ferro_markup_type, BoxedValue, FerroLocator, LocatorExtensions};
use std::collections::HashMap;
use std::io::Read;
use std::rc::Rc;
use std::sync::{OnceLock, RwLock};

/// Loads documents from their text at run time. Registered as a service
/// (`FerroLocator`) by the runtime XAML loader crate; without it only
/// compiled documents can be loaded.
pub trait IRuntimeXamlLoader {
    fn load(
        &self,
        document: RuntimeXamlLoaderDocument,
        configuration: RuntimeXamlLoaderConfiguration,
    ) -> Result<BoxedValue, XamlLoadError>;

    /// Populates `instance` (an object whose class names a document with
    /// `x:Class`) from the markup of its class, when no compiled markup is
    /// registered for it. A loader that cannot find markup for a class
    /// keeps the default: the error of the managed original for an object
    /// without compiled markup.
    fn load_object(
        &self,
        instance: &BoxedValue,
        service_provider: Option<&Rc<dyn IServiceProvider>>,
    ) -> Result<(), XamlLoadError> {
        let _ = service_provider;
        Err(FerroXamlLoader::no_precompiled_xaml_for_object(instance))
    }
}

/// The loader of the compiled documents of one assembly (crate): returns
/// the object built from the document with the absolute URI `uri`,
/// `Ok(None)` if the assembly has no such document, and the load error when
/// building the document failed.
///
/// This is what the XAML compiler generates per crate; it stands in for
/// the generated `TryLoad(IServiceProvider, string)` method the managed
/// original finds by reflection (whose `null` is `Ok(None)` and whose
/// exception is the error).
pub type CompiledXamlLoader =
    fn(service_provider: Option<&Rc<dyn IServiceProvider>>, uri: &str) -> Result<Option<BoxedValue>, XamlLoadError>;

#[derive(Clone, Copy)]
struct CompiledRegistration {
    load: CompiledXamlLoader,
    public_documents: &'static [&'static str],
}

fn compiled_loaders() -> &'static RwLock<HashMap<String, CompiledRegistration>> {
    static LOADERS: OnceLock<RwLock<HashMap<String, CompiledRegistration>>> = OnceLock::new();
    LOADERS.get_or_init(Default::default)
}

const NO_ASSET_LOADER: &str = "Could not create IAssetLoader : maybe Application.RegisterServices() wasn't called?";
const RELATIVE_WITHOUT_BASE: &str = "Cannot load relative Uri when BaseUri is null";

/// Loads XAML for a FerroUI application.
pub struct FerroXamlLoader;

impl FerroXamlLoader {
    /// Registers the loader of the compiled documents of the assembly
    /// (crate) named `assembly_name`, replacing a previous registration.
    /// Called by the generated startup code of a crate with compiled XAML.
    ///
    /// The assembly of a URI is the one the asset loader reports for it
    /// (`IAssetLoader::get_assembly`).
    pub fn register_compiled_xaml(assembly_name: &str, try_load: CompiledXamlLoader) {
        Self::register_compiled_xaml_with_documents(assembly_name, try_load, &[]);
    }

    /// Registers a loader with its exact public, loadable document URIs. Generated
    /// builds supply this table from the same availability decisions as the loader;
    /// probing it never constructs a document. Legacy registrations without a table
    /// continue loading by URI but cannot advertise documents to runtime includes.
    /// Replacing a registration replaces both its loader and its document table.
    pub fn register_compiled_xaml_with_documents(
        assembly_name: &str,
        try_load: CompiledXamlLoader,
        public_documents: &'static [&'static str],
    ) {
        let mut loaders = compiled_loaders().write().unwrap_or_else(|e| e.into_inner());
        loaders.insert(assembly_name.to_string(), CompiledRegistration { load: try_load, public_documents });
    }

    /// Removes the registration of an assembly. Returns whether there was
    /// one.
    pub fn unregister_compiled_xaml(assembly_name: &str) -> bool {
        let mut loaders = compiled_loaders().write().unwrap_or_else(|e| e.into_inner());
        loaders.remove(assembly_name).is_some()
    }

    fn compiled_loader(assembly_name: &str) -> Option<CompiledXamlLoader> {
        compiled_loaders().read().unwrap_or_else(|e| e.into_inner()).get(assembly_name).map(|r| r.load)
    }

    /// Whether this URI names a public compiled document in the current registry.
    /// Uses the actual asset-loader assembly resolution and generated URI comparison.
    /// Missing/private/unknown documents return false; no loader or constructor runs.
    pub fn has_public_compiled_document(uri: &UriRef, base_uri: Option<&url::Url>) -> bool {
        let Some(assets) = FerroLocator::current().get_service::<dyn IAssetLoader>() else { return false };
        let absolute = match (uri.as_url(), base_uri) {
            (Some(url), _) => url.clone(),
            (None, Some(base_uri)) => {
                let Ok(url) = uri.resolve(base_uri) else { return false };
                url
            }
            (None, None) => return false,
        };
        let Some(assembly) = assets.get_assembly(uri, base_uri) else { return false };
        let registration = compiled_loaders().read().unwrap_or_else(|e| e.into_inner()).get(assembly.name()).copied();
        registration.is_some_and(|r| r.public_documents.iter().any(|document|
            crate::xaml_il::runtime::compiled::uri_equals_escaped(absolute.as_str(), document, "")))
    }

    /// Loads the XAML into a FerroUI component.
    ///
    /// This is the hook the XAML compiler replaces: in a class with
    /// compiled markup the call is rewritten to the generated populate
    /// method of the class. Reaching it at run time means that no compiled
    /// markup exists for the type of `obj`, which is the error it reports.
    pub fn load_object(obj: &BoxedValue) -> Result<(), XamlLoadError> {
        Self::load_object_with_service_provider(None, obj)
    }

    /// [`load_object`](Self::load_object) with the service provider of the
    /// place the component is loaded into.
    pub fn load_object_with_service_provider(
        sp: Option<&Rc<dyn IServiceProvider>>,
        obj: &BoxedValue,
    ) -> Result<(), XamlLoadError> {
        if let Some(object) = crate::object_casts::as_object(obj) {
            if let Some(populate) = Self::populate_override(object.get_type()) {
                return populate(sp, obj);
            }
        }
        // Without compiled markup for the class the registered run-time loader
        // populates the object, as it loads documents by URI.
        match FerroLocator::current().get_service::<dyn IRuntimeXamlLoader>() {
            Some(runtime_loader) => runtime_loader.load_object(obj, sp),
            None => Err(Self::no_precompiled_xaml_for_object(obj)),
        }
    }

    pub(crate) fn no_precompiled_xaml_for_object(obj: &BoxedValue) -> XamlLoadError {
        let type_name = match crate::object_casts::as_object(obj) {
            Some(object) => object.get_type().full_name(),
            None => (**obj).type_name().to_string(),
        };
        XamlLoadError::with_message(format!(
            "No precompiled XAML found for {type_name}, make sure to specify x:Class and include your XAML file as FerroResource"
        ))
    }

    /// Loads XAML from a URI.
    ///
    /// `base_uri` is the URL `uri` is relative to; it is required when
    /// `uri` is relative, which is resolved against it with
    /// [`UriRef::resolve`].
    pub fn load(uri: &UriRef, base_uri: Option<&url::Url>) -> Result<BoxedValue, XamlLoadError> {
        Self::load_with_service_provider(None, uri, base_uri)
    }

    /// Loads XAML from a URI, giving the root of the document `sp` as its
    /// parent service provider.
    ///
    /// # Panics
    /// Panics if no asset loader is registered, or if `uri` is relative and
    /// `base_uri` is `None`.
    pub fn load_with_service_provider(
        sp: Option<&Rc<dyn IServiceProvider>>,
        uri: &UriRef,
        base_uri: Option<&url::Url>,
    ) -> Result<BoxedValue, XamlLoadError> {
        if FerroLocator::current().get_service::<dyn IAssetLoader>().is_none() {
            ferroui_base::refuse!(State, return Err(XamlLoadError::with_message(NO_ASSET_LOADER)), "{NO_ASSET_LOADER}");
        }
        if uri.is_relative() && base_uri.is_none() {
            ferroui_base::refuse!(Argument, return Err(XamlLoadError::with_message(RELATIVE_WITHOUT_BASE)), "{RELATIVE_WITHOUT_BASE}");
        }
        Self::try_load_with_service_provider(sp, uri, base_uri)
    }

    /// [`load_with_service_provider`](Self::load_with_service_provider)
    /// without panics: a missing asset loader and a relative URI without a
    /// base URI are errors too. This is what untyped (metadata) callers
    /// use.
    pub fn try_load_with_service_provider(
        sp: Option<&Rc<dyn IServiceProvider>>,
        uri: &UriRef,
        base_uri: Option<&url::Url>,
    ) -> Result<BoxedValue, XamlLoadError> {
        let Some(asset_locator) = FerroLocator::current().get_service::<dyn IAssetLoader>() else {
            return Err(XamlLoadError::with_message(NO_ASSET_LOADER));
        };

        let absolute_uri = match (uri.as_url(), base_uri) {
            (Some(url), _) => url.clone(),
            (None, Some(base_uri)) => uri.resolve(base_uri).map_err(|e| {
                XamlLoadError::with_inner(format!("Could not resolve the XAML document {uri} against {base_uri}: {e}"), e)
            })?,
            (None, None) => return Err(XamlLoadError::with_message(RELATIVE_WITHOUT_BASE)),
        };
        // The asset loader is given the URL the reference resolved to, the one the document's
        // context reports as its base URI.
        let asset_uri = UriRef::from(absolute_uri.clone());

        // Explicit designer snapshots (and development revisions) win over compiled
        // assets, including lazy includes. An unavailable draft must never fall back
        // to the old document. Scoped snapshots also work in release designers.
        #[cfg(feature = "source-overlays")]
        if let Some(source) = crate::source_overlay::try_source(absolute_uri.as_str())
            .map_err(XamlLoadError::with_message)?
        {
            let runtime = FerroLocator::current().get_service::<dyn IRuntimeXamlLoader>()
                .ok_or_else(|| XamlLoadError::with_message("A source overlay requires the runtime XAML loader"))?;
            let mut document = RuntimeXamlLoaderDocument::with_base_uri(Some(absolute_uri), &source);
            document.service_provider = sp.cloned();
            let mut configuration = RuntimeXamlLoaderConfiguration::default();
            if crate::source_overlay::capture_snapshot().is_some() {
                configuration.set_create_source_info(true);
            }
            configuration.local_assembly = asset_locator.get_assembly(&asset_uri, None)
                .and_then(|assembly| MarkupAssembly::find(assembly.name()).or_else(|| {
                    // URI authorities are case-insensitive; metadata assembly names retain case.
                    MarkupAssembly::registered_assemblies().into_iter()
                        .find(|registered| registered.name.eq_ignore_ascii_case(assembly.name()))
                }));
            return runtime.load(document, configuration);
        }

        let compiled_loader =
            asset_locator.get_assembly(&asset_uri, None).and_then(|assembly| Self::compiled_loader(assembly.name()));
        if let Some(compiled_loader) = compiled_loader {
            if let Some(compiled_result) = compiled_loader(sp, absolute_uri.as_str())? {
                return Ok(compiled_result);
            }
        }

        // This is intended for unit-tests only
        if let Some(runtime_loader) = FerroLocator::current().get_service::<dyn IRuntimeXamlLoader>() {
            let (stream, assembly) = asset_locator.open_and_get_assembly(&asset_uri, None).map_err(|e| {
                XamlLoadError::with_inner(format!("Could not open the XAML document {uri} (baseUri: {}): {e}", display(base_uri)), e)
            })?;
            let stream: Box<dyn Read> = Box::new(stream);
            let mut document = RuntimeXamlLoaderDocument::from_stream_with_base_uri(Some(absolute_uri), stream);
            document.service_provider = sp.cloned();
            let mut configuration = RuntimeXamlLoaderConfiguration::default();
            configuration.local_assembly = MarkupAssembly::find(assembly.name());
            return runtime_loader.load(document, configuration);
        }

        Err(XamlLoadError::with_message(format!(
            "No precompiled XAML found for {uri} (baseUri: {}), make sure to specify x:Class and include your XAML file as FerroResource",
            display(base_uri)
        )))
    }
}

fn null_checked(obj: Option<BoxedValue>) -> Result<BoxedValue, XamlLoadError> {
    obj.ok_or_else(|| XamlLoadError::with_message("Value cannot be null. (Parameter 'obj')"))
}

fn display(uri: Option<&url::Url>) -> String {
    uri.map(url::Url::to_string).unwrap_or_default()
}

ferro_markup_type!(static FerroXamlLoader {
    methods: [
        static try fn Load(Option<BoxedValue>) => |obj: Option<BoxedValue>| {
            FerroXamlLoader::load_object(&null_checked(obj)?)
        },
        static try fn Load(Option<Rc<dyn IServiceProvider>>, Option<BoxedValue>) =>
            |sp: Option<Rc<dyn IServiceProvider>>, obj: Option<BoxedValue>| {
                FerroXamlLoader::load_object_with_service_provider(sp.as_ref(), &null_checked(obj)?)
            },
        static try fn Load(UriRef, Option<url::Url>) -> BoxedValue => |uri: UriRef, base_uri: Option<url::Url>| {
            FerroXamlLoader::try_load_with_service_provider(None, &uri, base_uri.as_ref())
        },
        static try fn Load(Option<Rc<dyn IServiceProvider>>, UriRef, Option<url::Url>) -> BoxedValue =>
            |sp: Option<Rc<dyn IServiceProvider>>, uri: UriRef, base_uri: Option<url::Url>| {
                FerroXamlLoader::try_load_with_service_provider(sp.as_ref(), &uri, base_uri.as_ref())
            },
    ],
});
