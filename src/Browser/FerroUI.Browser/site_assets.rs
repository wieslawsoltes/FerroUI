//! The asset files a browser site carries next to its module (#1549, item 1).
//!
//! A crate whose build writes asset files for the site (`$OUT_DIR/browser-site/assets/`, with
//! an asset list that says `"loader": true`; `ferroui-fonts-inter` with its feature
//! `separate-assets`) does not embed them. `scripts/build-browser.sh` names the files in the host
//! page, and the loader of the module (`scripts/browser/threads/ferroui-loader.js`) fetches them
//! while the module downloads and hands each to [`register_site_asset`] before `createRuntime`
//! resolves, so before the application starts. The asset loader is unchanged: it serves the files
//! as it serves embedded ones.

use ferroui_platform_core::platform::{register_assets, IAssetLoader};
use ferroui_platform_core::utilities::{UriExtensions, UriRef};
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use wasm_bindgen::prelude::*;

/// Registers the content of one asset file of the site under the URI of the asset
/// (`ferres://FerroUI.Fonts.Inter/Assets/Inter-Regular.ttf`). The registry keeps the content for
/// the life of the page, as it keeps embedded assets. Throws when the URI is not the absolute URI
/// of an asset.
#[wasm_bindgen(js_name = ferrouiRegisterAsset)]
pub fn register_site_asset(uri: &str, content: Vec<u8>) -> Result<(), String> {
    let parsed = UriRef::parse_absolute(uri).map_err(|error| format!("{uri}: {error}"))?;
    if !UriExtensions::is_asset(&parsed) {
        return Err(format!("{uri} is not the URI of an asset"));
    }
    let assembly = UriExtensions::authority(&parsed);
    let path = UriExtensions::get_unescape_absolute_path(&parsed);
    let content: &'static [u8] = Box::leak(content.into_boxed_slice());
    register_assets(assembly, &[(path.as_str(), content)]);
    // An asset loader that described the assembly already describes it again.
    if let Some(asset_loader) = FerroLocator::current().get_service::<dyn IAssetLoader>() {
        asset_loader.invalidate_assembly_cache(assembly);
    }
    Ok(())
}
