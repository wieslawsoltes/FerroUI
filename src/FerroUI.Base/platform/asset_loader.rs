use super::{
    AssetAssembly, AssetStream, IAssetLoader, ResourceDestination, WebResourceError,
    WebResourceFuture, WebResourceLease, WebResourceLoader, WebResourceRequest,
};
use crate::utilities::UriRef;
use crate::{FerroLocator, LocatorExtensions};
use ferroui_system::threading::CancellationToken;
use std::rc::Rc;

/// The scheme of the URIs that identify assets registered by a crate:
/// `<scheme>://<crate name>/<path>`.
pub const ASSET_SCHEME: &str = "ferres";

/// Provides access to the assets compiled into the application binary,
/// through the registered [`IAssetLoader`].
pub struct AssetLoader;

impl AssetLoader {
    fn get_asset_loader() -> Rc<dyn IAssetLoader> {
        FerroLocator::current().get_required_service::<dyn IAssetLoader>()
    }

    /// Sets the default assembly from which to load embedded-resource
    /// (`resm:`) assets for which no assembly is specified.
    pub fn set_default_assembly(assembly: &AssetAssembly) {
        Self::get_asset_loader().set_default_assembly(assembly)
    }

    /// Checks if an asset with the specified URI exists.
    pub fn exists(uri: &UriRef, base_uri: Option<&url::Url>) -> bool {
        Self::get_asset_loader().exists(uri, base_uri)
    }

    /// Opens the asset with the requested URI.
    pub fn open(uri: &UriRef, base_uri: Option<&url::Url>) -> std::io::Result<Box<dyn AssetStream>> {
        Self::get_asset_loader().open(uri, base_uri)
    }

    /// Opens the asset with the requested URI and returns the asset stream
    /// along with the assembly containing the asset.
    pub fn open_and_get_assembly(
        uri: &UriRef,
        base_uri: Option<&url::Url>,
    ) -> std::io::Result<(Box<dyn AssetStream>, AssetAssembly)> {
        Self::get_asset_loader().open_and_get_assembly(uri, base_uri)
    }

    /// Extracts the assembly information from a URI.
    pub fn get_assembly(uri: &UriRef, base_uri: Option<&url::Url>) -> Option<AssetAssembly> {
        Self::get_asset_loader().get_assembly(uri, base_uri)
    }

    /// Gets all assets of a folder and its subfolders that match the
    /// specified URI.
    pub fn get_assets(uri: &UriRef, base_uri: Option<&url::Url>) -> Vec<url::Url> {
        Self::get_asset_loader().get_assets(uri, base_uri)
    }

    /// Removes the cached descriptor of the assembly with the given name.
    pub fn invalidate_assembly_cache(name: &str) {
        Self::get_asset_loader().invalidate_assembly_cache(name)
    }

    /// Removes all cached assembly descriptors.
    pub fn invalidate_assembly_cache_all() {
        Self::get_asset_loader().invalidate_assembly_cache_all()
    }

    /// Returns `true` if the registered [`IWebResourceLoader`](super::IWebResourceLoader) can load
    /// `uri` asynchronously (embedded `ferres:`/`resm:`, `data:`, `file:`, `https:`, or any custom
    /// registered scheme).
    pub fn can_load_async(uri: &UriRef, base_uri: Option<&url::Url>) -> bool {
        let request = WebResourceRequest::new(uri.clone()).with_base_uri(base_uri.cloned());
        WebResourceLoader::can_load(&request)
    }

    /// Asynchronously loads any asset or web resource URI through the registered
    /// [`IWebResourceLoader`](super::IWebResourceLoader), returning an RAII [`WebResourceLease`].
    ///
    /// Dropping the returned lease releases cache tracking deterministically.
    pub fn load_bytes_async(
        uri: &UriRef,
        base_uri: Option<&url::Url>,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Result<WebResourceLease, WebResourceError>> {
        let request = WebResourceRequest::new(uri.clone())
            .with_base_uri(base_uri.cloned())
            .with_destination(ResourceDestination::Generic);
        WebResourceLoader::load(request, cancellation_token)
    }

    /// Asynchronously opens any asset or web resource URI as a readable, seekable [`AssetStream`]
    /// through the registered [`IWebResourceLoader`](super::IWebResourceLoader).
    pub fn open_async(
        uri: &UriRef,
        base_uri: Option<&url::Url>,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<std::io::Result<Box<dyn AssetStream>>> {
        let fut = Self::load_bytes_async(uri, base_uri, cancellation_token);
        Box::pin(async move {
            let lease = fut.await.map_err(std::io::Error::from)?;
            Ok(lease.to_stream())
        })
    }
}
