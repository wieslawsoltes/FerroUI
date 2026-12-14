//! The library of the C ABI for one application (docs/c-abi-generator.md, section 7; #2118): the
//! core (`ferroui-capi`, every hand-written call) and the generated areas the application selects,
//! each behind its feature (`area-base`, `area-controls`, `area-treedatagrid`, ...).
//! `scripts/capi/app_library.py` builds it with the features of the areas of a manifest's
//! generated functions and exports exactly the functions of the selection; an application that
//! selects no generated function builds `ferroui-capi` itself, as before.
//!
//! The areas are linked through their crates; nothing here names a generated function.

pub use ferroui_capi::*;

#[cfg(feature = "area-base")]
pub use ferroui_capi_base as base;
#[cfg(feature = "area-controls")]
pub use ferroui_capi_controls as controls;
#[cfg(any(
    feature = "area-treedatagrid-core",
    feature = "area-treedatagrid",
    feature = "area-repeater",
    feature = "area-items-view",
    feature = "area-charts",
    feature = "area-livecharts-core",
    feature = "area-livecharts",
    feature = "area-edit-core",
    feature = "area-edit",
    feature = "area-color-picker",
    feature = "area-context-help",
    feature = "area-flip-view",
    feature = "area-icons",
    feature = "area-inking",
    feature = "area-keytips",
    feature = "area-markdown",
    feature = "area-motion-controls",
    feature = "area-password-box",
    feature = "area-pdf",
    feature = "area-split-menu",
    feature = "area-teaching-tip",
    feature = "area-media-controls",
    feature = "area-media-camera-controls",
    feature = "area-media-video-controls",
    feature = "area-webview",
    feature = "area-wizard",
    feature = "area-render3d",
    feature = "area-media3d",
    feature = "area-ribbon-core",
    feature = "area-ribbon-platform",
    feature = "area-ribbon",
    feature = "area-animated-visuals",
    feature = "area-reactiveui-controls",
))]
pub use ferroui_capi_controls_extra as controls_extra;
