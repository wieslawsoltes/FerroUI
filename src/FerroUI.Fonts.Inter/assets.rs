//! The font files as embedded assets (the counterpart of the resource items
//! of the upstream project file).

use crate::ASSEMBLY_NAME;
use ferroui_base::platform::register_assets;
use std::sync::Once;

// The font files of the weights the features select (`build.rs`): embedded, or, with
// `separate-assets` in a build for the browser, none (the loader of the module registers the
// files of the site under the same paths).
include!(concat!(env!("OUT_DIR"), "/assets.rs"));

/// Registers the fonts with the asset loader under the name of the assembly.
/// Cheap and idempotent.
pub(crate) fn register() {
    static REGISTERED: Once = Once::new();
    REGISTERED.call_once(|| register_assets(ASSEMBLY_NAME, ASSETS));
}
