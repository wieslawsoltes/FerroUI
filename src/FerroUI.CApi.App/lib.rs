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
#[cfg(any(
    feature = "area-system-core",
    feature = "area-splat",
    feature = "area-dependency-injection",
    feature = "area-reactive",
    feature = "area-dynamic-data",
    feature = "area-reactiveui",
    feature = "area-static-view-locator",
    feature = "area-markup-syntax",
    feature = "area-markup",
    feature = "area-markup-xaml",
    feature = "area-reload-protocol",
    feature = "area-markup-xaml-loader",
    feature = "area-markup-xaml-winui",
    feature = "area-xaml-interactivity",
    feature = "area-xaml-behaviors-animations",
    feature = "area-xaml-interactions",
    feature = "area-xaml-interactions-custom",
    feature = "area-xaml-interactions-draganddrop",
    feature = "area-xaml-interactions-draggable",
    feature = "area-xaml-interactions-events",
    feature = "area-xaml-interactions-reactiveui",
    feature = "area-xaml-interactions-responsive",
    feature = "area-xaml-behaviors",
    feature = "area-view-syntax",
    feature = "area-view",
    feature = "area-dialogs",
    feature = "area-themes-simple",
    feature = "area-themes-fluent",
    feature = "area-themes-winui",
    feature = "area-themes-material",
    feature = "area-themes-macos",
    feature = "area-motion",
    feature = "area-inspect",
    feature = "area-diagnostics",
    feature = "area-devtools",
    feature = "area-svg",
    feature = "area-fonts-inter",
    feature = "area-fonts-web-core",
    feature = "area-fonts-web",
    feature = "area-hot-patch",
    feature = "area-hot-reload",
    feature = "area-textmate-grammars",
    feature = "area-textmate",
    feature = "area-pretext",
    feature = "area-protranslate-core",
    feature = "area-protranslate-formats",
    feature = "area-protranslate",
    feature = "area-protranslate-studio",
    feature = "area-mcp",
))]
pub use ferroui_capi_frameworks as frameworks;
